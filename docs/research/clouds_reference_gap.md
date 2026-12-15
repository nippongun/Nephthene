# Clouds against two reference shots: what was wrong, what was right, what changed

2026-12-07. Reference: two desert game screenshots (camera on the ground, looking at the horizon; afternoon, and sunset toward the
sun). Measured on main 992c356 (the cloud overhaul plus #38-#45), then on `clouds/reference-look`. Shots 1600x900, `--settle 200`,
storms and ground fog off. Read by the author and by Gemini 4 Hydrogen and Neon (the `look` tool, `agy`), independently.
WeatherMaker (`~/Downloads/WeatherMaker`, source read; its preset assets are binary) was mined for heuristics.

## 1. Reference, in pixels

Separate fair-weather cumulus with blue gaps, big overhead, hundreds of small ones stacked to the horizon; flat level bases; crisp
cauliflower edges with small detached wisps; warm cream lit faces over warm taupe shadows (afternoon); orange / coral clouds,
mauve shade, a warm horizon glow and a darker blue zenith (sunset); soft fibrous cirrus fanning near the sun.

## 2. Main against it (preset F-lite, `docs/plans/cloud_look_4.md`)

| Gap | Evidence | Cause | Status on this branch |
|---|---|---|---|
| Smooth clay-like lobes, no cauliflower | Both models, every arm | Bump size tied to cloud size (base erosion uses the base taps' own Worley); detail erosion only nibbles the thin edge | `clouds.look.billow_tile_m` (billows at their own scale, faded out at the base: flat bases), G78 green; `detail_strength` 1.4 in the preset |
| Layout: one swell, grid rhythm | sine product map, 64 px over 200 km | `WeatherMap::procedural` | `map.default_noise*`: tileable rank-equalised fBm with warp; unit tests with a red arm |
| Near-black bases (F-lite) | darkest 5 % red 18-27 | `ambient_scale` 0.3, `light_gain` 8 | preset values: `ambient_scale` 1.3, `light_gain` 6, `ms_fill` 0.5 |
| Cool shadows (reference: warm taupe) | Hydrogen and Neon, first gap after shape | ground bounce from Bevy's grey `Atmosphere::earth` albedo | `sky.ground_albedo` (host's terrain colour), G80 |
| Sunset not orange, horizon clipped white | sky_west 18.3 h: sun at 8 deg | wrong hour (the reference sun is at the horizon), thin Mie, bright exposure | preset: 18.85 h (sun 2 deg), `sky.mie_scattering` 4e-5, exposure +1 EV at low sun |
| Hard orange bars across clouds at sunset | F-lite, sky_west 18.3 h | god-ray pass treats sunlit cloud bodies as sources | branch `fix/rays-low-sun`: `rays.cloud_block`, G79 |
| Cirrus reads as scratches and hooks | strand mode 0, gain 0.1 or 0.05 | the strand look at these settings | open (docs/bugs.md); presets leave the high layer off |
| Light march never sees the bumps | `clouds.look.light_detail_samples` 2: direct-light high-pass +3 % (G77 red) | the detail erosion barely changes density inside the body | kept as an off setting, logged |

Right, and kept: the curved layer reaching 90 km, aerial perspective from the sky LUTs (physically better than WeatherMaker, whose
aerial-perspective lookups are commented out), sun colour from the transmittance LUT, the overhaul's look knobs, mips and far LOD.

## 3. WeatherMaker heuristics: used, and not

Used: the coverage remap with a strongly thresholded, warped fBm weather field (`Remap(noise, 1 - coverage, 1, 0, 1)`, coverage noise
with domain warp); shape erosion by Worley fbm at its own frequency; detail stronger on top than at the base (our fade-in keeps flat
bases). Not needed: flat high planes (main has `clouds.high`), the SDF skip (main measured no gain), blue noise (main measured null),
the heuristic horizon fade (our aerial perspective does it physically). Not tried yet: WeatherMaker's back-lobe-heavy phase (weights 0.2 /
1.0) and its "roundness" ambient occlusion from the height profile.

## 4. Presets (`crates/nephthene_core/presets/`, not defaults)

`fair_cumulus.json` (afternoon, try `--hour 17`) and `fair_cumulus_dusk.json` (try `--hour 18.85`; turn rays off until
`rays.cloud_block` lands). Use: `cargo run --release --example sky -- --config crates/nephthene_core/presets/fair_cumulus.json --hour 17`.
Both are F-lite plus the field layout, the billows, softer and warmer shading, and the high layer off; the afternoon one also darkens
exposure by 0.7 EV above 6 deg of sun (deeper blue sky) and keeps detail in the far steps. Untuned art values; the owner edits them.

Gemini read (both models, independently; before = main's defaults, after = the presets, 0-10 closeness to the reference):
afternoon 2 -> 4.5-5, sunset 1.5 -> 3.5-4.5. Both: moved toward the reference (separate cumulus, warm lit faces, sunset palette).
Remaining, ranked by both: (1) sky colour: paler than the reference's deep slate blue and warm ochre horizon (the reference is graded);
(2) shapes still blobby, few flat bases, few distant rows; (3) sunset undersides too dark brown (backlit, ambient barely changes
them: `ambient_scale` 1.3 -> 2 moved them little); grain in the shade and a speckled far band.
