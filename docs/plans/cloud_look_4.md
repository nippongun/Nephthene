# Cloud look sheet 4: preset F and F-lite (white and black, untuned)

Branch `clouds/overhaul`. No code changed: F is preset E (`cloud_look_3.md`) plus this branch's later knobs, as `--set` lists. **A candidate, untuned; no default changes.** The owner picks or edits.
Four arms: default, E (the list in `cloud_look_3.md`, as written), F, F-lite. Storms, ground fog and rays are off in every shot (`--set storms.enabled=false --set ground_fog.enabled=false --set rays.enabled=false`, plus `--set clouds.coverage_override=<c>`).

## Presets (exact `--set` lists, after the three off sets above)

**F**: `--set clouds.light_gain=8 --set clouds.ambient_scale=0.3 --set clouds.look.ambient_occlusion=0.15 --set clouds.shoulder=4 --set clouds.shoulder_limit=8 --set clouds.look.ms_fill=0.25 --set clouds.look.ms_k=0.6 --set clouds.look.edge_gain=1.5 --set clouds.look.density_top=1.2 --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9 --set clouds.look.phase_back_mix=0.2 --set clouds.steps=144 --set clouds.light_far_taps=8 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.opaque_alpha=0.99 --set clouds.look.air_scale=0.1 --set clouds.look.air_scale_far_m=12000 --set clouds.noise.mips=true --set clouds.shadow_far_m=80000 --set clouds.shadow_far_full_res=true --set clouds.formation.type_var=0.4 --set clouds.far_lod.enabled=true --set clouds.high.enabled=true --set clouds.high.mode=0 --set clouds.high.coverage=0.5 --set clouds.high.optical_depth=0.8 --set clouds.high.gain=0.1`

**F-lite** (the cheap variant): F with `clouds.steps=72` (F: 144), `clouds.light_far_taps=2` (F: 8) and `clouds.far_lod.enabled=true` (F has it on too, so it is the same):

`--set clouds.light_gain=8 --set clouds.ambient_scale=0.3 --set clouds.look.ambient_occlusion=0.15 --set clouds.shoulder=4 --set clouds.shoulder_limit=8 --set clouds.look.ms_fill=0.25 --set clouds.look.ms_k=0.6 --set clouds.look.edge_gain=1.5 --set clouds.look.density_top=1.2 --set clouds.look.base_erode=0.35 --set clouds.look.ambient_cover=0.15 --set clouds.look.phase_g_fwd=0.9 --set clouds.look.phase_back_mix=0.2 --set clouds.steps=72 --set clouds.light_far_taps=2 --set clouds.light_mean_erode=true --set clouds.look.ambient_density_cap=0.25 --set clouds.opaque_alpha=0.99 --set clouds.look.air_scale=0.1 --set clouds.look.air_scale_far_m=12000 --set clouds.noise.mips=true --set clouds.shadow_far_m=80000 --set clouds.shadow_far_full_res=true --set clouds.formation.type_var=0.4 --set clouds.far_lod.enabled=true --set clouds.high.enabled=true --set clouds.high.mode=0 --set clouds.high.coverage=0.5 --set clouds.high.optical_depth=0.8 --set clouds.high.gain=0.1`

F against E (the sets that differ):
- `clouds.look.air_scale_far_m` 12000 (E: 20000): the haze returns with distance from 3 km (0.25 of it) to 12 km. Cost: bases of clouds past 3 km are lighter and bluer (sky_east 16 h 0.4 darkest 5 %: 35, 40, 59 against E's 33, 33, 41).
- `clouds.look.ms_fill` 0.25 (E: 0.5): the fill is lit by the sun's colour, so it is a warm share of the mid-tones; with `air_scale_far_m` 12000 it moves the mid blue-red of sky_west 17.6 h 0.4 from -21.6 to +3.4 (`ms_fill` 0.25 alone at 20000: -6.9) and keeps the tops (p95 226-247).
- `clouds.high.gain` 0.1: the sheet's own gain (G71); at E's default of 1 the layer clips (below).
- `clouds.shadow_far_full_res=true`: the far shadow applied per full-resolution pixel (no ridge line, no stair steps on mtn_west, below).
`far_lod`, `mips`, `shadow_far_m` 80000, `type_var` 0.4 and the high layer are in E already.

Tried and left out, from E with the same four poses (sky_east 16 h 0.7, sky_up 12 h 0.7, sky_west 17.6 h 0.4, sky_west 16 h 0.4; mid blue-red east / up / west17.6 / west16):
E -26 / -19 / -22 / -4 | F -20 / -16 / +3 / +17 | `ambient_scale` 3 or 8 with `ambient_cover` 1 and `ambient_occlusion` 0.5, on F: the same as F (-20 / -16 / +3 / +17; ambient is about 5 % of the sunlit mid-tones, probe 2 against 3), so ambient does not neutralise it |
`air_scale_far_m` 6000: -9 / -6 / +27 / +39 with bases (57, 67, 98) at sky_east: too blue |
`ms_fill` 0 (with that ambient): -27 / -12 / +20 / +15 and the darkest 5 % at sky_up 0.7 (1, 3, 10) |
`light_gain` 3 (with that ambient): -25 / -12 / -1 / +6 but tops p95 228-239.

## Renders

`shots/look4/sheet.png` (gitignored): rows = pose x coverage (sky poses cropped to the top 56 %; `--terrain` sky_west 16 h and `--mountains` mtn_west 14 h at coverage 0.4, top 60 %), columns = default, E, F, F-lite, 400 px cells.
Full-resolution crops (400x300 of the 1600x900 frame) in `shots/look4/crops/<arm>_<region>.png`, arms default, E, F, Flite: `base` = x 880-1280 y 500-800 of sky_up 12 h 0.7; `rim` = x 460-860 y 60-360 of sky_west 17.6 h 0.4;
`horizon` = x 400-800 y 260-560 of sky_east 16 h 0.4 (the far band is its rows 120-220); `far_ridge` = x 0-400 y 250-550 of mtn_west 14 h 0.4; `high` = x 600-1000 y 0-300 of sky_up 12 h 0.4.
Shots: `--shot <pose> --hour <h> --settle 200 --size 1600x900` (view 0 and `clouds.debug_view=4` for the alpha), `--terrain` / `--mountains` for the two scenes.

## Measures

As `cloud_look_3.md` (top 37 % of the frame; opaque = alpha probe above 0.95; hp std over the whole frame with the mask eroded 7x7; darkest 5 % = mean RGB of the opaque pixels at or below the 5th luma percentile), plus three:
- **Sat px**: pixels of the whole frame with a channel >= 254, outside the sun disc's window (the bounding box of the clipped pixels of a clear-sky frame of the same pose, 30 px wider each side, as G71).
- **Far-band hp**: luma high-pass std (5x5 box) of rows 380-480, all columns, no mask. In the `--terrain` and `--mountains` rows the band contains ground (default 5.95 and 1.56), so those two are not a cloud measure.
- **Mid blue-red**: mean blue minus red of the opaque pixels (top 37 %) with luma between the 40th and 60th percentile of the opaque luma.
Noise floor: far-band hp of sky_east 16 h 0.4 at `resolve.jitter_step` 0.618034 / 0.7 / 0.382: E 2.72 / 2.91 / 2.74, F 2.54 / 2.72 / 2.56, F-lite 2.54 / 2.72 / 2.57 (spread 0.17-0.19). One render per other cell, so differences under about 0.2 on far-band hp are not a finding.
The default's blue-red of the mids is +13 to +23 and its sat px are 0 everywhere. E's rows here differ from `cloud_look_3.md` at sky_up (darkest 5 % at 0.7: 35, 33, 35 against 19, 19, 21) because E now carries `air_scale_far_m` 20000, which puts haze back on the far clouds that fill the top 37 % at that pose.

| Arm | Pose | Cov | Luma p5 / p50 / p95 | p95/p5 | p50 / sky p50 | Blue-red | Edge px | hp std (frame) | Darkest 5 % RGB | Sat px | Far-band hp | Mid blue-red |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| default | sky_east 16.0 h | 0.4 | 168 / 178 / 210 | 2.0 | 1.31 | 14.5 | 5.1 | 0.49 | 165, 166, 179 | 0 | 0.52 | 20.0 |
| default | sky_east 16.0 h | 0.7 | 165 / 174 / 196 | 1.6 | 1.30 | 17.1 | 8.4 | 0.38 | 163, 164, 176 | 0 | 0.36 | 20.0 |
| default | sky_up 12.0 h | 0.4 | 161 / 164 / 203 | 2.0 | 1.46 | 14.4 | 9.8 | 0.40 | 156, 160, 176 | 0 | 0.76 | 15.7 |
| default | sky_up 12.0 h | 0.7 | 159 / 162 / 180 | 1.4 | 1.42 | 15.4 | 10.6 | 0.35 | 153, 159, 177 | 0 | 0.68 | 12.7 |
| default | sky_west 16.0 h | 0.4 | 170 / 179 / 194 | 1.5 | 0.96 | 17.9 | 5.4 | 0.51 | 167, 168, 182 | 0 | 0.48 | 19.4 |
| default | sky_west 16.0 h | 0.7 | 169 / 177 / 187 | 1.3 | 1.05 | 17.9 | 7.6 | 0.42 | 166, 168, 181 | 0 | 0.34 | 19.1 |
| default | sky_west 17.6 h | 0.4 | 174 / 182 / 210 | 1.9 | 0.74 | 21.2 | 5.4 | 0.41 | 169, 172, 191 | 0 | 0.42 | 22.8 |
| default | sky_west 17.6 h | 0.7 | 173 / 181 / 203 | 1.7 | 0.77 | 21.4 | 7.7 | 0.36 | 169, 171, 190 | 0 | 0.33 | 22.8 |
| default | mountains mtn_west 14.0 h | 0.4 | 162 / 167 / 189 | 1.5 | 1.37 | 16.3 | 6.9 | 0.41 | 157, 160, 175 | 0 | 1.56 | 18.2 |
| default | terrain sky_west 16.0 h | 0.4 | 170 / 179 / 194 | 1.5 | 0.96 | 17.9 | 5.4 | 0.52 | 167, 168, 182 | 0 | 5.95 | 19.4 |
| E | sky_east 16.0 h | 0.4 | 39 / 227 / 246 | 72.9 | 3.39 | -12.0 | 4.7 | 2.57 | 33, 33, 41 | 0 | 2.72 | -16.1 |
| E | sky_east 16.0 h | 0.7 | 29 / 194 / 246 | 97.6 | 1.63 | -11.0 | 6.8 | 2.50 | 26, 27, 36 | 0 | 3.64 | -26.2 |
| E | sky_up 12.0 h | 0.4 | 67 / 200 / 248 | 46.6 | 2.51 | -11.3 | 6.9 | 1.51 | 55, 52, 50 | 10154 | 1.73 | -16.3 |
| E | sky_up 12.0 h | 0.7 | 46 / 148 / 248 | 71.9 | 1.06 | -10.0 | 7.6 | 0.99 | 35, 33, 35 | 11477 | 1.68 | -18.8 |
| E | sky_west 16.0 h | 0.4 | 30 / 63 / 246 | 91.4 | 0.14 | -5.4 | 4.7 | 2.31 | 26, 27, 36 | 831 | 2.67 | -4.1 |
| E | sky_west 16.0 h | 0.7 | 26 / 42 / 242 | 81.6 | 0.09 | 0.2 | 7.0 | 2.30 | 24, 25, 33 | 34 | 3.47 | 4.7 |
| E | sky_west 17.6 h | 0.4 | 39 / 83 / 243 | 57.6 | 0.12 | -18.7 | 4.7 | 1.93 | 39, 37, 43 | 838 | 1.61 | -21.6 |
| E | sky_west 17.6 h | 0.7 | 35 / 58 / 230 | 33.5 | 0.10 | -9.1 | 7.0 | 1.62 | 35, 33, 39 | 0 | 1.77 | -3.7 |
| E | mountains mtn_west 14.0 h | 0.4 | 23 / 131 / 244 | 104.3 | 0.57 | -7.7 | 5.0 | 2.19 | 21, 22, 27 | 0 | 5.06 | -18.2 |
| E | terrain sky_west 16.0 h | 0.4 | 30 / 63 / 246 | 91.4 | 0.14 | -5.4 | 4.7 | 2.31 | 26, 27, 36 | 831 | 7.97 | -4.1 |
| F | sky_east 16.0 h | 0.4 | 46 / 220 / 245 | 54.8 | 2.82 | -4.5 | 4.7 | 2.19 | 35, 40, 59 | 0 | 2.54 | -14.8 |
| F | sky_east 16.0 h | 0.7 | 34 / 181 / 245 | 75.8 | 1.36 | -1.7 | 6.8 | 2.20 | 27, 30, 42 | 0 | 3.41 | -20.4 |
| F | sky_up 12.0 h | 0.4 | 44 / 185 / 247 | 70.8 | 1.95 | -7.6 | 6.9 | 1.67 | 35, 34, 38 | 0 | 1.69 | -16.1 |
| F | sky_up 12.0 h | 0.7 | 30 / 122 / 247 | 108.4 | 0.78 | -6.6 | 7.6 | 1.10 | 22, 22, 27 | 0 | 1.66 | -15.5 |
| F | sky_west 16.0 h | 0.4 | 30 / 59 / 245 | 86.4 | 0.15 | 10.4 | 4.7 | 2.04 | 26, 27, 36 | 0 | 2.64 | 16.9 |
| F | sky_west 16.0 h | 0.7 | 24 / 44 / 241 | 81.7 | 0.11 | 14.3 | 7.0 | 2.10 | 21, 23, 31 | 0 | 3.44 | 13.4 |
| F | sky_west 17.6 h | 0.4 | 35 / 77 / 243 | 62.2 | 0.14 | 3.6 | 4.7 | 1.53 | 31, 30, 39 | 0 | 1.39 | 3.4 |
| F | sky_west 17.6 h | 0.7 | 29 / 58 / 226 | 35.1 | 0.11 | 10.7 | 7.0 | 1.30 | 27, 27, 36 | 0 | 1.67 | 8.8 |
| F | mountains mtn_west 14.0 h | 0.4 | 20 / 114 / 242 | 103.2 | 0.49 | 1.8 | 5.0 | 1.91 | 18, 19, 25 | 0 | 4.31 | 5.5 |
| F | terrain sky_west 16.0 h | 0.4 | 30 / 59 / 245 | 86.4 | 0.15 | 10.4 | 4.7 | 2.02 | 26, 27, 36 | 0 | 7.82 | 16.9 |
| F-lite | sky_east 16.0 h | 0.4 | 50 / 220 / 245 | 50.0 | 2.82 | -5.7 | 4.7 | 2.24 | 39, 43, 61 | 0 | 2.54 | -15.2 |
| F-lite | sky_east 16.0 h | 0.7 | 36 / 182 / 244 | 69.4 | 1.39 | -2.9 | 6.9 | 2.32 | 29, 32, 44 | 0 | 3.41 | -20.3 |
| F-lite | sky_up 12.0 h | 0.4 | 50 / 194 / 247 | 60.8 | 2.28 | -8.1 | 6.9 | 1.76 | 44, 43, 46 | 0 | 1.65 | -15.7 |
| F-lite | sky_up 12.0 h | 0.7 | 34 / 124 / 247 | 92.6 | 0.80 | -7.4 | 7.6 | 1.15 | 27, 26, 30 | 0 | 1.66 | -16.1 |
| F-lite | sky_west 16.0 h | 0.4 | 33 / 64 / 246 | 85.8 | 0.16 | 9.3 | 4.7 | 2.03 | 27, 28, 36 | 0 | 2.53 | 16.5 |
| F-lite | sky_west 16.0 h | 0.7 | 25 / 44 / 245 | 102.9 | 0.11 | 13.7 | 6.9 | 2.17 | 21, 23, 32 | 0 | 3.36 | 14.0 |
| F-lite | sky_west 17.6 h | 0.4 | 41 / 87 / 245 | 63.0 | 0.17 | 0.4 | 4.7 | 1.62 | 38, 36, 42 | 0 | 1.36 | -0.4 |
| F-lite | sky_west 17.6 h | 0.7 | 29 / 59 / 240 | 62.0 | 0.11 | 9.5 | 6.9 | 1.47 | 27, 27, 36 | 0 | 1.75 | 8.8 |
| F-lite | mountains mtn_west 14.0 h | 0.4 | 21 / 146 / 242 | 97.0 | 0.75 | -0.2 | 5.0 | 2.02 | 19, 19, 25 | 0 | 4.42 | -6.0 |
| F-lite | terrain sky_west 16.0 h | 0.4 | 33 / 64 / 246 | 85.8 | 0.16 | 9.3 | 4.7 | 2.01 | 27, 28, 36 | 0 | 8.01 | 16.5 |

## Pixel read (sheet at 0.25 x and the five crops at full size, read by the author; "built, unverified" until a fresh agent looks)

- **default**: one flat lavender-grey body (p5 159-174), no rim, no dark base, no clipped pixel, far band smooth (hp 0.33-0.76), mids blue (+13 to +23).
- **E**: white tops (p95 230-248), brown-black bases with a cream/sepia lit side (mid blue-red -26 to +5, -16 to -26 at sky_east and sky_up); 10,154 / 11,477 clipped px at sky_up 12 h (0.4 / 0.7) and 831 / 838 at sky_west 16 h 0.4 and 17.6 h 0.4: the high layer at `gain` 1 is a solid white smear over the sun's side (`high` crop: a 200 px wide pure-white band); far band hp 1.6-3.6; on mtn_west the far shadow has a stair-stepped edge (`far_ridge` crop).
- **F**: tops as E (p95 226-247); bases dark grey, near neutral at sky_up (darkest 5 % 22, 22, 27 at 0.7; 35, 34, 38 at 0.4), a cool blue edge on the shaded side at sky_west 16 h 0.7 and 17.6 h 0.7; 0 clipped px at every pose, including sky_west 17.6 h 0.4 (default 0); the rim at 17.6 h is a bright cream-white edge, not clipped (`rim` crop); the high layer is thin fibres 6-30 px wide with ragged ends (`high` crop), no white smear; far band hp 1.4-3.4; mountains: the far shadow is a smooth dark patch, no stair steps, no dark line on the ridge (`far_ridge` crop); mids: east and up still cream (-15 to -20), west blue (+9 to +17).
- **F-lite**: F's picture; sat px 0; far-band hp 1.4-3.4 (the same as F within 0.2); darkest 5 % a little lighter (sky_up 0.7 27, 26, 30; sky_up 0.4 44, 43, 46), edge px within 0.1 of F; the terminator is a little speckled at sky_up 12 h 0.4 (x 0-400 y 0-300; taps 2 instead of 8), and sky_up's p50 is 2-9 levels higher.

## Open

- **Mid-tones are not neutral everywhere.** Mid blue-red of the 8 sky cells: E -26 to +5 (mean |b-r| 14.4), F -20 to +17 (13.7). The sign flips with the sun side: toward the sun (sky_west 16 h) the haze in-scatter makes the mids blue, away from it (sky_east, sky_up) the sunlit bodies are cream. The sunlit mid-tone is the sun's colour: the direct light is about 20x the ambient there (probes 2 and 3 at sky_east 0.7), and `ambient_scale` 0.3 to 8 with cover 1 moves the mids by under 0.3 levels. What moves them is the haze (`air_scale`, `air_scale_far_m`), and every step toward neutral east also made the bases bluer and lighter (`air_scale_far_m` 6000: bases 57, 67, 98 at sky_east 0.7). A single `--set` list cannot make both neutral; closing it needs a colour control on the sun-lit share (a new knob) or a host-side grade.
- **Bases are near black only where the cloud is near.** F's darkest 5 % has a red channel of 18-27 at sky_up 0.7, sky_west 16 h and mtn_west, but 35 at sky_east 0.4 and sky_up 0.4, because `air_scale_far_m` 12000 lets the haze back in beyond 3 km. Raising it back to 40000 and over brings the far-band mosaic back (`cloud_look_3.md`).
- **Rim.** Sat px 0 at sky_west 17.6 h 0.4 in F and F-lite; the silver rim is the bright cream edge of the `rim` crop; not isolated by a measure here (G53 and G57 measure it).
- **Far band.** Hp std 1.4-3.4 in F (D at 2.7, default 0.3-0.8): the cells of far cloud are still crisper than the default's. The floor is 0.2.
- **High layer.** F's gain 0.1 leaves the layer faint away from the sun (10-20 levels over the blue); with the sun behind it the forward lobe shows the fibres. Mode 1 (altocumulus) was not rendered in F.
- **Terrain.** On `--terrain` sky_west 16 h the valley mesh fills the band, so no far cloud shadow can be read there; the far-band hp of that row (7.8) is the ground's, the default's is 5.95.
- **F-lite** was compared by picture and the table only; cost at 1080p (`cost_clouds_presets`, shafts off): defaults 6.087 ms, F 9.922 (+3.836 +- 0.185), F-lite 7.320 (+1.234 +- 0.212), F-lite minus F -2.602 +- 0.086.
- **Far LOD at the ridges.** With `clouds.far_lod.enabled` the ridge outline at `--mountains` mtn_west becomes 8 px rectangular blocks (smooth without it). G39 scores 3.35 with far_lod on against a 2.0 budget (1.27 off; 1.27 with `far_lod.start_m` 30000). One attempt, a far-march terrain scan plus a bisect, reached 2.8-3.7 (not kept). Open (docs/bugs.md); hosts' workaround: a `far_lod.start_m` past the nearest ridges.
- **No gate.** This sheet changes no code and adds no knob, so there is no gate and no red arm; the measures above are one render per cell except the three-pattern floor on the far band.
- Pixel identity with every new knob off against e1c2da0 (`env -u CARGO_BUILD_BUILD_DIR`, base in /tmp/neph_base_w2, 1600x900, `--settle 200`): 0 differing pixels at sky_east 16 h coverage 0.5, sky_west 16 h 0.7, sky_up 12 h 0.5, and with no coverage override sky_up 12 h, sky_west 16 h, `--terrain` sky_west 16 h, `--mountains` mtn_west 14 h.
