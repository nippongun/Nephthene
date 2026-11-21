# High cloud layer (`clouds.high`)

Research item 8 of docs/research/clouds_quality.md (Hogfeldt 2016; Bauer 2019). A thin sheet above the cumulus: parallax and depth, since
it drifts and shifts against the cumulus when the camera moves. Off by default; with it off the pixels are those before it.

## Geometry
One 2D tileable texture, 512x512 Rg8, built at startup from the stdlib (`nephthene_core::high_layer::field`), sampled on a spherical shell at
`alt_m` through the planet-centred ray, at the world xz of the hit plus the drift. Two fields in one texture, each rank-equalised so
coverage c covers a fraction c:
- R, cirrus: 5 octaves of tileable value noise from 4 cells. The shader stretches it by `stretch` along the wind (`street_dir`, the same
  unit mean wind the cloud streets use) so its blobs become streaks. The stretch is a linear map of a repeating texture: no seam.
- G, altocumulus: inverted Worley, 16 and 32 cells (0.7 / 0.3), cells of 1.9 and 0.9 km at the default tile.
`mode` mixes them (0 cirrus .. 1 altocumulus); the stretch fades to none toward mode 1. `tile_m` is the period; `coverage` thresholds the
field's top share, a ramp 0.5 of the field wide for a crisp edge.

## Light
Single scattering with the cumulus's phase (`phase`, the dual lobe, so the silver rim toward the sun is the cumulus's): the sun's and
moon's colour times the transmittance LUT at the shell, times `light_gain`, plus half the sky ambient (mean of 5 up-taps of the sky-view LUT, as the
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
`enabled` false, `alt_m` 9000, `tile_m` 30000, `coverage` 0.3, `optical_depth` 0.3, `wind_scale` 1.0, `mode` 0, `stretch` 4. Untuned. Uniform fields at
the tail of `CloudGpu` / `Clouds` (`high_on` .. `high_stretch`); the tile is composite binding 5, its repeating sampler binding 6.

## Gates (tests/look.rs)
- G67: blue-gap pixels above 30 deg (sky_up 12 h, coverage 0.4) change with the layer on by more than three times the jitter-pattern floor.
  Red arms: `enabled=false` (floor only), and enabled with coverage 0 (0 differing pixels).
- G68: parallax. Poses parallax_a / parallax_b (camera 2 km east). The cumulus cannot be correlated (its shift runs past the frame; correlation
  0.04), so the sheet's measured shift is held to the height: it matches the pinhole prediction for 9 km and is smaller than the prediction
  for the cumulus top (6 km). Red arm: the sheet at 4.5 km.
- Cost gate owed: `cost_clouds_look_knobs` with the layer on (not run; shared machine). The layer is a texture tap, a LUT tap per light and 5 sky-view taps per pixel in the composite.
