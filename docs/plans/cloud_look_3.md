# Cloud look sheet 3: preset E (depth look, untuned)

Branch `clouds/overhaul`. No code changed: E is preset D plus this sheet's knobs, as `--set` lists. **A candidate, untuned; no default changes.** The owner picks or edits.
`light_detail_samples` is not on this branch (grep finds it only in `docs/research/clouds_quality.md`, as a planned knob), so E does not carry it. `noise.perlin_worley_remap` was removed after E's sheet was shot (docs/decisions.md): the sheet's numbers were measured with it on, and the list above no longer carries it.

## Preset E (exact `--set` list; storms, ground fog and rays off in every shot, as in sheet 2b)

`--set storms.enabled=false --set ground_fog.enabled=false --set rays.enabled=false` plus, for **E mode 0**:

`--set clouds.light_gain=8 --set clouds.ambient_scale=0.3 --set clouds.look.ambient_occlusion=0.15 --set clouds.shoulder=4 --set clouds.shoulder_limit=8 --set clouds.look.ms_fill=0.5 --set clouds.look.ms_k=0.6 --set clouds.look.edge_gain=1.5 --set clouds.look.density_top=1.2 --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9 --set clouds.look.phase_back_mix=0.2 --set clouds.steps=144 --set clouds.light_far_taps=8 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.opaque_alpha=0.99 --set clouds.look.air_scale=0.1 --set clouds.look.air_scale_far_m=20000 --set clouds.noise.mips=true --set clouds.shadow_far_m=80000 --set clouds.formation.type_var=0.4 --set clouds.far_lod.enabled=true --set clouds.high.enabled=true --set clouds.high.mode=0 --set clouds.high.coverage=0.5 --set clouds.high.optical_depth=0.8`

**E mode 1** is the same with `--set clouds.high.mode=1` in place of `clouds.high.mode=0`. The two differ only in the high layer.

**Later change to the high layer** (docs/plans/high_layer.md): the sheet has its own `clouds.high.gain` (default 1) instead of the cumulus's `light_gain` 8, finer fibre cirrus and soft-celled altocumulus (new fields, new defaults for `stretch` 8, `streak_width` 0.5, `edge_soft` 0.9). The measures below were taken with the first version (light_gain 8 on the sheet, which clipped); add `--set clouds.high.gain=0.1` for a sheet that does not clip (gate G71).

E against D (D's 20 sets stay as in `cloud_look_2.md`): `air_scale` 0.1, `noise.mips`, `shadow_far_m` 80000, `formation.type_var` 0.4, `far_lod.enabled`,
`high.enabled` with `coverage` 0.5 and `optical_depth` 0.8 (the defaults 0.3 / 0.3 gave only faint streaks; 0.6 / 1.5 covered the blue). Picked by eye:
- `air_scale`, by the darkest 5 % of opaque cloud at sky_up 12 h 0.7 (RGB, blue minus red): 0 gives 15, 14, 12 (-3.2, slightly warm); **0.1** gives 19, 19, 21 (+2.1); 0.15 gives 21, 21, 25 (+4.3); 0.25 gives 23, 25, 32 (+9.0); 0.5 gives 30, 34, 49 (+18.6). 0.1 is the value that reads neutral grey and near-black.
- `type_var` 0.4 adds small low clouds toward the horizon (frame hp std 2.7 without it, 3.9 with, sky_east 0.4); `far_lod` on lowers it (6.1 without it).
- `clouds.look.lod_bias` 1-3 was tried against the far grain: hp std fell to the default's level at 3, but the light march reads the same mip level, so the dark undersides and the outlines washed out with it (looked at, sky_east 0.4). Not in E.
- `far_lod.samples` 16, `far_lod.detail`, `far_lod.start_m` 5 / 20 / 30 km, `light_far_taps` 2: none cut the far-band hp std more than 10 %; `start_m` 5 km doubled it.

## Renders and measures

`shots/look3/sheet.png` (gitignored): rows = pose x coverage (sky poses cropped to the top 56 %, `--terrain` sky_west 16 h and `--mountains` mtn_west 14 h at coverage 0.5, top 60 %), columns = default, D, E mode 0, E mode 1, 400 px cells.
Crops at full resolution (400x300 of the 1600x900 frame) in `shots/look3/crops/<arm>_<region>.png`, arms default, D, E_mode0, E_mode1: `base` = x 880-1280 y 500-800 of sky_up 12 h 0.7;
`rim` = x 460-860 y 60-360 of sky_west 17.6 h 0.4 (the sun-side edges); `horizon` = x 400-800 y 120-420 of sky_east 16 h 0.4; `horizon_mtn` = x 0-400 y 250-550 of mtn_west 14 h 0.5 (far shadows).
Shots as in cloud_look_2.md (`--shot <pose> --hour <h> --settle 200 --size 1600x900`, views 0 and 4; `--terrain` or `--mountains` for the two scenes). Measures as there (top 37 % of the frame; opaque = alpha probe above 0.95;
hp std over the whole frame, mask eroded 7x7), plus the darkest 5 % RGB: mean RGB of the opaque-cloud pixels (top 37 %) at or below the 5th luma percentile.
Noise floor: renders are deterministic, so a repeat is 0 by construction; the arm differences below (p5 luma 19-39 against 73-117 and 159-174, hp std) are far past the 0.065 jitter-pattern spread on sigma recorded in docs/bugs.md (2026-11-21). One render per cell.
The measures use only opaque cumulus, so E mode 0 and E mode 1 read identically on every column; the mode shows only in the picture.

| Arm | Pose | Cov | Luma p5 / p50 / p95 | p95/p5 | p50 / sky p50 | Blue-red | Edge px | hp std (frame) | Darkest 5 % RGB |
|---|---|---|---|---|---|---|---|---|---|
| default | sky_east 16.0 h | 0.4 | 168 / 178 / 210 | 2.0 | 1.31 | 14.5 | 5.1 | 0.49 | 165, 166, 179 |
| default | sky_east 16.0 h | 0.7 | 165 / 174 / 196 | 1.6 | 1.30 | 17.1 | 8.4 | 0.38 | 163, 164, 176 |
| default | sky_up 12.0 h | 0.4 | 161 / 164 / 203 | 2.0 | 1.46 | 14.4 | 9.8 | 0.40 | 156, 160, 176 |
| default | sky_up 12.0 h | 0.7 | 159 / 162 / 180 | 1.4 | 1.42 | 15.4 | 10.6 | 0.35 | 153, 159, 177 |
| default | sky_west 16.0 h | 0.4 | 170 / 179 / 194 | 1.5 | 0.96 | 17.9 | 5.4 | 0.51 | 167, 168, 182 |
| default | sky_west 16.0 h | 0.7 | 169 / 177 / 187 | 1.3 | 1.05 | 17.9 | 7.6 | 0.42 | 166, 168, 181 |
| default | sky_west 17.6 h | 0.4 | 174 / 182 / 210 | 1.9 | 0.74 | 21.2 | 5.4 | 0.41 | 169, 172, 191 |
| default | sky_west 17.6 h | 0.7 | 173 / 181 / 203 | 1.7 | 0.77 | 21.4 | 7.7 | 0.36 | 169, 171, 190 |
| D | sky_east 16.0 h | 0.4 | 99 / 220 / 246 | 23.1 | 2.91 | 10.0 | 4.2 | 2.02 | 78, 95, 140 |
| D | sky_east 16.0 h | 0.7 | 91 / 175 / 246 | 25.7 | 1.32 | 18.7 | 6.0 | 1.33 | 70, 86, 128 |
| D | sky_up 12.0 h | 0.4 | 105 / 222 / 248 | 25.1 | 4.22 | 1.6 | 7.3 | 1.06 | 77, 86, 115 |
| D | sky_up 12.0 h | 0.7 | 73 / 142 / 247 | 38.8 | 1.06 | 12.3 | 7.5 | 0.80 | 58, 67, 96 |
| D | sky_west 16.0 h | 0.4 | 94 / 135 / 244 | 20.2 | 0.51 | 33.9 | 4.3 | 1.71 | 75, 90, 131 |
| D | sky_west 16.0 h | 0.7 | 87 / 122 / 231 | 11.6 | 0.47 | 43.2 | 6.5 | 1.13 | 70, 85, 126 |
| D | sky_west 17.6 h | 0.4 | 117 / 156 / 241 | 12.3 | 0.49 | 27.5 | 4.3 | 1.11 | 100, 113, 153 |
| D | sky_west 17.6 h | 0.7 | 111 / 144 / 220 | 5.8 | 0.45 | 37.1 | 6.5 | 0.78 | 94, 108, 151 |
| E mode 0 | sky_east 16.0 h | 0.4 | 38 / 210 / 246 | 75.6 | 0.98 | -14.8 | 4.7 | 3.90 | 33, 34, 43 |
| E mode 0 | sky_east 16.0 h | 0.7 | 27 / 154 / 245 | 101.6 | 0.40 | -11.7 | 6.0 | 5.48 | 24, 24, 30 |
| E mode 0 | sky_up 12.0 h | 0.4 | 23 / 55 / 246 | 124.3 | 0.26 | -5.7 | 7.4 | 0.78 | 22, 21, 23 |
| E mode 0 | sky_up 12.0 h | 0.7 | 19 / 44 / 246 | 145.3 | 0.20 | -3.5 | 7.7 | 0.71 | 19, 19, 21 |
| E mode 0 | sky_west 16.0 h | 0.4 | 30 / 67 / 247 | 104.5 | 0.15 | -7.3 | 4.8 | 3.26 | 28, 29, 37 |
| E mode 0 | sky_west 16.0 h | 0.7 | 27 / 56 / 246 | 106.1 | 0.18 | -5.8 | 9.4 | 5.62 | 25, 26, 34 |
| E mode 0 | sky_west 17.6 h | 0.4 | 39 / 86 / 247 | 80.6 | 0.17 | -18.8 | 4.8 | 2.78 | 37, 35, 44 |
| E mode 0 | sky_west 17.6 h | 0.7 | 37 / 68 / 245 | 72.3 | 0.14 | -15.2 | 9.4 | 4.65 | 35, 34, 43 |
| E mode 1 | sky_east 16.0 h | 0.4 | 38 / 210 / 246 | 75.6 | 1.67 | -14.8 | 4.7 | 3.91 | 33, 34, 43 |
| E mode 1 | sky_east 16.0 h | 0.7 | 27 / 154 / 245 | 101.6 | 0.75 | -11.7 | 6.0 | 5.48 | 24, 24, 30 |
| E mode 1 | sky_up 12.0 h | 0.4 | 23 / 55 / 246 | 124.3 | 0.24 | -5.7 | 7.4 | 0.80 | 22, 21, 23 |
| E mode 1 | sky_up 12.0 h | 0.7 | 19 / 44 / 246 | 145.3 | 0.20 | -3.5 | 7.7 | 0.74 | 19, 19, 21 |
| E mode 1 | sky_west 16.0 h | 0.4 | 30 / 67 / 247 | 104.5 | 0.09 | -7.3 | 4.8 | 3.25 | 28, 29, 37 |
| E mode 1 | sky_west 16.0 h | 0.7 | 27 / 56 / 246 | 106.8 | 0.18 | -5.8 | 9.4 | 5.62 | 25, 26, 34 |
| E mode 1 | sky_west 17.6 h | 0.4 | 39 / 86 / 247 | 80.6 | 0.09 | -18.8 | 4.8 | 2.84 | 37, 35, 44 |
| E mode 1 | sky_west 17.6 h | 0.7 | 37 / 68 / 245 | 72.3 | 0.14 | -15.1 | 9.4 | 4.64 | 35, 34, 43 |

## Pixel read (sheet at 0.25 x and the crops at full size; "built, unverified" until a fresh agent looks)

- **default**: one flat lavender-grey body (p5 159-174, darkest 5 % RGB 153, 159, 176 at the lowest), no dark base, no rim, 5-11 px edges, hp std 0.35-0.51.
- **D**: white tops (p95 220-247), navy undersides (darkest 5 % 58, 67, 96 at the lowest; blue minus red of that 5 % between +37 and +62), edges 4.2-7.5 px, hp std 0.8-2.0; as sheet 2b.
- **E mode 0**: white tops (p95 245-247), near-black grey undersides (darkest 5 % 19, 19, 21 at sky_up 0.7; p5 luma 19-39; blue minus red of the darkest 5 % +1 to +10, so neutral to a faint blue), bright white rim on the sun-side edges at 17.6 h (rim crop),
  billowed lumpy outlines (4.7 px at best against 4.2 for D); bodies in the lit direction are cream, not blue (frame blue minus red -3 to -19); thin streaks of the high layer visible in the blue gaps (sky_up 12 h, top left, sky_east 16 h 0.4); far clouds are smaller (type_var) but not softer into haze.
- **E mode 1**: as mode 0 below the high layer; the high layer is cellular altocumulus, which reads as a field of hard-edged rounded white blobs in the blue gaps (sky_up 12 h 0.4 and 0.7), a polka-dot pattern, not a thin veil.
- Terrain (sky_west 16 h): E's cloud band shows a speckled sandy horizon strip; the valley mesh is a dark low band there, so no far shadow can be read in it. Mountains (mtn_west 14 h): E's far ridges carry large dark cloud-shadow patches with a stair-step edge (about 8-10 px blocks); D shows only the near shadows.

## Open

- **Horizon grain stays.** The lowest 100 rows of the sky poses (the far shell, past `far_lod.start_m`) are speckled sand and gold in E: hp std there 2.5-4.0 against 1.8-2.1 for D, frame hp std 0.7-5.6 (D 0.8-2.0). `mips` calms the mid band only; `lod_bias` removes it but washes out the whole cloud (above). No arm of the far-lod knobs fixed it. The goal "no grain" is not met at the horizon.
- **Far clouds lose their haze: fixed in the preset.** `air_scale` 0.1 alone scales the aerial in-scatter at every distance, so the far deck was as dark and warm as the near clouds and the far band (rows 380-480 of 1600x900, sky_east 16 h 0.4) was a mosaic of horizontal dashes 8-16 px wide. `clouds.look.air_scale_far_m` 20000 (in the E list above) returns the scale to 1 with distance. Luma high-pass std of that band, 5x5 box, one render per cell: E without it 8.67 / 9.24 / 8.70 at `resolve.jitter_step` 0.618034 / 0.7 / 0.382 (floor = spread 0.57); with it 2.76 / 2.95 / 2.78; D's 18 sets without `air_scale`, `mips`, `shadow_far_m`, `type_var`, `far_lod` and the high layer 2.67; the defaults 0.52. One-knob arms from E with `air_scale_far_m` 20000 (2.76): `far_lod` off 3.29, `far_lod.samples` 16 / 32 2.62 / 2.42, `far_lod.start_m` 20000 3.07, `far_lod.detail` 2.88, `clouds.update_div` 1 / 4 3.12 / 2.76 (4 is the default), `clouds.render_scale` 1 / 0.5 / 0.25 5.08 / 2.76 / 1.62 (a full-size march shows twice the cell detail; D without the far knobs reads 4.13 at 1), `clouds.steps` 72 / 288 2.77 / 2.76, `light_far_taps` 2 2.74, `noise.mips` off 2.87, `look.lod_bias` 2 2.29 (washes out the bases, above), `light_gain` 4 2.53, `edge_gain` 1 2.45, `density_top` 1.0 2.72, `temporal_alpha` 1 3.26, `air_scale_far_m` 40000 / 80000 4.23 / 6.37, high layer off 2.71, `type_var` 0 2.44, `shadow_far_m` 0 2.76. Steps, `light_far_taps` and the far cookie do not move it, so it is not under-sampling of the march or the far shadow; the dashes are the far cloud cells themselves (a 500 m cell at 60 km is a few px wide and foreshortened to a row), shown at full contrast when the haze is stripped. What is left (2.7) is the D look's contrast (the same in D: dropping any one of its sets gives 1.98-3.01), not a defect of the far march. Cost of the fix: a second march pipeline while the knob is on (docs/decisions.md).
- **Far-cookie stair steps.** `shadow_far_m` 80000 at `shadow_far_res` 512 (312 m texel) shows stair-stepped shadow edges on the far ridges; 1024 at 60000 looked the same at that scale. Not isolated further.
- **Mode 1 reads as blobs.** The cellular high layer is hard-edged at these settings; mode 0 is the thin layer asked for. E mode 1 is shown as asked, not recommended.
- **Bodies are dark overall at coverage 0.7** (sky_up 0.7: most of the central cloud is near-black, sky_west 16 h 0.7 reads gloomy). That is the knob doing what was asked; `ambient_scale` or `air_scale` up would lift it. Not tuned.
- `light_detail_samples` does not exist on this branch (not built); E has no light-detail setting.
- E's cost is not measured: mips, `far_lod`, the high layer, the far cookie and D's `light_far_taps` 8 together; the cost gates are owed on an idle machine (docs/handover.md).
- Silver rim: seen in the rim crop, not isolated by a measure (G53 and G57 measure it).
- Pixel identity with every new knob off against e1c2da0 (`env -u CARGO_BUILD_BUILD_DIR`, base built in /tmp/neph_base_w2): 0 differing pixels at sky_east 16 h coverage_override 0.5, sky_west 16 h 0.7 and sky_up 12 h 0.5.
