# Cloud visual quality: audit and ranked improvements

2026-11-13. Research only: no code, config or shader was changed, nothing below is built. Head `7a7a49f`.
Numbers marked *measured* come from headless shots on this machine (M5 Max, Metal) using existing knobs only. Everything in
section 5 is a proposal: its on-screen effect is a prediction until built and gated (rule 5: "built, unverified").

## 1. Frame

Goal: clouds that read as real cumulus: crisp cauliflower tops, bright sunlit sides and silver-lined edges, soft dark flat bases,
depth, wispy fringes, layering. "Better" is measured on shots as (a) tonal range of opaque cloud and its brightness against the
sky, (b) hue of the cloud body, (c) edge width of the cloud alpha, (d) GPU ms. Done-check for each proposal: a gate with a red arm
(section 5). The clouds already cost more than their budget (2.22 ms against 1.2-1.4 ms, `docs/handover.md` 2026-11-11), so the
ranking favours changes that add no texture taps.

## 2. Baseline (measured)

Shots: `cargo run --release --example sky -- --shot <pose> --hour <h> --settle 200 --set storms.enabled=false
--set ground_fog.enabled=false --set rays.enabled=false --set clouds.coverage_override=0.4`, 1600x900. Opaque cloud = alpha probe
(`clouds.debug_view=4`) above 0.95, top 37 % of the frame. Direct and ambient light come from probes 2 and 3. Scene-linear values
invert sRGB and the grey ACES curve on luma (approximate for the blue sky). Scratch data: `/tmp/neph_research/` (not kept).

| Measure (defaults) | sky_east 16 h (sun behind camera) | sky_up 12 h | sky_west 16 h (toward sun) | sky_west 17.6 h |
|---|---|---|---|---|
| Opaque cloud display luma p5 / p50 / p95 | 168 / 178 / 210 | 161 / 165 / 206 | 170 / 179 / 198 | 174 / 183 / 211 |
| Cloud p95 / p5, scene-linear | 2.05 | 2.11 | 1.56 | 1.94 |
| Cloud p50 / clear-sky p50, scene-linear | 1.31 | 1.48 | 0.97 | 0.74 |
| Direct sun share of the cloud's light, median | 0.17 | 0.13 | 0.12 | 0.14 |
| Ambient term p95 / p5 | 1.14 | 1.27 | 1.14 | 1.17 |
| Cloud mean blue minus red (levels) | +14 | +14 | +18 | +21 |
| Narrowest alpha edge (px, from p99.9 gradient) | 4.5 | 7.4 | 4.8 | 4.8 |

In pixels (sky_east 16 h, horizon at y 490): cloud fills y 0-330 with blue gaps at x 250-420 and x 1000-1100. Bodies are one pale
lavender-grey, RGB about (181, 183, 195). The sunlit lobes (x 190-420 y 130-250, x 1090-1360 y 60-260) reach luma 210, about 30
levels above their own shaded sides. No base is darker than the body. Outlines are smooth rounded lobes with 5-8 px ramps, no
cauliflower bumps. sky_west 16 h (sun at 912, 75): opaque cloud 0.7-3.3 deg from the sun reads luma 188 against 177 at 20-40 deg. Cloud
edges 3-10 deg from the sun are no brighter than edges 20-40 deg away (p95 218 against 225; scene-linear ratio 0.81, and 0.59 with
the shoulder raised to 8): there is no silver lining. The sun's disc is a hard white dot through cloud whose alpha reads 0.98 or more.

Three findings:

1. **Flat light.** The sun supplies 6-24 % (median, six shots) of what an opaque cloud pixel shows; the rest is an ambient term that
   varies by 1.14x across the cloud. So a cloud is one tone, barely brighter than the sky (1.3x), darker than the sky toward a low sun
   (0.74x), and tinted by the blue sky light. A sunlit cumulus is roughly 3-6x a blue sky (Lambert estimate: albedo 0.7 x 75 klx x
   cos / pi against 2-5 kcd/m2; an estimate, not a measurement).
2. **Soft edges, from two causes.** Sky_east alpha probe:

   | Arm | Narrowest edge (px) | Partial-alpha px (0.05-0.95) | High-pass energy (7x7) |
   |---|---|---|---|
   | default (`render_scale` 0.5, `update_div` 4) | 4.5 | 10.9 % | 16.8e-3 |
   | `update_div` 1 | 3.8 | 10.3 % | 19.9e-3 |
   | `render_scale` 1 | 3.3 | 10.1 % | 22.1e-3 |
   | `render_scale` 1 + `update_div` 1 | 3.0 | 9.9 % | 24.0e-3 |
   | `extinction` x3 (proxy for a steeper density ramp) | 3.6 | 6.6 % | 21.6e-3 |
   | `extinction` x3 + scale 1 + div 1 | 2.0 | 5.1 % | 32.9e-3 |

   Resolution costs about 1.5 px; the density ramp at the cloud boundary costs as much and is free to fix.
3. **Existing knobs already move the look a long way.** `clouds.light_gain=8`, `ambient_scale=0.6`, `look.ambient_occlusion=0.15`,
   `shoulder=4`, `shoulder_limit=8` (an experiment, not a proposed default; the values are the owner's call): cloud p95/p5 2.05 ->
   9.6 (east) and 2.11 -> 15.6 (up); sunlit p95 = 5.2x the sky, shaded p5 = 0.54x. With `map.default_type=0.25` the field reads as
   fair-weather cumulus. It also exposes what is missing: shaded bodies go blue-violet (blue minus red +14 -> +20 east, +18 -> +37
   west), 1-2 px salt-and-pepper grain appears along lit/shade borders (crop x 380-1080, y 0-320), bases are still not flat lines,
   and the shaded relief is smooth tube-like ridges, not cauliflower.

Cost (cost pose, 1080p, frame-span medians, 5 runs per arm, machine not idle: load average 4-6): clouds on 6.710 ms, off 3.638 ms,
so everything `clouds.enabled=false` removes costs 3.07 +- 0.91 ms. `render_scale` 1 (+1.25 +- 1.31) and `far_lod` (-0.75 +- 1.57)
are undecided at this noise. Use the repo's idle-machine numbers: march + resolve 2.22 ms, `far_lod` saves about 1.0 ms.

## 3. Audit

| Area | What is there | Weak or missing |
|---|---|---|
| Base noise | 128^3 tile, R = Perlin fbm + 0.6 x Worley fbm, rank-equalised (`src/clouds.rs` `noise_3d`); two scales 11 km and 4.3 km, rotated 37 deg, CDF of their mean (`clouds_common.wesl` l. 212-226) | Perlin and Worley are added, not the Perlin-Worley dilation, so blobs have no billow edges. **G, B, A hold the Worley octaves and no shader reads them** (every base tap is `.r`). No base erosion by low-frequency Worley. |
| Detail | 32^3 Worley, 3 octaves at 400 m (features 200 / 100 / 50 m), wispy at the base to billowy above (l. 322) | One band only. Nothing between the base's finest octave (270 m) and the detail; nothing under 50 m. Erosion strength `mix(0.8, 1.6, h)` is a literal. |
| Curl | A coarse tap of the detail tile's G, B offsets the detail lookup (l. 317) | Not curl noise (not divergence-free). No shear with height. |
| Height profile | `gradient()` (l. 163), `profile_top()` (l. 256): base rise over 3-7 % of the layer (135-315 m), top fade over the upper 25-75 % of the type's profile | Density thins toward the top; real cumulus liquid water grows with height above the base, so tops are the densest, hardest edge and bases are flat within tens of metres. All literals. The gradient both shapes the cloud and sets its density; they need separate controls. |
| Density ramp | `remap(shape x gradient, threshold, 1, 0, 1)` | Linear from 0 at the boundary: optical depth builds slowly, silhouettes are soft (finding 2). |
| Types, layers | Map B channel = type; `formation.type_var`, streets (off) | Default type 0.6 gives clouds about 3 km deep on a 1.5 km base: congestus depth, not fair-weather cumulus (0.3-1 km). One layer: no cirrus or altocumulus. Towers: open bug row 2026-10-23. |
| Phase | Dual HG, g 0.8 and -0.3, mix 0.3 (`clouds_common.wesl` l. 157; also used by `clouds_shaft.wesl`) | Literals. HG 0.8 is a broad lobe; no Mie peak. Measured: edges near the sun are no brighter than edges far from it (section 2). Cause not isolated: the broad lobe, the base in-scatter factor, or the optical depth toward the sun. |
| Light march | 6 samples, 25-400 m doubling + 1500 m, base density only (`clouds_march.wesl` l. 208-216) | Detail bumps cast no shadow on each other: relief shows only in the silhouette. Reach 2.3 km: no cloud-on-cloud shadow at low sun. |
| Multiple scattering | 3 octaves, a = b = c = 0.5 (l. 220-225) | Literals (the fog pass already has `ms_octaves`, `ms_a`, `ms_b`). At the physically right extinction (0.04 /m, optical depth 20-90 across a body) the last octave leaves 0.25 x exp(-od / 4), about 1e-5 at od 40; any number of octaves with a = b caps at 1 / (e x od), 0.9 %. A slab that scatters without absorbing passes about 1 / (1 + 0.75 (1 - g) od), 18 % at od 40. So no white sunlight reaches the body: finding 1. |
| Powder | Nubis 2017 in-scatter probability (l. 227-230) | Literals; otherwise present. |
| Ambient | 0.5 x mix(ground bounce, mean of 5 sky-view LUT taps, h) (l. 329-338, 412); `look.ambient_occlusion` (off) | Flat and dominant. The occlusion uses the sample's own eroded density (local, noisy). The sky taps ignore cloud cover overhead. |
| Integration, air | Energy-conserving step (Hillaire 2016, l. 443), air once at the transmittance-weighted depth | Fine. |
| Highlights | Shoulder from 1.0 to a 1.7 limit, then ACES | Sunlit whites and rims cap near luma 227, the limit's display value (measured p99 215-223). Knobs exist. Bloom is the host's. |
| Temporal | 4x4 update at half resolution, per-pixel confidence, depth reprojection, clamp, `still_free`; gates G7-G14, G39 | Jitter is a white hash: grain once contrast rises (finding 3). The half-res result is upsampled bilinearly. Cloud motion is not reprojected (bug row 2026-10-22). |
| LOD | Horizon step boost, `far_lod`, `edge_lod`, `skip_empty` | Noise textures have one mip and every tap reads LOD 0: far detail aliases, so it is switched off rather than faded. |

## 4. Against known techniques

| Technique | Source | Nephthene | Gap |
|---|---|---|---|
| Perlin-Worley base, eroded by its own Worley fbm | Schneider 2015 | Additive mix, no erosion, channels unused | item 3 |
| Height gradients per type; density by height apart from shape | Schneider 2015, 2017 | One gradient does both | item 2 |
| Detail flips wispy to billowy; curl distortion; wind skew by height | Schneider 2015, 2017 | Flip yes; curl approximated; no skew | item 9 |
| Beer-powder / in-scatter probability | Schneider 2015, 2017 | Present (2017 form) | knobs only |
| Energy-conserving integration | Hillaire 2016 | Present | none |
| Multi-octave multiple scattering | Wrenninge 2013, Hillaire 2016 | 3 fixed octaves | item 1 |
| Interior glow from depth in the cloud, not the light march | Schneider 2022, 2023 | Missing | item 1 |
| Dual-lobe HG | Schneider 2017, Hillaire 2016 | Present, fixed | item 4 |
| Approximate Mie (HG + Draine by droplet size) | Jendersie & d'Eon 2023 | Missing | item 4 |
| Sky and transmittance LUTs for sun colour and ambient | Hillaire 2020 (Bevy's atmosphere) | Both read | ambient not occluded, item 10 |
| Sun-dependent, occluded ambient | Hillaire 2016, Bauer 2019 | Sky colour yes, occlusion off | item 10 |
| 2D high layer (cirrus) with the volumetric layer | Högfeldt 2016, Bauer 2019 | Missing | item 8 |
| Mip by distance; cheap far samples | Schneider 2015, 2023 | `far_lod` only | item 7 |
| Detail in the first light samples | Schneider 2015 | Base density only | item 5 |
| Blue-noise sampling under temporal reuse | Wolfe 2022 | White hash + golden ratio | item 6 |
| Voxel clouds, signed-distance march | Schneider 2022, 2023 | Not applicable to a weather-map layer; roadmap Phase 3 covers 2D fields | none now |

## 5. Ranked improvements

Rank is visual gain per GPU ms at 1080p. "0 taps" means arithmetic only: expected under 0.05 ms, not measured. Costs with taps are
estimates from tap counts against the 2.22 ms march and must be measured in `tests/cost.rs` before anything is claimed.

| # | Improvement | On screen | Cost | Gain | Evidence |
|---|---|---|---|---|---|
| 0 | Owner tunes existing knobs (finding 3) | Lit tops, shaded bodies, shallow cumulus | 0 | high | measured |
| 1 | Sunlight that survives real optical depth (multiple scattering knobs + diffuse fill) | Sun side white and 3-5x the sky; shade and bases neutral grey, not lavender | 0 taps | high | formula; item 0 shows the need |
| 2 | Density contrast and profile knobs | Crisp tops, flat base line, fewer misty edges | 0 taps | high | proxy measured (edge 4.5 -> 3.6 px, partial px 10.9 -> 6.6 %) |
| 3 | Mid-scale billows from the Worley channels already fetched | Cauliflower outline: 250-1400 m lumps carved into the body | 0 taps | high | code read |
| 4 | Phase knobs + approximate Mie | Tight bright rim near the sun, darker cloud at 90-120 deg from it | 0 taps | medium; high if back-lit | literature |
| 5 | First light samples see the detail | Bumps shade each other: relief inside the outline | est. +0.3-0.45 ms | medium-high after 1 | tap count |
| 6 | Blue-noise jitter | Finer, less visible grain at the same samples | about 0 | medium after 1 | grain seen in finding 3 |
| 7 | Noise mips + distance LOD | Far cloud keeps soft detail, no sparkle | 0 or negative | low-medium | code read |
| 8 | 2D high layer (cirrus / altocumulus) | A second, thin layer above: parallax and scale | est. 0.05-0.15 ms | medium-high for layering | literature |
| 9 | Curl noise + wind shear | Edges fray into curved filaments leaning downwind | 0 added taps | low-medium | literature |
| 10 | Bicubic upsample of the half-res buffer | Edges toward 3.3 px (the measured `render_scale` 1 value) | est. 0.05-0.1 ms | low-medium | ceiling measured |
| 11 | Ambient: occlusion from un-eroded density, cover-aware sky light | Smoother dark bases; greyer light under a deck | 0 taps | low-medium | code read |
| 12 | Cloud-on-cloud shadow past 2.3 km | Low sun: far clouds shade near ones | 1-2 taps per lit sample | low; sunset only | code read |

Common to items 1-5, 7, 9-12: new fields are appended to **`CloudGpu` (`src/clouds/render.rs` l. 45) and `Clouds`
(`src/shaders/clouds_common.wesl` l. 9)** together (pin `cloud_uniform_matches_wgsl`), filled in `src/clouds.rs` (l. 53 at startup,
or the per-frame block at l. 172-179 for a live knob), listed in `knobs.rs` `LIVE` if the panel should show them, and
`config.reference.json` is regenerated. Every default below keeps today's pixels and is untuned. Gate numbers: G47 is the highest in
use; check before numbering.

**1. Multiple scattering.** (a) Lift the octave loop's constants into config as the fog did. (b) Add a diffuse term from the
optical depth the light march already has: `fill = ms_fill x isotropic / (1 + ms_k x od)`, the two-stream transmittance of a
non-absorbing slab (Meador & Weaver 1980, Bohren 1987; `ms_k` stands for 0.75 (1 - g)). This is my adaptation, not a formula from the
real-time papers; Schneider 2022 gets the same effect empirically from depth inside the cloud. Files: `config.rs` (`CloudLook`),
`clouds_march.wesl` `body_light`. Knobs: `clouds.look.ms_octaves` 3, `ms_a` 0.5, `ms_b` 0.5, `ms_c` 0.5, `ms_fill` 0.0, `ms_k` 0.1.
Gate: sky_east 16 h, opaque cloud scene-linear p95/p5 >= 4 and cloud p50 / sky p50 >= 1.5, mean blue minus red no higher than the
red arm's. Reason for 4 and 1.5: the low end of the Lambert estimate in finding 1. Red arm `ms_fill=0` (today 2.05 and 1.31).

**2. Density contrast and profile.** Keep the gradient for the shape; after the coverage remap apply
`c = saturate(c x edge_gain) x mix(1, density_top, h / profile_top)` to both the eroded and un-eroded density, and replace the
profile literals. Files: `config.rs`, `clouds_common.wesl` (`gradient`, `density2_at`, including the `mean_erode` path so the
shadow cookie matches). Knobs: `clouds.look.edge_gain` 1.0, `density_top` 1.0, `base_rise` [0.03, 0.07], `top_fade` [0.75, 0.25].
Gate: alpha probe at sky_east, partial-alpha share <= 0.7 x the red arm and p99.9 alpha gradient >= 1.2 x it; the reason is that
the free share of the edge loss in finding 2 is about that size. Red arm `edge_gain=1`. Check the covered fraction afterwards.

**3. Billows from the fetched channels.** `shape = remap(R, -(1 - fbm(G, B, A)) x base_erode, 1, 0, 1)` on the two base taps
already taken (Schneider 2015); optionally generate R as Perlin dilated by Worley. Erosion only removes cloud, so `skip_empty`'s
upper bound stays valid; the covered fraction drops, so `cov_boost` and the coverage check need a look. Files: `config.rs`,
`clouds_common.wesl` (`base_a`, `base_b`, `shape_cdf` callers), `src/clouds.rs` (`noise_3d`). Knobs: `clouds.look.base_erode` 0.0,
`clouds.noise.perlin_worley_remap` false. No struct change for the noise flag (startup only). Gate: outline roughness of the alpha
probe (perimeter^2 / area of the 0.5 contour) >= 1.5 x the red arm `base_erode=0`; G47 (`skip_empty`) stays at 0 levels.

**4. Phase.** Lift the three literals; add the HG + Draine fit of Jendersie & d'Eon 2023 (parameter: droplet diameter, valid
5-50 um) for the first octave only, later octaves keep the widened lobes. The fit constants are the paper's and need a `ponytail:`
comment; copy them from the paper, not from memory. Files: `config.rs`, `clouds_common.wesl` `phase`, `clouds_march.wesl`,
`clouds_shaft.wesl` (it calls `phase` too). Knobs: `clouds.look.phase_g_fwd` 0.8, `phase_g_back` -0.3, `phase_back_mix` 0.3,
`phase_mie` false, `droplet_um` 10.0. Gate: sky_west 16 h, scene-linear p95 edge luminance 3-10 deg from the sun over p95 at
20-40 deg must exceed 1.5 (reason: a rim that reads as one must be clearly brighter than a plain edge); red arm `phase_mie=false`
(today 0.81). The gate's own arm needs `shoulder_limit` headroom or both rings clip at the limit. First find out why today's ratio
is under 1 (audit, Phase row): if the cause is not the lobe, the fix is not this item.

**5. Detail in the light march.** The first N light samples (25 m, 50 m) run the detail erosion. Cost: 2 taps per such sample per
lit eye sample, on top of about 18-24. Files: `config.rs`, `clouds_march.wesl` `body_light`. Knob: `clouds.light_detail_samples` 0.
Gate: high-pass luma contrast inside opaque cloud >= 1.3 x the red arm 0; cost arm `cost_clouds_light_detail` <= +0.5 ms.
Worth nothing before item 1: today the sun is 6-24 % of the light.

**6. Blue noise.** A spatiotemporal blue-noise tile (Wolfe 2022), or a 64^2 void-and-cluster tile with the existing golden-ratio
step, in place of the PCG hash. New march binding 11; `ResolveGpu` / `Resolve` unchanged; one `u32` in `CloudGpu` / `Clouds`. Files:
`config.rs` (`Resolve`), `src/clouds.rs`, `src/clouds/render.rs`, `clouds_common.wesl` `ign`. Knob: `resolve.blue_noise` false.
Gate: frames 16-32 after a cut, high-pass energy inside opaque cloud <= 0.7 x the red arm false; G10 and G13 unchanged.

**7. Mips.** Box-filtered mips at startup, LOD = log2(step length / voxel size) + bias. Files: `config.rs` (`CloudNoise`),
`src/clouds.rs`, `clouds_common.wesl`, `clouds_march.wesl`. Knobs: `clouds.noise.mips` false, `clouds.look.lod_bias` 0.0. Gate:
frame-to-frame flicker of the far band under `--glide` <= 0.7 x the red arm false; cost no higher than off.

**8. High layer.** A tileable 2D texture on a shell at 8-10 km, lit with the same phase and transmittance LUT, added in the
march's tail behind the cumulus (Högfeldt 2016). Files: `config.rs` (new `clouds.high`), `src/clouds.rs` (generator),
`src/clouds/render.rs` (binding), `clouds_march.wesl`. Knobs: `clouds.high.enabled` false, `alt_m` 9000, `tile_m` 30000,
`coverage` 0.3, `optical_depth` 0.3, `wind_scale` 1.0. Gate: blue-gap pixels above 30 deg elevation change by more than the
resolve's noise floor; red arm `enabled=false`; cost arm against a stated share of the cloud budget.

**9. Curl and shear.** A small tileable curl texture (Bridson 2007) replaces the coarse detail tap; `p.xz += wind_dir x shear_m x h`
(Schneider 2015). Knobs: `clouds.noise.curl_res` 0 (0 = today's warp), `clouds.look.shear_m` 0.0. Gate: orientation coherence of
edge detail along the wind >= 1.3 x the red arm.

**10. Bicubic upsample.** Five-tap Catmull-Rom in `clouds_composite.wesl`, clamped to the bilinear neighbours. The composite
already binds `Clouds`. Knob: `clouds.upsample_bicubic` false. Gate: p99.9 alpha gradient >= 1.15 x the red arm; G8 and G39 unchanged.

**11, 12.** Occlusion from the un-eroded density (`d2.y`) and a cover term on `l_top`; one slanted far shadow sample. Knobs
`clouds.look.ambient_cover` 0.0 and `clouds.light_far2_m` 0.0. Low priority; no gate design yet.

Order to build: 1 and 2 first (they decide whether the rest is visible), then 3 and 4, then 6 before 5. With items 5 and 8 the
clouds move further over budget unless `far_lod` is on.

## 6. Questions for the owner

1. Where was the sun: behind you, to the side, or behind the clouds? Behind the clouds moves item 4 (and bloom) to second place.
2. Sun height: midday, afternoon, or within an hour of sunset? Low sun raises items 5 and 12 and the sun-coloured light.
3. Which cloud: small flat-based fair-weather cumulus wider than tall, swelling towers taller than wide, or a mix? Towers need
   items 3 and 5 and the open tower work (roadmap Phase 3); small cumulus is mostly items 0-2.
4. How much of the sky was covered, and were the clouds in rows? Decides `formation` and the coverage default.
5. Was there a higher, thin layer (streaks or ripples) above? Decides item 8.
6. Were the bases flat, level with each other and clearly darker than the tops? Decides `base_rise` and item 11.
7. Were the edges crisp all round, or fraying into wisps on one side? Decides item 9 against item 2.
8. Overhead or far off toward the horizon? Far cloud raises item 7 and `far_lod`.
9. Budget: may item 5 ship if `far_lod` is on by default, or must the clouds first come down to 1.4 ms?
10. May the example camera turn on Bevy's bloom so bright rims glow, or does that stay with the host?
11. Is there a photo? One picture answers 1-8.

## 7. Limits of this report

- No proposal was built or rendered; rows 1-12 are unverified. Only row 0 and the tables in section 2 are measured.
- One coverage (0.4), six sun and view combinations, no storms, no fog, no god rays.
- Scene-linear ratios use a grey inverse of ACES; the sky's ratio is approximate.
- My cost runs were on a busy machine; only clouds on against off separated from the noise.
- References are written from memory; this session had no web access. Check titles and the Mie fit constants at the source.

## References

- A. Schneider, N. Vos, "The Real-Time Volumetric Cloudscapes of Horizon Zero Dawn", SIGGRAPH 2015 (Advances in Real-Time Rendering); and the chapter in GPU Pro 7, 2016.
- A. Schneider, "Nubis: Authoring Real-Time Volumetric Cloudscapes with the Decima Engine", SIGGRAPH 2017.
- A. Schneider, "Nubis, Evolved", SIGGRAPH 2022; "Nubis Cubed" (voxel clouds), SIGGRAPH 2023.
- S. Hillaire, "Physically Based Sky, Atmosphere and Cloud Rendering in Frostbite", SIGGRAPH 2016.
- S. Hillaire, "A Scalable and Production Ready Sky and Atmosphere Rendering Technique", EGSR 2020.
- R. Högfeldt, "Convincing Cloud Rendering: An Implementation of Real-Time Dynamic Volumetric Clouds in Frostbite", MSc thesis, Chalmers, 2016.
- F. Bauer, "Creating the Atmospheric World of Red Dead Redemption 2", SIGGRAPH 2019.
- J. Jendersie, E. d'Eon, "An Approximate Mie Scattering Function for Fog and Cloud Rendering", SIGGRAPH 2023 Talks.
- M. Wrenninge, C. Kulla, V. Lundqvist, "Oz: The Great and Volumetric", SIGGRAPH 2013 Talks.
- R. Bridson, J. Houriham, M. Nordenstam, "Curl-Noise for Procedural Fluid Flow", SIGGRAPH 2007.
- A. Wolfe et al., "Spatiotemporal Blue Noise Masks", EGSR 2022.
- S. Kallweit et al., "Deep Scattering: Rendering Atmospheric Clouds with Radiance-Predicting Neural Networks", SIGGRAPH Asia 2017 (what full multiple scattering looks like).
- A. Bouthors et al., "Interactive Multiple Anisotropic Scattering in Clouds", I3D 2008.
- W. Meador, W. Weaver, "Two-Stream Approximations to Radiative Transfer in Planetary Atmospheres", J. Atmos. Sci., 1980.
- C. Bohren, "Multiple Scattering of Light and Some of its Observable Consequences", Am. J. Phys., 1987.
