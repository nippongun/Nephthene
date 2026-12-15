# Plan: a showcase film that sells Nephthene (branch `showcase`, from main 32f38f1)

The owner's verdict on the first promo: a sky timelapse over a flat grey plane does not sell it. Nothing shows the landscape, rain,
snow, orographic rain, fog in valleys, storms moving over terrain. The example scene is a test harness, not a place.

Goal: `examples/showcase.rs`, a self-contained, asset-free place (procedural terrain, materials and props; no downloaded assets, no
game-specific names) that shows every module doing its job in context, plus a director that scripts the weather and the camera over
a day, rendered headless into clips and cut into a ~45-60 s film.

The place (one map, ~24 km square, procedural, deterministic):
- A mountain ridge across the prevailing westerly (orographic cloud and rain on the windward side, a dry lee), peaks above the snow
  line, a broad valley with a river or lake below, rolling foothills.
- Ground material from slope and height (meadow, forest floor, scree and rock, snow above the snow line) with macro noise so it never
  reads flat; Nephthene's `Surfaces` wetness and snow cover on top (the example's surface shader shows how).
- Trees: simple instanced conifers on gentle slopes below a treeline (thousands, cheap meshes); they also catch rain with `rain.capture`.
- Water: a lake plane, glossy, darkened and rougher under rain.

Clips (each its own run: camera path keyframes + weather keyframes in a JSON file; 6-10 s at 30 fps):
1. Dawn: radiation fog pooled in the valley, god rays over the ridge, the fog lifting.
2. Build-up: cumulus growing over the ridge on the windward side (orographic), blue sky on the lee (timelapse).
3. Orographic rain: rain shafts hanging off the windward slope, a dry lee, camera on the valley floor.
4. Storm: a cell crossing the valley, dark base, soft rain veils, lightning, rain streaks and splashes near the camera, wet ground.
5. Snow: a cold front, snow falling on the peaks and the upper slopes going white, the snow line visible on the mountain.
6. Clearing to sunset: wet ground, low sun under the clouds, orange cumulus over the lake.

Rendering: frames with the fixed 60 Hz step and a frame kept every N updates so the temporal resolve keeps up; 1920x1080; ffmpeg cuts
with short crossfades and a title card. Each clip is judged by Gemini Neon (`~/.pi/agent/bin/look`, LOOK_MODELS=neon) as a phone viewer
before it goes in; anything it calls a rendering bug is fixed or the clip is reframed.

Rules: the library stays untouched unless a clip exposes a library bug (then: a separate fix with a gate, logged). The example is not a
test harness: it may tune looks freely (its own values), but must not change library defaults.
