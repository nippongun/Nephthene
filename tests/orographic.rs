//! Orographic cloud gates G31 (the `--terrain` test valley), G91 and G92 (the `--mountains` range); headless, the `sky` example in
//! `--shot` mode. Manual, #[ignore]:
//! `cargo test --release --test orographic -- --ignored --nocapture --test-threads=1`. Metrics print before asserting.
//! Every threshold is a budget with a stated reason, not a fit to a measurement. See docs/orographic.md.
mod common;
use common::*;
use image::RgbImage;

/// Mean |luma| difference of two frames.
fn mean_diff(a: &RgbImage, b: &RgbImage) -> f32 {
    a.pixels().zip(b.pixels()).map(|(p, q)| (luma(p) - luma(q)).abs()).sum::<f32>() / (a.width() * a.height()) as f32
}
/// Share of pixels whose luma differs by at least `levels`.
fn changed(a: &RgbImage, b: &RgbImage, levels: f32) -> f32 {
    a.pixels().zip(b.pixels()).filter(|(p, q)| (luma(p) - luma(q)).abs() >= levels).count() as f32 / (a.width() * a.height()) as f32
}

/// As G22: two renders of the same scene may differ by the renderer's run-to-run noise (measured each run) plus half a level for the driver.
const SAME_ALLOW: f32 = 0.5;
/// A pixel counts as changed cloud at 20 levels (8 % of the range): clearly visible, well above the renderer's noise.
const CLOUD_LEVELS: f32 = 20.0;
/// A visible cap: at least 1 % of the frame (about 1300 px at 480x270, a cloud a few degrees across) changes.
const CAP_AREA: f32 = 0.01;
/// The view toward the ridge must change at least this many times as much as the downwind view: the tile's cloud source is on the
/// ascent (cover about 0.7 over the windward slope) and only a faint lee wave (cover about 0.1) lies downwind (docs/orographic.md),
/// so a cap drawn on the wrong side (a flipped axis) fails.
const SIDE_RATIO: f32 = 1.5;

/// G31: the cloud shader reads the orographic tile. Poses oro_west and oro_east stand 4.4 km on the lee side of the test valley's
/// north-south ridge (x 2600 m), between its cap and its lee wave (about 2 pi U / N_m = 12.6 km downwind), and look west at the
/// ridge and east away from it. 10 h with the default air: about 5 K above its dew point, so the lifting condensation level (125 m
/// per K) is under the ridge's crest and above the valley's hills, and only the ridge raises cloud. A clear map (coverage 0.1) and a
/// 10 m/s westerly without gusts; storms, ground fog and rain off so only the clouds change. With `orographic.enabled`, at least
/// CAP_AREA of the west view must change by CLOUD_LEVELS against the red arm, and at least SIDE_RATIO x the share of the east view.
/// Red arm: `orographic.gain` 0 (the tile holds nothing): both views must render like orographic off, within run-to-run noise +
/// SAME_ALLOW (mean |luma| difference).
#[test]
#[ignore = "manual gate"]
fn g31_cap_cloud_over_the_ridge() {
    let base = ["--terrain", "--hour", "10", "--set", "map.default_coverage=0.1", "--set", "map.default_coverage_swing=0.0", "--set", "wind.from_deg=270",
        "--set", "wind.speed_mps=10", "--set", "wind.gust=0", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rain.enabled=false"];
    let run = |label: &str, pose: &str, sets: &[&str]| {
        let mut args = base.to_vec();
        for s in sets { args.extend(["--set", s]); }
        let (dir, log) = shoot_log(label, pose, &args);
        (read(&dir, pose), log)
    };
    let on = ["orographic.enabled=true"];
    let red = ["orographic.enabled=true", "orographic.gain=0"];
    let (west_on, log) = run("g31_west_on", "oro_west", &on);
    let (west_red, _) = run("g31_west_red", "oro_west", &red);
    let (west_off, _) = run("g31_west_off", "oro_west", &[]);
    let (west_off2, _) = run("g31_west_off2", "oro_west", &[]);
    let (east_on, _) = run("g31_east_on", "oro_east", &on);
    let (east_red, _) = run("g31_east_red", "oro_east", &red);
    let (east_off, _) = run("g31_east_off", "oro_east", &[]);
    let noise = mean_diff(&west_off, &west_off2);
    let (west, east) = (changed(&west_on, &west_red, CLOUD_LEVELS), changed(&east_on, &east_red, CLOUD_LEVELS));
    let red_off = mean_diff(&west_red, &west_off).max(mean_diff(&east_red, &east_off));
    let budget = noise + SAME_ALLOW;
    println!("{}", log.lines().find(|l| l.starts_with("OROGRAPHIC")).unwrap_or("no OROGRAPHIC line"));
    println!("G31: share changed by {CLOUD_LEVELS}+ levels toward the ridge (west) {:.2} % (min {:.0} %), downwind (east) {:.2} % (west >= {SIDE_RATIO}x east); run-to-run noise {noise:.3}; red arm (gain 0) vs off {red_off:.3} (budget {budget:.3})", 100.0 * west, 100.0 * CAP_AREA, 100.0 * east);
    let mut f = vec![];
    if west < CAP_AREA { f.push(format!("west share {west:.4} < {CAP_AREA}: no visible cap cloud")); }
    if west < SIDE_RATIO * east { f.push(format!("west {west:.4} < {SIDE_RATIO} x east {east:.4}: the cloud is on the wrong side")); }
    if red_off > budget { f.push(format!("red arm vs off {red_off:.3} > {budget:.3}: gain 0 still changes the sky")); }
    finish("G31", f);
}

/// The probe's grey (written linear, sRGB-encoded by the shot target with `--no-tonemap`) back to linear 0..1.
fn probe(p: &Px) -> f32 {
    let c = p[0] as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The scene of G91 and G92: `--mountains` (a north-south range, crest near x 0, peaks to about 2.9 km) under a 12 m/s westerly (from
/// 260 deg) and the orographic tile, with the afternoon air (31 C, dew 20 C: lifting condensation level about 1.3 km over the west
/// plain, so the range raises a cap), a nearly clear map (coverage 0.05) and the fair_cumulus look; pose `oro_down` stands 5 km over the
/// crest looking straight down (480x270, west on the left), so the tile is centred on the range. `--no-tonemap`, so a probe reaches the
/// PNG as written. Storms, ground fog, rain and rays off so only the clouds draw.
fn down(label: &str, view: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--mountains", "--preset", "fair_cumulus", "--hour", "15", "--no-tonemap", "--set", "orographic.enabled=true", "--set", "orographic.gain=1.6",
        "--set", "map.default_coverage=0.05", "--set", "map.default_coverage_swing=0.03", "--set", "wind.from_deg=260", "--set", "wind.speed_mps=12", "--set", "wind.gust=0",
        "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rain.enabled=false", "--set", "rays.enabled=false", "--set", view];
    for s in sets { args.extend(["--set", s]); }
    still(label, "oro_down", &args)
}

/// G91 windward (west) and lee (east) bands: the outer 3/8 of the frame on each side; the middle quarter holds the crest, which wanders
/// 1.5 km east and west along the range.
fn band_mean(im: &RgbImage, x: std::ops::Range<u32>) -> f32 {
    let n = (x.end - x.start) * im.height();
    x.flat_map(|x| (0..im.height()).map(move |y| (x, y))).map(|(x, y)| probe(im.get_pixel(x, y))).sum::<f32>() / n as f32
}
/// A foehn gap is clear air: the lee's mean cloud opacity at most a tenth of the windward's, a few scattered clouds and no deck beside
/// the cap.
const LEE_RATIO: f32 = 0.1;
/// The windward cap stays: at least half the windward band is opaque (the tile's cover there is about 1 on the ascent).
const WINDWARD_MIN: f32 = 0.5;

/// G91: the lee clears and the windward cap stays. Alpha probe 8 (cloud alpha over the terrain too, 0 on bare ground) of the scene above,
/// with the terrain-aware clouds on: `clouds.terrain_lift` 1, `clouds.terrain_skirt_m` 200, `orographic.lee_dry` 1. Budgets: lee mean
/// alpha <= LEE_RATIO x windward, windward >= WINDWARD_MIN. Red arm: `orographic.lee_dry` 0 (lift and skirt kept): the lee keeps the
/// cloud the tile's fallout drift and the map put there, and must exceed LEE_RATIO.
#[test]
#[ignore = "manual gate"]
fn g91_the_lee_clears_and_the_windward_cap_stays() {
    let on = ["clouds.terrain_lift=1", "clouds.terrain_skirt_m=200", "orographic.lee_dry=1"];
    let red = ["clouds.terrain_lift=1", "clouds.terrain_skirt_m=200", "orographic.lee_dry=0"];
    let sides = |im: &RgbImage| { let w = im.width(); (band_mean(im, 0..3 * w / 8), band_mean(im, 5 * w / 8..w)) };
    let (wo, lo) = sides(&down("g91_on", "clouds.debug_view=8", &on));
    let (wr, lr) = sides(&down("g91_red", "clouds.debug_view=8", &red));
    let (wf, lf) = sides(&down("g91_off", "clouds.debug_view=8", &[]));
    println!("G91 alpha windward / lee: on {wo:.3} / {lo:.3} (ratio {:.3}), red arm (lee_dry 0) {wr:.3} / {lr:.3} (ratio {:.3}), all off {wf:.3} / {lf:.3} (ratio {:.3}); budget ratio <= {LEE_RATIO}, windward >= {WINDWARD_MIN}",
        lo / wo.max(1e-6), lr / wr.max(1e-6), lf / wf.max(1e-6));
    let mut f = vec![];
    if lo > LEE_RATIO * wo { f.push(format!("lee {lo:.3} > {LEE_RATIO} x windward {wo:.3}: no foehn gap")); }
    if wo < WINDWARD_MIN { f.push(format!("windward {wo:.3} < {WINDWARD_MIN}: the cap is gone")); }
    if lr <= LEE_RATIO * wr { f.push(format!("red arm lee {lr:.3} <= {LEE_RATIO} x windward {wr:.3}: the gate does not see the lee cloud")); }
    finish("G91", f);
}

/// A contact is a cloud body where the ray enters the rock: the last sample's density at least 5 % of full (a hard rim; the skirt's own
/// last step, about 50 m of a 200 m skirt here, stays near or under it).
const CONTACT_LO: f32 = 0.05;
/// At most 0.1 % of the frame (about 130 px at 480x270: a few rim pixels, no band along the slope) may show a contact.
const CONTACT_SHARE: f32 = 0.001;

/// G92: cloud meeting a slope touches it instead of being cut. Probe 7 (terrain contact: the shell density of the last march sample
/// before the ray enters the ground) of the scene above, looking down through the cap onto the windward slopes. Two arms, each must
/// keep the share of pixels with a contact over CONTACT_LO under CONTACT_SHARE: the skirt alone (`clouds.terrain_skirt_m` 200) and the
/// lift alone (`clouds.terrain_lift` 1, the profile restarts on the ground and its base ramp fades it). Red arm: both off (the flat
/// layer, cut by the rock) must exceed CONTACT_SHARE.
#[test]
#[ignore = "manual gate"]
fn g92_cloud_touches_the_slope() {
    let share = |im: &RgbImage| im.pixels().filter(|p| probe(p) > CONTACT_LO).count() as f32 / (im.width() * im.height()) as f32;
    let skirt = share(&down("g92_skirt", "clouds.debug_view=7", &["clouds.terrain_skirt_m=200"]));
    let lift = share(&down("g92_lift", "clouds.debug_view=7", &["clouds.terrain_lift=1"]));
    let red = share(&down("g92_red", "clouds.debug_view=7", &[]));
    println!("G92 share of the frame with a contact over {CONTACT_LO}: skirt {:.3} %, lift {:.3} %, red arm (both off) {:.3} %; budget <= {:.1} %",
        100.0 * skirt, 100.0 * lift, 100.0 * red, 100.0 * CONTACT_SHARE);
    let mut f = vec![];
    if skirt > CONTACT_SHARE { f.push(format!("skirt {skirt:.4} > {CONTACT_SHARE}: the rock cuts the cloud")); }
    if lift > CONTACT_SHARE { f.push(format!("lift {lift:.4} > {CONTACT_SHARE}: the rock cuts the cloud")); }
    if red <= CONTACT_SHARE { f.push(format!("red arm {red:.4} <= {CONTACT_SHARE}: the gate does not see the cut")); }
    finish("G92", f);
}
