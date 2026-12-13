# Plan: cloud look 6, lighting ideas from Cloud Lab (branch `clouds/sky-cone`, from main b014b0a)

Source: [Cloud Lab](https://github.com/lovisdotio/cloud-lab) (Lovis Odin, WebGL 2, one cloud in a 112-160 voxel box). **The repository has
no licence, so no code is copied**: the techniques below are re-derived and written fresh; most come from the literature it cites
(Henyey-Greenstein, Bouthors 2008, Wrenninge 2015).

What makes its preview read as a real cumulus, against `docs/research/clouds_reference_gap.md`'s open gaps (blobby lobes, dark
backlit undersides, flat frontal light):

| Cloud Lab | Nephthene before | Here |
|---|---|---|
| Sky visibility from a widening cone of real density above each point (4 taps, coarser mips farther), plus a lower/side cone for the underside | Ambient occlusion assumes the column is as dense as the sample: no local relief | `clouds.look.sky_cone_m`, `sky_cone_taps`, `sky_cone_k`, `ground_cone_k` |
| In frontal light, occluded pockets get less light than sun-facing ridges | Nothing separates them when the sun is behind the viewer | tried as `clouds.look.relief`, missed its gate, removed |
| Phase with an isotropic share | Two lobes | tried as `clouds.look.phase_iso`, missed its gate, removed |
| Light from lit neighbours (mip-blurred illuminated mass), a 3D lighting cache | none | not now: needs a camera-local 3D cache (bounded box in Cloud Lab, a 90 km layer here) |
| Family-specific SDF scaffold (seeded ellipsoids) | weather-map noise field | not applicable to a weather layer |

Nodes: N1 config, N2 uniform, N3 shader, N4 panel, N5 gates, N6 cost. Then the planner updates the
presets and checks them against the reference shots with Gemini Neon (`look`), a fresh verifier, PR.
Every knob off by default; `/tmp/neph_same.sh` and the golden test stay green.

## Result

- Kept: `clouds.look.sky_cone_m`, `sky_cone_taps`, `sky_cone_k` (off by default), `ground_cone_k`; our own tap layout (octave-spaced, equal weights; a first draft reused Cloud Lab's tap distances, weights and falloff constant and was rejected by the verifier). G82 (the lower cone varies the ambient) green; the upper cone shows little (docs/bugs.md).
- Removed: relief and the isotropic phase share (gates red: they did not show).
- Presets: the lower cone, and a slower octave decay: four octaves with `ms_b` 0.3, chosen so the fourth order sees about 1/40 of the optical depth of the first ((1/40)^(1/3) = 0.29): a cumulus body is optical depth 20-90 through (docs/research/clouds_quality.md, multiple-scattering row), where the default halving leaves the last order about 1e-5 of the light. Tried first and invisible (Neon: no change): the fog's octave values (0.6 / 0.35, 3 octaves), `ms_fill` 1. Neon against the reference shots with the kept values: afternoon 3 -> 3.5, sunset 3 -> 3.5 (its absolute scores drift between runs; the direction held in every run). 