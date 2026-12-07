//! The sky half: drives the sun, Atmosphere and DistanceFog from the clock and the weather map in `nephthene_core`, and adds a
//! moon (a second sun disk) and stars (a Skybox the Atmosphere attenuates: render_sky blends `inscatter + background * transmittance`,
//! so they fade out by day on their own). Clouds are the dome in clouds.rs, composited after the sky.
//! The clock is frozen when `clock.minutes_per_second` is 0.
use bevy::{
    asset::RenderAssetUsages,
    camera::Exposure,
    light::{Atmosphere, AtmosphereEnvironmentMapLight, Skybox, SunDisk, atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm}, light_consts::lux},
    pbr::AtmosphereSettings,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension},
};
use nephthene_core::{self as w, Config, Local as Here, WeatherMap, air, climate, rain::Ground as _, storm_fx::StormLocal};

mod msaa;

/// Marks the one `DirectionalLight` that is the sun: the plugin turns it along the clock, and the cloud shadow cookie rides on it.
#[derive(Component, Default)]
pub struct NephtheneSun;

/// Live weather state. `here` is the smoothed weather-map sample at the atmosphere camera; `wind` is m/s in world XZ.
/// `cfg` is the live configuration; fields the systems read each frame (sky, wind, fog, exposure) may be edited at runtime.
#[derive(Resource)]
pub struct Weather {
    pub hour: f32, pub rate: f32, pub here: Here, pub wind: Vec3,
    /// Whole days elapsed (`hour` wraps at 24); the monotonic game clock is `game_s()`.
    pub day: u32,
    /// Wind at the camera: `wind` plus the storms' gust front. Cloud drift stays on `wind`.
    pub wind_local: Vec3,
    /// What the selected storms do at the camera (storms.rs, last frame): their rain and cover raise `here`, their gust front
    /// adds to `wind_local`, their columns dim the sky light.
    pub storm: StormLocal,
    /// Mean wind speed at the camera, m/s, without gusts: the config's, or the panel's override.
    pub wind_mean_mps: f32,
    /// How far the weather map has moved downwind (m, world XZ; config `map.advect`). Map coordinates = world + `map.world_offset_m` - this.
    pub map_shift: Vec2,
    /// What the cover cycle multiplies the map's coverage by now (config `map.cover_cycle`; 1 when it is off). The clouds and `here`
    /// both read the map through it.
    pub cover_scale: f32,
    /// The cloud layer `[bottom, top]` now, m above the ground (config `clouds.layer_cycle`; `clouds.bottom_m`, `clouds.top_m` when it
    /// is off). The clouds and the air's cloud shadow read it.
    pub cloud_layer: [f32; 2],
    /// Air at the ground under the camera (config `air`): temperature, dew point, humidity, freezing level, snow line and precipitation
    /// type (`precip_kind` 0 rain, 1 snow), read from `air_field` at the `Ground` height there (0 m without one).
    pub air: air::State,
    /// The temperature field over the weather map, in the map's frame (read it at `map_xz`). Integrated on the game clock under the
    /// map's cover; a frozen clock spins it up for the hour instead.
    pub air_field: air::Field,
    /// The climate map (config `climate`), fixed to the world: read at world + `map.world_offset_m`, never shifted. None =
    /// `climate.uniform` everywhere.
    pub climate: Option<WeatherMap>,
    /// The climate at the camera: temperature offset, humidity, ground snow and ground wetness.
    pub climate_here: climate::Place,
    pub stars: Option<Handle<Image>>, pub cfg: Config, pub map: WeatherMap,
}

impl Weather {
    /// Monotonic game seconds: never wraps, so storm motion (a pure function of this) does not jump at midnight.
    pub fn game_s(&self) -> f64 { (self.day as f64 * 24.0 + self.hour as f64) * 3600.0 }
}

#[derive(Component)]
pub struct Moon;

pub(crate) fn build(app: &mut App, cfg: &Config, mut map: WeatherMap, climate: Option<WeatherMap>) {
    if cfg.sky.msaa_fix { msaa::override_render_sky(app); }
    map.wrap = cfg.map.wrap;
    let map_shift = Vec2::from(cfg.map.start_shift_m);
    if let Err(e) = cfg.map.cover_cycle.check() { panic!("map.cover_cycle: {e}"); }
    let cover_scale = w::cycle::cover_scale(&cfg.map.cover_cycle, cfg.clock.day_of_year, cfg.clock.start_hour);
    if let Err(e) = cfg.clouds.layer_cycle.check() { panic!("clouds.layer_cycle: {e}"); }
    let cloud_layer = w::cycle::layer(&cfg.clouds, cfg.clock.day_of_year, cfg.clock.start_hour);
    let [x, z] = w::map_xz(&cfg.map, map_shift, 0.0, 0.0);
    let mut here = map.sample(x, z);
    here.coverage = w::cycle::scaled(here.coverage, cover_scale);
    let air_field = air::Field::spin_up(cfg, &map, climate.as_ref(), map_shift, cfg.clock.start_hour);
    let air = air_field.state(cfg, climate.as_ref(), map_shift, x, z, 0.0, 0.0, here.dust);
    let [cx, cz] = w::map_xz(&cfg.map, Vec2::ZERO, 0.0, 0.0);
    let climate_here = climate::place(&cfg.climate, climate.as_ref(), cx, cz);
    app.insert_resource(Weather { hour: cfg.clock.start_hour, day: 0, rate: cfg.clock.minutes_per_second / 60.0, here, wind: Vec3::ZERO, wind_local: Vec3::ZERO, storm: StormLocal::default(), wind_mean_mps: cfg.wind.speed_mps, map_shift, cover_scale, cloud_layer, air, air_field, climate, climate_here, stars: None, cfg: cfg.clone(), map })
        .add_systems(PostStartup, setup)
        .add_systems(Update, (tick.in_set(crate::NephtheneSet::Tick), stars_follow_atmosphere))
        .add_systems(PostUpdate, ambient_follows_exposure);
}

/// The air at the ground under world (x, z): the field read at the map point, at the `Ground` height (0 m without one).
fn air_here(wx: &Weather, ground: Option<&crate::rain::Ground>, p: Vec3, wetness: f32) -> air::State {
    let [x, z] = w::map_xz(&wx.cfg.map, wx.map_shift, p.x, p.z);
    let y = ground.map_or(0.0, |g| g.0.height(p.x, p.z));
    wx.air_field.state(&wx.cfg, wx.climate.as_ref(), wx.map_shift, x, z, y, wetness, wx.here.dust)
}

/// The climate at world (x, z): the climate map is read at world + `map.world_offset_m` (no shift).
fn climate_at(wx: &Weather, p: Vec3) -> climate::Place {
    let [x, z] = w::map_xz(&wx.cfg.map, Vec2::ZERO, p.x, p.z);
    climate::place(&wx.cfg.climate, wx.climate.as_ref(), x, z)
}

pub(crate) fn setup(
    mut commands: Commands, mut wx: ResMut<Weather>, mut media: ResMut<Assets<ScatteringMedium>>, mut images: ResMut<Assets<Image>>,
    ground: Option<Res<crate::rain::Ground>>, cam: Query<&GlobalTransform, With<AtmosphereSettings>>,
) {
    let p = cam.iter().next().map_or(Vec3::ZERO, |g| g.translation());
    wx.air = air_here(&wx, ground.as_deref(), p, 0.0);
    wx.climate_here = climate_at(&wx, p);
    let s = &wx.cfg.sky;
    let mut m = ScatteringMedium::earth(256, 256).with_label("nephthene_atmosphere");
    // earth(): [Rayleigh, Mie, ozone]; the Mie term is the dust.
    m.terms[1] = ScatteringTerm {
        absorption: Vec3::splat(s.mie_absorption), scattering: Vec3::splat(s.mie_scattering),
        falloff: Falloff::Exponential { scale: s.mie_scale_height_km / 60.0 }, phase: PhaseFunction::Mie { asymmetry: s.mie_asymmetry },
    };
    // ponytail: 256x256 LUT size is Bevy's own default for the earth medium.
    commands.spawn(Atmosphere { ground_albedo: Vec3::from(s.ground_albedo), ..Atmosphere::earth(media.add(m)) });
    let mo = &wx.cfg.moon;
    commands.spawn((Name::new("Moon"), Moon, DirectionalLight { illuminance: 0.0, shadow_maps_enabled: false, ..default() },
        SunDisk { angular_size: mo.angular_size_deg.to_radians(), intensity: 1.0 }));
    wx.stars = Some(images.add(star_cubemap(&wx.cfg.stars)));
    let (el, az) = w::sun(&wx.cfg.clock, wx.hour);
    println!("WEATHER hour {:.2} sun el {el:.1} az {az:.1} ev100 {:.2}", wx.hour, w::curve(&wx.cfg.exposure, el));
    println!("MAP shift ({:.0}, {:.0}) m advect {} wrap {} here coverage {:.3}", wx.map_shift.x, wx.map_shift.y, wx.cfg.map.advect, wx.cfg.map.wrap, wx.here.coverage);
    println!("CYCLE cover x{:.3} at day {:.0} hour {:.2} (map.cover_cycle {})", wx.cover_scale, wx.cfg.clock.day_of_year, wx.hour, if wx.cfg.map.cover_cycle.enabled { "on" } else { "off" });
    println!("LAYER clouds {:.0}..{:.0} m (clouds.layer_cycle {})", wx.cloud_layer[0], wx.cloud_layer[1], if wx.cfg.clouds.layer_cycle.enabled { "on" } else { "off" });
    let a = &wx.air;
    println!("AIR temp {:.1} C dew {:.1} C rh {:.2} freezing {:.0} m snow line {:.0} m precip_kind {:.2} (ground {:.0} m)", a.temp_c, a.dew_c, a.rh, a.freezing_m, a.snow_line_m, a.precip_kind,
        ground.as_deref().map_or(0.0, |g| g.0.height(p.x, p.z)));
    let k = wx.climate_here;
    println!("CLIMATE offset {:+.1} K humidity {:+.2} snow {:.2} wetness {:.2}", k.temp_k, k.humidity, k.snow, k.wetness);
}

/// Look at a body: a light at `to` shines along -to.
fn facing(to: Vec3) -> Transform { Transform::IDENTITY.looking_to(-to, if to.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }) }

pub(crate) fn tick(
    time: Res<Time>, mut wx: ResMut<Weather>, cam: Query<&GlobalTransform, With<AtmosphereSettings>>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), (With<NephtheneSun>, Without<Moon>)>, mut moon: Query<(&mut DirectionalLight, &mut Transform), With<Moon>>,
    mut exposure: Query<&mut Exposure>, mut fog: Query<&mut DistanceFog>, mut sky: Query<&mut Skybox>, rain: Option<Res<crate::rain::RainState>>,
    ground: Option<Res<crate::rain::Ground>>, mut spun: Local<Option<(f32, w::AirCfg, w::Clock, w::ClimateCfg, w::config::CoverCycle)>>, mut pending: Local<Option<(f32, f32)>>,
    oro: Option<Res<crate::orographic::Orographic>>,
) {
    let dt = time.delta_secs();
    let h0 = wx.hour;
    let h = wx.hour + dt * wx.rate;
    if h >= 24.0 { wx.day += 1; }
    wx.hour = h.rem_euclid(24.0);
    // Read every frame: the cycle follows the clock, and a live edit of it (or of the day) applies at once.
    wx.cover_scale = w::cycle::cover_scale(&wx.cfg.map.cover_cycle, wx.cfg.clock.day_of_year, wx.hour);
    wx.cloud_layer = w::cycle::layer(&wx.cfg.clouds, wx.cfg.clock.day_of_year, wx.hour);
    // The map rides last frame's mean wind (panel override included) on the game clock: frozen when the clock is.
    let mean = w::map_wind(wx.wind, wx.wind_mean_mps);
    let shift = w::advect(&wx.cfg.map, &wx.map, wx.map_shift, mean, dt * wx.rate * 3600.0);
    wx.map_shift = shift;
    wx.wind = w::wind(&wx.cfg.wind, time.elapsed_secs());
    let s = wx.storm;
    wx.wind_local = wx.wind + Vec3::new(s.outflow.x, 0.0, s.outflow.y);
    wx.wind_mean_mps = wx.cfg.wind.speed_mps;
    let p = cam.iter().next().map(|g| g.translation());
    if let Some(p) = p {
        let [x, z] = w::map_xz(&wx.cfg.map, wx.map_shift, p.x, p.z);
        let mut target = wx.map.sample(x, z);
        // The terrain's share (orographic tile, world frame, fixed to the terrain) before the storms'.
        if let Some(t) = oro.as_ref().and_then(|o| o.tile.as_ref()) { target = w::orographic::combine(&wx.cfg.orographic, target, t.sample(p.x, p.z)); }
        // The cover cycle scales the map's and the terrain's cover, like the cloud shader (clouds_common.wesl `density_at`); not the storms'.
        target.coverage = w::cycle::scaled(target.coverage, wx.cover_scale);
        (target.precip, target.coverage) = (target.precip.max(s.precip), target.coverage.max(s.cover));
        wx.here = w::smooth(wx.here, target, dt, wx.cfg.sim.here_tau_s);
    }
    // The air field rides the game clock under the map's cover in steps of `air.step_h`; a frozen clock spins it up when the hour or the config changes.
    // ponytail: a host editing `Weather.map` or `Weather.climate` under a frozen clock is not seen until the hour changes; a map revision counter is the upgrade.
    let wx = &mut *wx;
    if wx.rate > 0.0 {
        // Game hours gather until `air.step_h`, then the field takes one step over them from the hour they began.
        let (from, gathered) = pending.unwrap_or((h0, 0.0));
        let gathered = gathered + dt * wx.rate;
        if gathered >= wx.cfg.air.step_h {
            wx.air_field.step(&wx.cfg, &wx.map, wx.climate.as_ref(), wx.map_shift, from, gathered);
            *pending = None;
        } else {
            *pending = Some((from, gathered));
        }
        *spun = None;
    } else if spun.as_ref().is_none_or(|(h, a, c, k, y)| *h != wx.hour || *a != wx.cfg.air || *c != wx.cfg.clock || *k != wx.cfg.climate || *y != wx.cfg.map.cover_cycle) {
        *pending = None;
        wx.air_field = air::Field::spin_up(&wx.cfg, &wx.map, wx.climate.as_ref(), wx.map_shift, wx.hour);
        *spun = Some((wx.hour, wx.cfg.air.clone(), wx.cfg.clock.clone(), wx.cfg.climate.clone(), wx.cfg.map.cover_cycle.clone()));
    }
    // The air at the ground under the camera, with last frame's ground wetness.
    if let Some(p) = p {
        wx.climate_here = climate_at(wx, p);
        wx.air = air_here(wx, ground.as_deref(), p, rain.map_or(0.0, |r| r.wetness));
    }
    let (d, hour, here) = (&wx.cfg, wx.hour, wx.here);
    // No fade below the horizon: the Atmosphere occludes the disc for surfaces, and twilight needs the light to scatter.
    let (el, az) = w::sun(&d.clock, hour);
    for (mut l, mut t) in &mut sun {
        l.illuminance = lux::RAW_SUNLIGHT;
        *t = facing(w::dir(el, az));
    }
    let (mel, maz) = w::moon(&d.clock, &d.moon, hour);
    for (mut l, mut t) in &mut moon {
        (l.illuminance, l.color) = (w::moon_lux(&d.moon), Color::srgb(d.moon.color[0], d.moon.color[1], d.moon.color[2]));
        *t = facing(w::dir(mel, maz));
    }
    let ev = w::curve(&d.exposure, el);
    for mut e in &mut exposure { e.ev100 = ev; }
    let (f, b, k) = (&d.fog, w::curve(&d.fog_brightness, el), here.dust);
    let mix = |c: [f32; 3], s: f32| { let v = Vec3::from(c).lerp(Vec3::from(c) * Vec3::from(f.dust_tint), k) * s; Color::srgb(v.x, v.y, v.z) };
    for mut g in &mut fog {
        g.color = mix(f.color, b);
        g.falloff = FogFalloff::from_visibility_colors(f.visibility_m + (f.dust_visibility_m - f.visibility_m) * k, mix(f.extinction, 1.0), mix(f.inscattering, 1.0));
    }
    // Stars turn about the celestial pole (north, raised by the latitude). ponytail: solar day (15 deg/h), not sidereal.
    let pole = w::dir(d.clock.latitude_deg, 0.0);
    for mut s in &mut sky { s.rotation = Quat::from_axis_angle(pole, (15.0 * hour).to_radians()); }
}

/// Ambient light is authored for daylight (`ambient_day_brightness`). Scaled by the exposure drop from `daylight_ev100`,
/// it stays put by day and stops flooding the night. Under a storm both the ambient and the atmosphere's environment light are
/// dimmed by the sky light the storm columns leave (`Weather.storm.ambient`; the environment light's own intensity is read once).
fn ambient_follows_exposure(
    wx: Res<Weather>, mut global: ResMut<GlobalAmbientLight>, mut cams: Query<(&mut AmbientLight, &Exposure)>,
    mut env: Query<(Entity, &mut AtmosphereEnvironmentMapLight)>, mut base: Local<std::collections::HashMap<Entity, f32>>,
) {
    let s = |ev: f32| 2f32.powf((ev - wx.cfg.daylight_ev100).min(0.0));
    global.brightness = wx.cfg.ambient_day_brightness * s(w::curve(&wx.cfg.exposure, w::sun(&wx.cfg.clock, wx.hour).0)) * wx.storm.ambient;
    for (e, mut l) in &mut env {
        let i0 = *base.entry(e).or_insert(l.intensity);
        let i = i0 * wx.storm.ambient;
        if l.intensity != i { l.intensity = i; }
    }
    for (mut a, e) in &mut cams { a.brightness *= s(e.ev100); }
}

/// Stars only on cameras that draw the Atmosphere; without it nothing would attenuate them by day.
fn stars_follow_atmosphere(mut commands: Commands, wx: Res<Weather>, add: Query<Entity, (With<AtmosphereSettings>, Without<Skybox>)>, drop: Query<Entity, (With<Skybox>, Without<AtmosphereSettings>)>) {
    let Some(img) = &wx.stars else { return };
    for e in &add { commands.entity(e).insert(Skybox { image: Some(img.clone()), brightness: wx.cfg.stars.brightness, rotation: Quat::IDENTITY }); }
    for e in &drop { commands.entity(e).remove::<Skybox>(); }
}

/// Black cubemap with `count` single-texel stars, uniform over the sphere, brightness skewed so few are bright.
fn star_cubemap(st: &nephthene_core::Stars) -> Image {
    let n = st.face_px as usize;
    let mut data = vec![0u8; 6 * n * n * 4];
    for i in 0..data.len() / 4 { data[i * 4 + 3] = 255; }
    let mut h = st.seed.wrapping_mul(2654435761) | 1;
    let mut rnd = || { h ^= h << 13; h ^= h >> 17; h ^= h << 5; h as f32 / u32::MAX as f32 };
    for _ in 0..st.count {
        let (z, a) = (rnd() * 2.0 - 1.0, rnd() * std::f32::consts::TAU);
        let r = (1.0 - z * z).sqrt();
        let v = Vec3::new(r * a.cos(), z, r * a.sin());
        let (b, warm) = (rnd().powf(st.skew), rnd());
        let m = v.abs().max_element();
        // Face order +X -X +Y -Y +Z -Z, (s, t) per the cubemap convention.
        let (face, s, t) = if m == v.x.abs() { if v.x > 0.0 { (0, -v.z, -v.y) } else { (1, v.z, -v.y) } }
            else if m == v.y.abs() { if v.y > 0.0 { (2, v.x, v.z) } else { (3, v.x, -v.z) } }
            else if v.z > 0.0 { (4, v.x, -v.y) } else { (5, -v.x, -v.y) };
        let px = |c: f32| (((c / m + 1.0) * 0.5 * n as f32) as usize).min(n - 1);
        let o = (face * n * n + px(t) * n + px(s)) * 4;
        // ponytail: warm/cool tint ranges of a star are fixed.
        let c = Vec3::new(1.0, 0.92 + 0.08 * warm, 0.8 + 0.2 * (1.0 - warm)) * (st.floor + (1.0 - st.floor) * b);
        data[o..o + 3].copy_from_slice(&[(c.x * 255.0) as u8, (c.y * 255.0) as u8, (c.z * 255.0) as u8]);
    }
    let mut img = Image::new(Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 6 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}
