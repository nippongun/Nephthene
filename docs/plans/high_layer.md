# High cloud layer (`clouds.high`)

Research item 8 of docs/research/clouds_quality.md (Hogfeldt 2016; Bauer 2019). A thin sheet above the cumulus: parallax and depth, since
it drifts and shifts against the cumulus when the camera moves. Off by default; with it off the pixels are those before it.

## Geometry
One 2D tileable texture, 512x512 Rg8, built at startup from the stdlib (`nephthene_core::high_layer::field`), sampled on a spherical shell at
`alt_m` through the planet-centred ray, at the world xz of the hit plus the drift. Two fields in one texture, each rank-equalised so
coverage c covers a fraction c:
- R, cirrus: the position is warped by a slow value-noise vector (0.06 of the tile), then 5 octaves of tileable value noise from 8 cells (finer
  than the first version's 4), 60% fractal plus 40% of a ridged copy (1 - |2v - 1|: thin bright creases). The shader stretches it by `stretch`
  (default 8) along the wind (`street_dir`, the same unit mean wind the cloud streets use) and scales it across the wind by `streak_width` (default 0.5,
  below 1 = thinner streaks), so the grain comes out as long fibres with ragged, forking ends. Both are linear maps of a repeating texture: no seam.
- G, altocumulus: soft domes (a smoothstep of the Worley distance, radius 1.1 cell: flat top, no spike) at 16 and 28 cells that a slow noise swaps
  between patch by patch, on a warped position; a 12-row ripple (50%, wandering) gives the mackerel rows, and a 24 / 48-cell value noise wobbles
  each cell's outline and gaps the rows. The first version was inverted Worley, a cone with a spiked peak, in one cell size: it read as polka dots.
`mode` mixes them (0 cirrus .. 1 altocumulus); the stretch fades to none toward mode 1. `tile_m` is the period; `coverage` thresholds the
field's top share; the density ramps in over `edge_soft` (default 0.9) of that share, so the ends of a streak and the rim of a cell thin out softly.

## Light
Single scattering with the cumulus's phase (`phase`, the dual lobe, so the silver rim toward the sun is the cumulus's): the sun's and
moon's colour times the transmittance LUT at the shell, times the layer's own `gain` (default 1; the cumulus's `light_gain`, set for thick cloud, is not used: with it, at 8, the sheet clipped to pure white), plus half the sky ambient (mean of 5 up-taps of the sky-view LUT, as the
cumulus takes it) times `ambient_scale`. Times the sheet's opacity 1 - exp(-od), od = `optical_depth` x field / cos(zenith) (floor 0.1), times
the air between eye and shell (`air_segment`), times exposure. Rays that meet the ground, and an eye above the shell, get nothing.

## Composite
In `clouds_composite.wesl`, at full resolution, with no march jitter and no history: `rgb = cumulus + (1 - alpha) x high`, alpha the cumulus's
resolved opacity (after `opaque_alpha`). The composite's depth is the far plane where there is no cumulus, so the sheet only draws on the sky,
and terrain in front hides it. It is not in the march: adding the call there changed the march's compiled code and moved 191 pixels by one
level with the knob off; the composite keeps the off pixels bit-identical. The sky behind is not dimmed by the sheet (additive); at the
default optical depth 0.3 that is under a quarter of the light of a sheet the sky already shows.

## Motion
The cumulus's drift (`clouds.wind_scale` x the wind, frozen in headless shots) times `high.wind_scale`: another speed. Same wind direction.

## Shadows
None, on the ground or the cumulus. `ponytail:` in `high_layer` (clouds_composite.wesl). Upgrade: write the sheet's opacity into the shadow
cookie (clouds_shadow.wesl) and read it in the cumulus's light march (`body_light`).

## Knobs (all live, `clouds.high.*`)
`enabled` false, `alt_m` 9000, `tile_m` 30000, `coverage` 0.3, `optical_depth` 0.3, `wind_scale` 1.0, `mode` 0, `stretch` 8, `gain` 1, `streak_width` 0.5,
`edge_soft` 0.9. Untuned (the layer is off, so changing them keeps the default pixels). Uniform fields at
the tail of `CloudGpu` / `Clouds` (`high_on` .. `high_soft`); the tile is composite binding 5, its repeating sampler binding 6.

## Gates (tests/look.rs)
- G67: blue-gap pixels above 30 deg (sky_up 12 h, coverage 0.4) change with the layer on by more than three times the jitter-pattern floor.
  Red arms: `enabled=false` (floor only), and enabled with coverage 0 (0 differing pixels).
- G68: parallax. Poses parallax_a / parallax_b (camera 2 km east). The cumulus cannot be correlated (its shift runs past the frame; correlation
  0.04), so the sheet's measured shift is held to the height: it matches the pinhole prediction for 9 km and is smaller than the prediction
  for the cumulus top (6 km). Red arm: the sheet at 4.5 km.
- Cost gate owed: `cost_clouds_look_knobs` with the layer on (not run; shared machine). The layer is a texture tap, a LUT tap per light and 5 sky-view taps per pixel in the composite.
- G71: clipping. Preset E without its high layer against E with it (mode 0 and 1; sky_up 12 h and sky_west 17.6 h, coverage 0.4, 960x540, `gain` 0.1, a
  host's pick): pixels with a channel >= 254 outside the sun's window must not exceed the layer-off count of the same pattern plus the floor (spread of the
  layer-off count over three jitter patterns; it is 0). Measured: 0 clipped px off and on in all four cases. Red arm: `gain` 8 (the old cumulus
  `light_gain`): 16570 / 15522 px at sky_up, 6283 / 7679 at sky_west. At `gain` 1 the sheet clips near the sun (1239 / 572 px at sky_up, 331 / 507 at
  sky_west, 960x540): the sun's forward lobe over a thin sheet is large, so a host sets `gain` well under 1 for a white-and-black look.

## Look (shots/high2/, 1600x900, E, coverage 0.4)
Cirrus (mode 0, the defaults): fibres 6-30 px wide and 200-600 px long, all one direction (the wind), forking and thinning to nothing at the ends; at
sky_up the bundle near the sun is brighter (the forward lobe) and the outer streaks are 10-20 levels over the blue. Altocumulus (mode 1): soft ovals
30-110 px across (larger overhead, smaller toward the horizon by perspective), edges ramping over 10-20 px, merging into clusters and rows; no spikes.
