# Orographic clouds: why the film's clouds pass through the ridge and rain on the lee

Question (owner, from the orographic-rain clip: westerly 12 m/s, camera on the east, lee side looking west at a 2.8 km ridge,
`clouds.wind_scale` 10): the clouds drift in from behind the ridge and pass through the mountain instead of meeting it, and it rains
on the side facing the camera. Is that supposed to happen? **No.**

## What real orographic weather does

Air forced up the windward slope cools; above its lifting condensation level it condenses, so cloud forms and thickens on the
windward slope and caps the crest (a cap or banner cloud hugging the slope), and it rains there. Past the crest the air sinks and
warms adiabatically, so the cloud evaporates: a clear foehn gap over the lee, bounded by a sharp "foehn wall" standing over the
crest. Cloud never cuts into rock: its base follows the rising ground.

## What is modelled today (main 50e99aa)

- **The cloud layer** is a fixed altitude band, `clouds.bottom_m`..`top_m` above sea level (1500-6000 m). Its noise drifts straight
  with the wind (`u.wind` = minus the drift, `clouds.wind_scale` x the wind, so x10 in the clip). The density lookup
  (`clouds_common.wesl` `density2_at`) knows nothing of the ground: the height fraction in the profile is measured from the fixed
  base.
- **The terrain** only ends the march: with `clouds.over_terrain` the eye ray stops at the first sample below the height grid
  (`clouds_march.wesl`, `ground_y`). Cloud inside the rock is simply not seen; the cloud outside it is drawn at full density up to
  the sample before the rock, so a slope that rises into the layer cuts it like a knife.
- **The orographic tile** (`nephthene_core::orographic`, Smith and Barstad 2004, one FFT) is baked on the CPU around the camera
  (128 x 200 m = 25.6 km, centred on the camera) for the mean wind and the air there, and fixed to the terrain. It holds the cloud
  source rate (R, cover) and the precipitation (G). `map_sample` adds the cover to the map's coverage over the whole column (and to
  the cloud type with `type_weight`) and takes the larger precipitation. Nothing in it changes where in the column the cloud is.

## What is not modelled

- No terrain-following base: a slope does not lift the cloud, it only hides the part of the layer inside it.
- No subsidence: the theory's lee descent (negative uplift) is clipped to 0 and thrown away, so the lee keeps all of the map's cloud;
  nothing dries it.
- No contact: the density does not fade toward the ground, so the cut where the march enters the rock is a hard edge.

## Why the film looks the way it does

1. **Clouds through the rock.** The layer's noise drifts with the wind at 10x (120 m/s) straight across the ridge; the rock only
   hides the part of each cloud inside it. In a timelapse a cloud body sweeps in from behind the crest and slides down over the
   near slopes with its lower part sliced off by the terrain, so it reads as passing through the mountain. The orographic cover does
   not move (fixed to the terrain), so it only makes the clouds denser where they cross the windward slope, never makes them meet it.
2. **Rain on the lee (camera side).** Not a sign or axis error: the wind convention is right (from 260 deg = toward +x, east; the
   tile's axes are gated both ways) and the camera is on the lee. The rain lands there because of the theory's fallout delays:
   tau_c = tau_f = 1000 s carry the condensate U x tau = 12 km each downwind. Measured on `--mountains` with the clip's air (31 C,
   dew 20.4 C) and wind, along z = 1.7 km: cover 1.0 from 1 km before the crest to 1 km past it, but precipitation 0.13 at 1 km
   before the crest, 0.33 at the crest, **0.60-0.62 at 1-2 km past it and 0.27 at 4 km past it** (tile centred on the clip's camera).
   The rain falls on the lee slope facing the camera, under the clouds that drift there. With the tile centred on the camera on the
   lee, the windward slope west of x = -5.2 km is also outside the tile, and the tile's cut edge (heights against the zero-padded
   mean) adds a spurious uplift at its west edge.
3. **Nothing clears the lee.** The descent past the crest (the uplift term's negative half) is 1.0 on that scale from the crest to
   5 km downwind in the same profile, but it was discarded, so the map's and the drifted cloud stay on the lee.

## What was built (all off by default; defaults pixel-identical: golden 0.000/255, G87 numbers unchanged)

- `orographic.lee_dry` (tile B channel = descent, `OroOut::descent`): the cover and the tile's precipitation are multiplied by
  1 - lee_dry x descent, in `map_sample` (march, shadow, shafts) and in `orographic::combine` (the CPU weather). The lee clears and
  the spill-over rain evaporates in the sinking air; the windward side (descent 0) is untouched. Core gate
  `the_lee_dries_where_the_air_sinks`; render gate G91.
- `clouds.terrain_lift` (march only, `density2_shell`): the local base is bottom + lift x (ground - bottom) where the ground rises
  above the base; the cloud type's profile restarts there, so cloud climbs the slope and caps the crest. One bilinear ground read
  (4 texel loads) per density call, only when on.
- `clouds.terrain_skirt_m` (march only): density x smoothstep(0, skirt, altitude - ground), so cloud touches the slope instead of
  ending in a cut. Same ground read. Render gate G92 (debug probe 7, terrain contact).
- Debug probes 7 (terrain contact) and 8 (alpha drawn over the terrain too), poses `oro_film` (the clip's view reproduced on
  `--mountains`: east of the crest, looking WSW), `oro_windward` and `oro_down` (5 km over the crest, straight down, west left).

Measured (lavapipe, `oro_down`, the clip's weather): G91 windward / lee alpha on 0.704 / 0.013 (ratio 0.018, budget <= 0.1), red
arm `lee_dry` 0: 0.704 / 0.167 (0.237); G92 share of the frame where cloud meets rock at > 5 % density: skirt 0.000 %, lift
0.000 %, red arm (both off) 0.978 % (budget <= 0.1 %).

## Limits

- The descent comes from the LCL-clipped terrain, like the cover: lee slopes below the lifting condensation level get no descent.
- Lift and skirt are in the eye and light marches only; the shadow cookie and the shafts still see the flat layer (their density
  has no ground read), and the lift's base uses the flat grid height against the sphere altitude (about 30 m apart at 20 km).
- The tile is still centred on the camera (25.6 km): a camera more than about 12 km from the crest sees no cap and no foehn gap, and
  the tile's edge can add a spurious uplift (precipitation, descent) where it cuts the range. A tile anchored on the terrain, or a
  larger one, is the upgrade.
- The fallout delays are unchanged (the theory's spill-over); with `lee_dry` the spilled rain is dried in the descent, which is a
  look choice, not part of Smith and Barstad.
- With `terrain_lift`, the cloud's lighting (sun march height fraction, sky/ground ambient weight) still uses the flat layer's height while
  its shape uses the lifted base: a lifted base gets the light of a sample partway up a flat cloud (lighter than its shape suggests; not
  visible in the oro_* shots). Tower mode (`clouds.tower_depth_m`) ignores the lift; only the skirt applies there.
- The clip's `clouds.wind_scale` 10 makes the layer's noise outrun the 12 m/s the tile was baked for; the cloud bodies still sweep
  across, and only the cover where they may exist follows the terrain.
