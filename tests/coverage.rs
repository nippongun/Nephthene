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
//! G74: `clouds.column_taper` (the column cap leans away from the reference level) keeps G51's fraction. G75: with it the cloud opacity of a
//! turn has no more vertical edges than `column_cover` off, beyond a jitter-pattern floor; red arm the cap at taper 0.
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

/// `clouds.column_taper` for the two gates below. Suggested value, untuned: 1.5 rounds the footprints in the picture; 0 is today's cap.
const TAPER: &str = "clouds.column_taper=1.5";

#[test]
#[ignore = "manual gate"]
fn g74_column_taper_keeps_the_vertical_cloud_fraction() {
    // G51's sweep and allowance with `column_taper` on: the taper changes the cap only away from the reference level, the level that
    // decides a column, so a view straight up reads the same fraction. Red arm: `column_cover=false` with the same taper, the column
    // rule absent (the taper is inert): it reads G51's red values and must decode wrongly.
    let sweep = [0.0f32, 0.11, 0.3, 0.6, 1.0];
    let arm = |tag: &str, sets: &[&str]| -> Vec<(f32, f32)> { sweep.iter().map(|&c| zenith(&format!("g74_{tag}_{c}"), c, sets)).collect() };
    let cap = arm("cap", &["clouds.column_cover=true"]);
    let on = arm("on", &["clouds.column_cover=true", TAPER]);
    let red = arm("red", &["clouds.column_cover=false", TAPER]);
    let row = |v: &[(f32, f32)]| v.iter().zip(sweep).map(|((f, _), c)| format!("{c} -> {f:.3}")).collect::<Vec<_>>().join(", ");
    println!("G74 vertical cloud fraction by coverage: cap {}; taper on {}; red arm (column_cover false) {}", row(&cap), row(&on), row(&red));
    let wrong = |v: &[(f32, f32)]| v.iter().zip(sweep).filter(|((f, _), c)| decode(*f, &sweep) != *c).map(|((f, _), c)| format!("{c} reads {f:.3}")).collect::<Vec<_>>();
    let mut f = vec![];
    if !wrong(&on).is_empty() { f.push(format!("fraction nearer to another swept coverage: {}", wrong(&on).join(", "))); }
    if on.windows(2).any(|w| w[1].0 <= w[0].0) { f.push("fraction does not rise with coverage".into()); }
    if wrong(&red).is_empty() { f.push("red arm decodes every coverage too: the gate cannot fail".into()); }
    finish("G74", f);
}

/// The share of strong horizontal gradients of an alpha image that sit on long, nearly vertical edges, and the number of gradient
/// ridge pixels. The image is the opacity probe (cloud light on dark), top 80% (sky rows). Smooth with a Gaussian, take the
/// gradient, keep the ridge of |gx| along x where it is strong; a ridge pixel is vertical when |gy| <= TILT |gx|; a connected run of
/// vertical ridge pixels (8-neighbours) at least `LONG` rows tall counts. A rounded cloud is vertical only near its sides, over a
/// stretch short against its radius; a wall is vertical over the cloud's depth.
fn vertical_edge_share(im: &image::RgbImage) -> (f32, usize) {
    // ponytail: measure constants, not look values. SIGMA smooths the 2-px dither and the march grain; STRONG is the share of the frame's
    // span (clear to opaque) that a pixel's gradient must reach (a soft edge of 50 px still passes); TILT 0.3 is an edge within 17 deg of
    // vertical; LONG 32 rows is 1 % of the 2880 px frame. Upgrade path: sweep them if a pose with other cloud sizes is gated.
    const SIGMA: f32 = 2.0; const STRONG: f32 = 0.02; const TILT: f32 = 0.3; const LONG: usize = 32;
    let (w, h) = (im.width() as usize, im.height() as usize * 4 / 5);
    let r = (3.0 * SIGMA).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * SIGMA * SIGMA)).exp()).collect();
    let ks: f32 = k.iter().sum();
    let a: Vec<f32> = (0..w * h).map(|i| luma(im.get_pixel((i % w) as u32, (i / w) as u32))).collect();
    let mut t = vec![0f32; w * h];
    for y in 0..h { for x in 0..w { t[y * w + x] = k.iter().enumerate().map(|(j, kv)| kv * a[y * w + (x as i32 + j as i32 - r).clamp(0, w as i32 - 1) as usize]).sum::<f32>() / ks; } }
    let mut b = vec![0f32; w * h];
    for y in 0..h { for x in 0..w { b[y * w + x] = k.iter().enumerate().map(|(j, kv)| kv * t[(y as i32 + j as i32 - r).clamp(0, h as i32 - 1) as usize * w + x]).sum::<f32>() / ks; } }
    let (lo, hi) = b.iter().fold((f32::MAX, f32::MIN), |(l, u), v| (l.min(*v), u.max(*v)));
    // ponytail: under one grey level of span the frame has no edge (a clear frame would make every pixel a ridge); 1 is the 8-bit step.
    if hi - lo < 1.0 { return (0.0, 0); }
    let gx = |x: usize, y: usize| 0.5 * (b[y * w + x + 1] - b[y * w + x - 1]);
    let gy = |x: usize, y: usize| 0.5 * (b[(y + 1) * w + x] - b[(y - 1) * w + x]);
    let mut vert = vec![false; w * h];
    let mut ridge = 0usize;
    for y in 1..h - 1 { for x in 2..w - 2 {
        let g = gx(x, y).abs();
        if g >= STRONG * (hi - lo) && g >= gx(x - 1, y).abs() && g >= gx(x + 1, y).abs() {
            ridge += 1;
            vert[y * w + x] = gy(x, y).abs() <= TILT * g;
        }
    } }
    let (mut long, mut seen) = (0usize, vec![false; w * h]);
    for s in 0..w * h {
        if !vert[s] || seen[s] { continue; }
        let (mut stack, mut n, mut y0, mut y1) = (vec![s], 0usize, s / w, s / w);
        seen[s] = true;
        while let Some(p) = stack.pop() {
            n += 1; y0 = y0.min(p / w); y1 = y1.max(p / w);
            for dy in -1i32..=1 { for dx in -1i32..=1 {
                let (x, y) = ((p % w) as i32 + dx, (p / w) as i32 + dy);
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; }
                let q = y as usize * w + x as usize;
                if vert[q] && !seen[q] { seen[q] = true; stack.push(q); }
            } }
        }
        if y1 - y0 + 1 >= LONG { long += n; }
    }
    (long as f32 / ridge.max(1) as f32, ridge)
}

#[test]
fn vertical_edge_share_selftest() {
    // A frame with a tall bar (a wall) reads a share near 1; a frame with a disc reads far less; a clear frame reads 0.
    let mut bar = image::RgbImage::new(400, 250);
    let mut disc = image::RgbImage::new(400, 250);
    for (x, y, p) in bar.enumerate_pixels_mut() { if (150..250).contains(&x) && (20..200).contains(&y) { *p = image::Rgb([200; 3]); } }
    for (x, y, p) in disc.enumerate_pixels_mut() { if (x as f32 - 200.0).powi(2) + (y as f32 - 100.0).powi(2) < 70.0 * 70.0 { *p = image::Rgb([200; 3]); } }
    let (b, d, c) = (vertical_edge_share(&bar).0, vertical_edge_share(&disc).0, vertical_edge_share(&image::RgbImage::new(400, 250)).0);
    assert!(b > 0.4 && b > 2.0 * d && c == 0.0, "bar {b}, disc {d}, clear {c}");
}

/// Mean over the turn's frames of `vertical_edge_share` at one jitter pattern: the opacity probe of the turn-then-hold sequence of
/// tools/cloud_turn.sh (40 deg over 20 frames, 4x4 update, frames 6, 12, 20 after the first shot), coverage 0.11.
fn turn_share(label: &str, step: &str, sets: &[&str]) -> f32 {
    let step = format!("resolve.jitter_step={step}");
    let mut args = vec!["--hour", "17.5", "--settle", "60", "--turn", "40,20", "--seq", "1,1", "--at", "6,12,20", "--set", "clouds.update_div=4",
        "--set", "clouds.debug_view=4", "--set", "clouds.coverage_override=0.11", "--set", step.as_str()];
    for s in sets { args.extend(["--set", *s]); }
    let frames = seq(label, "golden_ne25_retina", 4, &args);
    frames[1..].iter().map(|f| vertical_edge_share(f).0).sum::<f32>() / 3.0
}

#[test]
#[ignore = "manual gate"]
fn g75_column_taper_leaves_no_pillars() {
    // Budget: with the taper the vertical-edge share of the opacity over the turn is no higher than with `column_cover` off (no
    // column rule, the per-voxel threshold, which has no walls), beyond the floor. Floor: the spread of that share over three jitter
    // patterns of the off arm (`resolve.jitter_step`; the cloud is the same, the sampling differs). Red arm: today's column cap
    // (taper 0), which stands as walls: its share must exceed off + floor, or the measure cannot see a pillar.
    let steps = ["0.618034", "0.7", "0.382"];
    let arm = |tag: &str, sets: &[&str]| -> Vec<f32> { steps.iter().map(|s| turn_share(&format!("g75_{tag}_{s}"), s, sets)).collect() };
    let off = arm("off", &["clouds.column_cover=false"]);
    let on = arm("on", &["clouds.column_cover=true", TAPER]);
    let red = arm("red", &["clouds.column_cover=true", "clouds.column_taper=0"]);
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let floor = off.iter().fold(0f32, |m, v| m.max(*v)) - off.iter().fold(f32::MAX, |m, v| m.min(*v));
    println!("G75 vertical-edge share over the turn: off {off:.4?} (mean {:.4}, floor = spread {floor:.4}); taper {on:.4?}; red arm (cap, taper 0) {red:.4?}", mean(&off));
    let limit = mean(&off) + floor;
    let mut f = vec![];
    if on.iter().any(|v| *v > limit) { f.push(format!("taper {on:.4?} above off + floor {limit:.4}")); }
    if red.iter().any(|v| *v <= limit) { f.push(format!("red arm {red:.4?} does not exceed off + floor {limit:.4}: the gate cannot fail")); }
    finish("G75", f);
}
