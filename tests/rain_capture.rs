//! Depth-capture gate (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo test --release --test rain_capture --
//! --ignored --nocapture --test-threads=1`. G83: no rain falls under unmarked geometry with `rain.capture` on. Every threshold is a
//! budget with a stated reason; metrics print before asserting.
mod common;
use common::*;
use image::RgbImage;

/// tests/shelter.rs `shot` with `slab` (`--canopy`, the same slab unmarked, or `--roof`, marked `Shelter`): looks east at ground level from
/// under the 200 x 200 m slab 4 m up, 17.5 h, no wind, the ground dry (`rain.wet_epsilon` 2.0) and no ground fog, plus `sets`.
fn shot(label: &str, slab: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec![slab, "--hour", "17.5", "--timeout", "900", "--set", "wind.speed_mps=0.0", "--set", "ground_fog.enabled=false", "--set", "rain.wet_epsilon=2.0"];
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, "rain_near", &args), "rain_near")
}

/// Share of all pixels whose luma differs by more than 2.0 levels between two frames (tests/shelter.rs `share`, same reasons).
fn share(a: &RgbImage, b: &RgbImage) -> f32 {
    let n = a.height() * a.width();
    let k = (0..a.height()).flat_map(|y| (0..a.width()).map(move |x| (x, y)))
        .filter(|&(x, y)| (luma(a.get_pixel(x, y)) - luma(b.get_pixel(x, y))).abs() > 2.0).count();
    k as f32 / n as f32
}

/// G28's budget and reason (tests/shelter.rs G28_UNDER): the camera stands 2.6 m under a 200 m slab and the rain window reaches 40 m,
/// so no drop is in view; what is left must not read as rain. A tenth of the rain scene's 1% budget (tests/scenes.rs RAIN_BUDGET).
const G83_UNDER: f32 = 0.001;
/// The rain scene budget (tests/shelter.rs G28_RAIN): the red arm's rain under the slab must read, or the metric cannot see rain here.
const G83_RAIN: f32 = 0.01;

#[test]
#[ignore = "manual gate"]
fn g83_no_rain_under_unmarked_geometry() {
    let on = shot("g83_on", "--canopy", &["rain.force=1.0", "rain.capture=true"]);
    let dry = shot("g83_dry", "--canopy", &["rain.force=0.0"]);
    let red = shot("g83_red", "--canopy", &["rain.force=1.0", "rain.capture=false"]);
    let (s, r) = (share(&on, &dry), share(&red, &dry));
    println!("G83 under the unmarked canopy: share {s:.4} (budget < {G83_UNDER})");
    println!("G83 red arm (rain.capture=false): share {r:.4} (must be >= {G83_RAIN})");
    // G28 with the capture on: the marked roof still stops rain, and rain.ignore_shelter (its red arm) still lets it through.
    let roof_on = shot("g83_roof_on", "--roof", &["rain.force=1.0", "rain.capture=true"]);
    let roof_dry = shot("g83_roof_dry", "--roof", &["rain.force=0.0", "rain.capture=true"]);
    let roof_red = shot("g83_roof_red", "--roof", &["rain.force=1.0", "rain.capture=true", "rain.ignore_shelter=true"]);
    let (rs, rr) = (share(&roof_on, &roof_dry), share(&roof_red, &roof_dry));
    println!("G83/G28 under the marked roof, capture on: share {rs:.4} (budget < {G83_UNDER})");
    println!("G83/G28 red arm (capture on, rain.ignore_shelter): share {rr:.4} (must be >= {G83_RAIN})");
    let mut f = vec![];
    if s >= G83_UNDER { f.push(format!("G83 under the canopy: share {s:.4} >= {G83_UNDER}: rain falls under unmarked geometry")); }
    if r < G83_RAIN { f.push(format!("G83 red arm {r:.4} < {G83_RAIN}: rain under the canopy does not read, so the metric cannot see it")); }
    if rs >= G83_UNDER { f.push(format!("G83/G28 under the roof with the capture on: share {rs:.4} >= {G83_UNDER}")); }
    if rr < G83_RAIN { f.push(format!("G83/G28 red arm {rr:.4} < {G83_RAIN}: rain.ignore_shelter no longer ignores the capture")); }
    finish("G83", f);
}
