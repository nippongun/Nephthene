//! Reference-look cloud gates (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release --example sky &&
//! cargo test --release --test look_ref -- --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is
//! a budget with a stated reason. Each knob is off by default, so each gate's red arm is the defaults.
//! Every arm lights the sun (`light_gain` 4, `ambient_scale` 0.6, shoulder 2 / 4): at the defaults ambient is most of the light
//! (docs/research/clouds_quality.md, finding 1), and the knobs below shape sunlight.
//! G77: `clouds.look.light_detail_samples` puts fine structure in the sun's light: the high-pass energy of the direct-light probe inside opaque cloud rises.
//! G78: `clouds.look.base_erode` with a wide `billow_tile_m` carves large billows: rougher outline, the clouds stay, `clouds.skip_empty` still changes no pixel.
//! G80: `sky.ground_albedo` reaches the clouds' ground bounce: a warm ground warms the shaded undersides.
//! G82: `clouds.look.ground_cone_k` (with `sky_cone_m`) makes the ambient read the cloud around each sample: the ambient probe varies more over opaque cloud.
mod common;
use common::*;
use image::RgbImage;

/// Sets shared by every arm: sunlight visible.
const SUN: &[&str] = &["clouds.light_gain=4", "clouds.ambient_scale=0.6", "clouds.shoulder=2", "clouds.shoulder_limit=4"];

/// Hour 16, coverage 0.5, no storms or ground fog, the sunlit sets, plus `sets`.
fn shot(label: &str, pose: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "16.0", "--size", "960x540", "--timeout", "900", "--set", "clouds.coverage_override=0.5", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false"];
    for s in SUN.iter().chain(sets) { args.extend(["--set", *s]); }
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

/// Mean |pixel - mean of its 5x5 neighbourhood| of the luma of `im`, over the pixels where `mask` is true; the 2 px border is skipped.
fn high_pass(im: &RgbImage, mask: impl Fn(u32, u32) -> bool) -> f32 {
    let (w, h) = (im.width(), im.height());
    let mut v = vec![];
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            if !mask(x, y) { continue; }
            let around: Vec<f32> = (y - 2..=y + 2).flat_map(|j| (x - 2..=x + 2).map(move |i| (i, j))).map(|(i, j)| luma(im.get_pixel(i, j))).collect();
            v.push((luma(im.get_pixel(x, y)) - mean(&around)).abs());
        }
    }
    mean(&v)
}

/// High-pass energy of the direct-light probe on arm >= 1.3 x red. Reason: bumps shading bumps add sun-light structure at 25-100 m;
/// 30% more fine-scale energy in the sun's light is the least that reads as relief.
const G77_DETAIL: f32 = 1.3;

/// Pose `sky_up`. Opaque mask = the red arm's alpha probe (`debug_view` 4) within 2% of its full (as G48), the same pixels in both
/// arms. Direct-light probe (`debug_view` 2) with `light_detail_samples` 2 against 0 (the defaults, the red arm).
/// Red arm: `light_detail_samples` 0, the reference itself (ratio 1, under the budget by construction): it must have opaque cloud to measure.
#[test]
#[ignore = "manual gate"]
fn g77_light_detail_samples_add_sun_structure() {
    let alpha = shot("g77_alpha", "sky_up", &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let opaque = |x: u32, y: u32| (alpha.get_pixel(x, y)[0] as f32 - full).abs() <= 0.02 * full;
    let n = (0..alpha.height()).flat_map(|y| (0..alpha.width()).map(move |x| (x, y))).filter(|&(x, y)| opaque(x, y)).count();
    let red = high_pass(&shot("g77_red", "sky_up", &["clouds.debug_view=2", "clouds.look.light_detail_samples=0"]), opaque);
    let on = high_pass(&shot("g77_on", "sky_up", &["clouds.debug_view=2", "clouds.look.light_detail_samples=2"]), opaque);
    println!("G77 mean |high-pass| of direct-light luma over {n} opaque pixels: light_detail_samples 2 {on:.3}, red arm (0) {red:.3}, budget >= {G77_DETAIL} x red = {:.3}", G77_DETAIL * red);
    let mut f = vec![];
    if n == 0 || red <= 0.0 { f.push("no opaque cloud structure in the red arm".into()); }
    if on < G77_DETAIL * red { f.push(format!("no more sun structure: {on:.3} < {:.3}", G77_DETAIL * red)); }
    finish("G77", f);
}

/// Outline roughness on arm >= 1.2 x red. Reason: billows carved at 250-1400 m add outline length at the same area; a fifth more is
/// the least the eye reads as lumpier (G50's reason).
const G78_ROUGH: f32 = 1.2;

/// Covered area on arm >= 0.5 x red. Reason: the erosion carves billows into the clouds; it must not dissolve them, and losing half
/// the covered area is already a different sky.
const G78_AREA: f32 = 0.5;

/// `skip_empty` on against off with the erosion on must differ by at most one level: the same bound as G47 (tests/skip_empty.rs),
/// since the early return's bound must hold under the new erosion too.
const G78_LEVELS: u8 = 1;

/// Mask pixels (alpha >= half of `full`) and the outline roughness P^2 / A, P = mask pixels with a 4-neighbour outside the mask
/// (the frame's edge counts as outside). P^2 / A is scale-free, so a carved outline at the same area reads higher.
fn area_roughness(alpha: &RgbImage, full: f32) -> (f32, f32) {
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
    (a as f32, (p * p / a.max(1.0)) as f32)
}

/// Pose `sky_up`. Alpha probes (`debug_view` 4): `base_erode` 0.6 with `billow_tile_m` 2500 against `base_erode` 0 (the red arm), each
/// with its own full and mask. Then, normal look with the erosion on: `skip_empty` on against off within one level, and the red arm
/// (`clouds.steps` 71, with the erosion) against on must differ by more than one level, or the comparison cannot see a real change.
/// Red arm of the roughness and area budgets: `base_erode` 0, the reference (ratios 1: under the roughness budget by construction).
#[test]
#[ignore = "manual gate"]
fn g78_base_erode_billows_roughen_keep_clouds_and_skip_empty_holds() {
    let erode = ["clouds.look.base_erode=0.6", "clouds.look.billow_tile_m=2500"];
    let red_alpha = shot("g78_alpha_red", "sky_up", &["clouds.debug_view=4", "clouds.look.base_erode=0"]);
    let on_alpha = shot("g78_alpha_on", "sky_up", &["clouds.debug_view=4", erode[0], erode[1]]);
    let ((a_on, r_on), (a_red, r_red)) = (area_roughness(&on_alpha, full_of(&on_alpha)), area_roughness(&red_alpha, full_of(&red_alpha)));
    println!("G78 outline roughness P^2/A of alpha >= 0.5 full: base_erode 0.6 {r_on:.2}, red arm (0) {r_red:.2}, budget >= {G78_ROUGH} x red = {:.2}", G78_ROUGH * r_red);
    println!("G78 covered area (pixels): base_erode 0.6 {a_on}, red arm (0) {a_red}, budget >= {G78_AREA} x red = {:.0}", G78_AREA * a_red);
    let mut f = vec![];
    if a_red <= 0.0 { f.push("no cloud in the red arm".into()); }
    if r_on < G78_ROUGH * r_red { f.push(format!("outlines not rougher: {r_on:.2} < {:.2}", G78_ROUGH * r_red)); }
    if a_on < G78_AREA * a_red { f.push(format!("erosion dissolved the clouds: area {a_on} < {:.0}", G78_AREA * a_red)); }

    let on = shot("g78_skip_on", "sky_up", &erode);
    let off = shot("g78_skip_off", "sky_up", &[erode[0], erode[1], "clouds.skip_empty=false"]);
    let red = shot("g78_steps_red", "sky_up", &[erode[0], erode[1], "clouds.steps=71"]);
    let (d, r) = (max_diff(&on, &off), max_diff(&on, &red));
    println!("G78 skip_empty under the erosion: largest difference on vs off {d} levels (budget <= {G78_LEVELS}); red arm (steps 71) {r}");
    if d > G78_LEVELS { f.push(format!("skip_empty changed the eroded picture by {d} levels")); }
    if r <= G78_LEVELS { f.push(format!("red arm {r} <= {G78_LEVELS}: the comparison cannot see a small change")); }
    finish("G78", f);
}

/// Shift of (red - blue) in 8-bit levels of the darkest fifth of the opaque cloud, warm ground against the default grey. Budget >= 4 levels.
/// Reason: seen from below (sky_up) the shaded bases take much of their light from the ground bounce; a ground with red / blue = 2.25
/// must tint them, and 4 levels of red over blue is about the least that reads as a warm shadow rather than rounding (two 8-bit renders).
const G80_WARM: f32 = 4.0;

/// Pose `sky_up`. Mask: the default arm's alpha probe within 2% of full; of those pixels, the darkest fifth by luma of each arm's own
/// final image. On: `sky.ground_albedo=[0.45,0.3,0.2]`; red arm: the default (0.3 grey), whose shift against itself is 0, under the budget.
#[test]
#[ignore = "manual gate"]
fn g80_ground_albedo_warms_cloud_undersides() {
    let alpha = shot("g80_alpha", "sky_up", &["clouds.debug_view=4"]);
    let full = full_of(&alpha);
    let base_rb = |im: &RgbImage| {
        let mut px: Vec<(f32, f32)> = im.pixels().zip(alpha.pixels()).filter(|(_, a)| (a[0] as f32 - full).abs() <= 0.02 * full)
            .map(|(p, _)| (luma(p), p[0] as f32 - p[2] as f32)).collect();
        px.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(px.len() >= 5, "G80: no opaque cloud to measure ({} px)", px.len());
        mean(&px[..px.len() / 5].iter().map(|x| x.1).collect::<Vec<_>>())
    };
    let red = base_rb(&shot("g80_red", "sky_up", &[]));
    let on = base_rb(&shot("g80_on", "sky_up", &["sky.ground_albedo=[0.45,0.3,0.2]"]));
    println!("G80 red-blue of the darkest fifth of opaque cloud: warm ground {on:.2}, red arm (grey 0.3) {red:.2}, shift {:.2} (budget >= {G80_WARM}); red arm shift 0.00", on - red);
    let mut f = vec![];
    if on - red < G80_WARM { f.push(format!("undersides not warmed: shift {:.2} < {G80_WARM}", on - red)); }
    finish("G80", f);
}

/// Spread (std) of the ambient probe over opaque cloud, on arm >= 1.3 x red. Reason: the cones read the real cloud around each sample, so
/// the ambient light varies between open and covered parts; 30% more spread is the least that reads as modelled undersides. A first
/// version gated the sky cone alone on sky_up and measured nothing (1.01): seen from outside, a cloud's visible surface has open sky
/// above it (the sky cone moves the ambient by about 1 level, docs/bugs.md); the lower cone carries the effect, so it is the one gated.
const G82_CONE: f32 = 1.3;

/// Fraction of the frame height, from the bottom, left out of the G82 mask (ground).
const GROUND_FRAC: f32 = 0.45;

/// Pose `sky_east` hour 16 (cloud sides and bases toward the horizon). Mask = the alpha probe within 2% of its full, minus the ground.
/// Ambient probe (`debug_view` 3), both arms `sky_cone_m` 1500; on adds `ground_cone_k` 2. Red arm: `ground_cone_k` 0 (ratio 1).
#[test]
#[ignore = "manual gate"]
fn g82_cones_vary_the_ambient() {
    let cone = "clouds.look.sky_cone_m=1500";
    let alpha = shot("g82_alpha", "sky_east", &["clouds.debug_view=4", cone]);
    let full = full_of(&alpha);
    let sky_h = ((1.0 - GROUND_FRAC) * alpha.height() as f32) as u32;
    let mask = |x: u32, y: u32| y < sky_h && (alpha.get_pixel(x, y)[0] as f32 - full).abs() <= 0.02 * full;
    let spread = |im: &RgbImage| {
        let v: Vec<f32> = (0..sky_h).flat_map(|y| (0..im.width()).map(move |x| (x, y))).filter(|&(x, y)| mask(x, y)).map(|(x, y)| luma(im.get_pixel(x, y))).collect();
        let m = mean(&v);
        (mean(&v.iter().map(|x| (x - m) * (x - m)).collect::<Vec<_>>()).sqrt(), v.len())
    };
    let (red, n) = spread(&shot("g82_red", "sky_east", &["clouds.debug_view=3", cone, "clouds.look.ground_cone_k=0"]));
    let (on, _) = spread(&shot("g82_on", "sky_east", &["clouds.debug_view=3", cone, "clouds.look.ground_cone_k=2"]));
    println!("G82 spread (std) of ambient luma over {n} opaque sky pixels: ground_cone_k 2 {on:.3}, red arm (0) {red:.3}, budget >= {G82_CONE} x red = {:.3}", G82_CONE * red);
    let mut f = vec![];
    if n == 0 || red <= 0.0 { f.push("no opaque cloud in the red arm".into()); }
    if on < G82_CONE * red { f.push(format!("the cones add no ambient variation: {on:.3} < {:.3}", G82_CONE * red)); }
    finish("G82", f);
}

