//! Clouds, render world: `clouds_march` renders the cloud layer (clouds_march.wesl) into a per-view buffer before the
//! opaque pass, `CloudComposite` blends it over the sky-view LUT sky as the first Transparent3d item (after Bevy's
//! render_sky, before glass), depth-tested per MSAA sample at the cloud front's depth (clouds.over_terrain), so clouds cover terrain behind them and terrain hides clouds behind it.
//! The march runs at `render_scale` with a per-frame jitter; `clouds_resolve` reprojects last frame's resolved buffer with the
//! previous view and blends it in (EMA, 3x3 clamp); the composite upsamples the resolved buffer. The composite needs no viewport
//! handling: the transparent pass sets the camera viewport (with MainPassResolutionOverride), so the fullscreen uv spans the drawn area.
use std::collections::HashMap;
use bevy::{
    camera::MainPassResolutionOverride,
    core_pipeline::{
        FullscreenShader,
        core_3d::{CORE_3D_DEPTH_FORMAT, Transparent3d, TransparentSortingInfo3d, main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::Core3d, Core3dSystems,
    },
    diagnostic::FrameCount,
    ecs::{query::ROQueryItem, system::{SystemParamItem, lifetimeless::Read}},
    pbr::{ExtractedAtmosphere, GpuAtmosphereSettings, GpuScatteringMedium, ScatteringMediumSampler, resources::{AtmosphereSampler, AtmosphereTextures, AtmosphereTransform, AtmosphereTransforms, AtmosphereTransformsOffset, GpuAtmosphere}},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{ComponentUniforms, DynamicUniformIndex},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_phase::{AddRenderCommand, DrawFunctions, PhaseItem, PhaseItemExtraIndex, RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass, ViewSortedRenderPhases},
        render_resource::{binding_types::{sampler, texture_2d, texture_3d, uniform_buffer}, *},
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        sync_world::MainEntity,
        texture::{CachedTexture, GpuImage, TextureCache},
        view::{ExtractedView, Msaa, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
    },
    shader::Shader,
};

const MARCH: &str = "embedded://nephthene/shaders/clouds_march.wesl";
const COMPOSITE: &str = "embedded://nephthene/shaders/clouds_composite.wesl";
const RESOLVE: &str = "embedded://nephthene/shaders/clouds_resolve.wesl";
const SHADOW: &str = "embedded://nephthene/shaders/clouds_shadow.wesl";
const SHADOW_PRESENT: &str = "embedded://nephthene/shaders/clouds_shadow_present.wesl";
const SHAFT: &str = "embedded://nephthene/shaders/clouds_shaft.wesl";
const SHAFT_RESOLVE: &str = "embedded://nephthene/shaders/clouds_shaft_resolve.wesl";
const SHAFT_COMP: &str = "embedded://nephthene/shaders/clouds_shaft_comp.wesl";

/// Uniform for clouds_march.wesl; field order identical in the shader. All values come from the config (untuned).
#[derive(Clone, Copy, Default, ShaderType)]
pub struct CloudGpu {
    pub sun_dir: Vec3, pub coverage_override: f32,
    pub sun_color: Vec3, pub ambient_scale: f32,
    pub moon_dir: Vec3, pub extinction: f32,
    pub moon_color: Vec3, pub max_distance: f32,
    pub map_origin: Vec2, pub map_size: Vec2,
    pub world_offset: Vec2, pub wind: Vec2,
    pub bottom: f32, pub top: f32, pub base_tile: f32, pub detail_tile: f32,
    pub detail_strength: f32, pub steps: u32, pub light_far: f32, pub light_first: f32,
    pub light_gain: f32, pub shoulder: f32, pub shoulder_limit: f32, pub frame: u32,
    /// debug_view probe mode (0 = the normal look).
    pub debug: u32,
    pub base_tile2: f32, pub cov_var: f32, pub curl: f32,
    /// Panel rain toggle: >= 0 replaces the map's precip, -1 = the map.
    pub precip_override: f32,
    /// HZD 4x4 update: this frame's offset in each 4x4 block and the render size (set per frame in prepare_textures_and_uniform).
    pub march_ox: f32, pub march_oy: f32, pub full_w: f32, pub full_h: f32, pub march_div: f32,
    /// Tier-2 towers: 4 (type, depth m) stops padded with the last, tower_d.x <= 0 = off. `background`: (coverage, precip, type, 1) outside the map uv, w = 0 = off.
    pub tower_t: Vec4, pub tower_d: Vec4, pub background: Vec4,
    /// clouds.look, resolve (light jitter) and storms.render constants: see clouds_common.wesl `Clouds`.
    pub cov_boost: f32, pub tower_vsq: f32, pub tower_billow: f32, pub background_blend: f32,
    pub vary_tile_mul: f32, pub horizon_step_boost: f32, pub horizon_step_y: f32, pub cheap_empty_steps: f32,
    pub light_jitter_shared: f32, pub jitter_step: f32, pub light_jitter_offset: Vec2,
    pub s_freq: f32, pub s_vsq: f32, pub s_vsq_low: f32, pub s_amb_floor: f32,
    pub s_amb_var: f32, pub s_erode: f32, pub s_gain: f32, pub s_od_per_m: f32,
    pub s_amb_k: f32, pub s_detail_m: f32, pub s_field_floor: f32, pub s_range: f32,
    pub s_steps: f32, pub s_ds_min: f32, pub s_near: f32, pub s_sun_len: f32,
    pub s_col_len: f32, pub s_core_flare: f32, pub s_anvil_wide: f32, pub s_anvil_p: f32,
    pub s_shelf_ceil: f32,
    /// storms.fx.curtain_full and storms.couple (1 = rain shafts fall under storm cells).
    pub s_curtain_full: f32, pub s_couple: f32,
    /// Orographic tile: world NW corner (m), side (m, 0 = none) and cover weight. See clouds_common.wesl `Clouds`.
    pub oro_origin: Vec2, pub oro_size: f32, pub oro_weight: f32,
    /// clouds.air_guard (1 = guard the air transmittance in front of clouds and shafts, see clouds_common.wesl `air_segment`).
    pub air_guard: u32,
    /// clouds.over_terrain (1 = clouds drawn in front of terrain, the march ends at it) and the terrain grid the march reads at cloud
    /// binding 10 (rain::HeightGrid: NW cell corner x and z, cell m, columns, rows).
    pub over_terrain: u32, pub g_min: Vec2, pub g_cell: f32, pub g_w: u32, pub g_h: u32,
    /// Orographic tile's weight added to the map's cloud type (orographic.type_weight). See clouds_common.wesl `Clouds`.
    pub oro_type: f32,
    /// clouds.storm_step_opacity (1 = a storm sample's opacity uses the step taken; 0 = the shell step dt, test red arm). See clouds_march.wesl.
    pub storm_step_opacity: u32,
    /// clouds.edge_lod: on (1) / off (0), step-reduction radii, step multiplier at full reduction, detail-skip radii. See clouds_march.wesl.
    pub edge_on: f32, pub edge_r0: f32, pub edge_r1: f32, pub edge_step_scale: f32,
    pub edge_detail_r0: f32, pub edge_detail_r1: f32,
    /// clouds.depth_nearest (1 = the composite tests the nearest cloud front over 3x3 march texels; 0 = the one texel, test red arm). See clouds_composite.wesl.
    pub depth_nearest: u32,
    /// clouds.far_lod: on (1) / off (0), start distance (m), long steps across the far part. See clouds_march.wesl.
    pub far_on: f32, pub far_m: f32, pub far_samples: f32, pub far_detail: f32,
    /// clouds.far_lod.past_terrain (1 = the far steps begin only above the terrain grid's highest point g_top, m; 0 = test red arm).
    pub far_terrain: f32, pub g_top: f32,
    /// clouds.skip_empty (1 = the density lookup returns early once it is known to be zero; 0 = every tap, test red arm). See clouds_common.wesl `density2_at`.
    pub skip_empty: u32,
    /// clouds.formation: cloud type variation, cloud streets (strength, row spacing m, stretch along the wind, wobble in row spacings,
    /// unit mean-wind direction xz), and clouds.look.ambient_occlusion. See clouds_common.wesl `Clouds`.
    pub type_var: f32, pub street: f32, pub street_m: f32, pub street_stretch: f32,
    pub street_wobble: f32, pub amb_occ: f32, pub street_dir: Vec2,
    /// clouds.look.ms_a, ms_b, ms_c, ms_fill, ms_k, ms_octaves: multiple scattering in clouds_march.wesl `body_light`. See clouds_common.wesl `Clouds`.
    pub ms_a: f32, pub ms_b: f32, pub ms_c: f32, pub ms_fill: f32, pub ms_k: f32, pub ms_octaves: u32,
    /// clouds.look.edge_gain, density_top, base_rise, top_fade, base_erode: the density profile in clouds_common.wesl `density2_at`.
    pub edge_gain: f32, pub density_top: f32, pub base_rise: Vec2, pub top_fade: Vec2, pub base_erode: f32,
    /// clouds.look.phase_g_fwd, phase_g_back, phase_back_mix: the dual Henyey-Greenstein phase in clouds_common.wesl `phase`.
    pub phase_fwd: f32, pub phase_back: f32, pub phase_mix: f32,
    /// clouds.column_cover (1 = coverage is the vertical cloud fraction; 0 = every voxel thresholded on its own, test red arm). See clouds_common.wesl `density_at`.
    pub column_cover: u32,
    /// clouds.poster: on (1) / off (0), the resolved opacity at the silhouette, the silhouette's ramp in screen pixels. See clouds_composite.wesl.
    pub poster: u32, pub poster_edge: f32, pub poster_aa_px: f32,
    /// clouds.poster.lit_blur: radius (resolved-buffer texels) of the four taps the composite averages the lit share over.
    pub poster_lit_blur: f32,
    /// map.cover_cycle: what the map's coverage is multiplied by now (`Weather.cover_scale`; 1 = the map as it is). See clouds_common.wesl `density_at`.
    pub cov_scale: f32,
    /// clouds.light_mean_erode (1 = the light march erodes by the detail's mean; 0 = today). See clouds_march.wesl `body_light`.
    pub light_mean_erode: u32,
    /// clouds.look.ambient_cover: the sky ambient falls as 1 / (1 + ambient_cover x optical depth above the sample). See clouds_march.wesl.
    pub ambient_cover: f32,
    /// clouds.look.ambient_density_cap: the ambient occlusion reads the un-eroded density capped at this (0 = the eroded density). See clouds_march.wesl.
    pub ambient_density_cap: f32,
    /// clouds.light_far_taps: stratified taps in the light march's far segment (1 = one, as before). See clouds_march.wesl `body_light`.
    pub light_far_taps: u32,
    /// clouds.opaque_alpha: the composite takes a resolved opacity at or above this as 1 (1 = only exactly 1). See clouds_composite.wesl.
    pub opaque_alpha: f32,
    /// clouds.look.air_scale: scale on the aerial in-scatter added in front of a cloud sample (1 = as before). See clouds_march.wesl.
    pub air_scale: f32,
    /// clouds.noise.mips (1 = the noise taps read the mip level of the sample's footprint; 0 = level 0, as before). See clouds_common.wesl `tap_lod`.
    pub noise_mips: u32,
    /// clouds.look.lod_bias: added to that level.
    pub lod_bias: f32,
    /// clouds.high: on (1) / off (0), shell altitude m, tile m, coverage, optical depth overhead, wind multiplier, mode (0 cirrus .. 1 altocumulus), stretch. See clouds_composite.wesl `high_layer`.
    pub high_on: u32, pub high_alt: f32, pub high_tile: f32, pub high_cover: f32,
    pub high_od: f32, pub high_wind: f32, pub high_mode: f32, pub high_stretch: f32,
    /// clouds.look.air_scale_far_m: distance (m) at which the in-scatter scale is back to 1 (0 = air_scale at every distance). See clouds_march.wesl.
    pub air_scale_far_m: f32,
    /// clouds.high: gain on the sun's and moon's light, streak width across the wind, density ramp width. See clouds_composite.wesl `high_layer`.
    pub high_gain: f32, pub high_width: f32, pub high_soft: f32,
    /// clouds.column_taper: the column cap's fall per layer depth away from the reference level (0 = same cap at every height). See clouds_common.wesl `density2_at`.
    pub column_taper: f32,
    /// clouds.high: darkening of a cell's side away from the sun, the distance (m) of the second read of the field for it, the field's offset (m). See clouds_composite.wesl `high_layer`.
    pub high_shade: f32, pub high_shade_m: f32, pub high_offset: Vec2,
    /// clouds.look.light_detail_samples: the first N of the light march's 6 segments run the detail erosion (clamped to 0..=6 in clouds.rs; clouds_march.wesl body_light).
    pub light_detail: u32,
    /// clouds.look.billow_tile_m: tile (m) of the base billows' own erosion, 0 = the base taps' channels (clouds_common.wesl density2_at).
    pub billow_tile: f32,
    /// clouds.look.sky_cone_m: distance (m) of the farthest visibility-cone point above a cloud sample, 0 = off (clouds_march.wesl).
    pub sky_cone_m: f32,
    /// clouds.look.sky_cone_taps: how many of the cone's 4 points are read, nearest first (clamped to 1..=4 in clouds.rs).
    pub sky_cone_taps: u32,
    /// clouds.look.sky_cone_k: how fast the sky light falls with the cover above, 0 = off (clouds_march.wesl).
    pub sky_cone_k: f32,
    /// clouds.look.ground_cone_k: the same for the ground bounce, from two points below the sample, 0 = off (clouds_march.wesl).
    pub ground_cone_k: f32,
    /// orographic.lee_dry: the tile's descent (B) dries the cover and the tile's precipitation (map_sample); 0 = off.
    pub oro_dry: f32,
    /// clouds.terrain_lift and clouds.terrain_skirt_m (clouds_march.wesl `density2_shell`); 0 = off.
    pub terrain_lift: f32,
    pub terrain_skirt: f32,
}

/// Uniform for clouds_shadow.wesl (field order identical in the shader): the cookie's light-plane frame, see nephthene_core shadow_*.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct ShadowGpu {
    pub origin: Vec3, pub half_m: f32,
    pub right: Vec3, pub strength: f32,
    pub up: Vec3, pub samples: u32,
}

/// Uniform for clouds_shadow_present.wesl (field order identical in the shader): the shown cookie's shift to the previous cookie, the mix `t`, and the tent radius in uv.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct ShadowPresentGpu { pub shift: Vec2, pub t: f32, pub soft: f32 }

/// Uniform for clouds_shaft.wesl (field order identical in the shader): rain-shaft lean, on/off, and the ground height grid.
#[derive(Clone, Copy, Default, ShaderType)]
pub struct ShaftGpu {
    pub blur: f32, pub scale: f32, pub slant: Vec2,
    pub g_cell: f32, pub g_min: Vec2, pub g_w: u32, pub g_h: u32,
    /// rain.precip_lo/hi and shafts.*: see clouds_shaft.wesl `Shaft`.
    pub precip_lo: f32, pub precip_hi: f32, pub sigma: f32, pub near_m: f32,
    pub fade_m: f32, pub max_m: f32, pub xz_m: f32, pub y_m: f32,
    pub ground_keep: f32, pub cloud_lo: f32, pub cloud_hi: f32, pub streak_lo: f32,
    pub streak_hi: f32, pub gap: f32, pub albedo: f32, pub light_od: f32,
    pub steps: f32, pub temporal: f32,
    pub cell_m: f32, pub cell_fill: f32, pub cell_jitter: f32, pub cell_r_lo: f32,
    pub cell_r_hi: f32, pub cell_soft: f32, pub cell_gap: f32, pub front_od: f32,
    pub top_fade_m: f32, pub veil_soft: f32, pub veil_warp: f32, pub veil_rvar: f32,
    pub veil_xz_m: f32, pub veil_y_m: f32, pub veil_flare: f32, pub veil_dens_lo: f32,
    pub veil_gap: f32, pub veil_lean: f32, pub veil_shade: f32, pub veil_shade_ground: f32,
    pub veil_sigma: f32, pub legacy_cells: f32, pub legacy_field: f32, pub field_top_m: f32,
}

/// Uniform at cloud bind group binding 6 (clouds_common.wesl `Storms`): live cell count and `nephthene_core::storm::pack`'s 4 vec4 per cell, world xz.
#[derive(Clone, Copy, ShaderType)]
pub struct StormGpu { pub n: u32, pub pad0: u32, pub pad1: u32, pub pad2: u32, pub cells: [Vec4; 64] }
impl Default for StormGpu { fn default() -> Self { Self { n: 0, pad0: 0, pad1: 0, pad2: 0, cells: [Vec4::ZERO; 64] } } }

/// Uniform at cloud bind group binding 7 (clouds_march.wesl `Flashes`): live flashes lighting the clouds, world frame. `p[i]` = position
/// (xyz) and glow radius (w, m); `l[i]` = colour x `lightning::cloud_flash_scale` (rgb, cd/m^2 m^2); `od_steps` = storm optical-depth
/// samples toward each flash (0 = no occlusion, `storms.lightning.cloud_legacy`). Filled by src/lightning.rs.
#[derive(Clone, Copy, ShaderType)]
pub struct FlashGpu { pub n: u32, pub od_steps: u32, pub pad1: u32, pub pad2: u32, pub p: [Vec4; 4], pub l: [Vec4; 4] }
impl Default for FlashGpu { fn default() -> Self { Self { n: 0, od_steps: 0, pad1: 0, pad2: 0, p: [Vec4::ZERO; 4], l: [Vec4::ZERO; 4] } } }

/// Main world -> render world, every frame.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct CloudParams {
    pub gpu: CloudGpu,
    pub base: Handle<Image>, pub detail: Handle<Image>, pub map: Handle<Image>,
    /// The orographic tile (Rgba8: R cover, G precip), a 1x1 empty image until one bakes (`gpu.oro_size` 0).
    pub oro: Handle<Image>,
    /// The high layer's tile (Rg8: R cirrus field, G altocumulus field), bound at the composite's binding 5 (sampler, repeating, at 6).
    pub high: Handle<Image>,
    /// The map sampler repeats (config `map.wrap`) instead of clamping at the edge.
    pub map_wrap: bool,
    pub render_scale: f32, pub temporal_alpha: f32, pub update_div: u32,
    /// Cloud shadow cookie (R8Unorm): the shown image, written every frame by the present pass and bound by the sun light and the fog (a stable handle).
    /// `shadow_gpu` is the newest finished cookie's frame (`shadow_done`), `shadow_prev_gpu` the one before (`shadow_prev`); `shadow_draw` is whether to redraw this frame.
    pub shadow: Handle<Image>, pub shadow_gpu: ShadowGpu, pub shadow_draw: bool,
    /// Cookie buffers: the cycle being drawn goes into `shadow_back` at `shadow_draw_gpu`; `shadow_done` is the newest finished one and `shadow_prev` the one before.
    pub shadow_back: Handle<Image>, pub shadow_draw_gpu: ShadowGpu,
    pub shadow_done: Handle<Image>, pub shadow_prev: Handle<Image>, pub shadow_prev_gpu: ShadowGpu,
    /// The present pass's uniform: the mix across the cycle and the shift from `shadow_prev` to `shadow_done`'s frame (see clouds.rs `drive`).
    pub shadow_present: ShadowPresentGpu,
    /// Incremental redraw: this frame redraws band `.0` of `.1` horizontal bands of the cookie (config clouds.shadow_every bands, one per frame).
    pub shadow_band: (u32, u32),
    /// Far cloud-shadow cookie (clouds.shadow_far_m; docs/plans/far_shadows.md): the cycle being drawn goes into `far_back` at `far_draw_gpu` (band
    /// `far_band` of its bands, when `far_draw`); `far_done` is the last finished one, at `far_gpu`. No present pass: the fog reads `far_done` and its frame together.
    pub far_back: Handle<Image>, pub far_done: Handle<Image>, pub far_draw_gpu: ShadowGpu, pub far_gpu: ShadowGpu, pub far_draw: bool, pub far_band: (u32, u32),
    /// Rain shafts (clouds_shaft.wesl): uniform and the R32Float ground heights it stops on.
    pub shaft: ShaftGpu, pub ground: Handle<Image>,
    /// Selected storm cells (storms.rs).
    pub storm: StormGpu,
    /// Live lightning flashes lighting the clouds (src/lightning.rs).
    pub flash: FlashGpu,
    /// The resolve tuning and test switches (config resolve), and the pass-timing switch.
    pub resolve: nephthene_core::config::Resolve, pub pass_timing: bool,
}

/// Uniform for clouds_resolve.wesl (field order identical in the shader).
#[derive(Clone, Copy, Default, ShaderType)]
struct ResolveGpu {
    // Translation-free (camera-relative) reprojection: world-scale cam positions (terrain scenes, ~1e6 m) quantise a near-plane unproject.
    prev_clip_from_ray: Mat4, ray_from_clip: Mat4,
    delta: Vec3, alpha: f32, max_distance: f32, reset: u32, ox: u32, oy: u32,
    /// resolve.no_reproject: history sampled where the pixel is, not where it was (test red arm: a turning camera ghosts).
    noreproj: u32, div: u32, n: u32,
    reject_gain: f32, still_px: f32, fresh: f32, conf_max: f32, upsample_mean_frames: f32,
    motion_half_px: f32, wide_upsample: f32, still_free: f32,
}

/// HZD's 16-frame cover order of a 4x4 block (value = x + 4y). untuned.
const BAYER16: [u32; 16] = [0, 10, 2, 8, 5, 15, 7, 13, 1, 11, 3, 9, 4, 14, 6, 12];

/// Whether to build the timestamp query set (config clouds.pass_timing), handed to the render world at startup.
#[derive(Resource, Clone, Copy)]
pub struct TimingOn(pub bool);

pub fn plugin(app: &mut App, timing: bool) {
    app.add_plugins(ExtractResourcePlugin::<CloudParams>::default());
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    render_app
        .insert_resource(TimingOn(timing))
        .add_render_command::<Transparent3d, (SetItemPipeline, DrawCloudComposite)>()
        .add_render_command::<Transparent3d, (SetItemPipeline, DrawCloudShaft)>()
        .add_systems(RenderStartup, init)
        .add_systems(Render, (
            read_timing.in_set(RenderSystems::Cleanup),
            prepare_textures_and_uniform.in_set(RenderSystems::PrepareResources),
            (queue_composite, queue_shaft).in_set(RenderSystems::Queue),
            prepare_bind_groups.in_set(RenderSystems::PrepareBindGroups),
        ))
        .add_systems(Core3d, clouds_march.in_set(Core3dSystems::MainPass).in_set(crate::CloudMarch).before(main_opaque_pass_3d))
        .add_systems(Core3d, (transparent_begin.before(main_transparent_pass_3d), transparent_end.after(main_transparent_pass_3d)).in_set(Core3dSystems::MainPass));
}

/// clouds.pass_timing: GPU pass-boundary timestamps (Metal on Apple Silicon has no inside-encoder ones) for seven spans, timestamp pair i = 2i, 2i+1:
/// shadow, march, resolve (with the shaft march when shafts are on; the shaft_march span stays 0), shaft_resolve, transparent (the whole main transparent pass, see transparent_begin), shadow_present.
/// `ran` bit i is set when pass i begins this frame; read_timing adds only the bits set, so a skipped pass counts 0 (not last frame's stale value).
/// Prints `PASSMS` every 60 frames (sum / 60: mean ms per pass per frame). Off: no query set, no readback.
#[derive(Resource)]
struct PassTiming { qs: wgpu::QuerySet, resolve: wgpu::Buffer, read: wgpu::Buffer, sums: [f64; 7], n: u32, ran: std::sync::atomic::AtomicU32 }
const PASSES: [&str; 7] = ["shadow", "march", "resolve", "shaft_march", "shaft_resolve", "transparent", "shadow_present"];

#[derive(Resource)]
struct CloudRender {
    atmo: BindGroupLayoutDescriptor, cloud: BindGroupLayoutDescriptor, composite: BindGroupLayoutDescriptor, resolve: BindGroupLayoutDescriptor,
    march: CachedRenderPipelineId, march_shader: Handle<Shader>, resolve_shaft_pipeline: CachedRenderPipelineId, shadow_layout: BindGroupLayoutDescriptor, shadow_pipeline: CachedRenderPipelineId, shadow_ubo: UniformBuffer<ShadowGpu>,
    shadow_present_layout: BindGroupLayoutDescriptor, shadow_present_pipeline: CachedRenderPipelineId, shadow_present_ubo: UniformBuffer<ShadowPresentGpu>, shadow_far_ubo: UniformBuffer<ShadowGpu>,
    storm_ubo: UniformBuffer<StormGpu>, flash_ubo: UniformBuffer<FlashGpu>, resolve_pipeline: CachedRenderPipelineId, composite_shader: Handle<Shader>, fullscreen: FullscreenShader,
    repeat: Sampler, clamp: Sampler, ubo: UniformBuffer<CloudGpu>, renderer: Entity,
    composite_pipelines: HashMap<(u32, TextureFormat), CachedRenderPipelineId>,
    shaft_layout: BindGroupLayoutDescriptor, shaft_comp: BindGroupLayoutDescriptor, shaft_march: CachedRenderPipelineId, shaft_resolve: CachedRenderPipelineId, shaft_shader: Handle<Shader>, shaft_ubo: UniformBuffer<ShaftGpu>, shaft_renderer: Entity,
    shaft_pipelines: HashMap<(u32, TextureFormat), CachedRenderPipelineId>,
}

fn init(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>, cache: Res<PipelineCache>, timing_on: Res<TimingOn>) {
    use ShaderStages as S;
    // Same indices as Bevy's render_sky layout, so the shader imports bevy_pbr::atmosphere::bindings unchanged.
    let atmo = BindGroupLayoutDescriptor::new("cloud_atmosphere", &BindGroupLayoutEntries::with_indices(S::FRAGMENT, (
        (0, uniform_buffer::<GpuAtmosphere>(true)), (1, uniform_buffer::<GpuAtmosphereSettings>(true)),
        (2, uniform_buffer::<AtmosphereTransform>(true)), (3, uniform_buffer::<ViewUniform>(true)),
        (5, texture_2d(TextureSampleType::default())), (7, sampler(SamplerBindingType::Filtering)),
        (8, texture_2d(TextureSampleType::default())), (10, texture_2d(TextureSampleType::default())),
        (12, sampler(SamplerBindingType::Filtering)),
    )));
    let cloud = BindGroupLayoutDescriptor::new("cloud_data", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        uniform_buffer::<CloudGpu>(false), texture_3d(TextureSampleType::default()), texture_3d(TextureSampleType::default()),
        sampler(SamplerBindingType::Filtering), texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering),
        uniform_buffer::<StormGpu>(false), uniform_buffer::<FlashGpu>(false), texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering),
        texture_2d(TextureSampleType::Float { filterable: false }),
    )));
    let composite = BindGroupLayoutDescriptor::new("cloud_composite", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering), texture_2d(TextureSampleType::default()),
        texture_2d(TextureSampleType::Float { filterable: false }), uniform_buffer::<CloudGpu>(false),
        texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering),
    )));
    let resolve = BindGroupLayoutDescriptor::new("cloud_resolve", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        uniform_buffer::<ResolveGpu>(false), texture_2d(TextureSampleType::default()),
        texture_2d(TextureSampleType::Float { filterable: false }), texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering),
        texture_2d(TextureSampleType::Float { filterable: false }),
    )));
    let shaft_layout = BindGroupLayoutDescriptor::new("cloud_shaft", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        uniform_buffer::<ShaftGpu>(false), texture_2d(TextureSampleType::Float { filterable: false }),
    )));
    let shaft_comp = BindGroupLayoutDescriptor::new("cloud_shaft_comp", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        texture_2d(TextureSampleType::default()), texture_2d(TextureSampleType::Float { filterable: false }), sampler(SamplerBindingType::Filtering),
        uniform_buffer::<ShaftGpu>(false),
    )));
    let shadow_layout = BindGroupLayoutDescriptor::new("cloud_shadow", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (uniform_buffer::<ShadowGpu>(false),)));
    let shadow_pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_shadow".into()),
        layout: vec![cloud.clone(), shadow_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(SHADOW), targets: vec![Some(ColorTargetState { format: TextureFormat::R8Unorm, blend: None, write_mask: ColorWrites::ALL })], ..default() }),
        ..default()
    });
    let shadow_present_layout = BindGroupLayoutDescriptor::new("cloud_shadow_present", &BindGroupLayoutEntries::sequential(S::FRAGMENT, (
        uniform_buffer::<ShadowPresentGpu>(false), texture_2d(TextureSampleType::default()), texture_2d(TextureSampleType::default()), sampler(SamplerBindingType::Filtering),
    )));
    let shadow_present_pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_shadow_present".into()),
        layout: vec![shadow_present_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(SHADOW_PRESENT), targets: vec![Some(ColorTargetState { format: TextureFormat::R8Unorm, blend: None, write_mask: ColorWrites::ALL })], ..default() }),
        ..default()
    });
    let target = |format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL });
    let march = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_march".into()),
        layout: vec![atmo.clone(), cloud.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load(MARCH), entry_point: Some("march".into()),
            targets: vec![target(TextureFormat::Rgba16Float), target(TextureFormat::R32Float), target(TextureFormat::Rgba16Float)], ..default()
        }),
        ..default()
    });
    let resolve_pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_resolve".into()),
        layout: vec![resolve.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(RESOLVE), targets: vec![target(TextureFormat::Rgba16Float), target(TextureFormat::R16Float)], ..default() }),
        ..default()
    });
    // The shaft march shares the resolve's pass (same size, no dependency): attachments write, conf, shaft colour, shaft depth.
    // Each of the two pipelines masks the other's targets; the shaft march's outputs are locations 2 and 3.
    let masked = |format| Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::empty() });
    let resolve_shaft_pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_resolve_shaft".into()),
        layout: vec![resolve.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(RESOLVE), targets: vec![target(TextureFormat::Rgba16Float), target(TextureFormat::R16Float), masked(TextureFormat::Rgba16Float), masked(TextureFormat::R32Float)], ..default() }),
        ..default()
    });
    let shaft_march = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_shaft_march".into()),
        layout: vec![atmo.clone(), cloud.clone(), shaft_layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(SHAFT), entry_point: Some("main".into()), targets: vec![masked(TextureFormat::Rgba16Float), masked(TextureFormat::R16Float), target(TextureFormat::Rgba16Float), target(TextureFormat::R32Float)], ..default() }),
        ..default()
    });
    let shaft_resolve = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("cloud_shaft_resolve".into()),
        layout: vec![resolve.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState { shader: assets.load(SHAFT_RESOLVE), targets: vec![target(TextureFormat::Rgba16Float)], ..default() }),
        ..default()
    });
    let sampler = |mode| device.create_sampler(&SamplerDescriptor {
        address_mode_u: mode, address_mode_v: mode, address_mode_w: mode,
        mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..default()
    });
    if timing_on.0 && device.features().contains(WgpuFeatures::TIMESTAMP_QUERY) {
        let size = 14 * 8;
        let buf = |usage, label| device.wgpu_device().create_buffer(&BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        commands.insert_resource(PassTiming {
            qs: device.wgpu_device().create_query_set(&wgpu::QuerySetDescriptor { label: Some("cloud_ts"), ty: wgpu::QueryType::Timestamp, count: 14 }),
            resolve: buf(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC, "cloud_ts_resolve"), read: buf(BufferUsages::COPY_DST | BufferUsages::MAP_READ, "cloud_ts_read"),
            sums: [0.0; 7], n: 0, ran: default(),
        });
    }
    let renderer = commands.spawn(Name::new("CloudRenderer")).id();
    let shaft_renderer = commands.spawn(Name::new("CloudShaftRenderer")).id();
    commands.insert_resource(CloudRender {
        atmo, cloud, composite, resolve, march, march_shader: assets.load(MARCH), resolve_shaft_pipeline, shadow_layout, shadow_pipeline, shadow_ubo: UniformBuffer::default(), shadow_present_layout, shadow_present_pipeline, shadow_present_ubo: UniformBuffer::default(), shadow_far_ubo: UniformBuffer::default(), storm_ubo: UniformBuffer::default(), flash_ubo: UniformBuffer::default(), resolve_pipeline, composite_shader: assets.load(COMPOSITE), fullscreen: fullscreen.clone(),
        repeat: sampler(AddressMode::Repeat), clamp: sampler(AddressMode::ClampToEdge), ubo: UniformBuffer::default(), renderer,
        composite_pipelines: HashMap::new(),
        shaft_layout, shaft_comp, shaft_march, shaft_resolve, shaft_shader: assets.load(SHAFT_COMP), shaft_ubo: UniformBuffer::default(), shaft_renderer, shaft_pipelines: HashMap::new(),
    });
}

/// `cur`: premultiplied exposed cloud colour and opacity. `t`: cloud depth in metres (0 = no cloud), for the resolve.
/// `flash`: the march's flash light, low res, read only by the composite.
/// `read`/`write`: the resolved history pair, swapped every frame; the composite shows `write`.
#[derive(Component)]
pub(crate) struct CloudTextures { cur: CachedTexture, pub(crate) t: CachedTexture, flash: CachedTexture, read: CachedTexture, pub(crate) write: CachedTexture, scur: CachedTexture, st: CachedTexture, sread: CachedTexture, swrite: CachedTexture, cread: CachedTexture, cwrite: CachedTexture }

/// Last frame's view, kept on the render-world view entity. A size change or a skipped frame resets the history.
#[derive(Component)]
struct CloudHistory { clip_from_view: Mat4, rot_inv: Mat4, cam: Vec3, size: UVec2, frame: u32, since: u32 }

#[derive(Component)]
struct CloudResolveUbo(UniformBuffer<ResolveGpu>);

#[derive(Component)]
struct CloudBindGroups { atmo: BindGroup, cloud: BindGroup, composite: BindGroup, resolve: BindGroup, shadow: Option<BindGroup>, shadow_far: Option<BindGroup>, shadow_present: Option<BindGroup>, shaft: Option<BindGroup>, shaft_resolve: BindGroup, shaft_comp: BindGroup }

fn prepare_textures_and_uniform(
    mut commands: Commands, params: Option<Res<CloudParams>>, render: Option<ResMut<CloudRender>>, frame: Res<FrameCount>,
    views: Query<(Entity, &ExtractedView, Option<&MainPassResolutionOverride>, Option<&CloudHistory>), With<ExtractedAtmosphere>>, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut cache: ResMut<TextureCache>,
) {
    let (Some(params), Some(mut render)) = (params, render) else { return };
    render.shadow_ubo.set(params.shadow_draw_gpu);
    render.shadow_ubo.write_buffer(&device, &queue);
    render.shadow_far_ubo.set(params.far_draw_gpu);
    render.shadow_far_ubo.write_buffer(&device, &queue);
    render.shadow_present_ubo.set(params.shadow_present);
    render.shadow_present_ubo.write_buffer(&device, &queue);
    render.storm_ubo.set(params.storm);
    render.storm_ubo.write_buffer(&device, &queue);
    render.flash_ubo.set(params.flash);
    render.flash_ubo.write_buffer(&device, &queue);
    render.shaft_ubo.set(params.shaft);
    render.shaft_ubo.write_buffer(&device, &queue);
    // HZD update division from config clouds.update_div (default 4: unmarched pixels keep reprojected history, marched pixel is a running mean); 1 marches every pixel every frame (reference arm).
    let div = params.update_div;
    let (ox, oy) = match div { 1 => (0, 0), 2 => { let b = [0, 3, 1, 2][(frame.0 % 4) as usize]; (b % 2, b / 2) } _ => { let b = BAYER16[(frame.0 % 16) as usize]; (b % 4, b / 4) } };
    for (e, view, over, hist) in &views {
        let full = over.map_or(view.viewport.zw(), |o| o.0);
        let size = (full.as_vec2() * params.render_scale).ceil().as_uvec2().max(UVec2::ONE);
        let low = (size + UVec2::splat(div - 1)) / div;
        render.ubo.set(CloudGpu { frame: frame.0, march_ox: ox as f32, march_oy: oy as f32, full_w: size.x as f32, full_h: size.y as f32, march_div: div as f32, ..params.gpu });
        render.ubo.write_buffer(&device, &queue);
        let mut tex = |label, format, size: UVec2| cache.get(&device, TextureDescriptor {
            label: Some(label), size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
            dimension: TextureDimension::D2, format, usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING, view_formats: &[],
        });
        let (a, b) = (tex("cloud_hist_a", TextureFormat::Rgba16Float, size), tex("cloud_hist_b", TextureFormat::Rgba16Float, size));
        let (read, write) = if frame.0 % 2 == 0 { (a, b) } else { (b, a) };
        let (ca, cb) = (tex("cloud_conf_a", TextureFormat::R16Float, size), tex("cloud_conf_b", TextureFormat::R16Float, size));
        let (cread, cwrite) = if frame.0 % 2 == 0 { (ca, cb) } else { (cb, ca) };
        let (sa, sb) = (tex("shaft_hist_a", TextureFormat::Rgba16Float, size), tex("shaft_hist_b", TextureFormat::Rgba16Float, size));
        let (sread, swrite) = if frame.0 % 2 == 0 { (sa, sb) } else { (sb, sa) };
        let rot = Mat4::from_mat3(Mat3::from(view.world_from_view.affine().matrix3));
        let cam = view.world_from_view.translation();
        // A cut (teleport, or a turn of more than resolve.cut_deg in one frame) leaves no usable history, so it resets like a resize.
        let cut = |h: &CloudHistory| (h.rot_inv.transpose().z_axis.truncate().dot(rot.z_axis.truncate())) < params.resolve.cut_deg.to_radians().cos() || cam.distance(h.cam) > params.resolve.cut_m;
        let reset = hist.is_none_or(|h| h.size != size || h.frame.wrapping_add(1) != frame.0 || cut(h));
        let mut ubo = UniformBuffer::from(ResolveGpu {
            prev_clip_from_ray: hist.map_or(view.clip_from_view * rot.transpose(), |h| h.clip_from_view * h.rot_inv), ray_from_clip: rot * view.clip_from_view.inverse(),
            delta: hist.map_or(Vec3::ZERO, |h| cam - h.cam), alpha: params.temporal_alpha, max_distance: params.gpu.max_distance, reset: reset as u32, ox, oy, div, n: if reset { 0 } else { hist.map_or(0, |h| h.since + 1) },
            noreproj: params.resolve.no_reproject as u32,
            reject_gain: params.resolve.reject_gain, still_px: params.resolve.still_px, fresh: params.resolve.fresh, conf_max: params.resolve.conf_max, upsample_mean_frames: params.resolve.upsample_mean_frames,
            motion_half_px: params.resolve.motion_half_px, wide_upsample: params.resolve.wide_upsample as u32 as f32, still_free: params.resolve.still_free as u32 as f32,
        });
        ubo.write_buffer(&device, &queue);
        commands.entity(e).insert((
            CloudTextures { cur: tex("cloud_cur", TextureFormat::Rgba16Float, low), t: tex("cloud_t", TextureFormat::R32Float, low), flash: tex("cloud_flash", TextureFormat::Rgba16Float, low), read, write,
                scur: tex("shaft_cur", TextureFormat::Rgba16Float, size), st: tex("shaft_t", TextureFormat::R32Float, size), sread, swrite, cread, cwrite },
            CloudHistory { clip_from_view: view.clip_from_view, rot_inv: rot.transpose(), cam, size, frame: frame.0, since: if reset { 0 } else { hist.map_or(0, |h| h.since + 1) } }, CloudResolveUbo(ubo),
        ));
    }
}

/// A view the cloud and shaft draws can read: bind groups from a pocket the camera has left stay on it after Bevy drops its atmosphere, and a draw on such a view fails every frame.
type DrawableCloudView = (With<CloudBindGroups>, With<ExtractedAtmosphere>, With<DynamicUniformIndex<GpuAtmosphere>>, With<DynamicUniformIndex<GpuAtmosphereSettings>>, With<AtmosphereTransformsOffset>);

fn queue_composite(
    render: Option<ResMut<CloudRender>>, draw_functions: Res<DrawFunctions<Transparent3d>>, cache: Res<PipelineCache>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>, views: Query<(&ExtractedView, &Msaa, &ViewTarget), DrawableCloudView>,
) {
    let Some(mut render) = render else { return };
    let draw_function = draw_functions.read().get_id::<(SetItemPipeline, DrawCloudComposite)>().unwrap();
    for (view, msaa, target) in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        if skipped("composite") { continue; }
        let key = (msaa.samples(), target.main_texture_format());
        let pipeline = match render.composite_pipelines.get(&key) {
            Some(p) => *p,
            None => {
                let p = cache.queue_render_pipeline(RenderPipelineDescriptor {
                    label: Some("cloud_composite".into()),
                    layout: vec![render.atmo.clone(), render.composite.clone()],
                    vertex: render.fullscreen.to_vertex_state(),
                    fragment: Some(FragmentState {
                        shader: render.composite_shader.clone(),
                        targets: vec![Some(ColorTargetState { format: key.1, blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: ColorWrites::ALL })],
                        ..default()
                    }),
                    // Reverse-Z: the shader writes the cloud front's depth (0, the far plane, with no cloud depth or over_terrain off, so only sky samples pass); nearer scene samples fail.
                    depth_stencil: Some(DepthStencilState {
                        format: CORE_3D_DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(CompareFunction::GreaterEqual),
                        stencil: default(), bias: default(),
                    }),
                    multisample: MultisampleState { count: key.0, ..default() },
                    ..default()
                });
                render.composite_pipelines.insert(key, p);
                p
            }
        };
        // AlwaysOnTop sorts at -inf: drawn before the glass and every other transparent item.
        phase.add_transient(Transparent3d {
            sorting_info: TransparentSortingInfo3d::AlwaysOnTop, distance: 0.0, entity: (render.renderer, MainEntity::from(render.renderer)),
            draw_function, pipeline, batch_range: 0..1, extra_index: PhaseItemExtraIndex::None, indexed: false,
        });
    }
}

/// The rain shafts: a second fullscreen item right after the cloud composite, depth-tested with its own fragment depth (clouds_shaft.wesl).
fn queue_shaft(
    render: Option<ResMut<CloudRender>>, draw_functions: Res<DrawFunctions<Transparent3d>>, cache: Res<PipelineCache>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>, views: Query<(&ExtractedView, &Msaa, &ViewTarget), DrawableCloudView>, params: Option<Res<CloudParams>>,
) {
    let Some(mut render) = render else { return };
    let shafts_on = params.is_some_and(|p| p.shaft.scale > 0.0);
    let draw_function = draw_functions.read().get_id::<(SetItemPipeline, DrawCloudShaft)>().unwrap();
    for (view, msaa, target) in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        if !shafts_on { continue; }
        let key = (msaa.samples(), target.main_texture_format());
        let pipeline = match render.shaft_pipelines.get(&key) {
            Some(p) => *p,
            None => {
                let p = cache.queue_render_pipeline(RenderPipelineDescriptor {
                    label: Some("cloud_shaft".into()),
                    layout: vec![render.atmo.clone(), render.shaft_comp.clone()],
                    vertex: render.fullscreen.to_vertex_state(),
                    fragment: Some(FragmentState {
                        shader: render.shaft_shader.clone(),
                        targets: vec![Some(ColorTargetState { format: key.1, blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: ColorWrites::ALL })],
                        ..default()
                    }),
                    // Reverse-Z: the shader writes the depth of the first shaft sample; nearer scene samples fail.
                    depth_stencil: Some(DepthStencilState {
                        format: CORE_3D_DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(CompareFunction::GreaterEqual),
                        stencil: default(), bias: default(),
                    }),
                    multisample: MultisampleState { count: key.0, ..default() },
                    ..default()
                });
                render.shaft_pipelines.insert(key, p);
                p
            }
        };
        // Sorted far behind the glass but after the composite's -inf: the bias keeps it first among the ordinary items.
        phase.add_transient(Transparent3d {
            sorting_info: TransparentSortingInfo3d::Sorted { mesh_center: Vec3::ZERO, depth_bias: -1.0e9 }, distance: -1.0e9, entity: (render.shaft_renderer, MainEntity::from(render.shaft_renderer)),
            draw_function, pipeline, batch_range: 0..1, extra_index: PhaseItemExtraIndex::None, indexed: false,
        });
    }
}

fn prepare_bind_groups(
    mut commands: Commands, params: Option<Res<CloudParams>>, render: Option<Res<CloudRender>>, cache: Res<PipelineCache>, device: Res<RenderDevice>,
    images: Res<RenderAssets<GpuImage>>, atmo_sampler: Res<AtmosphereSampler>, view_uniforms: Res<ViewUniforms>, transforms: Res<AtmosphereTransforms>,
    atmo_uniforms: Res<ComponentUniforms<GpuAtmosphere>>, settings_uniforms: Res<ComponentUniforms<GpuAtmosphereSettings>>, gpu_media: Res<RenderAssets<GpuScatteringMedium>>, medium_sampler: Res<ScatteringMediumSampler>,
    views: Query<(Entity, &ExtractedAtmosphere, &AtmosphereTextures, &CloudTextures, &CloudResolveUbo)>,
) {
    let (Some(params), Some(render)) = (params, render) else { return };
    let (Some(base), Some(detail), Some(map), Some(ground), Some(oro), Some(high)) = (images.get(&params.base), images.get(&params.detail), images.get(&params.map), images.get(&params.ground), images.get(&params.oro), images.get(&params.high)) else { return };
    let (Some(a), Some(s), Some(t), Some(v), Some(u), Some(storms), Some(flash)) = (atmo_uniforms.binding(), settings_uniforms.binding(), transforms.uniforms().binding(), view_uniforms.uniforms.binding(), render.ubo.binding(), render.storm_ubo.binding(), render.flash_ubo.binding()) else { return };
    for (e, extracted, atmo, tex, ubo) in &views {
        let Some(medium) = gpu_media.get(extracted.medium) else { continue };
        let atmo_bg = device.create_bind_group("cloud_atmosphere", &cache.get_bind_group_layout(&render.atmo), &BindGroupEntries::with_indices((
            (0, a.clone()), (1, s.clone()), (2, t.clone()), (3, v.clone()), (5, &medium.density_lut_view), (7, medium_sampler.sampler()),
            (8, &atmo.transmittance_lut.default_view), (10, &atmo.sky_view_lut.default_view), (12, &**atmo_sampler),
        )));
        let cloud = device.create_bind_group("cloud_data", &cache.get_bind_group_layout(&render.cloud), &BindGroupEntries::sequential((
            u.clone(), &base.texture_view, &detail.texture_view, &render.repeat, &map.texture_view, if params.map_wrap { &render.repeat } else { &render.clamp }, storms.clone(), flash.clone(),
            &oro.texture_view, &render.clamp, &ground.texture_view,
        )));
        let composite = device.create_bind_group("cloud_composite", &cache.get_bind_group_layout(&render.composite), &BindGroupEntries::sequential((
            &tex.write.default_view, &render.clamp, &tex.flash.default_view, &tex.t.default_view, u.clone(), &high.texture_view, &render.repeat,
        )));
        let Some(ru) = ubo.0.binding() else { continue };
        let resolve = device.create_bind_group("cloud_resolve", &cache.get_bind_group_layout(&render.resolve), &BindGroupEntries::sequential((
            ru, &tex.cur.default_view, &tex.t.default_view, &tex.read.default_view, &render.clamp, &tex.cread.default_view,
        )));
        let shadow = render.shadow_ubo.binding().map(|b| device.create_bind_group("cloud_shadow", &cache.get_bind_group_layout(&render.shadow_layout), &BindGroupEntries::sequential((b,))));
        let shadow_far = render.shadow_far_ubo.binding().map(|b| device.create_bind_group("cloud_shadow_far", &cache.get_bind_group_layout(&render.shadow_layout), &BindGroupEntries::sequential((b,))));
        let shadow_present = match (render.shadow_present_ubo.binding(), images.get(&params.shadow_done), images.get(&params.shadow_prev)) {
            (Some(b), Some(done), Some(prev)) => Some(device.create_bind_group("cloud_shadow_present", &cache.get_bind_group_layout(&render.shadow_present_layout), &BindGroupEntries::sequential((
                b, &done.texture_view, &prev.texture_view, &render.clamp,
            )))),
            _ => None,
        };
        let Some(shaft_ubo) = render.shaft_ubo.binding() else { continue };
        let shaft = Some(device.create_bind_group("cloud_shaft", &cache.get_bind_group_layout(&render.shaft_layout), &BindGroupEntries::sequential((shaft_ubo.clone(), &ground.texture_view))));
        let shaft_resolve = device.create_bind_group("cloud_shaft_resolve", &cache.get_bind_group_layout(&render.resolve), &BindGroupEntries::sequential((
            ubo.0.binding().unwrap(), &tex.scur.default_view, &tex.st.default_view, &tex.sread.default_view, &render.clamp, &tex.cread.default_view,
        )));
        let shaft_comp = device.create_bind_group("cloud_shaft_comp", &cache.get_bind_group_layout(&render.shaft_comp), &BindGroupEntries::sequential((
            if params.shaft.temporal > 0.0 { &tex.swrite.default_view } else { &tex.scur.default_view }, &tex.st.default_view, &render.clamp, shaft_ubo,
        )));
        commands.entity(e).insert(CloudBindGroups { atmo: atmo_bg, cloud, composite, resolve, shadow, shadow_far, shadow_present, shaft, shaft_resolve, shaft_comp });
    }
}

/// Cleanup (after submit): map the resolved timestamps and print the running mean every 60 frames.
fn read_timing(timing: Option<ResMut<PassTiming>>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let Some(mut t) = timing else { return };
    let slice = t.read.slice(..);
    slice.map_async(MapMode::Read, |_| {});
    let _ = device.poll(PollType::wait_indefinitely());
    let ts: Vec<u64> = slice.get_mapped_range().expect("timestamps").chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    t.read.unmap();
    let period = queue.get_timestamp_period() as f64 * 1e-6;
    let ran = t.ran.swap(0, std::sync::atomic::Ordering::Relaxed);
    for i in 0..7 { if ts[2 * i + 1] >= ts[2 * i] && ts[2 * i] > 0 && ran & (1 << i) != 0 { t.sums[i] += (ts[2 * i + 1] - ts[2 * i]) as f64 * period; } }
    t.n += 1;
    if t.n == 60 {
        println!("PASSMS {}", PASSES.iter().zip(t.sums).map(|(n, s)| format!("{n} {:.3}", s / 60.0)).collect::<Vec<_>>().join(" | "));
        (t.sums, t.n) = ([0.0; 7], 0);
    }
}

/// Pass skipping was an env switch for cost tables; not carried over.
fn skipped(_pass: &str) -> bool { false }

fn clouds_march(
    view: ViewQuery<(&CloudTextures, &CloudBindGroups, &DynamicUniformIndex<GpuAtmosphere>, &DynamicUniformIndex<GpuAtmosphereSettings>, &AtmosphereTransformsOffset, &ViewUniformOffset)>,
    render: Option<Res<CloudRender>>, params: Option<Res<CloudParams>>, images: Res<RenderAssets<GpuImage>>, cache: Res<PipelineCache>, mut ctx: RenderContext,
    drawn: Local<std::sync::atomic::AtomicU32>, frame: Res<FrameCount>, timing: Option<Res<PassTiming>>, mut march_far: Local<Option<CachedRenderPipelineId>>,
) {
    let Some(render) = render else { return };
    // The far term of clouds.look.air_scale is compiled in only while air_scale_far_m is on (clouds_march.wesl `air_scale_at`): a second march pipeline, queued the first
    // time. Until it has compiled the plain march draws, so the march and the cookie do not skip frames.
    let far = params.as_ref().is_some_and(|p| p.gpu.air_scale_far_m > 0.0);
    let id = crate::variant_or_plain(far.then(|| {
        *march_far.get_or_insert_with(|| cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("cloud_march_far_air".into()),
            layout: vec![render.atmo.clone(), render.cloud.clone()],
            vertex: render.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: render.march_shader.clone(), entry_point: Some("march".into()), shader_defs: vec!["AIR_FAR".into()],
                targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL }),
                    Some(ColorTargetState { format: TextureFormat::R32Float, blend: None, write_mask: ColorWrites::ALL }),
                    Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL })], ..default()
            }),
            ..default()
        }))
    }), |id| cache.get_render_pipeline(id).is_some(), || render.march);
    let Some(pipeline) = cache.get_render_pipeline(id) else { return };
    let ts = |i: u32| timing.as_ref().map(|t| wgpu::RenderPassTimestampWrites { query_set: &t.qs, beginning_of_pass_write_index: Some(2 * i), end_of_pass_write_index: Some(2 * i + 1) });
    let (tex, bg, atmo_i, settings_i, transforms_i, view_i) = view.into_inner();
    // Cloud shadow cookie: once per frame (the first view). The band draw goes into the back image (every `shadow_every` frames' cycle,
    // one band per frame); then the present pass writes the shown image every frame, mixing the two latest finished cookies.
    if let Some(params) = &params {
        if drawn.swap(frame.0 + 1, std::sync::atomic::Ordering::Relaxed) != frame.0 + 1 {
            if let (true, Some(sp), Some(sbg), Some(img)) = (!skipped("shadow"), cache.get_render_pipeline(render.shadow_pipeline), &bg.shadow, images.get(&params.shadow_back)) {
                let (band, bands) = (params.shadow_band.0, params.shadow_band.1.max(1));
                let load = if bands > 1 { LoadOp::Load } else { LoadOp::Clear(default()) };
                if let Some(t) = &timing { t.ran.fetch_or(1 << 0, std::sync::atomic::Ordering::Relaxed); }
                let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                    label: Some("cloud_shadow"),
                    color_attachments: &[Some(RenderPassColorAttachment { view: &img.texture_view, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })],
                    depth_stencil_attachment: None, timestamp_writes: ts(0), occlusion_query_set: None, multiview_mask: None,
                });
                if bands > 1 {
                    let h = img.texture.height();
                    pass.set_scissor_rect(0, h * band / bands, img.texture.width(), h * (band + 1) / bands - h * band / bands);
                }
                pass.set_pipeline(sp);
                pass.set_bind_group(0, &bg.cloud, &[]);
                pass.set_bind_group(1, sbg, &[]);
                pass.draw(0..3, 0..1);
            }
            // Far cookie: one band per frame into its back image, only while clouds.shadow_far_m > 0 (no timer: the cost gate times the near passes).
            if let (true, Some(sp), Some(sbg), Some(img)) = (params.far_draw, cache.get_render_pipeline(render.shadow_pipeline), &bg.shadow_far, images.get(&params.far_back)) {
                let (band, bands) = (params.far_band.0, params.far_band.1.max(1));
                let load = if bands > 1 { LoadOp::Load } else { LoadOp::Clear(default()) };
                let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                    label: Some("cloud_shadow_far"),
                    color_attachments: &[Some(RenderPassColorAttachment { view: &img.texture_view, depth_slice: None, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })],
                    depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
                });
                if bands > 1 {
                    let h = img.texture.height();
                    pass.set_scissor_rect(0, h * band / bands, img.texture.width(), h * (band + 1) / bands - h * band / bands);
                }
                pass.set_pipeline(sp);
                pass.set_bind_group(0, &bg.cloud, &[]);
                pass.set_bind_group(1, sbg, &[]);
                pass.draw(0..3, 0..1);
            }
            if let (true, Some(pp), Some(pbg), Some(out)) = (!skipped("shadow_present"), cache.get_render_pipeline(render.shadow_present_pipeline), &bg.shadow_present, images.get(&params.shadow)) {
                if let Some(t) = &timing { t.ran.fetch_or(1 << 6, std::sync::atomic::Ordering::Relaxed); }
                let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                    label: Some("cloud_shadow_present"),
                    color_attachments: &[Some(RenderPassColorAttachment { view: &out.texture_view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(default()), store: StoreOp::Store } })],
                    depth_stencil_attachment: None, timestamp_writes: ts(6), occlusion_query_set: None, multiview_mask: None,
                });
                pass.set_pipeline(pp);
                pass.set_bind_group(0, pbg, &[]);
                pass.draw(0..3, 0..1);
            }
        }
    }
    fn attachment(t: &CachedTexture) -> Option<RenderPassColorAttachment<'_>> {
        Some(RenderPassColorAttachment { view: &t.default_view, depth_slice: None, resolve_target: None, ops: Operations::default() })
    }
    if skipped("march") { return; }
    if let Some(t) = &timing { t.ran.fetch_or(1 << 1, std::sync::atomic::Ordering::Relaxed); }
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("cloud_march"), color_attachments: &[attachment(&tex.cur), attachment(&tex.t), attachment(&tex.flash)],
        depth_stencil_attachment: None, timestamp_writes: ts(1), occlusion_query_set: None, multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bg.atmo, &[atmo_i.index(), settings_i.index(), transforms_i.index(), view_i.offset]);
    pass.set_bind_group(1, &bg.cloud, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);

    let Some(pipeline) = cache.get_render_pipeline(render.resolve_pipeline) else { return };
    if skipped("resolve") { return; }
    if let Some(t) = &timing { t.ran.fetch_or(1 << 2, std::sync::atomic::Ordering::Relaxed); }
    // Rain shafts: half-res march (clouds_shaft.wesl) in the resolve's pass, then the temporal resolve; the item queue_shaft adds draws them later.
    let shafts = match (&params, &bg.shaft, cache.get_render_pipeline(render.shaft_march), cache.get_render_pipeline(render.shaft_resolve), cache.get_render_pipeline(render.resolve_shaft_pipeline)) {
        (Some(params), Some(sh), Some(smarch), Some(sres), Some(wide)) if params.shaft.scale > 0.0 && !skipped("shaft") => Some((sh, smarch, sres, wide)),
        _ => None,
    };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("cloud_resolve"),
        color_attachments: &if shafts.is_some() { vec![attachment(&tex.write), attachment(&tex.cwrite), attachment(&tex.scur), attachment(&tex.st)] } else { vec![attachment(&tex.write), attachment(&tex.cwrite)] },
        depth_stencil_attachment: None, timestamp_writes: ts(2), occlusion_query_set: None, multiview_mask: None,
    });
    pass.set_pipeline(shafts.map_or(pipeline, |s| s.3));
    pass.set_bind_group(0, &bg.resolve, &[]);
    pass.draw(0..3, 0..1);
    let Some((sh, smarch, sres, _)) = shafts else { return };
    let temporal = params.as_ref().is_some_and(|p| p.shaft.temporal > 0.0);
    pass.set_pipeline(smarch);
    pass.set_bind_group(0, &bg.atmo, &[atmo_i.index(), settings_i.index(), transforms_i.index(), view_i.offset]);
    pass.set_bind_group(1, &bg.cloud, &[]);
    pass.set_bind_group(2, sh, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    if !temporal { return; }
    if let Some(t) = &timing { t.ran.fetch_or(1 << 4, std::sync::atomic::Ordering::Relaxed); }
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("cloud_shaft_resolve"), color_attachments: &[attachment(&tex.swrite)],
        depth_stencil_attachment: None, timestamp_writes: ts(4), occlusion_query_set: None, multiview_mask: None,
    });
    pass.set_pipeline(sres);
    pass.set_bind_group(0, &bg.shaft_resolve, &[]);
    pass.draw(0..3, 0..1);
}

/// Timing span "transparent" begins: an empty pass on the view target, timestamp 10 at its end, so the span is the whole main
/// transparent pass (cloud composite, shaft composite and rain FX quads); rain FX cost is that span with rain minus without (tests/cost.rs).
fn transparent_begin(view: ViewQuery<&ViewTarget>, timing: Option<Res<PassTiming>>, mut ctx: RenderContext) {
    let Some(t) = &timing else { return };
    let target = view.into_inner();
    drop(ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("cloud_ts_transparent"), color_attachments: &[Some(target.get_color_attachment())], depth_stencil_attachment: None,
        timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &t.qs, beginning_of_pass_write_index: None, end_of_pass_write_index: Some(10) }),
        occlusion_query_set: None, multiview_mask: None,
    }));
}

/// Timing span "transparent" ends: an empty pass on the view target, timestamp 11 at its start, then the timestamp queries are resolved
/// (all 14, so this frame's transparent pair is read). The span is the whole main transparent pass; see transparent_begin.
fn transparent_end(view: ViewQuery<&ViewTarget>, timing: Option<Res<PassTiming>>, mut ctx: RenderContext) {
    let Some(t) = &timing else { return };
    let target = view.into_inner();
    t.ran.fetch_or(1 << 5, std::sync::atomic::Ordering::Relaxed);
    drop(ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("cloud_ts_transparent"), color_attachments: &[Some(target.get_color_attachment())], depth_stencil_attachment: None,
        timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &t.qs, beginning_of_pass_write_index: Some(11), end_of_pass_write_index: None }),
        occlusion_query_set: None, multiview_mask: None,
    }));
    let e = ctx.command_encoder();
    e.resolve_query_set(&t.qs, 0..14, &t.resolve, 0);
    e.copy_buffer_to_buffer(&t.resolve, 0, &t.read, 0, 112);
}

struct DrawCloudComposite;
impl<P: PhaseItem> RenderCommand<P> for DrawCloudComposite {
    type Param = ();
    type ViewQuery = (Read<CloudBindGroups>, Read<DynamicUniformIndex<GpuAtmosphere>>, Read<DynamicUniformIndex<GpuAtmosphereSettings>>, Read<AtmosphereTransformsOffset>, Read<ViewUniformOffset>);
    type ItemQuery = ();
    fn render<'w>(_: &P, (bg, atmo_i, settings_i, transforms_i, view_i): ROQueryItem<'w, '_, Self::ViewQuery>, _: Option<ROQueryItem<'w, '_, Self::ItemQuery>>, _: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        pass.set_bind_group(0, &bg.atmo, &[atmo_i.index(), settings_i.index(), transforms_i.index(), view_i.offset]);
        pass.set_bind_group(1, &bg.composite, &[]);
        pass.draw(0..3, 0..1);
        RenderCommandResult::Success
    }
}

struct DrawCloudShaft;
impl<P: PhaseItem> RenderCommand<P> for DrawCloudShaft {
    type Param = ();
    type ViewQuery = (Read<CloudBindGroups>, Read<DynamicUniformIndex<GpuAtmosphere>>, Read<DynamicUniformIndex<GpuAtmosphereSettings>>, Read<AtmosphereTransformsOffset>, Read<ViewUniformOffset>);
    type ItemQuery = ();
    fn render<'w>(_: &P, (bg, atmo_i, settings_i, transforms_i, view_i): ROQueryItem<'w, '_, Self::ViewQuery>, _: Option<ROQueryItem<'w, '_, Self::ItemQuery>>, _: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        pass.set_bind_group(0, &bg.atmo, &[atmo_i.index(), settings_i.index(), transforms_i.index(), view_i.offset]);
        pass.set_bind_group(1, &bg.shaft_comp, &[]);
        pass.draw(0..3, 0..1);
        RenderCommandResult::Success
    }
}
