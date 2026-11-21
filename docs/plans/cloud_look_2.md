# Cloud look sheet 2: three candidate presets (untuned)

Branch `clouds/overhaul`. Source: `docs/research/clouds_quality.md` (section 2 measures, finding 3) and `docs/plans/cloud_look_1.md`. No code
changed: these are `--set` lists over knobs that already exist. **They are candidates, untuned; no default changes.** The owner picks or edits.

## Presets

Common to A, B, C: `--set clouds.light_mean_erode=true` (`resolve.blue_noise` was removed, it changed nothing: docs/decisions.md).

- **A (mild)**: `--set clouds.light_gain=4 --set clouds.ambient_scale=0.8 --set clouds.look.ambient_occlusion=0.08 --set clouds.shoulder=2
  --set clouds.shoulder_limit=4 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=1.5
  --set clouds.look.density_top=1.3 --set clouds.look.base_erode=0.2 --set clouds.look.ambient_cover=0.08`
- **B (strong)**: finding 3 (`light_gain=8 ambient_scale=0.6 ambient_occlusion=0.15 shoulder=4 shoulder_limit=8`) plus
  `--set clouds.look.ms_fill=1 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=2 --set clouds.look.density_top=1.6
  --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9`
- **C (strongest)**: `--set clouds.light_gain=12 --set clouds.ambient_scale=0.2 --set clouds.look.ambient_occlusion=0.5 --set clouds.shoulder=4
  --set clouds.shoulder_limit=12 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=3
  --set clouds.look.density_top=2.5 --set clouds.look.base_erode=0.5 --set clouds.look.ambient_cover=0.6 --set clouds.look.phase_g_fwd=0.95
  --set clouds.look.phase_back_mix=0.2`

(C's first try had `ambient_scale=0.4`, `ambient_occlusion=0.25`, `ms_fill=1.5`, `ambient_cover=0.3`; its bodies were as light as B's,
because the fill lit them, so the fill came down and the ambient terms went up.)

## Renders

`shots/look2/sheet.png` (gitignored): rows = pose x coverage, columns = default, A, B, C. Each shot:
`cargo run --release --example sky -- --shot <pose> --hour <h> --settle 200 --size 1600x900 --set storms.enabled=false
--set ground_fog.enabled=false --set rays.enabled=false --set clouds.coverage_override=<0.4|0.7> [--set clouds.debug_view=4 for alpha] <preset sets>`.
Poses: sky_east 16 h, sky_up 12 h, sky_west 16 h, sky_west 17.6 h. The sheet crops the sky poses to the sky (top 56 %) and scales to 480 px wide.

## Measures

As section 2 of the research: top 37 % of the frame; opaque cloud = alpha probe above 0.95 (probe level decoded through the inverse of the
ACES-fitted tonemap, as `tests/coverage.rs`); scene-linear = display luma through the inverse sRGB and the inverse grey ACES curve (approximate
for the blue sky); clear sky = alpha below 0.02. Narrowest edge = 1 / p99.9 of the alpha gradient. The default's edge here reads 5.1 px at
sky_east 0.4, the research's 4.5 px (same metric family, my decode); compare rows with each other, not with the research number.
Noise floor: a repeat of default and of B at sky_east 0.4 gives identical values (0.000 on every column), so the differences below are the knobs.

| Preset | Pose | Cov | p95/p5 | p50 / sky p50 | Blue-red | Edge px |
|---|---|---|---|---|---|---|
| default | sky_east 16.0 h | 0.4 | 2.0 | 1.31 | 14.5 | 5.1 |
| default | sky_east 16.0 h | 0.7 | 1.6 | 1.30 | 17.1 | 8.4 |
| default | sky_up 12.0 h | 0.4 | 2.0 | 1.46 | 14.4 | 9.8 |
| default | sky_up 12.0 h | 0.7 | 1.4 | 1.42 | 15.4 | 10.6 |
| default | sky_west 16.0 h | 0.4 | 1.5 | 0.96 | 17.9 | 5.4 |
| default | sky_west 16.0 h | 0.7 | 1.3 | 1.05 | 17.9 | 7.6 |
| default | sky_west 17.6 h | 0.4 | 1.9 | 0.74 | 21.2 | 5.4 |
| default | sky_west 17.6 h | 0.7 | 1.7 | 0.77 | 21.4 | 7.7 |
| A | sky_east 16.0 h | 0.4 | 6.5 | 2.58 | 1.6 | 4.3 |
| A | sky_east 16.0 h | 0.7 | 6.3 | 1.66 | 5.2 | 7.4 |
| A | sky_up 12.0 h | 0.4 | 6.9 | 3.27 | -2.8 | 7.3 |
| A | sky_up 12.0 h | 0.7 | 8.1 | 1.74 | 1.1 | 7.2 |
| A | sky_west 16.0 h | 0.4 | 6.2 | 0.87 | 13.4 | 4.6 |
| A | sky_west 16.0 h | 0.7 | 4.4 | 0.90 | 15.9 | 7.1 |
| A | sky_west 17.6 h | 0.4 | 5.1 | 0.78 | 8.0 | 4.6 |
| A | sky_west 17.6 h | 0.7 | 4.0 | 0.77 | 12.9 | 7.0 |
| B | sky_east 16.0 h | 0.4 | 11.1 | 6.85 | -2.8 | 3.8 |
| B | sky_east 16.0 h | 0.7 | 12.8 | 3.72 | -0.7 | 6.3 |
| B | sky_up 12.0 h | 0.4 | 7.4 | 8.29 | -4.7 | 6.0 |
| B | sky_up 12.0 h | 0.7 | 12.7 | 4.44 | -4.2 | 6.3 |
| B | sky_west 16.0 h | 0.4 | 11.5 | 1.40 | 2.4 | 4.2 |
| B | sky_west 16.0 h | 0.7 | 9.5 | 1.03 | 8.2 | 6.7 |
| B | sky_west 17.6 h | 0.4 | 7.8 | 1.49 | -6.9 | 4.2 |
| B | sky_west 17.6 h | 0.7 | 7.1 | 1.04 | -0.6 | 6.7 |
| C | sky_east 16.0 h | 0.4 | 17.1 | 6.05 | -0.8 | 3.4 |
| C | sky_east 16.0 h | 0.7 | 21.2 | 3.03 | 3.4 | 5.3 |
| C | sky_up 12.0 h | 0.4 | 11.0 | 6.03 | -4.7 | 4.7 |
| C | sky_up 12.0 h | 0.7 | 23.9 | 3.23 | -2.0 | 4.5 |
| C | sky_west 16.0 h | 0.4 | 15.0 | 1.14 | 8.6 | 3.7 |
| C | sky_west 16.0 h | 0.7 | 12.2 | 0.71 | 20.7 | 6.5 |
| C | sky_west 17.6 h | 0.4 | 10.9 | 1.20 | -3.1 | 3.6 |
| C | sky_west 17.6 h | 0.7 | 7.8 | 0.79 | 8.2 | 6.5 |

## Pixel read (from the sheet, thumbnails at 0.3 x; "built, unverified" until the owner or a fresh agent looks at full size)

- **A**: tops and sunlit lobes go from lavender-grey to near-white with visible grey-lavender shaded sides; bases are mid grey, not dark; sky_west
  stays grey-lavender (p50 0.8-0.9 x the sky toward the sun); outlines a little crisper (edge 4.3 against 5.1 px at sky_east 0.4); no rim visible at
  this scale.
- **B**: sunlit tops are flat white (p50 3-8 x the sky east and overhead), shaded bodies mid-to-light grey, no dark undersides at coverage 0.4, some at
  0.7 (sky_up); the blue cast is gone (blue-red near 0 or slightly negative; warm cream toward the sun at 17.6 h); edges 3.8-4.2 px at coverage 0.4.
- **C**: darkest bodies of the three, blue-slate grey (p5 0.25-0.65 scene-linear), thick sky_up 0.7 bases near dark grey at the right edge; still
  not near-black anywhere; whites are as bright as B's; sharpest outlines (3.4-3.7 px at 0.4); sky_west 16 h at 0.7 turns bluer again (+20.7)
  because the sun share there is small.

## Open

- No preset reaches near-black undersides; C is the closest. Darker would need a lower `ambient_scale` with the fill off (`ms_fill=0`), or a
  larger `ambient_cover`; not tried.
- Silver rim toward the sun: not isolated by a measure here (G53 and G57 measure it); on the sheet the rim reads only as brighter cloud edges
  near the sun at 17.6 h in B and C.
- Grain: the 1-3 px structure is converged cloud self-shadow, not jitter noise (docs/bugs.md, 2026-11-21); `resolve.blue_noise` was removed.
- Sky_west 16 h, coverage 0.7 is greyer than the others in every preset (p50 / sky about 0.7-1.0): the cloud there is lit mainly by the sky.
