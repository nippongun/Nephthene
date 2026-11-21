//! Cloud look gates (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release --example sky &&
//! cargo test --release --test look -- --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is
//! a budget with a stated reason. Each knob is off by default, so each gate's red arm is the defaults.
//! G48: `clouds.look.ms_fill` (with `ms_k`) lights the bodies of opaque cloud: the diffuse fill reaches the middle of a cloud.
//! G49: `clouds.look.edge_gain` crisps the outline: fewer pixels sit in the soft ramp between 10% and 90% of the cloud's full level.
//! G50: `clouds.look.base_erode` carves billows, so the outline is rougher at the same area; `clouds.skip_empty` still changes no
//! pixel under that erosion (G47's check with the erosion on).
//! G53: `clouds.light_mean_erode` lets the sun reach an eroded cloud edge: edges near the sun are clearly brighter than edges away from it.
//! G54: `clouds.look.ambient_cover` darkens the sky light under thick cloud: opaque cloud gets darker and not bluer.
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

/// Pose sky_up, 12 h. Opaque cloud = alpha probe (`debug_view` 4) > 0.95 of `full_of`, from the red arm's frame (the knob changes light only).
/// (a) the median display luma over those pixels with the knob on is lower than off by more than the noise floor (the off arm shot twice:
/// the difference of its two medians); (b) the mean blue minus red over them is not higher on than off: bases go grey, not lavender.
/// Red arm: `ambient_cover=0` (today) is the off arm itself; its repeat differs by the noise floor only, which the budget must exceed.
/// Report only: p95 luma change of opaque cloud at sky_east 16 h (lit sides) and the `debug_view` 3 (sky ambient) medians.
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
    let (l_off, l_off2, l_on) = (lum(&off), lum(&off2), lum(&on));
    let floor = (l_off - l_off2).abs();
    let (br_off, br_on) = (b_r(&off), b_r(&on));
    println!("G54a opaque cloud median luma: ambient_cover 0.15 {l_on:.2}, red arm (0) {l_off:.2}, red arm repeated {l_off2:.2} (noise floor {floor:.3}), budget: on < off - floor");
    println!("G54b opaque cloud mean blue-red: on {br_on:.2}, off {br_off:.2}, budget: on <= off");

    // Report only.
    let (ea, e_off, e_on) = (shot54("g54_east_alpha", "sky_east", "16.0", &["clouds.debug_view=4"]), shot54("g54_east_off", "sky_east", "16.0", &[]), shot54("g54_east_on", "sky_east", "16.0", &[G54_COVER]));
    let fe = full_of(&ea);
    let lit: Vec<(u32, u32)> = ea.enumerate_pixels().filter(|(_, _, a)| a[0] as f32 / fe > 0.95).map(|(x, y, _)| (x, y)).collect();
    let p95 = |im: &RgbImage| { let mut v: Vec<f32> = lit.iter().map(|&(x, y)| luma(im.get_pixel(x, y))).collect(); v.sort_by(|a, b| a.total_cmp(b)); v.get(v.len() * 95 / 100).copied().unwrap_or(0.0) };
    println!("G54 report: sky_east 16 h opaque cloud ({} px) p95 luma on {:.2}, off {:.2}", lit.len(), p95(&e_on), p95(&e_off));
    let amb_off = shot54("g54_amb_off", pose, "12.0", &["clouds.debug_view=3"]);
    let amb_on = shot54("g54_amb_on", pose, "12.0", &["clouds.debug_view=3", G54_COVER]);
    println!("G54 report: debug_view 3 (sky ambient, /8) opaque-cloud median luma: on {:.2}, off {:.2}", lum(&amb_on), lum(&amb_off));

    let mut f = vec![];
    if l_on >= l_off - floor { f.push(format!("bases not darker: {l_on:.2} >= {:.2}", l_off - floor)); }
    if floor >= l_off - l_on { f.push(format!("noise floor {floor:.3} not under the change {:.2}: the gate cannot tell", l_off - l_on)); }
    if br_on > br_off { f.push(format!("bluer: blue-red {br_on:.2} > {br_off:.2}")); }
    finish("G54", f);
}
