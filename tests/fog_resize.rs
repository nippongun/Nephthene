//! Gate G81: a camera that loses its atmosphere and is then resized must not crash the ground fog (headless; `sky --shot`).
//! `cargo test --release --test fog_resize -- --ignored --nocapture --test-threads=1`.
//! A retained FogView kept its 1x opaque copy texture after the atmosphere left; the next copy_opaque on the resized target was a wgpu
//! validation error ("Copy of X 0..W would end up overrunning the bounds of the Destination texture") that quits the app.
//! Shot 640x360 with fog forced on, the atmosphere off at frames 20..40, the target resized to 1280x720 at frame 30. Pass: exit 0, a
//! 1280x720 PNG, no `Validation Error` in the log. Red arm: ground_fog.keep_stale_view (the old behaviour) must exit nonzero or log one.
mod common;
use common::*;
use std::process::Command;

const POSE: &str = "fog_valley";
const SIZE_AFTER: (u32, u32) = (1280, 720);

/// One run: (exit code, log, the PNG's size if written).
fn run(label: &str, extra: &[&str]) -> (Option<i32>, String, Option<(u32, u32)>) {
    let dir = root().join("shots").join(label);
    let _ = std::fs::remove_dir_all(&dir);
    let out = Command::new(example()).args(["--shot", POSE, "--out"]).arg(&dir)
        .args(["--terrain", "--hour", "5.6", "--size", "640x360", "--set", "clouds.enabled=false", "--set", "ground_fog.enabled=true", "--set", "ground_fog.force=0.9",
               "--atmo-off", "20,40", "--resize-at", "30,1280x720"]).args(extra).env("CLAUDECODE", "1").output().expect("run the sky example");
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.code(), log, image::open(dir.join(format!("{POSE}.png"))).ok().map(|i| (i.width(), i.height())))
}

#[test]
#[ignore = "manual gate"]
fn g81_fog_survives_resize_without_atmosphere() {
    let (code, log, png) = run("g81_on", &[]);
    let bad = log.lines().filter(|l| l.contains("Validation Error")).count();
    println!("G81 on: exit {code:?}, png {png:?}, validation errors {bad}");
    let (rcode, rlog, rpng) = run("g81_red", &["--set", "ground_fog.keep_stale_view=true"]);
    let rbad = rlog.lines().filter(|l| l.contains("Validation Error")).count();
    println!("G81 red (keep_stale_view): exit {rcode:?}, png {rpng:?}, validation errors {rbad}");
    let mut red = vec![];
    if code != Some(0) || bad > 0 || png != Some(SIZE_AFTER) { red.push(format!("on: exit {code:?}, png {png:?}, {bad} validation errors\n{log}")); }
    if rcode == Some(0) && rbad == 0 { red.push(format!("red arm (keep_stale_view) exit 0 with no validation error: the gate cannot fail\n{rlog}")); }
    finish("G81", red);
}
