//! The one configuration struct. Every tunable of the weather system lives here: clock, sun and moon, sky medium, fog, wind,
//! clouds (march, light, temporal resolve), cloud shadows, rain-shaft pass, rain FX, storms, audio mapping.
//!
//! Load from JSON with [`Config::load`] / [`Config::from_json`]; every field has a default, so a file only names what it changes.
//! `Config::default().to_json()` prints the full reference file. All defaults are starting values copied from the game this
//! library was extracted from. They are UNTUNED: a perceptual first guess, not a recommendation.
//!
//! Compass: north = +Z, east = +X, azimuth clockwise from north.
use serde::{Deserialize, Serialize};

use crate::{audio, storm::StormCfg};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub clock: Clock,
    /// (sun elevation deg, ev100), elevation ascending. Linear between points, clamped at the ends.
    pub exposure: Vec<[f32; 2]>,
    /// The ev100 that daylight-authored ambient values were set at; ambient scales by 2^(ev100 - this) below it.
    pub daylight_ev100: f32,
    /// Ambient light brightness (cd/m^2) by day, before the exposure scaling. Bevy's own default is 80.
    pub ambient_day_brightness: f32,
    /// (sun elevation deg, multiplier on the fog colours): DistanceFog colour is not exposure-scaled, so without this the fog glows at night.
    pub fog_brightness: Vec<[f32; 2]>,
    pub fog: Fog,
    pub moon: Moon,
    pub stars: Stars,
    pub sky: Sky,
    pub wind: Wind,
    pub map: MapCfg,
    pub clouds: Clouds,
    pub resolve: Resolve,
    pub shafts: Shafts,
    /// Screen-space god rays toward the sun.
    pub rays: Rays,
    pub rain: RainCfg,
    pub storms: StormCfg,
    pub audio: audio::Cfg,
    /// Air at the surface: temperature, dew point, humidity, freezing level and snow line (ground fog forms on it).
    pub air: AirCfg,
    /// Climate: what a place is like (temperature offset, humidity, ground snow and wetness), a second map fixed to the world.
    pub climate: ClimateCfg,
    /// Orographic precipitation: rain and cloud from the wind over the terrain (a tile fixed to the terrain, combined where it is read).
    pub orographic: OroCfg,
    /// Terrain-following radiation fog: valley pools under a flat top and shallow mist in hollows (`fog` above is the distance haze).
    pub ground_fog: GroundFog,
    /// Tuning of the ticking systems (smoothing, rebuild thresholds).
    pub sim: Sim,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            clock: Clock::default(),
            exposure: vec![[-14.0, -1.0], [-8.0, 2.5], [-4.0, 6.0], [0.0, 8.5], [6.0, 11.0], [42.0, 13.0], [90.0, 13.5]],
            daylight_ev100: 13.0,
            ambient_day_brightness: 80.0,
            fog_brightness: vec![[-14.0, 0.01], [-4.0, 0.05], [0.0, 0.35], [10.0, 0.9], [20.0, 1.0]],
            fog: Fog::default(), moon: Moon::default(), stars: Stars::default(), sky: Sky::default(), wind: Wind::default(),
            map: MapCfg::default(), clouds: Clouds::default(), resolve: Resolve::default(), shafts: Shafts::default(),
            rays: Rays::default(),
            rain: RainCfg::default(), storms: StormCfg::default(), audio: audio::Cfg::default(), air: AirCfg::default(), climate: ClimateCfg::default(), orographic: OroCfg::default(), ground_fog: GroundFog::default(), sim: Sim::default(),
        }
    }
}

impl Config {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> { serde_json::from_str(s) }
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&s).map_err(|e| format!("{}: {e}", path.display()))
    }
    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).expect("config serialises") }

    /// Set one leaf by dotted path (`clouds.steps`) to a JSON value. On `Err` the config is unchanged.
    pub fn set_path(&mut self, path: &str, json: &str) -> Result<(), String> {
        let val: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("{path}: value {json} is not JSON: {e}"))?;
        let mut v = serde_json::to_value(&*self).map_err(|e| format!("{path}: {e}"))?;
        let mut cur = &mut v;
        for k in path.split('.') {
            cur = cur.get_mut(k).ok_or_else(|| format!("{path}: no such key {k}"))?;
        }
        *cur = val;
        *self = serde_json::from_value(v).map_err(|e| format!("{path}: {json} does not fit this field: {e}"))?;
        Ok(())
    }

    /// Every settable leaf of a default config as (dotted path, default value as JSON), sorted by path. Objects recurse; anything
    /// else (numbers, bools, strings, nulls, arrays) is a leaf.
    pub fn paths() -> Vec<(String, String)> {
        fn walk(prefix: &str, v: &serde_json::Value, out: &mut Vec<(String, String)>) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, c) in m {
                        let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                        walk(&p, c, out);
                    }
                }
                leaf => out.push((prefix.to_string(), leaf.to_string())),
            }
        }
        let mut out = Vec::new();
        walk("", &serde_json::to_value(Config::default()).expect("config serialises"), &mut out);
        out.sort();
        out
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Clock {
    pub start_hour: f32,
    /// Game minutes per real second. 0 freezes the clock.
    pub minutes_per_second: f32,
    pub latitude_deg: f32,
    pub day_of_year: f32,
    /// Declination amplitude, degrees (axial tilt).
    pub axial_tilt_deg: f32,
}
impl Default for Clock {
    fn default() -> Self { Clock { start_hour: 17.5, minutes_per_second: 0.25, latitude_deg: 35.0, day_of_year: 200.0, axial_tilt_deg: 23.44 } }
}

/// Visibility lerps toward `dust_visibility_m` and colours toward `dust_tint` with local dust.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Fog {
    pub visibility_m: f32, pub dust_visibility_m: f32, pub color: [f32; 3], pub extinction: [f32; 3], pub inscattering: [f32; 3], pub dust_tint: [f32; 3],
}
impl Default for Fog {
    fn default() -> Self {
        Fog { visibility_m: 9000.0, dust_visibility_m: 1500.0, color: [0.62, 0.70, 0.80], extinction: [0.70, 0.74, 0.80],
              inscattering: [0.80, 0.84, 0.92], dust_tint: [0.85, 0.66, 0.45] }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Moon {
    /// 0 new, 0.5 full, 1 new again.
    pub phase: f32,
    /// Illuminance at full moon, lux.
    pub full_lux: f32,
    pub angular_size_deg: f32,
    pub color: [f32; 3],
}
impl Default for Moon {
    fn default() -> Self { Moon { phase: 0.5, full_lux: 0.25, angular_size_deg: 0.52, color: [1.0, 0.95, 0.88] } }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Stars {
    pub count: u32, pub seed: u32,
    /// Skybox brightness, cd/m^2 for a full-white texel.
    pub brightness: f32,
    /// Cubemap face size (px).
    pub face_px: u32,
    /// Brightness skew exponent (higher = fewer bright stars) and the floor of a star's brightness.
    pub skew: f32, pub floor: f32,
}
impl Default for Stars {
    fn default() -> Self { Stars { count: 6000, seed: 7, brightness: 0.6, face_px: 1024, skew: 6.0, floor: 0.15 } }
}

/// Desert-like medium: earth Rayleigh + ozone, with the Mie (dust) term from here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Sky {
    pub mie_scattering: f32, pub mie_absorption: f32, pub mie_asymmetry: f32, pub mie_scale_height_km: f32,
    /// Ground albedo (linear RGB) of the planet under the atmosphere: lights the sky's multiple scattering and the clouds' ground bounce
    /// (their undersides take the ground's colour, e.g. warm over desert). Default 0.3 grey, Bevy's `Atmosphere::earth`; set it to the host's terrain.
    pub ground_albedo: [f32; 3],
    /// Replace Bevy's `render_sky.wesl` with a copy that shades per MSAA sample (Bevy 0.20.0 reads depth sample 0 for all samples,
    /// leaving a pale hairline at geometry edges). Off = Bevy's own.
    pub msaa_fix: bool,
    /// Terrain occludes the sun in the air: with a terrain `Ground`, the share of a view ray in the terrain's shadow loses its aerial
    /// in-scatter (the sun glow Bevy's aerial perspective puts on a ridge face with the sun behind it), all but `occlusion_keep` of it
    /// (the multiple-scattered share the shadow does not block), sampled at `occlusion_steps` points. Off = Bevy's own (test red arm).
    pub sun_occlusion: bool, pub occlusion_keep: f32, pub occlusion_steps: u32,
    /// Clouds shadow the air too (god rays): with sun_occlusion on and clouds drawn, the share of a view ray in the cloud shadow cookie (below clouds.bottom_m) also loses its aerial sun in-scatter, all but occlusion_keep; sky pixels are marched to clouds.shadow_half_m. Off = terrain only (test red arm). Default on, untuned.
    pub cloud_shafts: bool,
    /// Test switch (red arm of G34's over-darkening budget): true = the cloud-shaft correction ignores the clouds drawn over a pixel, so it darkens cloud and the sky behind it (the bug it guards). Default false.
    pub cloud_shafts_ignore_clouds: bool,
    /// Test switch (red arm of G42): true = the correction subtracts the shadowed share of the aerial in-scatter whatever the pixel
    /// holds. A surface that writes no depth (alpha-blended glass, a backdrop) hides most of that in-scatter, so the subtraction went
    /// negative behind it: black and red cloud-shaped cut-outs in window glass. false (default) = the removal is bounded by the pixel:
    /// X min(1, scene / aerial) per channel, so an opaque pixel (which holds the full in-scatter) keeps the whole correction and glass
    /// keeps only its share.
    pub cloud_shafts_unbounded: bool,
    /// Test switch (red arm of G43's ceiling half): true = a cloud behind a surface (farther than it) still masks the surface's
    /// correction, so the sky's cloud outline is printed on near geometry (a ceiling under broken cloud). false (default) = only cloud
    /// whose front is nearer than the surface counts.
    pub cloud_shafts_mask_behind: bool,
    /// Scene geometry shadows the air: the sun's shadow cascades join the terrain and the cloud cookie in the air's shadow, so the air
    /// inside a building (sun behind its walls) loses its sun in-scatter (the forward Mie glow on an interior wall). Needs a
    /// shadow-casting sun. false = terrain and clouds only (test red arm of G43's wall half).
    pub scene_shadow: bool,
}
impl Default for Sky {
    fn default() -> Self {
        Sky { mie_scattering: 8.0e-6, mie_absorption: 2.0e-6, mie_asymmetry: 0.8, mie_scale_height_km: 1.6, ground_albedo: [0.3, 0.3, 0.3], msaa_fix: true, sun_occlusion: true, occlusion_keep: 0.2, occlusion_steps: 8, cloud_shafts: true, cloud_shafts_ignore_clouds: false, cloud_shafts_unbounded: false, cloud_shafts_mask_behind: false, scene_shadow: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Wind {
    /// Compass direction the wind blows FROM.
    pub from_deg: f32, pub speed_mps: f32,
    /// Gust amplitude as a fraction of speed, and the gust period (s).
    pub gust: f32, pub gust_period_s: f32,
    /// Second gust sine: frequency ratio (incommensurate with the first), its phase, and the two weights.
    pub gust_ratio: f32, pub gust_phase: f32, pub gust_weights: [f32; 2],
}
impl Default for Wind {
    fn default() -> Self { Wind { from_deg: 225.0, speed_mps: 6.0, gust: 0.5, gust_period_s: 9.0, gust_ratio: 2.618, gust_phase: 1.3, gust_weights: [0.6, 0.4] } }
}

/// Where the weather map sits in the world. Map coordinates = world (x, z) + `world_offset_m`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MapCfg {
    pub world_offset_m: [f32; 2],
    /// Weather map used when no PNG is supplied: a built-in procedural map of this size (px) and extent (m, square, centred on the offset).
    pub default_px: u32, pub default_extent_m: f32,
    /// Built-in map values: mean coverage and its swing, precip blob strength, cloud type, dust.
    pub default_coverage: f32, pub default_coverage_swing: f32, pub default_precip: f32, pub default_type: f32, pub default_dust: f32,
    /// Built-in map shape: the coverage swell is sin(2 pi cycles.x u + phase.x) sin(2 pi cycles.y v + phase.y) over the map (u, v in
    /// 0..1); whole cycles make the map tile (needed by `wrap`). The rain blob: centre (u, v) and radius (fraction of the map).
    pub default_cycles: [f32; 2], pub default_phase: [f32; 2], pub default_blob: [f32; 3],
    /// Share of a tileable fBm field in the built-in map's coverage swell: swell = mix(sine product, field, default_noise). The field is
    /// rank-equalised to uniform -1..1, so `default_coverage_swing` is its true half-range. 0 = the sine product alone (the look before).
    /// Untuned.
    pub default_noise: f32,
    /// Lattice cells of the fBm field's first octave across the built-in map (whole cells, so the field tiles). The look before has no
    /// field, so this does nothing at the default. Untuned.
    pub default_noise_cells: u32,
    /// Octaves of the fBm field for the built-in map. The look before has no field, so this does nothing at the default. Untuned.
    pub default_noise_octaves: u32,
    /// Domain warp of the built-in map's fBm field, in first-octave cells: 0 = no warp (the look before). Untuned.
    pub default_noise_warp: f32,
    /// Seed of the built-in map's fBm field. The look before has no field, so this does nothing at the default. Untuned.
    pub default_noise_seed: u32,
    /// Advection: the map moves downwind at `advect` x the mean wind (gusts never move it), on the game clock (frozen when the
    /// clock is). 0 = the map stays put: the weather is fixed to the ground and only the cloud noise drifts through it (the old
    /// behaviour); 1 = the weather rides the wind. Untuned.
    pub advect: f32,
    /// Repeat the map past its edges instead of holding the edge texels (an advected map otherwise runs out of weather). Wants a
    /// tileable map: the built-in one tiles while `default_cycles` are whole numbers. Excludes `clouds.background`.
    pub wrap: bool,
    /// How far the weather has moved downwind at start (m, world XZ); a host restoring a saved game sets it. Map coordinates =
    /// world + `world_offset_m` - shift.
    pub start_shift_m: [f32; 2],
    /// Test red arm: the clouds keep the unshifted map while the weather here moves with it (clouds and rain disagree).
    pub static_gpu: bool,
    /// Cloud cover through the day and the year, over the map (off by default).
    pub cover_cycle: CoverCycle,
}

/// Cloud cover through the day and the year (`nephthene_core::cycle`, docs/weather_map.md). The coverage read from the map, with the
/// terrain's share, is multiplied by `table`(time of year, hour) / `reference` and clamped to 1. `clouds.coverage_override` and storm
/// cells are not scaled.
/// `table` has one row per equal part of the year, the first part starting on day 1 (12 rows are months), and each row has one value
/// per entry of `hours`. Values are linear between the middles of the parts and between the hours, round the year and round midnight.
/// `reference` is the map coverage of the place the table describes: the table then holds that place's mean cover as measured
/// (a station's sky cover by month and hour), that place gets it, and every other place keeps its ratio to it. With `reference` 1
/// the table is the multiplier itself. Off, or with an empty table, the map is left as it is. No default table: untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CoverCycle {
    pub enabled: bool,
    /// Hours of the day the columns of `table` stand at: ascending, within 0..24.
    pub hours: Vec<f32>,
    pub table: Vec<Vec<f32>>,
    pub reference: f32,
}
impl Default for CoverCycle {
    fn default() -> Self { CoverCycle { enabled: false, hours: Vec::new(), table: Vec::new(), reference: 1.0 } }
}
impl Default for MapCfg {
    fn default() -> Self {
        MapCfg { world_offset_m: [0.0, 0.0], default_px: 64, default_extent_m: 200_000.0, default_coverage: 0.45, default_coverage_swing: 0.2,
                 default_precip: 0.0, default_type: 0.6, default_dust: 0.1, default_cycles: [1.0, 1.0], default_phase: [0.4, 1.1],
                 default_blob: [0.7, 0.3, 0.25], default_noise: 0.0, default_noise_cells: 8, default_noise_octaves: 4,
                 default_noise_warp: 0.0, default_noise_seed: 1, advect: 1.0, wrap: true, start_shift_m: [0.0, 0.0], static_gpu: false,
                 cover_cycle: CoverCycle::default() }
    }
}

/// Cloud layer: heights above the ground (m), noise tiles in metres, extinction per metre at density 1.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Clouds {
    pub bottom_m: f32, pub top_m: f32, pub base_tile_m: f32, pub detail_tile_m: f32, pub detail_strength: f32,
    /// Second base-noise scale (m, rotated against the first so no period shows), relative coverage variation from noise (0..1), curl-like detail warp (m).
    pub base_tile2_m: f32, pub coverage_var: f32, pub curl_m: f32,
    pub extinction: f32, pub ambient_scale: f32,
    /// Eye-march steps (up to `horizon_step_boost` x near the horizon).
    pub steps: u32,
    /// The light march's far segment (`light_far_m`) is one tap at a random place in its middle half. Near a cloud edge that tap hits or
    /// misses the cloud, so the light is bimodal from pixel to pixel and a dozen averaged visits leave a speckled patch (a dark blotch at a
    /// gap beside the sun, strong density ramps). This many taps, stratified over the segment, average the hits within one visit.
    /// 1 = the one tap as before. Untuned; the default keeps the look before.
    pub light_far_taps: u32,
    /// The composite treats a resolved cloud opacity at or above this as 1. The sun disc's HDR light is some 1e5 times the sky's, so
    /// even 1e-3 of it showing through opaque cloud saturates white pixels. The resolved opacity over opaque cloud sits below 1 (measured:
    /// 0.999 still shows the disc, 0.99 hides it; an f16 running mean stalls within 2^-12 / temporal_alpha of 1), and the march itself
    /// stops at a transmittance of 0.01 (opacity 0.99).
    /// 1 = only an opacity of exactly 1 hides the disc, as before. Untuned; the default keeps the look before.
    pub opaque_alpha: f32,
    pub light_first_m: f32, pub light_far_m: f32, pub max_distance_m: f32, pub wind_scale: f32,
    pub light_gain: f32, pub shoulder: f32, pub shoulder_limit: f32,
    /// March-buffer scale (1.0 = full resolution).
    pub render_scale: f32,
    /// History blend of the temporal resolve (1.0 = no history at all).
    pub temporal_alpha: f32,
    /// Cloud shadow cookie: map resolution (px), half-width of the covered ground (m), light-march samples through the layer,
    /// redraw bands (one per frame), extinction multiplier on the shadow (1 = the sky's extinction), metres per slant sample, sample cap.
    pub shadow_res: u32, pub shadow_half_m: f32, pub shadow_samples: u32, pub shadow_every: u32, pub shadow_strength: f32,
    pub shadow_step_m: f32, pub shadow_samples_max: u32,
    /// Cookie present pass: blend the two latest finished cookies across each redraw cycle (false = the cookie steps once per cycle, the test red arm), and the tent filter radius in cookie texels (0 = off; 1.0 untuned).
    pub shadow_blend: bool, pub shadow_soft_px: f32,
    /// Far cloud-shadow cookie (docs/plans/far_shadows.md): half-width (m) of a second, coarse cookie that covers the far terrain the near one
    /// (`shadow_half_m`) does not reach; 0 = off, as before. Its resolution (px, a startup leaf), the frames of its redraw cycle (one band per
    /// frame), the share of a surface's colour that is direct sun (the fog pass takes that share away where the far cookie shadows it), and the
    /// outer share of the near cookie's half-width over which the far cookie fades in. Untuned; the defaults keep the look before (off).
    pub shadow_far_m: f32, pub shadow_far_res: u32, pub shadow_far_every: u32, pub shadow_far_direct: f32, pub shadow_far_blend: f32,
    /// Where the far cookie shades a surface: false = the fog's half-resolution march subtracts a share of the scene colour (before); true = the
    /// full-resolution composite takes that share off each pixel's own colour from the pixel's own depth, so a shadow edge or a ridge does not step
    /// with the half-resolution texels or go black. Untuned; off = before.
    pub shadow_far_full_res: bool,
    /// Resolve update division (1, 2 or 4): the march covers 1 pixel in div x div per frame (HZD). 1 = every pixel every frame (reference, ~16x the march cost of 4).
    pub update_div: u32,
    /// Storm towers: curve of (cloud type 0..1, tower depth m), piecewise-linear; at most 4 stops; empty = the flat layer.
    pub tower_depth_m: Vec<[f32; 2]>,
    /// Coverage, precip, cloud type used outside the weather map's extent; None = the map's edge clamp.
    pub background: Option<[f32; 3]>,
    /// Rain-shaft pass strength (0 = off).
    pub shaft_scale: f32,
    /// Draw the cloud dome at all (off = frame-time baseline).
    pub enabled: bool,
    /// Replace the map's coverage everywhere (0..1); None = the map.
    pub coverage_override: Option<f32>,
    /// Probe output instead of the look: 0 off, 1 exposed max channel, 2 direct light, 3 sky ambient, 4 cloud alpha, 5 cloud depth, 6 altitude where the transmittance first falls to 0.5 (0 the layer's base, 1 its top; 0 where it never does),
    /// 7 terrain contact: the shell density of the last sample before the ray entered the terrain (0 where it never does), 8 cloud alpha
    /// as 4 but drawn over the terrain too (near 0 on bare ground, a faint floor of about 0.006 linear; 4 shows the terrain where there is no cloud). 7 and 8 cover the terrain.
    pub debug_view: u32,
    /// Print GPU pass timings every 60 frames (needs TIMESTAMP_QUERY): PASSMS and FOGMS. Their readback blocks the CPU each frame, and on
    /// Metal a span runs from the frame's start to the pass's end (see src/timing.rs); measure cost with frame_timing.
    pub pass_timing: bool,
    /// Print FRAMEMS every 60 frames: the frame's GPU span and wall time, read back without blocking. Read with clouds off too. A
    /// feature's cost is the difference between a run with it and one without (tests/cost.rs).
    pub frame_timing: bool,
    /// The air's transmittance between the eye and a cloud or rain shaft integrates the medium's density along the path (8 samples).
    /// Test switch (red arm): false uses Bevy's LUT ratio, which breaks on long grazing rays at the horizon (black-and-white speckle
    /// on distant clouds).
    pub air_guard: bool,
    /// Clouds meet the terrain: the cloud composite writes the cloud front's depth, so a cloud in front of terrain covers it and terrain
    /// in front of a cloud hides it, and the march runs below the horizon up to the ground and ends where the ray enters the terrain
    /// (the ground height grid). Test switch (red arm): false draws clouds on sky samples only and marches through the terrain.
    pub over_terrain: bool,
    /// The composite's depth test takes the nearest cloud front over the 3x3 march texels around the pixel. The march writes one
    /// pixel per 4x4 block each frame (update_div), so a single texel's depth is whichever pixel was marched: on a ridge it is the
    /// cloud behind the mountain for half the block, and that cloud's depth test then passes or fails per block, drawing clouds
    /// over the mountain in 8 px steps. Test switch (red arm): false reads the one texel under the pixel.
    pub depth_nearest: bool,
    /// A storm sample's opacity uses the step the march actually takes (ds in the storm interval, dt in the shell). Test switch (red
    /// arm): false uses the shell step dt for storm samples too, which is negative on rays whose shell interval is empty (the cloud
    /// base beyond max_distance, just above the horizon from low cameras): transmittance above 1, a white strip with black dots on
    /// the horizon under distant storm cells.
    pub storm_step_opacity: bool,
    /// The density lookup stops as soon as the result is known to be zero (above the cloud type's profile, or the first base-noise
    /// tap already under the coverage threshold), and a lit sample reuses its own un-eroded density instead of looking it up again.
    /// Same pixels, fewer texture taps. Test switch (red arm of the cost gate): false takes every tap, as before.
    pub skip_empty: bool,
    /// The light march (sun and moon toward a lit sample) erodes the base density by the detail's mean, as the shadow pass does, instead
    /// of reading it un-eroded. Off by default (untuned; the look is unchanged): an eroded edge then sits on a body the light march sees
    /// as dense, so the sun is used up before it reaches the edge and there is no bright rim toward the sun. On: no extra texture taps.
    pub light_mean_erode: bool,
    /// Coverage is the vertical cloud fraction: a column holds cloud only where the base shape at one reference level (the middle of
    /// the type's full-density band) passes the coverage threshold, and nowhere denser than there. Off by default (the look is
    /// unchanged; on, clouds are pillar-sided while the camera turns, docs/bugs.md); false (red arm of the coverage gate) thresholds every voxel of the 3D base shape on its own, so a column through the layer crosses several unrelated noise cells
    /// and far more of them hold cloud than the coverage asks for.
    pub column_cover: bool,
    /// With `column_cover` on: how far the column's cap falls away from the reference level, in units of the base shape, per layer
    /// depth of distance (0 = the cap is the same at every height, today's rule, whose footprint has vertical walls). Above 0 the
    /// footprint shrinks linearly up and down from the reference level, so the walls lean into domes and bowls; the reference level
    /// itself is untouched, so the vertical cloud fraction stays the coverage. Off by default (untuned).
    pub column_taper: f32,
    /// Terrain lifts the cloud base: where the ground (the height grid) rises above `bottom_m`, the layer's local base is `bottom_m` +
    /// this x (ground - `bottom_m`), and the cloud type's profile restarts from there, so cloud climbs a slope and caps a crest instead of
    /// the rock cutting a flat layer. 0 = off (the flat layer), 1 = the base sits on the ground. Untuned; off keeps the look.
    pub terrain_lift: f32,
    /// Soft skirt: cloud density fades to 0 over this height (m) above the ground, so cloud meeting a slope touches it instead of ending
    /// in a hard cut where the march enters the rock. 0 = off. Untuned; off keeps the look.
    pub terrain_skirt_m: f32,
    /// Look constants that were shader literals.
    pub look: CloudLook,
    /// Fewer march steps and less detail toward the screen edges (off by default).
    pub edge_lod: EdgeLod,
    /// Distant cloud LOD: past `start_m` the march takes a few long steps without detail instead of the horizon-boosted full march.
    pub far_lod: FarLod,
    /// How the cloud field is organised: mixed cloud types, cloud streets along the wind (off by default).
    pub formation: Formation,
    /// Flat poster clouds: a hard silhouette and flat tones from the sun's share of the light (off by default).
    pub poster: Poster,
    /// A thin high cloud layer above the cumulus, for parallax and depth (off by default).
    pub high: HighLayer,
    /// The layer's base and depth through the day and the year, instead of `bottom_m` and `top_m` (off by default).
    pub layer_cycle: LayerCycle,
    /// Procedural noise textures.
    pub noise: CloudNoise,
}
impl Default for Clouds {
    fn default() -> Self {
        Clouds {
            bottom_m: 1500.0, top_m: 6000.0, base_tile_m: 11000.0, detail_tile_m: 400.0, detail_strength: 0.6,
            base_tile2_m: 4300.0, coverage_var: 0.5, curl_m: 120.0, extinction: 0.04, ambient_scale: 1.0, steps: 72,
            light_far_taps: 1, opaque_alpha: 1.0, light_first_m: 25.0, light_far_m: 1500.0, max_distance_m: 90000.0, wind_scale: 1.0, light_gain: 2.0, shoulder: 1.0, shoulder_limit: 1.7,
            render_scale: 0.5, temporal_alpha: 0.1, shadow_res: 512, shadow_half_m: 10000.0, shadow_samples: 10, shadow_every: 4, shadow_strength: 1.0,
            shadow_step_m: 120.0, shadow_samples_max: 48, shadow_blend: true, shadow_soft_px: 1.0, shadow_far_m: 0.0, shadow_far_res: 512, shadow_far_every: 8, shadow_far_direct: 0.8, shadow_far_blend: 0.2, shadow_far_full_res: false, update_div: 4, tower_depth_m: vec![], background: None, shaft_scale: 1.0,
            enabled: true, coverage_override: None, debug_view: 0, pass_timing: false, frame_timing: false, air_guard: true, over_terrain: true, depth_nearest: true, storm_step_opacity: true, skip_empty: true, light_mean_erode: false, column_cover: false, column_taper: 0.0,
            terrain_lift: 0.0, terrain_skirt_m: 0.0,
            look: CloudLook::default(), edge_lod: EdgeLod::default(), far_lod: FarLod::default(), formation: Formation::default(), poster: Poster::default(), high: HighLayer::default(), layer_cycle: LayerCycle::default(), noise: CloudNoise::default(),
        }
    }
}

/// Cloud look constants, formerly literals in the shaders. All untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CloudLook {
    /// Detail erosion eats the thin edge, so the visible fraction falls below coverage; the base threshold widens by this factor.
    pub cov_boost: f32,
    /// Tower noise: altitude squash when sampling the base shape, and the share of unsquashed noise in the surface.
    pub tower_vsq: f32, pub tower_billow: f32,
    /// Where the map's edge blends into `background`, as a fraction of the map size.
    pub background_blend: f32,
    /// The coverage-variation noise is sampled at base_tile_m x this.
    pub vary_tile_mul: f32,
    /// Up to this many times the steps near the horizon, fading to 1x by `horizon_step_y` (ray y).
    pub horizon_step_boost: f32, pub horizon_step_y: f32,
    /// Empty steps after which the adaptive march goes cheap again.
    pub cheap_empty_steps: u32,
    /// Sky and ground light are dimmed inside the cloud: each by exp(-ambient_occlusion x the sample's extinction x the distance to the
    /// cloud type's profile top (sky light) or to the layer's base (ground bounce)), as if the cloud above and below were as dense as
    /// the sample (Hillaire 2016, the ambient term, with a plain exponential). Cores and thick bases go dark, thin edges stay bright, so
    /// a cloud reads as a solid body. The factor stands for multiple scattering: 1 = single-scattering dark. 0 = off (the look before).
    pub ambient_occlusion: f32,
    /// Scattering octaves of the sun's light in the cloud march (Wrenninge 2013, Hillaire 2016). Untuned; the default keeps the look before.
    pub ms_octaves: u32,
    /// Per octave, the energy kept (multiplied in once per octave). Untuned; the default keeps the look before.
    pub ms_a: f32,
    /// Per octave, the optical depth kept (multiplied in once per octave). Untuned; the default keeps the look before.
    pub ms_b: f32,
    /// Per octave, the phase anisotropy kept (multiplied in once per octave). Untuned; the default keeps the look before.
    pub ms_c: f32,
    /// Diffuse fill added to the scattered sunlight: ms_fill x (1 / 4 pi) / (1 + ms_k x the light march's optical depth). That is the
    /// transmittance of a slab that scatters without absorbing (two-stream, Meador & Weaver 1980), the light the octaves lose deep in the
    /// cloud. 0 = off, 1 = physical. Untuned; the default keeps the look before.
    pub ms_fill: f32,
    /// The slab's 0.75 x (1 - g), for cloud droplets g = 0.85. Untuned; the default keeps the look before.
    pub ms_k: f32,
    /// Cloud density after the coverage threshold is multiplied by this and clamped to 1: a steeper ramp from the edge inward, crisper
    /// outlines. 1 = off. Untuned; the default keeps the look before.
    pub edge_gain: f32,
    /// Density at the top of the cloud type's profile relative to the base (linear in height between); cumulus is densest at the top.
    /// 1 = off. Untuned; the default keeps the look before.
    pub density_top: f32,
    /// Height fraction over which density rises from the layer base, for stratiform cloud (type 0 or 1) and cumuliform cloud (type 0.5).
    /// Untuned; the default keeps the look before.
    pub base_rise: [f32; 2],
    /// The fade toward the type's profile top starts at this fraction of it, stratiform and cumuliform. Untuned; the default keeps the look before.
    pub top_fade: [f32; 2],
    /// The base shape is eroded by its own Worley octaves (the base tile's G, B, A channels), carving billows into the cloud body (Schneider
    /// 2015). 0 = off; keep under 1. Untuned; the default keeps the look before.
    pub base_erode: f32,
    /// Dual Henyey-Greenstein phase function, forward lobe. The rain-shaft pass uses it too. Untuned; the default keeps the look before.
    pub phase_g_fwd: f32,
    /// Dual Henyey-Greenstein phase function, back lobe. The rain-shaft pass uses it too. Untuned; the default keeps the look before.
    pub phase_g_back: f32,
    /// Dual Henyey-Greenstein phase function, share of the back lobe. The rain-shaft pass uses it too. Untuned; the default keeps the look before.
    pub phase_back_mix: f32,
    /// The sky's ambient light under thick cloud is divided by 1 + ambient_cover x the optical depth from the sample up to the top of its
    /// column's profile (extinction x un-eroded density x metres); the ground bounce is divided by the same factor over the whole column
    /// (the ground lies in the cloud's shadow), and the sky/ground weight runs over the cloud's own profile. Diffuse transmission through a non-absorbing slab
    /// is 1 / (1 + 0.75 (1 - g) od) in the two-stream approximation (Meador & Weaver 1980; Bohren 1987), so this stands for 0.75 (1 - g)
    /// (0.11 for g = 0.85). Bases go dark and grey. 0 = off. Untuned; the default keeps the look before.
    pub ambient_cover: f32,
    /// Ambient occlusion (`ambient_occlusion`) takes the sample's density as the density of the cloud above and below it. The eroded
    /// density jumps between 0 and 1 inside one eye-march step (detail finer than the step), and the occlusion is exponential in it, so
    /// the jitter average of a coarse march keeps a bias that follows the detail: ripple bands in the bases. With this above 0 the
    /// occlusion reads the density before the detail erosion, capped at this value (the occlusion of a dense body saturates anyway, and
    /// the cap bounds how fast it can change between samples). 0 = off, the eroded density as before. Untuned; the default keeps the look before.
    pub ambient_density_cap: f32,
    /// Scale on the aerial in-scatter the march adds in front of a cloud sample (not on the air's transmittance). A look knob for hosts
    /// whose cloud bases should read neutral grey rather than navy: the 1.5-2 km of air before a base lends it about a third of its
    /// light, blue. Physically that air is there. 1 = the in-scatter as before. Untuned; the default keeps the look before.
    pub air_scale: f32,
    /// Distance (m) at which the in-scatter scale `air_scale` is back to 1: it rises smoothly from `air_scale` at 0.25 of this to 1 at this, by the
    /// cloud's distance, so far clouds keep the haze that makes them soft and pale while near bases stay neutral. 0 = `air_scale` at every
    /// distance, as before. Untuned; the default keeps the look before.
    pub air_scale_far_m: f32,
    /// Added to the noise level of detail (log2 of the sample's footprint over the voxel size) when `clouds.noise.mips` is on: above 0
    /// blurs the far detail more, below 0 less. Without mips the textures have one level and this does nothing. Untuned; the default keeps the look before.
    pub lod_bias: f32,
    /// The first N of the light march's 6 segments run the detail erosion, so cloud bumps shade each other: relief inside the outline.
    /// 0 = off (the look before), at most 6. Untuned.
    pub light_detail_samples: u32,
    /// With `base_erode` above 0, the base shape is eroded by the Worley octaves of a separate base-tile tap at this tile size (m), so the
    /// billows' size is set apart from the clouds' size; the erosion fades out toward the cloud base (flat bases). 0 = the base taps' own
    /// channels (the look before). Untuned.
    pub billow_tile_m: f32,
    /// Visibility cones: the ambient light of a cloud sample reads the real cloud around it. Points along the vertical at 1/8, 1/4, 1/2 and
    /// 1 of this distance (m) above the sample (an octave-spaced cone, equal weights, read at coarser noise levels the farther they are) give
    /// the cover above, and the first two below give the cover below; `sky_cone_k` and `ground_cone_k` turn them into dimming of the sky
    /// light and of the ground bounce. 0 = off. Untuned; the default keeps the look before.
    pub sky_cone_m: f32,
    /// How many of the four points above are read (1..4; the nearest first). Untuned; the default keeps the look before.
    pub sky_cone_taps: u32,
    /// Sky light scaled by exp(-sky_cone_k x cover above). 0 = the sky part off: seen from outside, a cloud's visible surface mostly has open
    /// sky above it, so this part shows little (docs/bugs.md 2026-12-13). Untuned; the default keeps the look before.
    pub sky_cone_k: f32,
    /// Ground bounce scaled by exp(-ground_cone_k x cover below): an underside over a lower lobe gets less bounce, so undersides are
    /// modelled instead of one flat tone. 0 = off. Untuned; the default keeps the look before.
    pub ground_cone_k: f32,
}
impl Default for CloudLook {
    fn default() -> Self {
        CloudLook { cov_boost: 1.5, tower_vsq: 0.3, tower_billow: 0.5, background_blend: 0.05, vary_tile_mul: 2.3,
                    horizon_step_boost: 3.0, horizon_step_y: 0.5, cheap_empty_steps: 6, ambient_occlusion: 0.0,
                    ms_octaves: 3, ms_a: 0.5, ms_b: 0.5, ms_c: 0.5, ms_fill: 0.0, ms_k: 0.11, edge_gain: 1.0, density_top: 1.0,
                    base_rise: [0.03, 0.07], top_fade: [0.75, 0.25], base_erode: 0.0, phase_g_fwd: 0.8, phase_g_back: -0.3, phase_back_mix: 0.3, ambient_cover: 0.0, ambient_density_cap: 0.0, air_scale: 1.0, air_scale_far_m: 0.0, lod_bias: 0.0, light_detail_samples: 0, billow_tile_m: 0.0,
                    sky_cone_m: 0.0, sky_cone_taps: 4, sky_cone_k: 0.0, ground_cone_k: 0.0 }
    }
}

/// Cloud edge LOD: toward the screen edges the eye march takes fewer steps and a dithered share of the rays skips the detail erosion
/// (the temporal resolve averages the dither). A rectilinear view spends more pixels per degree at the edges, so they show the loss least.
/// Radii are in screen units: x and y each run -1..1 across the render, so 1 is the middle of a side and the corners are about 1.41.
/// Off by default (the look is unchanged); every value untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct EdgeLod {
    pub enabled: bool,
    /// Step reduction starts at radius `r0` and is full at `r1` (smoothstep; want r0 < r1).
    pub r0: f32, pub r1: f32,
    /// Eye-march step multiplier at full reduction (0 < step_scale <= 1; 1 = no step reduction).
    pub step_scale: f32,
    /// Share of rays without detail erosion: 0 inside `detail_r0`, all of them past `detail_r1` (smoothstep; want detail_r0 < detail_r1).
    pub detail_r0: f32, pub detail_r1: f32,
}
impl Default for EdgeLod {
    fn default() -> Self { EdgeLod { enabled: false, r0: 0.5, r1: 1.2, step_scale: 0.5, detail_r0: 0.8, detail_r1: 1.2 } }
}

/// Distant cloud LOD. A ray marches the cloud shell unchanged (same steps, same detail) up to `start_m`, then crosses the rest of the
/// shell in `samples` long steps (detail erosion only with `detail`; never the cheap empty-space mode). The march's cost is its step count,
/// not its distance (measured 2026-11-09: max_distance_m 30 km did not save, the horizon step boost off saved half), and low rays take
/// the most steps (up to `look.horizon_step_boost` x) over the longest paths, so the saving is the far steps replaced. Pixels whose
/// rays end before `start_m` (opaque near cloud) match the full march; see-through near cloud shows the changed far cloud behind it. Off by default (the look is unchanged); every value untuned. Measured 2026-11-09
/// (M5 Max, 1080p, coverage 0.6): 10 km saves 42% of the clouds' cost for a mean change of 0.35 levels (p99 7); 5 km saves 70% but
/// moves the far band by p99 22-45 levels; `detail` costs nothing measurable and does not reduce the change at 10 km.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FarLod {
    pub enabled: bool,
    /// Ray distance (m) where the far steps begin. 1e9 = never (the red arm: the full march).
    pub start_m: f32,
    /// Long steps across the far part of the shell (>= 1).
    pub samples: u32,
    /// The far steps keep the detail erosion (false: base shape only, cheaper, softer far edges).
    pub detail: bool,
    /// The far steps begin only where the ray is above the terrain grid's highest point (rays that stay below it never take them). The march
    /// tests the terrain only at its samples, so a long step jumped over a ridge: cloud behind the ridge was drawn over it, cut into 8 px
    /// blocks by the composite's per-texel depth (docs/bugs.md 2026-11-22). false = the old start (test red arm, G87).
    pub past_terrain: bool,
}
impl Default for FarLod {
    fn default() -> Self { FarLod { enabled: false, start_m: 10000.0, samples: 8, detail: false, past_terrain: true } }
}

/// How the cloud field is organised. A real sky is not one noise at one size: cloud types mix (small flat cumulus beside taller ones),
/// and convection under wind lines up in rows (cloud streets), which the eye reads as lines running to a vanishing point. Everything
/// here is off by default (the look is unchanged); every value untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Formation {
    /// The cloud type (the map's B channel: the density-height profile, so the top height) varies by +- this with the coverage-variation
    /// noise: denser clusters grow taller, sparse ones stay low and flat. 0 = one type everywhere the map says so.
    pub type_var: f32,
    /// Cloud streets: the coverage is multiplied by 1 + streets x cos across the mean wind, so clouds gather in rows along it. 0 = off.
    pub streets: f32,
    /// Distance between rows (m).
    pub street_m: f32,
    /// The base shape is stretched along the wind by this factor (1 = round clouds; rows of elongated clouds above 1).
    pub street_stretch: f32,
    /// How far the coverage-variation noise bends the rows, in row spacings (0 = ruler-straight rows).
    pub street_wobble: f32,
}
impl Default for Formation {
    fn default() -> Self { Formation { type_var: 0.0, streets: 0.0, street_m: 6000.0, street_stretch: 1.0, street_wobble: 0.5 } }
}

/// Flat poster clouds, for a host's painted look. The march then writes, in place of the cloud's light, the sun and moon's share of it
/// (direct over direct plus sky ambient, by luminance), premultiplied by the opacity like the light, so the temporal resolve averages
/// it with the opacity and both stay as steady as the shipped clouds. The composite thresholds the resolved opacity at full resolution
/// (`edge`) with an edge ramp `aa_px` screen pixels wide, so the silhouette is hard yet smooth: thresholding the noisy single-frame
/// march would crawl and boil. Colour: `vec3(lit share)`, from `poster_color` in clouds_composite.wesl, which a host replaces in the
/// shader text to paint its own tones. Read every frame. Off by default (the look is unchanged); every value untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Poster {
    pub enabled: bool,
    /// Resolved opacity at the silhouette (0..1).
    pub edge: f32,
    /// Width of the silhouette's ramp in screen pixels (> 0).
    pub aa_px: f32,
    /// The lit share is averaged over four bilinear taps this many resolved-buffer texels out (0 = the one texel): each texel keeps
    /// light-march noise, which a host's tone boundary would show as grain.
    pub lit_blur: f32,
}
impl Default for Poster {
    fn default() -> Self { Poster { enabled: false, edge: 0.5, aa_px: 1.0, lit_blur: 1.0 } }
}

/// A thin high cloud layer (cirrus streaks or altocumulus cells) on a spherical shell above the cumulus, for parallax and depth
/// (Hogfeldt 2016; Bauer 2019). One 2D tileable field built at startup (`high_layer::field`), lit like the cumulus (the same phase, the sun's
/// colour through the transmittance LUT, plus the sky ambient) and drawn in the composite pass behind the cumulus: its light times the cumulus's
/// remaining transmittance (its own `gain` on the sun's light, not the cumulus's `light_gain`). It casts no shadow, on the ground or on the cumulus. Read every frame. Off by default (the pixels are unchanged);
/// every value untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HighLayer {
    pub enabled: bool,
    /// Shell altitude above the ground (m); above `clouds.top_m` and the camera.
    pub alt_m: f32,
    /// Tile edge in world metres: the pattern repeats at this period. The new field's feature sizes (strands 2-10 km, cells 300-1000 m) are set for
    /// `high_layer::TILE_M` (60000, the default) and scale with this value.
    pub tile_m: f32,
    /// Fraction of the sky the field covers (0..1).
    pub coverage: f32,
    /// Optical depth looking straight up through the densest part of the field; the slant path scales it by 1 / cos(zenith).
    pub optical_depth: f32,
    /// Multiplies the cumulus's drift (clouds.wind_scale x the wind), so the layer moves at another speed.
    pub wind_scale: f32,
    /// 0 = cirrus (strands in patches, their direction turning slowly), 1 = altocumulus (rows or a mackerel pattern of small cells with gaps); between mixes the fields.
    pub mode: f32,
    /// `legacy_field` only: cirrus streak length over width along the wind (1 = no stretch); fades out toward mode 1.
    pub stretch: f32,
    /// Multiplies the sun's and moon's light on the sheet (the cumulus's `clouds.light_gain` is not used: that one is set for thick cloud and
    /// would blow a thin sheet out to white).
    pub gain: f32,
    /// `legacy_field` only: scales the cirrus field's feature size across the wind (below 1 = thinner, finer streaks, above 1 = broader); fades out toward mode 1.
    pub streak_width: f32,
    /// Width of the density ramp at the field's threshold, as a share of the field's cloud part (0.1 = a crisp edge, 1 = the whole cloud part is ramp: wispy ends, soft cell edges).
    pub edge_soft: f32,
    /// Shell altitude (m) of the altocumulus (mode 1); the shell between is `alt_m` + mode x (`alt_cells_m` - `alt_m`). Ignored with `legacy_field`.
    pub alt_cells_m: f32,
    /// Darkening of the side of each altocumulus cell that faces away from the sun (0 = none, 1 = black), scaled by `mode`; the lit side keeps the sheet's light, so the clipping is unchanged.
    pub shade: f32,
    /// Distance (m) along the sun's horizontal direction at which the cell field is read a second time for the shade.
    pub shade_m: f32,
    /// Startup only: build the first version's field (a stretched fractal for mode 0, soft domes for mode 1; `stretch` and `streak_width` act on it, `alt_cells_m` does not)
    /// in place of the strand and cell generator. The test red arm of the cirrus look; set `tile_m` 30000 with it for the first version's scale.
    pub legacy_field: bool,
    /// Where in the tile the world origin falls (m, x then z, added to the drift): another offset is another sample of the same field.
    pub offset_m: [f32; 2],
}
impl Default for HighLayer {
    fn default() -> Self { HighLayer { enabled: false, alt_m: 9000.0, tile_m: 60000.0, coverage: 0.3, optical_depth: 0.3, wind_scale: 1.0, mode: 0.0, stretch: 8.0, gain: 1.0, streak_width: 0.5, edge_soft: 0.9, alt_cells_m: 5000.0, shade: 0.8, shade_m: 150.0, legacy_field: false, offset_m: [0.0, 0.0] } }
}

/// The cloud layer's base and depth through the day and the year (`nephthene_core::cycle::layer`, docs/weather_map.md): the layer
/// runs from `bottom_m`(time) to `bottom_m`(time) + `depth_m`(time) instead of `clouds.bottom_m`..`clouds.top_m`. Both tables are read
/// like `map.cover_cycle`'s: one row per equal part of the year (12 rows are months), one value per entry of `hours`, linear between
/// them, round the year and round midnight; they have the same shape. Cloud bases follow the hour and the season (a dry afternoon
/// lifts them, a winter morning lowers them) and so does the depth of the clouds, so a host with measured bases (ceilometer reports)
/// and depths (soundings) puts them here. Off, or with empty tables, the layer is `clouds.bottom_m`..`clouds.top_m`. Storm cells keep
/// their own heights. No default tables: untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LayerCycle {
    pub enabled: bool,
    /// Hours of the day the columns stand at: ascending, within 0..24.
    pub hours: Vec<f32>,
    /// Cloud base above the ground (m, 0 or above).
    pub bottom_m: Vec<Vec<f32>>,
    /// Layer depth from the base to the top (m, above 0).
    pub depth_m: Vec<Vec<f32>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CloudNoise {
    /// Base shape tile: voxels per side, Worley octave frequencies, Perlin cells per tile and octaves.
    pub base_res: u32, pub base_freqs: [u32; 3], pub base_perlin_cells: u32, pub base_perlin_octaves: u32,
    /// Detail tile: voxels per side and Worley octave frequencies.
    pub detail_res: u32, pub detail_freqs: [u32; 3],
    /// Perlin share added to the Worley fbm in the base shape.
    pub worley_mix: f32,
    /// Box-filtered mip levels on the base and detail tiles, read at the level the sample's footprint (the larger of the pixel's width and
    /// the step length at that distance) covers, so fine detail averages out with distance instead of aliasing into a 1-3 px stipple.
    /// false = one level, every tap at level 0 (the look before). Read at startup.
    pub mips: bool,
}
impl Default for CloudNoise {
    fn default() -> Self { CloudNoise { base_res: 128, base_freqs: [4, 8, 16], base_perlin_cells: 4, base_perlin_octaves: 4, detail_res: 32, detail_freqs: [2, 4, 8], worley_mix: 0.6, mips: false } }
}

/// Temporal resolve of the cloud buffer (clouds_resolve.wesl) and the switches that make its test red arms.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Resolve {
    /// How far outside the neighbourhood box the reprojected history lies, times this, is the weight pushed to the fresh sample.
    pub reject_gain: f32,
    /// Reprojection displacement (low-res px) below which the history clamp box is 5x5 instead of 3x3. 0 = always 3x3.
    pub still_px: f32,
    /// Confidence of a pixel revealed mid-motion: its first marched visit weighs 1/(1+fresh).
    pub fresh: f32,
    /// Confidence cap (samples).
    pub conf_max: f32,
    /// An unmarched pixel whose confidence is below this takes a running mean of each frame's upsample (a revealed strip would otherwise keep its first one until its single march visit). 0 = off.
    pub upsample_mean_frames: f32,
    /// Reprojection motion (render px) that halves the visits counted by a marched pixel's running mean; while the view moves the pixel takes its single noisy sample (a dot lattice against its smooth neighbours). 0 = off (RED ARM when > 0).
    pub motion_half_px: f32,
    /// A pixel with no history takes a 4-tap wide upsample instead of the plain bilinear one (false = RED ARM: 8 px blotches of single-sample noise).
    pub wide_upsample: bool,
    /// A still view (reprojection displacement under `still_px`) takes its history without the neighbourhood clamp, which is only for
    /// camera motion. With the clamp, a light that changes every frame (a fast clock) pins the history to the min/max of one noisy
    /// sample per texel: flat squares and dark rims on the clouds. false = RED ARM.
    pub still_free: bool,
    /// A cut (history reset): a turn of more than `cut_deg` in one frame (180 or more never cuts), or a move of more than `cut_m`.
    pub cut_deg: f32, pub cut_m: f32,
    /// Per-visit jitter step (golden ratio conjugate).
    pub jitter_step: f32,
    /// Light-march jitter offset in pixels, decorrelating it from the eye march.
    pub light_jitter_offset: [f32; 2],
    /// RED ARM switches (tests only): no reprojection (history sampled where the pixel is); the light march shares the eye march's jitter.
    pub no_reproject: bool, pub light_jitter_shared: bool,
}
impl Default for Resolve {
    fn default() -> Self {
        Resolve { reject_gain: 4.0, still_px: 0.5, fresh: 1.0, conf_max: 255.0, upsample_mean_frames: 3.0, motion_half_px: 0.0, wide_upsample: true, still_free: true, cut_deg: 20.0, cut_m: 200.0, jitter_step: 0.618034,
                  light_jitter_offset: [2053.0, 911.0], no_reproject: false, light_jitter_shared: false }
    }
}

/// Distant rain shafts (virga): a rain medium from the cloud base down to the ground.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Shafts {
    /// Extinction per metre at shaft density 1.
    pub sigma: f32,
    /// The medium starts this far from the eye and is fully in by `fade_m` (the streak FX owns the near field); max march distance.
    pub near_m: f32, pub fade_m: f32, pub max_m: f32,
    /// Streak noise: the cloud base noise tile is sampled with this horizontal period and a much longer vertical one.
    pub xz_m: f32, pub y_m: f32,
    /// Share of the density that survives at the ground.
    pub ground_keep: f32,
    /// Cloud presence below which a column has no shaft, and at which it is full.
    pub cloud_lo: f32, pub cloud_hi: f32,
    /// Streak-noise window: below lo the column is a gap, above hi it is full; gaps keep `gap` of the density.
    pub streak_lo: f32, pub streak_hi: f32, pub gap: f32,
    /// Share of the drop lean that shows as shaft lean, and the slew time constant (s).
    pub shear_frac: f32, pub slant_tau_s: f32,
    /// Rain intensity assumed when computing the lean.
    pub lean_intensity: f32,
    /// Lighting: grey rain albedo, cloud-above optical depth scale, march steps.
    pub albedo: f32, pub light_od: f32, pub steps: f32,
    /// Temporal resolve of the half-res shaft march (history, reprojection, 3x3 clamp): one render pass more. Off: the composite shows the raw march,
    /// whose per-pixel jitter then stays fixed on screen instead of averaging away.
    pub temporal: bool,
    /// Shafts inside a storm: its rain curtain is cut into columns on a lattice of `cell_m` (m, 0 = one curtain, the red arm) laid in the storm's own frame, so they move with
    /// it. A site carries a shaft with probability `cell_fill`; its centre is jittered by `cell_jitter` of the spacing, its radius is `cell_r_lo..cell_r_hi` of the spacing, edge
    /// softness `cell_soft` of the radius; between shafts the curtain keeps `cell_gap` of its strength. `cell_jitter + cell_r_hi` must stay <= 1 (the march looks at the 2 x 2 sites around a point).
    pub cell_m: f32, pub cell_fill: f32, pub cell_jitter: f32, pub cell_r_lo: f32, pub cell_r_hi: f32, pub cell_soft: f32, pub cell_gap: f32,
    /// The shaft's depth against the scene: where its optical depth along the ray reaches this. Jitter-free, so a near tree is not hazed in a dither pattern by the first
    /// jittered sample's depth. 0 = the first dense sample (the red arm).
    pub front_od: f32,
    /// A column fades out over this many metres below the cloud base (a storm cell's own base under a storm), so it hangs from the cloud instead of ending in a flat cut. 0 = the cut.
    pub top_fade_m: f32,
    /// The composite blurs the half-res shaft buffer with 5 x 5 bilinear taps this many half-res texels apart (1 = the footprints tile, wider leaves a lattice; soft edges, no march grain). 0 = the raw buffer.
    pub blur: f32,
    /// Test red arm: the shaft lean follows the live (gusting) drop lean instead of the mean wind's shear lean, so the columns swing with every gust.
    pub gust_lean: bool,
    /// Storm curtain as soft veils on the `cell_m` lattice (core `rain::shaft_veil_mask`): falloff over `veil_soft` of the radius; the query point is displaced by
    /// `veil_warp` x the spacing and the radius scaled by 1 +- `veil_rvar`/2, both from one low-frequency noise tap (period `veil_xz_m` across, `veil_y_m` along the
    /// height, drifting with the wind), so the sides wander and fray with height and time; the radius widens by `veil_flare` toward the cloud base; each site's density
    /// is `veil_dens_lo..1` and overlapping veils merge; gaps keep `veil_gap`; the veils lean `veil_lean` x the shaft lean more than the column. Untuned.
    /// `cell_jitter + cell_r_hi x (1 + veil_flare) x (1 + veil_rvar / 2)` must stay <= 1.
    pub veil_soft: f32, pub veil_warp: f32, pub veil_rvar: f32, pub veil_xz_m: f32, pub veil_y_m: f32, pub veil_flare: f32, pub veil_dens_lo: f32, pub veil_gap: f32, pub veil_lean: f32,
    /// Light a storm veil loses under its own cell's cloud (sun and sky, x the cell's presence above it), `veil_shade` just under the base and `veil_shade_ground` of that
    /// at the ground: grey veils that darken into the base (a soft, ragged top, not a flat cut) and are lighter at the foot. Untuned.
    pub veil_shade: f32, pub veil_shade_ground: f32,
    /// Extinction per metre of a storm veil at density 1 (instead of `sigma`): a cloudburst, about 560 m visibility (3.9 / 0.007), so a veil is translucent at its
    /// sides and its soft profile stays soft; `sigma` (60 m e-folding) turns any profile opaque within metres of its edge. Untuned.
    pub veil_sigma: f32,
    /// Test switch (red arm): the #43 storm columns, hard-edged discs extruded straight up (`shaft_cell_mask`, `cell_soft`, `cell_gap`), which read as flat-topped boxes.
    pub legacy_cells: bool,
    /// Test switch (red arm of G90): field rain (the map's and the orographic tile's precip under ordinary cloud, not a storm cell) as the old opaque `sigma` sheet
    /// cut flat by the cloud base (hard-edged boxes) instead of veils: `veil_sigma`, `veil_shade`/`veil_shade_ground` and the cloud gate read at the `veil_warp`ed point
    /// (no `cell_m` lattice: the cloud above shapes the shafts).
    pub legacy_field: bool,
    /// Field veils fade in over this many metres below the cloud base (0.5..1.5 x by the veils' noise), so their tops are soft and ragged where the cloud above is
    /// thin or lost in haze instead of a flat cut at the base plane; 0 = no fade. Storm veils keep `top_fade_m`. Untuned.
    pub field_top_m: f32,
}
impl Default for Shafts {
    fn default() -> Self {
        Shafts { sigma: 0.016, near_m: 50.0, fade_m: 250.0, max_m: 14000.0, xz_m: 1100.0, y_m: 6000.0, ground_keep: 0.4, cloud_lo: 0.05, cloud_hi: 0.4,
                 streak_lo: 0.3, streak_hi: 0.7, gap: 0.05, shear_frac: 0.1, slant_tau_s: 20.0, lean_intensity: 0.7, albedo: 0.6, light_od: 0.03, steps: 80.0,
                 temporal: true, cell_m: 2400.0, cell_fill: 0.65, cell_jitter: 0.3, cell_r_lo: 0.2, cell_r_hi: 0.38, cell_soft: 0.5, cell_gap: 0.04, front_od: 0.3, top_fade_m: 0.0, blur: 0.0, gust_lean: false,
                 veil_soft: 1.0, veil_warp: 0.4, veil_rvar: 0.3, veil_xz_m: 3000.0, veil_y_m: 1500.0, veil_flare: 0.5, veil_dens_lo: 0.4, veil_gap: 0.15, veil_lean: 2.0, veil_shade: 0.75, veil_shade_ground: 0.5, veil_sigma: 0.007, legacy_cells: false, legacy_field: false, field_top_m: 300.0 }
    }
}

/// Screen-space god rays (GPU Gems 3, ch. 13): the scene's bright pixels (sky and sunlit cloud edges brighter than `threshold`) are
/// blurred along lines toward the sun's screen position, so the gaps between clouds and terrain in front of the sun stream light.
/// Only while the sun is on screen or within `edge_fade` of it. All values untuned.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rays {
    /// Off = no pass (test red arm of G35's visibility claim).
    pub enabled: bool,
    /// Multiplier on the blurred light added to the scene.
    pub strength: f32,
    /// HDR luminance (after exposure) a pixel must exceed to send light; only the excess is used.
    pub threshold: f32,
    /// Weight kept per sample walking from the pixel toward the sun.
    pub decay: f32,
    /// Source mask: Gaussian radius around the sun, as a fraction of the screen height.
    pub radius: f32,
    /// Samples per pixel along the line to the sun.
    pub samples: u32,
    /// Resolution of the ray march relative to the view (it is upsampled when added).
    pub render_scale: f32,
    /// The rays fade out as the sun leaves the screen, over this distance outside it (screen fraction).
    pub edge_fade: f32,
    /// Test switch (red arm of G35's beam claim): true = every pixel is an equal source, so the result is a smooth glow with no beams.
    pub flat_source: bool,
    /// Cap on a source pixel's light above `threshold` (HDR luminance), so the sun disc does not swamp the sky gaps.
    pub source_max: f32,
    /// Resolution of the prefiltered source the rays are marched through, relative to the view (a box average; it spreads the sun disc
    /// over more than one march step, which removes ring artifacts).
    pub source_scale: f32,
    /// Subtract the local mean of the source across each ray (perpendicular to the direction to the sun), so only contrast (lit gaps
    /// next to shadow) adds light and an even bright sky adds none (the atmosphere already drew its glow). false = add the whole blurred
    /// source (red arm of G36: a clear sky washes the frame white).
    pub local_mean: bool,
    /// Distance between the across-ray taps of that mean, as a fraction of the screen height (taps at +-1 and +-2 times this).
    pub mean_width: f32,
    /// Only pixels farther than `source_min_m` send light (scene depth): sky, and clouds composited in front of terrain, but no opaque
    /// geometry, so a bright wall or ceiling near the sun on screen does not stream rays indoors (GPU Gems 3 ch. 13 draws geometry
    /// black in its occlusion pass). false = every bright pixel is a source (test red arm of G41).
    pub sky_source: bool,
    /// Scene depth (m along the view axis) beyond which a pixel counts as sky for `sky_source`. Untuned: past any room or nearby
    /// building, nearer than the cloud base (clouds.bottom_m 1500).
    pub source_min_m: f32,
    /// A pixel's light is scaled by what the clouds in front of it let through (1 - cloud alpha), so a sunlit cloud body sends no rays and only the
    /// sky and the thin cloud edges do. false = a cloud pixel sends light by its colour alone (a bright look, e.g. clouds.light_gain 8, then draws
    /// hard saturated bars over the cloud bodies: the red arm of G79). Off by default: it changes the default render.
    pub cloud_block: bool,
    /// Test switch (red arm of G85): true = subtract `local_mean` per colour channel (the old behaviour). Sources of equal capped luma but
    /// different hue (a white sun, an orange horizon) then leave a signed per-channel residue that the clamp to added light turns into
    /// green and red beams over the ground at a low sun. false = the mean is subtracted in luminance and the rays keep their sources' colour.
    pub channel_mean_legacy: bool,
}
impl Default for Rays {
    fn default() -> Self {
        Rays { enabled: true, strength: 12.0, threshold: 0.8, decay: 0.97, radius: 0.35, samples: 64, render_scale: 0.5, edge_fade: 0.2, flat_source: false, source_max: 2.0, source_scale: 0.125,
               local_mean: true, mean_width: 0.03, sky_source: true, source_min_m: 1000.0, cloud_block: false,
               channel_mean_legacy: false }
    }
}

/// Rain FX: GPU streaks and splashes, wetness, drop kinematics, light.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RainCfg {
    /// Host off switch: false spawns no streak or splash quads, accumulates no wetness and adds no rain systems, so off costs nothing.
    /// Unlike `force`, which overrides the intensity while rain is on.
    pub enabled: bool,
    /// Camera-following drop volume: half-width (m) in x and z, height (m) above the ground.
    pub half_m: f32, pub height_m: f32,
    /// Streak and splash quads in the mesh; intensity activates the fraction `intensity` of them.
    pub max_streaks: u32, pub max_splashes: u32,
    /// Splash lifetime (s); streak core width (m); streak and splash peak alpha.
    pub splash_life_s: f32, pub streak_width_m: f32, pub streak_alpha: f32, pub splash_alpha: f32,
    /// Shutter time (s) the streak length is exposed over.
    pub shutter_s: f32,
    /// Fraction of the wind speed a drop drifts at, and the cap on that drift (m/s).
    pub wind_drift: f32, pub wind_drift_max: f32,
    /// Slew time (s) of the drop and flake velocity toward the mean wind (gusts excluded): the lean follows the smoothed wind, so a drop never turns back.
    pub lean_tau_s: f32,
    /// Fall speed (m/s) at intensity 0 and the added speed at intensity 1.
    pub fall_min_mps: f32, pub fall_gain_mps: f32,
    /// Precip below `precip_lo` is dry, `precip_hi` is full; coverage below `cover_lo` starves it, `cover_hi` is enough cloud.
    pub precip_lo: f32, pub precip_hi: f32, pub cover_lo: f32, pub cover_hi: f32,
    /// Map rain below this intensity is treated as none.
    pub min_intensity: f32,
    /// Wetness: per-second gain at full intensity, per-second loss when dry, and the intensity below which it dries.
    pub wet_up_per_s: f32, pub dry_per_s: f32, pub wet_threshold: f32,
    /// Wet ground look at wetness 1: albedo darkening, roughness and reflectance reached.
    pub wet_darken: f32, pub wet_roughness: f32, pub wet_reflectance: f32,
    /// Rain light before exposure: gain, sun share, sky share, night floor, how much cloud cover dims the sun part, and the exposure level scale.
    pub light_gain: f32, pub sun_share: f32, pub sky_share: f32, pub night_floor: f32, pub cloud_dim: f32, pub level_scale: f32,
    /// Light tint.
    pub light_color: [f32; 3],
    /// Sun elevation range (deg) over which the light fades in from night.
    pub day_from_deg: f32, pub day_to_deg: f32,
    /// Coverage range over which cloud dims the sun part.
    pub dim_from: f32, pub dim_to: f32,
    /// Force this intensity (0..1) everywhere, replacing the map; None = the map.
    pub force: Option<f32>,
    /// Wetness epsilon below which the ground material is left alone.
    pub wet_epsilon: f32,
    /// Precipitation kind 0 rain .. 1 snow (sleet between: a mix of drops and flakes) used instead of the air state's `precip_kind`;
    /// None = the air. Some(0.0) is the red arm of gate G27 (cold air still falls as rain).
    pub kind_force: Option<f32>,
    /// Snow: flake fall speed (m/s, real flakes 0.5..1.5), fraction of the wind speed a flake drifts at, and the cap on that drift (m/s).
    pub snow_fall_mps: f32, pub snow_drift: f32, pub snow_drift_max: f32,
    /// Flake sprite diameter (m, a wet aggregate near 0 C is 1..3 cm) and peak alpha (1: an aggregate is opaque, a drop is not).
    pub flake_m: f32, pub flake_alpha: f32,
    /// Flutter: radius (m) and turns per second of each flake's swirl about its fall line.
    pub flutter_m: f32, pub flutter_hz: f32,
    /// Flake window half-width (m) in x and z. At full intensity flakes fall 9x slower than drops (1 vs 9 m/s), so the same precipitation
    /// holds 9x more of them in the air; the same quads give that density in a window sqrt(9) = 3x narrower than `half_m` (40 / 3 = 13.3 m).
    pub snow_half_m: f32,
    /// Flake quads at intensity 1 (the streak mesh holds the larger of this and `max_streaks`; flakes are the prefix
    /// `q < intensity x max_flakes` of the quads whose flake hash is below the kind, `rain::streak_active`). Intensity 1 is heavy
    /// snowfall, as it is heavy rain: 192000 flakes in the 26.6 m x 26.6 m x 30 m window are 9.0 per m^3, an extinction of
    /// 2 x 9.0 x pi x (0.0125 m)^2 = 0.0089 /m (geometric cross-section, extinction efficiency 2), a visibility of 3.9 / 0.0089 = 440 m;
    /// heavy snow is reported under 500 m. The old count, `max_streaks` (24000: 1.1 per m^3, visibility 3.5 km, light snow at full
    /// intensity), drew a few dots that did not read at 1080p.
    pub max_flakes: u32,
    /// Test switch (red arm of gate G89): the old flakes. The window stands on the floor (0..`height_m` above it) wherever the camera is,
    /// so a camera more than `height_m` up sees no flake, and flakes share the drops' `max_streaks` quads. False: the window rises with
    /// a camera more than half of it above the floor (`rain::flake_y`) and flakes have `max_flakes`.
    pub snow_legacy: bool,
    /// Prefix meshes: the pass draws the smallest of the `count >> k` quad meshes (k = 0..=draw_levels) that holds the falling quads
    /// (`intensity x count`), so vertex work follows intensity within 2x. 0 draws every quad at any intensity (the cost gate's red arm).
    pub draw_levels: u32,
    /// Shelter (roofs the precipitation stops on): roof grid cell (m), the cap on its cells (the cell grows to stay under it), and the
    /// test switch that ignores every `Shelter` (red arm of gate G28: rain falls indoors).
    pub shelter_cell_m: f32, pub shelter_max_cells: u32, pub ignore_shelter: bool,
    /// Snow cover 0..1 used instead of the model (None = the model; Some(0.0) is the red arm of gate G29: snow never covers the ground).
    pub cover_force: Option<f32>,
    /// Snow cover gain per second at full snowfall (intensity x kind), loss per second while the air at the ground is above `melt_c` (C).
    pub cover_up_per_s: f32, pub melt_per_s: f32, pub melt_c: f32,
    /// Suggested snow look for a host's surface material (Nephthene ships none): albedo, perceptual roughness, and the surface normal's up component over which snow holds
    /// (none below `cover_slope_lo`, full above `cover_slope_hi`).
    pub snow_color: [f32; 3], pub snow_roughness: f32, pub cover_slope_lo: f32, pub cover_slope_hi: f32,
    /// Depth capture: a camera `capture_height_m` above the view camera looks straight down every `capture_every` frames and its depth
    /// becomes a height map (`capture_px` texels over a `capture_m` square centred on the view camera) that rain, snow and splashes stop
    /// on, so any opaque geometry shelters, not only `Shelter` meshes. Off by default: false keeps today's pixels (the box grid only).
    /// Span, size, interval and height are untuned.
    pub capture: bool, pub capture_m: f32, pub capture_px: u32, pub capture_every: u32, pub capture_height_m: f32,
}
impl Default for RainCfg {
    fn default() -> Self {
        // Snow values: untuned.
        RainCfg {
            enabled: true, half_m: 40.0, height_m: 30.0, max_streaks: 24000, max_splashes: 6000, splash_life_s: 0.45, streak_width_m: 0.012, streak_alpha: 0.55, splash_alpha: 0.5,
            shutter_s: 1.0 / 20.0, wind_drift: 0.8, wind_drift_max: 12.0, lean_tau_s: 10.0, fall_min_mps: 5.0, fall_gain_mps: 4.0,
            precip_lo: 0.1, precip_hi: 0.9, cover_lo: 0.3, cover_hi: 0.6, min_intensity: 0.02,
            wet_up_per_s: 1.0 / 40.0, dry_per_s: 1.0 / 240.0, wet_threshold: 0.05, wet_darken: 0.35, wet_roughness: 0.35, wet_reflectance: 0.5,
            light_gain: 1.0, sun_share: 0.65, sky_share: 0.35, night_floor: 0.04, cloud_dim: 0.8, level_scale: 1.2, light_color: [1.0, 0.98, 0.95],
            day_from_deg: -6.0, day_to_deg: 10.0, dim_from: 0.2, dim_to: 0.7, force: None, wet_epsilon: 0.002,
            kind_force: None, snow_fall_mps: 1.0, snow_drift: 1.0, snow_drift_max: 15.0, flake_m: 0.025, flake_alpha: 1.0, flutter_m: 0.25, flutter_hz: 0.4, snow_half_m: 13.3, max_flakes: 192000, snow_legacy: false, draw_levels: 6, shelter_cell_m: 0.5, shelter_max_cells: 1 << 20, ignore_shelter: false,
            cover_force: None, cover_up_per_s: 1.0 / 120.0, melt_per_s: 1.0 / 900.0, melt_c: 0.5, snow_color: [0.9, 0.9, 0.93], snow_roughness: 0.7, cover_slope_lo: 0.6, cover_slope_hi: 0.85,
            capture: false, capture_m: 128.0, capture_px: 512, capture_every: 4, capture_height_m: 300.0,
        }
    }
}

/// Air at the surface (nephthene_core::air): temperature by a force-restore model on the clock (sun heating, radiative loss, restore
/// toward the season's daily mean; clouds shade the sun and block the loss), the air mass's dew point, and temperature with altitude.
/// Defaults follow published ranges (clear-sky land diurnal range 8-15 K, overcast a third to a half of it; standard lapse rate
/// 6.5 K/km; dew point lapse 1.8 K/km; snow reaches about 300 m below the freezing level; rain and snow equally likely near 1 C at
/// the ground) but every default is UNTUNED.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AirCfg {
    /// Annual mean surface temperature (deg C) at `ref_alt_m`, the swing (K) of the season's daily mean about it, and the days the
    /// season lags the sun (ground and sea store heat). The swing flips south of the equator.
    pub mean_c: f32, pub season_c: f32, pub lag_days: f32,
    /// K per game hour: sun heating with the sun overhead, radiative loss (day and night); and the rate (per game hour) at which the
    /// surface is restored toward the season's daily mean.
    pub heat_k_per_h: f32, pub cool_k_per_h: f32, pub restore_per_h: f32,
    /// Share of the sun's heating that full cloud cover shades, and of the radiative loss it blocks (clouds radiate back).
    pub cloud_shade: f32, pub cloud_block: f32,
    /// Air mass dew point (deg C) = season's daily mean - dew_below_c + wet_gain_c * ground wetness - dust_dry_c * dust.
    pub dew_below_c: f32, pub wet_gain_c: f32, pub dust_dry_c: f32,
    /// Altitude (m) the surface temperature refers to, the environmental lapse rate (K per km), and how far (m) below the freezing
    /// level snow still reaches the ground (the snow line).
    pub ref_alt_m: f32, pub lapse_k_per_km: f32, pub melt_m: f32,
    /// Hours integrated before the start hour (and while the clock is frozen) to reach the state the weather implies.
    pub spin_up_h: f32,
    /// Dew point lapse rate (K per km): the dew point falls more slowly with height than the temperature, so the air dries upward.
    pub dew_lapse_k_per_km: f32,
    /// Precipitation type at the ground: all snow at or below `snow_c`, all rain at or above `rain_c` (deg C, the air at the ground),
    /// sleet between.
    pub snow_c: f32, pub rain_c: f32,
    /// Cells per side of the temperature field (`air::Field`) over the weather map's extent.
    pub field_px: u32,
    /// Game hours gathered before the live field takes one step (one step of a 32 x 32 field costs about 50-80 us of CPU, so stepping
    /// every frame is waste). Keep it at or under 0.25 h, the spin-up step, for explicit Euler to stay accurate.
    pub step_h: f32,
}
impl Default for AirCfg {
    fn default() -> Self {
        AirCfg {
            mean_c: 15.0, season_c: 10.0, lag_days: 30.0, heat_k_per_h: 4.0, cool_k_per_h: 1.5, restore_per_h: 0.25, cloud_shade: 0.7, cloud_block: 0.8,
            dew_below_c: 4.0, wet_gain_c: 3.0, dust_dry_c: 6.0, ref_alt_m: 0.0, lapse_k_per_km: 6.5, melt_m: 300.0, spin_up_h: 48.0,
            dew_lapse_k_per_km: 1.8, snow_c: -0.5, rain_c: 2.5, field_px: 32, step_h: 1.0 / 60.0,
        }
    }
}

/// Climate (nephthene_core::climate): what a place is like, painted as a second map (`climate_map.png`, RGBA8, the weather map's
/// format and extent, but fixed to the world: `map.advect` does not move it). R mean temperature offset and G humidity (signed: byte
/// 128 is neutral), B ground snow and A ground wetness (0..1). Without a map every place is `uniform`. Ranges follow observed climates
/// (docs/climate.md) but every default is UNTUNED.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ClimateCfg {
    /// The climate everywhere when no climate map is given: [temperature offset K, humidity -1..1, ground snow 0..1, ground wetness 0..1].
    pub uniform: [f32; 4],
    /// Mean temperature offset (K) at R = 0 (minus) and R = 255 (plus), added to `air.mean_c`: the target each place restores to.
    pub temp_range_k: f32,
    /// Air mass dew point depression (K under the season's mean) at full dryness (humidity -1) and full humidity (+1); humidity 0
    /// keeps `air.dew_below_c`.
    pub dry_dew_below_c: f32, pub wet_dew_below_c: f32,
    /// Albedo of snow-free ground and of snow cover: snow scales the sun's heating by (1 - albedo) / (1 - bare_albedo).
    pub bare_albedo: f32, pub snow_albedo: f32,
    /// Test switch (red arm): every place reads the neutral climate (offset 0, humidity 0, no snow, dry ground), map or not.
    pub ignore: bool,
}
impl Default for ClimateCfg {
    fn default() -> Self {
        ClimateCfg { uniform: [0.0; 4], temp_range_k: 25.0, dry_dew_below_c: 20.0, wet_dew_below_c: 3.5, bare_albedo: 0.2, snow_albedo: 0.7, ignore: false }
    }
}

/// Orographic precipitation (nephthene_core::orographic, Smith & Barstad 2004): rain and cloud from air forced up the terrain, baked over
/// `Ground` around the camera into a tile fixed to the terrain and combined with the weather map where it is read. Slice 1 is CPU
/// only (`Weather.here`: rain, fog, panel); the cloud shader does not read it yet, so it is off by default. Every default is UNTUNED
/// (docs/orographic.md).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct OroCfg {
    /// On: bake the tile and add it to the weather read on the CPU.
    pub enabled: bool,
    /// Multiplier on the uplift sensitivity Cw computed from the air (Cw = rho_s Gamma_m / gamma). Red arm: 0.
    pub gain: f32,
    /// Moist stability N_m (1/s), moist layer depth H_w (m), cloud-water conversion and fallout times tau_c, tau_f (s).
    pub n_moist: f32, pub h_w: f32, pub tau_c: f32, pub tau_f: f32,
    /// Precipitation rate (mm/h) that reads as the map's precip 1; the cloud source rate maps to cover the same way.
    pub full_mm_h: f32,
    /// Lifting condensation level per K of dew point spread (m/K; Espy: 125): air lifted from its base (see `fetch_m`) condenses only
    /// above it, so lower terrain raises no cloud. Red arm (test): 0, saturated air everywhere.
    pub lcl_m_per_k: f32,
    /// How far upwind (m), along the mean wind, each cell's air remembers its lowest ground: the base it was lifted from. Shorter
    /// lifts the base along a lee slope and steepens the clipped terrain's descent.
    pub fetch_m: f32,
    /// Test switch (red arm): lift every cell's air from the tile's lowest ground (one base, downwind valleys included).
    pub tile_base: bool,
    /// Weight of the tile's cover added to the map's coverage (at most 1).
    pub cover_weight: f32,
    /// Weight of the tile's cloud source added to the map's cloud type, so terrain-forced convection grows tall and not only dense
    /// (the tower depth curve is keyed on type). 0 = the map's type alone (the red arm, and today's behaviour). UNTUNED.
    pub type_weight: f32,
    /// Lee drying (foehn gap): the combined cover is multiplied by 1 - this x the tile's descent (the sinking air's rate past a crest,
    /// 0..1), so the lee clears while the windward cap stays. 0 = off (today's behaviour, the red arm). UNTUNED.
    pub lee_dry: f32,
    /// The tile: cells per side and cell size (m), centred on the camera.
    pub tile_px: u32, pub cell_m: f32,
    /// Rebake when the camera is over `rebake_m` from the tile centre, the mean wind turns over `rebake_deg` or changes speed by over
    /// `rebake_frac`, or the air at the camera changes over `rebake_k`.
    pub rebake_m: f32, pub rebake_deg: f32, pub rebake_frac: f32, pub rebake_k: f32,
}
impl Default for OroCfg {
    fn default() -> Self {
        OroCfg { enabled: false, gain: 1.0, n_moist: 0.005, h_w: 2500.0, tau_c: 1000.0, tau_f: 1000.0, full_mm_h: 7.6, lcl_m_per_k: 125.0, fetch_m: 25600.0, tile_base: false, cover_weight: 1.0, type_weight: 0.0, lee_dry: 0.0,
            tile_px: 128, cell_m: 200.0, rebake_m: 3200.0, rebake_deg: 22.5, rebake_frac: 0.2, rebake_k: 2.0 }
    }
}

/// Ground fog (nephthene_core::fog, fog.wesl). Formation: on clear, calm nights the air cools to its dew point (config `air`) and
/// builds `amount` 0..1; sunshine burns it off and lifts its base, wind mixes it out. Shape: cold air drains off slopes into the
/// lowest ground within `pool_radius_m`; the pool top is level there. Rates, depths and visibilities follow published field ranges
/// (fog 10..300 m deep, ~3 h burn-off at 300 m, visibility 3.912 / extinction) but every default is UNTUNED.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct GroundFog {
    /// On by default (owner, 2026-10-22: every feature on); off is the frame-time baseline.
    pub enabled: bool,
    /// Amount 0..1 used instead of the formation model; None = the model.
    pub force: Option<f32>,
    /// Test switch (red arm): the fog top follows each column's own ground (a blanket over ridges) instead of the pooled floor.
    pub ignore_terrain: bool,
    /// Test switch (red arm): burn-off ignores the terrain shadow (every texel burns as if sunlit, as an elevation-only model would).
    pub ignore_shadow: bool,
    /// Test switch (red arm): formation uses its old private night cooling (sun elevation, cover, moisture) instead of the air's dew
    /// point spread (config `air`).
    pub private_cooling: bool,
    /// Amount per game hour: gained at full formation potential, burnt at full insolation, mixed out at full wind.
    pub form_per_h: f32, pub burn_per_h: f32, pub mix_per_h: f32,
    /// Sun elevation (deg) band over which nocturnal cooling fades out (full below `night_lo_deg`; `private_cooling` only), and the elevation of full burn.
    pub night_lo_deg: f32, pub night_hi_deg: f32, pub burn_full_deg: f32,
    /// Share of the cooling that full cloud cover blocks (`private_cooling` only; the air's `cloud_block` otherwise), and of the burn it blocks (shade).
    pub cover_block: f32, pub cover_shade: f32,
    /// Wind (m/s): fog forms fully below `wind_lo_mps`, none above `wind_hi_mps`; above `wind_hi_mps` it is mixed out.
    pub wind_lo_mps: f32, pub wind_hi_mps: f32,
    /// Moisture 0..1 = base + wet_gain * ground wetness - dust_dry * dust (`private_cooling` only; the air's dew point otherwise).
    pub moisture_base: f32, pub wet_gain: f32, pub dust_dry: f32,
    /// Dew point spread (K, air temperature - dew point): fog forms fully at or below `spread_full_c`, none above `spread_none_c`.
    pub spread_full_c: f32, pub spread_none_c: f32,
    /// Hours integrated before the start hour (and while the clock is frozen) to reach the state the weather implies.
    pub spin_up_h: f32,
    /// Pool depth (m) at amount 1: `depth_flat_m` on open ground, up to `depth_max_m` where the basin is `relief_m` deep or more.
    pub depth_flat_m: f32, pub depth_max_m: f32, pub relief_m: f32,
    /// Radius (m) over which cold air drains to the lowest ground (the pool floor and the basin relief are taken over it).
    pub pool_radius_m: f32,
    /// Soft top thickness (m), the thinning margin (m) where the pool is shallow, and the top's undulation (m, wavelength m).
    pub top_soft_m: f32, pub edge_m: f32, pub top_wave_m: f32, pub wave_tile_m: f32,
    /// Shallow mist: e-folding height (m) above the ground, the radius (m) and depth (m) that make a hollow, the slope (rise/run) band
    /// over which drainage clears it, and the share it keeps on open flat ground.
    pub shallow_e_m: f32, pub hollow_radius_m: f32, pub hollow_m: f32, pub slope_lo: f32, pub slope_hi: f32, pub flat_share: f32,
    /// Visibility (m) inside the pool and inside the shallow mist at amount 1 (extinction = 3.912 / visibility).
    pub visibility_m: f32, pub shallow_visibility_m: f32,
    /// Burn-off lifts the fog base off the ground: up to `lift_max_m` (sun at `lift_full_deg`, scaled by 1 - amount), soft over `lift_soft_m`.
    pub lift_max_m: f32, pub lift_full_deg: f32, pub lift_soft_m: f32,
    /// Density breakup by 3D value noise: strength 0..1, horizontal and vertical cell (m). Drifts with the wind.
    pub breakup: f32, pub breakup_tile_m: f32, pub breakup_y_m: f32,
    /// Wisps: within `wisp_m` below the pool top the breakup noise erodes the pool, up to `wisp_erode` (0..1) at the top, so the top is
    /// ragged and fades with height instead of a hard level sheet. wisp_m 0 = the hard top (test red arm).
    pub wisp_m: f32, pub wisp_erode: f32,
    /// Haze above the pool top: density falls off by e over `top_fade_m` (eroded by the wisps), so the top fades with height.
    /// 0 (with wisp_m 0) = the hard top (test red arm).
    pub top_fade_m: f32,
    /// Billows: the pool top rises and falls by up to `top_billow_m` over `billow_tile_m`, and is lit and self-shadowed by that
    /// local top, so a sunlit pool seen from above has lit and shaded billows instead of one flat sheet. 0 = flat (test red arm).
    pub top_billow_m: f32, pub billow_tile_m: f32,
    /// Droplet single-scattering albedo and phase asymmetry g.
    pub albedo: f32, pub g: f32,
    /// Multiple scattering: octaves, energy (a) and optical-depth (b) factor per octave.
    pub ms_octaves: u32, pub ms_a: f32, pub ms_b: f32,
    /// Scale on the sun's diffuse light inside the fog (two-stream diffuse transmission from the sunlit top: neutral, whitens deep fog).
    /// 0 = direct beam only (test red arm).
    pub diffuse_sun: f32,
    /// Sky light: scale on the mean sky radiance, how fast it dims with depth below the fog top (share of the optical depth), and the
    /// albedo of the ground under the fog (reflects sky light back up into it).
    pub ambient_scale: f32, pub ambient_od: f32, pub ground_albedo: f32,
    /// Cloud-covered sky light: the clear-sky radiance blends by cloud cover toward the sun's diffuse light through cloud (share
    /// `cloud_diffuse` of the sun's flux, neutral). `ignore_cloud_sky`: clear sky regardless of cloud (test red arm).
    pub cloud_diffuse: f32, pub ignore_cloud_sky: bool,
    /// Terrain shadow on the fog: soft band (m) around the sunlit altitude, sun march range and step (m).
    pub sun_soft_m: f32, pub shadow_range_m: f32, pub shadow_step_m: f32,
    /// Baked fog map: extent (m, square around the camera), size (px), smoothing passes; rebake after moving `rebake_m` or every `rebake_s`.
    pub extent_m: f32, pub bake_px: u32, pub blur_passes: u32, pub rebake_m: f32, pub rebake_s: f32,
    /// March: steps per pixel and the farthest distance (m); density fades over the outer `edge_fade` share of the map. Steps are spaced
    /// as (i / steps)^step_power along the ray, dense near the eye where fog changes the image most; 1 = uniform (test red arm).
    pub steps: u32, pub max_m: f32, pub edge_fade: f32, pub step_power: f32,
    /// March resolution as a share of the view (0.25 = a sixteenth of the pixels), upsampled depth-aware; 1 = full resolution.
    pub render_scale: f32,
    /// Test switch (cost gate red arm, with render_scale 1): per-step hashed value noise instead of the baked noise texture.
    pub hash_noise: bool,
    /// Temporal accumulation of the march: each frame blends this share of the new march into the history reprojected from the last
    /// frame (clamped to the new march's neighbourhood), so the per-pixel step jitter averages out over frames. 1 = no history (test red arm).
    pub temporal_alpha: f32,
    /// Reprojection displacement (march texels) below which the history clamp box is 5x5 instead of 3x3: a still view keeps more history.
    pub still_px: f32,
    /// Test switch (red arm): true keeps a FogView on views that lost their atmosphere and copies without the size guard.
    pub keep_stale_view: bool,
}
impl Default for GroundFog {
    fn default() -> Self {
        GroundFog {
            enabled: true, force: None, ignore_terrain: false, ignore_shadow: false, private_cooling: false,
            form_per_h: 0.5, burn_per_h: 1.2, mix_per_h: 2.0, night_lo_deg: -4.0, night_hi_deg: 4.0, burn_full_deg: 20.0,
            cover_block: 0.8, cover_shade: 0.6, wind_lo_mps: 2.5, wind_hi_mps: 6.0, moisture_base: 0.55, wet_gain: 0.45, dust_dry: 1.0, spread_full_c: 0.5, spread_none_c: 2.5, spin_up_h: 24.0,
            depth_flat_m: 25.0, depth_max_m: 160.0, relief_m: 120.0, pool_radius_m: 2500.0,
            top_soft_m: 12.0, edge_m: 25.0, top_wave_m: 8.0, wave_tile_m: 900.0,
            shallow_e_m: 5.0, hollow_radius_m: 400.0, hollow_m: 15.0, slope_lo: 0.12, slope_hi: 0.35, flat_share: 0.3,
            visibility_m: 150.0, shallow_visibility_m: 400.0, lift_max_m: 80.0, lift_full_deg: 20.0, lift_soft_m: 25.0,
            breakup: 0.45, breakup_tile_m: 250.0, breakup_y_m: 40.0, wisp_m: 40.0, wisp_erode: 0.7, top_fade_m: 25.0, top_billow_m: 25.0, billow_tile_m: 300.0, albedo: 0.99, g: 0.75, ms_octaves: 3, ms_a: 0.6, ms_b: 0.35, diffuse_sun: 1.0,
            ambient_scale: 1.0, ambient_od: 0.5, ground_albedo: 0.2, cloud_diffuse: 0.35, ignore_cloud_sky: false, sun_soft_m: 20.0, shadow_range_m: 4000.0, shadow_step_m: 100.0,
            extent_m: 12000.0, bake_px: 128, blur_passes: 2, rebake_m: 1500.0, rebake_s: 2.0, steps: 48, max_m: 6000.0, edge_fade: 0.15, step_power: 2.0, render_scale: 0.25, hash_noise: false, temporal_alpha: 0.1, still_px: 0.5, keep_stale_view: false,
        }
    }
}

/// Ticking systems.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Sim {
    /// Time constant (s) of the smoothing of the weather sample under the camera.
    pub here_tau_s: f32,
    /// Open the weather panel at start.
    pub panel_open: bool,
    /// File the panel's Save and Load buttons use (relative to the working directory). A game loads it with `Config::load`.
    pub settings_file: String,
    /// Panel sections open at start, by key (`rays`, `ground_fog`) or title (`Clock`).
    pub panel_expand: Vec<String>,
}
impl Default for Sim {
    fn default() -> Self { Sim { here_tau_s: 5.0, panel_open: false, settings_file: "nephthene_settings.json".into(), panel_expand: vec![] } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_round_trip_and_partial_files_work() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        let p = Config::from_json(r#"{"clouds": {"steps": 99}, "wind": {"speed_mps": 3.0}}"#).unwrap();
        assert_eq!((p.clouds.steps, p.wind.speed_mps, p.clouds.bottom_m), (99, 3.0, 1500.0));
        assert!(Config::from_json(r#"{"clouds": {"stepz": 1}}"#).is_ok(), "unknown keys are ignored (serde default)");
    }
    #[test]
    fn edge_lod_is_off_by_default_and_its_ranges_are_ordered() {
        let e = EdgeLod::default();
        assert!(!e.enabled);
        assert!(e.r0 < e.r1 && e.detail_r0 < e.detail_r1, "{e:?}");
        assert!(e.step_scale > 0.0 && e.step_scale <= 1.0, "{e:?}");
        let c = Config::from_json(r#"{"clouds": {"edge_lod": {"enabled": true}}}"#).unwrap();
        assert!(c.clouds.edge_lod.enabled && c.clouds.edge_lod.r1 == e.r1);
    }
    #[test]
    fn poster_is_off_by_default_and_partial_json_keeps_the_rest() {
        let p = Poster::default();
        assert!(!p.enabled && !Clouds::default().poster.enabled);
        let c = Config::from_json(r#"{"clouds": {"poster": {"enabled": true}}}"#).unwrap();
        assert!(c.clouds.poster.enabled && c.clouds.poster.edge == p.edge && c.clouds.poster.aa_px == p.aa_px);
    }
    #[test]
    fn far_lod_is_off_by_default_and_partial_json_keeps_the_rest() {
        let f = FarLod::default();
        assert!(!f.enabled && f.samples >= 1 && f.start_m > 0.0, "{f:?}");
        let c = Config::from_json(r#"{"clouds": {"far_lod": {"enabled": true}}}"#).unwrap();
        assert!(c.clouds.far_lod.enabled && c.clouds.far_lod.start_m == f.start_m && c.clouds.far_lod.samples == f.samples);
    }
    #[test]
    fn set_path_sets_float_bool_int_nested_array_and_option() {
        let mut c = Config::default();
        c.set_path("wind.speed_mps", "3.5").unwrap();
        assert_eq!(c.wind.speed_mps, 3.5);
        c.set_path("sky.msaa_fix", "false").unwrap();
        assert!(!c.sky.msaa_fix);
        c.set_path("clouds.steps", "99").unwrap();
        assert_eq!(c.clouds.steps, 99);
        c.set_path("clouds.look.cov_boost", "2.0").unwrap();
        assert_eq!(c.clouds.look.cov_boost, 2.0);
        c.set_path("fog.color", "[0.1,0.2,0.3]").unwrap();
        assert_eq!(c.fog.color, [0.1, 0.2, 0.3]);
        c.set_path("rain.force", "0.5").unwrap();
        assert_eq!(c.rain.force, Some(0.5));
        c.set_path("rain.force", "null").unwrap();
        assert_eq!(c.rain.force, None);
    }
    #[test]
    fn set_path_unknown_segment_is_err_and_unchanged() {
        let mut c = Config::default();
        let before = c.clone();
        let e = c.set_path("clouds.stepz", "1").unwrap_err();
        assert!(e.contains("stepz"), "{e}");
        assert_eq!(c, before);
    }
    #[test]
    fn set_path_wrong_type_or_bad_json_is_err_and_unchanged() {
        let mut c = Config::default();
        let before = c.clone();
        let e = c.set_path("clouds.steps", "\"many\"").unwrap_err();
        assert!(e.contains("clouds.steps"), "{e}");
        assert_eq!(c, before);
        let e = c.set_path("clouds.steps", "not json").unwrap_err();
        assert!(e.contains("clouds.steps"), "{e}");
        assert_eq!(c, before);
    }
    #[test]
    fn every_path_sets_back_to_its_default() {
        let paths = Config::paths();
        assert!(paths.len() > 200, "only {} leaves", paths.len());
        for (path, default) in &paths {
            let mut c = Config::default();
            c.set_path(path, default).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(c, Config::default(), "{path} = {default}");
        }
    }
    #[test]
    fn map_noise_and_look_fields_round_trip_and_set_path_changes_only_their_fields() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        let mut s = Config::default();
        s.set_path("map.default_noise", "1.0").unwrap();
        s.set_path("clouds.look.light_detail_samples", "2").unwrap();
        s.set_path("clouds.look.billow_tile_m", "2500").unwrap();
        assert_eq!((s.map.default_noise, s.clouds.look.light_detail_samples, s.clouds.look.billow_tile_m), (1.0, 2, 2500.0));
        s.map.default_noise = c.map.default_noise;
        s.clouds.look.light_detail_samples = c.clouds.look.light_detail_samples;
        s.clouds.look.billow_tile_m = c.clouds.look.billow_tile_m;
        assert_eq!(s, c);
    }
    #[test]
    fn multiple_scattering_look_round_trips_and_set_path_changes_only_its_field() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        let mut s = Config::default();
        s.set_path("clouds.look.ms_fill", "1.0").unwrap();
        assert_eq!(s.clouds.look.ms_fill, 1.0);
        s.clouds.look.ms_fill = c.clouds.look.ms_fill;
        assert_eq!(s, c);
    }
    #[test]
    fn sky_cone_look_round_trips_and_set_path_changes_only_its_fields() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        let mut s = Config::default();
        s.set_path("clouds.look.sky_cone_m", "1500").unwrap();
        s.set_path("clouds.look.ground_cone_k", "0.5").unwrap();
        assert_eq!((s.clouds.look.sky_cone_m, s.clouds.look.ground_cone_k), (1500.0, 0.5));
        s.clouds.look.sky_cone_m = c.clouds.look.sky_cone_m;
        s.clouds.look.ground_cone_k = c.clouds.look.ground_cone_k;
        assert_eq!(s, c);
    }
    #[test]
    fn rain_capture_round_trips_and_set_path_changes_only_its_field() {
        let c = Config::default();
        assert_eq!(Config::from_json(&c.to_json()).unwrap(), c);
        assert!(!c.rain.capture, "the depth capture must default off (today's pixels)");
        let mut s = Config::default();
        s.set_path("rain.capture", "true").unwrap();
        assert!(s.rain.capture);
        s.rain.capture = c.rain.capture;
        assert_eq!(s, c);
    }
}
