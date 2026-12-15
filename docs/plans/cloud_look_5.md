# Plan: cloud look 5, toward the reference shots (branch `clouds/reference-look`, from main 992c356)

Source: `docs/research/clouds_reference_gap.md` (reference: two desert game screenshots, afternoon and sunset, camera on the ground).
Measured on main before planning (sky_east 16 h, sky_west 18.3 h, 1600x900; arms default, preset F-lite of `cloud_look_4.md`,
F-lite plus a field layout of `map.default_px=512 default_cycles=[6,6] default_coverage=0.3 default_coverage_swing=0.25
default_type=0.3`, `clouds.look.cov_boost=1`), read by the author and by Gemini Hydrogen and Neon (`look`):

1. Shapes are smooth clay-like lobes: no cauliflower, no relief inside the outline. A detail sweep (wm-ideas, same look) showed
   `detail_strength`, `detail_tile_m` and `render_scale` 1 change almost nothing; smaller base tiles with `base_erode` make bumps but
   shrink every cloud with them. Two causes: bump size is tied to cloud size, and the light march never sees the detail.
2. Layout: the built-in map is one sine swell, so separate cumulus need hand-set cycles; still a grid-like rhythm.
3. F-lite's bases are near black (reference: taupe / dusty rose); preset values, not code.
4. Sunset: the lower sky clips to white and stays blue-white (reference: orange gradient); exposure / sky, not the cloud pass.
5. Artifact: with F-lite at 18.3 h the god-ray pass draws hard-edged orange bars across the clouds (gone with `rays.enabled=false`);
   separate branch `fix/rays-low-sun`.
6. Strand cirrus (high layer mode 0) reads as scratches and hooks at F-lite's settings; preset values first.

| Node | Files | What | Check |
|---|---|---|---|
| N1-config | config.rs | `map.default_noise*`, `clouds.look.light_detail_samples`, `clouds.look.billow_tile_m` | core tests |
| N2-uniform | render.rs, clouds_common.wesl (struct), clouds.rs | uniform tail, filled per frame | layout pins, build, shot, same pixels |
| N3-map | nephthene_core lib.rs, new mapgen.rs | tileable rank-equalised fBm coverage field with domain warp, blended into the swell | unit tests with a red arm |
| N4-billow | clouds_common.wesl | base erosion from a separate tap at `billow_tile_m`, faded out near the base | same pixels, shot, skip_empty exact |
| N5-light-detail | clouds_march.wesl | first N light segments run the detail erosion (one call site kept) | same pixels, shot |
| N6-knobs | knobs.rs | panel sliders | core tests |
| N7-gates | tests/look_ref.rs | relief (direct-light high-pass), billows (roughness, area, skip_empty exact) | the gates |
| N8-cost | tests/cost.rs | `cost_clouds_light_detail` <= +0.5 ms | cost (Metal) |
| N9-preset (planner) | crates/nephthene_core/presets/*.json, docs | afternoon and sunset presets built from F-lite and the new knobs, judged against the reference with `look` | before/after read |

Executors: `quick` (Haiku) for mechanical nodes, `worker` (Sonnet) for N3 and N7. Sequential (one writer). Final: a fresh verifier.
Every knob is off by default: `/tmp/neph_same.sh` (defaults against a main build, max diff <= 1 level) and the golden test stay green.

Not in this slice: two high layers at once, noise mips changes, approximate Mie, sunset sky colour in code (preset exposure first).
