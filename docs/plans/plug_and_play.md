# Plan: plug and play (branch `plug/modules`, from main 29d27e3)

Nephthene should be usable a piece at a time: a host takes the sky alone, or sky + clouds, or everything, and picks a ready look
without learning 300 knobs.

| Node | Files | What | Check |
|---|---|---|---|
| P1-presets | nephthene_core: new `presets.rs`, `presets/*.json` (moved from examples/presets), lib.rs mod line | `Config::preset(name) -> Option<Config>` (the default config with the preset's partial JSON merged over it, the same merge as `--config`), `PRESETS: &[(&str, &str)]` (name, one-line description); presets embedded with `include_str!`, so no files at runtime | unit tests: every preset parses, merges, round-trips, and differs from the default; an unknown name is None |
| P2-modules | src/lib.rs, examples/sky.rs, tests/modules.rs | `Modules` (clouds, rain, storms, lightning, ground_fog, rays, orographic, panel; all on by default) on `NephthenePlugin` with `.without(Module::X)` / `.only(&[..])`; a module that is off is never added (no systems, passes or textures). The sky (clock, sun, atmosphere, Weather) is always on. Example: `--without a,b`, `--preset name` | smoke gate: each module off on its own, and sky-only, renders a shot (exit 0, PNG, no panic, no validation error); the default render is pixel-identical |
| P3-looks (planner) | presets/*.json | new presets: overcast, storm, foggy_dawn, clear_night, and a cheap one, judged with Gemini Neon | Neon read, shots |
| P4-docs | README, docs/decisions.md | "Plug and play" section: module table (what it draws, what it publishes, roughly what it costs), presets table, three code snippets (all, sky + clouds, a preset) | links resolve |

Defaults unchanged everywhere (same-pixel check, golden).
