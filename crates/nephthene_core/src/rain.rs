//! Rain, the pure half: intensity from the weather sample, drop kinematics, streak length, wetness, and the per-drop
//! hash/position functions that assets/shaders/rain.wesl mirrors line for line (the shader is the renderer; this is its reference).
//! Every tunable is in [`crate::config::RainCfg`] / [`crate::config::Shafts`]. Bevy-free: tests run headless.
use glam::{Vec2, Vec3};
use crate::{Local, config::{RainCfg, Shafts}};

pub fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 { let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Rain intensity 0..1 at a place. `force` (panel toggle, `NEPHTHENE_RAIN`) replaces the map; otherwise precip, gated by cloud cover
/// (rain needs cloud overhead).
pub fn intensity(c: &RainCfg, here: &Local, force: Option<f32>) -> f32 {
    match force {
        Some(f) => f.clamp(0.0, 1.0),
        // Below min_intensity the map's rain is dry, so a faint precip under a mostly clear sky draws no streaks.
        None => { let i = smoothstep(c.precip_lo, c.precip_hi, here.precip) * smoothstep(c.cover_lo, c.cover_hi, here.coverage); if i < c.min_intensity { 0.0 } else { i } }
    }
}

/// Terminal fall speed, m/s (real drops 5..9).
pub fn fall_speed(c: &RainCfg, intensity: f32) -> f32 { c.fall_min_mps + c.fall_gain_mps * intensity.clamp(0.0, 1.0) }

/// Drop velocity: falls at `fall_speed`, drifts with the wind (world XZ, m/s).
pub fn velocity(c: &RainCfg, wind: Vec3, intensity: f32) -> Vec3 {
    let d = Vec3::new(wind.x, 0.0, wind.z) * c.wind_drift;
    let d = if d.length() > c.wind_drift_max { d.normalize() * c.wind_drift_max } else { d };
    Vec3::new(d.x, -fall_speed(c, intensity), d.z)
}

/// Streak length (m): distance covered during the shutter time.
pub fn streak_len(c: &RainCfg, vel: Vec3) -> f32 { vel.length() * c.shutter_s }

/// Streak slant from vertical, degrees.
pub fn slant_deg(vel: Vec3) -> f32 { (vel.x.hypot(vel.z)).atan2(-vel.y).to_degrees() }

/// Wetness 0..1 after `dt` seconds: gains while it rains, dries slowly otherwise.
pub fn wetness_step(c: &RainCfg, w: f32, intensity: f32, dt: f32) -> f32 {
    let d = if intensity > c.wet_threshold { c.wet_up_per_s * intensity } else { -c.dry_per_s };
    (w + d * dt).clamp(0.0, 1.0)
}

/// Ground look at `wet`: (albedo multiplier, perceptual roughness, reflectance) from the dry roughness/reflectance. Subtle.
pub fn wet_look(c: &RainCfg, wet: f32, dry_roughness: f32, dry_reflectance: f32) -> (f32, f32, f32) {
    let w = wet.clamp(0.0, 1.0);
    (1.0 - c.wet_darken * w, dry_roughness + (c.wet_roughness - dry_roughness) * w, dry_reflectance + (c.wet_reflectance - dry_reflectance) * w)
}

/// Snow cover 0..1 after `dt` seconds: builds at `cover_up_per_s` x the snowfall (intensity x kind), melts at `melt_per_s` while the
/// air at the ground is above `melt_c`.
pub fn snow_cover_step(c: &RainCfg, cover: f32, intensity: f32, kind: f32, temp_c: f32, dt: f32) -> f32 {
    let up = c.cover_up_per_s * intensity.clamp(0.0, 1.0) * kind.clamp(0.0, 1.0);
    let down = if temp_c > c.melt_c { c.melt_per_s } else { 0.0 };
    (cover + (up - down) * dt).clamp(0.0, 1.0)
}

/// The cover a surface shows: `cover_force` when set, otherwise the live cover or the climate map's ground snow, whichever is more.
pub fn snow_cover(c: &RainCfg, live: f32, climate_snow: f32) -> f32 { c.cover_force.unwrap_or(live.max(climate_snow)).clamp(0.0, 1.0) }

/// Snow on a surface whose normal points `normal_y` up: the cover, where the ground is flat enough to hold it. surface.wesl mirrors it.
pub fn snow_mask(c: &RainCfg, cover: f32, normal_y: f32) -> f32 { cover.clamp(0.0, 1.0) * smoothstep(c.cover_slope_lo, c.cover_slope_hi, normal_y) }

/// What the weather has done to the ground at one point. State, not a look: the host decides how wetness and snow are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surface { pub wetness: f32, pub snow: f32 }

/// Wetness and snow on the ground at one point: the live rain and cover against the climate map's standing ground wetness and snow,
/// each taking whichever is more (`climate::wetness`, [`snow_cover`]). Under a roof both are 0, because nothing fell there;
/// `cover_force` does not override that, since it says how much fell and not where. `rain.ignore_shelter` is the switch that ignores
/// roofs: it empties the roof grid, so `roofed` is then false everywhere.
pub fn surface_at(c: &RainCfg, live_wet: f32, live_snow: f32, climate: &crate::climate::Place, roofed: bool) -> Surface {
    if roofed { return Surface { wetness: 0.0, snow: 0.0 }; }
    Surface { wetness: crate::climate::wetness(climate, live_wet).clamp(0.0, 1.0), snow: snow_cover(c, live_snow, climate.snow) }
}

/// A roof stands over the ground at (x, z), so precipitation never reaches it. [`sheltered`] answers the same question for a point in
/// the air (the camera); this one is about the ground itself.
pub fn roofed_at(g: &dyn Ground, roofs: &HeightGrid, x: f32, z: f32) -> bool { roofs.top(x, z) > g.height(x, z) }

// ---- hash: PCG (O'Neill), u32 wrapping arithmetic, identical in rain.wesl (`pcg`, `hash01`). ----
pub const PCG_MUL: u32 = 747796405;
pub const PCG_ADD: u32 = 2891336453;
pub const PCG_OUT: u32 = 277803737;

pub fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(PCG_MUL).wrapping_add(PCG_ADD);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(PCG_OUT);
    (w >> 22) ^ w
}
/// Uniform in [0, 1): top 24 bits.
pub fn hash01(v: u32) -> f32 { (pcg(v) >> 8) as f32 / 16777216.0 }
fn rem(x: f32, s: f32) -> f32 { x - s * (x / s).floor() }

/// Whether quad `q` of `count` falls at this intensity: the falling quads are the prefix `q < intensity x count`, so the pass can draw
/// just that range (`draw_quads`). Each quad's place is hashed, so any prefix is spread evenly through the volume.
pub fn active(q: u32, count: u32, intensity: f32) -> bool { (q as f32) < intensity.clamp(0.0, 1.0) * count as f32 }

/// Quads to draw for `count` at `intensity`: the smallest `count >> k` (k = 0..=levels, never 0) that still holds every falling quad.
pub fn draw_quads(count: u32, intensity: f32, levels: u32) -> u32 {
    let need = (intensity.clamp(0.0, 1.0) * count as f32).ceil() as u32;
    let mut n = count;
    for _ in 0..levels { if n / 2 >= need.max(1) { n /= 2 } else { break } }
    n
}

/// World position of the head of streak `q` at time `t` (s): a fixed point per drop, falling with `vel`, wrapped into the
/// `half_m` x `height_m` window around `cam` (x, z) and `ground_y` (y).
pub fn streak_pos(c: &RainCfg, q: u32, t: f32, vel: Vec3, cam: Vec3, ground_y: f32) -> Vec3 { streak_pos_drift(c, q, vel * t, cam, ground_y) }

/// `streak_pos` for a velocity that changes: `drift` is the integral of the velocity ([`drift_step`]), so a changing wind moves a drop
/// along its path and never teleports it (`vel * t` would shift every drop by the velocity change times the time since the start).
pub fn streak_pos_drift(c: &RainCfg, q: u32, drift: Vec3, cam: Vec3, ground_y: f32) -> Vec3 {
    let (s, half, height) = (2.0 * c.half_m, c.half_m, c.height_m);
    let b = |k: u32| hash01(q.wrapping_mul(4).wrapping_add(k));
    Vec3::new(
        cam.x - half + rem(b(0) * s + drift.x - cam.x, s),
        ground_y + rem(b(1) * height + drift.y, height),
        cam.z - half + rem(b(2) * s + drift.z - cam.z, s),
    )
}

/// The drift after `dt` seconds at `vel`, kept inside one window period `wrap` (x, y, z) so f32 keeps its precision for hours.
pub fn drift_step(drift: Vec3, vel: Vec3, dt: f32, wrap: Vec3) -> Vec3 {
    let d = drift + vel * dt;
    Vec3::new(rem(d.x, wrap.x), rem(d.y, wrap.y), rem(d.z, wrap.z))
}

/// Frame-rate independent slew of a velocity toward `target` (time constant `tau_s`). `cur` zero = first frame: start at the target.
pub fn slew_vel(cur: Vec3, target: Vec3, tau_s: f32, dt: f32) -> Vec3 {
    if cur == Vec3::ZERO { target } else { cur + (target - cur) * (1.0 - (-dt / tau_s.max(1e-3)).exp()) }
}

/// The wind the drops lean with: the mean wind (config speed and direction, no gust) plus the storm's outflow, both smooth in time.
pub fn lean_wind(mean: Vec3, outflow: Vec2) -> Vec3 { mean + Vec3::new(outflow.x, 0.0, outflow.y) }

/// Splash `s` at time `t`: (ground position, age 0..1, active). Each splash re-rolls its place every `splash_life_s`. Active: the prefix
/// `sid < intensity x max_splashes`.
pub fn splash(c: &RainCfg, sid: u32, t: f32, cam: Vec3, ground_y: f32, intensity: f32) -> (Vec3, f32, bool) {
    let half = c.half_m;
    let tt = t / c.splash_life_s + hash01(sid.wrapping_mul(4));
    let (k, age) = (tt.floor(), tt - tt.floor());
    let k_c = sid.wrapping_mul(7919).wrapping_add(k as u32);
    let sz = 2.0 * half;
    let h = |f: u32| hash01(k_c.wrapping_mul(4).wrapping_add(f));
    let p = Vec3::new(cam.x - half + rem(h(1) * sz - cam.x, sz), ground_y, cam.z - half + rem(h(2) * sz - cam.z, sz));
    (p, age, active(sid, c.max_splashes, intensity))
}


// ---- Snow and sleet: the same streak quads; the share `kind` of them are flakes (sleet is a mix of drops and flakes). rain.wesl mirrors this. ----

/// Salt of the flake hash, so a quad's kind does not correlate with its drop fields (q * 4 + 0..3). rain.wesl has the same constant.
pub const FLAKE_SALT: u32 = 1759714724;

/// Precipitation kind 0 rain .. 1 snow at the camera: `kind_force` when set, otherwise the air state's `precip_kind`.
pub fn kind(c: &RainCfg, air_kind: f32) -> f32 { c.kind_force.unwrap_or(air_kind).clamp(0.0, 1.0) }

/// The liquid share of the precipitation: what splashes and wets the ground.
pub fn liquid(intensity: f32, kind: f32) -> f32 { intensity * (1.0 - kind.clamp(0.0, 1.0)) }

fn flake_field(q: u32, k: u32) -> f32 { hash01((q ^ FLAKE_SALT).wrapping_mul(4).wrapping_add(k)) }

/// Whether streak quad `q` is a flake at this kind (field 0 of its flake hash).
pub fn is_flake(q: u32, kind: f32) -> bool { flake_field(q, 0) < kind }

/// Flake velocity: falls at `snow_fall_mps`, drifts with the wind (world XZ, m/s) at `snow_drift`, capped at `snow_drift_max`.
pub fn snow_velocity(c: &RainCfg, wind: Vec3) -> Vec3 {
    let d = Vec3::new(wind.x, 0.0, wind.z) * c.snow_drift;
    let d = if d.length() > c.snow_drift_max { d.normalize() * c.snow_drift_max } else { d };
    Vec3::new(d.x, -c.snow_fall_mps, d.z)
}

/// Flake `q` at time `t`: the drop's fixed point (`streak_pos`'s hash fields) falling with the flake velocity `vel`, wrapped into the
/// `snow_half_m` x `height_m` window ([`flake_y`]), plus a horizontal swirl of radius `flutter_m` at `flutter_hz` turns per second (phase: field 1 of the flake hash).
pub fn flake_pos(c: &RainCfg, q: u32, t: f32, vel: Vec3, cam: Vec3, ground_y: f32) -> Vec3 { flake_pos_drift(c, q, t, vel * t, cam, ground_y) }

/// Flake quads at intensity 1: `max_flakes`, or `max_streaks` under `snow_legacy`.
pub fn flake_count(c: &RainCfg) -> u32 { if c.snow_legacy { c.max_streaks } else { c.max_flakes } }

/// Quads in the streak mesh: room for the drops and the flakes.
pub fn streak_quads(c: &RainCfg) -> u32 { c.max_streaks.max(flake_count(c)) }

/// Whether streak quad `q` falls at this intensity and kind: a flake within the flakes' prefix ([`flake_count`]) or a drop within
/// the drops' prefix (`max_streaks`, [`active`]). rain.wesl mirrors it.
pub fn streak_active(c: &RainCfg, q: u32, intensity: f32, kind: f32) -> bool {
    if is_flake(q, kind) { active(q, flake_count(c), intensity) } else { active(q, c.max_streaks, intensity) }
}

/// The streak quads the pass must hold at this intensity and kind: the drops' prefix while any rain falls, the flakes' while any snow does.
pub fn streak_need(c: &RainCfg, kind: f32) -> u32 {
    let k = kind.clamp(0.0, 1.0);
    (if k < 1.0 { c.max_streaks } else { 0 }).max(if k > 0.0 { flake_count(c) } else { 0 })
}

/// `flake_pos` for a velocity that changes: `drift` is its integral ([`drift_step`]); `t` only drives the swirl.
pub fn flake_pos_drift(c: &RainCfg, q: u32, t: f32, drift: Vec3, cam: Vec3, ground_y: f32) -> Vec3 {
    let (s, half) = (2.0 * c.snow_half_m, c.snow_half_m);
    let b = |k: u32| hash01(q.wrapping_mul(4).wrapping_add(k));
    let a = std::f32::consts::TAU * (c.flutter_hz * t + flake_field(q, 1));
    Vec3::new(
        cam.x - half + rem(b(0) * s + drift.x - cam.x, s) + c.flutter_m * a.sin(),
        flake_y(c, b(1), drift.y, cam.y, ground_y),
        cam.z - half + rem(b(2) * s + drift.z - cam.z, s) + c.flutter_m * a.cos(),
    )
}

/// A flake's height: its fixed point `b1` x `height_m` plus the fall `drift_y`, wrapped into the `height_m` window over the floor
/// `floor_y`, lifted with the camera once it is more than half the window above the floor (the window then centres on it, so a camera
/// on a mast or a hill sees flakes around it; the wrap keeps every flake's world place, so the lift moves none). Legacy
/// (`snow_legacy`): the window stays on the floor, so a camera over `height_m` sees no flake around it. rain.wesl mirrors it.
pub fn flake_y(c: &RainCfg, b1: f32, drift_y: f32, cam_y: f32, floor_y: f32) -> f32 {
    // ponytail: the lift starts at half the window so a camera at the ground keeps the old window; make it a knob if a look needs another start.
    let lift = if c.snow_legacy { 0.0 } else { (cam_y - floor_y - 0.5 * c.height_m).max(0.0) };
    floor_y + lift + rem(b1 * c.height_m + drift_y - lift, c.height_m)
}

// ---- Ground height source (near rain sits on the slopes) ----

/// Terrain height under (x, z), world metres. Flat ground is `Flat(h)`; a terrain supplies a `HeightGrid`.
pub trait Ground { fn height(&self, x: f32, z: f32) -> f32; }
pub struct Flat(pub f32);
impl Ground for Flat { fn height(&self, _: f32, _: f32) -> f32 { self.0 } }

/// Heights on a regular grid, rows north to south, cell centres at `(i + 0.5) * cell_m` from `min_x` / down from `max_z`.
/// Bilinear, clamped at the edges. rain.wesl / clouds_shaft.wesl (`ground_h`) mirror `height`.
#[derive(Clone, Debug)]
pub struct HeightGrid { pub min_x: f32, pub max_z: f32, pub cell_m: f32, pub w: u32, pub h: u32, pub y: Vec<f32> }
impl HeightGrid {
    /// One cell, huge: the same height everywhere.
    pub fn flat(y: f32) -> Self { Self { min_x: -5.0e5, max_z: 5.0e5, cell_m: 1.0e6, w: 1, h: 1, y: vec![y] } }
    /// The highest height in the grid (the bilinear surface never rises above it).
    pub fn highest(&self) -> f32 { self.y.iter().copied().fold(f32::MIN, f32::max) }
}
impl Ground for HeightGrid {
    fn height(&self, x: f32, z: f32) -> f32 {
        let fx = ((x - self.min_x) / self.cell_m - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = ((self.max_z - z) / self.cell_m - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (fx as u32, fy as u32);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let p = |x: u32, y: u32| self.y[(y * self.w + x) as usize];
        let (a, b) = (p(x0, y0) + (p(x1, y0) - p(x0, y0)) * tx, p(x0, y1) + (p(x1, y1) - p(x0, y1)) * tx);
        a + (b - a) * ty
    }
}

// ---- Shelter: roofs the precipitation stops on (occlusion). rain.wesl mirrors `HeightGrid::top` (`shelter_h`) and `floor_at` (`floor_h`). ----

/// Height of "no roof here": below any ground.
pub const NO_ROOF: f32 = -1.0e9;

impl HeightGrid {
    /// The nearest cell's height, or `NO_ROOF` outside the grid (no clamping: a roof ends at its edge).
    pub fn top(&self, x: f32, z: f32) -> f32 {
        let (fx, fy) = ((x - self.min_x) / self.cell_m, (self.max_z - z) / self.cell_m);
        if fx < 0.0 || fy < 0.0 || fx >= self.w as f32 || fy >= self.h as f32 { return NO_ROOF; }
        self.y[(fy as u32 * self.w + fx as u32) as usize]
    }
}

/// Roof heights from world boxes (min, max corners): each cell centre takes the highest box top over it, `NO_ROOF` where none is.
/// The cell grows from `cell_m` so the grid stays near `max_cells`. No boxes: one `NO_ROOF` cell.
pub fn shelter_grid(boxes: &[(Vec3, Vec3)], cell_m: f32, max_cells: u32) -> HeightGrid {
    if boxes.is_empty() { return HeightGrid { min_x: 0.0, max_z: 0.0, cell_m: 1.0, w: 1, h: 1, y: vec![NO_ROOF] }; }
    let (lo, hi) = boxes.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), (a, b)| (l.min(*a), h.max(*b)));
    // ponytail: 1 mm floor keeps a zero-width box from dividing by zero; not a look value.
    let (sx, sz) = ((hi.x - lo.x).max(1e-3), (hi.z - lo.z).max(1e-3));
    let cell = cell_m.max((sx * sz / max_cells.max(1) as f32).sqrt());
    let (w, h) = (((sx / cell).ceil() as u32).max(1), ((sz / cell).ceil() as u32).max(1));
    let y = (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| {
        let (x, z) = (lo.x + (i as f32 + 0.5) * cell, hi.z - (j as f32 + 0.5) * cell);
        boxes.iter().filter(|(a, b)| x >= a.x && x <= b.x && z >= a.z && z <= b.z).map(|(_, b)| b.y).fold(NO_ROOF, f32::max)
    }).collect();
    HeightGrid { min_x: lo.x, max_z: hi.z, cell_m: cell, w, h, y }
}

/// Where precipitation lands at (x, z): the ground, or a roof above it.
pub fn floor_at(g: &dyn Ground, roofs: &HeightGrid, x: f32, z: f32) -> f32 { g.height(x, z).max(roofs.top(x, z)) }

/// Centre (x, z) of the depth capture (config rain.capture) over a camera at (x, z): snapped to whole texels of `span_m / px`, so a
/// moving camera shifts the captured heights by whole texels and the map does not swim.
pub fn capture_centre(x: f32, z: f32, span_m: f32, px: u32) -> [f32; 2] {
    let t = span_m / px.max(1) as f32;
    [(x / t).round() * t, (z / t).round() * t]
}

/// The camera stands under a roof.
pub fn sheltered(roofs: &HeightGrid, cam: Vec3) -> bool { roofs.top(cam.x, cam.z) > cam.y }

/// `streak_pos` over terrain: the drop's xz wraps in the window as before, its y is `height_m` above the ground under it.
pub fn streak_pos_on(c: &RainCfg, q: u32, t: f32, vel: Vec3, cam: Vec3, g: &dyn Ground) -> Vec3 {
    let p = streak_pos(c, q, t, vel, cam, 0.0);
    Vec3::new(p.x, p.y + g.height(p.x, p.z), p.z)
}

// ---- Distant rain shafts (virga): a rain medium from the cloud base down to the ground, marched in clouds_shaft.wesl ----
// The shader mirrors `column_origin`, `shaft_density`, `shaft_slant` with the values of [`Shafts`] (uniform).

/// Shaft lean (x, z) from the MEAN wind (config speed, no gust): a small shear fraction of the drop lean, so gusts never swing the column.
/// The cloud drifts with the wind, so relative to it rain leans only by the shear between cloud base and ground.
pub fn shaft_slant(r: &RainCfg, sh: &Shafts, mean_wind: &crate::Wind) -> Vec2 {
    let m = crate::wind(&crate::Wind { gust: 0.0, ..mean_wind.clone() }, 0.0);
    let v = velocity(r, m, sh.lean_intensity);
    sh.shear_frac * Vec2::new(v.x, v.z) / -v.y
}

/// The full drop lean on the live (gusting) wind: the A/B reference for the gust-immune lean.
pub fn shaft_slant_live(r: &RainCfg, sh: &Shafts, wind: Vec3) -> Vec2 { let v = velocity(r, wind, sh.lean_intensity); Vec2::new(v.x, v.z) / -v.y }

/// Frame-rate independent slew of the lean toward `target`.
pub fn slew_slant(sh: &Shafts, cur: Vec2, target: Vec2, dt: f32) -> Vec2 { cur + (target - cur) * (1.0 - (-dt / sh.slant_tau_s).exp()) }

/// One frame of the shaft lean: slews `cur` toward the mean-wind lean (`shaft_slant`), or toward the live drop lean with `gust_lean` (red arm). `cur` zero = first frame: start at the target.
pub fn shaft_slant_step(r: &RainCfg, sh: &Shafts, mean_wind: &crate::Wind, live: Vec3, cur: Vec2, dt: f32) -> Vec2 { let tgt = if sh.gust_lean { shaft_slant_live(r, sh, live) } else { shaft_slant(r, sh, mean_wind) }; if cur == Vec2::ZERO { tgt } else { slew_slant(sh, cur, tgt, dt) } }

/// Where the rain at (xz, y) left the cloud base `base_y`: upwind of it by the lean.
pub fn column_origin(xz: Vec2, y: f32, base_y: f32, slant: Vec2) -> Vec2 { xz - slant * (base_y - y) }

fn pcg_unit(v: u32) -> f32 { pcg(v) as f32 / 4294967295.0 }

/// Column mask 0..1 of a storm's rain curtain at `rel` (m, in the storm's frame: from its axis midpoint, at the column's origin under the lean): discs on a lattice of
/// `cell_m`, so a storm rains in separate shafts with dry gaps. `salt` tells storms apart (clouds_shaft.wesl passes the bits of the cell's heading). Mirrored by clouds_shaft.wesl `cell_mask`.
pub fn shaft_cell_mask(sh: &Shafts, rel: Vec2, salt: u32) -> f32 {
    if sh.cell_m <= 0.0 { return 1.0; }
    let q = rel / sh.cell_m;
    best_disc(sh, q, salt, (q - Vec2::splat(0.5)).floor(), 0, 1)
}

/// The best disc over the sites `base + lo..=hi` in both axes. The 2 x 2 block from `floor(q - 0.5)` holds every disc that can reach `q` while `cell_jitter + cell_r_hi <= 1`,
/// which `shaft_cell_mask` relies on (a test compares it with 7 x 7 sites).
fn best_disc(sh: &Shafts, q: Vec2, salt: u32, base: Vec2, lo: i32, hi: i32) -> f32 {
    let mut best = 0.0f32;
    for j in lo..=hi {
        for i in lo..=hi {
            let site = base + Vec2::new(i as f32, j as f32);
            let k = ((site.x as i32 as u32).wrapping_mul(73856093) ^ (site.y as i32 as u32).wrapping_mul(19349663) ^ salt).wrapping_mul(4);
            if pcg_unit(k) > sh.cell_fill { continue; }
            let centre = site + Vec2::splat(0.5) + Vec2::new(pcg_unit(k.wrapping_add(1)) - 0.5, pcg_unit(k.wrapping_add(2)) - 0.5) * 2.0 * sh.cell_jitter;
            let r = sh.cell_r_lo + (sh.cell_r_hi - sh.cell_r_lo) * pcg_unit(k.wrapping_add(3));
            best = best.max(1.0 - smoothstep(r * (1.0 - sh.cell_soft), r, q.distance(centre)));
        }
    }
    sh.cell_gap + (1.0 - sh.cell_gap) * best
}

/// Storm curtain mask 0..1 (the default; `legacy_cells` is `shaft_cell_mask`): the same lattice of `cell_m` in the storm's frame, but each site is a soft veil, not a
/// hard disc. The query point is displaced by `warp` (low-frequency noise, -0.5..0.5 per axis, scaled by `veil_warp` of the spacing), so the sides wander with height and
/// time; the radius is scaled by `rvar` (noise, -0.5..0.5, by `veil_rvar`) and widens by `veil_flare` toward the cloud base (`hf` 1); the falloff runs over `veil_soft` of
/// the radius; each site has its own density (`veil_dens_lo..1`) and overlapping veils merge (1 - product of the misses). Gaps keep `veil_gap`. Mirrored by clouds_shaft.wesl `veil_mask`,
/// which also reads the storm's curtain and cloud gate at the warped point, so the curtain's outer sides fray too.
pub fn shaft_veil_mask(sh: &Shafts, rel: Vec2, salt: u32, warp: Vec2, rvar: f32, hf: f32) -> f32 {
    if sh.cell_m <= 0.0 { return 1.0; }
    let q = rel / sh.cell_m + warp * sh.veil_warp;
    veil_sites(sh, q, salt, rvar, hf, (q - Vec2::splat(0.5)).floor(), 0, 1)
}

/// The largest radius a veil reaches (lattice units): `cell_r_hi` widened by the flare and the noise. `cell_jitter` + this must stay <= 1 for the 2 x 2 lookup.
pub fn veil_r_max(sh: &Shafts) -> f32 { sh.cell_r_hi * (1.0 + sh.veil_flare) * (1.0 + 0.5 * sh.veil_rvar) }

fn veil_sites(sh: &Shafts, q: Vec2, salt: u32, rvar: f32, hf: f32, base: Vec2, lo: i32, hi: i32) -> f32 {
    let grow = (1.0 + sh.veil_flare * hf.clamp(0.0, 1.0)) * (1.0 + sh.veil_rvar * rvar);
    let mut miss = 1.0f32;
    for j in lo..=hi {
        for i in lo..=hi {
            let site = base + Vec2::new(i as f32, j as f32);
            let k = ((site.x as i32 as u32).wrapping_mul(73856093) ^ (site.y as i32 as u32).wrapping_mul(19349663) ^ salt).wrapping_mul(4);
            let fill = pcg_unit(k);
            if fill > sh.cell_fill { continue; }
            let centre = site + Vec2::splat(0.5) + Vec2::new(pcg_unit(k.wrapping_add(1)) - 0.5, pcg_unit(k.wrapping_add(2)) - 0.5) * 2.0 * sh.cell_jitter;
            let r = (sh.cell_r_lo + (sh.cell_r_hi - sh.cell_r_lo) * pcg_unit(k.wrapping_add(3))) * grow;
            let dens = sh.veil_dens_lo + (1.0 - sh.veil_dens_lo) * fill / sh.cell_fill.max(1e-6);
            miss *= 1.0 - dens * (1.0 - smoothstep(r * (1.0 - sh.veil_soft), r, q.distance(centre)));
        }
    }
    sh.veil_gap + (1.0 - sh.veil_gap) * (1.0 - miss)
}

/// Shaft density 0..1 at height fraction `hf` (0 ground, 1 cloud base): `precip` is the map's rain at the point itself, `cloud` the presence of
/// the cloud at the column's origin (`column_origin`, upwind at the base) and uniform-0..1 `streak` noise.
pub fn shaft_density(r: &RainCfg, sh: &Shafts, precip: f32, cloud: f32, streak: f32, hf: f32) -> f32 {
    let gate = smoothstep(r.precip_lo, r.precip_hi, precip) * smoothstep(sh.cloud_lo, sh.cloud_hi, cloud);
    let streaks = sh.gap + (1.0 - sh.gap) * smoothstep(sh.streak_lo, sh.streak_hi, streak);
    gate * streaks * (sh.ground_keep + (1.0 - sh.ground_keep) * hf.clamp(0.0, 1.0))
}

/// Ray distance at which a ray from height `y` along vertical component `dy` reaches the cloud base (or `max` when it never does).
pub fn shaft_t_end(y: f32, dy: f32, base_y: f32, max: f32) -> f32 {
    if dy > 1e-4 { ((base_y - y) / dy).clamp(0.0, max) } else { max }
}

#[cfg(test)]
mod tests {
    #[test]
    fn capture_centre_snaps_to_whole_texels() {
        let (span, px) = (128.0, 512);
        let t = span / px as f32;
        let c = super::capture_centre(10.02, -3.3, span, px);
        for v in c { assert!((v / t - (v / t).round()).abs() < 1e-4, "{v} is not on a texel"); }
        assert!((c[0] - 10.02).abs() <= 0.5 * t && (c[1] + 3.3).abs() <= 0.5 * t, "{c:?} is more than half a texel from the camera");
        assert_eq!(super::capture_centre(10.02 + 0.3 * t, -3.3, span, px), c, "a move under half a texel moved the capture");
        assert_ne!(super::capture_centre(10.02 + t, -3.3, span, px), c, "a move of a texel must move the capture");
    }
    use super::*;
    fn rc() -> RainCfg { RainCfg::default() }
    fn sh() -> Shafts { Shafts::default() }
    fn here(coverage: f32, precip: f32) -> Local { Local { coverage, precip, dust: 0.0 } }
    /// A climate with no standing wetness or snow, so only the live weather shows.
    fn dry() -> crate::climate::Place { crate::climate::Place::default() }

    /// A roof means nothing fell: both channels read 0 there, soaking rain and deep snow alike, and open ground beside it is unaffected.
    #[test]
    fn a_roof_keeps_the_ground_under_it_dry_and_bare() {
        let c = RainCfg { cover_force: None, ..Default::default() };
        let g = HeightGrid::flat(0.0);
        // One 20 m box whose top is 4 m up, centred on the origin.
        let roofs = shelter_grid(&[(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 4.0, 10.0))], 2.0, 4096);
        assert!(roofed_at(&g, &roofs, 0.0, 0.0), "under the box");
        let wet_climate = crate::climate::Place { snow: 1.0, wetness: 1.0, ..Default::default() };
        let under = surface_at(&c, 1.0, 1.0, &wet_climate, roofed_at(&g, &roofs, 0.0, 0.0));
        assert_eq!(under, Surface { wetness: 0.0, snow: 0.0 }, "soaking rain, standing wetness and deep snow still leave a roofed floor bare");
        let out = surface_at(&c, 1.0, 1.0, &dry(), roofed_at(&g, &roofs, 100.0, 100.0));
        assert_eq!((out.wetness, out.snow), (1.0, 1.0), "open ground gets the weather");
    }

    /// The gate's red arm: with no roofs at all (what `rain.ignore_shelter` produces) the same point is wet.
    #[test]
    fn with_no_roofs_the_same_point_is_wet() {
        let (g, none) = (HeightGrid::flat(0.0), shelter_grid(&[], 2.0, 4096));
        assert!(!roofed_at(&g, &none, 0.0, 0.0), "no roofs, nothing is roofed");
        assert_eq!(surface_at(&rc(), 1.0, 0.0, &dry(), false).wetness, 1.0);
    }

    /// Each channel takes whichever is more, the live weather or the climate map's standing value; `cover_force` replaces the snow
    /// but not a roof; both channels clamp.
    #[test]
    fn surface_takes_whichever_is_more_and_clamps() {
        let c = RainCfg { cover_force: None, ..Default::default() };
        let snowy = |snow| crate::climate::Place { snow, ..Default::default() };
        assert_eq!(surface_at(&c, 0.5, 0.2, &snowy(0.7), false).snow, 0.7, "climate snow deeper");
        assert_eq!(surface_at(&c, 0.5, 0.8, &snowy(0.1), false).snow, 0.8, "live cover deeper");
        let marsh = crate::climate::Place { wetness: 0.6, ..Default::default() };
        assert_eq!(surface_at(&c, 0.1, 0.0, &marsh, false).wetness, 0.6, "a wet climate keeps the ground damp without rain");
        assert_eq!(surface_at(&c, 0.9, 0.0, &marsh, false).wetness, 0.9, "rain beats it when heavier");
        assert_eq!(surface_at(&c, 3.0, 0.0, &dry(), false).wetness, 1.0, "clamped");
        let forced = RainCfg { cover_force: Some(0.25), ..Default::default() };
        assert_eq!(surface_at(&forced, 0.0, 0.9, &snowy(0.9), false).snow, 0.25, "cover_force replaces both");
        assert_eq!(surface_at(&forced, 0.0, 0.9, &snowy(0.9), true).snow, 0.0, "but not under a roof");
    }

    #[test]
    fn faint_map_rain_is_dry() {
        // A faint map rain (0.12) under partly cloudy sky must be intensity exactly 0.
        assert_eq!(intensity(&rc(), &here(0.9, 0.12), None), 0.0);
        assert_eq!(intensity(&rc(), &here(0.5, 0.15), None), 0.0);
        assert_eq!(intensity(&rc(), &here(0.9, 0.12), Some(0.01)), 0.01, "forced values are not clipped");
    }

    #[test]
    fn intensity_follows_precip_coverage_and_force() {
        assert_eq!(intensity(&rc(), &here(0.9, 0.0), None), 0.0);
        assert_eq!(intensity(&rc(), &here(0.0, 1.0), None), 0.0, "no cloud, no rain");
        assert_eq!(intensity(&rc(), &here(0.9, 1.0), None), 1.0);
        let (a, b) = (intensity(&rc(), &here(0.9, 0.3), None), intensity(&rc(), &here(0.9, 0.6), None));
        assert!(0.0 < a && a < b && b < 1.0);
        assert_eq!(intensity(&rc(), &here(0.0, 0.0), Some(1.0)), 1.0, "override forces rain");
        assert_eq!(intensity(&rc(), &here(0.9, 1.0), Some(0.0)), 0.0, "override can force dry");
        assert_eq!(intensity(&rc(), &here(0.0, 0.0), Some(7.0)), 1.0);
    }
    #[test]
    fn wind_slants_the_fall() {
        let still = velocity(&rc(), Vec3::ZERO, 1.0);
        assert_eq!((still.x, still.z), (0.0, 0.0));
        assert!(slant_deg(still).abs() < 1e-4);
        let v = velocity(&rc(), Vec3::new(6.0, 0.0, 0.0), 1.0);
        assert!(v.x > 0.0 && v.y < 0.0 && slant_deg(v) > 20.0 && slant_deg(v) < 70.0);
        assert!(velocity(&rc(), Vec3::new(500.0, 0.0, 0.0), 1.0).x <= rc().wind_drift_max + 1e-4);
        assert!(fall_speed(&rc(), 1.0) > fall_speed(&rc(), 0.0));
    }
    #[test]
    fn streak_length_is_speed_times_shutter() {
        let v = velocity(&rc(), Vec3::ZERO, 1.0);
        assert!((streak_len(&rc(), v) - 9.0 * rc().shutter_s).abs() < 1e-5);
        assert!(streak_len(&rc(), velocity(&rc(), Vec3::new(8.0, 0.0, 0.0), 1.0)) > streak_len(&rc(), v));
    }
    #[test]
    fn wetness_accumulates_and_dries_slower() {
        let mut w = 0.0;
        for _ in 0..(40 * 10) { w = wetness_step(&rc(), w, 1.0, 0.1); }
        assert!((w - 1.0).abs() < 1e-3, "40 s of full rain saturates: {w}");
        let mut d = w;
        for _ in 0..(40 * 10) { d = wetness_step(&rc(), d, 0.0, 0.1); }
        assert!(d > 0.7 && d < 1.0, "40 s dry leaves most of it: {d}");
        assert_eq!(wetness_step(&rc(), 0.5, 0.02, 1.0), 0.5 - rc().dry_per_s);
        let (m, r, f) = wet_look(&rc(), 1.0, 0.95, 0.1);
        assert!(m < 1.0 && r < 0.95 && f > 0.1);
        assert_eq!(wet_look(&rc(), 0.0, 0.95, 0.1), (1.0, 0.95, 0.1));
    }
    #[test]
    fn hash_is_pcg_reference_and_uniform() {
        // Values computed independently in Python from the same constants; rain.wesl must produce the same.
        assert_eq!((pcg(0), pcg(1), pcg(12345)), (129708002, 2831084092, 4099845390));
        let n = 20000;
        let mean = (0..n).map(hash01).sum::<f32>() / n as f32;
        assert!((mean - 0.5).abs() < 0.01 && (0..n).all(|i| (0.0..1.0).contains(&hash01(i))));
    }
    #[test]
    fn streaks_wrap_inside_the_window_and_fall() {
        let cam = Vec3::new(123.0, 1.7, -45.0);
        let v = velocity(&rc(), Vec3::new(4.0, 0.0, 2.0), 1.0);
        for q in (0..rc().max_streaks).step_by(97) {
            for t in [0.0, 1.3, 77.7, 3000.0] {
                let p = streak_pos(&rc(), q, t, v, cam, 0.0);
                assert!((p.x - cam.x).abs() <= rc().half_m + 1e-3 && (p.z - cam.z).abs() <= rc().half_m + 1e-3, "{p:?}");
                assert!(p.y >= 0.0 && p.y <= rc().height_m + 1e-3);
            }
            // World-fixed: moving the camera within the window does not move the drop.
            let (a, b) = (streak_pos(&rc(), q, 2.0, v, cam, 0.0), streak_pos(&rc(), q, 2.0, v, cam + Vec3::new(3.0, 0.0, -2.0), 0.0));
            let d = (a - b).abs();
            assert!(d.y < 1e-3 && (d.x < 1e-2 || (d.x - 2.0 * rc().half_m).abs() < 1e-2) && (d.z < 1e-2 || (d.z - 2.0 * rc().half_m).abs() < 1e-2));
        }
        let p0 = streak_pos(&rc(), 5, 0.0, v, cam, 0.0);
        let p1 = streak_pos(&rc(), 5, 0.01, v, cam, 0.0);
        assert!(p1.y < p0.y || p0.y - p1.y > rc().height_m - 1.0, "falls");
    }
    #[test]
    fn active_fraction_tracks_intensity() {
        let n = rc().max_streaks;
        let frac = |i: f32| (0..n).filter(|&q| active(q, n, i)).count() as f32 / n as f32;
        assert_eq!(frac(0.0), 0.0);
        assert!((frac(0.5) - 0.5).abs() < 0.03 && (frac(1.0) - 1.0).abs() < 1e-6);
        assert!((0..n).filter(|&q| active(q, n, 0.3)).all(|q| q < (0.3 * n as f32).ceil() as u32), "falling quads are a prefix");
    }
    #[test]
    fn prefix_mesh_holds_every_falling_quad() {
        for count in [24000u32, 6000, 1000, 7] {
            for i in [0.0f32, 0.001, 0.05, 0.3, 0.5, 0.51, 1.0] {
                for levels in [0u32, 1, 6] {
                    let n = draw_quads(count, i, levels);
                    let need = (i * count as f32).ceil() as u32;
                    assert!(n <= count && (0..=levels).any(|k| count >> k == n), "{count} {i} {levels}: {n}");
                    assert!((0..count).filter(|&q| active(q, count, i)).all(|q| q < n), "{count} {i} {levels}: {n}");
                    // Within 2x only where the mesh can shrink to a 2x fit: none at zero intensity (1 quad is the floor).
                    if levels == 6 && need >= 1 && need >= count >> 6 { assert!(n <= 2 * need, "{count} {i}: {n} for {need}"); }
                }
            }
        }
        assert_eq!(draw_quads(24000, 0.05, 6), 1500);
        assert_eq!(draw_quads(24000, 1.0, 6), 24000);
        assert_eq!(draw_quads(24000, 0.05, 0), 24000);
        assert_eq!(draw_quads(24000, 0.0, 6), 375);
    }
    #[test]
    fn splashes_land_on_the_ground_in_the_window() {
        let cam = Vec3::new(-10.0, 1.7, 9.0);
        for s in 0..200 {
            let (p, age, on) = splash(&rc(), s, 12.34, cam, 0.0, 1.0);
            assert!(on && p.y == 0.0 && (0.0..1.0).contains(&age) && (p.x - cam.x).abs() <= rc().half_m + 1e-3 && (p.z - cam.z).abs() <= rc().half_m + 1e-3);
        }
        assert!(!splash(&rc(), 3, 1.0, cam, 0.0, 0.0).2);
    }

    #[test]
    fn height_grid_is_bilinear_and_clamped() {
        // 2 x 2 cells of 10 m, west edge -10, north edge 10: heights NW 0, NE 10, SW 20, SE 30 at the cell centres.
        let g = HeightGrid { min_x: -10.0, max_z: 10.0, cell_m: 10.0, w: 2, h: 2, y: vec![0.0, 10.0, 20.0, 30.0] };
        assert_eq!(g.height(-5.0, 5.0), 0.0);
        assert_eq!(g.height(5.0, -5.0), 30.0);
        assert!((g.height(0.0, 0.0) - 15.0).abs() < 1e-4, "centre is the mean");
        assert_eq!(g.height(-500.0, 500.0), 0.0, "clamped");
        assert_eq!(Flat(3.0).height(1.0, 2.0), 3.0);
        assert_eq!(HeightGrid::flat(7.5).height(123456.0, -9876.0), 7.5);
    }
    #[test]
    fn streaks_stand_on_the_slope() {
        let g = HeightGrid { min_x: -10.0, max_z: 10.0, cell_m: 10.0, w: 2, h: 2, y: vec![0.0, 10.0, 20.0, 30.0] };
        let (cam, v) = (Vec3::ZERO, velocity(&rc(), Vec3::ZERO, 1.0));
        for q in (0..rc().max_streaks).step_by(211) {
            let p = streak_pos_on(&rc(), q, 3.0, v, cam, &g);
            let base = g.height(p.x, p.z);
            assert!(p.y >= base - 1e-3 && p.y <= base + rc().height_m + 1e-3, "{p:?} base {base}");
        }
        let flat = streak_pos_on(&rc(), 9, 1.0, v, cam, &Flat(0.0));
        assert_eq!(flat, streak_pos(&rc(), 9, 1.0, v, cam, 0.0));
    }
    #[test]
    fn shaft_needs_rain_and_cloud_and_thins_toward_the_ground() {
        assert_eq!(shaft_density(&rc(), &sh(), 0.0, 1.0, 1.0, 1.0), 0.0, "dry map, no shaft");
        assert_eq!(shaft_density(&rc(), &sh(), 1.0, 0.0, 1.0, 1.0), 0.0, "no cloud overhead, no shaft");
        let full = shaft_density(&rc(), &sh(), 1.0, 1.0, 1.0, 1.0);
        assert!((full - 1.0).abs() < 1e-5);
        let ground = shaft_density(&rc(), &sh(), 1.0, 1.0, 1.0, 0.0);
        assert!((ground - sh().ground_keep).abs() < 1e-5 && ground < full, "fades toward the ground: {ground}");
        assert!(shaft_density(&rc(), &sh(), 1.0, 1.0, 0.0, 1.0) < 0.2 * full, "noise gaps are mostly clear");
        assert!(shaft_density(&rc(), &sh(), 0.4, 1.0, 1.0, 1.0) < shaft_density(&rc(), &sh(), 0.8, 1.0, 1.0, 1.0), "more precip, denser");
    }
    #[test]
    fn shaft_leans_downwind_and_ends_at_the_cloud_base() {
        let w = |sp: f32, g: f32| crate::Wind { from_deg: 270.0, speed_mps: sp, gust: g, ..crate::Wind::default() };
        assert_eq!(shaft_slant(&rc(), &sh(), &w(0.0, 0.0)), Vec2::ZERO);
        let s = shaft_slant(&rc(), &sh(), &w(8.0, 0.0));
        assert!(s.x > 0.02 && s.y.abs() < 1e-5, "{s:?}");
        assert_eq!(shaft_slant(&rc(), &sh(), &w(10.0, 0.0)), shaft_slant(&rc(), &sh(), &w(10.0, 0.9)), "gust must not move the shafts");
        assert!(shaft_slant(&rc(), &sh(), &w(10.0, 0.5)).length().atan().to_degrees() < 15.0, "bounded lean at 10 m/s");
        let (mut c, t) = (Vec2::ZERO, s);
        for _ in 0..60 { c = slew_slant(&sh(), c, t, 1.0); }
        assert!((c - t).length() < 0.06 * t.length(), "slew reaches the target");
        assert!(slew_slant(&sh(), Vec2::ZERO, t, 0.1).length() < 0.01 * t.length(), "slow");
        let base = Vec2::new(100.0, 50.0);
        assert_eq!(column_origin(base, 1000.0, 1000.0, s), base, "at the base the column starts at its own xz");
        let low = column_origin(base, 0.0, 1000.0, s);
        assert!(low.x < base.x, "rain at the ground fell from upwind: {low:?}");
        assert!((shaft_t_end(0.0, 0.5, 700.0, 1.0e4) - 1400.0).abs() < 1e-2);
        assert_eq!(shaft_t_end(0.0, -0.2, 700.0, 1.0e4), 1.0e4);
        assert_eq!(shaft_t_end(0.0, 0.001, 700.0, 5000.0), 5000.0);
    }
    // Budget (m) for the foot of a shaft swinging over a gust cycle: one pixel at 5 km for a 1920 px wide 75 deg view is
    // 2 * 5000 * tan(37.5 deg) / 1920 = 4.0 m, so a foot that moves less than that does not visibly swing.
    const SWING_BUDGET_M: f32 = 4.0;
    #[test]
    fn shafts_do_not_lean_with_gusts() {
        let (r, wind) = (rc(), crate::Wind::default());
        let swing = |cfg: &Shafts| {
            let (dt, mut cur, mut lo, mut hi) = (1.0 / 60.0, Vec2::ZERO, Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for i in 0..(70 * 60) {
                let t = i as f32 * dt;
                cur = shaft_slant_step(&r, cfg, &wind, crate::wind(&wind, t), cur, dt);
                if t >= 10.0 { lo = lo.min(cur); hi = hi.max(cur); }
            }
            (hi - lo).max_element() * crate::config::Config::default().clouds.bottom_m
        };
        let (default, red) = (swing(&sh()), swing(&Shafts { gust_lean: true, ..sh() }));
        println!("shaft foot swing over a gust cycle: default {default:.3} m, red arm {red:.3} m (budget {SWING_BUDGET_M} m)");
        assert!(default <= SWING_BUDGET_M, "default shafts swing {default} m, budget {SWING_BUDGET_M} m");
        assert!(red > SWING_BUDGET_M, "red arm must swing past the budget, got {red} m (budget {SWING_BUDGET_M} m)");
    }
    #[test]
    fn shelter_grid_takes_the_highest_roof() {
        let a = (Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 4.0, 10.0));
        let b = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 7.0, 5.0));
        let g = shelter_grid(&[a, b], 0.5, 1 << 20);
        assert_eq!(g.top(-5.0, -5.0), 4.0);
        assert_eq!(g.top(2.5, 2.5), 7.0, "the higher box wins where they overlap");
        assert_eq!(g.top(20.0, 0.0), NO_ROOF);
        assert_eq!(g.top(0.0, -10.5), NO_ROOF);
        assert!(g.cell_m == 0.5 && g.w == 40 && g.h == 40);
    }
    #[test]
    fn shelter_grid_caps_its_cells_and_handles_none() {
        assert_eq!(shelter_grid(&[], 0.5, 100).top(0.0, 0.0), NO_ROOF);
        let big = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 3.0, 1000.0));
        let g = shelter_grid(&[big], 0.5, 10_000);
        assert!(g.cell_m >= 10.0 - 1e-3 && g.w * g.h <= 10_100, "cell {} grid {}x{}", g.cell_m, g.w, g.h);
        assert_eq!(g.top(500.0, 500.0), 3.0);
    }
    #[test]
    fn floor_is_the_roof_over_the_ground() {
        let roofs = shelter_grid(&[(Vec3::new(-4.0, 0.0, -4.0), Vec3::new(4.0, 3.0, 4.0))], 0.5, 1 << 20);
        assert_eq!(floor_at(&Flat(1.0), &roofs, 0.0, 0.0), 3.0);
        assert_eq!(floor_at(&Flat(1.0), &roofs, 10.0, 0.0), 1.0);
        assert!(sheltered(&roofs, Vec3::new(0.0, 1.7, 0.0)));
        assert!(!sheltered(&roofs, Vec3::new(0.0, 5.0, 0.0)), "above the roof is open sky");
        assert!(!sheltered(&roofs, Vec3::new(10.0, 1.7, 0.0)));
    }
    #[test]
    fn kind_follows_air_unless_forced() {
        assert_eq!(kind(&rc(), 0.3), 0.3);
        assert_eq!(kind(&RainCfg { kind_force: Some(0.0), ..rc() }, 1.0), 0.0);
        assert_eq!(kind(&RainCfg { kind_force: Some(7.0), ..rc() }, 0.0), 1.0);
        assert_eq!(kind(&rc(), -2.0), 0.0);
    }
    #[test]
    fn liquid_share() {
        assert_eq!(liquid(1.0, 1.0), 0.0);
        assert_eq!(liquid(0.8, 0.0), 0.8);
        assert!((liquid(1.0, 0.5) - 0.5).abs() < 1e-6);
    }
    #[test]
    fn flake_share_tracks_kind() {
        let n = rc().max_streaks;
        let share = |k: f32| (0..n).filter(|&q| is_flake(q, k)).count() as f32 / n as f32;
        assert_eq!(share(0.0), 0.0);
        assert_eq!(share(1.0), 1.0);
        assert!((share(0.5) - 0.5).abs() < 0.03, "{}", share(0.5));
        let live: Vec<u32> = (0..n).filter(|&q| active(q, n, 0.5)).collect();
        let flakes = live.iter().filter(|&&q| is_flake(q, 0.5)).count() as f32 / live.len() as f32;
        assert!((flakes - 0.5).abs() < 0.05, "flakes among live streaks: {flakes}");
    }
    #[test]
    fn snow_falls_slowly_and_drifts() {
        let still = snow_velocity(&rc(), Vec3::ZERO);
        assert_eq!(still, Vec3::new(0.0, -rc().snow_fall_mps, 0.0));
        assert!(-still.y < fall_speed(&rc(), 0.0), "flakes fall slower than the lightest rain");
        let drift = snow_velocity(&rc(), Vec3::new(6.0, 0.0, 0.0));
        assert!(drift.x > 0.0 && slant_deg(drift) > slant_deg(velocity(&rc(), Vec3::new(6.0, 0.0, 0.0), 1.0)), "{drift:?}");
        assert!(snow_velocity(&rc(), Vec3::new(500.0, 0.0, 0.0)).x <= rc().snow_drift_max + 1e-4);
    }
    #[test]
    fn flakes_swirl_inside_the_window() {
        let cam = Vec3::new(123.0, 1.7, -45.0);
        let vel = snow_velocity(&rc(), Vec3::ZERO);
        for q in (0..rc().max_streaks).step_by(97) {
            for t in [0.0, 1.3, 77.7] {
                let p = flake_pos(&rc(), q, t, vel, cam, 0.0);
                let s = flake_pos(&RainCfg { flutter_m: 0.0, ..rc() }, q, t, vel, cam, 0.0);
                assert!(((p.x - s.x).hypot(p.z - s.z) - rc().flutter_m).abs() < 1e-3, "{p:?} {s:?}");
                assert!((p.x - cam.x).abs() <= rc().snow_half_m + rc().flutter_m + 1e-3 && (p.z - cam.z).abs() <= rc().snow_half_m + rc().flutter_m + 1e-3, "{p:?}");
                assert!(p.y >= 0.0 && p.y <= rc().height_m + 1e-3);
            }
        }
        let period = 1.0 / rc().flutter_hz;
        let xs: Vec<f32> = (0..8).map(|i| flake_pos(&rc(), 5, period * i as f32 / 8.0, vel, cam, 0.0).x).collect();
        let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(hi - lo > rc().flutter_m, "flake swirls: x spans {}", hi - lo);
    }
    /// A camera more than half the window over the floor has flakes around it (the window centres on it); at the ground the window
    /// stands on the floor as before; the legacy window never leaves the floor. The lift moves no flake: every height stays on its
    /// fall line, `b1 x height + drift` modulo the window.
    #[test]
    fn flake_window_rises_with_the_camera() {
        let (c, old) = (rc(), RainCfg { snow_legacy: true, ..rc() });
        let h = c.height_m;
        for i in 0..200 {
            let (b1, drift) = (i as f32 / 200.0, -0.37 * i as f32);
            let at_ground = flake_y(&c, b1, drift, 1.7, 0.0);
            assert_eq!(at_ground, flake_y(&old, b1, drift, 1.7, 0.0), "a camera at the ground keeps the old window");
            assert!((0.0..=h).contains(&at_ground));
            for cam_y in [40.0, 250.0] {
                let y = flake_y(&c, b1, drift, cam_y, 0.0);
                assert!((y - cam_y).abs() <= 0.5 * h + 1e-3, "flake at {y} outside the window around the camera at {cam_y}");
                assert!((rem(y - at_ground, h).min(h - rem(y - at_ground, h))) < 1e-2, "the lift moved flake {i} off its fall line");
                assert!(flake_y(&old, b1, drift, cam_y, 0.0) <= h, "legacy stays on the floor");
            }
        }
    }

    /// Flakes fall within their own prefix (`max_flakes`), drops within theirs (`max_streaks`); the mesh holds both, and the pass needs
    /// the drops' prefix only while rain falls and the flakes' only while snow does. Legacy: flakes share the drops' prefix.
    #[test]
    fn flakes_have_their_own_prefix() {
        let c = rc();
        assert!(c.max_flakes > c.max_streaks);
        assert_eq!(streak_quads(&c), c.max_flakes);
        let q = (c.max_streaks..c.max_flakes).find(|&q| is_flake(q, 0.5)).unwrap();
        assert!(streak_active(&c, q, 1.0, 0.5), "a flake past the drops' prefix falls");
        let d = (c.max_streaks..c.max_flakes).find(|&q| !is_flake(q, 0.5)).unwrap();
        assert!(!streak_active(&c, d, 1.0, 0.5), "a drop past the drops' prefix does not");
        assert!(!streak_active(&RainCfg { snow_legacy: true, ..rc() }, q, 1.0, 0.5), "legacy: flakes share the drops' prefix");
        for q in (0..c.max_streaks).step_by(13) { assert_eq!(streak_active(&c, q, 0.4, 0.0), active(q, c.max_streaks, 0.4), "rain is unchanged"); }
        assert_eq!((streak_need(&c, 0.0), streak_need(&c, 0.5), streak_need(&c, 1.0)), (c.max_streaks, c.max_flakes, c.max_flakes));
        assert_eq!(streak_need(&RainCfg { snow_legacy: true, ..rc() }, 1.0), c.max_streaks);
    }
    #[test]
    fn snow_cover_builds_while_snowing_and_melts_when_warm() {
        let step = |c: f32, i: f32, k: f32, t: f32, n: usize| (0..n).fold(c, |c, _| snow_cover_step(&rc(), c, i, k, t, 0.1));
        // 120 s of full snow reach the top (to f32 rounding); 130 s clamp to it exactly.
        assert!(step(0.0, 1.0, 1.0, -5.0, 1200) > 1.0 - 1e-5 && step(0.0, 1.0, 1.0, -5.0, 1300) == 1.0, "120 s of snow saturates");
        assert_eq!(step(0.0, 1.0, 0.0, -5.0, 1200), 0.0, "rain does not cover");
        let melted = step(1.0, 0.0, 1.0, 5.0, 1200);
        assert!(0.8 < melted && melted < 0.9 && (melted - 0.8667).abs() < 1e-3, "{melted}");
        assert_eq!(step(1.0, 0.0, 1.0, 0.0, 1200), 1.0, "below melt_c the cover holds");
    }
    #[test]
    fn snow_cover_takes_force_then_the_more_of_live_and_climate() {
        assert_eq!(snow_cover(&rc(), 0.2, 0.6), 0.6);
        assert_eq!(snow_cover(&rc(), 0.7, 0.1), 0.7);
        assert_eq!(snow_cover(&RainCfg { cover_force: Some(0.0), ..rc() }, 1.0, 1.0), 0.0);
        assert_eq!(snow_cover(&RainCfg { cover_force: Some(3.0), ..rc() }, 0.0, 0.0), 1.0);
    }
    #[test]
    fn snow_holds_on_flat_ground_only() {
        assert_eq!(snow_mask(&rc(), 1.0, 1.0), 1.0);
        assert_eq!(snow_mask(&rc(), 1.0, 0.5), 0.0, "steeper than cover_slope_lo");
        assert_eq!(snow_mask(&rc(), 0.5, 1.0), 0.5);
        let m = snow_mask(&rc(), 1.0, 0.725);
        assert!(0.0 < m && m < 1.0, "{m}");
    }
    /// Frame-to-frame step of drop 5 (wrapped difference, metres) over 300 s at 60 fps while the wind gusts, for a lean taken from `lean`.
    fn max_step(lean: impl Fn(f32) -> Vec3, drift_form: bool) -> f32 {
        let (c, cam, dt) = (rc(), Vec3::new(3.0, 1.7, -4.0), 1.0 / 60.0);
        let wrap = Vec3::new(2.0 * c.half_m, c.height_m, 2.0 * c.half_m);
        let (mut drift, mut vel, mut prev, mut worst) = (Vec3::ZERO, Vec3::ZERO, None::<Vec3>, 0.0f32);
        for i in 0..18000 {
            let t = 1000.0 + i as f32 * dt;
            vel = slew_vel(vel, velocity(&c, lean(t), 1.0), c.lean_tau_s, dt);
            drift = drift_step(drift, vel, dt, wrap);
            let p = if drift_form { streak_pos_drift(&c, 5, drift, cam, 0.0) } else { streak_pos(&c, 5, t, velocity(&c, lean(t), 1.0), cam, 0.0) };
            if let Some(q) = prev {
                let d = |a: f32, b: f32, w: f32| { let x = (a - b).abs(); x.min(w - x) };
                worst = worst.max(d(p.x, q.x, wrap.x).max(d(p.z, q.z, wrap.z)));
            }
            prev = Some(p);
        }
        worst
    }
    #[test]
    fn a_gusting_wind_never_teleports_a_drop() {
        let w = crate::Wind::default();
        let gusty = |t: f32| crate::wind(&w, t);
        let one_frame = velocity(&rc(), crate::wind(&crate::Wind { gust: 0.0, ..w.clone() }, 0.0) * (1.0 + w.gust), 1.0).length() / 60.0;
        let steady = max_step(gusty, true);
        assert!(steady <= one_frame + 1e-3, "a drop moved {steady} m in a frame, the wind allows {one_frame}");
        let red = max_step(gusty, false);
        assert!(red > 10.0 * one_frame, "red arm (velocity times time) must jump: {red} m against {one_frame}");
    }
    #[test]
    fn the_lean_never_reverses_frame_to_frame() {
        let c = rc();
        let w = crate::Wind { gust: 1.6, ..crate::Wind::default() };
        let mean = crate::wind(&crate::Wind { gust: 0.0, ..w.clone() }, 0.0);
        let mut vel = Vec3::ZERO;
        for i in 0..18000 {
            vel = slew_vel(vel, velocity(&c, lean_wind(mean, Vec2::ZERO), 1.0), c.lean_tau_s, 1.0 / 60.0);
            assert!(vel.x * mean.x >= 0.0 && vel.z * mean.z >= 0.0, "frame {i}: {vel:?} against the mean {mean:?}");
        }
        let live = |t: f32| velocity(&c, crate::wind(&w, t), 1.0);
        assert!((0..18000).any(|i| { let t = i as f32 / 60.0; live(t).x * mean.x < 0.0 }), "red arm: the raw gust (gust 1.6) does reverse the drop");
    }
    #[test]
    fn drift_stays_in_its_window() {
        let wrap = Vec3::new(80.0, 30.0, 80.0);
        let d = (0..100000).fold(Vec3::ZERO, |d, _| drift_step(d, Vec3::new(7.3, -8.1, -2.2), 1.0 / 60.0, wrap));
        assert!((0.0..=wrap.x).contains(&d.x) && (0.0..=wrap.y).contains(&d.y) && (0.0..=wrap.z).contains(&d.z), "{d:?}");
    }
    #[test]
    fn a_storm_rains_in_separate_shafts_with_gaps() {
        let sh = sh();
        let (mut lo, mut hi, mut wet, mut n) = (1.0f32, 0.0f32, 0u32, 0u32);
        for i in 0..200 {
            for j in 0..200 {
                let m = shaft_cell_mask(&sh, Vec2::new(i as f32, j as f32) * (10.0 * sh.cell_m / 200.0) - Vec2::splat(5.0 * sh.cell_m), 7);
                lo = lo.min(m); hi = hi.max(m); n += 1; if m > 0.5 { wet += 1; }
            }
        }
        let share = wet as f32 / n as f32;
        assert!(hi > 0.99 && lo < sh.cell_gap + 1e-3, "full shafts and dry gaps: {lo}..{hi}");
        assert!(0.05 < share && share < 0.6, "shafts cover part of the curtain, not all of it: {share}");
        assert_eq!(shaft_cell_mask(&Shafts { cell_m: 0.0, ..sh.clone() }, Vec2::new(123.0, -45.0), 7), 1.0, "red arm: one curtain");
        let p = Vec2::new(900.0, 1300.0);
        assert!((0..16).any(|s| shaft_cell_mask(&sh, p, s) != shaft_cell_mask(&sh, p, 0)), "storms differ by salt");
    }
    #[test]
    fn the_shaft_mask_is_continuous() {
        let sh = sh();
        let step = 1.0;
        let worst = (0..4000).map(|i| { let p = Vec2::new(i as f32 * 3.7 - 7000.0, i as f32 * 1.3); (shaft_cell_mask(&sh, p, 3) - shaft_cell_mask(&sh, p + Vec2::X * step, 3)).abs() }).fold(0.0, f32::max);
        assert!(worst < 0.05, "a metre moves the mask by {worst}");
    }
    /// The default veils: soft sides (a metre moves the mask far less than the legacy disc edge), lighter gaps that are not empty, wider at the base than at the ground.
    #[test]
    fn storm_veils_are_soft_wide_at_the_top_and_never_empty() {
        let sh = sh();
        let grad = |f: &dyn Fn(Vec2) -> f32| (0..4000).map(|i| { let p = Vec2::new(i as f32 * 3.7 - 7000.0, i as f32 * 1.3); (f(p) - f(p + Vec2::X)).abs() }).fold(0.0, f32::max);
        let (soft, hard) = (grad(&|p| shaft_veil_mask(&sh, p, 3, Vec2::ZERO, 0.0, 0.5)), grad(&|p| shaft_cell_mask(&sh, p, 3)));
        assert!(soft < 0.5 * hard, "veil edge {soft} per metre vs legacy disc {hard}");
        let cover = |hf: f32| {
            let (mut lo, mut sum) = (1.0f32, 0.0f32);
            for i in 0..100 { for j in 0..100 {
                let m = shaft_veil_mask(&sh, Vec2::new(i as f32, j as f32) * (10.0 * sh.cell_m / 100.0), 7, Vec2::ZERO, 0.0, hf);
                lo = lo.min(m); sum += m;
            } }
            (lo, sum / 1e4)
        };
        let ((lo0, ground), (_, top)) = (cover(0.0), cover(1.0));
        assert!(lo0 >= sh.veil_gap - 1e-4 && sh.veil_gap > 0.0, "gaps keep veil_gap: {lo0}");
        assert!(top > ground, "wider at the cloud base: {top} vs {ground}");
        let moved = (0..2000).filter(|&i| { let p = Vec2::new(i as f32 * 17.0, i as f32 * 5.0); (shaft_veil_mask(&sh, p, 3, Vec2::new(0.4, -0.3), 0.0, 0.5) - shaft_veil_mask(&sh, p, 3, Vec2::ZERO, 0.0, 0.5)).abs() > 0.05 }).count();
        assert!(moved > 200, "the noise moves the sides: {moved} of 2000 points");
        let p = Vec2::new(900.0, 1300.0);
        assert_eq!(shaft_veil_mask(&Shafts { cell_m: 0.0, ..sh.clone() }, p, 7, Vec2::ZERO, 0.0, 0.5), 1.0, "cell_m 0: one curtain");
    }
    #[test]
    fn the_two_by_two_sites_hold_every_veil_that_reaches_a_point() {
        let sh = sh();
        assert!(sh.cell_jitter + veil_r_max(&sh) <= 1.0, "the 2 x 2 block needs jitter + widest veil <= 1");
        for n in 0..3000 {
            let rel = Vec2::new((n as f32 * 97.31).sin() * 30000.0, (n as f32 * 41.7).cos() * 30000.0);
            let (rv, hf) = (((n % 7) as f32 / 6.0) - 0.5, (n % 5) as f32 / 4.0);
            let q = rel / sh.cell_m;
            let a = shaft_veil_mask(&sh, rel, 11, Vec2::ZERO, rv, hf);
            let b = veil_sites(&sh, q, 11, rv, hf, q.floor(), -3, 3);
            assert!((a - b).abs() < 1e-5, "at {rel:?}: {a} vs {b}");
        }
    }
    #[test]
    fn the_two_by_two_sites_hold_every_disc_that_reaches_a_point() {
        let sh = sh();
        assert!(sh.cell_jitter + sh.cell_r_hi <= 1.0, "the 2 x 2 block needs jitter + radius <= 1");
        for n in 0..3000 {
            let rel = Vec2::new((n as f32 * 97.31).sin() * 30000.0, (n as f32 * 41.7).cos() * 30000.0);
            let q = rel / sh.cell_m;
            assert_eq!(shaft_cell_mask(&sh, rel, 11), best_disc(&sh, q, 11, q.floor(), -3, 3), "at {rel:?}");
        }
    }
}
