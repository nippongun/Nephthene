# Plan: rain stops under any geometry (branch `rain/capture`, from main 9b4bbe2)

Today rain, snow and splashes stop only under meshes the host marks `Shelter`, as their world bounding boxes (a roof grid,
`src/rain.rs` `Roofs`, rain.wesl `shelter_h`). Trees, arches, sloped roofs and unmarked buildings let rain through. Idea (Blueprint
Bin, "Heightmap Colliding GPU Rain", ektogamat/threejs-conference, MIT; ideas only, written fresh): a camera above the viewer looks
straight down, its depth gives the highest opaque surface per texel, and the rain shader lands precipitation on it.

Design (off by default: `rain.capture` false keeps today's pixels and the box shelter):
- Config `rain.capture` (bool), `capture_m` (square span, m, centred on the camera, snapped to whole texels so it does not swim),
  `capture_px` (texture side), `capture_every` (frames between captures), `capture_height_m` (camera height above the view camera; the
  far plane reaches the ground below). Untuned defaults, e.g. 128 m, 512 px, 4 frames, 300 m.
- A main-world orthographic `Camera3d` looking down (-Y), `DepthPrepass`, its own small colour target, active only on capture frames,
  no tonemapping or post, no `AtmosphereSettings` (so the cloud, fog and sky passes skip it). Transparent rain quads do not write depth,
  so they never occlude themselves.
- Render world: after the capture camera's prepass, a small pass converts its prepass depth to world height (inverse projection; height
  = camera y + view z) into an R32Float texture; no geometry = NO_ROOF.
- Rain material gains binding 3 (the capture texture) and uniform fields (min corner, span, size, on). rain.wesl `floor_h` = max(ground,
  shelter box grid, capture height). `rain.ignore_shelter` test switch keeps working.
- Not in this slice: wetness and snow cover on the CPU (`Surfaces`) still use the box grid (a GPU readback would be needed).

Gate (red arm): the example's `--canopy` spawns an UNMARKED slab (no `Shelter`) over the camera; streak pixels seen under it with
`rain.capture` true stay under a budget, and with false (the red arm) rain falls under it. G28 (marked roof) stays green both ways.
Cost: `cost_rain_capture` with a budget. Same pixels with the switch off.
