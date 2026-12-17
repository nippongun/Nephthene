//! Nephthene showcase: a place to watch the weather in. Procedural and asset-free: a 24 km square of terrain (a ridge across the
//! prevailing westerly with peaks near 2.8 km, a gap in it, a valley at about 300 m with a lake, foothills either side), ground
//! layers by slope and height (meadow, forest floor, scree and rock, bare high ground, snow) with world-space macro noise, Nephthene's
//! wetness and snow cover on top, conifers on the gentle slopes below the treeline, and a lake.
//!
//! It shares examples/sky.rs (included below as a module): the same arguments, config flags and headless shot harness, so every
//! `--shot` option of sky.rs works here (`--out`, `--size WxH`, `--settle`, `--seq`, `--live`, `--hour`, `--preset`, `--set`,
//! `--config`, `--without`, `--describe`). Poses are the `show_*` entries of examples/poses.json:
//! - `show_valley`: the valley floor looking south-west at the ridge's high massif (side-lit by the afternoon sun).
//! - `show_hillside`: the east foothills over the valley and the lake, the ridge behind.
//! - `show_peaks`: high over the valley, the peaks of the massif.
//! - `show_shore`: the lake's east shore looking west-north-west through the gap, toward the summer sunset.
//!
//! Headless (never opens a window): `cargo run --release --example showcase -- --shot show_valley --out shots --size 1920x1080`.
//! Weathers (the reference stills): clear afternoon `--preset fair_cumulus --hour 16`; sunset `--preset fair_cumulus_dusk --hour 18.85`;
//! rain `--hour 15 --set rain.force=1.0 --set clouds.coverage_override=0.85`; snow `--hour 13 --set air.mean_c=-8 --set rain.force=0.6
//! --set rain.cover_force=1.0 --set clouds.coverage_override=0.8` (cold air: the snow line drops below the valley, flakes fall, and
//! `rain.cover_force` skips the minutes the cover takes to build); a storm cell 6 km west of the camera `--hour 14 --settle 200 --set
//! 'storms.authored=[{"name":"s","kind":"cell","bearing_deg":270,"dist_m":6000,"born_hour":12.5}]' --set 'storms.force="s"'`.
//! `--set rain.capture=true` lets the trees shelter the ground under them from rain and snow.
//! Interactive (your terminal only): `cargo run --release --example showcase -- --pose show_valley`, controls as in sky.rs.
#[path = "sky.rs"]
#[allow(dead_code)]
mod sky;

use bevy::{
    camera::visibility::VisibilityRange,
    asset::{load_internal_asset, uuid_handle},
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, light_consts::lux},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
    asset::RenderAssetUsages,
};
use nephthene::{Ground, NephtheneSun, Surfaces, Weather, core::rain::{Ground as _, HeightGrid}};
use serde::Deserialize;
use serde_json::Value;
use sky::{Cam, SurfaceGpu};

type ShowMaterial = ExtendedMaterial<StandardMaterial, ShowSurface>;
const SHOW_SHADER: Handle<Shader> = uuid_handle!("3f9b6d21-7c4e-4a85-b0d2-91e6a3c47f58");

#[derive(Asset, TypePath, AsBindGroup, Clone, Default)]
struct ShowSurface { #[uniform(100)] gpu: ShowGpu }
impl MaterialExtension for ShowSurface {
    fn fragment_shader() -> ShaderRef { SHOW_SHADER.into() }
}

/// Uniform for showcase_surface.wesl (field order identical in the shader): sky.rs's weather surface, the air's snow line and the
/// height above which old snow lies all year (patchy, in hollows).
#[derive(Clone, Copy, Default, ShaderType)]
struct ShowGpu { s: SurfaceGpu, snow_line_m: f32, firn_m: f32 }

/// The place's look: its own values, not the library's.
const SIZE_M: f32 = 24_000.0;
const CELL_M: f32 = 50.0;
const VALLEY_M: f32 = 300.0;
const LAKE: Vec2 = Vec2::new(2000.0, -600.0);
const LAKE_R: Vec2 = Vec2::new(1000.0, 1700.0);
const WATER_M: f32 = 290.0;
const FIRN_M: f32 = 2650.0;
/// The plain at the map's edges, under the lake's floor, where the ground disc beyond takes over.
const PLAIN_M: f32 = 250.0;
const TREELINE_M: f32 = 1750.0;
/// This place's config defaults, merged after `--preset` and before `--config` / `--set`: clear-day visibility over the 24 km map
/// (the library's 9 km haze hides the far side of the valley), and the far cloud steps off (`clouds.far_lod`: with them, far clouds
/// behind a mountain draw as rectangular blocks along its silhouette; a library bug, reproduced in sky.rs `--mountains`).
const BASE: &str = r#"{"fog": {"visibility_m": 40000.0}, "clouds": {"far_lod": {"enabled": false}}}"#;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // `--film clip.json`: the clip's own arguments first (they win over the command line's), then the shot it renders.
    let film = args.iter().position(|a| a == "--film").map(|i| {
        let path = args.get(i + 1).cloned().unwrap_or_else(|| fail("--film clip.json"));
        args.drain(i..i + 2);
        Film::load(&path)
    });
    if let Some(f) = &film {
        let c = &f.clip;
        let mut a = c.args.clone();
        a.extend(["--shot".into(), "show_valley".into(), "--size".into(), format!("{}x{}", c.size[0], c.size[1]), "--seq".into(),
            format!("{},{}", f.frames(), c.every), "--settle".into(), c.settle.to_string(), "--timeout".into(), "86400".into()]);
        a.append(&mut args);
        args = a;
    }
    sky::run_with(args, BASE, |app, _| {
        load_internal_asset!(app, SHOW_SHADER, "showcase_surface.wesl", Shader::from_wesl);
        if let Some(f) = film {
            println!("FILM {} frames, a frame every {} updates", f.frames(), f.clip.every);
            app.insert_resource(f).add_systems(PostStartup, film_start)
                .add_systems(Update, direct.before(sky::drive).before(nephthene::NephtheneSet::Tick));
        }
        app.insert_resource(Ground(terrain()))
            .insert_resource(DirectionalLightShadowMap { size: 4096 })
            .add_plugins(MaterialPlugin::<ShowMaterial>::default())
            .add_systems(Startup, scene)
            .add_systems(Update, (far_plane, weather_look.after(nephthene::NephtheneSet::Drive)));
    });
}

// ---------------------------------------------------------------- terrain

/// Integer lattice hash to 0..1.
fn hash(i: i32, j: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 0x00ff_ffff as f32
}

/// Gradient noise at (x, z) in lattice units, about -0.7..0.7.
fn noise(x: f32, z: f32) -> f32 {
    let (i, j) = (x.floor(), z.floor());
    let (fx, fz) = (x - i, z - j);
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let g = |di: i32, dj: i32| {
        let a = hash(i as i32 + di, j as i32 + dj) * std::f32::consts::TAU;
        a.cos() * (fx - di as f32) + a.sin() * (fz - dj as f32)
    };
    let (ab, cd) = (g(0, 0) + (g(1, 0) - g(0, 0)) * fade(fx), g(0, 1) + (g(1, 1) - g(0, 1)) * fade(fx));
    ab + (cd - ab) * fade(fz)
}

/// `oct` octaves of noise from wavelength `wl` (m) down, each half the last, about -0.7..0.7.
fn fbm(x: f32, z: f32, wl: f32, oct: u32) -> f32 {
    let (mut sum, mut norm, mut amp, mut f) = (0.0, 0.0, 1.0, 1.0 / wl);
    for o in 0..oct {
        sum += amp * noise(x * f + o as f32 * 17.3, z * f - o as f32 * 9.1);
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

/// Ridged multifractal 0..1 from a 7 km wavelength down to about 100 m: sharp crests, detail gathered on the ridges.
fn ridged(x: f32, z: f32) -> f32 {
    let (mut sum, mut norm, mut amp, mut f, mut w) = (0.0, 0.0, 1.0, 1.0 / 7000.0, 1.0f32);
    for o in 0..7 {
        let v = (1.0 - noise(x * f + o as f32 * 31.7, z * f + o as f32 * 5.3).abs() * 1.4).clamp(0.0, 1.0);
        let v = v * v * w;
        w = (v * 1.6).clamp(0.0, 1.0);
        sum += amp * v;
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Height (m) at world (x, z); +x east, +z north (Nephthene's sun). A ridge runs north-south 3.5 km west of the centre: a high massif
/// in the south, a gap near z = 2 km (west-north-west of the lake, where the summer sun sets) and a lower ridge in the north. The valley east of it holds the lake; foothills rise east and west.
fn height(x: f32, z: f32) -> f32 {
    let crest = -3500.0 + 900.0 * (z / 6000.0).sin() + 500.0 * noise(z / 4000.0, 3.7);
    let across = smoothstep(5500.0, 0.0, (x - crest).abs());
    let massif = smoothstep(-11500.0, -8500.0, z) * (1.0 - smoothstep(-2000.0, 1500.0, z));
    let north = 0.55 * smoothstep(3000.0, 6500.0, z) * (1.0 - smoothstep(9000.0, 11500.0, z));
    let along = 0.12 + 0.88 * massif.max(north);
    let ridge = across * along * (3700.0 * ridged(x, z).powf(1.3) + 120.0 * fbm(x, z + 400.0, 700.0, 3));
    // Foothills either side of the valley; the valley axis wanders, its floor rises gently to the south.
    let axis = 2000.0 + 600.0 * (z / 7000.0).sin();
    let floor = smoothstep(3000.0, 1200.0, (x - axis).abs());
    let rise = 650.0 * smoothstep(4000.0, 8500.0, x) + 250.0 * smoothstep(-6000.0, -9500.0, x);
    let hills = (rise + 450.0 * (fbm(x, z, 3500.0, 4) + 0.35).max(0.0)) * (1.0 - floor);
    let detail = (90.0 * fbm(x + 900.0, z, 1200.0, 3) + 18.0 * fbm(x, z - 700.0, 260.0, 2)) * (1.0 - 0.8 * floor);
    let valley = VALLEY_M + 6.0 + 10.0 * fbm(x, z, 2000.0, 2) - 0.004 * z.min(0.0);
    let mut y = valley + ridge + hills + detail.max(-0.8 * (ridge + hills));
    // The lake: a bowl down to 22 m under the water.
    let d = ((Vec2::new(x, z) - LAKE) / LAKE_R).length() + 0.15 * noise(x / 700.0, z / 700.0);
    y += (WATER_M - 22.0 - y).min(0.0) * (1.0 - smoothstep(0.6, 1.3, d));
    // Fall to the plain at the edges so the terrain meets the ground disc beyond it.
    let edge = smoothstep(SIZE_M / 2.0, SIZE_M / 2.0 - 3000.0, x.abs().max(z.abs()));
    PLAIN_M + (y - PLAIN_M) * edge
}

fn terrain() -> HeightGrid {
    let n = (SIZE_M / CELL_M) as u32;
    let (min_x, max_z) = (-SIZE_M / 2.0, SIZE_M / 2.0);
    let y = (0..n * n).map(|k| height(min_x + ((k % n) as f32 + 0.5) * CELL_M, max_z - ((k / n) as f32 + 0.5) * CELL_M)).collect();
    HeightGrid { min_x, max_z, cell_m: CELL_M, w: n, h: n, y }
}

/// Up component of the ground normal at (x, z), from the grid.
fn up(g: &HeightGrid, x: f32, z: f32) -> f32 {
    let d = g.cell_m;
    let (sx, sz) = ((g.height(x + d, z) - g.height(x - d, z)) / (2.0 * d), (g.height(x, z + d) - g.height(x, z - d)) / (2.0 * d));
    1.0 / (1.0 + sx * sx + sz * sz).sqrt()
}

/// Forest density 0..1: patches on gentle slopes between the lake shore and the treeline. The ground shader darkens to forest floor
/// by it (vertex colour red) and the trees are scattered by it.
fn forest(g: &HeightGrid, x: f32, z: f32) -> f32 {
    let h = g.height(x, z);
    let line = TREELINE_M + 250.0 * noise(x / 3000.0, z / 3000.0);
    // Copses on the valley floor, full forest from 90 m above it.
    let band = (0.45 + 0.55 * smoothstep(VALLEY_M + 25.0, VALLEY_M + 90.0, h)) * smoothstep(WATER_M + 4.0, WATER_M + 12.0, h) * (1.0 - smoothstep(line - 200.0, line, h));
    let patch = smoothstep(-0.12, 0.12, fbm(x + 5000.0, z - 3000.0, 2200.0, 4) - 0.08);
    band * patch * smoothstep(0.7, 0.85, up(g, x, z))
}

// ---------------------------------------------------------------- scene

fn scene(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut show: ResMut<Assets<ShowMaterial>>, ground: Res<Ground>) {
    let g = &ground.0;
    let surface = |forest: f32| ShowMaterial {
        base: StandardMaterial { base_color: Color::linear_rgb(forest, 0.0, 0.0), perceptual_roughness: 0.9, reflectance: 0.3, ..default() },
        extension: ShowSurface::default(),
    };
    // Vertex colours in the terrain mesh's vertex order (sky::terrain_mesh: cell centres, rows from +z to -z).
    let col: Vec<[f32; 4]> = (0..g.w * g.h).map(|k| {
        let (x, z) = (g.min_x + ((k % g.w) as f32 + 0.5) * g.cell_m, g.max_z - ((k / g.w) as f32 + 0.5) * g.cell_m);
        [forest(g, x, z), 0.0, 0.0, 1.0]
    }).collect();
    let mesh = sky::terrain_mesh(g).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col);
    commands.spawn((Name::new("Terrain"), Mesh3d(meshes.add(mesh)), MeshMaterial3d(show.add(surface(1.0)))));
    // Beyond the terrain: the curved ground disc, just under the edge plain (and the lake's floor).
    commands.spawn((Name::new("Plain"), Mesh3d(meshes.add(sky::ground_disc())), MeshMaterial3d(show.add(surface(0.0))), Transform::from_xyz(0.0, PLAIN_M - 1.0, 0.0)));
    // The lake: the same shader, base colour green 1 selects its water branch.
    let water = show.add(ShowMaterial { base: StandardMaterial { base_color: Color::linear_rgb(0.0, 1.0, 0.0), reflectance: 0.35, ..default() }, extension: ShowSurface::default() });
    commands.spawn((Name::new("Lake"), Mesh3d(meshes.add(Plane3d::default().mesh().size(LAKE_R.x * 3.0, LAKE_R.y * 3.0))), MeshMaterial3d(water),
        Transform::from_xyz(LAKE.x, WATER_M, LAKE.y)));
    trees(&mut commands, &mut meshes, &mut mats, g);
    commands.spawn((
        NephtheneSun, DirectionalLight { illuminance: lux::RAW_SUNLIGHT, shadow_maps_enabled: true, ..default() },
        CascadeShadowConfigBuilder { num_cascades: 4, maximum_distance: 12_000.0, first_cascade_far_bound: 250.0, overlap_proportion: 0.2, ..default() }.build(),
        Transform::default(),
    ));
}

/// Conifers, two levels of detail merged into one mesh per 1 km tile each: near a tile (its centre within `NEAR_M`) every tree is a
/// trunk under five to nine drooping tiers with ragged rims; farther away, three stacked cones. Candidates on a jittered 36 m grid are
/// kept by the forest density and each grows a clump of one to five trees of one of three kinds (spruce, fir, a young tree), leaning a
/// little. Boulders lie in the near tiles only: scattered in the meadows, dense on scree.
fn trees(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, g: &HeightGrid) {
    const STEP: f32 = 36.0;
    const TILE: f32 = 1000.0;
    const NEAR_M: f32 = 2800.0;
    let tiles = (SIZE_M / TILE) as usize;
    let tile = |x: f32, z: f32| ((((z - g.max_z + SIZE_M) / TILE) as usize).min(tiles - 1)) * tiles + (((x - g.min_x) / TILE) as usize).min(tiles - 1);
    let mut near: Vec<Part> = (0..tiles * tiles).map(|_| Part::default()).collect();
    let mut far: Vec<Part> = (0..tiles * tiles).map(|_| Part::default()).collect();
    let n = (SIZE_M / STEP) as i32;
    let mut count = 0;
    for j in 0..n {
        for i in 0..n {
            let (cx, cz) = (g.min_x + (i as f32 + hash(i, j)) * STEP, g.max_z - SIZE_M + (j as f32 + hash(j, i + 7)) * STEP);
            let f = forest(g, cx, cz);
            if hash(i + 31, j - 17) > f * 1.4 { continue; }
            for t in 0..1 + (hash(i - 5, j + 3) * 5.0 * f) as i32 {
                let r = |s: i32| hash(i * 4 + t + s * 977, j * 4 - t + s * 131);
                let (x, z) = (cx + (r(1) - 0.5) * 22.0, cz + (r(2) - 0.5) * 22.0);
                let y = g.height(x, z);
                let k = tile(x, z);
                // Kind: spruce (narrow, dark, many tiers) more often higher up, fir (broad, lighter, fewer tiers), or a young tree.
                let hi = smoothstep(VALLEY_M + 100.0, TREELINE_M, y);
                let kind = if r(3) < 0.18 { 2 } else if r(4) < 0.45 + 0.4 * hi { 0 } else { 1 };
                let (hgt, width, tiers, crown) = match kind {
                    0 => (16.0 + 18.0 * r(5), 0.2 + 0.06 * r(6), 7 + (r(7) * 3.0) as u32, [0.020, 0.040, 0.022]),
                    1 => (11.0 + 12.0 * r(5), 0.28 + 0.08 * r(6), 5 + (r(7) * 2.0) as u32, [0.034, 0.056, 0.022]),
                    _ => (3.0 + 6.0 * r(5), 0.3 + 0.08 * r(6), 4 + (r(7) * 2.0) as u32, [0.036, 0.066, 0.030]),
                };
                // Smaller and sparser toward the treeline; shade from tree to tree.
                let hgt = hgt * (1.0 - 0.45 * hi);
                let shade = 0.65 + 0.7 * r(8);
                let crown = [crown[0] * shade * (0.8 + 0.4 * r(9)), crown[1] * shade, crown[2] * shade * (0.8 + 0.4 * r(10)), 1.0];
                let lean = Vec3::new((r(11) - 0.5) * 0.08, 1.0, (r(12) - 0.5) * 0.08).normalize();
                let base = Vec3::new(x, y - 0.5, z);
                near[k].conifer(base, lean, hgt, hgt * width, tiers, crown, (i * 131 + j * 7 + t) as u32);
                far[k].cones(base, lean, hgt, hgt * width, crown);
                count += 1;
            }
        }
    }
    // Boulders on a jittered 9 m grid, only where a near tile can show them.
    const ROCK_STEP: f32 = 9.0;
    let m = (SIZE_M / ROCK_STEP) as i32;
    let mut rocks = 0;
    for j in 0..m {
        for i in 0..m {
            let (x, z) = (g.min_x + (i as f32 + hash(i - 3, j + 11)) * ROCK_STEP, g.max_z - SIZE_M + (j as f32 + hash(j + 5, i - 9)) * ROCK_STEP);
            if x.abs().max(z.abs()) > SIZE_M / 2.0 - 3500.0 { continue; }
            let y = g.height(x, z);
            if y < WATER_M + 1.5 { continue; }
            let steep = smoothstep(0.92, 0.75, up(g, x, z));
            // Clusters: a 150 m noise patch gates them, scree (steep or high) is thick with them.
            let patch = smoothstep(0.05, 0.35, fbm(x - 1700.0, z + 2900.0, 150.0, 2));
            let want = 0.012 + 0.25 * patch * (0.15 + steep.max(smoothstep(1500.0, 2200.0, y)));
            if hash(i + 101, j - 77) > want { continue; }
            let r = |s: i32| hash(i * 3 + s * 389, j * 5 - s * 211);
            let size = 0.3 + 1.7 * r(1) * r(2) + 1.5 * steep * r(3);
            near[tile(x, z)].boulder(Vec3::new(x, y, z), size, r(4), (i * 7919 + j) as u32);
            rocks += 1;
        }
    }
    println!("SHOWCASE trees {count} boulders {rocks}");
    let mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.85, reflectance: 0.2, ..default() });
    for (lod, parts) in [(VisibilityRange::abrupt(0.0, NEAR_M), near), (VisibilityRange::abrupt(NEAR_M, 1.0e9), far)] {
        let lod = VisibilityRange { use_aabb: true, ..lod };
        for p in parts.into_iter().filter(|p| !p.pos.is_empty()) {
            let m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p.pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, p.nrm)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, p.col).with_inserted_indices(Indices::U32(p.idx));
            commands.spawn((Name::new("Trees"), Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone()), lod.clone()));
        }
    }
}

/// A small deterministic random stream for one prop.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 { self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453); hash(self.0 as i32, 0x2c1b) }
    fn pm(&mut self, a: f32) -> f32 { (self.next() - 0.5) * 2.0 * a }
}

#[derive(Default)]
struct Part { pos: Vec<[f32; 3]>, nrm: Vec<[f32; 3]>, col: Vec<[f32; 4]>, idx: Vec<u32> }
impl Part {
    fn vert(&mut self, p: Vec3, n: Vec3, c: [f32; 4]) -> u32 {
        self.pos.push(p.to_array());
        self.nrm.push(n.normalize_or(Vec3::Y).to_array());
        self.col.push(c);
        self.pos.len() as u32 - 1
    }

    /// A tapered five-sided trunk from `p` along `axis` to height `top`, radius `rad` at the foot.
    fn trunk(&mut self, p: Vec3, axis: Vec3, top: f32, rad: f32, c: [f32; 4]) {
        let (u, v) = axis.any_orthonormal_pair();
        let b = self.pos.len() as u32;
        for k in 0..5 {
            let a = k as f32 / 5.0 * std::f32::consts::TAU;
            let d = u * a.cos() + v * a.sin();
            self.vert(p + d * rad, d, c);
            self.vert(p + axis * top + d * rad * 0.35, d, c);
        }
        for k in 0..5 { let (a, n) = (b + 2 * k, b + 2 * ((k + 1) % 5)); self.idx.extend([a, a + 1, n + 1, a, n + 1, n]); }
    }

    /// A conifer at `p` (base) growing along `axis`, `h` tall, crown radius `r`, `tiers` drooping whorls: each a fan from a point on
    /// the stem through a ring at half its reach (raised) to a ragged rim of branch tips that hang below where they leave the stem. Tips
    /// are lighter (sunlit needles), the inside darker, the lower tiers darker still.
    fn conifer(&mut self, p: Vec3, axis: Vec3, h: f32, r: f32, tiers: u32, crown: [f32; 4], seed: u32) {
        const M: u32 = 11;
        let mut rng = Rng(seed);
        self.trunk(p, axis, 0.75 * h, 0.05 * r + 0.08, [0.035, 0.026, 0.018, 1.0]);
        let (u, v) = axis.any_orthonormal_pair();
        let tint = |c: [f32; 4], k: f32| [c[0] * k, c[1] * k, c[2] * k, 1.0];
        let bottom = 0.14 + 0.1 * rng.next();
        for tier in 0..tiers {
            let s = tier as f32 / tiers as f32;
            // Stem point of this whorl, its reach (a narrowing profile with a rounded top) and how far its tips hang.
            let y0 = h * (bottom + (1.0 - bottom) * s) + rng.pm(0.25) * h / tiers as f32;
            let reach = r * (1.0 - s).powf(0.85) * (0.85 + 0.3 * rng.next()) + 0.08 * r;
            let top = p + axis * (y0 + (1.0 - bottom) * h / tiers as f32 * 1.7).min(h);
            let droop = reach * (0.3 + 0.25 * rng.next());
            let light = 0.55 + 0.45 * s;
            let spin = rng.next() * std::f32::consts::TAU;
            let apex = self.vert(top, axis, tint(crown, 1.1 * light));
            let b = self.pos.len() as u32;
            for k in 0..M {
                let a = spin + (k as f32 + rng.pm(0.3)) / M as f32 * std::f32::consts::TAU;
                let d = u * a.cos() + v * a.sin();
                // Alternate long and short branches, each jittered: a ragged, uneven rim.
                let len = reach * if k % 2 == 0 { 0.95 + rng.pm(0.18) } else { 0.62 + rng.pm(0.18) };
                let stem = p + axis * y0;
                let mid = stem + d * len * 0.5 + axis * (top - stem).length() * 0.35;
                let tip = stem + d * len - axis * droop * (len / reach);
                let n = d * 0.8 + axis * 0.6;
                let jitter = 0.85 + 0.3 * rng.next();
                self.vert(mid, n, tint(crown, 0.55 * light * jitter));
                self.vert(tip, d + axis * 0.2, tint(crown, 1.35 * light * jitter));
            }
            for k in 0..M {
                let (m0, t0, m1, t1) = (b + 2 * k, b + 2 * k + 1, b + 2 * ((k + 1) % M), b + 2 * ((k + 1) % M) + 1);
                self.idx.extend([m0, apex, m1, m0, m1, t1, m0, t1, t0]);
                // Underside (seen from below a crown, and from the far side through gaps).
                self.idx.extend([t0, t1, m1, t0, m1, m0]);
            }
        }
    }

    /// The far version: three stacked cones on a trunk, axis leaning like the near one.
    fn cones(&mut self, p: Vec3, axis: Vec3, h: f32, r: f32, crown: [f32; 4]) {
        const SIDES: u32 = 5;
        let (u, v) = axis.any_orthonormal_pair();
        self.trunk(p, axis, 0.2 * h, 0.06 * r, [0.03, 0.025, 0.02, 1.0]);
        for (y0, y1, rr) in [(0.12, 0.55, 1.0), (0.35, 0.8, 0.78), (0.6, 1.0, 0.5)] {
            let (b, (y0, y1, rr)) = (self.pos.len() as u32, (y0 * h, y1 * h, rr * r));
            for k in 0..SIDES {
                let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
                let d = u * a.cos() + v * a.sin();
                // Darker at the rim: the tier above shades it.
                self.vert(p + axis * y0 + d * rr, d * (y1 - y0) + axis * rr, crown.map(|v| v * 0.55));
            }
            let apex = self.vert(p + axis * y1, axis, crown);
            for k in 0..SIDES { self.idx.extend([b + k, apex, b + (k + 1) % SIDES]); }
        }
    }

    /// A boulder at `p` about `size` m across, half buried: a squashed, dented octahedron-based blob (two rings of six), lichen grey
    /// to brown by `tone`.
    fn boulder(&mut self, p: Vec3, size: f32, tone: f32, seed: u32) {
        let mut rng = Rng(seed);
        let c = { let k = 0.08 + 0.08 * rng.next(); [k * (1.0 + 0.25 * tone), k * (1.0 + 0.1 * tone), k * 0.95, 1.0] };
        let (sx, sy, sz) = (size * (0.8 + 0.4 * rng.next()), size * (0.45 + 0.25 * rng.next()), size * (0.8 + 0.4 * rng.next()));
        let spin = rng.next() * std::f32::consts::TAU;
        let at = |a: f32, e: f32, k: f32| Vec3::new(a.cos() * e.cos() * sx, e.sin() * sy, a.sin() * e.cos() * sz) * 0.5 * k;
        let top = self.vert(p + Vec3::Y * sy * 0.45, Vec3::Y, c.map(|v| v * 1.15));
        let b = self.pos.len() as u32;
        for (ring, e) in [(0, 0.45f32), (1, -0.35f32)] {
            for k in 0..6 {
                let a = spin + (k as f32 + 0.5 * ring as f32 + rng.pm(0.2)) / 6.0 * std::f32::consts::TAU;
                let q = at(a, e, 0.85 + 0.3 * rng.next());
                self.vert(p + q, q / Vec3::new(sx, sy, sz), c.map(|v| v * (0.85 + 0.3 * rng.next())));
            }
        }
        for k in 0..6 {
            let (a0, a1, l0, l1) = (b + k, b + (k + 1) % 6, b + 6 + k, b + 6 + (k + 1) % 6);
            self.idx.extend([top, a1, a0, a0, a1, l0, a1, l1, l0]);
        }
    }
}

// ---------------------------------------------------------------- per frame

/// The landscape is seen across 30 km; the shared camera's far plane is 20 km.
fn far_plane(mut q: Query<&mut Projection, Added<Cam>>) {
    for mut p in &mut q { if let Projection::Perspective(p) = &mut *p { p.far = 60_000.0; } }
}

/// Nephthene's state into this place's materials: wetness and snow cover at the camera (`Surfaces`), the air's snow line.
fn weather_look(surfaces: Surfaces, wx: Res<Weather>, cam: Query<&GlobalTransform, With<Cam>>, mut show: ResMut<Assets<ShowMaterial>>,
    ground: Res<Ground>, mut once: Local<bool>) {
    let p = cam.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let s = surfaces.at(p.x, p.z);
    let gpu = ShowGpu { s: sky::surface_gpu(&wx.cfg.rain, s), snow_line_m: wx.air.snow_line_m, firn_m: FIRN_M };
    for (_, m) in show.iter_mut() { m.extension.gpu = gpu; }
    if !*once && cam.iter().next().is_some() {
        println!("SHOWCASE camera at {:.0} m, ground under it {:.0} m, snow line {:.0} m", p.y, ground.0.height(p.x, p.z), wx.air.snow_line_m);
        *once = true;
    }
}

// ---------------------------------------------------------------- film director

/// `--film clip.json`: a scripted shot. The camera follows `camera` keys (Catmull-Rom through positions, look-at points and fields of
/// view), the weather follows `weather` keys; the run renders `duration_s * fps + 1` frames, one every `every` updates of the fixed
/// 60 Hz step after `settle` updates at the first keys, as `<pose>_NN.png` in `--out`.
#[derive(Deserialize)]
struct Clip {
    /// sky.rs arguments for the run (`--preset`, `--hour`, `--set`, `--without`, ...): the startup config.
    #[serde(default)] args: Vec<String>,
    duration_s: f32, fps: f32, every: u32, settle: u32, size: [u32; 2],
    camera: Vec<CamKey>,
    #[serde(default)] weather: Vec<WxKey>,
}
/// A camera key at `t` s; `agl`: `pos.y` is metres above the ground there.
#[derive(Deserialize, Clone, Copy)]
struct CamKey { t: f32, pos: Vec3, look_at: Vec3, fov_deg: f32, #[serde(default)] agl: bool }
/// Weather at `t` s: config paths (as `--set`) to JSON values. Numbers and arrays of numbers ease (smoothstep) to the next key of the
/// same path; anything else switches when its key is reached. `hour` is the clock (not a config path).
#[derive(Deserialize)]
struct WxKey { t: f32, set: serde_json::Map<String, Value> }

#[derive(Resource)]
struct Film { clip: Clip, tracks: Vec<(String, Vec<(f32, Value)>)> }
impl Film {
    fn load(path: &str) -> Film {
        let s = std::fs::read_to_string(path).unwrap_or_else(|e| fail(&format!("{path}: {e}")));
        let mut clip: Clip = serde_json::from_str(&s).unwrap_or_else(|e| fail(&format!("{path}: {e}")));
        if clip.camera.is_empty() || clip.every == 0 || clip.fps <= 0.0 { fail(&format!("{path}: want camera keys, every >= 1, fps > 0")); }
        clip.camera.sort_by(|a, b| a.t.total_cmp(&b.t));
        clip.weather.sort_by(|a, b| a.t.total_cmp(&b.t));
        let mut tracks: Vec<(String, Vec<(f32, Value)>)> = vec![];
        for k in &clip.weather {
            for (p, v) in &k.set {
                match tracks.iter_mut().find(|(q, _)| q == p) {
                    Some((_, keys)) => keys.push((k.t, v.clone())),
                    None => tracks.push((p.clone(), vec![(k.t, v.clone())])),
                }
            }
        }
        Film { clip, tracks }
    }
    fn frames(&self) -> u32 { (self.clip.duration_s * self.clip.fps).round() as u32 + 1 }
    /// Film seconds at this update: 0 through the settle, then 1 / (every * fps) per update.
    fn time(&self, shot: &sky::Shot) -> f32 {
        let f = if shot.fired { shot.frames + 1 } else { 0 };
        (f as f32 / (self.clip.every as f32 * self.clip.fps)).min(self.clip.duration_s)
    }
    fn camera(&self, t: f32) -> (Vec3, Vec3, f32) {
        let k = &self.clip.camera;
        let i = k.iter().rposition(|c| c.t <= t).unwrap_or(0);
        if i + 1 >= k.len() { return (k[i].pos, k[i].look_at, k[i].fov_deg); }
        let (a, b) = (k[i], k[i + 1]);
        let (p, n) = (k[i.saturating_sub(1)], k[(i + 2).min(k.len() - 1)]);
        let u = ((t - a.t) / (b.t - a.t).max(1e-6)).clamp(0.0, 1.0);
        let dt = b.t - a.t;
        // Cubic Hermite with Catmull-Rom tangents over uneven key times (velocity continuous across keys); flat at the ends.
        let tan = |l: &CamKey, r: &CamKey, f: &dyn Fn(&CamKey) -> Vec3| if r.t > l.t { (f(r) - f(l)) / (r.t - l.t) * dt } else { Vec3::ZERO };
        let herm = |f: &dyn Fn(&CamKey) -> Vec3| {
            let (m0, m1) = (if i == 0 { Vec3::ZERO } else { tan(&p, &b, f) }, if i + 2 >= k.len() { Vec3::ZERO } else { tan(&a, &n, f) });
            let (u2, u3) = (u * u, u * u * u);
            f(&a) * (2.0 * u3 - 3.0 * u2 + 1.0) + m0 * (u3 - 2.0 * u2 + u) + f(&b) * (-2.0 * u3 + 3.0 * u2) + m1 * (u3 - u2)
        };
        (herm(&|c| c.pos), herm(&|c| c.look_at), herm(&|c| Vec3::splat(c.fov_deg)).x)
    }
}

/// A track's value at `t`: numbers (and arrays of numbers) eased between keys, others held from the last key reached.
fn track_at(keys: &[(f32, Value)], t: f32) -> Value {
    let i = keys.iter().rposition(|(kt, _)| *kt <= t).unwrap_or(0);
    let Some((t1, b)) = keys.get(i + 1).filter(|_| keys[i].0 <= t) else { return keys[i].1.clone() };
    let (t0, a) = (keys[i].0, &keys[i].1);
    let u = smoothstep(t0, *t1, t) as f64;
    let mix = |x: &Value, y: &Value| Some(serde_json::json!(x.as_f64()? + (y.as_f64()? - x.as_f64()?) * u));
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() =>
            x.iter().zip(y).map(|(x, y)| mix(x, y)).collect::<Option<Vec<_>>>().map_or(a.clone(), Value::Array),
        _ => mix(a, b).unwrap_or_else(|| a.clone()),
    }
}

/// Keys with `agl` give the camera's height above the ground under it; then the camera at the clip's first key before anything reads it.
fn film_start(mut film: ResMut<Film>, ground: Res<Ground>, mut cam: Query<(&mut Transform, &mut GlobalTransform), With<Cam>>) {
    for k in film.clip.camera.iter_mut().filter(|k| k.agl) { k.pos.y += ground.0.height(k.pos.x, k.pos.z); k.agl = false; }
    let (p, l, _) = film.camera(0.0);
    for (mut t, mut g) in &mut cam { *t = Transform::from_translation(p).looking_at(l, Vec3::Y); *g = GlobalTransform::from(*t); }
}

/// Each update: the camera and the weather at the clip's time. The weather goes in the way the panel edits it live: `Weather.cfg`
/// (`set_path`, only when a value changed), the clock (`Weather.hour`), the panel's coverage override and `RainState.force`.
fn direct(film: Res<Film>, shot: Res<sky::Shot>, mut wx: ResMut<Weather>, rain: Option<ResMut<nephthene::RainState>>,
    #[cfg(feature = "panel")] panel: Option<ResMut<nephthene::Panel>>, mut cam: Query<(&mut Transform, &mut Projection), With<Cam>>,
    mut last: Local<Vec<Option<Value>>>) {
    let t = film.time(&shot);
    let (p, l, fov) = film.camera(t);
    for (mut tr, mut pr) in &mut cam {
        *tr = Transform::from_translation(p).looking_at(l, Vec3::Y);
        if let Projection::Perspective(pp) = &mut *pr { pp.fov = fov.to_radians(); }
    }
    last.resize(film.tracks.len(), None);
    let (mut rain, mut cov) = (rain, None);
    for (k, (path, keys)) in film.tracks.iter().enumerate() {
        let v = track_at(keys, t);
        let num = v.as_f64().map(|x| x as f32);
        match path.as_str() {
            "hour" => { if let Some(h) = num { wx.hour = h.rem_euclid(24.0); } continue; }
            "clouds.coverage_override" => cov = Some(num),
            "rain.force" => if let Some(r) = rain.as_mut() { r.force = num; },
            // The clock's rate, as the panel's rate select sets it (with `--live`; a shot's clock is otherwise frozen).
            "clock.minutes_per_second" => if let Some(m) = num { wx.rate = m / 60.0; },
            _ => {}
        }
        if last[k].as_ref() == Some(&v) { continue; }
        wx.cfg.set_path(path, &v.to_string()).unwrap_or_else(|e| fail(&e));
        last[k] = Some(v);
    }
    #[cfg(feature = "panel")]
    if let (Some(c), Some(mut d)) = (cov, panel) { d.0.coverage = c; }
    #[cfg(not(feature = "panel"))]
    let _ = cov;
}

fn fail(m: &str) -> ! { eprintln!("{m}"); std::process::exit(4) }
