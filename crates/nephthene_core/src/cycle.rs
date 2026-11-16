//! Cloud cover through the day and the year (config `map.cover_cycle`): one multiplier on the weather map's coverage, read from a
//! table by time of year and hour of day. Pure. The plugin keeps it as `Weather.cover_scale` for the clouds and the weather at the
//! camera; `air::Field` reads it for each hour it steps over.
use crate::config::CoverCycle;

// ponytail: a 365-day year, the same as `declination`; a leap day would move a row's middle by a quarter of a day.
const YEAR_DAYS: f32 = 365.0;

impl CoverCycle {
    /// Why the table cannot be read, if it cannot. An empty table is fine (it leaves the map as it is).
    pub fn check(&self) -> Result<(), String> {
        if self.table.is_empty() { return Ok(()); }
        if self.hours.is_empty() { return Err("a table needs `hours`".into()); }
        if !self.hours.iter().all(|h| (0.0..24.0).contains(h)) || !self.hours.windows(2).all(|w| w[0] < w[1]) {
            return Err(format!("hours {:?} must ascend within 0..24", self.hours));
        }
        for (i, row) in self.table.iter().enumerate() {
            if row.len() != self.hours.len() { return Err(format!("row {i} has {} values for {} hours", row.len(), self.hours.len())); }
            if !row.iter().all(|v| v.is_finite() && *v >= 0.0) { return Err(format!("row {i} {row:?}: cover is a number, 0 or above")); }
        }
        if !(self.reference.is_finite() && self.reference > 0.0) { return Err(format!("reference {} must be above 0", self.reference)); }
        Ok(())
    }
}

/// A row's value at `hour`: linear between the hours it is given at, round midnight.
fn at_hour(hours: &[f32], row: &[f32], hour: f32) -> f32 {
    let (n, h) = (hours.len(), hour.rem_euclid(24.0));
    let after = hours.partition_point(|x| *x <= h);
    let (a, b) = ((after + n - 1) % n, after % n);
    let span = (hours[b] - hours[a]).rem_euclid(24.0);
    // One hour only: the row is that value all day.
    if span <= 0.0 { return row[a]; }
    row[a] + (row[b] - row[a]) * (h - hours[a]).rem_euclid(24.0) / span
}

/// The multiplier on the map's coverage at `hour` of `day_of_year` (1 = the year's first day, as for the sun). 1 when the cycle is
/// off, its table is empty, or the table cannot be read (`CoverCycle::check`; the plugin refuses such a config at start).
pub fn cover_scale(c: &CoverCycle, day_of_year: f32, hour: f32) -> f32 {
    if !c.enabled || c.table.is_empty() || c.check().is_err() { return 1.0; }
    let n = c.table.len();
    // Row i covers the i-th of n equal parts of the year and stands at the middle of it.
    let y = ((day_of_year - 1.0) / YEAR_DAYS).rem_euclid(1.0) * n as f32 - 0.5;
    let row = |i: f32| at_hour(&c.hours, &c.table[(i as i64).rem_euclid(n as i64) as usize], hour);
    let (lo, hi) = (row(y.floor()), row(y.floor() + 1.0));
    (lo + (hi - lo) * (y - y.floor())) / c.reference
}

/// The map's coverage `cov` under the multiplier `scale`: clamped to 1 (a deck cannot be more than closed).
pub fn scaled(cov: f32, scale: f32) -> f32 { (cov * scale).min(1.0) }

#[cfg(test)]
mod tests {
    use super::*;

    /// Middle of part `i` of `n` equal parts of the year, as a day of the year.
    fn mid(i: usize, n: usize) -> f32 { 1.0 + (i as f32 + 0.5) * YEAR_DAYS / n as f32 }

    /// Four seasons by three hours; every value differs, so a wrong cell shows.
    fn seasons() -> CoverCycle {
        CoverCycle { enabled: true, hours: vec![6.0, 12.0, 18.0], reference: 0.2,
            table: vec![vec![0.30, 0.32, 0.34], vec![0.05, 0.10, 0.20], vec![0.10, 0.40, 0.60], vec![0.20, 0.22, 0.24]] }
    }

    #[test]
    fn off_or_empty_leaves_the_map_as_it_is() {
        let days = [1.0f32, 100.0, 200.0, 365.0];
        let hours = [0.0f32, 5.5, 12.0, 23.9];
        let all = |c: &CoverCycle| days.iter().all(|d| hours.iter().all(|h| cover_scale(c, *d, *h) == 1.0));
        assert!(all(&CoverCycle::default()), "the default cycle is not the identity");
        assert!(all(&CoverCycle { enabled: false, ..seasons() }), "a table that is switched off still scales");
        assert!(all(&CoverCycle { enabled: true, ..CoverCycle::default() }), "switched on without a table still scales");
        // The identity is exact, so a host that never configures it renders the same numbers: any cover 0..1 comes back bit for bit.
        for cov in [0.0f32, 0.11, 0.3, 0.999, 1.0] { assert_eq!(scaled(cov, cover_scale(&CoverCycle::default(), 200.0, 15.0)), cov); }
    }

    #[test]
    fn a_table_cell_comes_back_at_its_own_time() {
        let c = seasons();
        for (i, row) in c.table.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                let got = cover_scale(&c, mid(i, 4), c.hours[j]) * c.reference;
                assert!((got - v).abs() < 1e-5, "part {i} hour {}: table {v}, read {got}", c.hours[j]);
            }
        }
        // The reference place gets the table's cover; a place with twice its map coverage gets twice that.
        let k = cover_scale(&c, mid(2, 4), 12.0);
        assert!((scaled(0.2, k) - 0.4).abs() < 1e-5 && (scaled(0.4, k) - 0.8).abs() < 1e-5);
        // Past a closed deck there is nothing to add.
        assert_eq!(scaled(0.9, k), 1.0);
    }

    #[test]
    fn cover_moves_with_the_clock_and_the_calendar() {
        let c = seasons();
        // Through the day: part 2 rises from 6 h to 18 h, and falls back through the night to the next 6 h.
        let day: Vec<f32> = (0..=48).map(|i| cover_scale(&c, mid(2, 4), 6.0 + i as f32 * 0.25)).collect();
        assert!(day.windows(2).all(|w| w[1] > w[0]), "not rising 6 h to 18 h: {day:?}");
        let night: Vec<f32> = (0..=48).map(|i| cover_scale(&c, mid(2, 4), 18.0 + i as f32 * 0.25)).collect();
        assert!(night.windows(2).all(|w| w[1] < w[0]), "not falling 18 h to 6 h across midnight: {night:?}");
        // Through the year at 18 h: part 1 (0.20) to part 2 (0.60) rises day by day; part 2 is cloudier than part 1 at every hour.
        let spring: Vec<f32> = (0..=20).map(|i| cover_scale(&c, mid(1, 4) + i as f32 * (mid(2, 4) - mid(1, 4)) / 20.0, 18.0)).collect();
        assert!(spring.windows(2).all(|w| w[1] > w[0]), "not rising from part 1 to part 2: {spring:?}");
        assert!((0..96).all(|i| cover_scale(&c, mid(2, 4), i as f32 * 0.25) > cover_scale(&c, mid(1, 4), i as f32 * 0.25)));
        // Round the year's end: on day 1, between the last part's middle and the first's, the value lies between the two rows'
        // (0.24 and 0.34 at 18 h).
        let turn = cover_scale(&c, 1.0, 18.0) * c.reference;
        assert!(turn > 0.24 && turn < 0.34, "new year at 18 h reads {turn}");
        // A day later and a year later are the same time.
        assert_eq!(cover_scale(&c, 100.0, 24.0), cover_scale(&c, 100.0, 0.0));
        assert_eq!(cover_scale(&c, 100.0, 30.0), cover_scale(&c, 100.0, 6.0));
        assert_eq!(cover_scale(&c, 1.0 + YEAR_DAYS, 9.0), cover_scale(&c, 1.0, 9.0));
    }

    #[test]
    fn one_row_or_one_hour_is_a_table_too() {
        // One row: the same day all year. One hour: the same value all day.
        let daily = CoverCycle { enabled: true, hours: vec![9.0, 15.0], table: vec![vec![0.5, 2.0]], reference: 1.0 };
        assert!([1.0f32, 91.0, 250.0].iter().all(|d| cover_scale(&daily, *d, 15.0) == 2.0 && cover_scale(&daily, *d, 9.0) == 0.5));
        let yearly = CoverCycle { enabled: true, hours: vec![12.0], table: vec![vec![0.5], vec![2.0]], reference: 1.0 };
        // 1e-5: f32 rounding of the day's place in the year.
        assert!([0.0f32, 7.0, 12.0, 23.0].iter().all(|h| (cover_scale(&yearly, mid(1, 2), *h) - 2.0).abs() < 1e-5));
    }

    #[test]
    fn a_table_that_cannot_be_read_is_refused_and_scales_nothing() {
        let good = seasons();
        assert_eq!(good.check(), Ok(()));
        assert_eq!(CoverCycle::default().check(), Ok(()));
        let bad = [
            CoverCycle { hours: vec![6.0, 12.0], ..seasons() },                 // rows longer than the hours
            CoverCycle { hours: vec![12.0, 6.0, 18.0], ..seasons() },           // hours out of order
            CoverCycle { hours: vec![6.0, 12.0, 24.0], ..seasons() },           // 24 h is 0 h
            CoverCycle { hours: Vec::new(), ..seasons() },
            CoverCycle { reference: 0.0, ..seasons() },
            CoverCycle { table: vec![vec![0.1, f32::NAN, 0.2]], ..seasons() },
            CoverCycle { table: vec![vec![0.1, -0.1, 0.2]], ..seasons() },
        ];
        for b in &bad {
            assert!(b.check().is_err(), "accepted {b:?}");
            assert_eq!(cover_scale(b, 100.0, 12.0), 1.0, "scaled by a table it cannot read: {b:?}");
        }
    }
}
