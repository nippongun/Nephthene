// Clouds, march pass: renders the cloud layer into a per-view buffer (render world, weather_clouds/render.rs) before the
// opaque pass. Output 0 is premultiplied exposed cloud light (aerial perspective included) with the cloud opacity as alpha;
// output 1 is the cloud depth in metres. clouds_composite.wesl blends it over the sky render_sky drew. Composite math :
//   T_air = transmittance eye -> cloud, S_air = sky-view LUT sky scaled to the eye -> cloud segment,
//   src = shoulder(T_air * L_cloud * exposure) + alpha * S_air * exposure, alpha = 1 - T_cloud (never faded by distance),
// so thick cloud hides the discs at any distance and far cloud converges to the true sky colour.
// Visibility cones (clouds.look.sky_cone_m, sky_cone_k, ground_cone_k): the ambient reads the real cloud above and below each sample.
// The shoulder (config clouds.shoulder, shoulder_limit) is a hue-preserving highlight roll-off on the cloud's own light.
// Lighting: 6-segment light march (25..400 m doubling + one far segment), Nubis in-scatter probability on direct
// light, ambient from the real sky (mean of 5 up-taps of the sky-view LUT, ground bounce below) in place of the old tinted
// sun-coloured term. HZD-style layer (Schneider 2015): weather map
// coverage and cloud type, Perlin-Worley base shape eroded by Worley detail, light marched toward the sun and moon
// through the atmosphere's transmittance LUT, multi-octave scattering (Wrenninge) for silver linings.
// runs at render_scale with a per-frame jittered start (animated IGN); clouds_resolve.wesl accumulates the frames.
// The march is adaptive (HZD 2015): double-length density-only steps until cloud, then full steps, cheap again after 6 empty ones.
import bevy_pbr::atmosphere::{
    bindings::{atmosphere, view},
    bruneton_functions::sample_transmittance_lut_segment,
    functions::{sample_transmittance_lut, sample_sky_view_lut, direction_world_to_atmosphere, uv_to_ray_direction, get_view_position},
};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::clouds_common::{Clouds, Storms, PI, F16_MAX, remap, hg, phase, gradient, profile_top, pcg, ign, atmo_transmittance, base_shape_at, map_sample, density_at, density2_at, StormCell, storm_unpack, storm_reach, storm_profile, storm_col_cell, air_segment};

@group(1) @binding(0) var<uniform> u: Clouds;
@group(1) @binding(1) var base_tex: texture_3d<f32>;
@group(1) @binding(2) var detail_tex: texture_3d<f32>;
@group(1) @binding(3) var noise_sampler: sampler;
@group(1) @binding(4) var map_tex: texture_2d<f32>;
@group(1) @binding(5) var map_sampler: sampler;
@group(1) @binding(6) var<uniform> storms: Storms;
// Live lightning flashes (src/clouds/render.rs FlashGpu): p = world position + glow radius (m), l = colour x cloud_flash_scale,
// od_steps = storm optical-depth samples toward each flash (0 = unoccluded, the legacy glow).
struct Flashes { n: u32, od_steps: u32, pad1: u32, pad2: u32, p: array<vec4<f32>, 4>, l: array<vec4<f32>, 4> }
@group(1) @binding(7) var<uniform> flashes: Flashes;

// Mirrors nephthene_core::lightning::cloud_flash_lux: each flash is a point source softened by its glow radius, times the storm's
// transmittance from the flash to `q` (storm_od over od_steps samples, as the storm's sun light), so the glow spreads through the
// cell's density and fades behind it. ponytail: field clouds outside the storm cells are not on that path; upgrade: their density too.
fn flash_light(q: vec3<f32>) -> vec3<f32> {
    var s = vec3(0.0);
    for (var i = 0u; i < min(flashes.n, 4u); i++) {
        let dv = q - flashes.p[i].xyz;
        var k = 1.0;
        if flashes.od_steps > 0u && storms.n > 0u {
            // ponytail: 1 m only guards the direction of a sample at the flash itself.
            let d = max(length(dv), 1.0);
            k = exp(-storm_od(flashes.p[i].xyz, dv / d, 0.0, d, flashes.od_steps));
        }
        s += k * flashes.l[i].rgb / (dot(dv, dv) + flashes.p[i].w * flashes.p[i].w);
    }
    return s;
}
@group(1) @binding(8) var oro_tex: texture_2d<f32>;
@group(1) @binding(9) var oro_sampler: sampler;
// Terrain heights (rain::HeightGrid, R32Float, unfilterable; grid in u.g_*): the march ends where the ray enters the ground.
@group(1) @binding(10) var ground_tex: texture_2d<f32>;

// ponytail: the literals left in this file (phase g, gradients, Nubis in-scatter constants, octave a/b/c, n*2+8 iteration cap, 5 up-taps at 30 deg) are look-shaping math, untuned; lift into clouds.look as they become knobs.

// (near, far) hits of a ray from `o` along unit `d` with a sphere of radius `r` at the origin; far < 0 = miss.
fn sphere(o: vec3<f32>, d: vec3<f32>, r: f32) -> vec2<f32> {
    let b = dot(o, d);
    let ol = length(o);
    let c = (ol - r) * (ol + r);
    let h = b * b - c;
    if h < 0.0 { return vec2(-1.0); }
    let s = sqrt(h);
    return vec2(-b - s, -b + s);
}

fn ground_at(i: i32, j: i32) -> f32 {
    return textureLoad(ground_tex, vec2<i32>(clamp(i, 0, i32(u.g_w) - 1), clamp(j, 0, i32(u.g_h) - 1)), 0).r;
}
// Ground height (world y, m) at world xz: bilinear, clamped at the grid's edges. Mirrors nephthene_core::rain::HeightGrid::height
// (as clouds_shaft.wesl ground_h).
fn ground_y(xz: vec2<f32>) -> f32 {
    let f = clamp(vec2<f32>((xz.x - u.g_min.x) / u.g_cell - 0.5, (u.g_min.y - xz.y) / u.g_cell - 0.5), vec2<f32>(0.0), vec2<f32>(f32(u.g_w) - 1.0, f32(u.g_h) - 1.0));
    let i = vec2<i32>(floor(f));
    let t = f - floor(f);
    let a = mix(ground_at(i.x, i.y), ground_at(i.x + 1, i.y), t.x);
    let b = mix(ground_at(i.x, i.y + 1), ground_at(i.x + 1, i.y + 1), t.x);
    return mix(a, b, t.y);
}

fn map_at(xz: vec2<f32>) -> vec4<f32> { return map_sample(u, map_tex, map_sampler, oro_tex, oro_sampler, xz); }
// (density, density before the detail erosion, cloud type) of the shell. With clouds.terrain_lift the layer's local base rises with the
// ground under the sample (base = bottom + terrain_lift x the ground's rise above it), and the height fraction is taken in the layer
// left above that base, so the cloud type's profile restarts on a slope that rises into the layer: cloud climbs the slope and caps the
// crest instead of the rock cutting a flat layer. With clouds.terrain_skirt_m the density fades to 0 over that height above the ground,
// so cloud meeting a slope touches it instead of ending where the march enters the rock. Both off: the shell as before, no ground read.
// ponytail: `alt` is the altitude on the planet's sphere and the ground is the flat grid's height, as the march's terrain test; they
// part by the curvature drop (about 30 m at 20 km), small against a skirt. Upgrade: the flat y if a skirt of a few metres is wanted.
fn density2_shell(xz: vec2<f32>, alt: f32, h: f32, detail: bool, mean_erode: bool, fp: f32) -> vec3<f32> {
    if u.terrain_lift <= 0.0 && u.terrain_skirt <= 0.0 {
        return density2_at(u, base_tex, detail_tex, noise_sampler, map_tex, map_sampler, oro_tex, oro_sampler, xz, alt, h, detail, mean_erode, fp);
    }
    let gy = ground_y(xz);
    let base = u.bottom + u.terrain_lift * max(gy - u.bottom, 0.0);
    // ponytail: 1 m floors the local layer's depth only to guard the division where the ground reaches the top (the fraction is then
    // negative or tiny: no cloud); any depth under a step works.
    let hl = select(h, (alt - base) / max(u.top - base, 1.0), u.terrain_lift > 0.0);
    let skirt = select(1.0, smoothstep(0.0, u.terrain_skirt, alt - gy), u.terrain_skirt > 0.0);
    let d = density2_at(u, base_tex, detail_tex, noise_sampler, map_tex, map_sampler, oro_tex, oro_sampler, xz, alt, hl, detail, mean_erode, fp);
    return vec3(d.xy * skirt, d.z);
}
fn density_shell(xz: vec2<f32>, alt: f32, h: f32, detail: bool, mean_erode: bool, fp: f32) -> f32 { return density2_shell(xz, alt, h, detail, mean_erode, fp).x; }
// ---- Storm cells read from the `storms` uniform (the same few functions live in clouds_shadow.wesl; WGSL cannot pass a uniform
// pointer, and passing the 1 KB struct by value hung the GPU). ----
fn cell(i: u32) -> StormCell { return storm_unpack(storms.cells[4u * i], storms.cells[4u * i + 1u], storms.cells[4u * i + 2u], storms.cells[4u * i + 3u]); }

// Sum of cell profiles at a point (cells that overlap add: a front of several cells is darker than one).
fn storm_profile_sum(q: vec3<f32>) -> f32 {
    var s = 0.0;
    for (var i = 0u; i < storms.n; i++) {
        let c = cell(i);
        if q.y < c.shelf_low || q.y > c.top + c.overshoot { continue; }
        let dm = q.xz - 0.5 * (c.a + c.b);
        let r = storm_reach(c);
        if dot(dm, dm) > r * r { continue; }
        s += storm_profile(u, c, q.xz, q.y);
    }
    return s;
}

// Optical depth along `dir` (unit) from p, from `start` m for `len` m in `steps` midpoint samples. Coarser than storm_fx::od_along
// (250 m grid) on purpose: this runs per march sample.
fn storm_od(p: vec3<f32>, dir: vec3<f32>, start: f32, len: f32, steps: u32) -> f32 {
    let ds = len / f32(steps);
    var sum = 0.0;
    for (var i = 0u; i < steps; i++) { sum += storm_profile_sum(p + dir * (start + (f32(i) + 0.5) * ds)); }
    return sum * ds * u.s_od_per_m;
}

// Column optical depth up from (xz, y0) through every cell in reach.
fn storm_col(xz: vec2<f32>, y0: f32) -> f32 {
    var od = 0.0;
    for (var i = 0u; i < storms.n; i++) {
        let c = cell(i);
        let dm = xz - 0.5 * (c.a + c.b);
        let r = storm_reach(c);
        if dot(dm, dm) > r * r { continue; }
        od += storm_col_cell(u, c, xz, y0);
    }
    return od;
}

// (density 0..1, height fraction in the densest cell) of the storm cells at world xz, altitude alt. Noise is cell-relative so the
// structure travels with the cell. `detail` runs the detail erosion (wispy underside, billowy top, as the shell does).
fn storm_at(xz: vec2<f32>, alt: f32, detail: bool) -> vec3<f32> {
    var best = vec3(0.0);
    for (var i = 0u; i < storms.n; i++) {
        let c = cell(i);
        if alt < c.shelf_low || alt > c.top + c.overshoot { continue; }
        let dm = xz - 0.5 * (c.a + c.b);
        let r = storm_reach(c);
        if dot(dm, dm) > r * r { continue; }
        let pr = storm_profile(u, c, xz, alt);
        if pr <= 0.0 { continue; }
        let rel = xz - c.a;
        let hs = saturate((alt - c.base) / max(c.top - c.base, 1.0));
        // Flat strata near the base and shelf (vertically squashed lookups), isotropic billows above (no vertical streaks).
        let vsq = mix(u.s_vsq_low, u.s_vsq, smoothstep(0.0, 0.3, hs));
        let n = base_shape_at(u, base_tex, noise_sampler, vec3(rel.x, alt * vsq, rel.y) * u.s_freq);
        var d = saturate((pr - u.s_erode * (1.0 - n)) * u.s_gain);
        if detail && d > 0.0 {
            let dp = vec3(xz.x + u.wind.x, alt, xz.y + u.wind.y) / u.detail_tile;
            let dd = textureSampleLevel(detail_tex, noise_sampler, dp, 0.0);
            let dfbm = dd.r * 0.625 + dd.g * 0.25 + dd.b * 0.125;
            let wisp = mix(dfbm, 1.0 - dfbm, smoothstep(0.1, 0.6, hs));
            d = saturate(remap(d, wisp * u.detail_strength * mix(0.8, 1.6, hs), 1.0, 0.0, 1.0));
        }
        if d > best.x { best = vec3(d, hs, n); }
    }
    return best;
}

// Shell plus storm cells (the light march sees both). With no storms this is exactly the shell, as before.
fn density(xz: vec2<f32>, alt: f32, h: f32, detail: bool, mean_erode: bool, fp: f32) -> f32 {
    if storms.n == 0u { return density_shell(xz, alt, h, detail, mean_erode, fp); }
    var d = 0.0;
    if h >= 0.0 && h <= 1.0 { d = density_shell(xz, alt, h, detail, mean_erode, fp); }
    return max(d, storm_at(xz, alt, detail).x);
}

// Storm cells: rays are culled against each cell's bounding cylinder and altitude slab; the march covers the hull of the hits.
// Range, steps, min step, light-march end, sun chord and column lengths are the s_* uniforms.

// Hull (t start, t end) in ray metres of the ray's passes through the storm cells; end <= start = no storm on this ray.
fn storm_interval(o: vec3<f32>, d: vec3<f32>, R: f32, alt0: f32) -> vec2<f32> {
    var s0 = 1e30;
    var s1 = 0.0;
    for (var i = 0u; i < storms.n; i++) {
        let c = cell(i);
        let reach = storm_reach(c);
        if reach < 1.0 { continue; }
        let lo = c.shelf_low;
        let hi = c.top + c.overshoot;
        var ai = vec2(0.0);
        if alt0 < lo { ai = vec2(sphere(o, d, R + lo).y, sphere(o, d, R + hi).y); }
        else if alt0 < hi {
            let hb = sphere(o, d, R + lo);
            ai = vec2(0.0, select(sphere(o, d, R + hi).y, hb.x, hb.x > 0.0));
        }
        if ai.y <= ai.x { continue; }
        let f = view.world_position.xz - 0.5 * (c.a + c.b);
        let a2 = dot(d.xz, d.xz);
        let b2 = dot(f, d.xz);
        let c2 = dot(f, f) - reach * reach;
        var hr = vec2(0.0, 1e30);
        if a2 < 1e-8 { if c2 > 0.0 { continue; } }
        else {
            let disc = b2 * b2 - a2 * c2;
            if disc < 0.0 { continue; }
            let sq = sqrt(disc);
            hr = vec2((-b2 - sq) / a2, (-b2 + sq) / a2);
        }
        let a0 = max(max(ai.x, hr.x), 0.0);
        let a1 = min(min(ai.y, hr.y), u.s_range);
        if a1 > a0 { s0 = min(s0, a0); s1 = max(s1, a1); }
    }
    return vec2(s0, s1);
}

// Light reaching point `p` (planet-centred) from a body along `l`, scattered toward the eye (cosine `cv`).
// `h` height fraction, `base` cheap density at the sample (Nubis in-scatter probability, untuned constants).
fn body_light(p: vec3<f32>, r: f32, xz: vec2<f32>, alt: f32, l: vec3<f32>, color: vec3<f32>, cv: f32, rb: f32, rt: f32, jit: f32, h: f32, base: f32, foot: f32) -> vec3<f32> {
    if dot(color, color) <= 0.0 { return vec3(0.0); }
    let ta = atmo_transmittance(r, dot(p / r, l));
    if dot(ta, ta) <= 0.0 { return vec3(0.0); }
    // Segments first*2^j, j = 0..4, then one far segment (Frostbite 2016 s5.5.2), sampled near the midpoint (untuned).
    var od = 0.0;
    var start = 0.0;
    for (var j = 0u; j < 6u; j++) {
        let len = select(u.light_first * f32(1u << j), u.light_far, j == 5u);
        // clouds.light_far_taps: the far segment takes this many taps, stratified over it, each in the middle half of its own share (1 = the one tap).
        // One density call site for every case: a second one changes how the shader compiler contracts the one-tap path (1 px at 1 level).
        let tp = select(1u, max(u.light_far_taps, 1u), j == 5u);
        let share = len / f32(tp);
        for (var m = 0u; m < tp; m++) {
            let q = l * (start + share * (f32(m) + 0.25 + 0.5 * jit));
            let a = alt + q.y;
            // The first light_detail segments (25 m, 50 m, ... with light_first_m 25) run the detail erosion, so bumps shade each other; past them the mean erosion stands in for the detail. 0 = base density only (the look before).
            od += density(xz + q.xz, a, (a - (rb - atmosphere.inner_radius)) / (rt - rb), j < u.light_detail, u.light_mean_erode != 0u && j >= u.light_detail, max(foot, share)) * share;
        }
        start += len;
    }
    od *= u.extinction;
    var s = 0.0;
    var a = 1.0;
    var b = 1.0;
    var k = 1.0;
    for (var o = 0u; o < u.ms_octaves; o++) {
        s += a * exp(-od * b) * phase(u, cv, k);
        a *= u.ms_a;
        b *= u.ms_b;
        k *= u.ms_c;
    }
    // Transmittance of a slab that scatters without absorbing (two-stream, Meador & Weaver 1980): the light the octaves lose deep in the cloud. clouds.look.ms_fill, 0 = off.
    if u.ms_fill > 0.0 {
        s += u.ms_fill * (0.25 / PI) / (1.0 + u.ms_k * od);
    }
    // In-scatter probability (Nubis 2017), strongest looking away from the body; untuned.
    let hc = saturate(h);
    let depth_p = 0.05 + pow(max(base, 1e-4), remap(clamp(hc, 0.3, 0.85), 0.3, 0.85, 0.5, 2.0));
    let vert_p = pow(saturate(remap(clamp(hc, 0.07, 0.14), 0.07, 0.14, 0.1, 1.0)), 0.8);
    let pr = vert_p * mix(1.0, depth_p, saturate(0.5 - 0.5 * cv));
    return color * ta * s * pr;
}

fn ign_f(p: vec2<f32>) -> f32 {
    return ign(p, u.frame / u32(u.march_div * u.march_div), u.jitter_step);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

// Pixels without cloud: clear in the shipped look, opaque black under a debug probe so the probe reads every pixel.
struct MarchOut {
    @location(0) color: vec4<f32>,
    // Cloud depth in metres, 0 = no cloud.
    @location(1) depth: f32,
    // Lightning light on the cloud (exposed, no alpha), read only by the composite: kept out of the temporal history so a flash does not smear.
    @location(2) flash: vec4<f32>,
}

fn none() -> MarchOut {
    return MarchOut(select(vec4(0.0), vec4(0.0, 0.0, 0.0, 1.0), u.debug != 0u), 0.0, vec4(0.0));
}

// clouds.look.air_scale at a cloud `d` metres away. Without AIR_FAR (clouds.look.air_scale_far_m is 0) it is air_scale: the far term is compiled in
// only while the knob is on (a runtime branch let the compiler contract the march differently, 1 level at one pixel).
// With it the scale returns to 1 with the distance, smoothstep over 0.25..1 of air_scale_far_m, so far clouds keep their haze.
// ponytail: the 0.25 start keeps near bases at air_scale; upgrade path: by the air's optical depth.
@if(!AIR_FAR)
fn air_scale_at(u: Clouds, d: f32) -> f32 { return u.air_scale; }

@if(AIR_FAR)
fn air_scale_at(u: Clouds, d: f32) -> f32 { return mix(u.air_scale, 1.0, smoothstep(0.25 * u.air_scale_far_m, u.air_scale_far_m, d)); }

@fragment
fn march(in: FullscreenVertexOutput) -> MarchOut {
    // HZD 4x4: this target is 1/4 x 1/4 of the render size; each texel marches one pixel of its 4x4 block, offset by the frame.
    let fp = floor(in.position.xy) * u.march_div + vec2(u.march_ox, u.march_oy);
    let d = uv_to_ray_direction((fp + 0.5) / vec2(u.full_w, u.full_h));
    let R = atmosphere.inner_radius;
    let alt0 = max(view.world_position.y, 0.0);
    let o = vec3(0.0, R + alt0, 0.0);
    // Below the horizon the ray meets the ground (Bevy's planet) at t_gnd. With clouds.over_terrain the march runs up to it (clouds
    // below a raised camera, in front of the ground); without it nothing of ours shows there (the old rule).
    let t_gnd = sphere(o, d, R).x;
    if t_gnd > 0.0 && u.over_terrain == 0u { return none(); }

    let rb = R + u.bottom;
    let rt = R + u.top;
    var t0 = 0.0;
    var t1 = 0.0;
    if alt0 < u.bottom {
        t0 = sphere(o, d, rb).y;
        t1 = sphere(o, d, rt).y;
    } else if alt0 < u.top {
        let hb = sphere(o, d, rb);
        t1 = select(sphere(o, d, rt).y, hb.x, hb.x > 0.0);
    }
    t1 = min(t1, u.max_distance);
    if t_gnd > 0.0 { t1 = min(t1, t_gnd); }
    var si = vec2(1e30, 0.0);
    if storms.n > 0u { si = storm_interval(o, d, R, alt0); }
    if t_gnd > 0.0 { si.y = min(si.y, t_gnd); }
    let has_sh = t1 > t0;
    let has_st = si.y > si.x;
    let s0 = si.x;
    let s1 = si.y;

    var tr = 1.0;
    var lum = vec3(0.0);
    var lum_f = vec3(0.0);
    // Split of `lum` into direct sun/moon light and sky ambient (only read when u.debug or u.poster is set).
    var lum_d = vec3(0.0);
    var lum_a = vec3(0.0);
    // Transmittance-weighted front depth of the cloud (Frostbite 2016 eq. 21): sum(T*t) / sum(T) over in-cloud samples.
    var wsum = 0.0;
    // Storm shade on the air in front of the cloud (opacity-weighted mean sky visibility of the samples; 1 = no storm).
    var av_sum = 0.0;
    var av_w = 0.0;
    var wt = 0.0;
    // Altitude (m) where the transmittance first falls under 0.5, written only by debug probe 6 (-1: it never does).
    var top_alt = -1.0;
    // Debug probe 7: the shell density of the last sample taken (0 after a cheap empty one) and, once the ray enters the terrain, that
    // sample's density (the cloud meeting the rock; -1 = the ray never entered it).
    var last_d = 0.0;
    var contact = -1.0;
    var thick = false;
    if has_sh || has_st {
        // Low rays cross the shell obliquely: up to horizon_step_boost x the steps near the horizon so far clouds do not smear into step hatching.
        // Edge LOD (clouds.edge_lod): a rectilinear view spends more pixels per degree toward the screen edges, so rays there take fewer
        // steps and a dithered share of them skips the detail erosion (the temporal resolve averages the dither). Off: n and detail unchanged.
        let edge = u.edge_on > 0.5;
        let er = length((fp + 0.5) / vec2(u.full_w, u.full_h) * 2.0 - 1.0);
        let ks = select(0.0, smoothstep(u.edge_r0, u.edge_r1, er), edge);
        let n = max(floor(f32(u.steps) * mix(u.horizon_step_boost, 1.0, smoothstep(0.0, u.horizon_step_y, d.y)) * mix(1.0, u.edge_step_scale, ks)), 1.0);
        // Distant LOD (clouds.far_lod): up to tn the march is unchanged (same step length: a ray that ends before tn matches the full march); the
        // steps past tn are replaced by far_samples long steps (with detail erosion only if far_detail). Off or unclipped: tn = t1, the full march.
        // With far_terrain the long steps begin only once the ray is above the terrain's highest point (never for a ray that stays below it, or
        // that comes down below it from above):
        // the terrain is tested at the samples only, so a long step jumped over a ridge and drew the cloud behind it over the ridge.
        let y0 = view.world_position.y;
        // From above the peaks, a ray that comes down below them inside the march takes no long steps either (it could jump a ridge on the way down).
        // ponytail: flat-world altitude along the ray (y0 + d.y t); the planet's curvature lifts a ray by a few hundred m over 60 km, which only
        // makes this test keep far steps a little longer on grazing rays. Upgrade: test the altitude on the sphere if a host scene shows it.
        var t_clear = 0.0;
        if u.far_terrain > 0.5 && u.over_terrain != 0u {
            if y0 < u.g_top { t_clear = select(1e30, (u.g_top - y0) / d.y, d.y > 0.0); }
            else if d.y < 0.0 && (y0 - u.g_top) / -d.y < t1 { t_clear = 1e30; }
        }
        let far_m = max(u.far_m, t_clear);
        let far = u.far_on > 0.5 && t1 > max(far_m, t0);
        let tn = select(t1, max(far_m, t0), far);
        let dt_far = (t1 - tn) / u.far_samples;
        // Whole shell past the start: long steps from the beginning. Only when far: a ray with no shell (t1 <= t0, storm only) keeps the
        // old (t1 - t0) / n (far off once gave those rays dt 0, which broke G32's red arm).
        var far_mode = far && tn <= t0;
        var dt = select((t1 - t0) / n, dt_far, far_mode);
        let cs = dot(d, u.sun_dir);
        let cm = dot(d, u.moon_dir);
        let jit = ign_f(fp);
        // The sun/moon light march gets its OWN jitter. Sharing `jit` correlates the light-sample offset with the eye-sample altitude
        // offset, so the average over jitter keeps a bias that varies with altitude: horizontal streak lines in lit cloud bodies (more steps hide them).
        // resolve.light_jitter_shared = true restores the shared jitter (test red arm).
        let jl = select(ign_f(fp + u.light_jitter_offset), jit, u.light_jitter_shared > 0.5);
        // Edge LOD detail: the ray keeps detail erosion unless its own jitter falls under the edge share (always kept when off).
        let use_detail = !edge || jl >= smoothstep(u.edge_detail_r0, u.edge_detail_r1, er);
        // Sky ambient : L_top = mean of 5 up-taps of the sky-view LUT at the eye, L_gnd = ground bounce of the bodies + sky.
        let ce = get_view_position();
        let re = length(ce);
        var l_top = sample_sky_view_lut(re, direction_world_to_atmosphere(vec3(0.0, 1.0, 0.0)));
        for (var q = 0u; q < 4u; q++) {
            let az = f32(q) * 1.5707963;
            // 30 deg elevation (untuned tap layout).
            l_top += sample_sky_view_lut(re, direction_world_to_atmosphere(vec3(0.866 * cos(az), 0.5, 0.866 * sin(az))));
        }
        l_top *= 0.2;
        let e_gnd = u.sun_color * atmo_transmittance(R, u.sun_dir.y) * max(u.sun_dir.y, 0.0)
            + u.moon_color * atmo_transmittance(R, u.moon_dir.y) * max(u.moon_dir.y, 0.0) + PI * l_top;
        let l_gnd = atmosphere.ground_albedo / PI * e_gnd;
        let ds = max((s1 - s0) / u.s_steps, u.s_ds_min);
        // Angle one pixel of the full-size image spans at this one.
        let px_ang = length(uv_to_ray_direction((fp + vec2(1.0, 0.0) + 0.5) / vec2(u.full_w, u.full_h)) - d);
        var t = select(t0 + dt * jit, s0 + ds * jit, has_st && (!has_sh || s0 < t0));
        let t_end = select(t0 + dt * n, t1, far);
        var cheap = true;
        var empty = 0u;
        let cap = select(0u, u32(n) * 2u + 8u + select(0u, u32(u.far_samples) * 2u, far), has_sh) + select(0u, u32(u.s_steps) * 2u + 8u, has_st);
        for (var i = 0u; i < cap; i++) {
            if tr < 0.01 { thick = true; break; }
            let in_sh = has_sh && t >= t0 && t < t_end;
            let in_st = has_st && t >= s0 && t < s1;
            if !in_sh && !in_st {
                // Between intervals: jump to the next one ahead, else done.
                var nx = 1e30;
                if has_sh && t < t0 { nx = t0 + dt * jit; }
                if has_st && t < s0 { nx = min(nx, s0 + ds * jit); }
                if nx > 1e29 { break; }
                t = nx;
                continue;
            }
            let p = o + d * t;
            let r = length(p);
            let h = (r - rb) / (rt - rb);
            // Footprint of this sample for the noise mips (clouds.noise.mips): the pixel's width at this distance (the light march widens it to its own tap spacing).
            let foot = t * px_ang;
            let xz = view.world_position.xz + d.xz * t;
            // The ray has entered the terrain: nothing beyond it shows (clouds.over_terrain).
            if u.over_terrain != 0u && view.world_position.y + d.y * t < ground_y(xz) { contact = last_d; break; }
            let alt = r - R;
            let inside = h >= 0.0 && h <= 1.0;
            // Into the far part: long steps from here, re-jittered over the long step (the near phase would cover only dt of each dt_far),
            // no cheap mode (a long cheap stride would back up a whole far step).
            let in_far = far && in_sh && t >= tn;
            if in_far && !far_mode { far_mode = true; dt = dt_far; cheap = false; t = tn + dt_far * jit; continue; }
            if cheap && !in_st {
                // Density without detail: if any, back up one full step and march properly from there.
                if inside && density_shell(xz, alt, h, false, false, foot) > 0.0 { cheap = false; empty = 0u; t = max(t - dt, t0); } else { t += dt; last_d = 0.0; } // a 2*dt coarse stride skipped thin layers by altitude, which showed as horizontal bands
                continue;
            }
            var d2 = vec3(0.0);
            if in_sh && inside { d2 = density2_shell(xz, alt, h, use_detail && (!in_far || u.far_detail > 0.5), false, foot); }
            var dens = d2.x;
            last_d = d2.x;
            var sv = vec3(0.0);
            if in_st { sv = storm_at(xz, alt, use_detail && t < u.s_detail_m); }
            let storm_dom = sv.x > dens;
            dens = max(dens, sv.x);
            if dens > 0.0 {
                empty = 0u;
                let sigma = dens * u.extinction;
                var sd = vec3(0.0);
                var sa = vec3(0.0);
                var air_vis = 1.0;
                if storm_dom {
                    // Black bases: the local light march sees the cell's own density; beyond it the sun is cut by the analytic
                    // chord, the sky ambient by the column above, and the ground bounce by the storm's shadow on the ground below.
                    let hs = sv.y;
                    let base = saturate(storm_at(xz, alt, false).x);
                    let q = vec3(xz.x, alt, xz.y);
                    sd = body_light(p, r, xz, alt, u.sun_dir, u.sun_color, cs, rb, rt, jl, hs, base, foot)
                        * exp(-storm_od(q, u.sun_dir, u.s_near, u.s_sun_len, 6u));
                    if dot(u.moon_color, u.moon_color) > 0.0 {
                        sd += body_light(p, r, xz, alt, u.moon_dir, u.moon_color, cm, rb, rt, jl, hs, base, foot)
                            * exp(-storm_od(q, u.moon_dir, u.s_near, u.s_sun_len, 6u));
                    }
                    // Slate, not black: a floor on the sky visibility, varied by the cell's own noise.
                    let amb_vis = max(exp(-u.s_amb_k * storm_col(xz, alt)), u.s_amb_floor) * (1.0 - u.s_amb_var + 2.0 * u.s_amb_var * sv.z);
                    let gnd_vis = max(exp(-storm_od(vec3(xz.x, 0.0, xz.y), u.sun_dir, 0.0, u.s_sun_len, 4u) - u.s_amb_k * storm_col(xz, 0.0)), u.s_amb_floor);
                    sa = 0.5 * mix(l_gnd * gnd_vis, l_top * amb_vis, hs) * u.ambient_scale;
                    air_vis = amb_vis;
                } else {
                    // The sample's own density before the detail erosion: d2.y, or the same lookup again (skip_empty off, the red arm).
                    var base = saturate(d2.y);
                    if u.skip_empty == 0u { base = saturate(density_shell(xz, alt, h, false, false, foot)); }
                    sd = body_light(p, r, xz, alt, u.sun_dir, u.sun_color, cs, rb, rt, jl, h, base, foot)
                        + body_light(p, r, xz, alt, u.moon_dir, u.moon_color, cm, rb, rt, jl, h, base, foot);
                    // Sky light: one hemisphere, isotropic; ground bounce below, the real sky above (rising with height).
                    // Sky light under thick cloud (clouds.look.ambient_cover): diffuse transmission through a non-absorbing slab, two-stream,
                    // is 1 / (1 + 0.75 (1 - g) od) (Meador & Weaver 1980; Bohren 1987), so ambient_cover stands for 0.75 (1 - g). od_up is the
                    // optical depth from the sample up to its column's profile top, as dense as the un-eroded sample. The ground bounce is
                    // the ground's light after the whole column (the ground lies in the cloud's shadow): od_col, the same transmission.
                    // The sky/ground weight then runs over the cloud's own profile, not the whole layer (a thin type tops out at a fraction of it).
                    let ptop = profile_top(d2.z);
                    // ambient_density_cap > 0: the density of the cloud above and below is the un-eroded one capped at it (see config).
                    var od_up = u.extinction * base * max(ptop - saturate(h), 0.0) * (rt - rb);
                    var od_col = u.extinction * base * ptop * (rt - rb);
                    var rho = base;
                    if u.ambient_density_cap > 0.0 {
                        rho = min(base, u.ambient_density_cap);
                        od_up = u.extinction * rho * max(ptop - saturate(h), 0.0) * (rt - rb);
                        od_col = u.extinction * rho * ptop * (rt - rb);
                    }
                    // Visibility cones (clouds.look.sky_cone_m): the real cloud above the sample dims the sky light (sky_cone_k) and the cloud
                    // below dims the ground bounce (ground_cone_k), where the uniform-column terms above assume the column is as dense as the
                    // sample. Folded into l_sky / l_gb, so both ambient forms below see it. ponytail: points at 1/8, 1/4, 1/2, 1 of sky_cone_m
                    // (an octave-spaced cone, equal weights), the first two of them below; lift into config if it needs tuning.
                    var open = 1.0;
                    var gk = 1.0;
                    if u.sky_cone_m > 0.0 {
                        let span = u.top - u.bottom;
                        if u.sky_cone_k > 0.0 {
                            let n = min(u.sky_cone_taps, 4u);
                            var cover = 0.0;
                            for (var i = 0u; i < n; i++) {
                                let dz = u.sky_cone_m * exp2(f32(i) - 3.0);
                                cover += density(xz, alt + dz, (alt + dz - u.bottom) / span, false, false, max(foot, dz));
                            }
                            open = exp(-u.sky_cone_k * cover / f32(n));
                        }
                        if u.ground_cone_k > 0.0 {
                            var gcover = 0.0;
                            for (var i = 0u; i < 2u; i++) {
                                let dz = u.sky_cone_m * exp2(f32(i) - 3.0);
                                gcover += density(xz, alt - dz, (alt - dz - u.bottom) / span, false, false, max(foot, dz));
                            }
                            gk = exp(-u.ground_cone_k * gcover * 0.5);
                        }
                    }
                    let l_sky = l_top * open / (1.0 + u.ambient_cover * od_up);
                    let l_gb = l_gnd * gk / (1.0 + u.ambient_cover * od_col);
                    let hw = select(saturate(h), saturate(h / max(ptop, 1e-4)), u.ambient_cover > 0.0); // ponytail: floor against a zero profile top; any value under the smallest real top works
                    sa = 0.5 * mix(l_gb, l_sky, hw) * u.ambient_scale;
                    if u.amb_occ > 0.0 {
                        // Ambient occlusion (clouds.look.ambient_occlusion): the sky's light crosses the cloud above the sample, the
                        // ground's the cloud below it, each taken as dense as the sample itself (Hillaire 2016), up to the type's
                        // profile top and down to the layer's base.
                        // ambient_density_cap > 0: the capped un-eroded density, not the eroded sample, which jumps inside a step.
                        var k = u.amb_occ * sigma * (rt - rb);
                        if u.ambient_density_cap > 0.0 { k = u.amb_occ * u.extinction * rho * (rt - rb); }
                        let hs = hw;
                        sa = 0.5 * (l_gb * (1.0 - hs) * exp(-k * hs) + l_sky * hs * exp(-k * max(profile_top(d2.z) - hs, 0.0))) * u.ambient_scale;
                    }
                    if storms.n > 0u {
                        // Field cloud under or near a storm sits in its shadow: the same chord and column as the storm's own samples.
                        let q = vec3(xz.x, alt, xz.y);
                        // Light floor (bisect 2026-10-20: no floor made field clouds black slabs under an anvil). Untuned.
                        let av = max(exp(-u.s_amb_k * storm_col(xz, alt)), u.s_field_floor);
                        sd *= max(exp(-storm_od(q, u.sun_dir, u.s_near, u.s_sun_len, 6u)), u.s_field_floor);
                        sa *= av;
                        air_vis = av;
                    }
                }
                let s = sd * u.light_gain + sa;
                // Opacity over the step actually taken: storm samples advance by ds (see `adv` below). The shell step dt is negative on
                // rays with no shell interval (t1 clamped to max_distance < t0): transmittance above 1, a white strip on the horizon.
                let ts = exp(-sigma * select(select(ds, dt, in_sh), dt, u.storm_step_opacity == 0u));
                // Lightning: integrated like `lum` but kept apart, so it skips the shoulder and the history.
                if flashes.n > 0u {
                    let sf = flash_light(vec3(xz.x, alt, xz.y));
                    lum_f += tr * (sf - sf * ts);
                }
                av_sum += tr * (1.0 - ts) * air_vis;
                av_w += tr * (1.0 - ts);
                // Energy-conserving integration over the step (Hillaire 2016).
                let e = tr * (s - s * ts);
                lum += e;
                if u.debug != 0u || u.poster != 0u {
                    lum_d += tr * (sd * u.light_gain - sd * u.light_gain * ts);
                    lum_a += tr * (sa - sa * ts);
                    if u.debug == 6u && top_alt < 0.0 && tr * ts <= 0.5 { top_alt = alt; }
                }
                wsum += tr;
                wt += tr * t;
                tr *= ts;
            } else {
                empty++;
                if empty >= u32(u.cheap_empty_steps) && !in_st && !in_far { cheap = true; }
            }
            var adv = select(ds, dt, in_sh);
            if !in_sh && has_sh && t < t0 { adv = min(adv, t0 - t + 1.0); }
            t += adv;
        }
        if tr < 0.01 { thick = true; }
    }
    // ponytail: probes 7 and 8 write a depth of 1 m so the composite draws them over the terrain too (any depth nearer than the scene works).
    if u.debug == 7u { return MarchOut(vec4(vec3(saturate(contact)), 1.0), 1.0, vec4(0.0)); }
    if u.debug == 8u && wsum <= 0.0 { return MarchOut(vec4(0.0, 0.0, 0.0, 1.0), 1.0, vec4(0.0)); }
    if wsum <= 0.0 { return none(); }
    let tc = wt / wsum;
    let alpha = select(1.0 - tr, 1.0, thick);

    // Air between the eye and the cloud: transmittance, and the sky-view LUT sky scaled to that segment.
    let c = get_view_position();
    let rc = length(c);
    let mu = dot(d, c / rc);
    let t_air = air_segment(rc, mu, tc, u.air_guard);
    let t_inf = sample_transmittance_lut(rc, mu);
    let s_sky = sample_sky_view_lut(rc, direction_world_to_atmosphere(d));
    // clouds.look.air_scale scales the in-scatter only, never t_air: a look knob for hosts whose cloud bases should read neutral grey
    // rather than navy. Physically that air is there, and it still dims what is behind it.
    let s_air = min(s_sky * (vec3(1.0) - t_air) / max(vec3(1.0) - t_inf, vec3(1e-4)), s_sky) * air_scale_at(u, tc);

    var rgb = lum * t_air * view.exposure;
    if u.debug != 0u {
        // Probes (grey, opaque). 1: exposed max channel before the shoulder, /8. 2: direct sun/moon light, /8.
        // 3: sky ambient, /8 (both luminance). 4: cloud alpha. 5: cloud depth over max_distance. 6: altitude where the transmittance
        // first crosses 0.5, over the layer (0 at the base, 1 at the top; 0 where it never does). 7 (above): terrain contact. 8: cloud
        // alpha as 4, drawn over the terrain too (0 on bare ground).
        // ponytail: 0.5 is the half-transmittance convention for "the top of an opaque column"; no reason to tune it.
        var v = 0.0;
        if u.debug == 1u { v = max(rgb.r, max(rgb.g, rgb.b)) / 8.0; }
        else if u.debug == 2u { v = luma(lum_d * t_air * view.exposure) / 8.0; }
        else if u.debug == 3u { v = luma(lum_a * t_air * view.exposure) / 8.0; }
        else if u.debug == 4u || u.debug == 8u { v = alpha; }
        else if u.debug == 6u { v = saturate((top_alt - u.bottom) / (u.top - u.bottom)) * select(0.0, 1.0, top_alt >= 0.0); }
        else { v = tc / u.max_distance; }
        return MarchOut(vec4(vec3(v), 1.0), select(tc, 1.0, u.debug == 8u), vec4(0.0));
    }
    if u.poster != 0u {
        // Poster (clouds.poster): the sun and moon's share of the cloud's light, by luminance, in place of the light, premultiplied by the
        // opacity like the light so the resolve averages the two together; the composite paints the tones. The flash stays as it is.
        let ld = luma(lum_d);
        let lit = ld / max(ld + luma(lum_a), 1e-6);
        return MarchOut(vec4(vec3(lit * alpha), alpha), tc, vec4(min(lum_f * t_air * view.exposure, vec3(F16_MAX)), 0.0));
    }
    // Highlight shoulder on the cloud's own exposed light only: compress the max channel, keep the hue.
    let m = max(rgb.r, max(rgb.g, rgb.b));
    if m > u.shoulder {
        let w = u.shoulder_limit - u.shoulder;
        let x = m - u.shoulder;
        rgb *= (u.shoulder + w * x / (x + w)) / m;
    }
    rgb += alpha * s_air * view.exposure * select(1.0, av_sum / max(av_w, 1e-6), storms.n > 0u);
    return MarchOut(vec4(min(rgb, vec3(F16_MAX)), alpha), tc, vec4(min(lum_f * t_air * view.exposure, vec3(F16_MAX)), 0.0));
}
