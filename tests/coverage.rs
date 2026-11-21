//! Cloud coverage gates G51 and G52 (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo test --release --test
//! coverage -- --ignored --nocapture --test-threads=1`. Metrics print before asserting.
//! G51: a coverage c puts cloud over about c of the sky seen from straight below. That vertical cloud fraction is what a coverage
//! means; a low view toward the horizon sees more, because it also looks at the clouds' sides.
//! Scene: pose `zenith` (straight up, 20 deg across), the layer raised by 80 km so that the narrow cone spans about 30 km of it with
//! every ray within 14 deg of vertical. The raised layer is the same cloud field: altitude enters it only through the tiling noise
//! lookup and the height fraction inside the layer. No storms, ground fog or god rays; probe `clouds.debug_view` 4 writes the opacity.
//! Measure: the mean opacity over the frame. A mean needs no cut between cloud and clear, and the half-res march, the 4x4 update and
//! the resolve only spread opacity, they do not change its mean.
//! Green arm: `clouds.column_cover=true` (off by default). Red arm: `clouds.column_cover=false` thresholds every voxel of the 3D base shape on its own (the old rule): a column through the
//! layer crosses several unrelated noise cells, so about twice the asked share of columns holds cloud.
//! G52: the cover cycle (`map.cover_cycle`) moves the map's coverage with the clock: the same probe over a uniform map, at three hours
//! of a table that asks for three swept coverages, reads each hour's own. Red arm: `map.cover_cycle.enabled=false` (the map as it is
//! at every hour). Both arms set `clouds.column_cover=true`, the rule the sweep is read against. A coverage override is taken as given, cycle or not.
mod common;
use common::*;

/// The grey level the example shows for a probe value: Bevy's ACES-fitted tonemap (for a grey input the one rational curve of
/// bevy_core_pipeline `RRTAndODTFit`), then the sRGB curve. Not a look value: the constants are Bevy's.
fn shown(opacity: f32) -> f32 {
    let v = opacity;
    let f = ((v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.4329510) + 0.238081)).clamp(0.0, 1.0);
    255.0 * if f <= 0.0031308 { 12.92 * f } else { 1.055 * f.powf(1.0 / 2.4) - 0.055 }
}

/// Grey level -> opacity: `shown` rises with opacity, so it is bisected.
fn opacity(level: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if shown(mid) < level { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}

/// The swept coverage whose value is nearest to the measured fraction `f`.
fn decode(f: f32, sweep: &[f32]) -> f32 {
    *sweep.iter().min_by(|a, b| (**a - f).abs().total_cmp(&(**b - f).abs())).expect("a sweep")
}

#[test]
fn readout_selftest() {
    // Round trip of the readout: an opacity shown as a grey level reads back as itself; clear is 0 and opaque is 1.
    for o in [0.0f32, 0.1, 0.25, 0.5, 0.75, 1.0] {
        let back = opacity(shown(o));
        assert!((back - o).abs() < 1e-3, "opacity {o} reads back {back}");
    }
    // Brighter reads as more opaque over the whole 8-bit range.
    assert!((1..=255).all(|l| opacity(l as f32) >= opacity(l as f32 - 1.0)), "readout not monotonic");
    // Decoding picks the nearest swept value, and a fraction twice its coverage decodes to the wrong one.
    let sweep = [0.0, 0.11, 0.3, 0.6, 1.0];
    assert_eq!(decode(0.13, &sweep), 0.11);
    assert_eq!(decode(0.26, &sweep), 0.3);
}

/// (mean opacity, brightest grey level) of the zenith probe at coverage `cov` plus `sets`.
fn zenith(label: &str, cov: f32, sets: &[&str]) -> (f32, f32) {
    let c = format!("clouds.coverage_override={cov}");
    let mut all = vec![c.as_str()];
    all.extend(sets);
    zenith_at(label, "12", &all)
}

/// (mean opacity, brightest grey level) of the zenith probe at `hour` with `sets`.
fn zenith_at(label: &str, hour: &str, sets: &[&str]) -> (f32, f32) {
    // ponytail: test geometry, not a look. 80 km up puts about 30 km of layer inside the 20 deg cone; max_distance_m only has to reach it.
    let mut args = vec!["--hour", hour, "--set", "clouds.debug_view=4", "--set", "clouds.bottom_m=81500", "--set", "clouds.top_m=86000",
        "--set", "clouds.max_distance_m=300000", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false", "--set", "rays.enabled=false"];
    for s in sets { args.extend(["--set", *s]); }
    let im = still(label, "zenith", &args);
    let lut: Vec<f32> = (0..256).map(|l| opacity(l as f32)).collect();
    let (mut sum, mut top) = (0f64, 0f32);
    for p in im.pixels() {
        let l = luma(p);
        sum += lut[l.round().clamp(0.0, 255.0) as usize] as f64;
        top = top.max(l);
    }
    ((sum / (im.width() * im.height()) as f64) as f32, top)
}

#[test]
#[ignore = "manual gate"]
fn g51_coverage_is_the_vertical_cloud_fraction() {
    // Clear, three partly cloudy skies and overcast. The allowance is the sweep's own spacing: a fraction must lie nearer to its own
    // coverage than to any other swept one, so it may be off by the look values that sit between a coverage and what shows
    // (cov_boost against the detail erosion), never by a whole step of the sweep.
    let sweep = [0.0f32, 0.11, 0.3, 0.6, 1.0];
    let arm = |tag: &str, sets: &[&str]| -> Vec<(f32, f32)> { sweep.iter().map(|&c| zenith(&format!("g51_{tag}_{c}"), c, sets)).collect() };
    let on = arm("on", &["clouds.column_cover=true"]);
    let red = arm("red", &["clouds.column_cover=false"]);
    let row = |v: &[(f32, f32)]| v.iter().zip(sweep).map(|((f, _), c)| format!("{c} -> {f:.3}")).collect::<Vec<_>>().join(", ");
    println!("G51 vertical cloud fraction (mean opacity at the zenith) by coverage: on {}; red arm (column_cover false) {}", row(&on), row(&red));
    let wrong = |v: &[(f32, f32)]| v.iter().zip(sweep).filter(|((f, _), c)| decode(*f, &sweep) != *c).map(|((f, _), c)| format!("{c} reads {f:.3}")).collect::<Vec<_>>();
    let mut f = vec![];
    // The readout assumes the example's tonemap: the overcast arm's brightest pixel must sit at the opaque level (2 levels of deband dither).
    let top = on[sweep.len() - 1].1;
    if (top - shown(1.0)).abs() > 2.0 { f.push(format!("opaque probe level {top:.0}, the readout expects {:.0}: the example's tonemap changed", shown(1.0))); }
    if !wrong(&on).is_empty() { f.push(format!("fraction nearer to another swept coverage: {}", wrong(&on).join(", "))); }
    if on.windows(2).any(|w| w[1].0 <= w[0].0) { f.push("fraction does not rise with coverage".into()); }
    if wrong(&red).is_empty() { f.push("red arm decodes every coverage too: the gate cannot fail".into()); }
    finish("G51", f);
}

#[test]
#[ignore = "manual gate"]
fn g52_cover_cycle_moves_the_coverage_with_the_clock() {
    // A uniform map at 0.3 and a one-row table (the same day all year) that asks for 0.11 at 9 h, 0.3 at 12 h and 0.6 at 15 h, with
    // the map's own 0.3 as its reference. The allowance is G51's: each hour's fraction must lie nearer to the coverage its table
    // cell asks for than to any other swept one.
    let sweep = [0.0f32, 0.11, 0.3, 0.6, 1.0];
    let hours = [("9", 0.11f32), ("12", 0.3), ("15", 0.6)];
    let map = ["clouds.column_cover=true", "map.default_coverage=0.3", "map.default_coverage_swing=0.0", r#"map.cover_cycle={"enabled":true,"hours":[9,12,15],"table":[[0.11,0.3,0.6]],"reference":0.3}"#];
    let arm = |tag: &str, more: &[&str]| -> Vec<f32> {
        hours.iter().map(|(h, _)| { let sets: Vec<&str> = map.iter().chain(more).copied().collect(); zenith_at(&format!("g52_{tag}_{h}"), h, &sets).0 }).collect()
    };
    let on = arm("on", &[]);
    let red = arm("red", &["map.cover_cycle.enabled=false"]);
    // An override is the coverage, whatever the cycle says: 0.3 at 15 h, where the table doubles the map.
    let fixed = arm("override", &["clouds.coverage_override=0.3"])[2];
    let row = |v: &[f32]| v.iter().zip(hours).map(|(f, (h, c))| format!("{h} h (table {c}) -> {f:.3}")).collect::<Vec<_>>().join(", ");
    println!("G52 vertical cloud fraction over a 0.3 map by hour: cycle on {}; red arm (cycle off) {}; override 0.3 at 15 h -> {fixed:.3}", row(&on), row(&red));
    let wrong = |v: &[f32]| v.iter().zip(hours).filter(|(f, (_, c))| decode(**f, &sweep) != *c).map(|(f, (h, c))| format!("{h} h asks {c}, reads {f:.3}")).collect::<Vec<_>>();
    let mut f = vec![];
    if !wrong(&on).is_empty() { f.push(format!("fraction nearer to another swept coverage than its table cell: {}", wrong(&on).join(", "))); }
    if on.windows(2).any(|w| w[1] <= w[0]) { f.push("fraction does not rise with the table".into()); }
    if decode(fixed, &sweep) != 0.3 { f.push(format!("the override 0.3 reads {fixed:.3} under the cycle: the cycle scaled it")); }
    if wrong(&red).is_empty() { f.push("red arm reads the table too: the gate cannot fail".into()); }
    finish("G52", f);
}
