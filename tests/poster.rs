//! Poster clouds gate (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo test --release --test poster --
//! --ignored --nocapture --test-threads=1`. Metrics print before asserting; every threshold is a budget with a stated reason.
//! G45: `clouds.poster` draws a hard silhouette that does not crawl or boil. Scene: pose `sky_west` at 15 h, coverage 0.3, no storms,
//! frozen clock and wind, 24 frames in a row, the camera still and gliding at 25 m/s (a car on a road). The silhouette is the edge
//! between sky pixels (blue: b - r > 40) and cloud pixels (the default poster colour is grey) in the top 40% of the frame.
mod common;
use common::*;
use image::RgbImage;

const FRAMES: usize = 24;

/// The fixed scene plus `extra`, `FRAMES` frames one apart.
fn run(label: &str, extra: &[&str]) -> Vec<RgbImage> {
    let mut args = vec!["--hour", "15", "--seq", "24,1", "--timeout", "900", "--set", "clouds.coverage_override=0.3", "--set", "storms.enabled=false",
        "--set", "clock.minutes_per_second=0", "--set", "wind.speed_mps=0", "--set", "wind.gust=0", "--set", "clouds.poster.enabled=true"];
    args.extend_from_slice(extra);
    seq(label, "sky_west", FRAMES, &args)
}

/// Sky mask of the top 40% rows.
fn sky(im: &RgbImage) -> (Vec<bool>, usize, usize) {
    let (w, h) = (im.width() as usize, im.height() as usize * 2 / 5);
    ((0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| { let p = im.get_pixel(x as u32, y as u32); p[2] as i32 - p[0] as i32 > 40 }).collect(), w, h)
}

/// Mean silhouette displacement in pixels per frame: pixels that changed side between two frames over the edge pixels of the first
/// (4-neighbour), averaged over the frame pairs.
fn displacement(frames: &[RgbImage]) -> f32 {
    let masks: Vec<_> = frames.iter().map(sky).collect();
    let mut sum = 0.0;
    for p in masks.windows(2) {
        let ((a, w, h), (b, _, _)) = (&p[0], &p[1]);
        let flipped = a.iter().zip(b).filter(|(x, y)| x != y).count();
        let edge = (0..*h).flat_map(|y| (0..*w).map(move |x| (x, y))).filter(|&(x, y)| {
            let v = a[y * w + x];
            (x > 0 && a[y * w + x - 1] != v) || (x + 1 < *w && a[y * w + x + 1] != v) || (y > 0 && a[(y - 1) * w + x] != v) || (y + 1 < *h && a[(y + 1) * w + x] != v)
        }).count();
        sum += flipped as f32 / edge.max(1) as f32;
    }
    sum / (masks.len() - 1) as f32
}

/// 0.25 px per frame: an edge pixel then flips about every 4th frame (15 Hz at 60 fps), which reads as shimmer. A stable edge moves
/// only with the view: gliding 0.42 m per frame moves clouds kilometres away by far less than 0.1 px.
const BUDGET_PX: f32 = 0.25;

#[test]
#[ignore = "manual gate"]
fn g45_poster_silhouette_is_steady() {
    let glide = ["--glide", "25,0"];
    // Red arm: the threshold on the single-frame march (every pixel marched each frame, no history): its per-frame jitter crawls.
    let raw = ["--set", "clouds.update_div=1", "--set", "clouds.temporal_alpha=1.0"];
    let still = displacement(&run("g45_still", &[]));
    let moving = displacement(&run("g45_glide", &glide));
    let red = displacement(&run("g45_red", &[&glide[..], &raw[..]].concat()));
    println!("G45 silhouette px/frame: still {still:.3}, glide {moving:.3} (budget {BUDGET_PX}); red arm (single-frame march) {red:.3}");
    let mut f = vec![];
    if still > BUDGET_PX { f.push(format!("still {still:.3} > {BUDGET_PX}")); }
    if moving > BUDGET_PX { f.push(format!("glide {moving:.3} > {BUDGET_PX}")); }
    if red <= BUDGET_PX { f.push(format!("red arm {red:.3} <= {BUDGET_PX}: the gate cannot fail")); }
    finish("G45", f);
}
