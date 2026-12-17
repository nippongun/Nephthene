//! Rain FX, the render half. Streaks and ground splashes are quads of two static meshes whose corners the vertex shader
//! (shaders/rain.wesl) computes from the quad id, time and one uniform: no CPU particle state. The maths and hash are
//! `nephthene_core::rain` (pure, unit-tested; the shader mirrors it).
//! Reads only the `Weather` resource (map sample at the atmosphere camera, wind, clock) plus `RainState.panel` (panel toggle) and
//! `rain.force` from the config (forces rain everywhere). `RainState.intensity` / `.wetness` are for audio and gameplay.
//! Ground: streak bottoms and splashes sit on the optional [`Ground`] height grid, otherwise flat 0.
//! Snow and sleet use the same streak quads: the share `kind` of them (air `precip_kind`, or `rain.kind_force`) draw as slow, swirling round flakes.
//! Only the falling quads (a prefix of the ids) are drawn: the plugin swaps in the smallest prebuilt prefix mesh that holds them (`rain.draw_levels`).
//! Roofs: meshes marked [`Shelter`] stop rain, snow and splashes on the top of their bounding box (a world-fixed roof grid).
//! ponytail: shelter heights come from axis-aligned boxes.
//! Capture (config `rain.capture`, off by default): a camera above the view camera looks straight down and its depth becomes a height
//! map (src/rain/capture.rs), so any opaque geometry stops precipitation too. Wetness and snow cover ([`Surfaces`]) still use the box grid.
//! Surfaces are the host's: this module renders falling precipitation and publishes state ([`RainState`], and [`Surfaces`] for the
//! wetness and snow at a given (x, z)). It writes to no material of the host's, and ships none. `examples/sky.rs` has a worked
//! ground material built from that state.
use crate::sky::Weather;
use bevy::{
    asset::embedded_asset,
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    camera::primitives::Aabb,
    mesh::{Indices, PrimitiveTopology},
    mesh::MeshVertexBufferLayoutRef,
    ecs::system::SystemParam,
    pbr::{AtmosphereSettings, Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshMaterial3d},
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use nephthene_core::{self as w, rain as r};

mod capture;
pub use capture::RainCapture;

pub struct RainPlugin;
impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/rain.wesl");
        embedded_asset!(app, "shaders/rain_capture.wesl");
        capture::plugin(app);
        let cfg = &app.world().resource::<Weather>().cfg.rain;
        let force = cfg.force.inspect(|x| assert!((0.0..=1.0).contains(x), "rain.force = {x}: want 0..=1"));
        let enabled = cfg.enabled;
        let started = enabled && force.is_some_and(|e| e > cfg.wet_threshold);
        let snowing = r::kind(cfg, app.world().resource::<Weather>().air.precip_kind) > 0.5;
        // A forced rain has been falling "for a while": start wet, or under snow when the air gives snow.
        let (wetness, snow_cover) = match (started, snowing) { (true, false) => (1.0, 0.0), (true, true) => (0.0, 1.0), _ => (0.0, 0.0) };
        app.add_plugins(MaterialPlugin::<RainMaterial>::default())
            .insert_resource(RainState { force, wetness, snow_cover, ..default() });
        // Off: no quads and no rain systems, so nothing runs per frame. RainState stays at rest (intensity 0, wetness 0).
        if enabled {
            app.add_systems(PostStartup, spawn.after(crate::sky::setup))
                .add_systems(Update, (ground_sync, roofs, state.before(crate::NephtheneSet::Drive), drive, capture_cam).chain().after(crate::NephtheneSet::Tick))
                .add_systems(PostUpdate, capture_skips_rain.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        }
    }
}

/// Mark only one active camera to use its [`GlobalTransform`] for [`RainState::sheltered`] and the rain capture,
/// even without [`AtmosphereSettings`]. Without a marker, both follow the first atmosphere view.
/// This marker does not change weather map sampling.
#[derive(Component)]
pub struct RainObserver;

#[derive(SystemParam)]
struct RainView<'w, 's> {
    observer: Query<'w, 's, &'static GlobalTransform, (With<RainObserver>, Without<RainCapture>)>,
    atmosphere: Query<'w, 's, &'static GlobalTransform, With<AtmosphereSettings>>,
}

impl RainView<'_, '_> {
    fn eye(&self) -> Option<Vec3> {
        self.observer.iter().next().or_else(|| self.atmosphere.iter().next()).map(GlobalTransform::translation)
    }
}

/// Marks a mesh precipitation stops on (a roof, an overhang): rain, snow and splashes land on the top of its world bounding box and
/// none falls below it. The box is axis-aligned, so mark roof meshes, not whole buildings with open sides.
#[derive(Component)]
pub struct Shelter;

/// Optional terrain heights the rain and rain shafts stop on; absent = flat 0. Replace it when the terrain changes: the rain follows it, and `Surfaces` reads it at once.
#[derive(Resource)]
pub struct Ground(pub r::HeightGrid);

/// The roof grid of every [`Shelter`] and its texture (rain.wesl `shelter`).
#[derive(Resource)]
struct Roofs { grid: r::HeightGrid, tex: Handle<Image>, boxes: Vec<(Vec3, Vec3)> }

impl Roofs {
    /// Rebuilds the grid and rewrites the texture only when the world boxes differ from the last build. A host can re-flag a static roof
    /// as changed every frame (a physics sync that rewrites an unmoved Transform); the rebuild costs milliseconds, the compare almost nothing.
    /// Returns whether it rebuilt.
    fn update(&mut self, boxes: Vec<(Vec3, Vec3)>, cell_m: f32, max_cells: u32, images: &mut Assets<Image>) -> bool {
        if boxes == self.boxes { return false; }
        self.grid = r::shelter_grid(&boxes, cell_m, max_cells);
        self.boxes = boxes;
        if let Some(mut img) = images.get_mut(&self.tex) { *img = ground_image(&self.grid); }
        true
    }
}

/// Live rain. `intensity` 0..1 at the camera, `wetness` 0..1 of the ground, `vel` the drop velocity (m/s: the mean wind's lean, slewed, so gusts never turn a drop back; `drift` is its integral, what the quads are placed by). `snow_vel` the flake velocity (m/s, same lean; `snow_drift` its integral),
/// `kind` the precipitation kind 0 rain .. 1 snow (sleet between) at the camera, `sheltered` the camera stands under a [`Shelter`]. `panel` is the panel toggle's
/// forced precip, `force` is the config's `rain.force`; either replaces the map. `snow_cover` 0..1 the ground's snow from the live
/// model. These are values at the camera; [`Surfaces`] gives wetness and snow at a chosen (x, z), with roofs and the climate map folded in.
#[derive(Resource, Default, Clone, Debug)]
pub struct RainState { pub intensity: f32, pub wetness: f32, pub snow_cover: f32, pub vel: Vec3, pub snow_vel: Vec3, pub drift: Vec3, pub snow_drift: Vec3, pub kind: f32, pub sheltered: bool, pub panel: Option<f32>, pub force: Option<f32> }
impl RainState {
    pub fn slant_deg(&self) -> f32 { r::slant_deg(self.vel) }
    pub fn source(&self) -> &'static str { if self.panel.is_some() { "panel" } else if self.force.is_some() { "config rain.force" } else { "weather map" } }
}

/// Uniform for rain.wesl (field order identical in the shader).
#[derive(Clone, Copy, Default, ShaderType)]
struct RainGpu {
    light: Vec3, time: f32,
    vel: Vec3, len: f32,
    sun_dir: Vec3, intensity: f32,
    half: f32, height: f32, ground_y: f32, mode: u32,
    width: f32, alpha: f32, life: f32, count: u32,
    g_min: Vec2, g_cell: f32, g_w: u32, g_h: u32,
    snow_vel: Vec3, kind: f32, flake: f32, flake_alpha: f32, flutter_m: f32, flutter_hz: f32, snow_half: f32,
    s_min: Vec2, s_cell: f32, s_w: u32, s_h: u32,
    drift: Vec3, snow_drift: Vec3,
    /// Depth capture height map (rain.capture): west edge x, north edge z, span (m), texels per side, 1 = on.
    c_min: Vec2, c_span: f32, c_px: u32, c_on: u32,
    /// 1 = the flake window rises with the camera (`rain::flake_y`); 0 = it stands on the floor (`rain.snow_legacy`).
    snow_lift: u32,
    /// The flakes' prefix (`rain::flake_count`); `count` is the drops'.
    flakes: u32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct RainMaterial { #[uniform(0)] gpu: RainGpu, #[texture(1, sample_type = "float", filterable = false)] ground: Handle<Image>, #[texture(2, sample_type = "float", filterable = false)] shelter: Handle<Image>,
    #[texture(3, sample_type = "float", filterable = false)] capture: Handle<Image> }
impl Material for RainMaterial {
    fn vertex_shader() -> ShaderRef { "embedded://nephthene/shaders/rain.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://nephthene/shaders/rain.wesl".into() }
    fn alpha_mode(&self) -> AlphaMode { AlphaMode::Premultiplied }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
    // Camera-facing ribbons: winding depends on the view, so draw both faces.
    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        Ok(())
    }
}

/// The terrain height source: the [`Ground`] resource when present, otherwise flat 0.
pub fn ground_grid(ground: Option<&Ground>) -> r::HeightGrid {
    ground.map_or_else(|| r::HeightGrid::flat(0.0), |g| g.0.clone())
}

/// The grid as an R32Float texture (rain.wesl and clouds_shaft.wesl read it with textureLoad).
pub fn ground_image(g: &r::HeightGrid) -> Image {
    Image::new(bevy::render::render_resource::Extent3d { width: g.w, height: g.h, depth_or_array_layers: 1 }, bevy::render::render_resource::TextureDimension::D2,
        g.y.iter().flat_map(|v| v.to_le_bytes()).collect(), bevy::render::render_resource::TextureFormat::R32Float, RenderAssetUsages::RENDER_WORLD)
}

/// The material and the prefix meshes (quad count, mesh), largest first.
#[derive(Component)]
struct RainQuads(Handle<RainMaterial>, Vec<(u32, Handle<Mesh>)>);

/// `n` quads, vertex = (corner x, corner y, quad id).
pub(crate) fn quads(n: u32) -> Mesh {
    let pos: Vec<[f32; 3]> = (0..n).flat_map(|q| [[0.0, 0.0, q as f32], [1.0, 0.0, q as f32], [1.0, 1.0, q as f32], [0.0, 1.0, q as f32]]).collect();
    let idx: Vec<u32> = (0..n).flat_map(|i| [4 * i, 4 * i + 1, 4 * i + 2, 4 * i, 4 * i + 2, 4 * i + 3]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_indices(Indices::U32(idx))
}

/// Adds the prefix meshes `n >> k` (k <= `draw_levels`) that `levels` lacks, largest first.
fn add_levels(levels: &mut Vec<(u32, Handle<Mesh>)>, meshes: &mut Assets<Mesh>, n: u32, draw_levels: u32) {
    for m in (0..=draw_levels).map(|k| n >> k).filter(|&m| m > 0) {
        if levels.iter().all(|l| l.0 != m) { levels.push((m, meshes.add(quads(m)))); }
    }
    levels.sort_by_key(|l| std::cmp::Reverse(l.0));
}

fn spawn(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<RainMaterial>>, mut images: ResMut<Assets<Image>>, ground: Option<Res<Ground>>, wx: Res<Weather>) {
    let grid = ground_grid(ground.as_deref());
    let c = &wx.cfg.rain;
    let tex = images.add(ground_image(&grid));
    let roofs = r::shelter_grid(&[], c.shelter_cell_m, c.shelter_max_cells);
    let roof_tex = images.add(ground_image(&roofs));
    // The capture's height image replaces this one texel of no roof while rain.capture is on.
    let cap_tex = images.add(ground_image(&r::HeightGrid { min_x: 0.0, max_z: 0.0, cell_m: 1.0, w: 1, h: 1, y: vec![r::NO_ROOF] }));
    // The streak mesh starts with the drops' sizes; the flakes' (`rain::streak_quads`) are added when snow first falls (`drive`).
    for (mode, n, width, alpha) in [(0, c.max_streaks, c.streak_width_m, c.streak_alpha), (1, c.max_splashes, 0.0, c.splash_alpha)] {
        let gpu = RainGpu { half: c.half_m, height: c.height_m, mode, width, alpha, life: c.splash_life_s, count: n,
            g_min: Vec2::new(grid.min_x, grid.max_z), g_cell: grid.cell_m, g_w: grid.w, g_h: grid.h, ..default() };
        let m = mats.add(RainMaterial { gpu, ground: tex.clone(), shelter: roof_tex.clone(), capture: cap_tex.clone() });
        let mut levels = Vec::new();
        add_levels(&mut levels, &mut meshes, n, c.draw_levels);
        let mesh = levels.first().map(|l| l.1.clone()).unwrap_or_else(|| meshes.add(quads(n)));
        commands.spawn((Name::new(if mode == 0 { "RainStreaks" } else { "RainSplashes" }), Mesh3d(mesh), MeshMaterial3d(m.clone()),
            RainQuads(m, levels), NoFrustumCulling, NotShadowCaster, Visibility::Hidden));
    }
    commands.insert_resource(Roofs { grid: roofs, tex: roof_tex, boxes: Vec::new() });
}

/// A host that builds its terrain after startup replaces [`Ground`]: the streaks, the splashes, the rain shafts and the clouds' terrain test follow the new heights.
fn ground_sync(ground: Option<Res<Ground>>, mut mats: ResMut<Assets<RainMaterial>>, mut images: ResMut<Assets<Image>>, clouds: Option<ResMut<crate::clouds::CloudParams>>) {
    let Some(ground) = ground.filter(|g| g.is_changed()) else { return };
    let g = &ground.0;
    if let Some(mut p) = clouds {
        (p.gpu.g_min, p.gpu.g_cell, p.gpu.g_w, p.gpu.g_h, p.gpu.g_top) = (Vec2::new(g.min_x, g.max_z), g.cell_m, g.w, g.h, g.highest());
        (p.shaft.g_min, p.shaft.g_cell, p.shaft.g_w, p.shaft.g_h) = (Vec2::new(g.min_x, g.max_z), g.cell_m, g.w, g.h);
        if let Some(mut img) = images.get_mut(&p.ground) { *img = ground_image(g); }
    }
    for (_, m) in mats.iter_mut() {
        (m.gpu.g_min, m.gpu.g_cell, m.gpu.g_w, m.gpu.g_h) = (Vec2::new(g.min_x, g.max_z), g.cell_m, g.w, g.h);
        if let Some(mut img) = images.get_mut(&m.ground) { *img = ground_image(g); }
    }
}

/// Rebuilds the roof grid when a [`Shelter`] is added, moved, resized or removed (bounding boxes come from Bevy's `Aabb`).
fn roofs(all: Query<(&Aabb, &GlobalTransform), With<Shelter>>, changed: Query<(), (With<Shelter>, Or<(Changed<Aabb>, Changed<GlobalTransform>)>)>,
    mut removed: RemovedComponents<Shelter>, wx: Res<Weather>, roofs: Option<ResMut<Roofs>>, mut images: ResMut<Assets<Image>>) {
    let Some(mut roofs) = roofs else { return };
    if changed.is_empty() && removed.read().count() == 0 { return; }
    let c = &wx.cfg.rain;
    let boxes: Vec<(Vec3, Vec3)> = if c.ignore_shelter { vec![] } else { all.iter().map(|(a, t)| world_box(a, t)).collect() };
    roofs.update(boxes, c.shelter_cell_m, c.shelter_max_cells, &mut images);
}

/// World-space min/max corners of a mesh's local bounding box.
fn world_box(a: &Aabb, t: &GlobalTransform) -> (Vec3, Vec3) {
    let (c, e) = (Vec3::from(a.center), Vec3::from(a.half_extents));
    (0..8).map(|i| t.transform_point(c + e * Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 })))
        .fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)))
}

fn state(time: Res<Time>, wx: Res<Weather>, mut rain: ResMut<RainState>, view: RainView, roofs: Option<Res<Roofs>>) {
    let force = rain.panel.or(rain.force);
    let c = &wx.cfg.rain;
    rain.intensity = r::intensity(c, &wx.here, force);
    // The lean follows the mean wind (no gust) plus the storms' outflow, slewed: the quads sit at the integral of this velocity, so a gust
    // can sway the field slowly but never moves a drop back.
    let (dt, tau) = (time.delta_secs(), c.lean_tau_s);
    let mean = w::wind(&w::Wind { gust: 0.0, ..wx.cfg.wind.clone() }, 0.0);
    let lean = r::lean_wind(mean, wx.storm.outflow);
    rain.vel = r::slew_vel(rain.vel, r::velocity(c, lean, rain.intensity), tau, dt);
    let wrap = Vec3::new(2.0 * c.half_m, c.height_m, 2.0 * c.half_m);
    rain.drift = r::drift_step(rain.drift, rain.vel, dt, wrap);
    rain.kind = r::kind(c, wx.air.precip_kind);
    rain.snow_vel = r::slew_vel(rain.snow_vel, r::snow_velocity(c, lean), tau, dt);
    rain.snow_drift = r::drift_step(rain.snow_drift, rain.snow_vel, dt, Vec3::new(2.0 * c.snow_half_m, c.height_m, 2.0 * c.snow_half_m));
    // Snow does not wet the ground: only the liquid share counts.
    rain.wetness = r::wetness_step(c, rain.wetness, r::liquid(rain.intensity, rain.kind), time.delta_secs());
    rain.snow_cover = r::snow_cover_step(c, rain.snow_cover, rain.intensity, rain.kind, wx.air.temp_c, time.delta_secs());
    rain.sheltered = roofs.as_deref().zip(view.eye()).is_some_and(|(s, eye)| r::sheltered(&s.grid, eye));
}

/// Rain light before exposure: the exposure curve's scene level (so streaks sit at the same display brightness the sun/sky give surfaces),
/// the sun part dimmed under cloud and by night. Constants: config rain.light_* (untuned).
fn drive(time: Res<Time>, wx: Res<Weather>, rain: Res<RainState>, roofs: Option<Res<Roofs>>, mut mats: ResMut<Assets<RainMaterial>>, mut meshes: ResMut<Assets<Mesh>>, mut q: Query<(&mut RainQuads, &mut Visibility, &mut Mesh3d)>) {
    let c = &wx.cfg.rain;
    let (el, az) = w::sun(&wx.cfg.clock, wx.hour);
    let day = r::smoothstep(c.day_from_deg, c.day_to_deg, el);
    let sun_vis = 1.0 - c.cloud_dim * r::smoothstep(c.dim_from, c.dim_to, wx.here.coverage);
    let level = c.level_scale * 2f32.powf(w::curve(&wx.cfg.exposure, el));
    let light = Vec3::from(c.light_color) * c.light_gain * level * (day * (c.sky_share + c.sun_share * sun_vis) + c.night_floor);
    let on = rain.intensity > 0.01;
    for (mut m, mut vis, mut mesh) in &mut q {
        let v = if on { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != v { *vis = v; }
        if !on { continue; }
        let Some(mut mat) = mats.get_mut(&m.0) else { continue };
        let g = &mut mat.gpu;
        (g.light, g.time, g.vel, g.len, g.sun_dir, g.intensity, g.ground_y) =
            (light, time.elapsed_secs() % 4096.0, rain.vel, r::streak_len(c, rain.vel), w::dir(el, az), rain.intensity, 0.0);
        (g.drift, g.snow_drift, g.snow_lift) = (rain.drift, rain.snow_drift, !c.snow_legacy as u32);
        g.flakes = r::flake_count(c);
        (g.snow_vel, g.kind, g.flake, g.flake_alpha, g.flutter_m, g.flutter_hz, g.snow_half) = (rain.snow_vel, rain.kind, c.flake_m, c.flake_alpha, c.flutter_m, c.flutter_hz, c.snow_half_m);
        if let Some(s) = roofs.as_deref() { (g.s_min, g.s_cell, g.s_w, g.s_h) = (Vec2::new(s.grid.min_x, s.grid.max_z), s.grid.cell_m, s.grid.w, s.grid.h); }
        // Splashes come from the liquid share only.
        if g.mode == 1 { g.intensity = r::liquid(rain.intensity, rain.kind); }
        // Draw the smallest prefix mesh that holds the falling quads.
        let need = if g.mode == 0 { r::streak_need(c, rain.kind) } else { g.count };
        if m.1.first().is_some_and(|l| l.0 < need) { add_levels(&mut m.1, &mut meshes, r::streak_quads(c), c.draw_levels); }
        let want = r::draw_quads(need, g.intensity, c.draw_levels);
        if let Some((_, h)) = m.1.iter().rev().find(|(n, _)| *n >= want) { if mesh.0 != *h { mesh.0 = h.clone(); } }
    }
}

/// Config rain.capture: keeps one capture camera over the view camera (spawned when on, despawned when off or under `ignore_shelter`,
/// the test switch that ignores every shelter), active every `capture_every` frames. On those frames its centre snaps to whole texels
/// (so the map does not swim) and the rain materials take its corner, so the corner always matches the heights just captured.
fn capture_cam(mut commands: Commands, wx: Res<Weather>, view: RainView,
    mut cams: Query<(Entity, &mut Camera, &mut Transform, &RainCapture)>, quads: Query<&RainQuads>, mut mats: ResMut<Assets<RainMaterial>>,
    mut images: ResMut<Assets<Image>>, mut frame: Local<u32>) {
    use bevy::{camera::{ImageRenderTarget, RenderTarget, ScalingMode}, core_pipeline::{prepass::DepthPrepass, tonemapping::{DebandDither, Tonemapping}},
        render::{render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages}, view::Msaa}};
    let c = &wx.cfg.rain;
    if !c.capture || c.ignore_shelter {
        if cams.is_empty() { return; }
        for (e, ..) in &cams { commands.entity(e).despawn(); }
        for m in &quads { if let Some(mut mat) = mats.get_mut(&m.0) { mat.gpu.c_on = 0; } }
        return;
    }
    // Keep the targets but stop sampling stale heights until the next due capture.
    let Some(eye) = view.eye() else {
        for (_, mut cam, ..) in &mut cams { if cam.is_active { cam.is_active = false; } }
        for m in &quads {
            if mats.get(&m.0).is_some_and(|mat| mat.gpu.c_on != 0) { mats.get_mut(&m.0).unwrap().gpu.c_on = 0; }
        }
        return;
    };
    let Ok((_, mut cam, mut t, cap)) = cams.single_mut() else {
        let px = c.capture_px.max(1);
        let size = Extent3d { width: px, height: px, depth_or_array_layers: 1 };
        let mut height = Image::new(size, TextureDimension::D2, r::NO_ROOF.to_le_bytes().repeat((px * px) as usize), TextureFormat::R32Float, RenderAssetUsages::RENDER_WORLD);
        height.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
        let mut target = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        target.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
        let height = images.add(height);
        for m in &quads { if let Some(mut mat) = mats.get_mut(&m.0) { mat.capture = height.clone(); } }
        // ponytail: the far plane reaches as far below the view camera as the camera is above it; a knob if hosts need deeper terrain.
        let proj = OrthographicProjection { near: 0.0, far: 2.0 * c.capture_height_m, scaling_mode: ScalingMode::Fixed { width: c.capture_m, height: c.capture_m }, ..OrthographicProjection::default_3d() };
        // No AtmosphereSettings: the sky, cloud, fog and ray passes skip this view.
        commands.spawn((Name::new("RainCapture"), Camera3d::default(), Camera { order: -1, is_active: false, ..default() },
            RenderTarget::Image(ImageRenderTarget { handle: images.add(target), scale_factor: 1.0 }), Projection::Orthographic(proj),
            Transform::from_translation(eye + Vec3::Y * c.capture_height_m).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
            DepthPrepass, Msaa::Off, Tonemapping::None, DebandDither::Disabled, RainCapture { height, px, span: c.capture_m }));
        return;
    };
    *frame = frame.wrapping_add(1);
    let due = *frame % c.capture_every.max(1) == 0;
    if cam.is_active != due { cam.is_active = due; }
    if !due { return; }
    let [cx, cz] = r::capture_centre(eye.x, eye.z, cap.span, cap.px);
    t.translation = Vec3::new(cx, eye.y + c.capture_height_m, cz);
    let min = Vec2::new(cx - 0.5 * cap.span, cz + 0.5 * cap.span);
    for m in &quads { if let Some(mut mat) = mats.get_mut(&m.0) { let g = &mut mat.gpu; (g.c_min, g.c_span, g.c_px, g.c_on) = (min, cap.span, cap.px, 1); } }
}

/// The capture camera draws no rain and no lightning: seen from straight above, every splash quad (and bolt ribbon) grows to its
/// one-pixel floor (tens of metres from 300 m up over a 128 m span) and fills the capture target, so the capture cost a full frame.
fn capture_skips_rain(mut cams: Query<&mut bevy::camera::visibility::VisibleEntities, With<RainCapture>>,
    rain: Query<(), Or<(With<RainQuads>, With<crate::lightning::BoltMesh>)>>) {
    for mut v in &mut cams { for list in v.entities.values_mut() { list.retain(|e| !rain.contains(*e)); } }
}

/// Reads the weather's effect on the ground at any (x, z): wetness and snow, as state. Nephthene renders falling precipitation and
/// nothing else, so a host draws this however it likes — `examples/sky.rs` has a worked ground material. Honours [`Shelter`] roofs
/// (nothing falls under one) and the climate map's standing ground wetness and snow. Needs no registration, so it works in a host
/// that never adds [`NephthenePlugin`](crate::NephthenePlugin); `Ground` and the roofs are optional and absent means flat and open.
///
/// ```ignore
/// fn paint(surfaces: Surfaces, mut q: Query<(&Transform, &mut MyGroundMaterial)>) {
///     for (t, mut m) in &mut q { let s = surfaces.at(t.translation.x, t.translation.z); m.wet = s.wetness; m.snow = s.snow; }
/// }
/// ```
#[derive(SystemParam)]
pub struct Surfaces<'w> {
    rain: Option<Res<'w, RainState>>,
    wx: Option<Res<'w, Weather>>,
    roofs: Option<Res<'w, Roofs>>,
    ground: Option<Res<'w, Ground>>,
}

impl Surfaces<'_> {
    /// Wetness and snow on the ground at world (x, z). Pure read: `core::rain::surface_at` does the maths and is unit-gated.
    /// Every input is optional, so this answers in a host that never added the plugin: with no [`Weather`] there is no weather, and
    /// the ground reads dry and bare.
    pub fn at(&self, x: f32, z: f32) -> r::Surface {
        let Some(wx) = self.wx.as_deref() else { return r::Surface::default() };
        let flat = r::HeightGrid::flat(0.0);
        let g: &dyn r::Ground = match self.ground.as_deref() { Some(g) => &g.0, None => &flat };
        let roofed = self.roofs.as_deref().is_some_and(|rf| r::roofed_at(g, &rf.grid, x, z));
        let [mx, mz] = w::map_xz(&wx.cfg.map, Vec2::ZERO, x, z);
        let place = w::climate::place(&wx.cfg.climate, wx.climate.as_ref(), mx, mz);
        let (wet, snow) = self.rain.as_deref().map_or((0.0, 0.0), |r| (r.wetness, r.snow_cover));
        r::surface_at(&wx.cfg.rain, wet, snow, &place, roofed)
    }
}

#[cfg(test)]
mod roof_tests {
    use super::*;

    #[test]
    fn rain_observer_overrides_the_atmosphere_view_until_removed() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let eye = |view: RainView| view.eye();
        let atmosphere = world.spawn((AtmosphereSettings::default(), GlobalTransform::from_translation(Vec3::Y))).id();
        let observer = world.spawn((RainObserver, GlobalTransform::from_translation(Vec3::X))).id();
        assert_eq!(world.run_system_once(eye).unwrap(), Some(Vec3::X));
        world.entity_mut(observer).remove::<RainObserver>();
        assert_eq!(world.run_system_once(eye).unwrap(), Some(Vec3::Y));
        world.despawn(atmosphere);
        assert_eq!(world.run_system_once(eye).unwrap(), None);
        world.entity_mut(observer).insert(RainObserver);
        assert_eq!(world.run_system_once(eye).unwrap(), Some(Vec3::X));
    }

    fn rain_app() -> App {
        let mut app = App::new();
        let mut cfg = w::Config::default();
        cfg.sky.msaa_fix = false;
        cfg.map.default_px = 2;
        cfg.rain.capture = true;
        cfg.rain.ignore_shelter = false;
        cfg.rain.capture_every = 2;
        crate::sky::build(&mut app, &cfg, w::WeatherMap::procedural(&cfg.map), None);
        app
    }

    #[test]
    fn shelter_follows_the_rain_observer_without_an_atmosphere() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = rain_app();
        let world = app.world_mut();
        world.init_resource::<Time>();
        world.init_resource::<RainState>();
        let boxes = vec![(Vec3::new(-2.0, 3.0, -2.0), Vec3::new(2.0, 4.0, 2.0))];
        world.insert_resource(Roofs { grid: r::shelter_grid(&boxes, 1.0, 256), boxes, tex: default() });
        let observer = world.spawn((RainObserver, GlobalTransform::IDENTITY)).id();
        world.run_system_once(state).unwrap();
        assert!(world.resource::<RainState>().sheltered);
        world.entity_mut(observer).insert(GlobalTransform::from_translation(Vec3::X * 10.0));
        world.run_system_once(state).unwrap();
        assert!(!world.resource::<RainState>().sheltered);
    }

    #[test]
    fn lost_observer_disables_heights_until_next_capture() {
        let mut app = rain_app();
        let world = app.world_mut();
        world.init_resource::<Assets<Image>>();
        let mut mats = Assets::<RainMaterial>::default();
        let m = mats.add(RainMaterial { gpu: RainGpu::default(), ground: default(), shelter: default(), capture: default() });
        world.insert_resource(mats);
        world.spawn(RainQuads(m.clone(), vec![]));
        let observer = world.spawn((RainObserver, GlobalTransform::IDENTITY)).id();
        let cap = world.spawn((Camera::default(), Transform::default(), GlobalTransform::IDENTITY, RainCapture { height: default(), px: 8, span: 8.0 })).id();
        let mut schedule = Schedule::default();
        schedule.add_systems(capture_cam);
        let mut step = |world: &mut World| {
            schedule.run(world);
            (world.get::<Camera>(cap).unwrap().is_active, world.resource::<Assets<RainMaterial>>().get(&m).unwrap().gpu.c_on)
        };
        assert_eq!(step(world), (false, 0));
        assert_eq!(step(world), (true, 1));
        world.entity_mut(observer).remove::<RainObserver>();
        world.entity_mut(cap).insert(RainObserver);
        assert_eq!(step(world), (false, 0));
        world.entity_mut(cap).remove::<RainObserver>();
        world.entity_mut(observer).insert(RainObserver);
        assert_eq!(step(world), (false, 0));
        assert_eq!(step(world), (true, 1));
    }

    /// A roof re-flagged as changed without moving must not rebuild the grid or rewrite the texture; a moved, added or removed roof must.
    #[test]
    fn rebuilds_only_when_a_box_moves() {
        let (cell, max) = (1.0, 1 << 16);
        let mut images = Assets::<Image>::default();
        let tex = images.add(ground_image(&r::shelter_grid(&[], cell, max)));
        let mut roofs = Roofs { grid: r::shelter_grid(&[], cell, max), tex: tex.clone(), boxes: Vec::new() };
        let a = (Vec3::new(-3540.0, 75.0, 338.0), Vec3::new(-3536.0, 75.3, 341.0));
        assert!(roofs.update(vec![a], cell, max, &mut images), "a new roof must build the grid");
        let top = roofs.grid.top(-3538.0, 339.5);
        assert!(top > 70.0, "the grid holds the roof (top {top})");
        assert!(!roofs.update(vec![a], cell, max, &mut images), "an unmoved roof re-flagged as changed rebuilt the grid");
        let moved = (a.0 + Vec3::X * 2.0, a.1 + Vec3::X * 2.0);
        assert!(roofs.update(vec![moved], cell, max, &mut images), "a moved roof must rebuild");
        assert!(roofs.update(vec![], cell, max, &mut images), "a removed roof must rebuild");
        assert!(roofs.grid.top(-3538.0, 339.5) < top, "the removed roof is gone from the grid");
    }

    /// A replaced `Ground` must reach the streak material's uniform and its height texture.
    #[test]
    fn a_replaced_ground_reaches_the_rain_material() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let mut images = Assets::<Image>::default();
        let tex = images.add(ground_image(&r::HeightGrid::flat(0.0)));
        let mut mats = Assets::<RainMaterial>::default();
        let m = mats.add(RainMaterial { gpu: RainGpu::default(), ground: tex.clone(), shelter: Handle::default(), capture: Handle::default() });
        world.insert_resource(images);
        world.insert_resource(mats);
        world.insert_resource(Ground(r::HeightGrid::flat(0.0)));
        world.run_system_once(ground_sync).unwrap();
        let hills = r::HeightGrid { min_x: -12.5, max_z: 12.5, cell_m: 5.0, w: 5, h: 5, y: (0..25).map(|i| i as f32).collect() };
        world.insert_resource(Ground(hills.clone()));
        world.run_system_once(ground_sync).unwrap();
        let mats = world.resource::<Assets<RainMaterial>>();
        let g = &mats.get(&m).unwrap().gpu;
        assert_eq!((g.g_w, g.g_h, g.g_cell, g.g_min), (5, 5, 5.0, Vec2::new(-12.5, 12.5)));
        let img = world.resource::<Assets<Image>>().get(&tex).unwrap();
        assert_eq!(img.width() * img.height(), 25, "the height texture is the new grid");
    }
}
