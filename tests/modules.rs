//! G84: plug and play. Every module can be left out on its own, and all of them at once (the sky alone), and the example still renders:
//! exit 0, the PNG written, no `panicked` and no `Validation Error` in the log. A module reads other modules' state (the panel reads
//! the rain and the fog, lightning reads the storms, rays and fog read the cloud textures); a hard `Res<..>` on a module that is off
//! panics on the first frame, so each module's absence is a case of its own. Manual: `cargo build --release --example sky && cargo test --release --test modules -- --ignored
//! --nocapture --test-threads=1` (the gate runs the built example; `cargo test` alone may not rebuild it). The default-render identity (the same pixels as before the modules) is `/tmp/neph_same.sh` in the plan's check.
//! Scene: `sky_east` at 16 h, 480x270. The stormy variant (for the modules that touch rain, storms, lightning, clouds) adds forced
//! rain, an authored cell on the camera and a held lightning flash, so the code those modules run only in a storm runs too.
//! Red arm: the detector (`problems`) is run on a bad log below; the dependency arm is the panel's `Option<Res<RainState>>` /
//! `Option<Res<FogState>>`: with `Res<..>` back in `src/panel.rs`, `--without rain` and `--without ground_fog` panic and these cases go red.
mod common;
use common::*;
use nephthene::{Module, Modules};
use std::process::Command;

const STORM: &[&str] = &[
    "--set", "rain.force=1.0",
    "--set", r#"storms.authored=[{"name":"over","kind":"cell","bearing_deg":0,"dist_m":0,"born_hour":14.5}]"#, "--set", "storms.force=\"over\"",
    "--set", "storms.lightning.enabled=true", "--set", "storms.lightning.force_age_s=0.005",
];

/// What is wrong with a run: the exit code, the PNG, a panic or a validation error in the log. Empty = pass.
fn problems(code: Option<i32>, png: bool, log: &str) -> Vec<String> {
    let mut p = vec![];
    if code != Some(0) { p.push(format!("exit {code:?}")); }
    if !png { p.push("no PNG written".into()); }
    if log.contains("panicked") { p.push("`panicked` in the log".into()); }
    if log.contains("Validation Error") { p.push("`Validation Error` in the log".into()); }
    p
}

/// One shot with `without` left out; the failures, each with the tail of the log.
fn run(label: &str, without: &[Module], extra: &[&str]) -> Vec<String> {
    let dir = root().join("shots").join(label);
    let _ = std::fs::remove_dir_all(&dir);
    let list = without.iter().map(|m| m.name()).collect::<Vec<_>>().join(",");
    let out = Command::new(example()).args(["--shot", "sky_east", "--hour", "16", "--size", "480x270", "--timeout", "900", "--out"]).arg(&dir)
        .args(["--without", &list]).args(extra).env("CLAUDECODE", "1").output().expect("run the sky example");
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let found = problems(out.status.code(), dir.join("sky_east.png").is_file(), &log);
    let tail: Vec<&str> = log.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
    println!("G84 {label}: {}", if found.is_empty() { "ok".to_string() } else { found.join(", ") });
    found.into_iter().map(|f| format!("{label}: {f}\n{}", tail.join("\n"))).collect()
}

#[test]
#[ignore = "manual gate"]
fn g84_each_module_off_and_the_sky_alone_render() {
    let mut red = vec![];
    for m in Module::ALL { red.extend(run(&format!("g84_without_{}", m.name()), &[m], &[])); }
    red.extend(run("g84_sky_only", &Module::ALL, &[]));
    finish("G84", red);
}

#[test]
#[ignore = "manual gate"]
fn g84_stormy_scene_with_the_storm_related_modules_off() {
    let mut red = vec![];
    for m in [Module::Clouds, Module::Rain, Module::Storms, Module::Lightning, Module::GroundFog, Module::Orographic] {
        red.extend(run(&format!("g84_storm_without_{}", m.name()), &[m], STORM));
    }
    red.extend(run("g84_storm_sky_only", &Module::ALL, STORM));
    finish("G84 storm", red);
}

/// Red arm of the detector: each failure mode is reported, a clean run is not.
#[test]
fn g84_detector_flags_a_bad_run() {
    assert!(problems(Some(0), true, "STORMS off\n").is_empty());
    assert!(problems(Some(101), true, "").iter().any(|p| p.contains("exit")));
    assert!(problems(Some(0), false, "").iter().any(|p| p.contains("PNG")));
    assert!(problems(Some(0), true, "thread 'Compute Task Pool (0)' panicked at src/panel.rs").iter().any(|p| p.contains("panicked")));
    assert!(problems(Some(0), true, "wgpu error: Validation Error\n").iter().any(|p| p.contains("Validation")));
}

#[test]
fn modules_default_to_all_on_and_without_and_only_follow_the_dependencies() {
    let all = Modules::default();
    assert!(all.clouds && all.rain && all.storms && all.lightning && all.ground_fog && all.rays && all.orographic && all.panel);
    assert_eq!(Module::ALL.iter().map(|m| m.name()).collect::<Vec<_>>(), ["clouds", "rain", "storms", "lightning", "ground_fog", "rays", "orographic", "panel"]);
    for m in Module::ALL { assert_eq!(Module::from_name(m.name()), Some(m)); }
    assert_eq!(Module::from_name("sky"), None);
    // One module off leaves the rest on, except that lightning goes with the storms it reads.
    let no_rain = all.without(Module::Rain);
    assert!(!no_rain.rain && no_rain.clouds && no_rain.storms && no_rain.lightning && no_rain.ground_fog && no_rain.rays && no_rain.orographic && no_rain.panel);
    let no_storms = all.without(Module::Storms);
    assert!(!no_storms.storms && !no_storms.lightning && no_storms.rain);
    assert!(all.without(Module::Lightning).storms);
    // `only` turns on the named ones, and lightning keeps its storms.
    let clouds = Modules::only(&[Module::Clouds]);
    assert!(clouds.clouds && !clouds.rain && !clouds.storms && !clouds.lightning && !clouds.ground_fog && !clouds.rays && !clouds.orographic && !clouds.panel);
    let bolt = Modules::only(&[Module::Lightning]);
    assert!(bolt.lightning && bolt.storms && !bolt.clouds);
    assert_eq!(Modules::only(&[]), Module::ALL.iter().fold(all, |m, x| m.without(*x)));
}
