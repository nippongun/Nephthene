//! Tileable blue-noise rank tile by void-and-cluster (Ulichney 1993). Pure, stdlib only; the cloud march reads it as its jitter.

/// Side of the tile in pixels (it tiles, so the shader wraps with `& (N - 1)`).
pub const N: usize = 64;
const CELLS: usize = N * N;
/// Gaussian sigma in pixels (Ulichney's 1.5), and the share of pixels set in the starting pattern (his 10 %).
const SIGMA: f32 = 1.5;
const START_ONES: usize = CELLS / 10;

/// Energy a set pixel adds at toroidal offset (dx, dy), as one flat table over the tile.
fn kernel() -> Vec<f32> {
    let wrap = |d: usize| d.min(N - d) as f32;
    (0..CELLS).map(|i| { let (dx, dy) = (wrap(i % N), wrap(i / N)); (-(dx * dx + dy * dy) / (2.0 * SIGMA * SIGMA)).exp() }).collect()
}

/// The binary pattern and its blurred energy; `toggle` adds or removes one pixel's kernel.
struct Pattern { on: Vec<bool>, energy: Vec<f32>, kernel: Vec<f32> }
impl Pattern {
    fn toggle(&mut self, p: usize, set: bool) {
        self.on[p] = set;
        let s = if set { 1.0 } else { -1.0 };
        let (px, py) = (p % N, p / N);
        for y in 0..N {
            let ky = ((y + N - py) % N) * N;
            for x in 0..N { self.energy[y * N + x] += s * self.kernel[ky + (x + N - px) % N]; }
        }
    }
    /// The pixel in state `set` with the highest (cluster) or lowest (void) energy; first on ties, so the tile is deterministic.
    fn extreme(&self, set: bool, highest: bool) -> usize {
        let mut best = usize::MAX;
        for p in (0..CELLS).filter(|p| self.on[*p] == set) {
            if best == usize::MAX || (self.energy[p] > self.energy[best]) == highest && self.energy[p] != self.energy[best] { best = p; }
        }
        best
    }
}

/// A `N` x `N` tile of ranks, a permutation of 0..N*N whose low ranks, and every prefix of ranks, are spread as evenly as the
/// toroidal Gaussian allows. Row-major. `seed` picks the starting pattern.
/// ponytail: the dense half is filled by inserting at the largest void (Ulichney's phase 3 inverts the pattern and removes the tightest
/// cluster, which picks the same pixel up to ties); the full-tile kernel makes this O(N^4) per phase, about 50 M multiply-adds at startup.
pub fn rank_tile(seed: u32) -> Vec<u16> {
    let mut pat = Pattern { on: vec![false; CELLS], energy: vec![0.0; CELLS], kernel: kernel() };
    // Starting pattern: a deterministic shuffle prefix (xorshift32 on a Fisher-Yates).
    let mut order: Vec<usize> = (0..CELLS).collect();
    let mut s = seed | 1;
    for i in (1..CELLS).rev() {
        s ^= s << 13; s ^= s >> 17; s ^= s << 5;
        order.swap(i, s as usize % (i + 1));
    }
    for &p in &order[..START_ONES] { pat.toggle(p, true); }
    // Relax: move the tightest cluster into the largest void until the void is where the cluster was removed from.
    loop {
        let c = pat.extreme(true, true);
        pat.toggle(c, false);
        let v = pat.extreme(false, false);
        pat.toggle(v, true);
        if v == c { break; }
    }
    let mut rank = vec![0u16; CELLS];
    // Phase 1: remove the tightest clusters from the relaxed pattern, ranks START_ONES - 1 down to 0.
    let start = pat.on.clone();
    for r in (0..START_ONES).rev() {
        let c = pat.extreme(true, true);
        pat.toggle(c, false);
        rank[c] = r as u16;
    }
    // Phase 2: restore the relaxed pattern, then insert at the largest void, ranks START_ONES up to the last.
    for p in (0..CELLS).filter(|p| start[*p]) { pat.toggle(p, true); }
    for r in START_ONES..CELLS {
        let v = pat.extreme(false, false);
        pat.toggle(v, true);
        rank[v] = r as u16;
    }
    rank
}

/// The tile as 8-bit levels (rank / (N*N - 1) x 255), for an R8Unorm texture.
/// ponytail: 8 bits give 16 ranks per level, which the march jitter (one of 256 offsets per step) cannot tell apart; R16Unorm needs a device feature.
pub fn tile_u8(seed: u32) -> Vec<u8> {
    rank_tile(seed).iter().map(|r| ((*r as u32 * 255 + (CELLS as u32 - 1) / 2) / (CELLS as u32 - 1)) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean squared difference of each pixel from its 3x3 toroidal box mean, over the tile (low = smooth = energy at low frequency).
    fn low_pass_energy(v: &[f32]) -> f32 {
        let at = |x: usize, y: usize| v[(y % N) * N + x % N];
        let mut sum = 0.0;
        for y in 0..N { for x in 0..N {
            let m = (0..3).flat_map(|j| (0..3).map(move |i| (i, j))).map(|(i, j)| at(x + N + i - 1, y + N + j - 1)).sum::<f32>() / 9.0;
            sum += m * m;
        } }
        sum / CELLS as f32
    }

    #[test]
    fn ranks_are_a_permutation() {
        let mut r = rank_tile(1);
        r.sort_unstable();
        assert!(r.iter().enumerate().all(|(i, v)| *v as usize == i));
    }

    /// The tile is blue: a 3x3 blur leaves far less of it than it leaves of white noise (a shuffle of the same ranks).
    /// Budget: below half of white noise's, whose blur keeps about 1/9 of the variance, blue noise's about 1/50 (Ulichney 1993).
    #[test]
    fn blue_has_less_low_frequency_than_white() {
        let blue: Vec<f32> = rank_tile(1).iter().map(|r| *r as f32 / CELLS as f32 - 0.5).collect();
        let mut white = blue.clone();
        let mut s = 7u32;
        for i in (1..CELLS).rev() { s ^= s << 13; s ^= s >> 17; s ^= s << 5; white.swap(i, s as usize % (i + 1)); }
        let (b, w) = (low_pass_energy(&blue), low_pass_energy(&white));
        assert!(b < w * 0.5, "blue {b} white {w}");
    }

    #[test]
    fn same_seed_same_tile() { assert_eq!(tile_u8(3), tile_u8(3)); }
}
