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


---

# Look sheet 2b (wave 2: the fixes on this branch)

Branch `clouds/overhaul` at 43c6bd0. Rendered after the fixes: `ambient_cover` now shades the ground bounce by the column (G54), `ambient_density_cap`
(G60), `light_far_taps` (G61), `opaque_alpha` (G62); `resolve.blue_noise` is gone. **Candidates, untuned; no default changes.** The tables above
are kept as they were (wave 1, before the fixes); the numbers below are not comparable one to one, because the arms changed.

## Presets as exact `--set` lists (all with storms, ground fog and rays off)

Common to A-D: `--set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.opaque_alpha=0.99`.
`light_far_taps` is 2 in A-C and 8 in D. A-C keep their wave-1 values and add only the new knobs (`ambient_density_cap`, `light_far_taps`,
`opaque_alpha`); `ambient_cover` keeps its wave-1 value but now acts on the ground bounce too.

- **A**: `--set clouds.light_gain=4 --set clouds.ambient_scale=0.8 --set clouds.look.ambient_occlusion=0.08 --set clouds.shoulder=2 --set clouds.shoulder_limit=4 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=1.5 --set clouds.look.density_top=1.3 --set clouds.look.base_erode=0.2 --set clouds.look.ambient_cover=0.08 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.light_far_taps=2 --set clouds.opaque_alpha=0.99`
- **B**: `--set clouds.light_gain=8 --set clouds.ambient_scale=0.6 --set clouds.look.ambient_occlusion=0.15 --set clouds.shoulder=4 --set clouds.shoulder_limit=8 --set clouds.look.ms_fill=1 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=2 --set clouds.look.density_top=1.6 --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.light_far_taps=2 --set clouds.opaque_alpha=0.99`
- **C**: `--set clouds.light_gain=12 --set clouds.ambient_scale=0.2 --set clouds.look.ambient_occlusion=0.5 --set clouds.shoulder=4 --set clouds.shoulder_limit=12 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.11 --set clouds.look.edge_gain=3 --set clouds.look.density_top=2.5 --set clouds.look.base_erode=0.5 --set clouds.look.ambient_cover=0.6 --set clouds.look.phase_g_fwd=0.95 --set clouds.look.phase_back_mix=0.2 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.light_far_taps=2 --set clouds.opaque_alpha=0.99`
- **D**: `--set clouds.light_gain=8 --set clouds.ambient_scale=0.3 --set clouds.look.ambient_occlusion=0.15 --set clouds.shoulder=4 --set clouds.shoulder_limit=8 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.6 --set clouds.look.edge_gain=1.5 --set clouds.look.density_top=1.2 --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9 --set clouds.look.phase_back_mix=0.2 --set clouds.steps=144 --set clouds.light_far_taps=8 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.opaque_alpha=0.99`

D against C: `light_gain` 8 (C 12), `ambient_scale` 0.3 (0.2), `ambient_occlusion` 0.15 (0.5), `ms_fill` 0.5 with `ms_k` 0.6 (0.11: the fill dies faster
where the light march's optical depth is large, so bases lose it and thin edges keep it), `edge_gain` 1.5 and `density_top` 1.2 (3 and 2.5: a
steep density ramp makes the light bimodal at the terminator), `base_erode` 0.35 (0.5), `ambient_cover` 0.15 (0.6; now acts on the bounce),
`phase_g_fwd` 0.9, `steps` 144 (72: the bands under strong contrast knobs), `light_far_taps` 8. Tried on the way (sky_east 16 h 0.4, crop
x 1250-1450 y 100-250): taps 2 left a speckled terminator, 4 less, 8 faint; `steps` 216 against 144: the same pixels; `edge_gain` 2.5 / `density_top` 2
was speckled most.

## Renders and measures

`shots/look2b/sheet.png` (gitignored): rows = pose x coverage, columns = default, A, B, C, D (sky poses cropped to the top 56 %, 400 px wide cells).
Crops at full resolution (400x300 of the 1600x900 frames) in `shots/look2b/crops/<arm>_<region>.png`: `west16_band` = x 950-1350 y 70-370 (the
flagged 120-320 centred), `west16_blotch` = x 570-970 y 0-300 (the flagged 720-820 x 60-150 centred), `up_base` = x 880-1280 y 500-800 of sky_up 12 h 0.7
(a dark cloud base; my choice). Shots as above: `--shot <pose> --hour <h> --settle 200 --size 1600x900 --set clouds.coverage_override=<0.4|0.7>`, views 0 (picture),
2 (direct), 3 (ambient), 4 (alpha). Script: the measures are those of the wave-1 table (same decode, top 37 % of the frame for luma, p95/p5, p50/sky, blue-red, edge)
plus **hp std** = std of (luma - its 5x5 box blur) over opaque cloud (alpha probe > 0.95) eroded by 7x7, over the whole frame (the verifier's metric, which reaches the far rows
and reproduces his 0.49 at the default and 2.1 for C) and over the top 37 %. The two probes (2, 3) clip at 255 once `light_gain` is above about 4, so the section 2 rows
"direct share" and "ambient p95/p5" are valid for the default only (median direct share 0.08-0.16, ambient p95/p5 1.10-1.21); for A-D they read 0.5-1.0 and 1.0-2.9 and mean nothing.
Noise floor: renders are deterministic, so a repeat is 0 by construction; the grain figure's floor is the jitter-pattern spread, 0.065 on the sigma of two patterns
(`docs/bugs.md`, 2026-11-21), which is far below the arm differences here (hp std 0.4 against 1-2). One render per cell.

| Preset | Pose | Cov | Luma p5 / p50 / p95 | p95/p5 | p50 / sky p50 | Blue-red | Edge px | hp std (opaque, frame) | hp std (opaque, top 37 %) |
|---|---|---|---|---|---|---|---|---|---|
| default | sky_east 16.0 h | 0.4 | 168 / 178 / 209 | 2.0 | 1.31 | 14.5 | 5.1 | 0.49 | 0.48 |
| default | sky_east 16.0 h | 0.7 | 165 / 173 / 195 | 1.6 | 1.30 | 17.1 | 8.4 | 0.38 | 0.40 |
| default | sky_up 12.0 h | 0.4 | 160 / 164 / 202 | 2.0 | 1.46 | 14.4 | 9.8 | 0.40 | 0.34 |
| default | sky_up 12.0 h | 0.7 | 158 / 162 / 179 | 1.4 | 1.42 | 15.4 | 10.6 | 0.35 | 0.34 |
| default | sky_west 16.0 h | 0.4 | 169 / 178 / 194 | 1.5 | 0.96 | 17.9 | 5.4 | 0.51 | 0.51 |
| default | sky_west 16.0 h | 0.7 | 168 / 176 / 187 | 1.3 | 1.05 | 17.9 | 7.6 | 0.42 | 0.45 |
| default | sky_west 17.6 h | 0.4 | 173 / 182 / 210 | 1.9 | 0.74 | 21.2 | 5.4 | 0.41 | 0.40 |
| default | sky_west 17.6 h | 0.7 | 172 / 181 / 202 | 1.7 | 0.77 | 21.4 | 7.7 | 0.36 | 0.36 |
| A | sky_east 16.0 h | 0.4 | 121 / 209 / 238 | 9.7 | 2.30 | 6.0 | 4.3 | 1.53 | 1.16 |
| A | sky_east 16.0 h | 0.7 | 114 / 173 / 237 | 10.1 | 1.30 | 12.9 | 7.4 | 1.08 | 1.00 |
| A | sky_up 12.0 h | 0.4 | 126 / 207 / 239 | 9.6 | 3.00 | -1.8 | 7.4 | 0.75 | 0.59 |
| A | sky_up 12.0 h | 0.7 | 100 / 163 / 239 | 13.7 | 1.47 | 5.0 | 7.2 | 0.62 | 0.55 |
| A | sky_west 16.0 h | 0.4 | 119 / 153 / 234 | 8.4 | 0.67 | 22.4 | 4.6 | 1.19 | 0.85 |
| A | sky_west 16.0 h | 0.7 | 112 / 141 / 221 | 5.9 | 0.61 | 30.1 | 7.1 | 0.79 | 0.60 |
| A | sky_west 17.6 h | 0.4 | 137 / 176 / 233 | 6.3 | 0.66 | 14.5 | 4.6 | 0.80 | 0.65 |
| A | sky_west 17.6 h | 0.7 | 131 / 163 / 220 | 4.4 | 0.59 | 22.9 | 7.1 | 0.62 | 0.52 |
| B | sky_east 16.0 h | 0.4 | 146 / 241 / 248 | 14.4 | 6.73 | -1.8 | 3.8 | 1.77 | 1.16 |
| B | sky_east 16.0 h | 0.7 | 130 / 222 / 247 | 17.5 | 3.40 | 1.8 | 6.3 | 1.34 | 1.07 |
| B | sky_up 12.0 h | 0.4 | 187 / 238 / 248 | 8.0 | 7.83 | -4.8 | 6.2 | 0.68 | 0.43 |
| B | sky_up 12.0 h | 0.7 | 140 / 219 / 248 | 15.9 | 4.12 | -4.0 | 6.3 | 0.53 | 0.44 |
| B | sky_west 16.0 h | 0.4 | 139 / 194 / 246 | 13.3 | 1.25 | 4.7 | 4.1 | 1.32 | 0.88 |
| B | sky_west 16.0 h | 0.7 | 126 / 159 / 242 | 11.5 | 0.79 | 14.6 | 6.7 | 0.99 | 0.66 |
| B | sky_west 17.6 h | 0.4 | 166 / 213 / 246 | 9.0 | 1.30 | -5.5 | 4.2 | 0.86 | 0.68 |
| B | sky_west 17.6 h | 0.7 | 153 / 188 / 241 | 7.5 | 0.87 | 2.1 | 6.7 | 0.69 | 0.53 |
| C | sky_east 16.0 h | 0.4 | 134 / 238 / 249 | 19.3 | 5.80 | -0.4 | 3.4 | 2.12 | 1.55 |
| C | sky_east 16.0 h | 0.7 | 117 / 214 / 248 | 23.7 | 2.75 | 4.8 | 5.3 | 1.60 | 1.45 |
| C | sky_up 12.0 h | 0.4 | 178 / 230 / 250 | 11.6 | 5.58 | -4.8 | 4.8 | 1.02 | 0.75 |
| C | sky_up 12.0 h | 0.7 | 117 / 205 / 249 | 24.8 | 3.04 | -1.9 | 4.6 | 0.80 | 0.69 |
| C | sky_west 16.0 h | 0.4 | 124 / 185 / 246 | 15.9 | 1.08 | 9.5 | 3.6 | 1.63 | 1.22 |
| C | sky_west 16.0 h | 0.7 | 110 / 143 / 238 | 11.2 | 0.65 | 23.5 | 6.5 | 1.14 | 0.82 |
| C | sky_west 17.6 h | 0.4 | 155 / 206 / 246 | 10.8 | 1.13 | -1.8 | 3.6 | 1.09 | 0.93 |
| C | sky_west 17.6 h | 0.7 | 138 / 176 / 235 | 6.8 | 0.72 | 9.9 | 6.5 | 0.81 | 0.65 |
| D | sky_east 16.0 h | 0.4 | 99 / 219 / 246 | 23.1 | 2.91 | 10.0 | 4.2 | 2.02 | 1.40 |
| D | sky_east 16.0 h | 0.7 | 91 / 175 / 246 | 25.7 | 1.32 | 18.7 | 6.0 | 1.33 | 1.08 |
| D | sky_up 12.0 h | 0.4 | 104 / 221 / 247 | 25.1 | 4.22 | 1.6 | 7.3 | 1.06 | 0.68 |
| D | sky_up 12.0 h | 0.7 | 72 / 141 / 247 | 38.8 | 1.06 | 12.3 | 7.5 | 0.80 | 0.63 |
| D | sky_west 16.0 h | 0.4 | 94 / 135 / 243 | 20.2 | 0.51 | 33.9 | 4.3 | 1.71 | 1.15 |
| D | sky_west 16.0 h | 0.7 | 86 / 121 / 230 | 11.6 | 0.47 | 43.2 | 6.5 | 1.13 | 0.77 |
| D | sky_west 17.6 h | 0.4 | 117 / 156 / 241 | 12.3 | 0.49 | 27.5 | 4.3 | 1.11 | 0.88 |
| D | sky_west 17.6 h | 0.7 | 110 / 144 / 220 | 5.8 | 0.45 | 37.1 | 6.5 | 0.78 | 0.61 |

## Pixel read (sheet at 0.25 x and the crops at full size; "built, unverified" until a fresh agent looks)

- **default**: one flat lavender-grey body (luma 160-182, p95/p5 1.3-2.0), no dark base, no rim, 5-10 px edges; grain-free (hp std 0.4-0.5).
- **A**: white sunlit lobes (p95 220-239), grey-lavender shaded sides, bases mid grey-blue (RGB 97, 102, 123 under a sky_up base, min luma 85); no bands or blotch in the
  crops; edges 4.3 px; hp std 0.6-1.5, visible only as fine stipple on far lobes.
- **B**: flat white tops (p50 219-241 east and up), shaded bodies light grey (RGB 125, 126, 138 at the sky_up base, min luma 98: not dark), blue cast gone (blue-red about 0);
  band crop smooth; the blotch crop (x 720-820 y 60-150) is not clean: a dark blotch at min luma 159 and dithered speckle on the small cloud bits in the gap (2 taps); edges 3.8-4.2 px; hp std 0.5-1.8.
- **C**: darker bases than B only at coverage 0.7 (p5 110-117); sky_up base RGB 106, 109, 127 (min luma 79), slate not black; sharpest outlines of A-C (3.4 px); a dark blotch in its crop (p5 144 against a median of 209) beside a little stipple at x 20-70 y 140-190 of it;
  some stipple remains at the foot of the sky_up base crop; hp std 0.7-2.1, the highest of A-C.
- **D**: white tops (p95 220-247), dark navy undersides (sky_up base RGB 70, 79, 107, min luma 54; p5 72 at sky_up 0.7), bright white rim on the lit edges toward the sun
  (sky_west 17.6 h, x 520-680 y 90-280 and the sun-side gap of sky_west 16 h 0.7), edges 3.6-4.3 px at coverage 0.4; the band crop is smooth; the blotch crop has a faint dark blob (min luma 124), which stays the same at 2, 4, 8 and 32 far taps, so it is the converged light (a backlit thick core), not jitter;
  sky_up 0.7 base is smooth with a hard edge. Still wrong: the undersides are blue, not neutral grey (blue-red +2 to +43 against +14 to +21 at the default, highest toward the sun,
  because the darker the cloud the larger the share of the aerial perspective of the 1.5-2 km air in front, which has no knob in this sheet; the wave-1b verifier's arms put it at about a third of the base,
  and zeroing it gives neutral at luma 35); not near-black (p5 72-117, min 54 in the sky_up base crop); grain not gone: hp std 0.6-2.0 (vs 0.4-0.5 default), a faint stipple remains at the terminator at sky_east 16 h
  (the hp metric also counts the crisp internal edges asked for).

## Open (wave 2)

- Neutral near-black undersides need a multiplier on the aerial in-scatter in front of the cloud (`s_air`, `clouds_march.wesl` ~l.499/527); no config knob reaches it. Not built here (a look decision).
- D's `light_far_taps` 8 is one density tap per extra tap per body: cost gate `cost_clouds_look_knobs` is owed on an idle machine (not run).
- hp std stays 2-4x the default in A-D: the 1-3 px structure is converged self-shadow (docs/bugs.md, 2026-11-21), which the knobs multiply; the lever is a milder look, not sampling.
- A vertical hard seam in the sky_east 16 h 0.4 cloud at x about 1100, y 225-275 (all five arms, so not a preset effect); not looked into.

## Noise mips (`clouds.noise.mips`, `clouds.look.lod_bias`)
Box-filtered mips (mean of 2x2x2, f32, then quantised) on the base and detail 3D tiles, built at startup in `src/clouds.rs`; the repeat sampler's mip filter is linear. Every shell tap reads level `log2(footprint / voxel) + lod_bias` (never below 0): eye-march taps use the pixel's width at the sample's distance, light-march taps the larger of that and their own spacing; voxel = tile / texture size. Storm cells, the shadow pass and the rain shafts keep level 0. Off = one level, level 0 everywhere, bit-identical to before (0 differing px at sky_east 16 h 0.5, sky_west 16 h 0.7, sky_up 12 h, storms on and off).
Measured (960x540, sky_east 16 h, three `jitter_step` patterns for the floor):
- G64 far band 0-10 deg, turning camera: mean |luma change| per frame 0.0845 off, 0.0785 on (-7.1%, floor 0.0002). The eye-march footprint as the larger of pixel and step length gave -4.0%; the light march at the pixel footprint alone gave +1.6% (worse): the light march's coarse taps are what calms it.
- G65 preset D, 0.4, opaque cloud beyond 10 km: high-pass std 3.59 off, 3.65 on (+1.6%, floor 0.011): red. Nearer than 10 km: 2.90 -> 2.70 (-7%). `lod_bias` 1: -2.6% far, 2.52 near; 2: far -0.9% (just past 3 x floor), near 2.11. Far of 10 km a pixel is 24 m or more and the base voxel 86 m, so that cloud is magnified, not aliased: mips cannot take structure out of it. The box-filtered base tile is no longer uniform in value, so coverage drifts slightly at high levels.
- G40 and G47 with mips on (`NEPHTHENE_EXTRA_SET=clouds.noise.mips=true`): G40 cost 0.439 / p99 6.4, sky_east 0.437 / 8.9 (budgets 1 / 12; defaults 0.488 / 7.6 and 0.469 / 9.3); G47 0 levels at both poses.
