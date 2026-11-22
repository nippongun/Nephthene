//! Cloud look gates (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release --example sky &&
//! cargo test --release --test look -- --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is
//! a budget with a stated reason. Each knob is off by default, so each gate's red arm is the defaults.
//! G48: `clouds.look.ms_fill` (with `ms_k`) lights the bodies of opaque cloud: the diffuse fill reaches the middle of a cloud.
//! G49: `clouds.look.edge_gain` crisps the outline: fewer pixels sit in the soft ramp between 10% and 90% of the cloud's full level.
//! G50: `clouds.look.base_erode` carves billows, so the outline is rougher at the same area; `clouds.skip_empty` still changes no
//! pixel under that erosion (G47's check with the erosion on).
//! G53: `clouds.light_mean_erode` lets the sun reach an eroded cloud edge: edges near the sun are clearly brighter than edges away from it.
//! G54: `clouds.look.ambient_cover` puts the ground bounce and the sky light under thick cloud in the cloud's own shadow: opaque cloud seen from below is at most 0.75 of its off luma.
//! G55: `clouds.look.density_top` hardens the edge: the soft-edge share of the alpha probe falls.
//! G56: `clouds.look.base_rise` / `top_fade` shape the profile: a wide rise makes the base translucent, a late fade keeps the top opaque.
//! G57: `clouds.look.phase_g_fwd` / `phase_g_back` / `phase_back_mix` steer light: edge brightness near the sun over far from it.
//! G58: the temporal resolve averages the march jitter away: the jitter noise of the contrast preset is below a weaker resolve's by more than a real noise floor (pattern spread over `resolve.jitter_step`).
//! G60: `clouds.look.ambient_density_cap` takes the ripple bands out of cloud bases: the 3-30 px band of the default march lies closer to the converged march's, by more than the jitter-pattern spread.
//! G61: `clouds.light_far_taps` takes the speckle out of the sun-side gap: the jitter noise of the light march's far segment halves, beyond the pattern spread.
//! G62: `clouds.opaque_alpha` keeps the sun disc from showing through opaque cloud: no saturated pixel where the sun sits behind cloud, and nothing else moves by more than the 1% of white it hides.
//! G63: `clouds.look.air_scale` takes the navy out of cloud bases: the darkest 5% of opaque cloud is less blue (blue minus red) with the aerial in-scatter halved, by more than the jitter-pattern spread.
//! G64: `clouds.noise.mips` calms the far band: the frame-to-frame change 0-10 deg above the horizon under a turning camera is lower with mips, by more than the jitter-pattern spread.
//! G67: `clouds.high.enabled` puts a high cloud layer in the blue gaps: pixels above 30 deg elevation with no cumulus change by more than the jitter-pattern floor; off, nothing changes.
//! G68: the high layer's parallax: with the camera 2 km to the side, its image shifts less than the cumulus's, as its height demands.
//! G69: `clouds.shadow_far_m` puts cloud shadows on far terrain: the luma variance of the terrain band 15-60 km away is higher with the far cookie on, beyond the jitter-pattern floor; the band under 8 km is bit-identical.
//! G70: `clouds.look.air_scale_far_m` gives far clouds their haze back under a small `air_scale`: the high-pass noise of the far band (cloud depth over 20 km) is lower than with `air_scale` at every distance, beyond the jitter-pattern spread; the near bases do not move.
//! G76: the high layer's cirrus (mode 0) is not one straight direction: the structure-tensor coherence of its light over its pixels is lower than the first version's field, beyond the field floor.
//! G72: `clouds.shadow_far_full_res` takes the far shadow's ridge artefacts away: no more pure-black, orange or ridge-darkened pixels than with the far cookie off, and no more stair-stepping of its edges than a march at full resolution, each beyond the jitter-pattern floor.
mod common;
use common::*;
use image::RgbImage;
use nephthene::core as w;
use bevy::math::Vec3;

/// Hour 16, coverage 0.5, no storms or ground fog, plus `sets`.
fn shot(label: &str, pose: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "16.0", "--size", "960x540", "--timeout", "900", "--set", "clouds.coverage_override=0.5", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false"];
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, pose, &args), pose)
}

fn mean(v: &[f32]) -> f32 { (v.iter().map(|x| *x as f64).sum::<f64>() / v.len().max(1) as f64) as f32 }

/// Alpha 1 = the probe's 90th percentile of red (coverage 0.5 puts far more than a tenth of the frame under opaque cloud). The probe
/// is tonemapped, so alpha 1 is not level 255.
fn full_of(alpha: &RgbImage) -> f32 {
    let mut levels: Vec<u8> = alpha.pixels().map(|p| p[0]).collect();
    levels.sort_unstable();
    levels[levels.len() * 9 / 10] as f32
}

/// Largest channel difference between two frames, in 8-bit levels.
fn max_diff(a: &RgbImage, b: &RgbImage) -> u8 {
    a.pixels().zip(b.pixels()).flat_map(|(p, q)| (0..3).map(move |c| p[c].abs_diff(q[c]))).max().unwrap_or(0)
}

/// Opaque cloud body: the alpha probe within 2% of its full (as G46). The mean direct-light luma (`debug_view` 2) over those pixels,
/// with the red arm (no fill) as the reference. The fill exists to carry sunlight into the body, where the three octaves pass about
/// 1e-5 of it at optical depth 40 against a slab's 18% (docs/research/clouds_quality.md, item 1); at least doubling the direct light
/// inside opaque cloud is the least that says sunlight now reaches the body. The final tonemapped luma is not the metric: sky ambient
/// dominates there and the tonemap compresses, which is a look call, not the fill's job.
const G48_FILL: f32 = 2.0;

/// Pose `sky_east`. Arms: `ms_fill` 1 with `ms_k` 0.11 (the physical values: fill 1 is the slab's own energy, k = 0.75 (1 - 0.85)),
/// and the defaults (fill 0), both on the direct-light probe (`debug_view` 2). The mask comes from the defaults' alpha probe, so both
/// arms measure the same pixels.
/// Red arm: the defaults, the reference itself (ratio 1, under the budget by construction): it must have opaque cloud to measure.
#[test]
#[ignore = "manual gate"]
fn g48_fill_brightens_cloud_bodies() {
    let alpha = shot("g48_alpha", "sky_east", &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let body = |im: &RgbImage| {
        mean(&im.pixels().zip(alpha.pixels()).filter(|(_, a)| (a[0] as f32 - full).abs() <= 0.02 * full).map(|(p, _)| luma(p)).collect::<Vec<_>>())
    };
    let red = body(&shot("g48_red", "sky_east", &["clouds.debug_view=2"]));
    let on = body(&shot("g48_on", "sky_east", &["clouds.debug_view=2", "clouds.look.ms_fill=1", "clouds.look.ms_k=0.11"]));
    println!("G48 mean direct-light luma inside opaque cloud: fill 1 (k 0.11) {on:.2}, red arm (defaults) {red:.2}, budget >= {G48_FILL} x red = {:.2}", G48_FILL * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no opaque cloud in the red arm".into()); }
    if on < G48_FILL * red { f.push(format!("cloud bodies not lit by the fill: {on:.2} < {:.2}", G48_FILL * red)); }
    finish("G48", f);
}

/// Soft edge = the share of all pixels strictly between 10% and 90% of full. On arm <= 0.8 x red. Reason: gain 2 halves the width of the
/// density ramp inside the edge; a fifth fewer soft pixels is the least that reads as a crisper outline.
const G49_SOFT: f32 = 0.8;

/// Pose `sky_up`, not `sky_east`: in sky_east the flat ground fills about 45% of the frame at alpha-probe level 51-52, inside the
/// 10-90% band, so the soft share measured the ground; sky_up sees only sky. Alpha probe with `edge_gain` 2 against the defaults'
/// alpha probe. Full is taken from the red arm for both arms.
/// Red arm: the defaults' own soft share; it must have soft edge to measure.
#[test]
#[ignore = "manual gate"]
fn g49_edge_gain_crisps_outlines() {
    let red_alpha = shot("g49_red", "sky_up", &["clouds.debug_view=4"]);
    let on_alpha = shot("g49_on", "sky_up", &["clouds.debug_view=4", "clouds.look.edge_gain=2"]);
    let full = full_of(&red_alpha);
    let soft = |im: &RgbImage| {
        let n = im.pixels().filter(|p| (p[0] as f32) > 0.1 * full && (p[0] as f32) < 0.9 * full).count();
        n as f32 / (im.width() * im.height()) as f32
    };
    let (on, red) = (soft(&on_alpha), soft(&red_alpha));
    println!("G49 soft-edge share of pixels: edge_gain 2 {on:.4}, red arm (defaults) {red:.4}, budget <= {G49_SOFT} x red = {:.4}", G49_SOFT * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no soft edge in the red arm".into()); }
    if on > G49_SOFT * red { f.push(format!("outline not crisper: {on:.4} > {:.4}", G49_SOFT * red)); }
    finish("G49", f);
}

/// Outline roughness P^2 / A of the mask alpha >= half of full: needs the arm's own mask. On arm >= 1.2 x red. Reason: billows carved at
/// 250-1400 m add outline length at the same area; a fifth more is the least the eye reads as lumpier.
const G50_ROUGH: f32 = 1.2;

/// skip_empty with base_erode 0.5 must change no pixel by more than one level: the same bound as G47 (tests/skip_empty.rs), since the
/// early return's bound must hold under erosion too.
const G50_LEVELS: u8 = 1;

/// Outline roughness P^2 / A of the mask alpha >= half of `full`: A = mask pixels, P = mask pixels with a 4-neighbour outside the
/// mask (the frame's edge counts as outside). P^2 / A is scale-free, so a carved outline at the same area reads higher.
fn roughness(alpha: &RgbImage, full: f32) -> f32 {
    let (w, h) = (alpha.width() as i64, alpha.height() as i64);
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && alpha.get_pixel(x as u32, y as u32)[0] as f32 >= 0.5 * full;
    let (mut a, mut p) = (0f64, 0f64);
    for y in 0..h {
        for x in 0..w {
            if !inside(x, y) { continue; }
            a += 1.0;
            if [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().any(|&(u, v)| !inside(u, v)) { p += 1.0; }
        }
    }
    (p * p / a.max(1.0)) as f32
}

/// Pose `sky_east`. Alpha probes: `base_erode` 0.5 against the defaults, each with its own full. Then, normal look with `base_erode`
/// 0.5: `skip_empty` on against off must differ by at most one level (G47's check under erosion), and the red arm (`clouds.steps` 71,
/// with the erosion) against on must differ by more than one level, or the comparison cannot see a real change.
#[test]
#[ignore = "manual gate"]
fn g50_base_erode_roughens_outlines_and_skip_empty_holds() {
    let red_alpha = shot("g50_alpha_red", "sky_east", &["clouds.debug_view=4"]);
    let on_alpha = shot("g50_alpha_on", "sky_east", &["clouds.debug_view=4", "clouds.look.base_erode=0.5"]);
    let (on, red) = (roughness(&on_alpha, full_of(&on_alpha)), roughness(&red_alpha, full_of(&red_alpha)));
    println!("G50 outline roughness P^2/A of alpha >= 0.5 full: base_erode 0.5 {on:.2}, red arm (defaults) {red:.2}, budget >= {G50_ROUGH} x red = {:.2}", G50_ROUGH * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no outline in the red arm".into()); }
    if on < G50_ROUGH * red { f.push(format!("outlines not rougher: {on:.2} < {:.2}", G50_ROUGH * red)); }

    let erode = "clouds.look.base_erode=0.5";
    let on = shot("g50_skip_on", "sky_east", &[erode]);
    let off = shot("g50_skip_off", "sky_east", &[erode, "clouds.skip_empty=false"]);
    let red = shot("g50_steps_red", "sky_east", &[erode, "clouds.steps=71"]);
    let (d, r) = (max_diff(&on, &off), max_diff(&on, &red));
    println!("G50 skip_empty under base_erode 0.5: largest difference on vs off {d} levels (budget <= {G50_LEVELS}); red arm (steps 71) {r}");
    if d > G50_LEVELS { f.push(format!("skip_empty changed the eroded picture by {d} levels")); }
    if r <= G50_LEVELS { f.push(format!("red arm {r} <= {G50_LEVELS}: the comparison cannot see a small change")); }
    finish("G50", f);
}

/// Edge direct light 6-10 deg from the sun over 20-30 deg from it, at least 1.5 with `light_mean_erode`. Reason (docs/research/clouds_quality.md
/// section 5 item 4): a rim only reads as one when it is clearly brighter than a plain edge; 1.5x is the least that does.
const G53_RIM: f32 = 1.5;

/// Median of `v` (0 when empty).
fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Pose `sky_west` (examples/poses.json) at hour 16, `--size 960x540`, as the shots take it: the camera ray through pixel (x, y) and the sun's direction.
fn west_ray(x: f32, y: f32, (iw, ih): (f32, f32)) -> Vec3 {
    let (pos, look) = (Vec3::new(150.0, 1.7, 1.8), Vec3::new(-2000.0, 150.0, 500.0));
    let fwd = (look - pos).normalize();
    let right = fwd.cross(Vec3::Y).normalize();
    let up = right.cross(fwd);
    let t = (75f32.to_radians() / 2.0).tan();
    (fwd + right * ((2.0 * x / iw - 1.0) * t * iw / ih) + up * ((1.0 - 2.0 * y / ih) * t)).normalize()
}

/// Pose sky_west, 16 h, coverage 0.5, rays/storms/ground_fog off. Alpha probe (`debug_view` 4, as a share of `full_of`) picks the edge
/// (0.2-0.8) and opaque bodies (> 0.95) from the red arm's frame (the knob changes light only, not alpha); the direct-light probe
/// (`debug_view` 2) luma is taken at those pixels, medians by angle from the sun: edge near (6-10 deg) over edge far (20-30 deg).
/// Red arm: `light_mean_erode=false` (today's look, measured 0.8) must fail the budget. Noise floor: the red arm shot twice. Also prints
/// how much opaque bodies change (median direct light with the knob over without).
#[test]
#[ignore = "manual gate"]
fn g53_light_mean_erode_gives_a_silver_lining() {
    let pose = "sky_west";
    let base = ["clouds.debug_view=2", "rays.enabled=false"];
    let alpha = shot("g53_alpha", pose, &["clouds.debug_view=4", "rays.enabled=false"]);
    let full = full_of(&alpha);
    let (iw, ih) = (alpha.width() as f32, alpha.height() as f32);
    let sun = { let (el, az) = w::sun(&w::Clock::default(), 16.0); w::dir(el, az) };
    let (mut near, mut far, mut body) = (vec![], vec![], vec![]);
    for (x, y, a) in alpha.enumerate_pixels() {
        let a = a[0] as f32 / full;
        let ang = west_ray(x as f32 + 0.5, y as f32 + 0.5, (iw, ih)).dot(sun).clamp(-1.0, 1.0).acos().to_degrees();
        if a > 0.95 { body.push((x, y)); }
        else if (0.2..=0.8).contains(&a) {
            if (6.0..=10.0).contains(&ang) { near.push((x, y)); } else if (20.0..=30.0).contains(&ang) { far.push((x, y)); }
        }
    }
    println!("G53 pixels: edge near sun {}, edge far {}, opaque {}", near.len(), far.len(), body.len());
    assert!(near.len() > 100 && far.len() > 100 && body.len() > 100, "pose classes too small");
    let at = |im: &RgbImage, px: &[(u32, u32)]| median(px.iter().map(|&(x, y)| luma(im.get_pixel(x, y))).collect());
    let ratio = |im: &RgbImage| at(im, &near) / at(im, &far).max(1e-6);
    let on = shot("g53_on", pose, &[base[0], base[1], "clouds.light_mean_erode=true"]);
    let red = shot("g53_red", pose, &[base[0], base[1], "clouds.light_mean_erode=false"]);
    let red2 = shot("g53_red2", pose, &[base[0], base[1], "clouds.light_mean_erode=false"]);
    let (r_on, r_red, r_red2) = (ratio(&on), ratio(&red), ratio(&red2));
    println!("G53 edge direct light near/far sun: light_mean_erode {r_on:.2}, red arm (false) {r_red:.2}, red arm repeated {r_red2:.2} (noise floor {:.3}), budget >= {G53_RIM}", (r_red - r_red2).abs());
    println!("G53 opaque bodies (alpha > 0.95) median direct light: on {:.2}, off {:.2}, ratio {:.3}", at(&on, &body), at(&red, &body), at(&on, &body) / at(&red, &body).max(1e-6));
    let mut f = vec![];
    if r_on < G53_RIM { f.push(format!("no silver lining: {r_on:.2} < {G53_RIM}")); }
    if r_red >= G53_RIM { f.push(format!("red arm {r_red:.2} >= {G53_RIM}: the gate cannot fail")); }
    finish("G53", f);
}

/// Hour `hour`, coverage 0.6, no rays, storms or ground fog, plus `sets`. (G54's own frame: `shot` is hour 16, coverage 0.5.)
fn shot54(label: &str, pose: &str, hour: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", hour, "--size", "960x540", "--timeout", "900", "--set", "clouds.coverage_override=0.6", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false"];
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, pose, &args), pose)
}

/// The value `ambient_cover` stands for: 0.75 (1 - g) for droplets g = 0.85 is 0.11 (the physical value, as `ms_k`); 0.15 is a round value just above it.
const G54_COVER: &str = "clouds.look.ambient_cover=0.15";

/// Opaque cloud seen from below, on / off median display luma <= 0.75. Reason: the ground bounce is at least 60 % of a base's light (the
/// bounce zeroed leaves 66 of 162 levels), and in the cloud's shadow it passes the column's diffuse transmission 1 / (1 + 0.11 od), at most
/// 1 / (1 + 0.15 x 40) = 0.14 for a column of optical depth 40 or more (an opaque pixel is far past that). Taking away at least half of
/// that share leaves 1 - 0.6 x 0.5 = 0.70; 0.75 is that with a margin. Not a noise margin: renders repeat exactly.
const G54_RATIO: f32 = 0.75;

/// Pose sky_up, 12 h. Opaque cloud = alpha probe (`debug_view` 4) > 0.95 of `full_of`, from the red arm's frame (the knob changes light only).
/// (a) the median display luma over those pixels with 0.15 over off is at most `G54_RATIO`.
/// Red arm: `ambient_cover=0` (today) is the off arm itself: ratio 1 fails (a). The off arm shot twice must be identical (renders are
/// deterministic, so the floor is 0 and is asserted, not subtracted).
/// Report only: final-frame blue minus red (the darker base unmasks the aerial perspective's blue), the sky-ambient probe's (`debug_view` 3) blue minus red, and the p95 luma change of opaque cloud at sky_east 16 h (lit sides).
#[test]
#[ignore = "manual gate"]
fn g54_ambient_cover_greys_thick_bases() {
    let pose = "sky_up";
    let alpha = shot54("g54_alpha", pose, "12.0", &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let body: Vec<(u32, u32)> = alpha.enumerate_pixels().filter(|(_, _, a)| a[0] as f32 / full > 0.95).map(|(x, y, _)| (x, y)).collect();
    println!("G54 opaque pixels: {}", body.len());
    assert!(body.len() > 100, "no opaque cloud to measure");
    let lum = |im: &RgbImage| median(body.iter().map(|&(x, y)| luma(im.get_pixel(x, y))).collect());
    let b_r = |im: &RgbImage| mean(&body.iter().map(|&(x, y)| { let p = im.get_pixel(x, y); p[2] as f32 - p[0] as f32 }).collect::<Vec<_>>());
    let off = shot54("g54_off", pose, "12.0", &[]);
    let off2 = shot54("g54_off2", pose, "12.0", &[]);
    let on = shot54("g54_on", pose, "12.0", &[G54_COVER]);
    let (l_off, l_on) = (lum(&off), lum(&on));
    let ratio = l_on / l_off.max(1e-6);
    let repeat = max_diff(&off, &off2);
    println!("G54a opaque cloud median luma: ambient_cover 0.15 {l_on:.2}, red arm (0) {l_off:.2}, ratio {ratio:.3} (red arm ratio 1.000), budget <= {G54_RATIO}; red arm repeat max diff {repeat} levels");
    println!("G54 report: final-frame mean blue-red: on {:.2}, off {:.2}", b_r(&on), b_r(&off));

    let (ea, e_off, e_on) = (shot54("g54_east_alpha", "sky_east", "16.0", &["clouds.debug_view=4"]), shot54("g54_east_off", "sky_east", "16.0", &[]), shot54("g54_east_on", "sky_east", "16.0", &[G54_COVER]));
    let fe = full_of(&ea);
    let lit: Vec<(u32, u32)> = ea.enumerate_pixels().filter(|(_, _, a)| a[0] as f32 / fe > 0.95).map(|(x, y, _)| (x, y)).collect();
    let p95 = |im: &RgbImage| { let mut v: Vec<f32> = lit.iter().map(|&(x, y)| luma(im.get_pixel(x, y))).collect(); v.sort_by(|a, b| a.total_cmp(b)); v.get(v.len() * 95 / 100).copied().unwrap_or(0.0) };
    println!("G54 report: sky_east 16 h opaque cloud ({} px) p95 luma on {:.2}, off {:.2}", lit.len(), p95(&e_on), p95(&e_off));
    let amb_off = shot54("g54_amb_off", pose, "12.0", &["clouds.debug_view=3"]);
    let amb_on = shot54("g54_amb_on", pose, "12.0", &["clouds.debug_view=3", G54_COVER]);
    let (n_on, n_off) = (b_r(&amb_on), b_r(&amb_off));
    println!("G54 report: sky-ambient probe (debug_view 3) opaque-cloud blue-red: on {n_on:.2}, off {n_off:.2}; median luma on {:.2}, off {:.2}", lum(&amb_on), lum(&amb_off));

    let mut f = vec![];
    if repeat != 0 { f.push(format!("the off arm does not repeat ({repeat} levels): the red arm is not a reference")); }
    if ratio > G54_RATIO { f.push(format!("bases not dark enough: {ratio:.3} > {G54_RATIO}")); }
    if 1.0 <= G54_RATIO { f.push("red arm (ratio 1) passes: the gate cannot fail".into()); }
    finish("G54", f);
}

/// Pose `sky_west`, 16 h, rays off: the direct-light probe luma (`debug_view` 2) median at edge pixels (alpha 0.2-0.8 of `full`, from the
/// alpha probe `alpha`) 6-10 deg from the sun over those 20-30 deg from it; the same classes as G53.
fn edge_ratio(alpha: &RgbImage, full: f32, ims: &[&RgbImage]) -> Vec<f32> {
    let (iw, ih) = (alpha.width() as f32, alpha.height() as f32);
    let sun = { let (el, az) = w::sun(&w::Clock::default(), 16.0); w::dir(el, az) };
    let (mut near, mut far) = (vec![], vec![]);
    for (x, y, a) in alpha.enumerate_pixels() {
        let a = a[0] as f32 / full;
        if !(0.2..=0.8).contains(&a) { continue; }
        let ang = west_ray(x as f32 + 0.5, y as f32 + 0.5, (iw, ih)).dot(sun).clamp(-1.0, 1.0).acos().to_degrees();
        if (6.0..=10.0).contains(&ang) { near.push((x, y)); } else if (20.0..=30.0).contains(&ang) { far.push((x, y)); }
    }
    println!("edge pixels near the sun {}, far {}", near.len(), far.len());
    assert!(near.len() > 100 && far.len() > 100, "pose classes too small");
    let at = |im: &RgbImage, px: &[(u32, u32)]| median(px.iter().map(|&(x, y)| luma(im.get_pixel(x, y))).collect());
    ims.iter().map(|im| at(im, &near) / at(im, &far).max(1e-6)).collect()
}

/// Edge direct light near the sun over far from it, with `light_mean_erode` on in every arm (reason: with it off the light march
/// extinguishes the sun before the lobe matters, bugs.md 2026-11-13: the lobe even reads inverted, so only an arm where light arrives
/// measures the phase). Budgets, each against the defaults' ratio: a stronger forward lobe (`phase_g_fwd` 0.95 against 0.8) raises it by
/// at least a fifth; an all-back-lobe phase (`phase_back_mix` 1) lowers it to at most four fifths. `phase_g_back` has no arm: with the all-back phase, a
/// sharper back lobe (-0.95 against -0.3) changes single-scatter near/far (cos 0.99 / 0.91) by a factor of about 0.99, a 1% move of a
/// weak lobe whose sign the multiple-scatter octaves and the light march can flip (the render read +10%), so no budget with a physical
/// reason exists for it (docs/bugs.md). A fifth is the least a rim reads as brighter (G53 asks 1.5x for a rim).
const G57_FWD: f32 = 1.2;
const G57_BACK: f32 = 0.8;

/// Pose sky_west, 16 h, as G53: alpha probe once, then the direct-light probe (`debug_view` 2) per arm. Red arm: the defaults, which is
/// each budget's own reference (ratio 1) and so fails both by construction; it must have edge near and far to measure. Noise floor: the defaults' ratio under the
/// three jitter patterns of `G58_STEPS` (renders repeat exactly, so a repeat would give 0); the floor is the spread of the three.
#[test]
#[ignore = "manual gate"]
fn g57_phase_lobes_steer_light_toward_the_sun() {
    let pose = "sky_west";
    let alpha = shot("g57_alpha", pose, &["clouds.debug_view=4", "rays.enabled=false"]);
    let full = full_of(&alpha);
    let arm = |label: &str, extra: &[&str]| {
        let mut v = vec!["clouds.debug_view=2", "rays.enabled=false", "clouds.light_mean_erode=true"];
        v.extend(extra);
        shot(label, pose, &v)
    };
    let red = arm("g57_red", &[]);
    let (red2, red3) = (arm("g57_red2", &["resolve.jitter_step=0.7"]), arm("g57_red3", &["resolve.jitter_step=0.382"]));
    let fwd = arm("g57_fwd", &["clouds.look.phase_g_fwd=0.95"]);
    let back = arm("g57_back", &["clouds.look.phase_back_mix=1"]);
    let r = edge_ratio(&alpha, full, &[&red, &red2, &red3, &fwd, &back]);
    let (red, floor, fwd, back) = (r[0], r[..3].iter().cloned().fold(f32::MIN, f32::max) - r[..3].iter().cloned().fold(f32::MAX, f32::min), r[3], r[4]);
    println!("G57 edge direct light near/far sun: defaults {red:.3} (jitter steps 0.7 / 0.382: {:.3} / {:.3}; noise floor {floor:.3}); phase_g_fwd 0.95 {fwd:.3} (budget >= {:.3}); phase_back_mix 1 {back:.3} (budget <= {:.3})", r[1], r[2], G57_FWD * red, G57_BACK * red);
    let mut f = vec![];
    if fwd < G57_FWD * red { f.push(format!("forward lobe does not brighten toward the sun: {fwd:.3} < {:.3}", G57_FWD * red)); }
    if back > G57_BACK * red { f.push(format!("back lobe does not dim toward the sun: {back:.3} > {:.3}", G57_BACK * red)); }
    if floor >= 0.1 * (fwd - red) { f.push(format!("jitter floor {floor:.3} not under a tenth of the forward change {:.3}", fwd - red)); }
    finish("G57", f);
}

/// Share of the frame strictly between 10% and 90% of `full` (G49's soft edge), and the share at or above 90% (opaque body).
fn shares(im: &RgbImage, full: f32) -> (f32, f32) {
    let n = (im.width() * im.height()) as f32;
    let soft = im.pixels().filter(|p| (p[0] as f32) > 0.1 * full && (p[0] as f32) < 0.9 * full).count() as f32 / n;
    let solid = im.pixels().filter(|p| p[0] as f32 >= 0.9 * full).count() as f32 / n;
    (soft, solid)
}

/// Soft-edge share with `density_top` 3 at most 0.8 x the defaults'. Reason: G49's: a fifth fewer soft pixels is the least that reads
/// as a crisper outline. The knob makes the density rise toward the top of the profile, so the column fills with opacity sooner past the
/// edge and the edge ramp (seen from below, the cloud's whole depth along the view) narrows.
const G55_SOFT: f32 = 0.8;

/// Pose `sky_up`, alpha probe, full taken from the defaults' frame for every arm. Red arm: the defaults (`density_top` 1), the reference
/// itself (ratio 1, over the budget by construction). Noise floor: the defaults shot twice; it must be under a tenth of the change.
#[test]
#[ignore = "manual gate"]
fn g55_density_top_hardens_the_edge() {
    let red_im = shot("g55_red", "sky_up", &["clouds.debug_view=4"]);
    let red2_im = shot("g55_red2", "sky_up", &["clouds.debug_view=4"]);
    let on_im = shot("g55_on", "sky_up", &["clouds.debug_view=4", "clouds.look.density_top=3"]);
    let full = full_of(&red_im);
    let (on, red, red2) = (shares(&on_im, full).0, shares(&red_im, full).0, shares(&red2_im, full).0);
    let floor = (red - red2).abs();
    println!("G55 soft-edge share: density_top 3 {on:.4}, red arm (defaults) {red:.4}, repeated {red2:.4} (noise floor {floor:.4}), budget <= {G55_SOFT} x red = {:.4}", G55_SOFT * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no soft edge in the red arm".into()); }
    if on > G55_SOFT * red { f.push(format!("edge not harder: {on:.4} > {:.4}", G55_SOFT * red)); }
    if floor >= 0.1 * (red - on) { f.push(format!("noise floor {floor:.4} not under a tenth of the change {:.4}", red - on)); }
    finish("G55", f);
}

/// Opaque share (alpha at or above 90% of full) with `base_rise` [0.3, 0.3] at most 0.9 x the defaults'; with `top_fade` [0.95, 0.95] at
/// least 1.2 x. Reason: the defaults' rise is 3-7% of the layer's depth, so the base is a line; 0.3 makes the underside a translucent
/// ramp a tenth of the layer deep or more, and a tenth of the opaque cloud turning translucent is the least that reads as a soft base.
/// The fade starts at 75% (stratus) or 25% (cumulus) of the profile; at 0.95 it starts almost at the top, so the cloud keeps its full
/// density higher and a fifth more of the sky reads opaque.
const G56_BASE: f32 = 0.9;
const G56_TOP: f32 = 1.2;

/// Pose `sky_up`, alpha probe, full from the defaults' frame. Red arm: the defaults, each budget's own reference (ratio 1) so both fail
/// by construction. Noise floor: the defaults twice, under a tenth of the smaller change.
#[test]
#[ignore = "manual gate"]
fn g56_base_rise_and_top_fade_shape_the_profile() {
    let red_im = shot("g56_red", "sky_up", &["clouds.debug_view=4"]);
    let red2_im = shot("g56_red2", "sky_up", &["clouds.debug_view=4"]);
    let base_im = shot("g56_base", "sky_up", &["clouds.debug_view=4", "clouds.look.base_rise=[0.3,0.3]"]);
    let top_im = shot("g56_top", "sky_up", &["clouds.debug_view=4", "clouds.look.top_fade=[0.95,0.95]"]);
    let full = full_of(&red_im);
    let (red, red2, base, top) = (shares(&red_im, full).1, shares(&red2_im, full).1, shares(&base_im, full).1, shares(&top_im, full).1);
    let floor = (red - red2).abs();
    println!("G56 opaque share: base_rise 0.3 {base:.4} (budget <= {:.4}), top_fade 0.95 {top:.4} (budget >= {:.4}), red arm (defaults) {red:.4}, repeated {red2:.4} (noise floor {floor:.4})", G56_BASE * red, G56_TOP * red);
    let mut f = vec![];
    if red <= 0.0 { f.push("no opaque cloud in the red arm".into()); }
    if base > G56_BASE * red { f.push(format!("base not softer: {base:.4} > {:.4}", G56_BASE * red)); }
    if top < G56_TOP * red { f.push(format!("top not fuller: {top:.4} < {:.4}", G56_TOP * red)); }
    let small = (red - base).min(top - red);
    if floor >= 0.1 * small { f.push(format!("noise floor {floor:.4} not under a tenth of the smaller change {small:.4}")); }
    finish("G56", f);
}

/// G58: the temporal resolve averages the march jitter away. The jitter noise of a settled frame is measured as the difference between
/// two renders that differ only in `resolve.jitter_step` (another jitter pattern, the same cloud): the cloud's own structure, which is
/// at least 90 % of the 1-3 px energy in the contrast presets, is identical in both and cancels. The noise floor is real: the spread of
/// that estimate over the three pairs of three patterns. (A repeat of one render gives 0 by determinism and is no floor. Step 0.5 is
/// left out: its 2-value cycle does not stratify, so it is not a different pattern but a broken one.)
/// The preset is B of docs/plans/cloud_look_2.md (strong contrast), the one that makes grain visible.
const G58_PRESET: [&str; 15] = ["clouds.light_mean_erode=true", "clouds.light_gain=8", "clouds.ambient_scale=0.6", "clouds.look.ambient_occlusion=0.15",
    "clouds.shoulder=4", "clouds.shoulder_limit=8", "clouds.look.ms_fill=1", "clouds.look.ms_k=0.11", "clouds.look.edge_gain=2",
    "clouds.look.density_top=1.6", "clouds.look.base_erode=0.35", "clouds.look.ambient_cover=0.15", "clouds.look.phase_g_fwd=0.9",
    "clouds.coverage_override=0.4", "storms.enabled=false"];
/// Three jitter patterns (golden ratio, and two others whose per-visit step stratifies).
const G58_STEPS: [&str; 3] = ["0.618034", "0.7", "0.382"];

/// Pose sky_east 16 h, settled (`--settle 200`), preset B plus `sets`.
fn shot58(label: &str, sets: &[&str]) -> RgbImage {
    let mut a = vec!["--hour", "16.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false"];
    for s in G58_PRESET.iter().chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_east", &a), "sky_east")
}

/// Luma minus its 5x5 box mean (the 1-3 px band), clamped at the frame edge.
fn high_pass_img(im: &RgbImage) -> Vec<f32> {
    let (w, h) = (im.width() as i32, im.height() as i32);
    let l: Vec<f32> = im.pixels().map(luma).collect();
    let at = |x: i32, y: i32| l[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| at(x, y) - (-2..=2).map(|j| (-2..=2).map(|i| at(x + i, y + j)).sum::<f32>()).sum::<f32>() / 25.0).collect()
}

/// std(hp(a) - hp(b)) / sqrt 2 over `mask`: the noise one render carries when a and b share the cloud and differ in the jitter.
fn pair_noise(a: &[f32], b: &[f32], mask: &[bool]) -> f32 {
    let d: Vec<f64> = a.iter().zip(b).zip(mask).filter(|(_, m)| **m).map(|((x, y), _)| (*x - *y) as f64).collect();
    let m = d.iter().sum::<f64>() / d.len().max(1) as f64;
    ((d.iter().map(|v| (v - m).powi(2)).sum::<f64>() / d.len().max(1) as f64).sqrt() / std::f64::consts::SQRT_2) as f32
}

/// The jitter noise of each of the three pairs of `G58_STEPS`, with `sets` on top of the preset: three estimates of one quantity, whose
/// spread is the noise floor.
fn noise58(tag: &str, sets: &[&str], mask: &[bool]) -> [f32; 3] {
    let hp: Vec<Vec<f32>> = G58_STEPS.iter().map(|st| {
        let step = format!("resolve.jitter_step={st}");
        let mut v = sets.to_vec(); v.push(&step);
        high_pass_img(&shot58(&format!("g58_{tag}_{st}"), &v))
    }).collect();
    [pair_noise(&hp[0], &hp[1], mask), pair_noise(&hp[0], &hp[2], mask), pair_noise(&hp[1], &hp[2], mask)]
}

/// Budget: the three estimates of the jitter noise of the shipped resolve all lie below the three of a weaker one (`clouds.temporal_alpha`
/// 0.2, twice the blend of the default 0.1, so about half the frames averaged): the two arms' ranges (min to max over the jitter
/// patterns, the noise floor of each) do not overlap. Reason: the resolve exists to average the jitter away; if a change to the march
/// or the resolve made the noise independent of how much is averaged, or buried it in the pattern-to-pattern spread, the ranges would
/// overlap. Mask: opaque cloud = alpha probe above 0.95 of full, 7x7 eroded so the silhouette is not counted.
/// Red arm: `temporal_alpha=0.2` is the weak resolve itself.
/// `resolve.blue_noise` was measured with this instrument (docs/decisions.md): no change beyond the floor, so the knob was removed.
#[test]
#[ignore = "manual gate"]
fn g58_temporal_resolve_averages_the_jitter_away() {
    let alpha = shot58("g58_alpha", &["clouds.debug_view=4"]);
    let (w, h, full) = (alpha.width() as i32, alpha.height() as i32, full_of(&alpha));
    let on = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && alpha.get_pixel(x as u32, y as u32)[0] as f32 / full > 0.95;
    let mask: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| (-3..=3).all(|j| (-3..=3).all(|i| on(x + i, y + j)))).collect();
    let (green, red) = (noise58("green", &[], &mask), noise58("red", &["clouds.temporal_alpha=0.2"], &mask));
    let range = |v: &[f32; 3]| (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max));
    let ((g0, g1), (r0, r1)) = (range(&green), range(&red));
    let n = mask.iter().filter(|b| **b).count();
    println!("G58 jitter noise (luma levels, 5x5 high-pass, {n} opaque px), pairs of 3 jitter patterns: shipped resolve {green:.3?} (mean {:.3}, floor = spread {:.3}), red arm temporal_alpha 0.2 {red:.3?} (mean {:.3}, spread {:.3}); budget: max shipped {g1:.3} < min red {r0:.3}", mean(&green), g1 - g0, mean(&red), r1 - r0);
    let mut f = vec![];
    if n < 1000 { f.push("no opaque cloud to measure".into()); }
    if g1 >= r0 { f.push(format!("the resolve does not average the jitter away: shipped max {g1:.3} >= weak resolve min {r0:.3}")); }
    finish("G58", f);
}

/// G60: ripple bands in the bases. The default look with the two ambient terms on at the values of docs/plans/cloud_look_2.md's presets A and B (ambient light dominates the bases, so the bands are not buried under direct light), pose sky_west
/// 16 h, coverage 0.7. The ambient occlusion and the cover term are exponential in the density of the sample, and the eroded density
/// jumps between 0 and 1 inside one eye-march step, so the jitter average of a coarse march keeps a bias that follows the detail:
/// wavy bands, 3-30 px, that a march of 800 steps does not have. The metric is that bias: mean |band(a) - band(converged)| over opaque
/// cloud, band = 3x3 box mean minus 15x15 box mean of luma, a = the default `clouds.steps`, converged = `clouds.steps` 800 of the same
/// arm. The noise floor is real: the same metric with the jitter pattern varied (`resolve.jitter_step`, three patterns), which moves the
/// default march's bias by what the jitter leaves, not by what the arm changes.
const G60_PRESET: [&str; 4] = ["clouds.look.ambient_occlusion=0.15", "clouds.look.ambient_cover=0.08", "clouds.coverage_override=0.7", "storms.enabled=false"];

fn shot60(label: &str, sets: &[&str]) -> RgbImage {
    let mut a = vec!["--hour", "16.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false"];
    for s in G60_PRESET.iter().chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_west", &a), "sky_west")
}

/// Mean of the (2r+1)^2 box around each pixel (separable, clamped at the frame edge).
fn box_mean(v: &[f32], w: usize, h: usize, r: i64) -> Vec<f32> {
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        (0..h as i64).flat_map(|y| (0..w as i64).map(move |x| (x, y))).map(|(x, y)| {
            let n = (2 * r + 1) as f32;
            (-r..=r).map(|k| { let (u, t) = if horizontal { ((x + k).clamp(0, w as i64 - 1), y) } else { (x, (y + k).clamp(0, h as i64 - 1)) }; src[t as usize * w + u as usize] }).sum::<f32>() / n
        }).collect()
    };
    pass(&pass(v, true), false)
}

/// Luma's 3-30 px band: 3x3 box mean minus 15x15 box mean.
fn band_img(im: &RgbImage) -> Vec<f32> {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let l: Vec<f32> = im.pixels().map(luma).collect();
    box_mean(&l, w, h, 1).iter().zip(box_mean(&l, w, h, 7)).map(|(a, b)| a - b).collect()
}

/// Mean |band(a) - band(b)| over `mask`.
fn band_gap(a: &[f32], b: &[f32], mask: &[bool]) -> f32 {
    let d: Vec<f32> = a.iter().zip(b).zip(mask).filter(|(_, m)| **m).map(|((x, y), _)| (x - y).abs()).collect();
    mean(&d)
}

/// Budget: with the cap (0.25) the default march's band bias is at most 0.75 of the red arm's (cap 0 = today), and the improvement is
/// more than three times the noise floor, the spread of the red arm's bias over the three jitter patterns. Reasons: a quarter less
/// error is the least that reads as fewer bands; three times the floor keeps a pattern-to-pattern wobble from passing as an improvement.
/// Red arm: `ambient_density_cap=0` is the arm itself. The cap's look cost is printed (mean luma of opaque cloud, on over red).
#[test]
#[ignore = "manual gate"]
fn g60_ambient_density_cap_removes_ripple_bands() {
    let alpha = shot60("g60_alpha", &["clouds.debug_view=4"]);
    let (w, h, full) = (alpha.width() as i32, alpha.height() as i32, full_of(&alpha));
    let on = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && alpha.get_pixel(x as u32, y as u32)[0] as f32 / full > 0.95;
    let mask: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| (-7..=7).all(|j| (-7..=7).all(|i| on(x + i, y + j)))).collect();
    let n = mask.iter().filter(|b| **b).count();
    let arm = |tag: &str, cap: &str| -> (Vec<f32>, RgbImage) {
        let cap = format!("clouds.look.ambient_density_cap={cap}");
        let im = shot60(&format!("g60_{tag}"), &[&cap]);
        let truth = shot60(&format!("g60_{tag}_800"), &[&cap, "clouds.steps=800"]);
        (band_img(&truth), im)
    };
    let (truth_red, im_red) = arm("red", "0");
    let (truth_on, im_on) = arm("on", "0.25");
    let (b_red, b_on) = (band_gap(&band_img(&im_red), &truth_red, &mask), band_gap(&band_img(&im_on), &truth_on, &mask));
    let floor: Vec<f32> = G58_STEPS.iter().map(|st| {
        let step = format!("resolve.jitter_step={st}");
        band_gap(&band_img(&shot60(&format!("g60_floor_{st}"), &["clouds.look.ambient_density_cap=0", &step])), &truth_red, &mask)
    }).collect();
    let spread = floor.iter().cloned().fold(f32::MIN, f32::max) - floor.iter().cloned().fold(f32::MAX, f32::min);
    let lum = |im: &RgbImage| mean(&im.pixels().zip(&mask).filter(|(_, m)| **m).map(|(p, _)| luma(p)).collect::<Vec<_>>());
    println!("G60 band bias vs the 800-step march ({n} opaque px, luma levels): cap 0.25 {b_on:.3}, red arm (cap 0) {b_red:.3}, ratio {:.3}; red arm over 3 jitter patterns {floor:.3?} (floor = spread {spread:.4}); budget on <= 0.75 red and red - on > 3 x floor = {:.4}; mean opaque luma on {:.1}, red {:.1}", b_on / b_red, 3.0 * spread, lum(&im_on), lum(&im_red));
    let mut f = vec![];
    if n < 1000 { f.push("no opaque cloud to measure".into()); }
    if b_on > 0.75 * b_red { f.push(format!("bands not reduced: {b_on:.3} > 0.75 x {b_red:.3}")); }
    if b_red - b_on <= 3.0 * spread { f.push(format!("the improvement {:.4} is not over three times the noise floor {spread:.4}", b_red - b_on)); }
    finish("G60", f);
}

/// G61: the dark speckled blotch beside the gap near the sun (preset C of docs/plans/cloud_look_2.md, sky_west 16 h, coverage 0.7). The
/// light march's far segment is one tap at a random place in the middle half of 1500 m; near a cloud edge it hits or misses, so the light
/// is bimodal from pixel to pixel and the dozen visits a settled frame averages leave a speckled patch. The metric is G58's: the jitter
/// noise, std(hp(a) - hp(b)) / sqrt 2 for two renders that differ only in `resolve.jitter_step` (the cloud itself cancels), over the window
/// of the blotch (x 720-820, y 60-150 of 1600x900, the verifier's box). Three patterns give three pairs; their spread is the floor.
/// It measures jitter noise only. The dark patch itself (a backlit thick core beside the gap) is the same at 2, 4, 8 and 32 taps: it is the
/// light march's converged answer, not noise, and this gate says nothing about it (docs/bugs.md).
const G61_PRESET: [&str; 15] = ["clouds.light_mean_erode=true", "clouds.light_gain=12", "clouds.ambient_scale=0.2", "clouds.look.ambient_occlusion=0.5",
    "clouds.shoulder=4", "clouds.shoulder_limit=12", "clouds.look.ms_fill=0.5", "clouds.look.ms_k=0.11", "clouds.look.edge_gain=3",
    "clouds.look.density_top=2.5", "clouds.look.base_erode=0.5", "clouds.look.ambient_cover=0.6", "clouds.look.phase_g_fwd=0.95",
    "clouds.look.phase_back_mix=0.2", "clouds.coverage_override=0.7"];

fn noise61(tag: &str, sets: &[&str], mask: &[bool]) -> [f32; 3] {
    let hp: Vec<Vec<f32>> = G58_STEPS.iter().map(|st| {
        let step = format!("resolve.jitter_step={st}");
        let mut a = vec!["--hour", "16.0", "--size", "1600x900", "--timeout", "900", "--settle", "200", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false", "--set", &step];
        for s in G61_PRESET.iter().chain(sets) { a.extend(["--set", *s]); }
        high_pass_img(&read(&shoot(&format!("g61_{tag}_{st}"), "sky_west", &a), "sky_west"))
    }).collect();
    [pair_noise(&hp[0], &hp[1], mask), pair_noise(&hp[0], &hp[2], mask), pair_noise(&hp[1], &hp[2], mask)]
}

/// Budget: the jitter noise with two far taps is at most half of the one tap's (the red arm, `light_far_taps=1`, today), and the largest
/// of its three estimates lies under the smallest of the red arm's (the two ranges, each the arm's own noise floor, do not overlap).
/// Reason: half the amplitude is the least that reads as a calmer patch (6 dB); the ranges keep a pattern-to-pattern wobble from passing.
#[test]
#[ignore = "manual gate"]
fn g61_far_taps_calm_the_sun_side_speckle() {
    // ponytail: the verifier's box for the blotch at 1600x900; a different pose or size needs another window.
    let mask: Vec<bool> = (0..900).flat_map(|y| (0..1600).map(move |x| (60..150).contains(&y) && (720..820).contains(&x))).collect();
    let (red, on) = (noise61("red", &["clouds.light_far_taps=1"], &mask), noise61("on", &["clouds.light_far_taps=2"], &mask));
    let range = |v: &[f32; 3]| (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max));
    let ((r0, r1), (o0, o1)) = (range(&red), range(&on));
    println!("G61 jitter noise in the blotch window (luma levels, 5x5 high-pass), 3 jitter patterns: red arm (1 tap) {red:.3?} (mean {:.3}, spread {:.3}), 2 taps {on:.3?} (mean {:.3}, spread {:.3}); budget: mean on <= 0.5 x mean red = {:.3} and max on {o1:.3} < min red {r0:.3}", mean(&red), r1 - r0, mean(&on), o1 - o0, 0.5 * mean(&red));
    let mut f = vec![];
    if mean(&red) <= 0.0 { f.push("no noise in the red arm to measure".into()); }
    if mean(&on) > 0.5 * mean(&red) { f.push(format!("noise not halved: {:.3} > 0.5 x {:.3}", mean(&on), mean(&red))); }
    if o1 >= r0 { f.push(format!("the ranges overlap: max on {o1:.3} >= min red {r0:.3}")); }
    finish("G61", f);
}

/// G62: the sun disc through opaque cloud. Pose sky_west 16 h, coverage 0.7 puts the sun behind cloud whose opacity probe is full all
/// around it, yet a dozen pure-white pixels remain: the disc's HDR light is some 1e5 times the sky's, so the sliver of opacity the resolve
/// leaves under 1 (measured between 0.99 and 0.999) still saturates. With `opaque_alpha` 0.99 (the march's own cutoff, a
/// transmittance of 0.01) the composite takes that opacity as 1.
/// Metric (a): pixels with every channel >= 254 in the frame (the sun is behind cloud, so any is the disc). Budget: 0 on, over three jitter
/// patterns (`resolve.jitter_step`: the pattern floor of the red arm's count is reported and its minimum must stay above 0).
/// Metric (b): the picture elsewhere. Snapping an opacity of 0.99 or more to 1 hides at most 1% of what shows through: 2.55 of 255
/// levels, so at most 3 levels away from the disc (a window of 12 px around it). Red arm of (b): `opaque_alpha` 0.9 hides 10% of the sky and moves more.
/// Precondition: the sun sits in opaque cloud (the on arm's alpha probe is within 2% of full in a 15 px window around the disc).
const G62_SET: &str = "clouds.opaque_alpha=0.99";
const G62_LEVELS: u8 = 3;
const G62_SAT: u8 = 254;

fn shot62(label: &str, sets: &[&str]) -> RgbImage {
    let mut a = vec!["--hour", "16.0", "--size", "1600x900", "--timeout", "900", "--settle", "200", "--set", "clouds.coverage_override=0.7", "--set", "storms.enabled=false",
        "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false"];
    for s in sets { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_west", &a), "sky_west")
}

fn white(im: &RgbImage) -> Vec<(u32, u32)> { im.enumerate_pixels().filter(|(_, _, p)| p.0.iter().all(|c| *c >= G62_SAT)).map(|(x, y, _)| (x, y)).collect() }

#[test]
#[ignore = "manual gate"]
fn g62_opaque_alpha_hides_the_sun_disc() {
    let (mut red, mut on) = (vec![], vec![]);
    let mut base = None;
    for (i, st) in ["0.618", "0.3", "0.45"].iter().enumerate() {
        let step = format!("resolve.jitter_step={st}");
        let r = shot62(&format!("g62_red{i}"), &[&step]);
        red.push(white(&r).len());
        on.push(white(&shot62(&format!("g62_on{i}"), &[&step, G62_SET])).len());
        if i == 0 { base = Some(r); }
    }
    let base = base.unwrap();
    let disc = white(&base);
    let (cx, cy) = (disc.iter().map(|p| p.0).sum::<u32>() / disc.len().max(1) as u32, disc.iter().map(|p| p.1).sum::<u32>() / disc.len().max(1) as u32);
    let alpha = shot62("g62_alpha", &["clouds.debug_view=4", G62_SET]);
    let full = full_of(&alpha);
    let ring: Vec<f32> = alpha.enumerate_pixels().filter(|(x, y, _)| x.abs_diff(cx) <= 7 && y.abs_diff(cy) <= 7).map(|(_, _, p)| p[0] as f32).collect();
    let opaque_ring = ring.iter().filter(|a| (**a - full).abs() <= 0.02 * full).count() as f32 / ring.len().max(1) as f32;
    let away = |a: &RgbImage| a.enumerate_pixels().filter(|(x, y, _)| x.abs_diff(cx) > 12 || y.abs_diff(cy) > 12).map(|(x, y, _)| (x, y)).collect::<Vec<_>>();
    let far_diff = |a: &RgbImage| away(a).iter().map(|&(x, y)| (0..3).map(|c| a.get_pixel(x, y)[c].abs_diff(base.get_pixel(x, y)[c])).max().unwrap()).max().unwrap_or(0);
    let on_img = shot62("g62_on_view", &[G62_SET]);
    let wide = shot62("g62_wide", &["clouds.opaque_alpha=0.9"]);
    let (d_on, d_wide) = (far_diff(&on_img), far_diff(&wide));
    println!("G62 saturated pixels over 3 jitter patterns: opaque_alpha 0.99 {on:?}, red arm (1) {red:?} (floor: spread {}); budget on == 0, red min > 0; disc at ({cx},{cy}), opaque share of the 15 px window {opaque_ring:.2}", red.iter().max().unwrap() - red.iter().min().unwrap());
    println!("G62 largest change away from the disc: 0.99 {d_on} levels (budget <= {G62_LEVELS}), red arm 0.9 {d_wide}");
    let mut f = vec![];
    if on.iter().any(|n| *n > 0) { f.push(format!("the disc shows through: {on:?}")); }
    if red.iter().any(|n| *n == 0) { f.push(format!("red arm {red:?} has no disc: the gate cannot fail")); }
    if opaque_ring < 0.9 { f.push(format!("the sun is not behind opaque cloud: {opaque_ring:.2} of the window")); }
    if d_on > G62_LEVELS { f.push(format!("the knob moved the picture by {d_on} levels")); }
    if d_wide <= G62_LEVELS { f.push(format!("red arm 0.9 moved it by {d_wide} <= {G62_LEVELS}: the comparison cannot see a bigger change")); }
    finish("G62", f);
}

/// G63: navy bases. Preset D of docs/plans/cloud_look_2.md (exact list, storms, ground fog and rays off), pose sky_up 12 h, coverage 0.7,
/// 960x540. The aerial in-scatter of the 1.5-2 km of air in front of a base is blue and lends it about a third of its light; scaling
/// it (`clouds.look.air_scale`, in-scatter only, not the air's transmittance) must make the darkest bases less blue.
/// Metric: over opaque cloud (alpha probe > 0.95 of full, same mask for every arm: the knob does not touch the alpha), the darkest 5% by
/// luma of each arm, mean blue minus red in 8-bit levels. Floor: the same metric at air_scale 1 over three jitter patterns
/// (`resolve.jitter_step`); the reduction (1.0 minus 0.5, same pattern) must exceed three times that spread, a stated margin over
/// the pattern noise. Reason for the direction: less blue in-scatter means less blue light. Red arm: the mechanism absent, a layer with no air
/// in front of it (`clouds.bottom_m` 30, `top_m` 300, own alpha mask, another pattern): the in-scatter is proportional to the air's optical
/// depth between eye and cloud, so air_scale 1.0 minus 0.5 must fail the same budget. Also reported: luma and RGB of the darkest 5% at 1.0, 0.5 and 0.
const G63_PRESET: [&str; 22] = ["clouds.light_gain=8", "clouds.ambient_scale=0.3", "clouds.look.ambient_occlusion=0.15", "clouds.shoulder=4", "clouds.shoulder_limit=8",
    "clouds.look.ms_fill=0.5", "clouds.look.ms_k=0.6", "clouds.look.edge_gain=1.5", "clouds.look.density_top=1.2", "clouds.look.base_erode=0.35",
    "clouds.look.ambient_cover=0.15", "clouds.look.phase_g_fwd=0.9", "clouds.look.phase_back_mix=0.2", "clouds.steps=144", "clouds.light_far_taps=8",
    "clouds.light_mean_erode=true", "clouds.look.ambient_density_cap=0.25", "clouds.opaque_alpha=0.99", "clouds.coverage_override=0.7",
    "storms.enabled=false", "ground_fog.enabled=false", "rays.enabled=false"];

fn shot63(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--hour", "12.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", &st];
    for s in G63_PRESET.iter().chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_up", &a), "sky_up")
}

/// (luma, [r, g, b]) means of the darkest 5% of the masked pixels.
fn darkest5(im: &RgbImage, mask: &[bool]) -> (f32, [f32; 3]) {
    let mut v: Vec<(f32, [u8; 3])> = im.pixels().zip(mask).filter(|(_, m)| **m).map(|(p, _)| (luma(p), [p[0], p[1], p[2]])).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let k = (v.len() / 20).max(1);
    let m = |c: usize| mean(&v[..k].iter().map(|p| p.1[c] as f32).collect::<Vec<_>>());
    (mean(&v[..k].iter().map(|p| p.0).collect::<Vec<_>>()), [m(0), m(1), m(2)])
}

#[test]
#[ignore = "manual gate"]
fn g63_air_scale_takes_the_navy_out_of_bases() {
    let alpha = shot63("g63_alpha", G58_STEPS[0], &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let mask: Vec<bool> = alpha.pixels().map(|p| p[0] as f32 / full > 0.95).collect();
    let n = mask.iter().filter(|b| **b).count();
    let by = |c: &[f32; 3]| c[2] - c[0];
    let (mut one, mut half, mut zero) = (vec![], vec![], vec![]);
    for (i, st) in G58_STEPS.iter().enumerate() {
        one.push(darkest5(&shot63(&format!("g63_one{i}"), st, &[]), &mask));
        if i == 0 {
            half.push(darkest5(&shot63("g63_half", st, &["clouds.look.air_scale=0.5"]), &mask));
            zero.push(darkest5(&shot63("g63_zero", st, &["clouds.look.air_scale=0"]), &mask));
        }
    }
    let blues: Vec<f32> = one.iter().map(|d| by(&d.1)).collect();
    let spread = blues.iter().cloned().fold(f32::MIN, f32::max) - blues.iter().cloned().fold(f32::MAX, f32::min);
    let green = by(&one[0].1) - by(&half[0].1);
    let low = ["clouds.bottom_m=30", "clouds.top_m=300"];
    let low_alpha = shot63("g63_low_alpha", G58_STEPS[1], &[&low[..], &["clouds.debug_view=4"]].concat());
    let low_full = full_of(&low_alpha);
    let low_mask: Vec<bool> = low_alpha.pixels().map(|p| p[0] as f32 / low_full > 0.95).collect();
    let low_one = darkest5(&shot63("g63_low_one", G58_STEPS[1], &low), &low_mask);
    let low_half = darkest5(&shot63("g63_low_half", G58_STEPS[1], &[&low[..], &["clouds.look.air_scale=0.5"]].concat()), &low_mask);
    let red = by(&low_one.1) - by(&low_half.1);
    println!("G63 darkest 5% of {n} opaque px (luma, RGB): air_scale 1.0 {:.1} {:.1?}, 0.5 {:.1} {:.1?}, 0 {:.1} {:.1?}", one[0].0, one[0].1, half[0].0, half[0].1, zero[0].0, zero[0].1);
    println!("G63 blue minus red: 1.0 over 3 patterns {blues:.2?} (floor = spread {spread:.2}), 0.5 {:.2}, 0 {:.2}; reduction at 0.5 {green:.2} (budget > 3 x spread = {:.2}); red arm (layer 30-300 m, {} opaque px, darkest 5% luma {:.1}, air_scale 1 minus 0.5) {red:.2}", by(&half[0].1), by(&zero[0].1), 3.0 * spread, low_mask.iter().filter(|b| **b).count(), low_one.0);
    let mut f = vec![];
    if n < 5000 { f.push(format!("too little opaque cloud to measure: {n} px")); }
    if low_mask.iter().filter(|b| **b).count() < 5000 { f.push("too little opaque cloud in the red arm to measure".into()); }
    if green <= 3.0 * spread { f.push(format!("air_scale 0.5 is not less blue beyond the pattern spread: {green:.2} <= {:.2}", 3.0 * spread)); }
    if red > 3.0 * spread { f.push(format!("red arm passes the budget: {red:.2}; the gate cannot fail")); }
    finish("G63", f);
}

/// Pose sky_east's geometry (examples/poses.json): camera 1.7 m up, looking at (2000, 150, -500) from (-150, 1.7, 1.8), vertical fov 75 deg.
/// The row of elevation `e` (deg) in a frame of height `h`: a pinhole camera pitched up by the look-at's elevation.
fn east_row(e: f32, h: u32) -> i32 {
    let pitch = ((150.0f32 - 1.7) / ((2000.0f32 + 150.0).hypot(-500.0 - 1.8))).atan();
    let half = (75.0f32.to_radians() / 2.0).tan();
    (h as f32 / 2.0 * (1.0 - (e.to_radians() - pitch).tan() / half)).round() as i32
}

/// G64: frame-to-frame change in the far band. Pose sky_east 16 h, defaults at coverage 0.5 (storms, ground fog, rays off), settled 100
/// frames, then the camera yaws 0.1 deg per frame (`--turn 6,60`) and 12 frames one apart are shot. The band is the rows from the horizon
/// (0 deg) to 10 deg above it. Metric: mean |luma change| between consecutive frames over the band. Both arms see the same motion, so the
/// difference is what the noise lookup adds. Floor: the metric at three jitter patterns (`resolve.jitter_step`) of the off arm. Budget:
/// the reduction (off minus on, same pattern) must exceed three times that spread, a stated margin over the pattern noise.
/// Caveat: a lookup that averages the fine detail also lowers the change that real motion makes of it; the metric cannot split the two.
/// Red arm: `noise.mips` true with `look.lod_bias` -8, so every tap reads level 0 of the mipped tile: the mip chain is built and bound but never
/// read, the mechanism is absent, and the reduction (same pattern) must fail the budget.
fn flicker64(label: &str, step: &str, sets: &[&str]) -> f32 {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--hour", "16.0", "--size", "960x540", "--timeout", "900", "--settle", "100", "--turn", "6,60", "--seq", "12,1", "--set", "clouds.coverage_override=0.5",
        "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false", "--set", &st];
    for s in sets { a.extend(["--set", *s]); }
    let fr = seq(label, "sky_east", 12, &a);
    let (y0, y1) = (east_row(10.0, 540) as u32, east_row(0.0, 540) as u32);
    let band = |im: &RgbImage| -> Vec<f32> { (y0..y1).flat_map(|y| (0..im.width()).map(move |x| (x, y))).map(|(x, y)| luma(im.get_pixel(x, y))).collect() };
    let b: Vec<Vec<f32>> = fr.iter().map(band).collect();
    mean(&b.windows(2).map(|p| mean(&p[0].iter().zip(&p[1]).map(|(x, y)| (x - y).abs()).collect::<Vec<_>>())).collect::<Vec<_>>())
}

#[test]
#[ignore = "manual gate"]
fn g64_noise_mips_calm_the_far_band() {
    let off: Vec<f32> = G58_STEPS.iter().enumerate().map(|(i, st)| flicker64(&format!("g64_off{i}"), st, &[])).collect();
    let on: Vec<f32> = G58_STEPS.iter().enumerate().map(|(i, st)| flicker64(&format!("g64_on{i}"), st, &["clouds.noise.mips=true"])).collect();
    let range = |v: &[f32]| (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max));
    let ((o0, o1), (n0, n1)) = (range(&off), range(&on));
    let spread = o1 - o0;
    let green = mean(&off) - mean(&on);
    let red_arm = flicker64("g64_red", G58_STEPS[1], &["clouds.noise.mips=true", "clouds.look.lod_bias=-8"]);
    let red = off[1] - red_arm;
    println!("G64 mean |luma change| per frame in the 0-10 deg band (rows {}..{}): mips off {off:.4?} (floor = spread {spread:.4}), mips on {on:.4?} (spread {:.4}); reduction {green:.4} ({:.1}%), budget > 3 x spread = {:.4}; red arm (mips built, lod_bias -8, same pattern) {red:.4}", east_row(10.0, 540), east_row(0.0, 540), n1 - n0, 100.0 * green / mean(&off), 3.0 * spread);
    let mut f = vec![];
    if mean(&off) <= 0.0 { f.push("no change in the band to measure".into()); }
    if green <= 3.0 * spread { f.push(format!("mips do not calm the far band beyond the pattern spread: {green:.4} <= {:.4}", 3.0 * spread)); }
    if red > 3.0 * spread { f.push(format!("red arm passes the budget: {red:.4}; the gate cannot fail")); }
    finish("G64", f);
}

/// G67: the high layer. Pose sky_up 12 h, coverage 0.4 (storms, ground fog off), 960x540. Mask: blue gap = alpha probe (`debug_view` 4, high
/// layer off) under 1% of full over a 7x7 neighbourhood (the resolve blurs a cloud's edge), and the ray above 30 deg elevation. Metric: mean
/// |difference| of the three channels over the mask between an arm and the layer off at the same jitter pattern. Floor: the same metric
/// between the layer-off frames of the three patterns (`resolve.jitter_step`, 0.618034 / 0.7 / 0.382), pairwise. Budget: the layer on must
/// change the gap by more than three times the largest floor, a stated margin over the pattern noise.
/// Red arm: `enabled=true` with `coverage=0` (the layer is drawn but holds no sheet: the mechanism is absent) on another pattern must change
/// the gap by no more than the budget, and no pixel at all against the layer off at the same pattern.
fn shot67(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--hour", "12.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "clouds.coverage_override=0.4", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", &st];
    for s in sets { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_up", &a), "sky_up")
}

/// The ray through pixel (x, y) of a pose (position, look-at, vertical fov in degrees) as the shots take it.
fn pose_ray(pos: Vec3, look: Vec3, fov: f32, x: f32, y: f32, (iw, ih): (f32, f32)) -> Vec3 {
    let fwd = (look - pos).normalize();
    let right = fwd.cross(Vec3::Y).normalize();
    let up = right.cross(fwd);
    let t = (fov.to_radians() / 2.0).tan();
    (fwd + right * ((2.0 * x / iw - 1.0) * t * iw / ih) + up * ((1.0 - 2.0 * y / ih) * t)).normalize()
}

fn mean_abs_diff(a: &RgbImage, b: &RgbImage, mask: &[bool]) -> f32 {
    let d: Vec<f32> = a.pixels().zip(b.pixels()).zip(mask).filter(|(_, m)| **m).map(|((p, q), _)| (0..3).map(|c| p[c].abs_diff(q[c]) as f32).sum::<f32>() / 3.0).collect();
    mean(&d)
}

#[test]
#[ignore = "manual gate"]
fn g67_high_layer_fills_the_blue_gaps() {
    let alpha = shot67("g67_alpha", G58_STEPS[0], &["clouds.debug_view=4"]);
    let (w, h, full) = (alpha.width() as i32, alpha.height() as i32, full_of(&alpha));
    let (pos, look) = (Vec3::new(0.0, 1.7, 30.0), Vec3::new(0.0, 1000.0, 330.0));
    let clear = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && (alpha.get_pixel(x as u32, y as u32)[0] as f32 / full) < 0.01;
    let mask: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let el = pose_ray(pos, look, 90.0, x as f32 + 0.5, y as f32 + 0.5, (w as f32, h as f32)).y.asin().to_degrees();
        el > 30.0 && (-3..=3).all(|j| (-3..=3).all(|i| clear(x + i, y + j)))
    }).collect();
    let n = mask.iter().filter(|b| **b).count();
    let off: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot67(&format!("g67_off{i}"), st, &[])).collect();
    let on: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot67(&format!("g67_on{i}"), st, &["clouds.high.enabled=true"])).collect();
    let floor = [mean_abs_diff(&off[0], &off[1], &mask), mean_abs_diff(&off[0], &off[2], &mask), mean_abs_diff(&off[1], &off[2], &mask)];
    let max_floor = floor.iter().cloned().fold(0.0, f32::max);
    let changes: Vec<f32> = (0..3).map(|i| mean_abs_diff(&on[i], &off[i], &mask)).collect();
    let zero = shot67("g67_zero", G58_STEPS[1], &["clouds.high.enabled=true", "clouds.high.coverage=0"]);
    let red_change = mean_abs_diff(&zero, &off[1], &mask);
    let zero_diff = max_diff(&zero, &off[1]);
    let budget = 3.0 * max_floor;
    println!("G67 blue-gap pixels above 30 deg: {n} of {}; mean |change| layer on over off, 3 patterns {changes:.3?}; floor (off frames between patterns) {floor:.4?}; budget > 3 x {max_floor:.4} = {budget:.3}", w * h);
    println!("G67 red arm (enabled, coverage 0): mean |change| {red_change:.4} (must be <= budget), largest pixel difference {zero_diff} (must be 0)");
    let mut f = vec![];
    if n < 20000 { f.push(format!("too few blue-gap pixels: {n}")); }
    if changes.iter().any(|c| *c <= budget) { f.push(format!("the layer changes the gap by {changes:.3?}, not beyond the budget {budget:.3}")); }
    if red_change > budget { f.push(format!("red arm (coverage 0) passes the budget: {red_change:.4}; the gate cannot fail")); }
    if zero_diff != 0 { f.push(format!("an empty sheet moved {zero_diff} levels")); }
    finish("G67", f);
}

/// G68: parallax. Poses parallax_a and parallax_b (examples/poses.json): the camera looks north 25 deg up with a 25 deg field of view (a narrow one keeps the shift near-uniform over the frame), the second 2 km east of the first.
/// The high layer is shot alone (no cumulus: coverage override 0; the cellular field, coverage 0.5 and optical depth 1, for contrast everywhere) and its image shift
/// between the poses is found by correlation: luma minus its 15x15 box mean at half resolution, shifted over +-130 x +-6 px (half-res), the
/// shift with the largest normalised cross-correlation over the overlap, in full-res px. The cumulus cannot be measured this way: it spans
/// 1.5-6 km, so its shift spans 100s of px, past the frame's overlap, and its correlation is 0.04 (reported, not gated).
/// Instead heights are the reference. For a sheet at altitude h the displacement of every pixel between the poses follows from the two cameras'
/// pinholes and a flat sheet (the planet's curvature moves a sheet 21 km away by 0.3%); `predicted` is its median over the pixels that carry the
/// correlation (the strongest fifth of the 9 km sheet's high-pass) and the quartile range over them. Budgets: (1) the measured shift of the sheet at 9 km equals the prediction for 9 km within the larger of 2 px (the
/// half-res step of the search) and half the quartile range (the correlation sees the whole spread of displacements); (2) it is smaller than
/// the prediction for 6 km, the cumulus's top and so its smallest possible shift, by more than that tolerance. Floor: the measurement over
/// three jitter patterns (`resolve.jitter_step`; the sheet has none, so the spread is 0 and the tolerance carries the budget).
/// The altocumulus (mode 1) sits at `alt_cells_m` (default 5000), so the green arm sets 9000 for the 9 km sheet. Red arm: the sheet at `alt_cells_m` 4500 (inside the cumulus layer) must miss both budgets.
fn shot68(label: &str, pose: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--hour", "12.0", "--timeout", "900", "--settle", "200", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false", "--set", &st];
    for s in sets { a.extend(["--set", *s]); }
    read(&shoot(label, pose, &a), pose)
}

/// (luma - 15x15 box mean of it) on a 2x2-averaged image.
fn hp_half(im: &RgbImage) -> (Vec<f32>, usize, usize) {
    let (w, h) = ((im.width() / 2) as usize, (im.height() / 2) as usize);
    let l: Vec<f32> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        (0..4).map(|k| luma(im.get_pixel((2 * x + k % 2) as u32, (2 * y + k / 2) as u32))).sum::<f32>() / 4.0
    }).collect();
    let b = box_mean(&l, w, h, 7);
    (l.iter().zip(&b).map(|(a, b)| a - b).collect(), w, h)
}

/// The shift (full-res px, dx dy) of `b` against `a` with the largest normalised cross-correlation, and that correlation.
fn image_shift(a: &RgbImage, b: &RgbImage) -> (i32, i32, f32) {
    let ((ha, w, h), (hb, _, _)) = (hp_half(a), hp_half(b));
    let mut best = (0, 0, f32::MIN);
    for dy in -6i32..=6 { for dx in -130i32..=130 {
        let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
        for y in (0.max(-dy) as usize)..(h as i32).min(h as i32 - dy) as usize {
            for x in (0.max(-dx) as usize)..(w as i32).min(w as i32 - dx) as usize {
                let (p, q) = (ha[y * w + x] as f64, hb[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize] as f64);
                ab += p * q; aa += p * p; bb += q * q;
            }
        }
        let c = (ab / (aa * bb).sqrt().max(1e-9)) as f32;
        if c > best.2 { best = (dx * 2, dy * 2, c); }
    }}
    best
}

/// Median x displacement (full-res px) of the pixels of pose parallax_a that `keep` takes, when the camera is 2 km east, for a flat sheet at `alt`; and the quartile range.
fn predicted_shift(alt: f32, keep: &dyn Fn(usize, usize) -> bool) -> (f32, f32) {
    let (pa, la, fov, (iw, ih)) = (Vec3::new(0.0, 1.7, 0.0), Vec3::new(0.0, 466.0, 1000.0), 25.0f32, (960.0f32, 540.0f32));
    let pb = pa + Vec3::new(2000.0, 0.0, 0.0);
    let fwd = (la - pa).normalize();
    let right = fwd.cross(Vec3::Y).normalize();
    let t = (fov.to_radians() / 2.0).tan();
    let mut d = vec![];
    for y in (0..540).step_by(4) { for x in (0..960).step_by(4) {
        let r = pose_ray(pa, la, fov, x as f32 + 0.5, y as f32 + 0.5, (iw, ih));
        if r.y <= 0.05 || !keep(x, y) { continue; }
        let v = pa + r * ((alt - pa.y) / r.y) - pb;
        let (zc, xc) = (v.dot(fwd), v.dot(right));
        d.push((xc / zc / (t * iw / ih) + 1.0) / 2.0 * iw - (x as f32 + 0.5));
    }}
    d.sort_by(|a, b| a.total_cmp(b));
    (d[d.len() / 2], d[3 * d.len() / 4] - d[d.len() / 4])
}

#[test]
#[ignore = "manual gate"]
fn g68_high_layer_shifts_less_than_the_cumulus() {
    const HIGH: [&str; 6] = ["clouds.coverage_override=0.0", "clouds.high.enabled=true", "clouds.high.coverage=0.5", "clouds.high.optical_depth=1.0", "clouds.high.mode=1", "clouds.high.alt_cells_m=9000"];
    let shift = |tag: &str, st: &str, sets: &[&str]| -> (i32, i32, f32) {
        let a = shot68(&format!("g68_{tag}_a"), "parallax_a", st, sets);
        let b = shot68(&format!("g68_{tag}_b"), "parallax_b", st, sets);
        let r = image_shift(&a, &b);
        println!("G68 {tag} (jitter {st}): shift ({}, {}) px, correlation {:.3}", r.0, r.1, r.2);
        r
    };
    let high: Vec<(i32, i32, f32)> = G58_STEPS.iter().enumerate().map(|(i, st)| shift(&format!("high{i}"), st, &HIGH)).collect();
    let cum = shift("cumulus", G58_STEPS[0], &["clouds.coverage_override=0.4"]);
    let mut low_sets = HIGH.to_vec(); low_sets.push("clouds.high.alt_cells_m=4500");
    let low = shift("low", G58_STEPS[0], &low_sets);
    let xs: Vec<f32> = high.iter().map(|r| r.0 as f32).collect();
    let spread = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
    // The pixels that carry the correlation: the strongest fifth of the 9 km sheet's high-pass (half-res, so one mask pixel covers 2x2).
    let (hp, hw, _) = hp_half(&shot68("g68_mask", "parallax_a", G58_STEPS[0], &HIGH));
    let mut mag: Vec<f32> = hp.iter().map(|v| v.abs()).collect();
    mag.sort_by(|a, b| a.total_cmp(b));
    let cut = mag[mag.len() * 4 / 5];
    let keep = |x: usize, y: usize| hp[(y / 2) * hw + x / 2].abs() >= cut;
    let (p9, q9) = predicted_shift(9000.0, &keep);
    let p6 = predicted_shift(6000.0, &keep).0;
    let (p45, _) = predicted_shift(4500.0, &keep);
    let tol = 2.0f32.max(q9 / 2.0);
    let m = xs[0];
    println!("G68 sheet at 9 km: measured dx {xs:?} at correlation {:.2} (the cells deform under parallax, so it is modest; the red arm is what shows the measure discriminates) (floor = spread over 3 jitter patterns {spread}); predicted dx {p9:.1} (quartile range {q9:.1}) tolerance {tol:.1}; cumulus top 6 km would shift {p6:.1}; 4.5 km {p45:.1}; cumulus measured {} px at correlation {:.2} (not gated)", high[0].2, cum.0, cum.2);
    println!("G68 red arm (sheet at 4.5 km): measured {} against prediction {p45:.1}; budget (1) |measured - {p9:.1}| <= {tol:.1}, (2) |measured| < |{p6:.1}| - {tol:.1}", low.0);
    let mut f = vec![];
    let check = |v: f32| ((v - p9).abs() <= tol, v.abs() < p6.abs() - tol);
    let (g1, g2) = check(m);
    let (r1, r2) = check(low.0 as f32);
    if !g1 { f.push(format!("the sheet's shift {m} misses the 9 km prediction {p9:.1} by more than {tol:.1}")); }
    if !g2 { f.push(format!("the sheet's shift {m} is not smaller than the cumulus top's {p6:.1} by {tol:.1}")); }
    if r1 { f.push(format!("red arm meets budget (1): {} vs {p9:.1}; the gate cannot fail", low.0)); }
    if r2 { f.push(format!("red arm meets budget (2): {} vs {p6:.1}; the gate cannot fail", low.0)); }
    finish("G68", f);
}

/// G69: the far cloud-shadow cookie. `--mountains`, pose mtn_west (camera 250 m up at x = -15 km looking east), 16 h, coverage 0.4 (storms and
/// ground fog off), 960x540. Bands from the terrain itself: each pixel's ray is marched against `terrain::mountains()` and a pixel counts when it
/// hits inside the 48 km grid at a distance of 15-60 km (far) or under 8 km (near), and every pixel in its 7x7 neighbourhood does too (a silhouette
/// is neither). 8 km is the near cookie's inner 80%, where the far one fades in (`shadow_far_blend` 0.2 of its 10 km half-width); 15 km is
/// beyond its edge, where only the far one shadows.
/// Metric (far): luma variance over the band. Floor: the spread (max - min) of that variance over the layer-off frames of the three jitter
/// patterns (`resolve.jitter_step`, 0.618034 / 0.7 / 0.382). Budget: the far cookie must raise the variance, at each pattern, by more than three
/// times that floor, a stated margin over the pattern noise. Metric (near): the largest channel difference over the near band between the far
/// cookie on and off, at each pattern; budget 0, bit-identical.
/// Red arms: (far) the far cookie drawn (`shadow_far_m` 80000) but read by nothing: `shadow_far_direct` 0 (no surface term) and
/// `sky.cloud_shafts` false (the air's shadow off), against the same two settings with the cookie off, on another pattern; its gain must fail
/// the far budget. (near) `shadow_far_blend` 0.5 (the fade starts at 5 km, inside the near band) must change the near band, which fails the near budget.
fn shot69(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--mountains", "--hour", "16.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "clouds.coverage_override=0.4", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", &st];
    for s in sets { a.extend(["--set", *s]); }
    read(&shoot(label, "mtn_west", &a), "mtn_west")
}

/// Distance along each pixel's ray to the mountains' terrain (None: no hit inside the grid within 80 km).
fn terrain_depth(w: u32, h: u32) -> Vec<Option<f32>> {
    use nephthene::core::rain::Ground;
    let g = w::terrain::mountains();
    let half = g.w as f32 * g.cell_m / 2.0;
    let (pos, look) = (Vec3::new(-15000.0, 250.0, 0.0), Vec3::new(0.0, 1600.0, 0.0));
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let d = pose_ray(pos, look, 60.0, x as f32 + 0.5, y as f32 + 0.5, (w as f32, h as f32));
        let mut t = 0.0f32;
        while t < 80000.0 {
            let p = pos + d * t;
            if p.x.abs() > half || p.z.abs() > half { return None; }
            if p.y < g.height(p.x, p.z) { return Some(t); }
            t += 25.0 + 0.003 * t;
        }
        None
    }).collect()
}

fn band69(depth: &[Option<f32>], (w, h): (i32, i32), lo: f32, hi: f32) -> Vec<bool> {
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && depth[(y * w + x) as usize].is_some_and(|t| t >= lo && t < hi);
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| (-3..=3).all(|j| (-3..=3).all(|i| inside(x + i, y + j)))).collect()
}

fn variance69(im: &RgbImage, mask: &[bool]) -> f32 {
    let l: Vec<f32> = im.pixels().zip(mask).filter(|(_, m)| **m).map(|(p, _)| luma(p)).collect();
    let m = mean(&l);
    l.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / l.len().max(1) as f32
}

fn masked_max_diff(a: &RgbImage, b: &RgbImage, mask: &[bool]) -> u8 {
    a.pixels().zip(b.pixels()).zip(mask).filter(|(_, m)| **m).flat_map(|((p, q), _)| (0..3).map(move |c| p[c].abs_diff(q[c]))).max().unwrap_or(0)
}

#[test]
#[ignore = "manual gate"]
fn g69_far_shadows_vary_the_far_terrain() {
    let (w, h) = (960u32, 540u32);
    let depth = terrain_depth(w, h);
    let (far, near) = (band69(&depth, (w as i32, h as i32), 15000.0, 60000.0), band69(&depth, (w as i32, h as i32), 0.0, 8000.0));
    let (nf, nn) = (far.iter().filter(|b| **b).count(), near.iter().filter(|b| **b).count());
    let off: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot69(&format!("g69_off{i}"), st, &[])).collect();
    let on: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot69(&format!("g69_on{i}"), st, &["clouds.shadow_far_m=80000"])).collect();
    let v_off: Vec<f32> = off.iter().map(|im| variance69(im, &far)).collect();
    let v_on: Vec<f32> = on.iter().map(|im| variance69(im, &far)).collect();
    let floor = v_off.iter().cloned().fold(f32::MIN, f32::max) - v_off.iter().cloned().fold(f32::MAX, f32::min);
    let gains: Vec<f32> = (0..3).map(|i| v_on[i] - v_off[i]).collect();
    let near_diff: Vec<u8> = (0..3).map(|i| masked_max_diff(&on[i], &off[i], &near)).collect();
    let unread = ["clouds.shadow_far_direct=0", "sky.cloud_shafts=false"];
    let red_off = shot69("g69_red_off", G58_STEPS[1], &unread);
    let red = shot69("g69_red", G58_STEPS[1], &[&unread[..], &["clouds.shadow_far_m=80000"]].concat());
    let red_gain = variance69(&red, &far) - variance69(&red_off, &far);
    let wide = shot69("g69_wide", G58_STEPS[1], &["clouds.shadow_far_m=80000", "clouds.shadow_far_blend=0.5"]);
    let wide_near = masked_max_diff(&wide, &off[1], &near);
    let budget = 3.0 * floor;
    println!("G69 far band {nf} px, near band {nn} px; far luma variance off {v_off:.2?}, on {v_on:.2?}; gain {gains:.2?}; floor (off spread over 3 patterns) {floor:.3}; budget gain > 3 x floor = {budget:.3}");
    println!("G69 near band max difference on vs off {near_diff:?} (budget 0); red arms: cookie drawn but unread, gain {red_gain:.3} (must fail the budget), blend 0.5 near difference {wide_near} (must be > 0)");
    let mut f = vec![];
    if nf < 2000 || nn < 2000 { f.push(format!("bands too small: far {nf}, near {nn}")); }
    if gains.iter().any(|g| *g <= budget) { f.push(format!("the far cookie raises the far variance by {gains:.2?}, not beyond the budget {budget:.3}")); }
    if near_diff.iter().any(|d| *d != 0) { f.push(format!("the near band changed: {near_diff:?}")); }
    if red_gain > budget { f.push(format!("red arm (cookie unread) passes the far budget: {red_gain:.3}; the gate cannot fail")); }
    if wide_near == 0 { f.push("red arm (blend 0.5) leaves the near band alone; the near check cannot fail".to_string()); }
    finish("G69", f);
}

/// G70: `air_scale` with a distance term. Preset E of docs/plans/cloud_look_3.md (its `air_scale` 0.1 strips the aerial haze from distant clouds too, which
/// leaves the far band a mosaic of dashes), 960x540, storms, ground fog and rays off.
/// Far band: pose sky_east 16 h, coverage 0.4, the rows above the horizon where the cloud's depth is over 20 km. The depth comes from the depth probe
/// (`debug_view` 5 writes depth over `max_distance_m`, tonemapped, so no level is read as a distance): a shot at 90 km (cloud in view, level >= 3 so a
/// cloud at 1.5 km is not confused with a gap) against a shot with `max_distance_m` 20000, which draws nothing beyond 20 km: cloud in the first and not
/// in the second is cloud beyond 20 km. The mask is eroded by the 5x5 high-pass window. The probe does not depend on `air_scale`.
/// Metric: std of the luma high-pass (`high_pass_img`) over the band. Floor: the spread (max - min) of that std for E without the distance term over the
/// three jitter patterns (`resolve.jitter_step`). Budget: `air_scale_far_m` 20000 must lower the std, at each pattern, by more than three times that
/// floor, a stated margin over the pattern noise. Reason for the direction: the haze in front of a far cloud is smooth in the image and the march's
/// fine detail is not, so the more of it is kept the less the dashes stand out against the cloud.
/// Near bases: pose sky_up 12 h, coverage 0.7, the darkest 5% of opaque cloud (alpha probe above 0.95 of full, as G63). The cloud is at 1.5-2.5 km, under
/// the 5 km where the scale starts to rise, so the darkest 5% must stay within the floor (spread over the three patterns of E's darkest 5% luma, at least one 8-bit level: the quantisation) of E's,
/// same pattern.
/// Red arms: (far) `air_scale_far_m` 1e9, the scale still 0.1 at every cloud in view (the mechanism absent), same pattern as the green arm's first frame: its
/// reduction must fail the far budget. (near) `air_scale_far_m` 2000, the scale rising from 500 m, which reaches the bases: it must fail the near budget.
const G70_E: [&str; 27] = ["clouds.light_gain=8", "clouds.ambient_scale=0.3", "clouds.look.ambient_occlusion=0.15", "clouds.shoulder=4", "clouds.shoulder_limit=8",
    "clouds.look.ms_fill=0.5", "clouds.look.ms_k=0.6", "clouds.look.edge_gain=1.5", "clouds.look.density_top=1.2", "clouds.look.base_erode=0.35",
    "clouds.look.ambient_cover=0.15", "clouds.look.phase_g_fwd=0.9", "clouds.look.phase_back_mix=0.2", "clouds.steps=144", "clouds.light_far_taps=8",
    "clouds.light_mean_erode=true", "clouds.look.ambient_density_cap=0.25", "clouds.opaque_alpha=0.99", "clouds.look.air_scale=0.1", "clouds.noise.mips=true",
    "clouds.shadow_far_m=80000", "clouds.formation.type_var=0.4", "clouds.far_lod.enabled=true", "clouds.high.enabled=true", "clouds.high.mode=0",
    "clouds.high.coverage=0.5", "clouds.high.optical_depth=0.8"];

fn shot70(label: &str, pose: &str, hour: &str, cover: &str, step: &str, sets: &[&str]) -> RgbImage {
    let (st, cv) = (format!("resolve.jitter_step={step}"), format!("clouds.coverage_override={cover}"));
    let mut a = vec!["--hour", hour, "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false",
        "--set", "rays.enabled=false", "--set", &st, "--set", &cv];
    for s in G70_E.iter().chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, pose, &a), pose)
}

fn std70(hp: &[f32], mask: &[bool]) -> f32 {
    let v: Vec<f64> = hp.iter().zip(mask).filter(|(_, m)| **m).map(|(x, _)| *x as f64).collect();
    let m = v.iter().sum::<f64>() / v.len().max(1) as f64;
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt() as f32
}

fn spread(v: &[f32]) -> f32 { v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min) }

#[test]
#[ignore = "manual gate"]
fn g70_air_scale_far_m_keeps_the_haze_on_far_clouds() {
    let (w, h) = (960i32, 540i32);
    let far_m = "clouds.look.air_scale_far_m=20000";
    let near_probe = shot70("g70_probe_near", "sky_east", "16.0", "0.4", G58_STEPS[0], &["clouds.debug_view=5"]);
    let cut_probe = shot70("g70_probe_cut", "sky_east", "16.0", "0.4", G58_STEPS[0], &["clouds.debug_view=5", "clouds.max_distance_m=20000"]);
    let horizon = east_row(0.0, h as u32);
    let raw: Vec<bool> = near_probe.pixels().zip(cut_probe.pixels()).enumerate()
        .map(|(i, (a, b))| (i as i32 / w) < horizon && a[0] >= 3 && b[0] == 0).collect();
    let band: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| (-2..=2).all(|j| (-2..=2).all(|i| { let (xx, yy) = (x + i, y + j); xx >= 0 && yy >= 0 && xx < w && yy < h && raw[(yy * w + xx) as usize] }))).collect();
    let n = band.iter().filter(|b| **b).count();
    let (mut off, mut on) = (vec![], vec![]);
    for (i, st) in G58_STEPS.iter().enumerate() {
        off.push(std70(&high_pass_img(&shot70(&format!("g70_off{i}"), "sky_east", "16.0", "0.4", st, &[])), &band));
        on.push(std70(&high_pass_img(&shot70(&format!("g70_on{i}"), "sky_east", "16.0", "0.4", st, &[far_m])), &band));
    }
    let red = std70(&high_pass_img(&shot70("g70_red", "sky_east", "16.0", "0.4", G58_STEPS[1], &["clouds.look.air_scale_far_m=1e9"])), &band);
    let floor = spread(&off);
    let gains: Vec<f32> = (0..3).map(|i| off[i] - on[i]).collect();
    let red_gain = off[1] - red;

    let alpha = shot70("g70_alpha", "sky_up", "12.0", "0.7", G58_STEPS[0], &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let mask: Vec<bool> = alpha.pixels().map(|p| p[0] as f32 / full > 0.95).collect();
    let nn = mask.iter().filter(|b| **b).count();
    let base: Vec<f32> = G58_STEPS.iter().enumerate().map(|(i, st)| darkest5(&shot70(&format!("g70_base{i}"), "sky_up", "12.0", "0.7", st, &[]), &mask).0).collect();
    let base_on = darkest5(&shot70("g70_base_on", "sky_up", "12.0", "0.7", G58_STEPS[1], &[far_m]), &mask).0;
    let base_red = darkest5(&shot70("g70_base_red", "sky_up", "12.0", "0.7", G58_STEPS[1], &["clouds.look.air_scale_far_m=2000"]), &mask).0;
    let nfloor = spread(&base).max(1.0); // ponytail: one 8-bit level, the image's quantisation, when the patterns agree to the float
    let (d_on, d_red) = ((base_on - base[1]).abs(), (base_red - base[1]).abs());

    println!("G70 far band {n} px; luma high-pass std E {off:.3?} (floor = spread {floor:.3}), with air_scale_far_m 20000 {on:.3?}; reduction {gains:.3?} (budget > 3 x floor = {:.3}); red arm (1e9) std {red:.3}, reduction {red_gain:.3}", 3.0 * floor);
    println!("G70 near bases ({nn} opaque px) darkest 5% luma E {base:.2?} (floor = spread {nfloor:.3}), with 20000 {base_on:.2}, change {d_on:.3} (budget <= floor); red arm (2000) {base_red:.2}, change {d_red:.3}");
    let mut f = vec![];
    if n < 3000 { f.push(format!("far band too small: {n} px")); }
    if nn < 5000 { f.push(format!("too little opaque cloud to measure: {nn} px")); }
    if gains.iter().any(|g| *g <= 3.0 * floor) { f.push(format!("far std reduction {gains:.3?} is not beyond 3 x floor {:.3}", 3.0 * floor)); }
    if d_on > nfloor { f.push(format!("the near bases moved by {d_on:.3} > floor {nfloor:.3}")); }
    if red_gain > 3.0 * floor { f.push(format!("far red arm passes the budget: {red_gain:.3}; the gate cannot fail")); }
    if d_red <= nfloor { f.push(format!("near red arm stays within the floor: {d_red:.3} <= {nfloor:.3}; the near check cannot fail")); }
    finish("G70", f);
}

/// G71: the high layer's own light gain keeps the sheet from blowing out. Preset E of docs/plans/cloud_look_3.md without its high layer (`G70_E` minus the
/// `clouds.high.*` entries) against the same with the layer on, both modes (cirrus streaks, altocumulus cells), at sky_up 12 h and sky_west 17.6 h,
/// coverage 0.4, 960x540, `clouds.high.coverage` 0.5, `optical_depth` 0.8 as E has them, the layer's `gain` 0.1 (a host's pick; the default 1 puts the sheet's forward lobe over the sun at 8-bit white).
/// Metric: pixels with a channel >= 254 (clipped), outside the sun disc's window (the bounding box of the clipped pixels of a clear-sky frame, 30 px wider
/// each side). Floor: the spread (max - min) of that count over the layer-off frames of the three jitter patterns (`resolve.jitter_step`). Budget: at
/// each pattern the layer-on count is at most the layer-off count of the same pattern plus that floor: a thin sheet must not add clipped pixels beyond what
/// the pattern noise moves. Reason: the sheet is thin (optical depth 0.8) and lit by the sun's light, which before its own gain was scaled by the
/// cumulus's `light_gain` 8, so the sheet clipped to pure white.
/// Red arm: the mechanism absent, `clouds.high.gain` 8 (the old `light_gain` on the sheet), mode 0 and 1, pattern 2, at both poses: the count must exceed
/// the same budget.
fn shot71(label: &str, pose: &str, hour: &str, step: &str, cover: &str, sets: &[&str]) -> RgbImage {
    let (st, cv) = (format!("resolve.jitter_step={step}"), format!("clouds.coverage_override={cover}"));
    let mut a = vec!["--hour", hour, "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false",
        "--set", "rays.enabled=false", "--set", &st, "--set", &cv];
    for s in G70_E.iter().filter(|s| !s.starts_with("clouds.high.")).chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, pose, &a), pose)
}

#[test]
#[ignore = "manual gate"]
fn g71_high_gain_keeps_the_sheet_from_clipping() {
    const HIGH: [&str; 4] = ["clouds.high.enabled=true", "clouds.high.coverage=0.5", "clouds.high.optical_depth=0.8", "clouds.high.gain=0.1"];
    let with = |mode: &str, extra: &[&str]| -> Vec<String> { HIGH.iter().map(|s| s.to_string()).chain([format!("clouds.high.mode={mode}")]).chain(extra.iter().map(|s| s.to_string())).collect() };
    let mut f = vec![];
    for (pose, hour) in [("sky_up", "12.0"), ("sky_west", "17.6")] {
        let clear = shot71(&format!("g71_{pose}_clear"), pose, hour, G58_STEPS[0], "0.0", &[]);
        let disc = white(&clear);
        let (x0, x1) = (disc.iter().map(|p| p.0).min().unwrap_or(u32::MAX), disc.iter().map(|p| p.0).max().unwrap_or(0));
        let (y0, y1) = (disc.iter().map(|p| p.1).min().unwrap_or(u32::MAX), disc.iter().map(|p| p.1).max().unwrap_or(0));
        let count = |im: &RgbImage| im.enumerate_pixels().filter(|(x, y, p)| p.0.iter().any(|c| *c >= G62_SAT)
            && !(!disc.is_empty() && *x + 30 >= x0 && *x <= x1 + 30 && *y + 30 >= y0 && *y <= y1 + 30) && p.0.len() == 3).count();
        let off: Vec<usize> = G58_STEPS.iter().enumerate().map(|(i, st)| count(&shot71(&format!("g71_{pose}_off{i}"), pose, hour, st, "0.4", &[]))).collect();
        let floor = off.iter().max().unwrap() - off.iter().min().unwrap();
        for mode in ["0", "1"] {
            let sets = with(mode, &[]);
            let sets: Vec<&str> = sets.iter().map(|s| s.as_str()).collect();
            let on: Vec<usize> = G58_STEPS.iter().enumerate().map(|(i, st)| count(&shot71(&format!("g71_{pose}_m{mode}_{i}"), pose, hour, st, "0.4", &sets))).collect();
            let sets_red = with(mode, &["clouds.high.gain=8"]);
            let sets_red: Vec<&str> = sets_red.iter().map(|s| s.as_str()).collect();
            let red = count(&shot71(&format!("g71_{pose}_m{mode}_red"), pose, hour, G58_STEPS[2], "0.4", &sets_red));
            let budget = off[2] + floor;
            println!("G71 {pose} {hour} h mode {mode}: clipped px (sun window {x0}..{x1} x {y0}..{y1} excluded) off {off:?} (floor = spread {floor}), layer on {on:?}, budget on <= off + floor per pattern; red arm (gain 8, pattern 2) {red} vs budget {budget}");
            if (0..3).any(|i| on[i] > off[i] + floor) { f.push(format!("{pose} mode {mode}: the layer adds clipped pixels: on {on:?} vs off {off:?} + floor {floor}")); }
            if red <= budget { f.push(format!("{pose} mode {mode}: the red arm (gain 8) stays within the budget: {red} <= {budget}; the gate cannot fail")); }
        }
    }
    finish("G71", f);
}

/// G72: far shadows on the ridges. `--mountains`, pose mtn_west, 14 h, coverage 0.4, 1600x900, preset E mode 0 (`G70_E`) as it stood before
/// `air_scale_far_m` (that knob gives the far cloud its haze back and hides the artefacts; here it is off), storms, ground fog and rays off. The far
/// cookie (`shadow_far_m` 80000) is on in every arm but the off arm. The two sampling paths of the far shadow on a surface: `shadow_far_full_res` false
/// (the fog march subtracts a share of the scene colour per half-resolution texel; the red arm) and true (the composite takes the share off the
/// pixel's own colour from its own depth).
/// Metrics, per frame: (1) pure-black pixels (0, 0, 0); (2) orange pixels (r > 200, g < 150, b < 80); (3) ridge-line crushing: pixels within 2 px of a depth
/// discontinuity (a pixel whose 4-neighbour is terrain where it is sky or the reverse, or is more than 3 times as far or near; the depth from a march
/// against `terrain::mountains()` as G69) that the far shadow takes from more than 30 levels above the off arm's same pixel to under 16 (largest channel);
/// (4) stair-stepping: the mean absolute difference, over the far terrain band (8-60 km, 8 px from any silhouette), between the surface darkening (the off
/// frame's luma minus this frame's, plus 128; the air's shadow off, `sky.cloud_shafts` false, in all these frames) and the same darkening from a reference:
/// the red arm's path with the fog march at full resolution (`ground_fog.render_scale` 1), which has no half-resolution texel to step with.
/// Floors, from three `resolve.jitter_step` patterns (0.618034 / 0.7 / 0.382), never a repeat of one: for (1) and (2) the spread (max - min) of the off
/// arm's count; for (3) the largest count of band pixels that one off pattern takes from more than 30 levels above another to under 16; for (4) the largest
/// difference between the reference's darkening at one pattern and at another.
/// Budgets: (1), (2) on <= off + floor, at each pattern; (3) on <= floor (the off arm is the reference: it has 0); (4) the far shadow's difference from the
/// reference is smaller than the half-resolution path's by more than the floor, at each pattern. Reason: the far shadow may not add an artefact to a frame
/// that has none, nor step its edges where a full-resolution march would not.
/// Red arm: `shadow_far_full_res` false at the default render scale (the half-resolution path), pattern 1: it must fail (1) or (3), and its difference
/// from the reference in (4) must be beyond the floor (the stair-step is visible above the pattern noise). The orange count (2) is 0 in every arm of this
/// scene, so its budget cannot fail here.
fn shot72(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--mountains", "--hour", "14.0", "--size", "1600x900", "--timeout", "900", "--settle", "200", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false",
        "--set", "rays.enabled=false", "--set", "clouds.coverage_override=0.4", "--set", &st];
    for s in G70_E.iter().filter(|s| !s.starts_with("clouds.shadow_far_m")).chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, "mtn_west", &a), "mtn_west")
}

fn black72(im: &RgbImage) -> usize { im.pixels().filter(|p| p.0 == [0, 0, 0]).count() }

fn orange72(im: &RgbImage) -> usize { im.pixels().filter(|p| p[0] > 200 && p[1] < 150 && p[2] < 80).count() }

/// Pixels within `r` px of a depth discontinuity of `depth` (see G72).
fn ridge_band72(depth: &[Option<f32>], (w, h): (i32, i32), r: i32) -> Vec<bool> {
    // ponytail: a ridge in front of ground more than 3 times as far is a discontinuity; a silhouette against sky is the other kind.
    let jump = |a: Option<f32>, b: Option<f32>| match (a, b) { (Some(p), Some(q)) => p.max(q) > 3.0 * p.min(q), (None, None) => false, _ => true };
    let edge: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let d = depth[(y * w + x) as usize];
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(i, j)| { let (xx, yy) = (x + i, y + j); xx >= 0 && yy >= 0 && xx < w && yy < h && jump(d, depth[(yy * w + xx) as usize]) })
    }).collect();
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| (-r..=r).any(|j| (-r..=r).any(|i| { let (xx, yy) = (x + i, y + j); xx >= 0 && yy >= 0 && xx < w && yy < h && edge[(yy * w + xx) as usize] }))).collect()
}

/// Pixels of `band` that `on` takes from more than 30 levels above `off` (largest channel) to under 16: crushed to black, as a colour subtraction does
/// when it takes away more than the pixel holds. (16 is a sixteenth of full scale: a lit ridge is never that dark, and the far cookie keeps a fifth of the light.)
fn crushed72(on: &RgbImage, off: &RgbImage, band: &[bool]) -> usize {
    // ponytail: 30 levels is the drop that reads as a line and 16 the near-black it ends at (a sixteenth of full scale); a host's tolerance would be a knob.
    let top = |p: &image::Rgb<u8>| p.0.iter().copied().max().unwrap() as i32;
    on.pixels().zip(off.pixels()).zip(band).filter(|((p, q), b)| **b && top(q) - top(p) > 30 && top(p) < 16).count()
}

/// The darkening as a grey image: off luma minus this frame's luma, plus 128.
fn dark_img72(on: &RgbImage, off: &RgbImage) -> RgbImage {
    let mut im = RgbImage::new(on.width(), on.height());
    for (x, y, p) in im.enumerate_pixels_mut() {
        let v = (128.0 + luma(off.get_pixel(x, y)) - luma(on.get_pixel(x, y))).clamp(0.0, 255.0).round() as u8;
        *p = image::Rgb([v, v, v]);
    }
    im
}

#[test]
#[ignore = "manual gate"]
fn g72_far_shadows_leave_no_ridge_artefacts() {
    let (w, h) = (1600u32, 900u32);
    let dims = (w as i32, h as i32);
    let depth = terrain_depth(w, h);
    let ridge = ridge_band72(&depth, dims, 2);
    // The far shadow's own ground: 8-60 km (the fade starts at 8 km), 8 px from any silhouette (where cloud and terrain meet the pixel is a mix of both).
    let wide = ridge_band72(&depth, dims, 8);
    let far: Vec<bool> = band69(&depth, dims, 8000.0, 60000.0).iter().zip(&wide).map(|(a, b)| *a && !*b).collect();
    let (nr, nf) = (ridge.iter().filter(|b| **b).count(), far.iter().filter(|b| **b).count());
    let far_m = "clouds.shadow_far_m=80000";
    let full = [far_m, "clouds.shadow_far_full_res=true"];
    let old = [far_m];
    let refm = [far_m, "ground_fog.render_scale=1.0"];
    let off: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot72(&format!("g72_off{i}"), st, &[])).collect();
    let on: Vec<RgbImage> = G58_STEPS.iter().enumerate().map(|(i, st)| shot72(&format!("g72_on{i}"), st, &full)).collect();
    let red = shot72("g72_red", G58_STEPS[1], &old);
    // The stair-step arms take the air's shadow away (`sky.cloud_shafts` false) so the darkening is the surface term alone.
    let surf = |label: &str, i: usize, sets: &[&str]| shot72(&format!("g72_{label}{i}"), G58_STEPS[i], &[&["sky.cloud_shafts=false"][..], sets].concat());
    let s_off: Vec<RgbImage> = (0..3).map(|i| surf("soff", i, &[])).collect();
    let s_on_im: Vec<RgbImage> = (0..3).map(|i| surf("son", i, &full)).collect();
    let reference: Vec<RgbImage> = (0..3).map(|i| surf("sref", i, &refm)).collect();
    let s_old: Vec<RgbImage> = (0..3).map(|i| surf("sold", i, &old)).collect();

    let spread_u = |v: &[usize]| v.iter().max().unwrap() - v.iter().min().unwrap();
    let (b_off, o_off): (Vec<usize>, Vec<usize>) = (off.iter().map(black72).collect(), off.iter().map(orange72).collect());
    let (b_on, o_on): (Vec<usize>, Vec<usize>) = (on.iter().map(black72).collect(), on.iter().map(orange72).collect());
    let (b_floor, o_floor) = (spread_u(&b_off), spread_u(&o_off));
    let r_floor = (0..3).flat_map(|i| (0..3).filter(move |j| *j != i).map(move |j| (i, j))).map(|(i, j)| crushed72(&off[j], &off[i], &ridge)).max().unwrap();
    let r_on: Vec<usize> = (0..3).map(|i| crushed72(&on[i], &off[i], &ridge)).collect();
    // Stair-step: how far the surface darkening is from the reference's, over the far band (mean |difference| of the grey images).
    let dark: Vec<RgbImage> = (0..3).map(|i| dark_img72(&reference[i], &s_off[i])).collect();
    let err = |a: &RgbImage, o: &RgbImage, i: usize| mean_abs_diff(&dark_img72(a, o), &dark[i], &far);
    let s_floor = (0..3).flat_map(|i| (0..3).filter(move |j| *j != i).map(move |j| (i, j))).map(|(i, j)| mean_abs_diff(&dark[j], &dark[i], &far)).fold(0.0f32, f32::max);
    let s_on: Vec<f32> = (0..3).map(|i| err(&s_on_im[i], &s_off[i], i)).collect();
    let s_red: Vec<f32> = (0..3).map(|i| err(&s_old[i], &s_off[i], i)).collect();
    let (b_red, o_red, r_red) = (black72(&red), orange72(&red), crushed72(&red, &off[1], &ridge));

    println!("G72 ridge band {nr} px, far band {nf} px");
    println!("G72 black px off {b_off:?} (floor {b_floor}), far shadow {b_on:?}; red arm {b_red}");
    println!("G72 orange px off {o_off:?} (floor {o_floor}), far shadow {o_on:?}; red arm {o_red}");
    println!("G72 ridge crushed px (> 30 levels above off to < 16): off patterns vs each other floor {r_floor}, far shadow {r_on:?}; red arm {r_red}");
    println!("G72 stair-step: mean |darkening - full-res reference's| over the far band: floor (reference pattern vs pattern) {s_floor:.3}, far shadow {s_on:.3?}, red arm {s_red:.3?}");
    let mut f = vec![];
    if nr < 2000 || nf < 5000 { f.push(format!("bands too small: ridge {nr}, far {nf}")); }
    if (0..3).any(|i| b_on[i] > b_off[i] + b_floor) { f.push(format!("black px {b_on:?} beyond off {b_off:?} + floor {b_floor}")); }
    if (0..3).any(|i| o_on[i] > o_off[i] + o_floor) { f.push(format!("orange px {o_on:?} beyond off {o_off:?} + floor {o_floor}")); }
    if r_on.iter().any(|r| *r > r_floor) { f.push(format!("ridge crushed px {r_on:?} beyond floor {r_floor}")); }
    if (0..3).any(|i| s_on[i] + s_floor > s_red[i]) { f.push(format!("the darkening is not nearer the full-res reference than the half-resolution path's by the floor {s_floor:.3}: {s_on:.3?} vs {s_red:.3?}")); }
    if b_red <= b_off[1] + b_floor && r_red <= r_floor { f.push(format!("red arm (half-resolution sampling) passes both the black ({b_red}) and the ridge ({r_red}) budgets; the gate cannot fail")); }
    if s_red.iter().any(|e| *e <= s_floor) { f.push(format!("red arm stays within the pattern floor of the reference: {s_red:.3?} <= {s_floor:.3}; the stair-step check cannot fail")); }
    finish("G72", f);
}

/// G76: the cirrus (mode 0) of the high layer is not one direction everywhere. Pose sky_up 12 h, coverage 0.4 (storms, ground fog and rays off), preset F plus
/// the layer (`G76_F`, the list of docs/plans/cloud_look_4.md, coverage 0.5, optical depth 0.8, gain 0.1), 960x540. The layer's light is the frame with the layer on
/// minus the same frame with it off (the sky and the cumulus cancel), as luma minus its 15x15 box mean; the pixels are G67's blue gap (alpha probe under 1% over a 7x7
/// neighbourhood, ray above 30 deg, and no cumulus within 8 px), where that difference is the layer alone. Metric: the structure tensor's coherence over the pixels,
/// summed over the whole area (Sobel gradients; coherence = (l1 - l2) / (l1 + l2) = sqrt((Jxx - Jyy)^2 + 4 Jxy^2) / (Jxx + Jyy): 1 for one direction everywhere, 0 for none), with
/// each edge pixel's tensor divided by its trace first so that every edge counts the same whatever its brightness (a few bright strands near the sun's forward lobe
/// decide the plain sum; it is printed, not gated: with it the first version's value runs 0.80-0.98 over the offsets, a spread wider than its gap to the strands').
/// Arms: the strand generator (the default) and the first version's field (`clouds.high.legacy_field=true`, `tile_m` 30000, `stretch` 8, `streak_width` 0.5), each at
/// three offsets into the tile (`clouds.high.offset_m`: other samples of the same field; the drift is frozen in a shot). Floor: the larger of the two generators'
/// spread (max - min) of the metric over the three offsets. Budget: every strand-generator value is below the first version's lowest by more than that floor.
/// Reason: the review read the first version as one direction everywhere (0.87); another field instance moves the metric by the floor without changing what the field is.
/// Red arm: the first version's field as the candidate, at a fourth offset: it must fail the same budget (the mechanism absent: no angle field, no hooks, no fraying).
fn shot76(label: &str, step: &str, sets: &[&str]) -> RgbImage {
    let st = format!("resolve.jitter_step={step}");
    let mut a = vec!["--hour", "12.0", "--size", "960x540", "--timeout", "900", "--settle", "200", "--set", "clouds.coverage_override=0.4", "--set", &st];
    for s in G76_F.iter().chain(sets) { a.extend(["--set", *s]); }
    read(&shoot(label, "sky_up", &a), "sky_up")
}

const G76_F: &[&str] = &["clouds.light_gain=8", "clouds.ambient_scale=0.3", "clouds.look.ambient_occlusion=0.15", "clouds.shoulder=4", "clouds.shoulder_limit=8",
    "clouds.look.ms_fill=0.25", "clouds.look.ms_k=0.6", "clouds.look.edge_gain=1.5", "clouds.look.density_top=1.2", "clouds.look.base_erode=0.35",
    "clouds.look.ambient_cover=0.15", "clouds.look.phase_g_fwd=0.9", "clouds.look.phase_back_mix=0.2", "clouds.steps=144", "clouds.light_far_taps=8",
    "clouds.light_mean_erode=true", "clouds.look.ambient_density_cap=0.25", "clouds.opaque_alpha=0.99", "clouds.look.air_scale=0.1", "clouds.look.air_scale_far_m=12000",
    "clouds.noise.mips=true", "clouds.shadow_far_m=80000", "clouds.shadow_far_full_res=true", "clouds.formation.type_var=0.4", "clouds.far_lod.enabled=true",
    "clouds.high.enabled=true", "clouds.high.mode=0", "clouds.high.coverage=0.5", "clouds.high.optical_depth=0.8", "clouds.high.gain=0.1",
    "storms.enabled=false", "ground_fog.enabled=false", "rays.enabled=false"];

/// Structure-tensor coherence of the luma difference `on - off` minus its 15x15 box mean (the slow part, the sun's forward lobe and the slant path, is one
/// direction by itself and is not the layer's structure) over `mask`: (plain, normalised, edge pixels, mask pixels the layer changed). Plain sums the tensors
/// (a few bright strands near the sun decide it); normalised divides each pixel's tensor by its trace first, so every edge counts the same whatever its
/// brightness. Edge pixels: Sobel response at least 8 (an edge of 2 levels; under it the 8-bit rounding decides the angle).
fn coherence76(on: &RgbImage, off: &RgbImage, mask: &[bool]) -> (f32, f32, usize, usize) {
    let (w, h) = (on.width() as i32, on.height() as i32);
    let raw: Vec<f32> = on.pixels().zip(off.pixels()).map(|(p, q)| luma(p) - luma(q)).collect();
    let low = box_mean(&raw, w as usize, h as usize, 7);
    let d: Vec<f32> = raw.iter().zip(&low).map(|(a, b)| a - b).collect();
    let at = |x: i32, y: i32| d[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let (mut jxx, mut jyy, mut jxy, mut nxx, mut nyy, mut nxy, mut edge, mut lit) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0usize, 0usize);
    for y in 0..h { for x in 0..w {
        if !mask[(y * w + x) as usize] { continue; }
        if raw[(y * w + x) as usize] != 0.0 { lit += 1; }
        let gx = (at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x - 1, y) - at(x - 1, y + 1)) as f64;
        let gy = (at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1) - at(x - 1, y - 1) - 2.0 * at(x, y - 1) - at(x + 1, y - 1)) as f64;
        jxx += gx * gx; jyy += gy * gy; jxy += gx * gy;
        let t = gx * gx + gy * gy;
        if t >= 64.0 { edge += 1; nxx += gx * gx / t; nyy += gy * gy / t; nxy += gx * gy / t; }
    }}
    let coh = |a: f64, b: f64, c: f64| (((a - b).powi(2) + 4.0 * c * c).sqrt() / (a + b).max(1e-9)) as f32;
    (coh(jxx, jyy, jxy), coh(nxx, nyy, nxy), edge, lit)
}

#[test]
#[ignore = "manual gate"]
fn g76_cirrus_is_not_one_direction() {
    let alpha = shot76("g76_alpha", G58_STEPS[0], &["clouds.debug_view=4", "clouds.high.enabled=false"]);
    let (w, h, full) = (alpha.width() as i32, alpha.height() as i32, full_of(&alpha));
    let (pos, look) = (Vec3::new(0.0, 1.7, 30.0), Vec3::new(0.0, 1000.0, 330.0));
    let clear = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && (alpha.get_pixel(x as u32, y as u32)[0] as f32 / full) < 0.01;
    let mask: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let el = pose_ray(pos, look, 90.0, x as f32 + 0.5, y as f32 + 0.5, (w as f32, h as f32)).y.asin().to_degrees();
        el > 30.0 && (-3..=3).all(|j| (-3..=3).all(|i| clear(x + i, y + j)))
    }).collect();
    // The box mean and the Sobel kernel reach 8 px: the pixels used are those with no cumulus within 8 px, where the layer is the only change.
    let mask: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).zip(&mask).map(|((x, y), m)| *m && (-8..=8).all(|j| (-8..=8).all(|i| clear(x + i, y + j)))).collect();
    let n = mask.iter().filter(|b| **b).count();
    let off = shot76("g76_off", G58_STEPS[0], &["clouds.high.enabled=false"]);
    // ponytail: the offsets (m) are three arbitrary samples of the tile, 60 km and 30 km periods; the fourth is the red arm's.
    let offsets = ["[0,0]", "[21000,13000]", "[-17000,26000]"];
    let measure = |tag: &str, i: usize, extra: &[&str], offset: &str| -> (f32, usize) {
        let off_set = format!("clouds.high.offset_m={offset}");
        let mut sets = vec![off_set.as_str()];
        sets.extend(extra);
        let r = coherence76(&shot76(&format!("g76_{tag}{i}"), G58_STEPS[0], &sets), &off, &mask);
        println!("G76 {tag} offset {offset}: coherence of the normalised tensors {:.3} (plain sum {:.3}), {} edge pixels, {} layer pixels of {n}", r.1, r.0, r.2, r.3);
        (r.1, r.3)
    };
    let strands: Vec<(f32, usize)> = offsets.iter().enumerate().map(|(i, o)| measure("strands", i, &[], o)).collect();
    let first: Vec<(f32, usize)> = offsets.iter().enumerate().map(|(i, o)| measure("first", i, &["clouds.high.legacy_field=true", "clouds.high.tile_m=30000", "clouds.high.stretch=8", "clouds.high.streak_width=0.5"], o)).collect();
    let red = measure("red", 3, &["clouds.high.legacy_field=true", "clouds.high.tile_m=30000", "clouds.high.stretch=8", "clouds.high.streak_width=0.5"], "[-30000,5000]");
    let spread = |v: &[(f32, usize)]| v.iter().map(|r| r.0).fold(f32::MIN, f32::max) - v.iter().map(|r| r.0).fold(f32::MAX, f32::min);
    let floor = spread(&strands).max(spread(&first));
    let (s_max, f_min) = (strands.iter().map(|r| r.0).fold(f32::MIN, f32::max), first.iter().map(|r| r.0).fold(f32::MAX, f32::min));
    let budget = f_min - floor;
    println!("G76 strands {:.3?} (spread {:.3}); first version {:.3?} (spread {:.3}); floor {floor:.3}; budget: every strand value below {budget:.3} (first version's lowest {f_min:.3} minus the floor); red arm (first version, 4th offset) {:.3}", strands.iter().map(|r| r.0).collect::<Vec<_>>(), spread(&strands), first.iter().map(|r| r.0).collect::<Vec<_>>(), spread(&first), red.0);
    let mut f = vec![];
    if n < 20000 { f.push(format!("too few blue-gap pixels: {n}")); }
    for (tag, v) in [("strands", &strands), ("first", &first)] { if v.iter().any(|r| r.1 * 100 < n) { f.push(format!("{tag}: the layer changes under 1% of the gap pixels at some offset ({v:?}): too few for a tensor")); } }
    if s_max >= budget { f.push(format!("the strands' coherence {s_max:.3} is not below the first version's {f_min:.3} by the floor {floor:.3}")); }
    if red.0 < budget { f.push(format!("red arm (first version) meets the budget: {:.3} < {budget:.3}; the gate cannot fail", red.0)); }
    finish("G76", f);
}
