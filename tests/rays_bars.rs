//! God rays over cloud bodies (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release --example sky &&
//! cargo test --release --test rays_bars -- --ignored --nocapture --test-threads=1`. Metrics print before asserting.
//! G79: `rays.cloud_block`. Pose `sky_west`, 18.3 h (a low sun), 1600x900, preset F-lite of docs/plans/cloud_look_4.md, no storms or ground fog. With a
//! bright cloud look (`clouds.light_gain` 8, `shoulder` 4) the sunlit cloud bodies are sources brighter than the rays' threshold, so the pass draws
//! hard-edged, saturated orange bars 60-100 px wide from the sun outward over them. Metric: of the pixels the cloud alpha probe
//! (`clouds.debug_view` 4, grey, red = alpha) puts above one half, the share where the rays added more red than blue by 40 levels
//! (on minus off, per channel). Budget: at most 0.5 % of the cloud pixels. One bar (60 px x 200 px = 12000 px) is over 1 % of a cloud mask of
//! about a million pixels at this size; the rounding of two 8-bit renders and the faint warm glow of a sky gap stay far under it.
//! Red arm: `rays.cloud_block` false (the bug) must fail the budget.
mod common;
use common::*;
use image::RgbImage;

const F_LITE: &[&str] = &["clouds.light_gain=8", "clouds.ambient_scale=0.3", "clouds.look.ambient_occlusion=0.15", "clouds.shoulder=4", "clouds.shoulder_limit=8",
    "clouds.look.ms_fill=0.25", "clouds.look.ms_k=0.6", "clouds.look.edge_gain=1.5", "clouds.look.density_top=1.2", "clouds.look.base_erode=0.35",
    "clouds.look.ambient_cover=0.15", "clouds.look.phase_g_fwd=0.9", "clouds.look.phase_back_mix=0.2", "clouds.steps=72", "clouds.light_far_taps=2",
    "clouds.light_mean_erode=true", "clouds.look.ambient_density_cap=0.25", "clouds.opaque_alpha=0.99", "clouds.look.air_scale=0.1", "clouds.look.air_scale_far_m=12000",
    "clouds.noise.mips=true", "clouds.shadow_far_m=80000", "clouds.shadow_far_full_res=true", "clouds.formation.type_var=0.4", "clouds.far_lod.enabled=true",
    "clouds.high.enabled=true", "clouds.high.mode=0", "clouds.high.coverage=0.5", "clouds.high.optical_depth=0.8", "clouds.high.gain=0.1"];

/// Share of the cloud pixels whose added light (on - off) has red above blue by this many 8-bit levels: a saturated orange bar, not a neutral glow.
const SAT_LEVELS: i32 = 40;
/// Budget on that share (see the header).
const BUDGET: f32 = 0.005;

fn shot(label: &str, sets: &[&str]) -> RgbImage {
    let mut args = vec!["--hour", "18.3", "--settle", "200", "--size", "1600x900", "--timeout", "900", "--set", "storms.enabled=false", "--set", "ground_fog.enabled=false"];
    for s in F_LITE.iter().chain(sets) { args.extend(["--set", *s]); }
    read(&shoot(label, "sky_west", &args), "sky_west")
}

/// (share of cloud pixels with a saturated added bar, cloud pixels).
fn bars(on: &RgbImage, off: &RgbImage, alpha: &RgbImage) -> (f32, usize) {
    let (mut n, mut hit) = (0usize, 0usize);
    for ((p, q), a) in on.pixels().zip(off.pixels()).zip(alpha.pixels()) {
        if a[0] <= 127 { continue; }
        n += 1;
        if (p[0] as i32 - q[0] as i32) - (p[2] as i32 - q[2] as i32) > SAT_LEVELS { hit += 1; }
    }
    (hit as f32 / n.max(1) as f32, n)
}

#[test]
#[ignore = "manual gate"]
fn g79_rays_draw_no_bars_over_clouds() {
    let off = shot("g79_off", &["rays.enabled=false"]);
    let alpha = shot("g79_alpha", &["clouds.debug_view=4", "rays.enabled=false"]);
    let on = shot("g79_on", &["rays.cloud_block=true"]);
    let red = shot("g79_red", &["rays.cloud_block=false"]);
    let (g, n) = bars(&on, &off, &alpha);
    let (r, _) = bars(&red, &off, &alpha);
    println!("G79 cloud pixels {n}; saturated added-light share with rays.cloud_block {:.4} (budget <= {BUDGET}); red arm (cloud_block false) {r:.4}", g);
    let mut f = vec![];
    if g > BUDGET { f.push(format!("rays over clouds: share {g:.4} > {BUDGET}")); }
    if r <= BUDGET { f.push(format!("red arm {r:.4} <= {BUDGET}: the scene cannot show the bars")); }
    finish("G79", f);
}
