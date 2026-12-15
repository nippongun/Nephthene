//! God-ray colour over the ground at a low sun (headless; every shot is the `sky` example in `--shot` mode). Manual: `cargo build --release
//! --example sky && cargo test --release --test rays_hue -- --ignored --nocapture --test-threads=1`. Metrics print before asserting.
//! G85: `rays.channel_mean_legacy`. Pose `sky_west`, 1280x720, no storms; two scenes: the defaults at 18.3 h and the preset
//! examples/presets/fair_cumulus_dusk.json at 17.9 h (no ground fog, `rays.cloud_block`). The march subtracted the source's local mean per colour
//! channel; the capped sources have equal luma but a different hue (white at the sun, orange along the horizon), so the residue was signed per
//! channel and the clamp to added light kept only some channels: saturated green and red beams fanning over the ground below the horizon.
//! Metric: over the rows below the horizon (found in the rays-off shot as the largest drop of the row mean), the share of pixels where the rays'
//! added light (on minus `rays.enabled=false`, per channel, 8-bit) is green-dominant (G - (R+B)/2 > 12 levels) or red-saturated
//! (R - (G+B)/2 > 40 levels). Budget: at most 0.5 % of the ground pixels in each scene. One beam (20 px x 300 px = 6000 px) is 1.4 % of the
//! ground at this size. A sun-coloured ray over the brown ground comes out faintly olive after the tone map: the fixed dusk scene's central
//! beam reaches about 17 levels of green excess in about 0.2 % of the ground pixels (verifier, 2026-12-15), so the green cut sees the
//! tone map's tint there too; the budget leaves room for that and still sits 20 x under the bug (0.11-0.12).
//! Red arm: `rays.channel_mean_legacy` true (the bug) must fail the budget in each scene.
mod common;
use common::*;
use image::RgbImage;

const GREEN_LEVELS: i32 = 12;
const RED_LEVELS: i32 = 40;
/// Budget on that share (see the header).
const BUDGET: f32 = 0.005;

fn shot(label: &str, scene: &[&str], sets: &[&str]) -> RgbImage {
    let mut args = vec!["--settle", "200", "--size", "1280x720", "--timeout", "900", "--set", "storms.enabled=false"];
    args.extend(scene);
    for s in sets { args.extend(["--set", *s]); }
    read(&shoot(label, "sky_west", &args), "sky_west")
}

/// First ground row: below the largest drop of the row mean in the rays-off shot (sky above, dark ground below), plus 3 rows of edge.
fn horizon(off: &RgbImage) -> u32 {
    let row = |y: u32| (0..off.width()).map(|x| off.get_pixel(x, y).0.iter().map(|&c| c as u32).sum::<u32>()).sum::<u32>() as i64;
    (0..off.height() - 1).max_by_key(|&y| row(y) - row(y + 1)).unwrap() + 3
}

/// Share of the ground pixels whose added light is green-dominant or red-saturated.
fn hue_share(on: &RgbImage, off: &RgbImage, y0: u32) -> f32 {
    let (mut n, mut hit) = (0usize, 0usize);
    for y in y0..on.height() {
        for x in 0..on.width() {
            let (p, q) = (on.get_pixel(x, y), off.get_pixel(x, y));
            let d: [i32; 3] = std::array::from_fn(|i| p[i] as i32 - q[i] as i32);
            n += 1;
            if 2 * d[1] - d[0] - d[2] > 2 * GREEN_LEVELS || 2 * d[0] - d[1] - d[2] > 2 * RED_LEVELS { hit += 1; }
        }
    }
    hit as f32 / n.max(1) as f32
}

#[test]
#[ignore = "manual gate"]
fn g85_rays_add_no_green_or_red_beams_over_the_ground() {
    let preset = root().join("examples/presets/fair_cumulus_dusk.json");
    let preset = preset.to_str().unwrap();
    let scenes: [(&str, Vec<&str>); 2] = [
        ("defaults", vec!["--hour", "18.3"]),
        ("dusk", vec!["--hour", "17.9", "--config", preset, "--set", "ground_fog.enabled=false", "--set", "rays.cloud_block=true"]),
    ];
    let mut f = vec![];
    for (name, scene) in &scenes {
        let off = shot(&format!("g85_{name}_off"), scene, &["rays.enabled=false"]);
        let on = shot(&format!("g85_{name}_on"), scene, &[]);
        let red = shot(&format!("g85_{name}_red"), scene, &["rays.channel_mean_legacy=true"]);
        let y0 = horizon(&off);
        let (g, r) = (hue_share(&on, &off, y0), hue_share(&red, &off, y0));
        println!("G85 {name}: ground from row {y0}; coloured added-light share {g:.4} (budget <= {BUDGET}); red arm (channel_mean_legacy) {r:.4}");
        if g > BUDGET { f.push(format!("{name}: share {g:.4} > {BUDGET}")); }
        if r <= BUDGET { f.push(format!("{name}: red arm {r:.4} <= {BUDGET}: the scene cannot show the beams")); }
    }
    finish("G85", f);
}
