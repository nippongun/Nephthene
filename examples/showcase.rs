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
    sky::run(BASE, |app, _| {
        load_internal_asset!(app, SHOW_SHADER, "showcase_surface.wesl", Shader::from_wesl);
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

/// Conifers: three stacked cones on a trunk, merged into one mesh per 2 km tile (a few hundred thousand vertices in all). Candidates on
/// a jittered 30 m grid are kept by the forest density and each grows a clump of one to three trees.
fn trees(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, g: &HeightGrid) {
    const STEP: f32 = 36.0;
    const TILE: f32 = 2000.0;
    let tiles = (SIZE_M / TILE) as usize;
    let mut parts: Vec<Part> = (0..tiles * tiles).map(|_| Part::default()).collect();
    let n = (SIZE_M / STEP) as i32;
    let mut count = 0;
    for j in 0..n {
        for i in 0..n {
            let (cx, cz) = (g.min_x + (i as f32 + hash(i, j)) * STEP, g.max_z - SIZE_M + (j as f32 + hash(j, i + 7)) * STEP);
            let f = forest(g, cx, cz);
            if hash(i + 31, j - 17) > f * 1.4 { continue; }
            for t in 0..1 + (hash(i - 5, j + 3) * 5.0 * f) as i32 {
                let r = |s: i32| hash(i * 4 + t + s, j * 4 - t);
                let (x, z) = (cx + (r(1) - 0.5) * 22.0, cz + (r(2) - 0.5) * 22.0);
                let k = ((((z - g.max_z + SIZE_M) / TILE) as usize).min(tiles - 1)) * tiles + (((x - g.min_x) / TILE) as usize).min(tiles - 1);
                let hgt = 14.0 + 14.0 * r(3);
                let shade = 0.7 + 0.6 * r(4);
                parts[k].tree(Vec3::new(x, g.height(x, z) - 0.5, z), hgt, hgt * (0.2 + 0.06 * r(5)), [0.03 * shade, 0.06 * shade, 0.03 * shade, 1.0]);
                count += 1;
            }
        }
    }
    println!("SHOWCASE trees {count}");
    let mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.85, reflectance: 0.2, ..default() });
    for p in parts.into_iter().filter(|p| !p.pos.is_empty()) {
        let m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p.pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, p.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, p.col).with_inserted_indices(Indices::U32(p.idx));
        commands.spawn((Name::new("Trees"), Mesh3d(meshes.add(m)), MeshMaterial3d(mat.clone())));
    }
}

#[derive(Default)]
struct Part { pos: Vec<[f32; 3]>, nrm: Vec<[f32; 3]>, col: Vec<[f32; 4]>, idx: Vec<u32> }
impl Part {
    /// One conifer at `p` (base), `h` tall, crown radius `r`: a trunk under three stacked cones.
    fn tree(&mut self, p: Vec3, h: f32, r: f32, crown: [f32; 4]) {
        const SIDES: u32 = 6;
        let ring = |k: u32| { let a = k as f32 / SIDES as f32 * std::f32::consts::TAU; (a.cos(), a.sin()) };
        // Trunk: a square prism to the lower crown.
        let (b, tr) = (self.pos.len() as u32, 0.06 * r);
        for k in 0..4 {
            let (c, s) = ring(k * SIDES / 4 + 1);
            for y in [0.0, 0.2 * h] {
                self.pos.push((p + Vec3::new(c * tr, y, s * tr)).to_array());
                self.nrm.push([c, 0.0, s]);
                self.col.push([0.03, 0.025, 0.02, 1.0]);
            }
        }
        for k in 0..4 { let (a, n) = (b + 2 * k, b + 2 * ((k + 1) % 4)); self.idx.extend([a, a + 1, n + 1, a, n + 1, n]); }
        // Three cones: (ring height, apex height, radius) as fractions of h and r.
        for (y0, y1, rr) in [(0.12, 0.55, 1.0), (0.35, 0.8, 0.78), (0.6, 1.0, 0.5)] {
            let (b, (y0, y1, rr)) = (self.pos.len() as u32, (y0 * h, y1 * h, rr * r));
            for k in 0..SIDES {
                let (c, s) = ring(k);
                self.pos.push((p + Vec3::new(c * rr, y0, s * rr)).to_array());
                self.nrm.push(Vec3::new(c * (y1 - y0), rr, s * (y1 - y0)).normalize().to_array());
                // Darker at the rim: the tier above shades it.
                self.col.push(crown.map(|v| v * 0.55));
            }
            self.pos.push((p + Vec3::Y * y1).to_array());
            self.nrm.push([0.0, 1.0, 0.0]);
            self.col.push(crown);
            let apex = b + SIDES;
            for k in 0..SIDES {
                let (a, n) = (b + k, b + (k + 1) % SIDES);
                self.idx.extend([a, apex, n]);
                // Underside, seen from a camera under the crown.
                if k > 0 && k + 1 < SIDES { self.idx.extend([b, n, a]); }
            }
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
