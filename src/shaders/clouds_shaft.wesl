// rain shafts (virga): a rain medium from the cloud base down to the terrain, marched per pixel and drawn after the cloud composite
// as a Transparent3d item. Its fragment depth is the first shaft sample along the ray, so nearer terrain/objects occlude it and farther
// ones are dimmed and greyed by it (the depth test replaces the cloud composite's sky-only rule). Maths: nephthene_core::rain (shaft_*).
// The cloud presence under a column is the march's own base density (kept in sync with clouds_march.wesl `density`, no detail pass).
// Storm cells add their rain curtain (storm_fx::precip_at) where it is wetter than the map, fed by the storm's own cloud.
// Column: rain at (xz, y) left the base upwind by the lean (`column_origin`); gated by the map's precip and that cloud, streaked by the
// base noise stretched vertically, thinner toward the ground, lit by the sun through the atmosphere and the cloud above. All untuned.
import bevy_pbr::atmosphere::{
    bindings::{atmosphere, view},
    bruneton_functions::sample_transmittance_lut_segment,
    functions::{sample_transmittance_lut, sample_sky_view_lut, direction_world_to_atmosphere, uv_to_ray_direction, get_view_position},
};
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import super::clouds_common::{Clouds, Storms, F16_MAX, PI, hg, phase, pcg, atmo_transmittance, map_sample, density_at, storm_unpack, storm_precip, storm_profile, air_segment};

struct Shaft {
    blur: f32,          // composite blur tap spacing, half-res texels (read by clouds_shaft_comp.wesl, same offset)
    scale: f32,         // 0 = off
    slant: vec2<f32>,   // horizontal m per vertical m the rain drifts
    g_cell: f32,
    g_min: vec2<f32>,   // ground grid west x, north z
    g_w: u32,
    g_h: u32,
    // config rain.precip_lo/hi and shafts.* (nephthene_core::rain mirrors the shaft_density maths).
    precip_lo: f32, precip_hi: f32, sigma: f32, near_m: f32,
    fade_m: f32, max_m: f32, xz_m: f32, y_m: f32,
    ground_keep: f32, cloud_lo: f32, cloud_hi: f32, streak_lo: f32,
    streak_hi: f32, gap: f32, albedo: f32, light_od: f32,
    steps: f32,
    temporal: f32,
    cell_m: f32, cell_fill: f32, cell_jitter: f32, cell_r_lo: f32,
    cell_r_hi: f32, cell_soft: f32, cell_gap: f32, front_od: f32,
    top_fade_m: f32, veil_soft: f32, veil_warp: f32, veil_rvar: f32,
    veil_xz_m: f32, veil_y_m: f32, veil_flare: f32, veil_dens_lo: f32,
    veil_gap: f32, veil_lean: f32, veil_shade: f32, veil_shade_ground: f32,
    veil_sigma: f32, legacy_cells: f32, legacy_field: f32, field_top_m: f32,
}

@group(1) @binding(0) var<uniform> u: Clouds;
@group(1) @binding(1) var base_tex: texture_3d<f32>;
@group(1) @binding(2) var detail_tex: texture_3d<f32>;
@group(1) @binding(3) var noise_sampler: sampler;
@group(1) @binding(4) var map_tex: texture_2d<f32>;
@group(1) @binding(5) var map_sampler: sampler;
@group(1) @binding(6) var<uniform> storms: Storms;
@group(1) @binding(8) var oro_tex: texture_2d<f32>;
@group(1) @binding(9) var oro_sampler: sampler;
@group(2) @binding(0) var<uniform> sh: Shaft;
@group(2) @binding(1) var ground: texture_2d<f32>;

// The shaft constants are the Shaft uniform fields (config shafts.*), mirroring nephthene_core::rain.

fn map_at(xz: vec2<f32>) -> vec4<f32> { return map_sample(u, map_tex, map_sampler, oro_tex, oro_sampler, xz); }

fn gtex(i: i32, j: i32) -> f32 {
    return textureLoad(ground, vec2<i32>(clamp(i, 0, i32(sh.g_w) - 1), clamp(j, 0, i32(sh.g_h) - 1)), 0).r;
}
// Mirrors nephthene_core::rain::HeightGrid::height.
fn ground_h(xz: vec2<f32>) -> f32 {
    let f = clamp(vec2<f32>((xz.x - sh.g_min.x) / sh.g_cell - 0.5, (sh.g_min.y - xz.y) / sh.g_cell - 0.5), vec2<f32>(0.0), vec2<f32>(f32(sh.g_w) - 1.0, f32(sh.g_h) - 1.0));
    let i = vec2<i32>(floor(f));
    let t = f - floor(f);
    let a = mix(gtex(i.x, i.y), gtex(i.x + 1, i.y), t.x);
    let b = mix(gtex(i.x, i.y + 1), gtex(i.x + 1, i.y + 1), t.x);
    return mix(a, b, t.y);
}

// clouds_march.wesl `density(.., detail = false)`.
fn density(xz: vec2<f32>, alt: f32, h: f32) -> f32 {
    return density_at(u, base_tex, detail_tex, noise_sampler, map_tex, map_sampler, oro_tex, oro_sampler, xz, alt, h, false, false, 0.0);
}

fn smooth01(lo: f32, hi: f32, x: f32) -> f32 { return smoothstep(lo, hi, x); }

// nephthene_core::rain::shaft_density.
fn shaft_density(precip: f32, cloud: f32, streak: f32, hf: f32) -> f32 {
    let gate = smoothstep(sh.precip_lo, sh.precip_hi, precip) * smoothstep(sh.cloud_lo, sh.cloud_hi, cloud);
    let streaks = sh.gap + (1.0 - sh.gap) * smoothstep(sh.streak_lo, sh.streak_hi, streak);
    return gate * streaks * (sh.ground_keep + (1.0 - sh.ground_keep) * clamp(hf, 0.0, 1.0));
}

// nephthene_core::rain::shaft_cell_mask: discs on a lattice laid in the storm's frame, so a storm rains in separate shafts with dry gaps between them.
fn cell_mask(rel: vec2<f32>, salt: u32) -> f32 {
    if sh.cell_m <= 0.0 { return 1.0; }
    let q = rel / sh.cell_m;
    let base = floor(q - vec2(0.5));
    var best = 0.0;
    for (var j = 0; j <= 1; j++) {
        for (var i = 0; i <= 1; i++) {
            let site = base + vec2<f32>(f32(i), f32(j));
            let k = ((bitcast<u32>(i32(site.x)) * 73856093u) ^ (bitcast<u32>(i32(site.y)) * 19349663u) ^ salt) * 4u;
            if pcg(k) > sh.cell_fill { continue; }
            let centre = site + vec2(0.5) + vec2<f32>(pcg(k + 1u) - 0.5, pcg(k + 2u) - 0.5) * 2.0 * sh.cell_jitter;
            let r = sh.cell_r_lo + (sh.cell_r_hi - sh.cell_r_lo) * pcg(k + 3u);
            best = max(best, 1.0 - smoothstep(r * (1.0 - sh.cell_soft), r, distance(q, centre)));
        }
    }
    return sh.cell_gap + (1.0 - sh.cell_gap) * best;
}

// nephthene_core::rain::shaft_veil_mask (the default storm curtain): soft veils on the same lattice, the query point displaced by `warp` and the radius
// scaled by `rvar` (one low-frequency noise tap), widening toward the cloud base (`hf` 1); overlapping veils merge, gaps keep veil_gap.
fn veil_mask(rel: vec2<f32>, salt: u32, warp: vec2<f32>, rvar: f32, hf: f32) -> f32 {
    if sh.cell_m <= 0.0 { return 1.0; }
    let q = rel / sh.cell_m + warp * sh.veil_warp;
    let base = floor(q - vec2(0.5));
    let grow = (1.0 + sh.veil_flare * clamp(hf, 0.0, 1.0)) * (1.0 + sh.veil_rvar * rvar);
    var miss = 1.0;
    for (var j = 0; j <= 1; j++) {
        for (var i = 0; i <= 1; i++) {
            let site = base + vec2<f32>(f32(i), f32(j));
            let k = ((bitcast<u32>(i32(site.x)) * 73856093u) ^ (bitcast<u32>(i32(site.y)) * 19349663u) ^ salt) * 4u;
            let fill = pcg(k);
            if fill > sh.cell_fill { continue; }
            let centre = site + vec2(0.5) + vec2<f32>(pcg(k + 1u) - 0.5, pcg(k + 2u) - 0.5) * 2.0 * sh.cell_jitter;
            let r = (sh.cell_r_lo + (sh.cell_r_hi - sh.cell_r_lo) * pcg(k + 3u)) * grow;
            let dens = sh.veil_dens_lo + (1.0 - sh.veil_dens_lo) * fill / max(sh.cell_fill, 1e-6);
            miss *= 1.0 - dens * (1.0 - smoothstep(r * (1.0 - sh.veil_soft), r, distance(q, centre)));
        }
    }
    return sh.veil_gap + (1.0 - sh.veil_gap) * (1.0 - miss);
}

// W4a: marched into half-res buffers before the opaque pass (render.rs), resolved over time (clouds_shaft_resolve.wesl) and drawn by
// clouds_shaft_comp.wesl, which supplies the per-pixel depth from `t_front` (metres along the ray, 0 = no shaft).
struct Out {
    @location(2) color: vec4<f32>,
    @location(3) t_front: f32,
}

@fragment
fn main(in: FullscreenVertexOutput) -> Out {
    let d = uv_to_ray_direction(in.uv);
    let eye = view.world_position;
    let base_y = u.bottom;
    let thick = u.top - u.bottom;
    // Ray ends at the cloud base, the max distance or the terrain (below).
    var t_end = sh.max_m;
    if d.y > 1e-4 { t_end = clamp((base_y - eye.y) / d.y, 0.0, sh.max_m); }
    if sh.scale <= 0.0 || eye.y >= base_y || t_end <= sh.near_m { return Out(vec4(0.0), 0.0); }

    let R = atmosphere.inner_radius;
    let ce = get_view_position();
    let re = length(ce);
    let l_top = sample_sky_view_lut(re, direction_world_to_atmosphere(vec3(0.0, 1.0, 0.0)));
    let sa = 0.5 * l_top * u.ambient_scale;
    let cs = dot(d, u.sun_dir);
    let sun_up = u.sun_dir.y > 0.02;
    // White hash with a per-frame term: the temporal resolve averages it away (IGN's diagonal lattice read as hatching on the ridges).
    let jit = pcg(u32(in.position.x) + 4096u * u32(in.position.y) + select(0u, u.frame, sh.temporal > 0.0) * 16777619u);

    var tr = 1.0;
    var lum = vec3(0.0);
    var wsum = 0.0;
    var wt = 0.0;
    var t_front = -1.0;
    var od = 0.0;
    var t_prev = sh.near_m;
    for (var i = 0.0; i < sh.steps; i += 1.0) {
        let f = (i + 1.0 + jit - 0.5) / sh.steps;
        let t = sh.near_m + (t_end - sh.near_m) * f * f;
        let dt = max(t - t_prev, 0.0);
        t_prev = t;
        let p = eye + d * t;
        let g = ground_h(p.xz);
        if p.y < g { break; }
        let hf = (p.y - g) / max(base_y - g, 1.0);
        let xz0 = p.xz - sh.slant * (base_y - p.y);
        // Rain at the point is what the map says it is here (the ground precip); the cloud that feeds it is upwind at the base.
        var storm = 0.0;
        var storm_cloud = 0.0;
        // The veils' noise tap (at most one per step, only below a raining cell's base): warp in .gb, radius in .a, centred on 0; drifts with the wind.
        // The warp also frays the curtain's outer edge (storm_precip and the cell's cloud gate read at the warped point), so its sides wander with height too.
        var vn = vec3(0.0);
        var vn_done = false;
        let veils = sh.legacy_cells <= 0.5;
        if (u.s_couple > 0.5) {
            for (var k = 0u; k < storms.n; k++) {
                let c = storm_unpack(storms.cells[4u * k], storms.cells[4u * k + 1u], storms.cells[4u * k + 2u], storms.cells[4u * k + 3u]);
                if veils && !vn_done && c.precip > 0.0 && p.y <= c.base {
                    vn = textureSampleLevel(base_tex, noise_sampler, vec3(xz0.x + u.wind.x, p.y, xz0.y + u.wind.y) / vec3(sh.veil_xz_m, sh.veil_y_m, sh.veil_xz_m), 0.0).gba - vec3(0.5);
                    vn_done = true;
                }
                var sp = storm_precip(u, c, p.xz + vn.xy * sh.veil_warp * sh.cell_m, p.y);
                if sp > 0.0 {
                    if sh.legacy_cells > 0.5 {
                        sp *= cell_mask(xz0 - 0.5 * (c.a + c.b), bitcast<u32>(c.dir_angle));
                        if sh.top_fade_m > 0.0 { sp *= smoothstep(0.0, sh.top_fade_m, c.base - p.y); }
                    } else {
                        sp *= veil_mask(xz0 - sh.slant * sh.veil_lean * (base_y - p.y) - 0.5 * (c.a + c.b), bitcast<u32>(c.dir_angle), vn.xy, vn.z, hf);
                    }
                    // The cell's own cloud above the column feeds it: no cloud there, no shaft.
                    storm_cloud = max(storm_cloud, storm_profile(u, c, xz0 + vn.xy * sh.veil_warp * sh.cell_m, c.base + 0.5 * max(min(c.top - c.base, 1000.0), 1.0)));
                }
                storm = max(storm, sp);
            }
        }
        let precip = max(select(map_at(p.xz).g, u.precip_override, u.precip_override >= 0.0), storm);
        if precip <= sh.precip_lo { continue; }
        let in_storm = storm > sh.precip_lo;
        // Field rain (the map's and the orographic tile's precip under ordinary cloud) hangs in veils too: translucent (veil_sigma), shaded under its cloud
        // (veil_shade), its cloud gate read at the veils' warped point so the sides fray and wander with height. No lattice: the cloud itself shapes the shafts
        // (a lattice x a cumulus gate leaves almost nothing). `legacy_field`: the old opaque sheet cut flat at the base.
        let field = !in_storm && sh.legacy_field <= 0.5;
        if field && !vn_done {
            vn = textureSampleLevel(base_tex, noise_sampler, vec3(xz0.x + u.wind.x, p.y, xz0.y + u.wind.y) / vec3(sh.veil_xz_m, sh.veil_y_m, sh.veil_xz_m), 0.0).gba - vec3(0.5);
        }
        // ponytail: the field warp borrows the storm lattice spacing (cell_m) as its length, so cell_m 0 also stops field fraying; lift a
        // field_warp_m knob if the two need to differ.
        let xzc = xz0 + select(vec2(0.0), vn.xy * sh.veil_warp * sh.cell_m, field);
        let cloud = select(saturate(density(xzc, base_y + 0.08 * thick, 0.08)), storm_cloud, in_storm);
        let streak = textureSampleLevel(base_tex, noise_sampler, vec3(xz0.x + u.wind.x, p.y, xz0.y + u.wind.y) / vec3(sh.xz_m, sh.y_m, sh.xz_m), 0.0).r;
        var dens = shaft_density(precip, cloud, streak, hf) * smoothstep(sh.near_m, sh.fade_m, t);
        if sh.top_fade_m > 0.0 { dens *= smoothstep(0.0, sh.top_fade_m, base_y - p.y); }
        // A field veil fades in below the base over field_top_m, varied by the noise, so its top is ragged and soft where the cloud above is thin or hazed
        // out (a veil starting full at the base plane reads as a flat cut); vn.z (-0.5..0.5) makes the length 0.5..1.5 x. ponytail: that range is
        // the noise's own; scale vn.z by a knob if the tops need more or less variety.
        if field && sh.field_top_m > 0.0 { dens *= smoothstep(0.0, sh.field_top_m * (1.0 + vn.z), base_y - p.y); }
        if dens <= 0.0 { continue; }
        // A veil (storm or field) is translucent (veil_sigma); shafts.sigma would make any soft profile opaque within metres of its edge: a hard silhouette.
        let veil = (veils && in_storm) || field;
        let sig = select(sh.sigma, sh.veil_sigma, veil);
        let dod = dens * sig * dt;
        if sh.front_od <= 0.0 {
            if t_front < 0.0 { t_front = t; }
        } else if t_front < 0.0 && od + dod >= sh.front_od {
            t_front = (t - dt) + dt * (sh.front_od - od) / max(dod, 1e-9);
        }
        od += dod;
        var sun = vec3(0.0);
        if sun_up {
            // The sun ray crosses the cloud layer above this point: two density taps, mid-low and mid-high.
            let sl = u.sun_dir.xz / u.sun_dir.y;
            let a1 = u.bottom + 0.3 * thick;
            let a2 = u.bottom + 0.7 * thick;
            let d1 = density(p.xz + sl * (a1 - p.y), a1, 0.3);
            let d2 = density(p.xz + sl * (a2 - p.y), a2, 0.7);
            let od = (d1 + d2) * 0.5 * u.extinction * thick * 0.5 / max(u.sun_dir.y, 0.3) * sh.light_od;
            let tcl = mix(exp(-od), exp(-0.2 * od), 0.5);
            sun = u.sun_color * atmo_transmittance(R + max(p.y, 0.0), u.sun_dir.y) * tcl * phase(u, cs, 1.0) * u.light_gain;
        }
        var s = sh.albedo * (sun + sa);
        // A veil sits under its own cell or cloud, which hides the sun and the sky above it: grey, darkest just under the base, where it meets the base's colour.
        if veil { s *= 1.0 - sh.veil_shade * cloud * mix(sh.veil_shade_ground, 1.0, clamp(hf, 0.0, 1.0)); }
        let ts = exp(-dod);
        lum += tr * (s - s * ts);
        wsum += tr;
        wt += tr * t;
        tr *= ts;
        if tr < 0.01 { break; }
    }
    if wsum <= 0.0 { return Out(vec4(0.0), 0.0); }
    let tc = wt / wsum;
    if t_front < 0.0 { t_front = tc; }
    let alpha = 1.0 - tr;

    let rc = length(ce);
    let mu = dot(d, ce / rc);
    let t_air = air_segment(rc, mu, tc, u.air_guard);
    let t_inf = sample_transmittance_lut(rc, mu);
    let s_sky = sample_sky_view_lut(rc, direction_world_to_atmosphere(d));
    let s_air = min(s_sky * (vec3(1.0) - t_air) / max(vec3(1.0) - t_inf, vec3(1e-4)), s_sky);
    var rgb = lum * t_air * view.exposure;
    let mx = max(rgb.r, max(rgb.g, rgb.b));
    if mx > u.shoulder {
        let w = u.shoulder_limit - u.shoulder;
        let x = mx - u.shoulder;
        rgb *= (u.shoulder + w * x / (x + w)) / mx;
    }
    rgb += alpha * s_air * view.exposure;
    return Out(vec4(min(rgb, vec3(F16_MAX)), alpha), t_front);
}
