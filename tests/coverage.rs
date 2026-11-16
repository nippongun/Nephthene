//! Cloud coverage gate G44 (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo test --release --test coverage --
//! --ignored --nocapture --test-threads=1`. Metrics print before asserting.
//! G44: a coverage c puts cloud over about c of the sky seen from straight below. That vertical cloud fraction is what a coverage
//! means; a low view toward the horizon sees more, because it also looks at the clouds' sides.
//! Scene: pose `zenith` (straight up, 20 deg across), the layer raised by 80 km so that the narrow cone spans about 30 km of it with
//! every ray within 14 deg of vertical. The raised layer is the same cloud field: altitude enters it only through the tiling noise
//! lookup and the height fraction inside the layer. No storms, ground fog or god rays; probe `clouds.debug_view` 4 writes the opacity.
//! Measure: the mean opacity over the frame. A mean needs no cut between cloud and clear, and the half-res march, the 4x4 update and
//! the resolve only spread opacity, they do not change its mean.
//! Red arm: `clouds.column_cover=false` thresholds every voxel of the 3D base shape on its own (the old rule): a column through the
//! layer crosses several unrelated noise cells, so about twice the asked share of columns holds cloud.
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
    // ponytail: test geometry, not a look. 80 km up puts about 30 km of layer inside the 20 deg cone; max_distance_m only has to reach it.
    let mut args = vec!["--hour", "12", "--set", &c, "--set", "clouds.debug_view=4", "--set", "clouds.bottom_m=81500", "--set", "clouds.top_m=86000",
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
fn g44_coverage_is_the_vertical_cloud_fraction() {
    // Clear, three partly cloudy skies and overcast. The allowance is the sweep's own spacing: a fraction must lie nearer to its own
    // coverage than to any other swept one, so it may be off by the look values that sit between a coverage and what shows
    // (cov_boost against the detail erosion), never by a whole step of the sweep.
    let sweep = [0.0f32, 0.11, 0.3, 0.6, 1.0];
    let arm = |tag: &str, sets: &[&str]| -> Vec<(f32, f32)> { sweep.iter().map(|&c| zenith(&format!("g44_{tag}_{c}"), c, sets)).collect() };
    let on = arm("on", &[]);
    let red = arm("red", &["clouds.column_cover=false"]);
    let row = |v: &[(f32, f32)]| v.iter().zip(sweep).map(|((f, _), c)| format!("{c} -> {f:.3}")).collect::<Vec<_>>().join(", ");
    println!("G44 vertical cloud fraction (mean opacity at the zenith) by coverage: on {}; red arm (column_cover false) {}", row(&on), row(&red));
    let wrong = |v: &[(f32, f32)]| v.iter().zip(sweep).filter(|((f, _), c)| decode(*f, &sweep) != *c).map(|((f, _), c)| format!("{c} reads {f:.3}")).collect::<Vec<_>>();
    let mut f = vec![];
    // The readout assumes the example's tonemap: the overcast arm's brightest pixel must sit at the opaque level (2 levels of deband dither).
    let top = on[sweep.len() - 1].1;
    if (top - shown(1.0)).abs() > 2.0 { f.push(format!("opaque probe level {top:.0}, the readout expects {:.0}: the example's tonemap changed", shown(1.0))); }
    if !wrong(&on).is_empty() { f.push(format!("fraction nearer to another swept coverage: {}", wrong(&on).join(", "))); }
    if on.windows(2).any(|w| w[1].0 <= w[0].0) { f.push("fraction does not rise with coverage".into()); }
    if wrong(&red).is_empty() { f.push("red arm decodes every coverage too: the gate cannot fail".into()); }
    finish("G44", f);
}
