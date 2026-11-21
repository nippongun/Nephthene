//! The high cloud layer's tile (clouds.high): one tileable 2D field with two channels, built once at startup from the stdlib.
//! R is the cirrus field, fractal value noise (the shader stretches it along the wind into streaks); G is the altocumulus field,
//! cellular (inverted Worley, billows). Each channel is rank-equalised to uniform 0..1, so coverage c covers a fraction c of the sky.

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
        // ponytail: 5 octaves from 4 cells (gain 0.5, lacunarity 2) and 16 + 32 cell Worley at 0.7 / 0.3: the field's look, fixed. Lift into config if a host needs another scale mix.
        let (mut a, mut w) = (0.0, 0.0);
        for o in 0..5 { let g = 0.5f32.powi(o); a += g * value(p, 4 << o, 11 + o as u32); w += g; }
        cirrus[i] = a / w;
        cells[i] = 1.0 - (0.7 * worley(p, 16, 31) + 0.3 * worley(p, 32, 37));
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
