//! Cloud formation gates (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release --example sky &&
//! cargo test --release --test formation -- --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is
//! a budget with a stated reason. Each knob is off by default, so each gate's red arm is the default.
//! G44: `clouds.formation.streets` lines the clouds up in rows along the wind.
//! G46: `clouds.look.ambient_occlusion` shades the inside of a cloud, so a thick cloud is not one flat tone.
//! G73: `clouds.formation.type_var` spreads the cloud-top altitude of the opaque columns (`clouds.debug_view` 6, untonemapped).
mod common;
use common::*;
use image::RgbImage;

/// Noon, no storms or ground fog, a fixed coverage, plus `sets`.
fn shot(label: &str, pose: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "12.0", "--size", "960x540", "--timeout", "900", "--set", "clouds.coverage_override=0.5", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false"];
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, pose, &args), pose)
}

fn mean_std(v: &[f32]) -> (f32, f32) {
    let n = v.len().max(1) as f64;
    let m = v.iter().map(|x| *x as f64).sum::<f64>() / n;
    (m as f32, (v.iter().map(|x| (*x as f64 - m).powi(2)).sum::<f64>() / n).sqrt() as f32)
}

/// Mean |difference| of the image's red channel between pixels `STRIDE` apart along x, over the same along y. The cloud-alpha probe is
/// grey, so red is the alpha. Rows running up the screen put their edges on the x axis: above 1.
fn row_ratio(im: &RgbImage) -> f32 {
    /// 8 px at 960x540 looking up through a 90 degree lens is about 25 m at the cloud base: under any cloud, over the resolve's grain.
    const STRIDE: u32 = 8;
    let (w, h) = (im.width(), im.height());
    let a = |x: u32, y: u32| im.get_pixel(x, y)[0] as f64;
    let (mut sx, mut sy) = (0f64, 0f64);
    for y in 0..h - STRIDE {
        for x in 0..w - STRIDE {
            sx += (a(x + STRIDE, y) - a(x, y)).abs();
            sy += (a(x, y + STRIDE) - a(x, y)).abs();
        }
    }
    (sx / sy.max(1e-9)) as f32
}

/// Rows must put at least half again as many cloud edges across the wind as along it: under that the eye finds no rows in the field.
const G44_ROWS: f32 = 1.5;

/// Pose `sky_up` looks up with the top of the frame toward -z; the wind blows along z (`wind.from_deg` 180), so the rows run up the
/// screen. Cloud alpha probe (`clouds.debug_view` 4). Red arm: streets 0, the plain field, must read under the budget.
#[test]
#[ignore = "manual gate"]
fn g44_streets_line_clouds_up_along_the_wind() {
    let base = ["clouds.debug_view=4", "wind.from_deg=180"];
    let on = row_ratio(&shot("g44_on", "sky_up", &[&base[..], &["clouds.formation.streets=0.8", "clouds.formation.street_stretch=2.5"]].concat()));
    let red = row_ratio(&shot("g44_red", "sky_up", &base));
    println!("G44 edges across / along the wind: streets {on:.2}, red arm (streets 0) {red:.2}, budget >= {G44_ROWS}");
    let mut f = vec![];
    if on < G44_ROWS { f.push(format!("no rows: {on:.2} < {G44_ROWS}")); }
    if red >= G44_ROWS { f.push(format!("red arm {red:.2} >= {G44_ROWS}: the metric finds rows in the plain field")); }
    finish("G44", f);
}

/// The tone spread inside opaque cloud must be at least 1.5 x the unshaded look's: less and a thick cloud still reads as one flat tone.
const G46_SHADING: f32 = 1.5;

/// Pose `sky_up`. Opaque cloud = alpha probe at its brightest in the off look (the probe does not depend on the lighting). Metric: standard
/// deviation of luma over those pixels, relative to their mean (the occlusion also darkens, so levels alone would flatter it).
/// Red arm: ambient_occlusion 0 (the reference itself: ratio 1).
#[test]
#[ignore = "manual gate"]
fn g46_ambient_occlusion_shades_cloud_bodies() {
    let alpha = shot("g46_alpha", "sky_up", &["clouds.debug_view=4"]);
    // The probe is tonemapped, so alpha 1 is not level 255, and the sun's rays are added on top near the disc. Alpha 1 = the probe's
    // 90th percentile (coverage 0.5 puts far more than a tenth of the frame under opaque cloud); opaque = within 2% of it.
    let mut levels: Vec<u8> = alpha.pixels().map(|p| p[0]).collect();
    levels.sort_unstable();
    let full = levels[levels.len() * 9 / 10] as f32;
    let contrast = |im: &RgbImage| {
        let (m, s) = mean_std(&im.pixels().zip(alpha.pixels()).filter(|(_, a)| (a[0] as f32 - full).abs() <= 0.02 * full).map(|(p, _)| luma(p)).collect::<Vec<_>>());
        s / m.max(1e-6)
    };
    let on = contrast(&shot("g46_on", "sky_up", &["clouds.look.ambient_occlusion=0.15"]));
    let red = contrast(&shot("g46_red", "sky_up", &[]));
    println!("G46 tone spread / mean inside opaque cloud: occlusion 0.15 {on:.4}, red arm (0) {red:.4}, budget >= {G46_SHADING} x red = {:.4}", G46_SHADING * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no opaque cloud in the red arm".into()); }
    if on < G46_SHADING * red { f.push(format!("cloud bodies no more shaded: {on:.4} < {:.4}", G46_SHADING * red)); }
    finish("G46", f);
}

/// Pixel level (sRGB-encoded 8 bit) to the linear value the probe wrote: `--no-tonemap` leaves only the target's encoding.
fn linear(level: u8) -> f32 {
    let c = level as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// A flat ground-up shot as `shot`, untonemapped (the cloud probes read as written), at one `resolve.jitter_step` pattern.
fn probe_shot(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "12.0", "--size", "960x540", "--timeout", "900", "--no-tonemap", "--set", "clouds.coverage_override=0.5", "--set", "storms.enabled=false",
        "--set", "ground_fog.enabled=false", "--set", Box::leak(format!("resolve.jitter_step={step}").into_boxed_str()) as &str];
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, "sky_up", &args), "sky_up")
}

/// The three `resolve.jitter_step` patterns the floors come from.
const G73_STEPS: [&str; 3] = ["0.618034", "0.7", "0.382"];
/// The three cloud fields: `clouds.base_tile_m` (the default, then 0.8 x and 1.2 x it) rescales the base noise, so each is another field (the clock
/// is frozen in a shot, so the wind offset, the map seed and the hour do not move the noise). Field i is shot with pattern i.
const G73_FIELDS: [&str; 3] = ["clouds.base_tile_m=11000.0", "clouds.base_tile_m=8800.0", "clouds.base_tile_m=13200.0"];
/// Red arm: the type noise is sampled at `base_tile_m` x `vary_tile_mul`; at this scale it is one value over the whole frame, so `type_var` moves
/// every top by the same amount and spreads none.
// ponytail: 1e6 x 11 km is far past the 120 km frame at any mip; a switch that forces a constant noise would be the exact form.
const G73_FLAT: &str = "clouds.look.vary_tile_mul=1000000.0";

/// Pose `sky_up`, noon, coverage 0.5. Opaque columns = the alpha probe (`debug_view` 4, untonemapped) above 0.98, from the type_var 0 frame of the
/// same field and pattern (the knob moves the tops, and the mask must not follow it). Metric: std over them of the cloud-top altitude probe (`debug_view` 6,
/// a share of the layer's depth). Floor: the spread (max - min) of the type_var 0 std over three different cloud fields (each with its own
/// jitter pattern), so it holds the field's own variation and the grain. Budget: the std with type_var 1 must exceed the std with 0 by more
/// than 3 x floor, in each field. Red arm: the type noise made flat (`G73_FLAT`, the map's type is already one value), so type_var has nothing
/// to spread: its gain over the same flat frame with type_var 0 must not pass the budget. type_var 1, the top of the knob's range: at 0.5 the gain
/// was 0.008 / -0.003 / 0.015 against a field spread of 0.004, so the metric did not separate it from the field.
#[test]
#[ignore = "manual gate"]
fn g73_type_var_spreads_the_cloud_tops() {
    let std_on_mask = |tops: &RgbImage, alpha: &RgbImage| {
        let v: Vec<f32> = tops.pixels().zip(alpha.pixels()).filter(|(_, a)| linear(a[0]) > 0.98).map(|(p, _)| linear(p[0])).collect();
        (mean_std(&v).1, v.len())
    };
    let (mut off, mut on, mut n) = ([0f32; 3], [0f32; 3], [0usize; 3]);
    for (i, st) in G73_STEPS.iter().enumerate() {
        let f = G73_FIELDS[i];
        let alpha = probe_shot(&format!("g73_alpha_{i}"), st, &["clouds.debug_view=4", f]);
        let a = std_on_mask(&probe_shot(&format!("g73_off_{i}"), st, &["clouds.debug_view=6", f]), &alpha);
        let b = std_on_mask(&probe_shot(&format!("g73_on_{i}"), st, &["clouds.debug_view=6", "clouds.formation.type_var=1.0", f]), &alpha);
        (off[i], on[i], n[i]) = (a.0, b.0, a.1);
    }
    let spread = |v: &[f32; 3]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
    let floor = spread(&off);
    let gains: Vec<f32> = (0..3).map(|i| on[i] - off[i]).collect();
    let flat_alpha = probe_shot("g73_alpha_flat", G73_STEPS[0], &["clouds.debug_view=4", G73_FIELDS[0], G73_FLAT]);
    let flat_off = std_on_mask(&probe_shot("g73_flat_off", G73_STEPS[0], &["clouds.debug_view=6", G73_FIELDS[0], G73_FLAT]), &flat_alpha).0;
    let flat_on = std_on_mask(&probe_shot("g73_flat_on", G73_STEPS[0], &["clouds.debug_view=6", "clouds.formation.type_var=1.0", G73_FIELDS[0], G73_FLAT]), &flat_alpha).0;
    let red = flat_on - flat_off;
    println!("G73 opaque columns {n:?}; std of cloud-top altitude (share of the layer) type_var 0 {off:.4?} (floor = spread over three fields {floor:.5}), type_var 1 {on:.4?}; gain {gains:.5?} (budget > 3 x floor = {:.5}); red arm (flat type noise) {flat_off:.4} -> {flat_on:.4}, gain {red:.5}", 3.0 * floor);
    let mut f = vec![];
    if n.iter().any(|c| *c < 1000) { f.push(format!("too few opaque columns {n:?}")); }
    for (i, g) in gains.iter().enumerate() { if *g <= 3.0 * floor { f.push(format!("field {i}: type_var 1 gains {g:.5} <= 3 x floor {:.5}", 3.0 * floor)); } }
    if red > 3.0 * floor { f.push(format!("red arm gains {red:.5} > budget {:.5}: the budget passes a flat type noise", 3.0 * floor)); }
    finish("G73", f);
}
