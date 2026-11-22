//! The high cloud layer's tile (clouds.high): one tileable 2D field with two channels, built once at startup from the stdlib.
//! `field_strands` (the default): R is cirrus, patches of thin fibrous strands with clear sky between them, their direction turning slowly across the
//! tile, frayed at the tail, some hooked at the head (uncinus), bright and dim along their length; G is altocumulus, rows or a mackerel pattern of
//! small domed cells of varying size, with gaps. Each channel is rank-equalised over its material (the texels that hold cloud), so `coverage` c shows
//! the brightest share c of the material, and the texels with none stay 0 (clear sky).
//! `field` (clouds.high.legacy_field): the first version, R a domain-warped fractal that the shader stretches along the wind into fibres, G soft
//! cellular domes, each rank-equalised over the whole tile so coverage c covers a fraction c of the sky.

fn hash(x: i32, y: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15; h = h.wrapping_mul(0x2C1B_3C6D); h ^= h >> 12; h = h.wrapping_mul(0x297A_2D39); h ^ (h >> 15)
}
fn unit(h: u32) -> f32 { (h >> 8) as f32 / 16_777_216.0 }

/// Value noise in 0..1 with period `f` cells over p in 0..1 (wraps).
fn value(p: [f32; 2], f: i32, salt: u32) -> f32 {
    let (qx, qy) = (p[0] * f as f32, p[1] * f as f32);
    let (cx, cy) = (qx.floor(), qy.floor());
    let (tx, ty) = (qx - cx, qy - cy);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let v = |i: i32, j: i32| unit(hash((cx as i32 + i).rem_euclid(f), (cy as i32 + j).rem_euclid(f), salt));
    let (a, b) = (v(0, 0) + (v(1, 0) - v(0, 0)) * sx, v(0, 1) + (v(1, 1) - v(0, 1)) * sx);
    a + (b - a) * sy
}

/// Distance to the nearest feature point in cells (capped at 1), on a lattice of `f` cells that wraps.
fn worley(p: [f32; 2], f: i32, salt: u32) -> f32 {
    let (qx, qy) = (p[0] * f as f32, p[1] * f as f32);
    let (cx, cy) = (qx.floor() as i32, qy.floor() as i32);
    let mut best = f32::MAX;
    for dy in -1..=1 { for dx in -1..=1 {
        let (x, y) = (cx + dx, cy + dy);
        let h = hash(x.rem_euclid(f), y.rem_euclid(f), salt);
        let (fx, fy) = (x as f32 + unit(h) - qx, y as f32 + unit(h.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995) - qy);
        best = best.min(fx.hypot(fy));
    }}
    best.min(1.0)
}

/// Replace each value by its rank over the whole list, 0..1.
fn equalise(v: &mut [f32]) {
    let mut order: Vec<usize> = (0..v.len()).collect();
    order.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let last = (v.len() - 1).max(1) as f32;
    for (rank, i) in order.into_iter().enumerate() { v[i] = rank as f32 / last; }
}

/// The tile, `res` x `res` texels, R then G per texel, 8-bit.
pub fn field(res: u32) -> Vec<u8> {
    let n = (res * res) as usize;
    let (mut cirrus, mut cells) = (vec![0.0f32; n], vec![0.0f32; n]);
    for i in 0..n {
        let p = [(i as u32 % res) as f32 / res as f32, (i as u32 / res) as f32 / res as f32];
        // Cirrus: the position is pushed by a slow value-noise vector (domain warp: the streaks curl and fork), then 5 octaves from 8 cells (gain 0.5,
        // lacunarity 2) give the fine grain the shader's stretch turns into fibres; a ridged copy (thin bright creases) takes 40% of the mix.
        // ponytail: warp 0.06 of the tile, 8 base cells, 5 octaves, ridge share 0.4, fixed: the field's look. Lift into config if a host needs another mix.
        let wp = [p[0] + 0.06 * (value(p, 3, 51) - 0.5), p[1] + 0.06 * (value(p, 3, 52) - 0.5)];
        let (mut a, mut r, mut w) = (0.0, 0.0, 0.0);
        for o in 0..5 {
            let g = 0.5f32.powi(o);
            let v = value(wp, 8 << o, 11 + o as u32);
            a += g * v; r += g * (1.0 - (2.0 * v - 1.0).abs()); w += g;
        }
        cirrus[i] = 0.6 * a / w + 0.4 * r / w;
        // Altocumulus: soft domes (a smoothstep of the distance to the nearest feature point: flat top, no spike, flat edge) at two cell sizes (16 and 28
        // cells) that a slow value noise swaps between patch by patch, on a position bent by a slow warp; the domes are wide enough to run together into
        // clusters, a row ripple (12 rows, wandering with the same noise) takes the field toward a mackerel pattern, and a 24 / 48-cell value noise wobbles each
        // cell's outline and gaps the rows, so the cells are neither a regular grid of dots nor spiked.
        // ponytail: 16 / 28 cells, dome radius 1.1 cell, warp 0.1, row ripple 12 rows at 50%, wobble 24 / 48 cells at 60%: fixed look, untuned.
        let cp = [p[0] + 0.1 * (value(p, 3, 53) - 0.5), p[1] + 0.1 * (value(p, 3, 54) - 0.5)];
        let dome = |d: f32| { let c = (1.0 - d / 1.1).max(0.0); c * c * (3.0 - 2.0 * c) };
        let patch = value(p, 3, 55);
        let sel = (patch * 3.0 - 1.0).clamp(0.0, 1.0);
        let big = dome(worley(cp, 16, 31));
        let small = dome(worley(cp, 28, 37));
        let rows = 0.5 + 0.5 * (std::f32::consts::TAU * (12.0 * cp[1] + 1.5 * value(p, 3, 56))).sin();
        let wobble = 0.6 * value(cp, 24, 57) + 0.4 * value(cp, 48, 58);
        cells[i] = (big + (small - big) * sel) * (0.5 + 0.5 * rows) * (0.4 + wobble);
    }
    equalise(&mut cirrus);
    equalise(&mut cells);
    cirrus.iter().zip(&cells).flat_map(|(a, b)| [a, b].map(|c| (c * 255.0 + 0.5) as u8)).collect()
}

/// The tile edge (m) the strand and cell sizes of `field_strands` are set for (the default of clouds.high.tile_m); another tile_m scales them.
pub const TILE_M: f32 = 60_000.0;
/// A texel below this share of the channel's peak holds no cloud (clear sky); the rest is equalised.
/// ponytail: 3% of the peak (a strand's Gaussian skirt past about 2.6 sigma): look shaping, untuned.
const MATERIAL_FLOOR: f32 = 0.03;

/// The look of the strand field. `turn` is the amplitude (rad) of the slow angle field the strands follow, `hook` the share of strands with a hook at the head.
#[derive(Clone, Copy)]
struct Strands { turn: f32, hook: f32, jitter: f32, fine: f32 }
/// ponytail: turn 1.2 rad (the field's std is about 0.3 of it, 20 deg: the direction moves +-20-40 deg over 10-20 km), a 20 km and a 9 km part (30% of it), each strand tilted
/// by +-0.2 rad of its own, hook 0.3: untuned.
const STRANDS: Strands = Strands { turn: 1.2, hook: 0.3, jitter: 0.4, fine: 0.3 };

fn smooth(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// Smooth 1D value noise in 0..1 (does not wrap).
fn noise1(x: f32, salt: u32) -> f32 {
    let (c, t) = (x.floor(), x - x.floor());
    let h = |i: f32| unit(hash(i as i32, 0, salt));
    h(c) + (h(c + 1.0) - h(c)) * t * t * (3.0 - 2.0 * t)
}

/// Replace the values of the texels that hold cloud (at least MATERIAL_FLOOR of the peak) by their rank among them, 0..1; the rest become 0. A histogram
/// of 65536 bins (the result is 8-bit): linear in the texel count, where a sort over a 2048^2 tile is not.
fn equalise_material(v: &mut [f32]) {
    const BINS: usize = 1 << 16;
    let top = v.iter().cloned().fold(0.0, f32::max).max(1e-6);
    let (bin, floor) = (|x: f32| ((x / top) * (BINS - 1) as f32) as usize, MATERIAL_FLOOR * top);
    let mut hist = vec![0u32; BINS];
    for &x in v.iter() { if x >= floor { hist[bin(x)] += 1; } }
    let n = hist.iter().sum::<u32>().max(1) as f32;
    let (mut run, mut cdf) = (0u32, vec![0.0f32; BINS]);
    for (i, h) in hist.iter().enumerate() { cdf[i] = (run as f32 + 0.5 * *h as f32) / n; run += h; }
    for x in v.iter_mut() { *x = if *x >= floor { cdf[bin(*x)] } else { 0.0 }; }
}

/// One texel-wrapping Gaussian dab of peak `amp` and standard deviation `sigma` (m) at (x, y) m: each texel keeps the larger of its value and the dab's.
/// A sigma under 0.7 texel is drawn at 0.7 with its amplitude scaled down, so a thin strand does not flicker between texels.
fn dab(v: &mut [f32], res: usize, [x, y]: [f32; 2], sigma: f32, amp: f32) {
    let t = TILE_M / res as f32;
    let se = sigma.max(0.7 * t);
    let (amp, r) = (amp * sigma / se, (3.0 * se / t).ceil() as i32);
    let (cx, cy) = ((x / t - 0.5).round() as i32, (y / t - 0.5).round() as i32);
    for j in cy - r..=cy + r { for i in cx - r..=cx + r {
        let (dx, dy) = ((i as f32 + 0.5) * t - x, (j as f32 + 0.5) * t - y);
        let a = amp * (-(dx * dx + dy * dy) / (2.0 * se * se)).exp();
        let k = j.rem_euclid(res as i32) as usize * res + i.rem_euclid(res as i32) as usize;
        if a > v[k] { v[k] = a; }
    }}
}

/// Cirrus patches: a 20 km and a 12 km value noise thresholded to about half the tile; 0 = clear sky.
/// ponytail: weights 0.6 / 0.4 of 3 / 5 cells, ramp 0.42-0.55 of the noise: untuned.
/// ponytail: the noise is read an eighth of the tile back along each axis, so the 30 km round the world origin (where a camera at the default pose looks up)
/// holds both patch and gap (mean patch value 0.6) and not one gap: look shaping, untuned.
fn patch(p: [f32; 2]) -> f32 {
    let p = [(p[0] - 0.125).rem_euclid(1.0), (p[1] - 0.125).rem_euclid(1.0)];
    smooth(0.42, 0.55, 0.6 * value(p, 3, 63) + 0.4 * value(p, 5, 64))
}

/// The cirrus field, equalised over its material, `res` x `res`.
fn cirrus(res: usize, look: Strands) -> Vec<f32> {
    let mut v = vec![0.0f32; res * res];
    let t = TILE_M / res as f32;
    let tile = |x: f32, y: f32| [(x / TILE_M).rem_euclid(1.0), (y / TILE_M).rem_euclid(1.0)];
    // The strands' direction: a 20 km and a 9 km value noise, so it turns slowly across the sky.
    let angle = |p: [f32; 2]| look.turn * ((1.0 - look.fine) * (2.0 * value(p, 3, 61) - 1.0) + look.fine * (2.0 * value(p, 7, 62) - 1.0));
    // ponytail: 4500 candidate starts (about 1700 accepted: the strands cover about two fifths of the tile), strand 2-10 km long (mean 5), FWHM 50-300 m (mean 133),
    // 1-4 fibres, a 1.5 km hook with 115-170 deg of curl, brightness noise of 1.5 km: fixed look, untuned.
    for i in 0..4500u32 {
        let r = |k: u32| unit(hash(i as i32, k as i32, 71));
        let start = [r(0) * TILE_M, r(1) * TILE_M];
        if r(2) >= patch(tile(start[0], start[1])) * (0.25 + 0.75 * value(tile(start[0], start[1]), 16, 65)) { continue; }
        let len = 2000.0 + 8000.0 * r(3).powf(1.5);
        let (wid, amp) = (50.0 + 250.0 * r(4) * r(4), 0.5 + 0.5 * r(5));
        let (jit, bend) = ((r(6) - 0.5) * look.jitter, (r(7) - 0.5) * 0.5);
        let hooked = r(8) < look.hook;
        let (side, hook_len, curl) = (if r(9) < 0.5 { 1.0 } else { -1.0 }, (0.3 * len).min(1500.0), 2.0 + r(10));
        let s0 = 1.0 - hook_len / len;
        let n = (len / t).ceil() as usize;
        // The path: the heading follows the angle field, plus the strand's own tilt and bend, plus the curl over the last hook_len.
        let mut path = Vec::with_capacity(n + 1);
        let mut pos = start;
        for k in 0..=n {
            let s = k as f32 / n as f32;
            let h = angle(tile(pos[0], pos[1])) + jit + bend * (s - 0.5) + if hooked { side * curl * smooth(s0, 1.0, s) } else { 0.0 };
            path.push((pos, h, s));
            pos = [pos[0] + t * h.cos(), pos[1] + t * h.sin()];
        }
        for j in 0..1 + (r(11) * 4.0) as u32 {
            let f = |k: u32| unit(hash(i as i32, (20 + 10 * j + k) as i32, 72));
            // Fibre 0 is the core; the others start later (ragged tail), fan out toward the tail (fray), end early, are thinner and dimmer.
            let (s_a, s_b, fan, fw, fa) = if j == 0 { (0.0, 1.0, 0.0, 1.0, 1.0) } else { (0.05 + 0.3 * f(0), 0.75 + 0.25 * f(1), (if f(2) < 0.5 { 1.0 } else { -1.0 }) * (0.3 + 0.7 * f(3)) * 0.12 * len, 0.4 + 0.5 * f(4), 0.5 + 0.4 * f(5)) };
            let fade = if hooked && j == 0 { 0.07 } else { 0.25 };
            let phase = f(6) * 100.0;
            for &(p, h, s) in &path {
                if s < s_a || s > s_b { continue; }
                let off = fan * (1.0 - smooth(0.0, 0.7, s));
                let q = [p[0] - off * h.sin(), p[1] + off * h.cos()];
                let env = smooth(s_a, s_a + 0.3, s) * (1.0 - smooth(s_b - fade, s_b, s));
                let m = 0.3 + 0.7 * noise1(s * len / 1500.0 + phase, 73 + j);
                let c = patch(tile(q[0], q[1])).sqrt();
                let swell = if hooked && j == 0 { 1.0 + 0.8 * smooth(s0, 1.0, s) } else { 1.0 };
                dab(&mut v, res, q, wid * fw * swell / 2.355, amp * fa * m * env * c);
            }
        }
    }
    equalise_material(&mut v);
    v
}

/// The altocumulus field, equalised over its material, `res` x `res`: rows of domed cells along the tile's y (across the wind) that wander, with a row's
/// spacing and cell diameter (300-1000 m) varying from row to row, cells staggered at random along the rows, and gaps where a slow patch noise or a draw drops them.
fn cells(res: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; res * res];
    let t = TILE_M / res as f32;
    // Positions from a list of steps, scaled so they sum to exactly the tile edge: the rows and the cells along a row both wrap.
    let ring = |steps: Vec<f32>| -> Vec<f32> {
        let k = TILE_M / steps.iter().sum::<f32>();
        steps.iter().scan(0.0, |a, s| { let p = *a; *a += s * k; Some(p) }).collect()
    };
    let diam = |k: f32| 300.0 + 700.0 * noise1(k * 0.3, 81);
    // ponytail: row spacing 1.1-1.5 x the diameter, cell spacing 1.05-1.3 x the local diameter (a gap of at least 0.05 of one), diameter 300-1000 m by row, x0.65-1.35
    // along the row, a cell 1.0-1.4 times as wide across the row as along it, 5% dropped, the rest gated by a 20 km and a 10 km noise (weights 0.65 / 0.35, ramp 0.25-0.4), outline wobble +-25% in radius squared at 625 m, row wander 30% of the row spacing, staggered: fixed look, untuned.
    let (mut k, mut acc, mut steps) = (0.0f32, 0.0f32, vec![]);
    while acc < TILE_M { let d = diam(k); let s = d * (1.1 + 0.4 * unit(hash(k as i32, 0, 82))); steps.push(s); acc += s; k += 1.0; }
    let rows = ring(steps);
    for (ri, &x0) in rows.iter().enumerate() {
        let d_row = diam(ri as f32);
        let spacing = TILE_M / rows.len() as f32;
        let local = |y: f32| d_row * (0.65 + 0.7 * noise1(y / 2500.0 + ri as f32 * 7.0, 89));
        let (mut acc, mut steps) = (0.0f32, vec![]);
        while acc < TILE_M { let s = local(acc) * (1.05 + 0.25 * unit(hash(steps.len() as i32, ri as i32, 83))); steps.push(s); acc += s; }
        let along = ring(steps);
        let shift = unit(hash(ri as i32, 1, 84)) * TILE_M;
        for (ci, &y0) in along.iter().enumerate() {
            let r = |q: u32| unit(hash(ci as i32, ri as i32 * 8 + q as i32, 85));
            let y = y0 + shift;
            let d_cell = local(y0) * (0.8 + 0.4 * r(7));
            let wander = 0.3 * spacing * (2.0 * value([(y / TILE_M).rem_euclid(1.0), 0.5], 4, 86) - 1.0);
            let c = [x0 + wander + (r(0) - 0.5) * 0.3 * spacing, y + (r(1) - 0.5) * 0.2 * d_cell];
            let tp = [(c[0] / TILE_M).rem_euclid(1.0), (c[1] / TILE_M).rem_euclid(1.0)];
            if r(2) < 0.05 || r(3) >= smooth(0.25, 0.4, 0.65 * value(tp, 3, 87) + 0.35 * value(tp, 6, 88)) { continue; }
            let ry = 0.5 * d_cell;
            let rx = ry * (1.0 + 0.4 * r(5));
            let amp = 0.6 + 0.4 * r(6);
            let (cx, cy, nx, ny) = ((c[0] / t - 0.5).round() as i32, (c[1] / t - 0.5).round() as i32, (rx / t).ceil() as i32 + 1, (ry / t).ceil() as i32 + 1);
            for j in cy - ny..=cy + ny { for i in cx - nx..=cx + nx {
                let (dx, dy) = ((i as f32 + 0.5) * t - c[0], (j as f32 + 0.5) * t - c[1]);
                let pt = [((i as f32 + 0.5) / res as f32).rem_euclid(1.0), ((j as f32 + 0.5) / res as f32).rem_euclid(1.0)];
                let q = ((dx / rx).powi(2) + (dy / ry).powi(2)) * (0.75 + 0.5 * value(pt, 96, 89));
                if q >= 1.0 { continue; }
                let h = amp * (1.0 - q);
                let k = j.rem_euclid(res as i32) as usize * res + i.rem_euclid(res as i32) as usize;
                if h > v[k] { v[k] = h; }
            }}
        }
    }
    equalise_material(&mut v);
    v
}

/// The tile of the strand and cell generator, `res` x `res` texels, R (cirrus) then G (altocumulus) per texel, 8-bit.
pub fn field_strands(res: u32) -> Vec<u8> {
    let (a, b) = (cirrus(res as usize, STRANDS), cells(res as usize));
    a.iter().zip(&b).flat_map(|(a, b)| [a, b].map(|c| (c * 255.0 + 0.5) as u8)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each channel is uniform on 0..1 (coverage c covers a fraction c), wraps without a seam, and the two fields differ.
    #[test]
    fn field_is_equalised_tileable_and_two_fields() {
        let res = 64usize;
        let d = field(res as u32);
        assert_eq!(d.len(), 2 * res * res);
        let ch = |c: usize| (0..res * res).map(|i| d[2 * i + c]).collect::<Vec<u8>>();
        for c in 0..2 {
            let v = ch(c);
            for t in [51u8, 102, 153, 204] {
                let above = v.iter().filter(|&&x| x > t).count() as f32 / v.len() as f32;
                assert!((above - (1.0 - t as f32 / 255.0)).abs() < 0.01, "channel {c} not uniform at {t}: {above}");
            }
            // The step across the wrap is no bigger than the typical interior step.
            let step = |a: usize, b: usize| (v[a] as f32 - v[b] as f32).abs();
            let interior: f32 = (0..res).flat_map(|y| (0..res - 1).map(move |x| (x, y))).map(|(x, y)| step(y * res + x, y * res + x + 1)).sum::<f32>() / (res * (res - 1)) as f32;
            let seam: f32 = (0..res).map(|y| step(y * res + res - 1, y * res)).sum::<f32>() / res as f32;
            assert!(seam < 2.0 * interior + 1.0, "channel {c} seam step {seam} vs interior {interior}");
        }
        assert_ne!(ch(0), ch(1));
    }

    /// The strand and cell field: each channel has clear sky (texels at 0) and cloud, the cloud texels are uniform on 0..1 (coverage c shows the brightest
    /// share c of them), the tile wraps without a seam, and the two fields differ.
    #[test]
    fn strand_field_is_sparse_equalised_tileable_and_two_fields() {
        let res = 512usize;
        let d = field_strands(res as u32);
        assert_eq!(d.len(), 2 * res * res);
        let ch = |c: usize| (0..res * res).map(|i| d[2 * i + c]).collect::<Vec<u8>>();
        for c in 0..2 {
            let v = ch(c);
            let zero = v.iter().filter(|&&x| x == 0).count() as f32 / v.len() as f32;
            assert!((0.3..0.85).contains(&zero), "channel {c}: clear-sky share {zero}");
            let cloud: Vec<u8> = v.iter().cloned().filter(|&x| x > 0).collect();
            for t in [51u8, 102, 153, 204] {
                let above = cloud.iter().filter(|&&x| x > t).count() as f32 / cloud.len() as f32;
                assert!((above - (1.0 - t as f32 / 255.0)).abs() < 0.02, "channel {c} cloud texels not uniform at {t}: {above}");
            }
            let step = |a: usize, b: usize| (v[a] as f32 - v[b] as f32).abs();
            let interior: f32 = (0..res).flat_map(|y| (0..res - 1).map(move |x| (x, y))).map(|(x, y)| step(y * res + x, y * res + x + 1)).sum::<f32>() / (res * (res - 1)) as f32;
            let seam: f32 = (0..res).map(|y| step(y * res + res - 1, y * res)).sum::<f32>() / res as f32;
            assert!(seam < 2.0 * interior + 1.0, "channel {c} seam step {seam} vs interior {interior}");
        }
        assert_ne!(ch(0), ch(1));
    }

    /// Spread (degrees, circular standard deviation of the doubled angle) of the local strand direction over 7.5 km blocks of the cirrus field: the direction
    /// of each block is the structure tensor's, and a block counts when it holds cloud.
    fn direction_spread(v: &[f32], res: usize) -> f32 {
        let blk = res / 8;
        let g = |x: usize, y: usize| v[(y % res) * res + x % res];
        let (mut c, mut s, mut w) = (0.0f64, 0.0f64, 0.0f64);
        for by in 0..8 { for bx in 0..8 {
            let (mut jxx, mut jyy, mut jxy) = (0.0f64, 0.0f64, 0.0f64);
            for y in by * blk..(by + 1) * blk { for x in bx * blk..(bx + 1) * blk {
                let (gx, gy) = ((g(x + 1, y) - g(x + res - 1, y)) as f64, (g(x, y + 1) - g(x, y + res - 1)) as f64);
                jxx += gx * gx; jyy += gy * gy; jxy += gx * gy;
            }}
            let n = jxx + jyy;
            if n < 1.0 { continue; }
            let a = (jxy * 2.0).atan2(jxx - jyy);
            c += n * a.cos(); s += n * a.sin(); w += n;
        }}
        let r = (c.hypot(s) / w).clamp(1e-6, 1.0);
        ((-2.0 * r.ln()).sqrt() / 2.0).to_degrees() as f32
    }

    /// The strand direction turns across the tile: the spread of the local direction is at least 10 degrees (the target is +-20-40 degrees at the extremes, about
    /// two standard deviations); with the angle field off (`turn` 0, the mechanism absent) it is under half of that: only each strand's own tilt and hook are left.
    #[test]
    fn cirrus_direction_turns_with_the_angle_field() {
        let res = 1024;
        let on = direction_spread(&cirrus(res, STRANDS), res);
        let off = direction_spread(&cirrus(res, Strands { turn: 0.0, ..STRANDS }), res);
        println!("direction spread: angle field on {on:.1} deg, off {off:.1} deg");
        assert!(on >= 10.0, "direction spread {on} deg");
        assert!(off < 5.0, "angle field off still spreads {off} deg (on {on})");
    }
}
