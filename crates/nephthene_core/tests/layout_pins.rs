//! Text pins: the Rust uniform structs (src/clouds/render.rs, src/fog/render.rs, src/rays.rs) and the WGSL structs (src/shaders) must list the same
//! fields in the same order with the same types, the WGSL `StormCell` must follow `storm::pack`'s layout, and the shaders' rain/shaft maths must keep the
//! expressions the Rust reference (rain.rs) implements. Reading the files as text is the only check that needs no GPU.
//! The surface pair is the example's, not the library's: Nephthene ships no surface material, so `examples/sky.rs` owns the Rust
//! struct and `examples/surface.wesl` the WGSL one. They are pinned here all the same, because rule 3 is about the pair, not about
//! which file holds it.
use glam::Vec2;
use nephthene_core::{rain as r, storm::{self, Kind, Now, Stage, Storm}};

const RENDER: &str = include_str!("../../../src/clouds/render.rs");
const FOG_RENDER: &str = include_str!("../../../src/fog/render.rs");
const FOG: &str = include_str!("../../../src/shaders/fog.wesl");
const RAYS_RS: &str = include_str!("../../../src/rays.rs");
const RAYS: &str = include_str!("../../../src/shaders/rays.wesl");
const COMMON: &str = include_str!("../../../src/shaders/clouds_common.wesl");
const SHADOW_PRESENT: &str = include_str!("../../../src/shaders/clouds_shadow_present.wesl");
const SHAFT: &str = include_str!("../../../src/shaders/clouds_shaft.wesl");
const RESOLVE: &str = include_str!("../../../src/shaders/clouds_resolve.wesl");
const RAIN: &str = include_str!("../../../src/shaders/rain.wesl");
const RAIN_CAPTURE: &str = include_str!("../../../src/shaders/rain_capture.wesl");
const SURFACE: &str = include_str!("../../../examples/surface.wesl");
const SKY_RS: &str = include_str!("../../../examples/sky.rs");
const RAIN_RS: &str = include_str!("../../../src/rain.rs");
const LIGHTNING_RS: &str = include_str!("../../../src/lightning.rs");
const LIGHTNING: &str = include_str!("../../../src/shaders/lightning.wesl");
const MARCH: &str = include_str!("../../../src/shaders/clouds_march.wesl");
const COMPOSITE: &str = include_str!("../../../src/shaders/clouds_composite.wesl");

/// Text between the `{` after `head` and the first line that is just `}`, comments removed.
fn body(src: &str, head: &str) -> String {
    let s = &src[src.find(head).unwrap_or_else(|| panic!("`{head}` not found")) + head.len()..];
    let s = &s[..s.find("\n}").expect("struct end")];
    s.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join(" ")
}

/// Text between the `{` after `head` and the next `}`, for a struct written on one line.
fn one_line(src: &str, head: &str) -> String {
    let s = &src[src.find(head).unwrap_or_else(|| panic!("`{head}` not found")) + head.len()..];
    s[..s.find('}').expect("struct end")].to_string()
}

/// (name, type) pairs of a struct body, in order. Commas inside `<...>`, `[...]` or `(...)` do not split fields.
fn fields(body: &str) -> Vec<(String, String)> {
    let (mut parts, mut depth, mut start) = (vec![], 0i32, 0);
    for (i, ch) in body.char_indices() {
        match ch {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth -= 1,
            ',' if depth == 0 => { parts.push(&body[start..i]); start = i + 1; }
            _ => {}
        }
    }
    parts.push(&body[start..]);
    parts.into_iter().filter_map(|f| {
        let (n, t) = f.split_once(':')?;
        Some((n.trim().trim_start_matches("pub ").trim().to_string(), t.trim().to_string()))
    }).collect()
}

fn rust_to_wgsl(t: &str) -> String {
    match t { "Vec2" => "vec2<f32>", "Vec3" => "vec3<f32>", "Vec4" => "vec4<f32>", "Mat4" => "mat4x4<f32>", "[Vec4; 4]" => "array<vec4<f32>, 4>", o => o }.to_string()
}

fn same_order(rust_src: &str, rust_head: &str, wgsl_src: &str, wgsl_head: &str) {
    same_fields(&body(rust_src, rust_head), &body(wgsl_src, wgsl_head), rust_head, wgsl_head);
}

/// The comparison behind `same_order`, on the two struct bodies.
fn same_fields(rust: &str, wgsl: &str, rust_head: &str, wgsl_head: &str) {
    let rs: Vec<_> = fields(rust).into_iter().map(|(n, t)| (n, rust_to_wgsl(&t))).collect();
    let ws = fields(wgsl);
    assert!(rs.len() >= 5, "{rust_head}: parsed only {} fields", rs.len());
    assert_eq!(rs, ws, "{rust_head} and WGSL `{wgsl_head}` drifted apart");
}

#[test]
fn cloud_uniform_matches_wgsl() { same_order(RENDER, "pub struct CloudGpu {", COMMON, "struct Clouds {"); }
#[test]
fn shadow_present_uniform_matches_wgsl() {
    // Four fields, so `same_fields`'s five-field floor does not apply: compare the parsed lists directly.
    let rs: Vec<_> = fields(&one_line(RENDER, "pub struct ShadowPresentGpu {")).into_iter().map(|(n, t)| (n, rust_to_wgsl(&t))).collect();
    assert_eq!(rs, fields(&one_line(SHADOW_PRESENT, "struct Present {")), "ShadowPresentGpu and WGSL `Present` drifted apart");
}
#[test]
fn shaft_uniform_matches_wgsl() { same_order(RENDER, "pub struct ShaftGpu {", SHAFT, "struct Shaft {"); }
#[test]
fn resolve_uniform_matches_wgsl() { same_order(RENDER, "struct ResolveGpu {", RESOLVE, "struct Resolve {"); }
#[test]
fn fog_uniform_matches_wgsl() { same_order(FOG_RENDER, "pub struct FogGpu {", FOG, "struct Fog {"); }
#[test]
fn fog_resolve_uniform_matches_wgsl() { same_order(FOG_RENDER, "pub struct FogResolveGpu {", FOG, "struct FogResolve {"); }
#[test]
fn rays_uniform_matches_wgsl() { same_order(RAYS_RS, "pub struct RaysGpu {", RAYS, "struct Rays {"); }
#[test]
fn rain_uniform_matches_wgsl() { same_order(RAIN_RS, "struct RainGpu {", RAIN, "struct Rain {"); }
#[test]
fn surface_uniform_matches_wgsl() { same_order(SKY_RS, "struct SurfaceGpu {", SURFACE, "struct Surface {"); }
#[test]
fn surface_shader_mirrors_snow_mask() {
    for line in ["s.snow * smoothstep(s.slope_lo, s.slope_hi, pbr_input.world_normal.y)", "mix(pbr_input.material.perceptual_roughness, s.wet_roughness, wet)"] {
        assert!(SURFACE.contains(line), "surface.wesl lost `{line}`");
    }
}
#[test]
fn bolt_uniform_matches_wgsl() {
    same_order(LIGHTNING_RS, "struct BoltGpu {", LIGHTNING, "struct Bolt {");
    // The segment array: 2 vec4 per segment on both sides.
    let n = 2 * nephthene_core::lightning::MAX_SEGMENTS;
    assert!(LIGHTNING_RS.contains("s: [Vec4; 2 * MAX_SEGMENTS]"), "src/lightning.rs BoltSegs drifted");
    assert!(LIGHTNING.contains(&format!("s: array<vec4<f32>, {n}>")), "lightning.wesl Segs is not {n} vec4");
}

/// (field, floats) in pack order; a vec2 is two floats.
const EXPECT: [(&str, usize); 13] = [("a", 2), ("b", 2), ("core_r", 1), ("base", 1), ("top", 1), ("overshoot", 1), ("anvil_r", 1), ("shift", 2), ("anvil_base", 1), ("precip", 1), ("gust_r", 1), ("shelf_low", 1), ("dir_angle", 1)];

#[test]
fn wgsl_storm_cell_field_order_is_the_pack_layout() {
    let fields: Vec<(String, usize)> = self::fields(&body(COMMON, "struct StormCell {")).into_iter().map(|(n, t)| (n, if t.contains("vec2") { 2 } else { 1 })).collect();
    let want: Vec<(String, usize)> = EXPECT.iter().map(|(n, k)| (n.to_string(), *k)).collect();
    assert_eq!(fields, want, "clouds_common.wesl StormCell drifted from storm::pack");
    let s = Storm { id: 1, kind: Kind::Cell, born_s: 0.0, life_s: 1.0, origin: Vec2::ZERO, vel: Vec2::ZERO, half_axis: Vec2::ZERO, core_r: 0.0, base: 0.0, top: 0.0, anvil_r: 0.0, intensity: 0.0 };
    let n = Now {
        a: Vec2::new(1.0, 2.0), b: Vec2::new(3.0, 4.0), dir: Vec2::new(1.0, 0.0), stage: Stage::Mature, age: 0.0, base: 6.0,
        core_r: 5.0, top: 7.0, overshoot: 8.0, anvil_r: 9.0, anvil_shift: Vec2::new(10.0, 11.0), anvil_base: 12.0,
        precip: 13.0, gust_r: 14.0, shelf_low: 15.0, outflow_mps: 0.0,
    };
    let flat: Vec<f32> = storm::pack(&[(s, n)]).into_iter().flatten().collect();
    // a.x a.y b.x b.y | core_r base top overshoot | anvil_r shift.x shift.y anvil_base | precip gust_r shelf_low dir_angle(0 = +x)
    assert_eq!(flat, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 0.0], "pack layout changed");
    assert_eq!(fields.iter().map(|f| f.1).sum::<usize>(), flat.len());
}

#[test]
fn rain_shader_mirrors_rust_hash() {
    for (name, v) in [("PCG_MUL", r::PCG_MUL), ("PCG_ADD", r::PCG_ADD), ("PCG_OUT", r::PCG_OUT), ("FLAKE_SALT", r::FLAKE_SALT)] {
        assert!(RAIN.contains(&format!("const {name}: u32 = {v}u;")), "{name} = {v} missing in rain.wesl");
    }
    // The same expressions, token for token.
    for line in [
        "let s = v * PCG_MUL + PCG_ADD;", "let w = ((s >> ((s >> 28u) + 4u)) ^ s) * PCG_OUT;", "return (w >> 22u) ^ w;",
        "f32(pcg(v) >> 8u) / 16777216.0", "f32(q) >= u.intensity * f32(u.count)", "cam.x - u.half + rem(",
        "let c = q * 7919u + u32(k);", "let tt = u.time / u.life + hash01(q * 4u);",
        "let fq = q ^ FLAKE_SALT;", "hash01(fq * 4u) < u.kind", "hash01(fq * 4u + 1u)",
        "fn floor_h(xz: vec2<f32>) -> f32 { return max(max(ground_h(xz), shelter_h(xz)), capture_h(xz)); }", "floor_h(vec2<f32>(fx, fz))",
        "floor_h(vec2<f32>(hx, hz))", "floor_h(vec2<f32>(px0, pz0))",
        "is_flake && f32(q) >= u.intensity * f32(u.flakes)",
        "let lift = select(0.0, max(cam.y - fl - 0.5 * u.height, 0.0), u.snow_lift == 1u);",
        "fl + lift + rem(b1 * u.height + u.snow_drift.y - lift, u.height)",
    ] { assert!(RAIN.contains(line), "rain.wesl lost `{line}`"); }
    assert!(RAIN.contains(&format!("const NO_ROOF: f32 = {:.1};", r::NO_ROOF)), "NO_ROOF differs from rain::NO_ROOF");
    assert!(RAIN_CAPTURE.contains(&format!("const NO_ROOF: f32 = {:.1};", r::NO_ROOF)), "rain_capture.wesl NO_ROOF differs from rain::NO_ROOF");
    assert_eq!(RAIN.matches("f32(q) >= u.intensity * f32(u.count)").count(), 2, "streaks and splashes both use the prefix rule");
    assert_eq!((r::pcg(0), r::pcg(1), r::pcg(12345)), (129708002, 2831084092, 4099845390));
}

/// clouds_shaft.wesl reads the shaft constants from the `Shaft` uniform and keeps the density expression of `rain::shaft_density`.
#[test]
fn shaft_shader_mirrors_rust() {
    for line in [
        "smoothstep(sh.precip_lo, sh.precip_hi, precip) * smoothstep(sh.cloud_lo, sh.cloud_hi, cloud)",
        "sh.gap + (1.0 - sh.gap) * smoothstep(sh.streak_lo, sh.streak_hi, streak)",
        "gate * streaks * (sh.ground_keep + (1.0 - sh.ground_keep) * clamp(hf, 0.0, 1.0))",
        "let xz0 = p.xz - sh.slant * (base_y - p.y);",
        "t_end = clamp((base_y - eye.y) / d.y, 0.0, sh.max_m)",
        "best = max(best, 1.0 - smoothstep(r * (1.0 - sh.cell_soft), r, distance(q, centre)));",
        "sh.cell_gap + (1.0 - sh.cell_gap) * best",
        "let q = rel / sh.cell_m + warp * sh.veil_warp;",
        "let grow = (1.0 + sh.veil_flare * clamp(hf, 0.0, 1.0)) * (1.0 + sh.veil_rvar * rvar);",
        "let dens = sh.veil_dens_lo + (1.0 - sh.veil_dens_lo) * fill / max(sh.cell_fill, 1e-6);",
        "miss *= 1.0 - dens * (1.0 - smoothstep(r * (1.0 - sh.veil_soft), r, distance(q, centre)));",
        "return sh.veil_gap + (1.0 - sh.veil_gap) * (1.0 - miss);",
        "let k = ((bitcast<u32>(i32(site.x)) * 73856093u) ^ (bitcast<u32>(i32(site.y)) * 19349663u) ^ salt) * 4u;",
    ] { assert!(SHAFT.contains(line), "clouds_shaft.wesl lost `{line}`"); }
}

#[test]
fn flash_uniform_matches_wgsl() {
    same_fields(&one_line(RENDER, "pub struct FlashGpu {"), &one_line(MARCH, "struct Flashes {"), "pub struct FlashGpu {", "struct Flashes {");
}

/// The flash term keeps the Rust reference's form (cloud_flash_lux's divisor, the flash cap), the composite adds it, the history never sees it.
#[test]
fn march_flash_mirrors_rust() {
    for line in ["s += k * flashes.l[i].rgb / (dot(dv, dv) + flashes.p[i].w * flashes.p[i].w);", "lum_f += tr * (sf - sf * ts);", "min(flashes.n, 4u)"] {
        assert!(MARCH.contains(line), "clouds_march.wesl lost `{line}`");
    }
    assert_eq!(nephthene_core::lightning::MAX_CLOUD_FLASHES, 4, "clouds_march.wesl caps the flashes at 4");
    assert!(COMPOSITE.contains("return vec4(c.rgb + f.rgb, c.a);"), "clouds_composite.wesl lost the additive flash");
    assert!(!RESOLVE.contains("flash"), "clouds_resolve.wesl reads the flash: it would smear through the history");
}
