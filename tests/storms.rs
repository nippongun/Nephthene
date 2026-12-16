//! Storm rain gates (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo test --release --test storms --
//! --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is a budget with a stated reason.
//! G25 reads the storm's rain at the camera (the `STORMHERE` line); G26 reads the rain shafts under a cell 8 km west (pixels);
//! G32 counts the saturated white strip on the horizon under distant storm cells (pixels); G86 measures how hard the shafts' sides are (pixels);
//! G90 the same under ordinary (field) cloud, no storm.
mod common;
use common::*;
use image::RgbImage;

/// A mature intensity-1 cell centred on the camera: born 12.5 h, mid-life at 14 h (storms.clock_scale 0.25).
const G25_CELL: &str = r#"storms.authored=[{"name":"over","kind":"cell","bearing_deg":0,"dist_m":0,"born_hour":12.5}]"#;

/// Looks up at `sky_up` at 14 h with the cell on the camera (`--timeout` 900 s: the llvmpipe shot runs past the 240 s default). Returns (precip, cover, sky) from the last `STORMHERE` line, and the log.
fn here(label: &str, extra: &[&str]) -> ((f32, f32, f32), String) {
    let mut args = vec!["--hour", "14.0", "--timeout", "900", "--set", G25_CELL, "--set", "storms.force=\"over\""];
    for s in extra { args.extend(["--set", *s]); }
    let (_, log) = shoot_log(label, "sky_up", &args);
    let line = log.lines().rev().find(|l| l.starts_with("STORMHERE precip ")).unwrap_or_else(|| panic!("{label}: no STORMHERE line\n{log}"));
    let t: Vec<&str> = line.split_whitespace().collect();
    let v = |i: usize| t[i].parse::<f32>().unwrap_or_else(|e| panic!("{label}: `{}`: {e}", t[i]));
    ((v(2), v(4), v(6)), log)
}

/// G25: the rain falls on the camera. A mature intensity-1 cell rains at full strength inside storms.fx.curtain_full (0.6) of its
/// core radius, and the camera is on its axis; the budget is precip >= 0.5, because half of full strength allows for the lifecycle
/// ramp. Red arm `storms.couple` false (storms that only draw clouds, no rain) must stay under the budget.
const G25_PRECIP: f32 = 0.5;

#[test]
#[ignore = "manual gate"]
fn g25_storm_rains_on_the_camera() {
    let ((precip, cover, sky), log) = here("g25_on", &[]);
    let ((red_precip, red_cover, red_sky), _) = here("g25_red", &["storms.couple=false"]);
    println!("G25 on: precip {precip:.2} cover {cover:.2} sky {sky:.2} (budget precip >= {G25_PRECIP})");
    println!("G25 red arm (storms.couple false): precip {red_precip:.2} cover {red_cover:.2} sky {red_sky:.2} (must be < {G25_PRECIP})");
    let mut f = vec![];
    if !log.contains("STORMS n=1") { f.push("no `STORMS n=1` in the log: the authored cell was not selected".to_string()); }
    if precip < G25_PRECIP { f.push(format!("precip {precip:.2} < {G25_PRECIP}: the storm does not rain on the camera")); }
    if red_precip >= G25_PRECIP { f.push(format!("red arm precip {red_precip:.2} >= {G25_PRECIP}: the storm rains without coupling")); }
    finish("G25", f);
}

/// G26 scene: the same cell 8 km west, looking west level from the ground (pose `storm_shaft`, horizon at row 270). The shafts fall
/// from the cloud base (clouds.bottom_m 1500 m) to the ground: at 8 km that spans 10.6 deg above the horizon, rows ~204..270 at
/// 75 deg fov, and the full-strength curtain (0.6 x the 6 km core) spans +-24 deg, columns ~322..638. The rectangle below is that
/// region with a margin (rows 215..262, columns 360..600, end exclusive). A curtain that changes under half of it by a visible
/// 4 levels is not a visible rain curtain, so the budget is 0.5. Red arm: `storms.couple` false (the reference itself); the
/// run-to-run noise (a second red-arm shot against the first) must stay under the same 0.5.
const G26_CELL: &str = r#"storms.authored=[{"name":"west","kind":"cell","bearing_deg":270,"dist_m":8000,"born_hour":12.5}]"#;
const G26_ROWS: std::ops::Range<u32> = 215..262;
const G26_COLS: std::ops::Range<u32> = 360..600;
const G26_LEVELS: f32 = 4.0;
const G26_SHARE: f32 = 0.5;

fn shaft(label: &str, couple: bool) -> RgbImage {
    let mut args = vec!["--hour", "14.0", "--timeout", "900", "--set", G26_CELL, "--set", "storms.force=\"west\""];
    if !couple { args.extend(["--set", "storms.couple=false"]); }
    let (dir, _) = shoot_log(label, "storm_shaft", &args);
    read(&dir, "storm_shaft")
}

/// Share of pixels in the G26 rectangle whose luma differs between `a` and `b` by more than G26_LEVELS.
fn shaft_share(a: &RgbImage, b: &RgbImage) -> f32 {
    let px: Vec<_> = G26_ROWS.clone().flat_map(|y| G26_COLS.clone().map(move |x| (x, y))).collect();
    let hit = px.iter().filter(|&&(x, y)| (luma(a.get_pixel(x, y)) - luma(b.get_pixel(x, y))).abs() > G26_LEVELS).count();
    hit as f32 / px.len() as f32
}

#[test]
#[ignore = "manual gate"]
fn g26_rain_shafts_under_a_storm() {
    let on = shaft("g26_on", true);
    let red = shaft("g26_red", false);
    let red2 = shaft("g26_red2", false);
    let (score, noise) = (shaft_share(&on, &red), shaft_share(&red2, &red));
    println!("G26 shaft share (rect rows 215..262, cols 360..600) changed by > 4 levels: on vs red {score:.4} (budget >= {G26_SHARE})");
    println!("G26 red arm run-to-run noise (red2 vs red): {noise:.4} (must be < {G26_SHARE})");
    let mut f = vec![];
    if score < G26_SHARE { f.push(format!("{score:.4} < {G26_SHARE}: the rain shafts do not change the curtain region")); }
    if noise >= G26_SHARE { f.push(format!("red arm noise {noise:.4} >= {G26_SHARE}: run-to-run noise passes the gate")); }
    finish("G26", f);
}

/// G86 scene: the G26 cell, pose `storm_west` (looking west 8.5 deg up, 960x540, horizon at row ~322), 14 h, 200 settle frames. The shaft region is
/// where the shafts change the picture: D = |luma(on) - luma(off)| > G26_LEVELS (4) with off = `clouds.shaft_scale=0`, rows 0..316 (the band above
/// the ground's edge). Metric: in every row, every run of shaft pixels at least 8 px wide that does not touch the frame has two sides; a side's step
/// is D three pixels inside the run minus D one pixel outside it (a rise over 4 px). The gate takes the mean step over all sides, in luma levels.
/// Budget 16 levels: a soft side changes by at most about one visible step (G26's 4 levels) per pixel, which over the 4 px is 16; a hard-edged
/// column (a disc extruded straight up, seen side-on) reaches most of its contrast against the sky or the base in one or two pixels. Red arm:
/// `shafts.legacy_cells=true` (the #43 columns that read as flat-topped boxes) must exceed the budget. The share of shaft columns whose top edge
/// lies on one row (+-1) for 24 or more consecutive columns (a flat cut) is printed, not gated (the cloud deck's own horizon also cuts flat).
const G86_ROWS: u32 = 316;
const G86_IN: u32 = 3;
const G86_BUDGET: f32 = 16.0;

fn g86_shot(label: &str, extra: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "14.0", "--settle", "200", "--timeout", "900", "--set", G26_CELL, "--set", "storms.force=\"west\""];
    for s in extra { args.extend(["--set", *s]); }
    let (dir, _) = shoot_log(label, "storm_west", &args);
    read(&dir, "storm_west")
}

/// (mean side step in levels, number of sides, shaft pixels, flat-top share) of `on` against the shafts-off shot.
fn g86_sides(on: &RgbImage, off: &RgbImage) -> (f32, usize, usize, f32) {
    let w = on.width();
    let d = |x: u32, y: u32| (luma(on.get_pixel(x, y)) - luma(off.get_pixel(x, y))).abs();
    let s = |x: u32, y: u32| d(x, y) > G26_LEVELS;
    let (mut sum, mut n, mut px) = (0.0f32, 0usize, 0usize);
    for y in 0..G86_ROWS {
        let mut x = 0;
        while x < w {
            if !s(x, y) { x += 1; continue; }
            let x0 = x;
            while x < w && s(x, y) { x += 1; }
            px += (x - x0) as usize;
            if x - x0 < 8 || x0 == 0 || x == w { continue; }
            sum += d(x0 + G86_IN, y) - d(x0 - 1, y) + d(x - 1 - G86_IN, y) - d(x, y);
            n += 2;
        }
    }
    let top: Vec<Option<u32>> = (0..w).map(|x| {
        let hit: Vec<u32> = (0..G86_ROWS).filter(|&y| s(x, y)).collect();
        if hit.len() >= 10 { Some(hit[0]) } else { None }
    }).collect();
    let (mut flat, mut x) = (0usize, 0usize);
    while x < top.len() {
        let Some(t0) = top[x] else { x += 1; continue };
        let (x0, mut lo, mut hi) = (x, t0, t0);
        while let Some(t) = top.get(x).copied().flatten() {
            if hi.max(t) - lo.min(t) > 2 { break; }
            (lo, hi) = (lo.min(t), hi.max(t));
            x += 1;
        }
        if x - x0 >= 24 { flat += x - x0; }
    }
    let cols = top.iter().filter(|t| t.is_some()).count();
    (if n > 0 { sum / n as f32 } else { 0.0 }, n, px, flat as f32 / cols.max(1) as f32)
}

#[test]
#[ignore = "manual gate"]
fn g86_storm_shafts_have_soft_sides() {
    let off = g86_shot("g86_off", &["clouds.shaft_scale=0"]);
    let (step, n, px, flat) = g86_sides(&g86_shot("g86_on", &[]), &off);
    let (red, rn, rpx, rflat) = g86_sides(&g86_shot("g86_red", &["shafts.legacy_cells=true"]), &off);
    println!("G86 mean side step (D 3 px in - 1 px out): on {step:.2} levels over {n} sides ({px} shaft px, flat-top share {flat:.3}), budget < {G86_BUDGET}");
    println!("G86 red arm (shafts.legacy_cells true): {red:.2} levels over {rn} sides ({rpx} shaft px, flat-top share {rflat:.3}), must be >= {G86_BUDGET}");
    let mut f = vec![];
    if n == 0 { f.push("no shaft sides: the storm draws no shafts".to_string()); }
    if step >= G86_BUDGET { f.push(format!("{step:.2} >= {G86_BUDGET}: the shafts have hard vertical sides (boxes)")); }
    if red < G86_BUDGET { f.push(format!("red arm {red:.2} < {G86_BUDGET}: the gate does not see the #43 boxes")); }
    finish("G86", f);
}

/// G90 scene: rain under ordinary (field) cloud, no storm: preset fair_cumulus, 15 h, storms left out, the built-in map's rain blob centred 13 km west of
/// the camera (`map.default_blob` [0.435, 0.5, 0.06] of the 200 km map: radius 12 km) at `default_precip` 3, so the precip is full (clamped) from 5 to 21 km
/// west, falls to 0 over the next 4 km and the camera stays dry; the cumulus there rain, seen from 5 to 15 km. Pose `storm_west` (G86's framing, so G86's
/// row band holds), 200 settle frames. Metric and region: G86's (`g86_sides`, off = `clouds.shaft_scale=0`). Budget 16 levels, G86's reason: a soft side
/// changes by at most about one visible step (4 levels) per pixel, 16 over the 4 px; an opaque sheet (`shafts.sigma`, 60 m e-folding) cut by the cloud
/// reaches its contrast in one or two pixels. Red arm: `shafts.legacy_field=true` (the old opaque field sheet, flat-topped hard-edged boxes under the
/// cloud; pixel-identical to main 50e99aa) must exceed the budget. The flat-top share is printed, not gated (G86's reason).
fn g90_shot(label: &str, extra: &[&str]) -> RgbImage {
    let mut args = vec!["--preset", "fair_cumulus", "--without", "storms", "--hour", "15.0", "--settle", "200", "--timeout", "900",
                        "--set", "map.default_precip=3", "--set", "map.default_blob=[0.435,0.5,0.06]"];
    for s in extra { args.extend(["--set", *s]); }
    let (dir, _) = shoot_log(label, "storm_west", &args);
    read(&dir, "storm_west")
}

#[test]
#[ignore = "manual gate"]
fn g90_field_rain_shafts_have_soft_sides() {
    let off = g90_shot("g90_off", &["clouds.shaft_scale=0"]);
    let (step, n, px, flat) = g86_sides(&g90_shot("g90_on", &[]), &off);
    let (red, rn, rpx, rflat) = g86_sides(&g90_shot("g90_red", &["shafts.legacy_field=true"]), &off);
    println!("G90 mean side step (D 3 px in - 1 px out): on {step:.2} levels over {n} sides ({px} shaft px, flat-top share {flat:.3}), budget < {G86_BUDGET}");
    println!("G90 red arm (shafts.legacy_field true): {red:.2} levels over {rn} sides ({rpx} shaft px, flat-top share {rflat:.3}), must be >= {G86_BUDGET}");
    let mut f = vec![];
    if n == 0 { f.push("no shaft sides: the field cloud draws no shafts".to_string()); }
    if step >= G86_BUDGET { f.push(format!("{step:.2} >= {G86_BUDGET}: the field shafts have hard vertical sides (boxes)")); }
    if red < G86_BUDGET { f.push(format!("red arm {red:.2} < {G86_BUDGET}: the gate does not see the opaque field boxes")); }
    finish("G90", f);
}

/// G32: no white strip on the horizon under distant storm cells. Scene: the default weather at 17.5 h (the storm in it sits at the
/// horizon), flat ground, pose `mtn_west` (camera 250 m up, looking east), 1600x900. Rows 480..545 are the horizon band. A storm
/// sample used to take its opacity from the shell step dt, negative on rays whose shell interval is empty: transmittance above 1,
/// a saturated strip. The budget is 520 saturated pixels, 0.5% of the band's 104000 pixels: the clear horizon at this exposure
/// does not saturate, and the strip measured ~14000. Red arm: `clouds.storm_step_opacity=false` (the old shell step) must exceed
/// the budget, or the scene has no storm at the horizon and the gate sees nothing.
const G32_ROWS: std::ops::Range<u32> = 480..545;
const G32_BUDGET: usize = 520;

fn g32_saturated(label: &str, extra: &[&str]) -> usize {
    let mut args = vec!["--hour", "17.5"];
    for s in extra { args.extend(["--set", *s]); }
    let (dir, _) = shoot_log(label, "mtn_west", &args);
    let im: RgbImage = read(&dir, "mtn_west");
    assert_eq!((im.width(), im.height()), (1600, 900), "{label}: G32 rows assume 1600x900");
    G32_ROWS.flat_map(|y| (0..im.width()).map(move |x| (x, y))).filter(|&(x, y)| luma(im.get_pixel(x, y)) >= 250.0).count()
}

#[test]
#[ignore = "manual gate"]
fn g32_no_strip_under_distant_storms() {
    let on = g32_saturated("g32_on", &[]);
    let red = g32_saturated("g32_red", &["clouds.storm_step_opacity=false"]);
    println!("G32 saturated px in rows 480..545: on {on}, red arm (storm_step_opacity false) {red}, budget < {G32_BUDGET}");
    let mut f = vec![];
    if on >= G32_BUDGET { f.push(format!("{on} saturated px >= {G32_BUDGET}: a white strip on the horizon")); }
    if red < G32_BUDGET { f.push(format!("red arm {red} < {G32_BUDGET}: the gate does not see the strip (no storm at the horizon?)")); }
    finish("G32", f);
}
