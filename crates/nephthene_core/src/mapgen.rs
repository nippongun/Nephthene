//! Tileable coverage field for the built-in weather map: domain-warped Perlin fBm, rank-equalised to uniform -1..1.
use std::f32::consts::TAU;

/// Unit gradient of lattice point (x, y) of one octave, from an integer hash.
/// ponytail: the multipliers and shifts are a generic 32-bit avalanche mix (golden-ratio / murmur-style primes), not tuned;
/// swap in a stronger hash if lattice artefacts ever show.
fn gradient(x: u32, y: u32, octave: u32, seed: u32) -> (f32, f32) {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B) ^ octave.wrapping_mul(0xC2B2_AE35) ^ seed.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    let a = h as f32 / 4_294_967_296.0 * TAU;
    (a.cos(), a.sin())
}

/// Perlin noise at (u, v) (map fractions) on a lattice of `period` cells across the map, wrapped so it repeats every 1.0 in u and v.
fn perlin(u: f32, v: f32, period: u32, octave: u32, seed: u32) -> f32 {
    let (x, y) = (u * period as f32, v * period as f32);
    let (xf, yf) = (x.floor(), y.floor());
    let (fx, fy) = (x - xf, y - yf);
    let wrap = |c: f32| (c as i64).rem_euclid(period as i64) as u32;
    let (x0, y0) = (wrap(xf), wrap(yf));
    let (x1, y1) = ((x0 + 1) % period, (y0 + 1) % period);
    // Gradient dot offset from that corner.
    let corner = |cx: u32, cy: u32, dx: f32, dy: f32| { let g = gradient(cx, cy, octave, seed); g.0 * dx + g.1 * dy };
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (sx, sy) = (fade(fx), fade(fy));
    let top = corner(x0, y0, fx, fy) + (corner(x1, y0, fx - 1.0, fy) - corner(x0, y0, fx, fy)) * sx;
    let bot = corner(x0, y1, fx, fy - 1.0) + (corner(x1, y1, fx - 1.0, fy - 1.0) - corner(x0, y1, fx, fy - 1.0)) * sx;
    top + (bot - top) * sy
}

/// The field before equalisation at (u, v): fBm of `octaves` octaves (octave k has `cells << k` cells, amplitude 0.5^k), after the
/// position is pushed by `warp / cells` x two more single-octave fields (periodic, so the result still tiles).
pub(crate) fn noise(u: f32, v: f32, cells: u32, octaves: u32, warp: f32, seed: u32) -> f32 {
    let cells = cells.max(1);
    let (mut u, mut v) = (u, v);
    if warp != 0.0 {
        let k = warp / cells as f32;
        let (g1, g2) = (perlin(u, v, cells, 0, seed ^ 0x5bd1_e995), perlin(u, v, cells, 0, seed ^ 0x1b87_3593));
        (u, v) = (u + k * g1, v + k * g2);
    }
    // ponytail: fBm gain 0.5 and lacunarity 2 are fixed (doubling whole cells keeps the field tiling); the rank equalisation makes the
    // coverage spread independent of the gain, which only sets how rough the field is. Lift the gain into MapCfg if it needs tuning.
    (0..octaves.max(1)).map(|k| 0.5f32.powi(k as i32) * perlin(u, v, cells << k, k, seed)).sum()
}

/// n x n coverage swell values, row-major (j rows of v, i columns of u, texel centres at u = i / n): the tileable [`noise`] with each
/// value replaced by its rank mapped linearly to -1..1 (ties by index), so the result is uniform whatever the noise's own spread.
pub(crate) fn coverage_field(n: u32, cells: u32, octaves: u32, warp: f32, seed: u32) -> Vec<f32> {
    let n = n as usize;
    let raw: Vec<f32> = (0..n * n).map(|t| noise((t % n) as f32 / n as f32, (t / n) as f32 / n as f32, cells, octaves, warp, seed)).collect();
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by(|&a, &b| raw[a].total_cmp(&raw[b]).then(a.cmp(&b)));
    let mut out = vec![0.0; raw.len()];
    let last = (raw.len().max(2) - 1) as f32;
    for (rank, &t) in order.iter().enumerate() { out[t] = rank as f32 / last * 2.0 - 1.0; }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::MapCfg, WeatherMap};

    fn coverage(m: &WeatherMap) -> Vec<f32> { m.rgba.chunks(4).map(|p| p[0] as f32 / 255.0).collect() }
    fn share(c: &[f32], f: impl Fn(f32) -> bool) -> f32 { c.iter().filter(|&&x| f(x)).count() as f32 / c.len() as f32 }

    // The default map stays the sine product, so every existing look is unchanged.
    #[test]
    fn default_map_is_the_sine_product() {
        let m = MapCfg::default();
        let map = WeatherMap::procedural(&m);
        let n = m.default_px.max(2);
        for (i, j) in [(0, 0), (1, 2), (n / 3, n / 2), (n - 1, 5), (n / 2 + 1, n - 1)] {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let swell = (TAU * m.default_cycles[0] * u + m.default_phase[0]).sin() * (TAU * m.default_cycles[1] * v + m.default_phase[1]).sin();
            let want = ((m.default_coverage + m.default_coverage_swing * swell).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            assert_eq!(map.rgba[((j * n + i) * 4) as usize], want, "texel ({i}, {j})");
        }
    }

    // The map wraps, so the field must repeat exactly every 1.0 in u and in v, warped or not.
    #[test]
    fn noise_tiles() {
        for warp in [0.0, 0.7] {
            for (u, v) in [(0.13, 0.41), (0.77, 0.052), (0.5, 0.9)] {
                let a = noise(u, v, 8, 4, warp, 3);
                assert!((a - noise(u + 1.0, v, 8, 4, warp, 3)).abs() < 1e-3, "u seam, warp {warp}");
                assert!((a - noise(u, v + 1.0, 8, 4, warp, 3)).abs() < 1e-3, "v seam, warp {warp}");
            }
        }
    }

    // A field of separate cumulus needs clear sky and dense patches both common; a sixth of the map each is the least that reads as
    // both. The equalised field is uniform 0..0.6 here, so about 0.2 and 0.25 are expected. The sine swell (red arm) has no clear sky.
    fn both_common(m: &MapCfg) -> (f32, f32) {
        let c = coverage(&WeatherMap::procedural(m));
        (share(&c, |x| x < 0.12), share(&c, |x| x > 0.45))
    }

    #[test]
    fn noise_map_has_clear_sky_and_dense_patches() {
        let m = MapCfg { default_px: 256, default_noise: 1.0, default_coverage: 0.3, default_coverage_swing: 0.3, default_noise_warp: 0.5, ..MapCfg::default() };
        let (clear, dense) = both_common(&m);
        assert!(clear >= 0.15 && dense >= 0.15, "clear {clear}, dense {dense}");
        let (clear, dense) = both_common(&MapCfg { default_px: 256, ..MapCfg::default() });
        assert!(!(clear >= 0.15 && dense >= 0.15), "red arm passes: clear {clear}, dense {dense}");
    }

    #[test]
    fn mean_coverage_is_the_configured_one() {
        let m = MapCfg { default_px: 256, default_noise: 1.0, default_coverage: 0.3, default_coverage_swing: 0.3, default_noise_warp: 0.5, ..MapCfg::default() };
        let c = coverage(&WeatherMap::procedural(&m));
        let mean = c.iter().sum::<f32>() / c.len() as f32;
        assert!((mean - 0.3).abs() < 0.01, "mean coverage {mean}");
    }

    #[test]
    fn seeds_differ() {
        let m = |s| WeatherMap::procedural(&MapCfg { default_px: 64, default_noise: 1.0, default_noise_seed: s, ..MapCfg::default() }).rgba;
        assert_ne!(m(1), m(2));
    }

    // Smooth at texel scale (neighbours close) yet not flat.
    #[test]
    fn field_is_smooth_but_not_constant() {
        let n = 256;
        let f = coverage_field(n, 8, 4, 0.0, 1);
        let (mut sum, mut count) = (0.0, 0);
        for row in f.chunks(n as usize) { for w in row.windows(2) { sum += (w[1] - w[0]).abs(); count += 1; } }
        let mean = sum / count as f32;
        assert!(mean < 0.1 && mean > 0.004, "mean neighbour difference {mean}");
    }
}
