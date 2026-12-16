// Clouds: code shared by clouds_march / clouds_shadow / clouds_shaft (one copy). Bindings stay in each pass (the shadow pass
// uses group 0, the others group 1), so textures and the uniform come in as arguments. Every constant here is untuned.
import bevy_pbr::atmosphere::{
    bindings::atmosphere,
    bruneton_functions::sample_transmittance_lut_segment,
    functions::{sample_transmittance_lut, sample_density_lut, get_local_r},
};

struct Clouds {
    sun_dir: vec3<f32>,
    coverage_override: f32,
    sun_color: vec3<f32>,
    ambient_scale: f32,
    moon_dir: vec3<f32>,
    extinction: f32,
    moon_color: vec3<f32>,
    max_distance: f32,
    map_origin: vec2<f32>,
    map_size: vec2<f32>,
    world_offset: vec2<f32>,
    wind: vec2<f32>,
    bottom: f32,
    top: f32,
    base_tile: f32,
    detail_tile: f32,
    detail_strength: f32,
    steps: u32,
    // Metres of the far light-march segment.
    light_far: f32,
    // Metres of the first light-march segment.
    light_first: f32,
    light_gain: f32,
    shoulder: f32,
    shoulder_limit: f32,
    frame: u32,
    // debug_view probe mode (0 = off, the shipped look). 1-5 write grey probes, see the fragment.
    debug: u32,
    // Second base-noise scale (m), relative coverage variation 0..1, curl-like detail warp (m). Untuned.
    base_tile2: f32,
    cov_var: f32,
    curl: f32,
    // Panel rain toggle: precip used in place of the map's G channel when >= 0 (-1 = the map).
    precip_override: f32,
    // HZD update (clouds_march.wesl): this frame's pixel offset inside each 4x4 block, and the full render size in pixels.
    march_ox: f32,
    march_oy: f32,
    full_w: f32,
    full_h: f32,
    // 4 = the 4x4 update, 1 = march every pixel every frame (update_div 1, the full-quality reference arm).
    march_div: f32,
    // Tier-2 towers : up to 4 (cloud type, column depth m) stops, padded with the last; tower_d.x <= 0 = off (the flat layer).
    tower_t: vec4<f32>,
    tower_d: vec4<f32>,
    // (coverage, precip, type) used outside the weather map's uv, .w = 1 when set (a far field); 0 = the map's edge clamp.
    background: vec4<f32>,
    // Look constants (config clouds.look). Detail erosion eats the thin edge, so the base threshold widens by cov_boost.
    cov_boost: f32,
    // Tower noise: altitude squash for the base shape, and the share of unsquashed noise in the surface.
    tower_vsq: f32,
    tower_billow: f32,
    // Where the map's edge blends into `background`, fraction of the map size.
    background_blend: f32,
    // The coverage-variation noise tile is base_tile * this.
    vary_tile_mul: f32,
    horizon_step_boost: f32,
    horizon_step_y: f32,
    cheap_empty_steps: f32,
    // Resolve-related march inputs (config resolve): 1 = the light march shares the eye march's jitter (test red arm), golden-step per visit, light jitter pixel offset.
    light_jitter_shared: f32,
    jitter_step: f32,
    light_jitter_offset: vec2<f32>,
    // Storm render constants (config storms.render and the profile shape).
    s_freq: f32, s_vsq: f32, s_vsq_low: f32, s_amb_floor: f32,
    s_amb_var: f32, s_erode: f32, s_gain: f32, s_od_per_m: f32,
    s_amb_k: f32, s_detail_m: f32, s_field_floor: f32, s_range: f32,
    s_steps: f32, s_ds_min: f32, s_near: f32, s_sun_len: f32,
    s_col_len: f32, s_core_flare: f32, s_anvil_wide: f32, s_anvil_p: f32,
    s_shelf_ceil: f32,
    s_curtain_full: f32,
    s_couple: f32,
    // Orographic tile (nephthene_core::orographic, world frame, fixed to the terrain): NW corner (min_x, max_z) in world metres, side
    // length in metres (0 = no tile), and the weight its cover adds to the map's (config orographic.cover_weight).
    oro_origin: vec2<f32>,
    oro_size: f32,
    oro_weight: f32,
    // clouds.air_guard: 1 = guard the air transmittance (air_segment), 0 = Bevy's unguarded ratio (test switch).
    air_guard: u32,
    // clouds.over_terrain: 1 = clouds drawn in front of terrain and the march ends at it, 0 = sky samples only (test switch).
    over_terrain: u32,
    // Terrain grid (rain::HeightGrid) at cloud binding 10: NW corner x and z (m), cell (m), columns, rows.
    g_min: vec2<f32>,
    g_cell: f32,
    g_w: u32,
    g_h: u32,
    // Orographic tile's weight added to the map's cloud type (config orographic.type_weight). 0 = the map's type alone.
    oro_type: f32,
    // clouds.storm_step_opacity: 1 = a storm sample's opacity uses the step taken (ds), 0 = the shell step dt (test switch).
    storm_step_opacity: u32,
    // Edge LOD (config clouds.edge_lod, nephthene_core EdgeLod): on (1) / off (0), step-reduction radii in screen units (x and y -1..1),
    // step multiplier at full reduction, radii over which the share of rays without detail erosion goes 0 -> 1.
    edge_on: f32,
    edge_r0: f32,
    edge_r1: f32,
    edge_step_scale: f32,
    edge_detail_r0: f32,
    edge_detail_r1: f32,
    // clouds.depth_nearest: 1 = the composite tests the nearest cloud front over 3x3 march texels, 0 = the one texel (test switch).
    depth_nearest: u32,
    // Distant cloud LOD (config clouds.far_lod): on (1) / off (0), ray distance (m) where the long steps begin, their count.
    far_on: f32,
    far_m: f32,
    far_samples: f32,
    // 1 = the far steps keep the detail erosion, 0 = base shape only.
    far_detail: f32,
    // clouds.far_lod.past_terrain: 1 = the far steps begin only where the ray is above g_top, the terrain grid's highest point (m); 0 = test switch.
    far_terrain: f32,
    g_top: f32,
    // clouds.skip_empty: 1 = density2_at returns early once the density is known to be zero, 0 = every tap (test switch).
    skip_empty: u32,
    // Formation (config clouds.formation): cloud type varies by +- type_var with the coverage-variation noise; cloud streets: strength,
    // row spacing (m), base-shape stretch along the wind, wobble in row spacings. All 0 / stretch 1 = off.
    type_var: f32,
    street: f32,
    street_m: f32,
    street_stretch: f32,
    street_wobble: f32,
    // clouds.look.ambient_occlusion: sky and ground light dimmed inside the cloud (clouds_march.wesl). 0 = off.
    amb_occ: f32,
    // Unit mean-wind direction (world xz): the rows run along it.
    street_dir: vec2<f32>,
    // clouds.look.ms_a, ms_b, ms_c, ms_fill, ms_k, ms_octaves: multiple scattering in clouds_march.wesl `body_light`.
    ms_a: f32,
    ms_b: f32,
    ms_c: f32,
    ms_fill: f32,
    ms_k: f32,
    ms_octaves: u32,
    // clouds.look.edge_gain, density_top, base_rise, top_fade, base_erode: the density profile in `density2_at`.
    edge_gain: f32,
    density_top: f32,
    base_rise: vec2<f32>,
    top_fade: vec2<f32>,
    base_erode: f32,
    // clouds.look.phase_g_fwd, phase_g_back, phase_back_mix: the dual Henyey-Greenstein phase in `phase`.
    phase_fwd: f32,
    phase_back: f32,
    phase_mix: f32,
    // clouds.column_cover: 1 = coverage is the vertical cloud fraction (density_at), 0 = every voxel thresholded on its own (test switch).
    column_cover: u32,
    // clouds.poster: 1 = the march writes the sun's share of the light (premultiplied) and the composite draws flat tones with a hard
    // silhouette at resolved opacity poster_edge, ramped over poster_aa_px screen pixels (clouds_composite.wesl).
    poster: u32,
    poster_edge: f32,
    poster_aa_px: f32,
    // Radius (resolved-buffer texels) of the four taps the lit share is averaged over (0 = the one texel).
    poster_lit_blur: f32,
    // map.cover_cycle: the map's coverage is multiplied by this (cloud cover through the day and the year; 1 = the map as it is).
    cov_scale: f32,
    // clouds.light_mean_erode: 1 = the light march erodes the base density by the detail's mean (as the shadow pass does), so the sun reaches an eroded edge; 0 = un-eroded base.
    light_mean_erode: u32,
    // clouds.look.ambient_cover: the sky's ambient light under thick cloud falls as 1 / (1 + this x optical depth above the sample); 0 = off.
    ambient_cover: f32,
    // clouds.look.ambient_density_cap: the ambient occlusion reads the un-eroded density capped at this; 0 = the eroded density.
    ambient_density_cap: f32,
    // clouds.light_far_taps: stratified taps in the light march's far segment (1 = one tap).
    light_far_taps: u32,
    // clouds.opaque_alpha: the composite takes a resolved opacity at or above this as 1 (1 = only exactly 1).
    opaque_alpha: f32,
    // clouds.look.air_scale: scale on the aerial in-scatter in front of a cloud sample (1 = as before).
    air_scale: f32,
    // clouds.noise.mips: 1 = the noise taps read the mip level of the sample's footprint (`tap_lod`); 0 = level 0. clouds.look.lod_bias is added to the level.
    noise_mips: u32,
    lod_bias: f32,
    // clouds.high: on (1) / off (0), shell altitude m, tile m, coverage, optical depth overhead, wind multiplier, mode (0 cirrus .. 1 altocumulus), stretch.
    high_on: u32,
    high_alt: f32,
    high_tile: f32,
    high_cover: f32,
    high_od: f32,
    high_wind: f32,
    high_mode: f32,
    high_stretch: f32,
    // clouds.look.air_scale_far_m: distance (m) at which the in-scatter scale is back to 1 (0 = air_scale at every distance).
    air_scale_far_m: f32,
    // clouds.high: gain on the sun's and moon's light, streak width across the wind, density ramp width.
    high_gain: f32,
    high_width: f32,
    high_soft: f32,
    // clouds.column_taper: the column cap's fall per layer depth away from the reference level (0 = same cap at every height).
    column_taper: f32,
    // clouds.high: darkening of a cell's side away from the sun, the distance (m) of the second read of the field for it, the field's offset (m).
    high_shade: f32,
    high_shade_m: f32,
    high_offset: vec2<f32>,
    // clouds.look.light_detail_samples: the first N of the light march's 6 segments run the detail erosion (clouds_march.wesl body_light).
    light_detail: u32,
    // clouds.look.billow_tile_m: tile (m) of the base billows' own erosion, 0 = the base taps' channels (density2_at).
    billow_tile: f32,
    // clouds.look.sky_cone_m: distance (m) of the farthest visibility-cone point above a cloud sample, 0 = off.
    sky_cone_m: f32,
    // clouds.look.sky_cone_taps: how many of the cone's 4 points are read, nearest first.
    sky_cone_taps: u32,
    // clouds.look.sky_cone_k: how fast the sky light falls with the cover above, 0 = off.
    sky_cone_k: f32,
    // clouds.look.ground_cone_k: the same falloff for the ground bounce, from two points below the sample, 0 = off.
    ground_cone_k: f32,
    // orographic.lee_dry: the cover and the tile's precipitation are multiplied by 1 - this x the tile's descent (B) in map_sample. 0 = off.
    oro_dry: f32,
    // clouds.terrain_lift: share of the ground's rise above the layer's base that lifts the local base; clouds.terrain_skirt_m: the density
    // fades to 0 over this height above the ground (clouds_march.wesl `density2_shell`). Both 0 = off.
    terrain_lift: f32,
    terrain_skirt: f32,
}

// Storm cells . One StormCell is nephthene_core::storm::pack's 4 vec4 per cell, field for field (a text-pin test, tests/storm_layout.rs, fails when the order here drifts). xz are world metres (the host subtracts the world offset).
struct StormCell {
    a: vec2<f32>, b: vec2<f32>,
    core_r: f32, base: f32, top: f32, overshoot: f32,
    anvil_r: f32, shift: vec2<f32>, anvil_base: f32,
    precip: f32, gust_r: f32, shelf_low: f32, dir_angle: f32,
}
// `n` live cells in `cells[0..4n]`. Declared at binding 6 on the march, shadow and shaft passes. Drawn by the march (W3a), culled per ray there.
struct Storms {
    n: u32, pad0: u32, pad1: u32, pad2: u32,
    // 4 vec4 per cell (the uniform needs 16-byte strides, StormCell is 64 bytes with a vec2 at offset 36); storm_unpack() builds one.
    cells: array<vec4<f32>, 64>,
}

const PI: f32 = 3.14159265;
const F16_MAX: f32 = 60000.0;

fn remap(v: f32, lo: f32, hi: f32, nlo: f32, nhi: f32) -> f32 {
    return nlo + (v - lo) * (nhi - nlo) / (hi - lo);
}

fn hg(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * c, 1e-4), 1.5));
}

// Dual Henyey-Greenstein lobes for the silver lining: forward (clouds.look.phase_g_fwd), a weaker back lobe (phase_g_back), mixed by
// phase_back_mix. `k` shrinks both per scattering octave.
fn phase(u: Clouds, c: f32, k: f32) -> f32 {
    return mix(hg(c, u.phase_fwd * k), hg(c, u.phase_back * k), u.phase_mix);
}

// Cloud type sets the density-height profile (untuned): 0 stratus is thin with a flat base and a hard top, 0.5 cumulus has a
// flat base and a long soft round top, 1 cumulonimbus fills the layer with a firmer base.
fn gradient(u: Clouds, h: f32, kind: f32) -> f32 {
    let top = profile_top(kind);
    let soft = sin(kind * PI);
    let rise = mix(u.base_rise.x, u.base_rise.y, soft);
    return smoothstep(0.0, rise, h) * (1.0 - smoothstep(top * mix(u.top_fade.x, u.top_fade.y, soft), top, h));
}

// Per-pixel white hash (PCG): a base value per pixel, stepped by the golden ratio per VISIT of that pixel (HZD 4x4: one visit per 16 frames,
// so a per-frame step would land on the coarse 16-frame lattice, 0.8885 per visit, and leave row-constant stripes). The per-visit
// golden step (config resolve.jitter_step) makes the jitter of the running mean stratify. No per-frame random term: it would only add noise to the mean.
fn pcg(v: u32) -> f32 {
    var h = v * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return f32((h >> 22u) ^ h) / 4294967295.0;
}
fn ign(p: vec2<f32>, visit: u32, jstep: f32) -> f32 {
    let k = u32(p.x) + 4096u * u32(p.y);
    return fract(pcg(k) + jstep * f32(visit & 255u));
}

fn atmo_transmittance(r: f32, mu: f32) -> vec3<f32> {
    let R = atmosphere.inner_radius;
    // Below the planet's horizon from here: the body is shadowed by the ground.
    if mu < -sqrt(max(1.0 - (R / r) * (R / r), 0.0)) { return vec3(0.0); }
    return sample_transmittance_lut(r, mu);
}

// ponytail: 8 midpoint samples of the medium's density along the segment. The density is smooth (exponential in height), so 8 keep
// the optical depth close on the longest (90 km) segments; a numeric resolution, not a look value. Lift into config if banding shows.
const AIR_STEPS: f32 = 8.0;

// The air's transmittance over `t` m from radius `r` along `mu` (eye to cloud or shaft): the medium's extinction (Bevy's density
// LUT: absorption + scattering) integrated along the segment, exp(-optical depth), per channel. Bevy's sample_transmittance_lut_segment
// divides two transmittance-LUT samples instead; on long grazing rays at the horizon the far one underflows in the f16 LUT (0/0 drew
// black, x/0 drew white), and a per-channel fallback to the near sample tinted distant clouds blue. `guard` 0 = Bevy's (red arm).
fn air_segment(r: f32, mu: f32, t: f32, guard: u32) -> vec3<f32> {
    if guard == 0u { return sample_transmittance_lut_segment(r, mu, t); }
    let dt = t / AIR_STEPS;
    var od = vec3(0.0);
    for (var i = 0.0; i < AIR_STEPS; i += 1.0) {
        let r_i = get_local_r(r, mu, (i + 0.5) * dt);
        od += (sample_density_lut(r_i, 0.0) + sample_density_lut(r_i, 1.0)) * dt;
    }
    return exp(-od);
}

// Noise mip level (clouds.noise.mips) for a tap `fp` m across (the larger of the pixel's footprint and the step length at the sample's distance)
// on a tile of `tile` m: log2(fp / voxel) + clouds.look.lod_bias, never below the finest level. 0.0 exactly when mips are off, so the tap is the old one.
fn tap_lod(u: Clouds, tex: texture_3d<f32>, fp: f32, tile: f32) -> f32 {
    if u.noise_mips == 0u { return 0.0; }
    return max(log2(max(fp, 1e-3) * f32(textureDimensions(tex).x) / tile) + u.lod_bias, 0.0);
}

// Base shape 0..1 (uniform): the 128^3 Perlin-Worley tile sampled at two incommensurate scales, the second rotated 37 deg about
// the vertical and offset, so no period shows. The mean of two uniforms is triangular; its CDF restores a uniform value, so a
// threshold at 1 - c passes a fraction c of any one level (untuned rotation and offset). Of one level only: a column through the
// layer crosses several unrelated cells of this 3D field, so thresholding each voxel covers far more than c of the sky (density_at).
fn base_shape_at(u: Clouds, base_tex: texture_3d<f32>, ns: sampler, p: vec3<f32>) -> f32 {
    return shape_cdf(base_a(u, base_tex, ns, p, 0.0), base_b(u, base_tex, ns, p, 0.0));
}
// The same at the mip level of a tap `fp` m across (`tap_lod`). The storm cells keep the level-0 form above.
fn base_shape_lod(u: Clouds, base_tex: texture_3d<f32>, ns: sampler, p: vec3<f32>, fp: f32) -> f32 {
    return shape_cdf(base_a(u, base_tex, ns, p, tap_lod(u, base_tex, fp, u.base_tile)), base_b(u, base_tex, ns, p, tap_lod(u, base_tex, fp, u.base_tile2)));
}
// The two taps of base_shape_at and the CDF of their mean, apart so density2_at can stop after the first.
fn base_a(u: Clouds, base_tex: texture_3d<f32>, ns: sampler, p: vec3<f32>, lod: f32) -> f32 {
    return billow(u, textureSampleLevel(base_tex, ns, p / u.base_tile, lod));
}
fn base_b(u: Clouds, base_tex: texture_3d<f32>, ns: sampler, p: vec3<f32>, lod: f32) -> f32 {
    let q = vec3(0.7986 * p.x - 0.6018 * p.z, p.y, 0.6018 * p.x + 0.7986 * p.z) + vec3(3170.0, 910.0, 5230.0);
    return billow(u, textureSampleLevel(base_tex, ns, q / u.base_tile2, lod));
}
// Erosion of the base shape by its own Worley fbm, carving billows (Schneider 2015, clouds.look.base_erode). It only lowers the value,
// so density2_at's skip_empty bound shape_cdf(a, 1.0) stays an upper bound. With billow_tile > 0 it returns t.r: the erosion then happens
// once in density2_at, at its own scale (billow_tile_m). ponytail: the octave weights are the detail fbm's
// (0.625/0.25/0.125 as in density2_at); lift into config if they need tuning.
fn billow(u: Clouds, t: vec4<f32>) -> f32 {
    if u.base_erode <= 0.0 || u.billow_tile > 0.0 { return t.r; }
    return saturate(remap(t.r, u.base_erode * (1.0 - (t.g * 0.625 + t.b * 0.25 + t.a * 0.125)), 1.0, 0.0, 1.0));
}
fn shape_cdf(a: f32, b: f32) -> f32 {
    let m = 0.5 * (a + b);
    return select(2.0 * m * m, 1.0 - 2.0 * (1.0 - m) * (1.0 - m), m > 0.5);
}

// The weather map at world xz (shifted by the world offset), with the orographic tile's share like nephthene_core::orographic::combine:
// cover = min(1, map + oro_weight x tile cover), precip = max(map, tile), type = map + oro_type x min(1, tile cover) so terrain
// cloud can grow a tower (the depth curve is keyed on type). The tile is R cover, G precip, B descent, and adds nothing outside it.
// With oro_dry (orographic.lee_dry) the cover and the tile's precip are multiplied by 1 - oro_dry x descent: the sinking air past a
// crest dries (the foehn gap), as combine does on the CPU.
fn map_sample(u: Clouds, map_tex: texture_2d<f32>, ms: sampler, oro_tex: texture_2d<f32>, os: sampler, xz: vec2<f32>) -> vec4<f32> {
    let c = u.world_offset + xz;
    let uv = vec2((c.x - u.map_origin.x) / u.map_size.x, (u.map_origin.y - c.y) / u.map_size.y);
    var m = textureSampleLevel(map_tex, ms, uv, 0.0);
    if u.background.w > 0.0 {
        let out = max(max(-uv.x, uv.x - 1.0), max(-uv.y, uv.y - 1.0));
        m = vec4(mix(m.xyz, u.background.xyz, saturate(out / u.background_blend)), m.w);
    }
    if u.oro_size <= 0.0 { return m; }
    let ou = vec2(xz.x - u.oro_origin.x, u.oro_origin.y - xz.y) / u.oro_size;
    if any(ou < vec2(0.0)) || any(ou > vec2(1.0)) { return m; }
    let o = textureSampleLevel(oro_tex, os, ou, 0.0);
    if u.oro_dry > 0.0 {
        let dry = saturate(1.0 - u.oro_dry * o.b);
        return vec4(min(m.r + u.oro_weight * o.r, 1.0) * dry, max(m.g, o.g * dry), min(m.b + u.oro_type * o.r, 1.0), m.a);
    }
    return vec4(min(m.r + u.oro_weight * o.r, 1.0), max(m.g, o.g), min(m.b + u.oro_type * o.r, 1.0), m.a);
}

// Tower depth (m) for cloud type `kind`: the piecewise-linear curve of the 4 stops (clamped outside).
fn tower_depth(u: Clouds, kind: f32) -> f32 {
    var d = u.tower_d.x;
    d += (u.tower_d.y - u.tower_d.x) * saturate((kind - u.tower_t.x) / max(u.tower_t.y - u.tower_t.x, 1e-4));
    d += (u.tower_d.z - u.tower_d.y) * saturate((kind - u.tower_t.y) / max(u.tower_t.z - u.tower_t.y, 1e-4));
    d += (u.tower_d.w - u.tower_d.z) * saturate((kind - u.tower_t.z) / max(u.tower_t.w - u.tower_t.z, 1e-4));
    return d;
}

// Top of the cloud type's profile as a fraction of the layer (gradient() is zero above it).
fn profile_top(kind: f32) -> f32 { return mix(0.22, 1.0, kind); }

// (density, density before the detail erosion, cloud type), the densities 0..~2, at world xz, altitude `alt` above the ground and height fraction `h` in the
// layer. `detail` runs the detail erosion; `mean_erode` (shadow pass, no detail lookup) erodes by the detail's mean (wisp ~0.5) so the
// shadow footprint matches what the march draws. With u.skip_empty the lookup returns as soon as the density is known to be zero (same
// result, fewer taps): above or below the cloud type's profile (one map tap), and where the first base tap alone bounds the shape under
// the coverage threshold. Not in tower mode, where the profile's height depends on the shape.
fn density2_at(u: Clouds, base_tex: texture_3d<f32>, detail_tex: texture_3d<f32>, ns: sampler, map_tex: texture_2d<f32>, ms: sampler,
              oro_tex: texture_2d<f32>, os: sampler, xz: vec2<f32>, alt: f32, h_shell: f32, detail: bool, mean_erode: bool, fp: f32) -> vec3<f32> {
    let m = map_sample(u, map_tex, ms, oro_tex, os, xz);
    let tower = u.tower_d.x > 0.0;
    let skip = u.skip_empty != 0u && !tower;
    let p = vec3(xz.x + u.wind.x, alt, xz.y + u.wind.y);
    // Coverage varies from noise at a third, larger scale (the map alone is smooth), relative so zero stays zero. Read before the
    // profile only when the cloud type varies with it (formation.type_var); otherwise after, so the early return saves the tap.
    let vary_uv = vec3(p.x, 0.0, p.z) / (u.base_tile * u.vary_tile_mul) + vec3(0.31, 0.5, 0.77);
    var vary = 0.0;
    var kind = m.b;
    if u.type_var != 0.0 {
        vary = textureSampleLevel(base_tex, ns, vary_uv, tap_lod(u, base_tex, fp, u.base_tile * u.vary_tile_mul)).r;
        kind = saturate(m.b + u.type_var * (2.0 * vary - 1.0));
    }
    var g = 0.0;
    if !tower {
        g = gradient(u, h_shell, kind);
        if skip && g <= 0.0 { return vec3(0.0, 0.0, kind); }
    }
    // The map's coverage follows the cover cycle (map.cover_cycle), clamped like nephthene_core::cycle::scaled; an override is taken as given.
    var cov = select(min(m.r * u.cov_scale, 1.0), u.coverage_override, u.coverage_override >= 0.0);
    // Towers: the base shape sees a vertically squashed altitude (one coherent column per blob).
    var pb = select(p, vec3(p.x, u.bottom + (alt - u.bottom) * u.tower_vsq, p.z), tower);
    if u.type_var == 0.0 { vary = textureSampleLevel(base_tex, ns, vary_uv, tap_lod(u, base_tex, fp, u.base_tile * u.vary_tile_mul)).r; }
    var cov_k = 1.0 + u.cov_var * (2.0 * vary - 1.0);
    if u.street > 0.0 {
        // Cloud streets: rows along the mean wind. The coverage swings across the wind (the same noise bends the rows), and the base
        // shape is sampled compressed along the wind, so its blobs come out stretched along it.
        let across = dot(p.xz, vec2(-u.street_dir.y, u.street_dir.x));
        cov_k *= 1.0 + u.street * cos(2.0 * PI * (across / u.street_m + u.street_wobble * (vary - 0.5)));
        let along = dot(pb.xz, u.street_dir) * (1.0 - 1.0 / u.street_stretch);
        pb = vec3(pb.x - u.street_dir.x * along, pb.y, pb.z - u.street_dir.y * along);
    }
    cov = saturate(cov * cov_k);
    let lo = 1.0 - min(cov * u.cov_boost, 1.0);
    let a = base_a(u, base_tex, ns, pb, tap_lod(u, base_tex, fp, u.base_tile));
    // The shape is the CDF of the mean of two taps: with the second at its maximum (1) the mean is 0.5 (a + 1), in the CDF's upper
    // half, so shape_cdf(a, 1) bounds the shape from above. Under the threshold already: no cloud whatever the second tap holds.
    if skip && shape_cdf(a, 1.0) * g <= lo { return vec3(0.0, 0.0, kind); }
    let bs_col = shape_cdf(a, base_b(u, base_tex, ns, pb, tap_lod(u, base_tex, fp, u.base_tile2)));
    var bs = bs_col;
    if tower { bs = mix(bs_col, base_shape_lod(u, base_tex, ns, p, fp), u.tower_billow); }
    // Tier-2 towers (plan 5.1): the column's depth is the type's curve times sqrt(blob strength); the height fraction is relative to it.
    var h = h_shell;
    if tower {
        h = (alt - u.bottom) / max(tower_depth(u, kind) * sqrt(saturate((bs_col - lo) / max(1.0 - lo, 1e-4))), 50.0);
        g = gradient(u, h, kind);
    }
    // Billows at their own scale (clouds.look.billow_tile_m): erosion by the Worley octaves of a separate tap there, so the billows' size is
    // set apart from the clouds' (Schneider 2015). It fades in over the lowest quarter of the type's profile so the base stays flat. It only
    // lowers bs, so the skip_empty bound above (shape_cdf(a, 1) x g <= lo) still holds. ponytail: the quarter, the tap offset and the octave
    // weights (the detail fbm's) are fixed; lift into config if they need tuning.
    if u.billow_tile > 0.0 && u.base_erode > 0.0 {
        let w = textureSampleLevel(base_tex, ns, pb / u.billow_tile + vec3(0.53, 0.29, 0.71), tap_lod(u, base_tex, fp, u.billow_tile));
        let keep = smoothstep(0.0, 0.25, saturate(h_shell) / profile_top(kind));
        bs = saturate(remap(bs, u.base_erode * keep * (1.0 - (w.g * 0.625 + w.b * 0.25 + w.a * 0.125)), 1.0, 0.0, 1.0));
    }
    var c = saturate(remap(bs * g, lo, 1.0, 0.0, 1.0));
    // Coverage is the vertical cloud fraction (clouds.column_cover). The base shape is uniform per level, so the threshold passes the
    // asked share of ONE level; taken per voxel, a column holds cloud wherever any of its levels passes, which is far more of the sky.
    // So one level decides for the whole column: the middle of the type's full-density band, where the profile is 1. A column whose
    // shape there is under the threshold is clear. The others keep the 3D shape, capped at that level's value: the profile then
    // closes the cloud over its footprint as a dome, and the density falls to 0 at the footprint's edge. The share asked for beyond a
    // whole level (want > 1, the threshold already 0) lifts the cap instead, so the deck closes as coverage goes to 1. The level is
    // looked up only where this voxel passes the threshold itself, so clear air costs what it did.
    if u.column_cover != 0u && c > 0.0 {
        let soft = sin(kind * PI);
        let band = 0.5 * (mix(u.base_rise.x, u.base_rise.y, soft) + profile_top(kind) * mix(u.top_fade.x, u.top_fade.y, soft));
        let ref_alt = u.bottom + band * (u.top - u.bottom);
        let level = base_shape_lod(u, base_tex, ns, vec3(p.x, ref_alt, p.z), fp);
        if level <= lo { return vec3(0.0, 0.0, kind); }
        // clouds.column_taper: the cap falls linearly with the distance from the reference level (0 = the same cap at every height, whose
        // footprint is the same at every height: a vertical wall). The footprint at height z is where the cap clears the threshold, so
        // it shrinks away from the reference level and the wall leans; the reference level's own cap is untouched.
        let level_z = level - u.column_taper * abs(alt - ref_alt) / (u.top - u.bottom);
        c = saturate(remap(min(bs, level_z + max(cov * u.cov_boost - 1.0, 0.0)) * g, lo, 1.0, 0.0, 1.0));
    }
    // clouds.look.edge_gain, a steeper ramp from the edge inward; clouds.look.density_top, density grows toward the type's profile top as in cumulus.
    // Both 1 = off (the branch keeps the default bit-identical). c0 is taken after, so the eroded and the un-eroded density both get it.
    if u.edge_gain != 1.0 || u.density_top != 1.0 { c = saturate(c * u.edge_gain) * mix(1.0, u.density_top, saturate(saturate(h) / profile_top(kind))); }
    let c0 = c;
    h = saturate(h);
    if detail && c > 0.0 {
        // Curl-like warp (untuned): a coarse Worley lookup displaces the detail lookup, so erosion swirls rather than tiles.
        let dp = p / u.detail_tile;
        let cu = textureSampleLevel(detail_tex, ns, dp / 4.7, tap_lod(u, detail_tex, fp, u.detail_tile * 4.7)).gb - 0.5;
        let q = dp + vec3(cu.x, 0.35 * (cu.x - cu.y), cu.y) * (2.0 * u.curl / u.detail_tile);
        let d = textureSampleLevel(detail_tex, ns, q, tap_lod(u, detail_tex, fp, u.detail_tile));
        let dfbm = d.r * 0.625 + d.g * 0.25 + d.b * 0.125;
        // Wispy at the base, billowy at the top, with erosion growing with height (untuned).
        let wisp = mix(dfbm, 1.0 - dfbm, smoothstep(0.1, 0.6, h));
        c = saturate(remap(c, wisp * u.detail_strength * mix(0.8, 1.6, h), 1.0, 0.0, 1.0));
    }
    if mean_erode && !detail {
        c = saturate(remap(c, 0.5 * u.detail_strength * mix(0.8, 1.6, h), 1.0, 0.0, 1.0));
    }
    // Rain-bearing cloud is denser and darker underneath.
    return vec3(vec2(c, c0) * (1.0 + select(m.g, u.precip_override, u.precip_override >= 0.0)), kind);
}

fn density_at(u: Clouds, base_tex: texture_3d<f32>, detail_tex: texture_3d<f32>, ns: sampler, map_tex: texture_2d<f32>, ms: sampler,
              oro_tex: texture_2d<f32>, os: sampler, xz: vec2<f32>, alt: f32, h_shell: f32, detail: bool, mean_erode: bool, fp: f32) -> f32 {
    return density2_at(u, base_tex, detail_tex, ns, map_tex, ms, oro_tex, os, xz, alt, h_shell, detail, mean_erode, fp).x;
}

// ---- Storm cells. Their constants are uniform fields s_* (config storms.render). ----
// Detail erosion only inside s_detail_m ray distance: the detail tile is point-sampled, so further out it only aliases.

fn storm_unpack(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>) -> StormCell {
    return StormCell(v0.xy, v0.zw, v1.x, v1.y, v1.z, v1.w, v2.x, v2.yz, v2.w, v3.x, v3.y, v3.z, v3.w);
}

fn storm_nearest(a: vec2<f32>, b: vec2<f32>, p: vec2<f32>) -> vec2<f32> {
    let ab = b - a;
    let l2 = dot(ab, ab);
    if l2 < 1e-6 { return a; }
    return a + ab * clamp(dot(p - a, ab) / l2, 0.0, 1.0);
}

// nephthene_core::storm_fx::precip_at: the rain curtain under a cell, full inside s_curtain_full x core_r, from the base down.
fn storm_precip(cl: Clouds, c: StormCell, g: vec2<f32>, y: f32) -> f32 {
    if (c.precip <= 0.0 || c.core_r < 1.0 || y < 0.0 || y > c.base) { return 0.0; }
    let d = distance(g, storm_nearest(c.a, c.b, g));
    return c.precip * (1.0 - smoothstep(cl.s_curtain_full * c.core_r, c.core_r, d));
}

// Metres from the cell's axis midpoint beyond which the profile is zero (bounding circle for culling).
fn storm_reach(c: StormCell) -> f32 {
    return 0.5 * length(c.b - c.a) + max(c.core_r * 1.5, max(c.anvil_r, c.gust_r));
}

// Mirror of nephthene_core::storm::profile: analytic envelope 0..1 at world (xz, altitude y). Shape values are the s_* uniforms.
fn storm_profile(cl: Clouds, c: StormCell, g: vec2<f32>, y: f32) -> f32 {
    let q = storm_nearest(c.a, c.b, g);
    let d = distance(g, q);
    var v = 0.0;
    if c.core_r > 1.0 && c.top > c.base {
        let hf = clamp((y - c.base) / max(c.top - c.base, 1.0), 0.0, 1.0);
        let rc = c.core_r * (1.0 + cl.s_core_flare * smoothstep(0.3, 1.0, hf));
        let dr = d / (0.8 * c.core_r * (1.0 + cl.s_core_flare));
        let dome = c.overshoot * max(1.0 - dr * dr, 0.0);
        let rise = max(min(c.top - c.base, 1000.0), 1.0);
        var vert = smoothstep(c.base, c.base + 0.5 * rise, y) * (1.0 - smoothstep(c.top + dome - 0.5 * rise, c.top + dome, y));
        if y > c.top + dome { vert = 0.0; }
        v = max(v, (1.0 - smoothstep(0.6, 1.0, d / rc)) * vert);
    }
    if c.anvil_r > 1.0 && c.core_r > 1.0 && y >= c.anvil_base && y <= c.top && dot(c.shift, c.shift) > 1.0 {
        let sd = normalize(c.shift);
        let r = g - q;
        let s = dot(r, sd);
        let t = dot(r, vec2(-sd.y, sd.x));
        let hw0 = c.core_r * (1.0 + cl.s_core_flare);
        let u = s / c.anvil_r;
        var w = hw0 * sqrt(max(1.0 - (s / hw0) * (s / hw0), 0.0));
        if s >= 0.0 { w = (hw0 + max(cl.s_anvil_wide * c.anvil_r - hw0, 0.0) * smoothstep(0.0, 0.5, u)) * sqrt(1.0 - smoothstep(0.55, 1.0, u)); }
        if w > 1.0 {
            let thick = max(c.top - c.anvil_base, 1.0);
            let uc = clamp(u, 0.0, 1.0);
            let yb = c.anvil_base + 0.6 * thick * smoothstep(0.2, 1.0, uc);
            let a = cl.s_anvil_p * (1.0 - smoothstep(0.6, 1.0, abs(t) / w)) * (1.0 - 0.7 * smoothstep(0.4, 1.0, uc)) * smoothstep(yb, yb + 0.3 * thick, y);
            v = max(v, a);
        }
    }
    let dir = vec2(cos(c.dir_angle), sin(c.dir_angle));
    if c.shelf_low < c.base && c.gust_r > c.core_r && c.core_r > 1.0 && dot(g - q, dir) > 0.0 && y >= c.shelf_low && y <= c.base + (c.base - c.shelf_low) * 2.0 {
        let dr = c.base - c.shelf_low;
        let ef = clamp((d - c.core_r) / max(c.gust_r - c.core_r, 1.0), 0.0, 1.0);
        let radial = smoothstep(c.core_r * 0.8, c.core_r * 1.2, d) * (1.0 - smoothstep(0.7, 1.0, d / c.gust_r));
        let fl = c.base - dr * smoothstep(0.0, 0.7, ef);
        let ce = c.base + dr * (cl.s_shelf_ceil * (1.0 - ef) + 0.5);
        let vert = smoothstep(fl, fl + 0.35 * dr, y) * (1.0 - smoothstep(ce - 0.5 * dr, ce, y));
        let ahead = smoothstep(0.4, 0.95, dot(g - q, dir) / max(d, 1.0));
        v = max(v, 0.8 * radial * vert * ahead);
    }
    return clamp(v, 0.0, 1.0);
}

// Column optical depth straight up from (xz, y0) through cell `c`: two profile taps (the core band and the anvil band) instead of a
// marched chord. storm_fx::column_od marches the same quantity; this is its cheap per-march-sample form.
fn storm_col_cell(u: Clouds, c: StormCell, xz: vec2<f32>, y0: f32) -> f32 {
    let y1 = max(y0, c.base);
    let ya = max(y1, c.anvil_base);
    var od = 0.0;
    if c.anvil_base > y1 { od += storm_profile(u, c, xz, 0.5 * (y1 + c.anvil_base)) * (c.anvil_base - y1); }
    if c.top + c.overshoot > ya { od += storm_profile(u, c, xz, 0.5 * (ya + c.top)) * (c.top - ya); }
    return od * u.s_od_per_m;
}

