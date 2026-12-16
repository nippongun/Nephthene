<h1 align="center">Nephthene</h1>

<p align="center"><b>Weather for <a href="https://bevy.org">Bevy</a>.</b> Volumetric clouds, storms, lightning, rain, snow, valley fog and god rays. All of it runs from one clock and one JSON config.</p>

<p align="center">
  <img alt="Bevy 0.20" src="https://img.shields.io/badge/Bevy-0.20-232326">
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-dea584">
  <img alt="License MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue">
  <img alt="Status: early" src="https://img.shields.io/badge/status-early%2C%20untuned-orange">
</p>

<p align="center"><img src="docs/media/hero_valley_fog.jpg" alt="Dawn over a valley: radiation fog pooled in the valley floor, god rays over the ridge, cumulus lit warm from below"></p>
<p align="center"><sub>Dawn, 06:12. Radiation fog has pooled on the valley floor and the sun is cutting god rays over the ridge. Every image on this page is a headless render from <code>examples/sky.rs</code>.</sub></p>

---

| | |
|:-:|:-:|
| ![Daytime cumulus](docs/media/cumulus.jpg) | ![A sea of clouds seen from 4.5 km](docs/media/above_clouds.jpg) |
| **Raymarched cumulus** at 11:00, temporally resolved | **Above the deck**: the same clouds seen from 4.5 km |
| ![Evening sky with the sun behind clouds](docs/media/evening.jpg) | ![Moonlit night with stars](docs/media/moon.jpg) |
| **Evening**: Bevy's `Atmosphere` sky with dust | **Night**: the moon, stars and exposure follow the clock |
| ![A storm cell at dusk with a lightning bolt](docs/media/lightning.jpg) | ![A storm cell with a rain shaft](docs/media/storm_cell.jpg) |
| **Lightning**: branched channels, a flash light, strike and thunder messages | **Storm cells** with rain shafts and a gust front |

## What's in the box

- 🕐 **Clock**: one clock drives the sun, moon, stars and exposure. Latitude and season are config values.
- ☁️ **Volumetric clouds**: raymarched in the style of Horizon Zero Dawn, with a temporal resolve, cloud shadows on the ground, towers, cloud streets along the wind and distant and screen-edge LODs.
- 🌫️ **Ground fog that follows the terrain**: it forms from the air's dew point, pools in valleys and lifts and burns off as the day warms.
- 🌧️ **Rain and snow on the GPU**: streaks, splashes and flakes. Surfaces get wet and snow-covered, and nothing falls under a `Shelter`.
- ⛈️ **Storms**: cells with a lifecycle that drift with the wind, bring rain shafts and darken the sky. A "Storm now" button calls one up.
- ⚡ **Lightning**: branched channels and return strokes. A flash lights the scene, and `LightningStrike` and `Thunder` messages go to your game.
- 🌡️ **Air and climate**: a temperature field (sun, season, cloud cover) with humidity, a freezing level and a snow line. A paintable climate map sets what each place is like.
- ⛰️ **Orographic weather**: wind over terrain makes rain and cloud (Smith and Barstad 2004). Opt-in: clouds climb the windward slope and touch it, and the lee clears in a foehn gap.
- 🗺️ **A weather map**: paint coverage and precipitation into a PNG. The map moves with the wind and wraps around.
- 🌬️ **Wind and audio**: wind with gusts, plus a mapping from weather to wind and rain sound levels for your audio code.
- 🎛️ **A weather panel**: a mouse-driven panel to change any of it live.

## Quick start

```toml
[dependencies]
nephthene = { git = "https://github.com/nippongun/Nephthene" }
```

```rust
use bevy::prelude::*;
use nephthene::{Config, NephthenePlugin, NephtheneSun};

app.add_plugins(NephthenePlugin::default());                    // defaults
app.add_plugins(NephthenePlugin::new(Config::load(path)?));     // or from JSON

// Your scene: a camera with AtmosphereSettings (add Exposure / DistanceFog to have them driven)
// and one DirectionalLight marked NephtheneSun.
commands.spawn((DirectionalLight::default(), NephtheneSun));
```

Nephthene draws the weather and publishes its state. It writes to none of your materials:

| read this | to get |
|---|---|
| `Weather` | hour, wind, local coverage and precipitation, the air at the camera |
| `Surfaces` | wetness and snow at any (x, z), for your own ground shader ([`examples/sky.rs`](examples/sky.rs) has a worked one) |
| `RainState`, `Storms`, `Flashes` | rain, storm cells, lightning |
| `LightningStrike`, `Thunder` | messages for your gameplay and audio |

Insert `Ground(HeightGrid)` for rain and fog that follow the terrain, and mark roof meshes `Shelter`. Order your systems against `NephtheneSet::{Tick, Drive}`.

## Take only what you need

Every part is a module. A module you leave out is never built: no systems, no render passes, no textures. The sky (clock, sun,
moon, stars, exposure, the `Weather` resource) is always there.

```rust
use nephthene::{Config, Module, NephthenePlugin};

// Everything.
app.add_plugins(NephthenePlugin::default());

// A sky with clouds and nothing else.
app.add_plugins(NephthenePlugin::default().only(&[Module::Clouds]));

// Everything but the ground fog and the god rays.
app.add_plugins(NephthenePlugin::default().without(Module::GroundFog).without(Module::Rays));

// A ready-made look.
app.add_plugins(NephthenePlugin::new(Config::preset("fair_cumulus").unwrap()));
```

| module | draws | publishes |
|---|---|---|
| *(sky, always)* | sun, moon, stars, exposure through Bevy's `Atmosphere` | `Weather` (hour, wind, coverage, air) |
| `Clouds` | volumetric clouds, cloud shadows, the high cirrus layer, rain shafts under raining cloud | `CloudParams` |
| `Rain` | rain and snow streaks, splashes, wet and snowy ground | `RainState`, `Surfaces` |
| `Storms` | storm cells with rain shafts (`Lightning` needs it) | `Storms` |
| `Lightning` | channels and flashes | `Flashes`, `LightningStrike`, `Thunder` (read these messages only when you build `Lightning`) |
| `GroundFog` | terrain-following radiation fog | `FogState` |
| `Rays` | screen-space god rays | |
| `Orographic` | rain and cloud from wind over terrain | `Orographic` |
| `Panel` | the live weather panel (feature `panel`) | |

Read a module's resources as `Option<Res<..>>` if your app may run without it. Per-module GPU costs are not measured yet (docs/bugs.md).

### Presets

`Config::preset(name)` returns the default config with a look merged over it; `nephthene::core::presets::PRESETS` lists them.
Presets are plain partial JSON (in [`crates/nephthene_core/presets/`](crates/nephthene_core/presets/)), so a preset is also a
starting point for your own file.

| preset | look |
|---|---|
| `fair_cumulus` | separate fair-weather cumulus, warm light, deep blue sky (afternoon; try hour 17) |
| `fair_cumulus_dusk` | the same field at sunset: orange clouds, horizon glow (try hour 18.85) |

Try one without writing code: `cargo run --release --example sky -- --preset fair_cumulus --hour 17`, and leave modules out with
`--without ground_fog,rays`.

## Try it

```sh
cargo run --release --example sky                     # fly around (mouse + WASD/QE, ` opens the panel)
cargo run --release --example sky -- --mountains --pose mtn_high
cargo run --release --example sky -- --terrain --pose fog_valley
```

Render a still without opening a window:

```sh
cargo run --release --example sky -- --shot fog_valley --terrain --hour 6.2 \
  --set ground_fog.force=0.9 --size 1600x900 --out shots
```

`--set any.config.path=<json>` overrides any value, and `--print-config` prints all of them. The poses are in [`examples/poses.json`](examples/poses.json) and every flag is listed at the top of [`examples/sky.rs`](examples/sky.rs).

## One config, about 250 values

`Config` ([`crates/nephthene_core/src/config.rs`](crates/nephthene_core/src/config.rs)) is a single serde struct. Every field has a default, so a JSON file names only what it changes:

```json
{ "clock": { "start_hour": 6.0 }, "clouds": { "coverage_override": 0.5 }, "storms": { "summon_at_start": true } }
```

No look value is hard-coded in a shader. Each one is a uniform fed from `Config`, so a designer or an agent can change any of them without reading Rust. The full reference is [`config.reference.json`](config.reference.json).

<details>
<summary>All config sections</summary>

| section | covers |
|---|---|
| `clock`, `exposure`, `daylight_ev100`, `ambient_day_brightness`, `fog_brightness` | time of day, latitude, exposure curve, ambient |
| `fog`, `moon`, `stars`, `sky`, `wind` | dust fog, moon, star field, Mie dust medium, `sky.ground_albedo` (the terrain colour: cloud undersides take it), `sky.msaa_fix`, wind and gusts |
| `map` | the weather map: world offset, built-in procedural map (a sine swell, or a tileable noise field with `default_noise`), advection with the wind, wrap, cover cycle. See [`docs/weather_map.md`](docs/weather_map.md) |
| `air` | temperature field, dew point, humidity, lapse rates, freezing level, snow line, precipitation type. See [`docs/air.md`](docs/air.md) |
| `climate` | a climate map fixed to the world (temperature, humidity, ground snow, wetness). See [`docs/climate.md`](docs/climate.md) |
| `orographic` | rain and cloud from wind over terrain (CPU, off by default). See [`docs/orographic.md`](docs/orographic.md) |
| `clouds` (+ `look`, `noise`, `formation`, `edge_lod`, `far_lod`, `poster`, `layer_cycle`, `high`) | layer heights (by season and hour with `layer_cycle`), march, light, render scale, shadow cookies (near and far), towers, LODs, look knobs (`ms_*`, `edge_gain`, `base_erode`, `billow_tile_m`, `phase_*`, ...), the high cirrus / altocumulus layer, poster silhouettes. Example looks: [`crates/nephthene_core/presets/`](crates/nephthene_core/presets/) |
| `resolve` | temporal resolve: reject gain, jitter, upsampling |
| `shafts`, `rays` | rain shafts, screen-space god rays |
| `ground_fog` | formation, burn-off, valley pooling, mist, optics, bake and march. See [`docs/fog.md`](docs/fog.md) |
| `rain` | streaks, splashes, drop kinematics, wetness, snow cover, rain light, `rain.capture` (off by default: a top-down depth capture so rain stops under any opaque geometry, not only `Shelter` meshes) |
| `storms` (+ `render`, `fx`, `lightning`) | timetable, cell shape, coupling to rain and sky, summoning, lightning |
| `audio` | wind and rain sound mapping (the plugin plays no sound) |
| `sim` | smoothing, `panel_open` |

</details>

## Tested like a renderer should be

Visual features are hard to test, so Nephthene uses **gates**. A gate renders headless shots, measures the pixels (lines, blocks, speckle, contrast, cost in ms) and checks the result against a budget with a stated reason.

The point is that **every gate has a red arm**: a config switch that brings the bug back. The gate has to fail with the switch on and pass with it off, which proves it can catch the bug at all. There are about 75 of them, from "clouds meet a ridge without 8 px steps" to "nothing falls indoors".

```sh
cargo test --release                                  # core tests, golden stills, metric self-test
cargo test --release --test clouds -- --ignored --nocapture --test-threads=1   # one GPU gate suite
```

<details>
<summary>Every gate suite</summary>

All of these are headless. Run each with `cargo test --release --test <suite> -- --ignored --nocapture --test-threads=1`.

| suite | gates |
|---|---|
| `clouds` | G7-G14, G39: temporal stability, ridge steps, speckle (a few minutes of GPU time) |
| `fog` | G15-G21, G34-G36: terrain fog, mountain shadow, god rays |
| `lightning` | G23-G24, G30: the channel reads as a line, the flash lights the ground |
| `storms` | G25-G26, G32, G86, G90: a storm overhead rains on the camera, rain shafts under a storm, no strip under distant storms, soft shaft sides under a storm and under ordinary raining cloud |
| `snow`, `snow_cover` | G27, G29: flakes in cold air, snow on the ground |
| `lightning` | G23-G24, G30, G88: the channel reads as a line, the flash lights the ground, its cloud lights by day |
| `storms` | G25-G26, G32: a storm overhead rains on the camera, rain shafts under a storm, no strip under distant storms |
| `snow`, `snow_cover` | G27, G89, G29: flakes in cold air, snowfall reads from the ground and from 30 m up, snow on the ground |
| `cookie` | G38: the cloud shadow moves every frame and has soft edges |
| `far_lod`, `edge_lod` | G40, G33: the LODs change little and only where they should; G87 (tests/clouds.rs): far_lod clouds meet a ridge without 8 px blocks (build the example first) |
| `formation`, `skip_empty`, `coverage` | G44, G46-G47, G51-G52, G73-G75: cloud streets, ambient occlusion, the early return changes no pixel, coverage seen from below, cover cycle, column taper |
| `look` | G48-G50, G53-G58, G60-G64, G67-G72, G76: look knobs, silver lining, dark undersides, ripple bands, opaque sun disc, neutral bases, mips, high layer, far shadows |
| `look_ref` | G77, G78, G80, G82: light-march detail, billows at their own scale, ground albedo on cloud undersides, visibility cones |
| `fog_resize` | G81: a camera that loses its atmosphere and is resized does not crash the fog |
| `poster`, `rays_bars` | G45, G79: the poster silhouette does not crawl; no god-ray bars across sunlit clouds |
| `rays_room`, `glass`, `indoor_air` | G41-G43: indoor scenes, the sun next to opaque walls, glass |
| `shelter` | G28: nothing falls under a roof |
| `rain_capture` | G83: rain stops under unmarked geometry |
| `sky_gates`, `weather`, `orographic`, `panel_scroll` | G1-G2, G22, G31, G37, G91, G92: sky, weather map, orographic rain, the lee's foehn gap and cloud touching a slope, panel scrolling |
| `cost` | ms budgets for each feature switch |

Goldens live in `tests/golden/` (Apple Silicon / Metal). After an approved look change, regenerate them with `NEPHTHENE_UPDATE_GOLDEN=1 cargo test --release --test golden golden_cloud_sky`. The Python metric tools are described in [`tools/README.md`](tools/README.md).

</details>

## Layout

| crate | what |
|---|---|
| [`nephthene_core`](crates/nephthene_core) | Pure Rust with no Bevy dependency: `Config`, clock, sun and moon, wind, weather map, air, fog, rain, storm timetable, audio mapping. Unit tested. |
| `nephthene` | The Bevy plugin: render passes, embedded WGSL shaders in [`src/shaders`](src/shaders), systems and the panel. |

## Status

Nephthene is early. It works and it is tested, but **the defaults are untuned**: every look value is a starting point. The aim is a complete weather system you can direct, and [`docs/roadmap.md`](docs/roadmap.md) tracks it as a 25-row scoreboard. Known bugs are in [`docs/bugs.md`](docs/bugs.md) and design decisions in [`docs/decisions.md`](docs/decisions.md).

Requirements: Bevy 0.20, Rust 1.97 (pinned in `rust-toolchain.toml`) and a GPU. Linux also needs the usual Bevy system packages (alsa, udev, wayland or x11). `sky.msaa_fix` swaps in a per-sample copy of Bevy's `render_sky.wesl`, and guard tests in `src/sky/msaa.rs` fail if Bevy changes that file.

## License

Dual-licensed under MIT or Apache-2.0, at your option.
