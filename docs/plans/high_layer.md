# High cloud layer (`clouds.high`)

Research item 8 of docs/research/clouds_quality.md (Hogfeldt 2016; Bauer 2019). A thin sheet above the cumulus: parallax and depth, since
it drifts and shifts against the cumulus when the camera moves. Off by default; with it off the pixels are those before it.

## Geometry
One 2D tileable texture built at startup (`nephthene_core::high_layer::field_strands`, 2048x2048 Rg8, about 0.4 s in release), sampled on a spherical shell at
`alt_m` (mode 0) .. `alt_cells_m` (mode 1) through the planet-centred ray, at the world xz of the hit plus the drift plus `offset_m`. Two fields in one texture. Each
is rank-equalised over its material only (the texels that hold cloud; the rest are 0 = clear sky), so `coverage` c shows the brightest share c of the material, not a fraction c of the sky. Sizes are set for `tile_m` 60000
(`high_layer::TILE_M`, 29 m a texel) and scale with another `tile_m`; a 50 m strand is under two texels.
- R, cirrus (mode 0): patches of strands with clear sky between them (a 20 km and a 12 km value noise thresholded to about half the tile). Strands start in the patches, 2-10 km long
  (mean 5), 50-300 m wide (FWHM, mean 133), each a Gaussian-profile polyline that follows a slow angle field (a 20 km and a 9 km value noise, std 20 deg: the direction
  turns +-20-40 deg over 10-20 km) plus its own tilt (+-0.2 rad) and bend. 1-4 fibres per strand: the core, and thinner dimmer ones that start later and fan out toward the
  tail (frayed, ragged ends). 30% have a hook at the head (uncinus): the heading curls 115-170 deg over the last 1.5 km while the width swells to 1.8x (a comma). Brightness varies along each fibre
  (a 1.5 km value noise), and fades in and out at the ends. Strands are drawn with a max, so crossings stay thin.
- G, altocumulus (mode 1): rows of domed cells along the tile's y (across the wind), the rows wandering by up to 30% of their spacing; the cell diameter is 300-1000 m by row and x0.65-1.35 along it, a cell 1.0-1.4 x as wide across
  the row as along it, cells staggered at random, row spacing 1.1-1.5 and cell spacing 1.05-1.3 diameters (so a gap between cells), 5% dropped and the rest gated by a slow patch noise (clear gaps of 10 km),
  outlines wobbled by a 625 m noise. A dome is `1 - q` (a paraboloid) so the rank gives a gradient from rim to top.
The shader no longer stretches the field (`stretch` and `streak_width` act on the first version's field only). The first version's generator is kept behind `legacy_field` (startup; test red arm,
set `tile_m` 30000 with it): R a domain-warped fractal with a ridged term stretched by `stretch` along the wind and `streak_width` across, G soft Worley domes with a row ripple, each rank-equalised over the whole tile.
`mode` mixes the channels; `tile_m` is the period; the density ramps in over `edge_soft` (default 0.9) of the cloud part of the field.

## Cell shading
In the composite a second tap reads the cell field `shade_m` (150 m) toward the sun's horizontal direction. Where it is higher the point is on the side facing away from the sun; the share of the cloud part
`(g(p + shade_m) - g(p)) / coverage`, saturated, times `shade` (0.8) times `mode`, takes that share off the sun's light (`1 - shade`). The lit side keeps the sheet's light, so G71's clipping is unchanged. It shows as a darker
crescent on the cell's side away from the sun, strongest at the rim (the top of a dome is flat in the rank domain); with the sun overhead the direction is the horizontal part of a small vector, so it always has a side.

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

## Knobs (all live, `clouds.high.*`, except `legacy_field`: startup)
`enabled` false, `alt_m` 9000 (mode 0), `alt_cells_m` 5000 (mode 1; the shell is `alt_m + mode x (alt_cells_m - alt_m)`; `alt_m` alone with `legacy_field`), `tile_m` 60000 (was 30000), `coverage` 0.3, `optical_depth` 0.3,
`wind_scale` 1.0, `mode` 0, `stretch` 8 and `streak_width` 0.5 (`legacy_field` only), `gain` 1, `edge_soft` 0.9, `shade` 0.8, `shade_m` 150, `offset_m` [0, 0] (where in the tile the world origin falls: another offset is another sample
of the field), `legacy_field` false. Untuned (the layer is off, so changing them keeps the default pixels). Uniform fields at
the tail of `CloudGpu` / `Clouds` (`high_on` .. `high_offset`); the tile is composite binding 5, its repeating sampler binding 6.

## Gates (tests/look.rs)
- G67: blue-gap pixels above 30 deg (sky_up 12 h, coverage 0.4) change with the layer on by more than three times the jitter-pattern floor.
  Red arms: `enabled=false` (floor only), and enabled with coverage 0 (0 differing pixels).
- G68: parallax. Poses parallax_a / parallax_b (camera 2 km east). The cumulus cannot be correlated (its shift runs past the frame; correlation
  0.04), so the sheet's measured shift is held to the height: it matches the pinhole prediction for 9 km and is smaller than the prediction
  for the cumulus top (6 km). The gate shoots mode 1, so it sets `alt_cells_m` 9000. Red arm: the sheet at 4.5 km (`alt_cells_m` 4500). Measured with the cell field: 132 px at correlation 0.34 against 124 predicted
  (tolerance 22.6); red arm 204 px.
- Cost gate owed: `cost_clouds_look_knobs` with the layer on (not run; shared machine). The layer is a texture tap, a LUT tap per light and 5 sky-view taps per pixel in the composite.
- G71: clipping. Preset E without its high layer against E with it (mode 0 and 1; sky_up 12 h and sky_west 17.6 h, coverage 0.4, 960x540, `gain` 0.1, a
  host's pick): pixels with a channel >= 254 outside the sun's window must not exceed the layer-off count of the same pattern plus the floor (spread of the
  layer-off count over three jitter patterns; it is 0). Measured: 0 clipped px off and on in all four cases. Red arm: `gain` 8 (the old cumulus
  `light_gain`): 16570 / 15522 px at sky_up, 6283 / 7679 at sky_west. At `gain` 1 the sheet clips near the sun (1239 / 572 px at sky_up, 331 / 507 at
  sky_west, 960x540): the sun's forward lobe over a thin sheet is large, so a host sets `gain` well under 1 for a white-and-black look.

- G76 (new): the cirrus is not one direction. Sky_up 12 h, coverage 0.4, preset F plus the layer; the layer's light (frame on minus off, minus its 15x15 box mean) over the blue gap with no cumulus within 8 px (187932 px of 518400).
  Metric: structure-tensor coherence over those pixels, each edge pixel's tensor divided by its trace (Sobel response of at least 8) so every edge counts the same. Three offsets into the tile (`offset_m`) per generator.
  Floor: the larger spread over the offsets (0.054). Budget: every strand value below the first version's lowest minus the floor. Measured: strands 0.791 / 0.844 / 0.790 (spread 0.054), first version
  0.961 / 0.967 / 0.969 (spread 0.009), budget 0.907. Red arm (the first version as the candidate, fourth offset): 0.958, fails the budget. The plain sum of the tensors, as first asked for, does not
  separate them: strands 0.894 / 0.884 / 0.874, first version 0.795 / 0.972 / 0.978 (a spread of 0.18: the bright strands round the sun's forward lobe decide it, and the field in view turns by less than 30 deg), so it is printed and not gated.
- Unit tests (`high_layer.rs`): both fields have clear sky and uniform cloud texels and wrap; the local strand direction over 7.5 km blocks spreads 14.0 deg, and 1.4 deg with the angle field off (budget: at least 10 deg, half of the +-20 deg target at two standard deviations; the red arm under 5 deg).

## Look (shots/high3/, 1600x900, F plus the layer, coverage 0.4; gitignored)
Cirrus, sky_up 12 h (crop x 250-1150, y 0-560): the layer fills the right half and the bottom with strands and leaves the left 400 px clear. Fibres run mostly across the frame and turn (by eye: the long ones tilt from level to about 20 deg over 300-400 px); thin hairlines 1-3 px wide and 100-400 px long, a few flat lenses 10-18 px tall and 150-260 px long (300 m strands at 20 m a px), several hooks (radius 20-25 px) at the head of a strand, and
frayed tails of 2-3 hairlines splitting from one strand. The strands near the sun are brighter. Altocumulus, sky_up 12 h at 5 km: dozens of pale discs 25-100 px across (300-1000 m at 11 m a px) with
gaps of 10-60 px; sizes differ by row and cell; the darker side away from the sun is a crescent of a few levels at the rim; rows (along the image's vertical) are only a hint: it reads as scattered discs more than as rows. sky_west 16 h: the sheet sits behind
the cumulus and shows only in the gaps at the top (x 450-750, y 0-100): hairlines and one 40 px hook in mode 0, 5-6 pale ovals 20-30 px in mode 1.

## Look (shots/high2/, 1600x900, E, coverage 0.4): the first version, kept for reference
Cirrus (mode 0, the defaults): fibres 6-30 px wide and 200-600 px long, all one direction (the wind), forking and thinning to nothing at the ends; at
sky_up the bundle near the sun is brighter (the forward lobe) and the outer streaks are 10-20 levels over the blue. Altocumulus (mode 1): soft ovals
30-110 px across (larger overhead, smaller toward the horizon by perspective), edges ramping over 10-20 px, merging into clusters and rows; no spikes.
