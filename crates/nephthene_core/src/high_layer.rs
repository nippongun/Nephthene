//! The high cloud layer's tile (clouds.high): one tileable 2D field with two channels, built once at startup from the stdlib.
//! R is the cirrus field, domain-warped fractal value noise with a ridged term (the shader stretches it along the wind into fibres); G is the
//! altocumulus field, soft cellular domes (Worley) at two cell sizes with a faint row ripple. Each channel is rank-equalised to uniform 0..1, so coverage c covers a fraction c of the sky.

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
}
