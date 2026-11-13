# Plan: cloud look, slice 1 (branch `claude/cloud-look`)

Source: `docs/research/clouds_quality.md`, items 1-4 (all zero added texture taps). Every knob is off by default: the shipped
pixels stay bit-identical (golden test), the owner turns them on and judges the look.

| Node | Files | What | Check |
|---|---|---|---|
| N1-config | config.rs | `CloudLook`: `ms_octaves, ms_a, ms_b, ms_c, ms_fill, ms_k, edge_gain, density_top, base_rise, top_fade, base_erode, phase_g_fwd, phase_g_back, phase_back_mix` | core unit tests |
| N2-uniform | render.rs, clouds_common.wesl (struct), clouds.rs | fields at the tail of `CloudGpu` / `Clouds`, filled per frame | layout pins, build, shot |
| N3-ms | clouds_march.wesl | octave loop reads the knobs; diffuse fill `ms_fill / 4pi / (1 + ms_k od)` | golden, shot with fill on |
| N4-density | clouds_common.wesl | `gradient` reads `base_rise` / `top_fade`; `edge_gain`, `density_top` after the coverage remap | golden, shot |
| N5-billows | clouds_common.wesl | base taps eroded by their own Worley G, B, A (`base_erode`) | golden, G47, shot |
| N6-phase | common, march, shaft | `phase(u, c, k)` reads the three phase knobs | golden, shot |
| N7-knobs | knobs.rs | panel sliders and ranges | core unit tests |
| N8-gates | tests/look.rs | G48 fill brightens bodies, G49 edge gain crisps outlines, G50 billows roughen outlines + skip_empty holds | the gates |
| N9-cost | tests/cost.rs | `cost_clouds_look_knobs` <= +0.1 ms | cost test (Metal) |
| N10-docs | reference, README, bugs, decisions, handover | regenerate reference, rows | reference matches `--print-config` |

Order: sequential (one writer in the checkout). Executors: `quick` (Haiku). Final: one fresh verifier (Sonnet, read-only).

Not in this slice: approximate Mie (needs the paper's fit constants, and first the cause of the missing silver lining), detail in
the light march, blue noise, mips, high layer, curl and shear, bicubic upsample (report items 5-12).
