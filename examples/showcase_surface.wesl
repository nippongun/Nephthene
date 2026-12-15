// Showcase ground and water (the lake's material has base colour green 1). Ground: layers by slope and height (meadow, forest floor from the vertex colour's red, bare high ground, scree and rock,
// snow above the air's snow line and old snow above `firn_m` in hollows) broken up by world-space value noise at several scales, then
// Nephthene's wetness and snow cover as in surface.wesl, and the normal bumped by the same kind of noise (crags, tufts). Water: dark,
// glossy, small waves; rain roughens it.
import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
};

struct Surface {
    snow_color: vec3<f32>,
    wet: f32,
    snow: f32,
    wet_darken: f32,
    wet_roughness: f32,
    snow_roughness: f32,
    slope_lo: f32,
    slope_hi: f32,
}

struct Show {
    s: Surface,
    snow_line_m: f32,
    firn_m: f32,
}

@group(3) @binding(100) var<uniform> u: Show;

fn hash(p: vec2<f32>) -> f32 {
    let q = vec2<i32>(p);
    var h = (u32(q.x) * 0x8da6b343u) ^ (u32(q.y) * 0xd8163841u);
    h ^= h >> 13u;
    h *= 0x5bd1e995u;
    h ^= h >> 15u;
    return f32(h & 0xffffffu) / 16777215.0;
}

// Value noise 0..1 at p in lattice units.
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), w.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), w.x), w.y);
}

// Gradient (per metre) of vnoise over a lattice of `s` metres, times `a` (a bump `a` metres high), faded out past `s * 150` metres away.
fn bump(p: vec2<f32>, s: f32, a: f32, dist: f32) -> vec2<f32> {
    let q = p / s;
    let c = vnoise(q);
    let g = vec2(vnoise(q + vec2(0.2, 0.0)) - c, vnoise(q + vec2(0.0, 0.2)) - c) / (0.2 * s);
    return a * g * (1.0 - smoothstep(s * 60.0, s * 150.0, dist));
}

fn bent(n: vec3<f32>, g: vec2<f32>) -> vec3<f32> { return normalize(n - vec3(g.x, 0.0, g.y)); }

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let woods = pbr_input.material.base_color.r;
    let water = pbr_input.material.base_color.g > 0.5;
    pbr_input.material.base_color = alpha_discard(pbr_input.material.flags, pbr_input.material.alpha_cutoff, pbr_input.material.base_color);
    let p = in.world_position.xz;
    let h = in.world_position.y;
    let dist = length(in.world_position.xyz - view.world_position);
    if water {
        let q = p + globals.time * vec2(0.4, 0.25);
        // Wind slicks and swell carry the reflection to the far shore; ripples near.
        let g = bump(q * vec2(0.5, 1.0), 400.0, 2.0, dist * 0.1) + bump(q, 40.0, 0.25, dist) + bump(q + 17.0, 11.0, 0.08, dist) + bump(q - 5.0, 3.0, 0.025, dist)
            + u.s.wet * bump(p * 1.7, 0.6, 0.02, dist);
        pbr_input.N = bent(pbr_input.N, g);
        pbr_input.material.base_color = vec4<f32>(0.008, 0.014, 0.016, 1.0);
        pbr_input.material.perceptual_roughness = mix(0.04, 0.22, u.s.wet);
    } else {
        // Macro to micro noise: 2.5 km tone, 600 m patches, 120 m and 25 m texture.
        let m1 = vnoise(p / 2500.0);
        let m2 = vnoise(p / 600.0 + 13.0);
        let m3 = vnoise(p / 120.0 + 71.0);
        let m4 = vnoise(p / 25.0 + 5.0);
        // Ground-level texture (tufts, soil) for the near field: 5 m and 1.2 m.
        let m5 = vnoise(p / 5.0 + 3.0);
        let m6 = vnoise(p / 1.2 + 9.0);
        let m7 = vnoise(p / 0.35 + 1.0);
        let tex = 0.7 + 0.28 * m3 + 0.16 * m4 + 0.16 * m5 + 0.14 * m6 + 0.12 * m7 * (1.0 - smoothstep(20.0, 60.0, dist));
        // Rock where the mesh is steep, then the normal bent by crags (strong on rock) and tufts.
        let steep0 = smoothstep(0.84, 0.66, pbr_input.world_normal.y + (m2 - 0.5) * 0.12 + (m4 - 0.5) * 0.06);
        let g = (bump(p, 90.0, 14.0, dist) + bump(p + 31.0, 22.0, 3.0, dist) + bump(p - 7.0, 5.0, 0.5, dist)) * (0.25 + 0.75 * steep0)
            + bump(p + 3.0, 1.5, 0.2, dist) + bump(p - 9.0, 0.4, 0.05, dist) + bump(p + 1.0, 0.12, 0.012, dist);
        pbr_input.N = bent(pbr_input.N, g);
        let n = pbr_input.N.y;
        // Linear albedos.
        // Grass: dry and lush patches from 2.5 km down to tufts of a few metres, and clumps of darker and paler blades near the camera.
        let near = 1.0 - smoothstep(40.0, 160.0, dist);
        let blades = (vnoise(p / 0.5 + 4.0) - 0.5) * 0.5 + (vnoise(p / 2.2 + 8.0) - 0.5) * 0.6;
        var meadow = mix(vec3(0.035, 0.062, 0.016), vec3(0.1, 0.09, 0.033), clamp(m1 * 0.5 + m2 * 0.3 + m4 * 0.3 + m5 * 0.25 + (m6 - 0.5) * 0.3 * near - 0.2, 0.0, 1.0));
        meadow *= 1.0 + blades * near;
        let woods_floor = mix(vec3(0.022, 0.03, 0.012), vec3(0.035, 0.03, 0.018), m2);
        let bare = mix(vec3(0.09, 0.08, 0.06), vec3(0.13, 0.12, 0.10), m2);
        let rock = mix(vec3(0.10, 0.10, 0.095), vec3(0.17, 0.16, 0.15), m3);
        let mud = vec3(0.04, 0.035, 0.025);
        let high = smoothstep(1500.0, 2100.0, h + (m1 - 0.5) * 500.0 + (m3 - 0.5) * 150.0);
        let steep = smoothstep(0.84, 0.66, n + (m2 - 0.5) * 0.12 + (m4 - 0.5) * 0.06);
        let forest = smoothstep(0.3, 0.6, woods + (m3 - 0.5) * 0.4) * (1.0 - high);
        var c = mix(meadow, bare, high);
        c = mix(c, woods_floor, forest);
        c = mix(c, rock, steep);
        c = mix(c, mud, smoothstep(295.0, 290.5, h));
        c *= tex;
        var rough = mix(0.92, 0.75, steep);
        // Snow: Nephthene's cover on flat-enough ground, and the cap above the snow line (or old snow above firn_m, patchy).
        let wobble = (m2 - 0.5) * 300.0 + (m3 - 0.5) * 90.0;
        let cap = smoothstep(u.snow_line_m - 100.0, u.snow_line_m + 150.0, h + wobble);
        let firn = smoothstep(u.firn_m, u.firn_m + 250.0, h + wobble) * smoothstep(0.45, 0.65, m2);
        // The cover at the camera holds where the air gives snow: from a little under the snow line up (a valley below it stays green).
        let cover = u.s.snow * smoothstep(u.snow_line_m - 250.0, u.snow_line_m + 50.0, h + wobble);
        let m = max(cover, max(cap, firn)) * smoothstep(u.s.slope_lo - 0.15, u.s.slope_hi, n);
        // Wet grass and forest litter darken but stay rough; rock and mud gloss.
        let wet = u.s.wet * (1.0 - m);
        c *= 1.0 - u.s.wet_darken * wet;
        let snow = u.s.snow_color * (0.92 + 0.08 * m5);
        pbr_input.material.base_color = vec4<f32>(mix(c, snow, m), 1.0);
        rough = mix(rough, u.s.wet_roughness, wet * mix(0.35, 1.0, max(steep, smoothstep(295.0, 290.5, h))));
        pbr_input.material.perceptual_roughness = mix(rough, u.s.snow_roughness, m);
    }
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
