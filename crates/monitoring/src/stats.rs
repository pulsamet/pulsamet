//! Calculs statistiques indépendants du stockage.

use serde::Serialize;

/// Percentile par la méthode du rang le plus proche : la plus petite observation telle qu'au
/// moins `q` des observations lui sont inférieures ou égales. `sorted` doit être trié.
pub fn percentile(sorted: &[u32], q: f64) -> Option<u32> {
    if sorted.is_empty() || !(0.0..=1.0).contains(&q) {
        return None;
    }

    let rank = (q * sorted.len() as f64).ceil().max(1.0) as usize;

    sorted.get(rank - 1).copied()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LatencySummary {
    pub count: usize,
    pub average_ms: f64,
    pub min_ms: u32,
    pub max_ms: u32,
    pub p50_ms: u32,
    pub p95_ms: u32,
    pub p99_ms: u32,
}

impl LatencySummary {
    /// `None` sans observation : jamais de latence inventée.
    pub fn from_sorted(sorted: &[u32]) -> Option<Self> {
        let (min, max) = (*sorted.first()?, *sorted.last()?);
        let total: u64 = sorted.iter().map(|latency| u64::from(*latency)).sum();

        Some(Self {
            count: sorted.len(),
            average_ms: total as f64 / sorted.len() as f64,
            min_ms: min,
            max_ms: max,
            p50_ms: percentile(sorted, 0.50)?,
            p95_ms: percentile(sorted, 0.95)?,
            p99_ms: percentile(sorted, 0.99)?,
        })
    }
}

/// Disponibilité en pourcentage, `None` quand aucun contrôle valide : jamais 100 % par défaut.
pub fn availability(up: u64, valid: u64) -> Option<f64> {
    (valid > 0).then(|| up as f64 * 100.0 / valid as f64)
}

/// Intervalle semi-ouvert `[start, end[` en millisecondes Unix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Interval {
    pub start: i64,
    pub end: i64,
}

impl Interval {
    pub fn new(start: i64, end: i64) -> Self {
        Self { start, end }
    }

    pub fn duration(self) -> i64 {
        (self.end - self.start).max(0)
    }

    pub fn intersect(self, other: Interval) -> Option<Interval> {
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);

        (start < end).then_some(Interval { start, end })
    }
}

/// Fusionne les intervalles qui se chevauchent ou se touchent, pour ne jamais compter deux fois.
pub fn union(intervals: &[Interval]) -> Vec<Interval> {
    let mut sorted: Vec<Interval> = intervals.iter().copied().filter(|i| i.start < i.end).collect();
    sorted.sort_by_key(|interval| interval.start);

    let mut merged: Vec<Interval> = Vec::with_capacity(sorted.len());
    for interval in sorted {
        match merged.last_mut() {
            Some(last) if interval.start <= last.end => last.end = last.end.max(interval.end),
            _ => merged.push(interval),
        }
    }

    merged
}

/// Durée totale de l'union des intervalles comprise dans `range`.
pub fn covered(intervals: &[Interval], range: Interval) -> i64 {
    union(intervals)
        .into_iter()
        .filter_map(|interval| interval.intersect(range))
        .map(Interval::duration)
        .sum()
}

/// Retire `holes` de `intervals` : la durée hors maintenance d'un incident, par exemple.
pub fn subtract(intervals: &[Interval], holes: &[Interval]) -> Vec<Interval> {
    let holes = union(holes);

    union(intervals)
        .into_iter()
        .flat_map(|interval| {
            let mut pieces = Vec::new();
            let mut cursor = interval.start;
            for hole in holes
                .iter()
                .filter(|hole| hole.end > interval.start && hole.start < interval.end)
            {
                if hole.start > cursor {
                    pieces.push(Interval::new(cursor, hole.start));
                }
                cursor = cursor.max(hole.end);
            }
            if cursor < interval.end {
                pieces.push(Interval::new(cursor, interval.end));
            }
            pieces
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_follow_the_nearest_rank_method() {
        let sorted: Vec<u32> = (1..=100).collect();

        assert_eq!(percentile(&sorted, 0.50), Some(50));
        assert_eq!(percentile(&sorted, 0.95), Some(95));
        assert_eq!(percentile(&sorted, 0.99), Some(99));
        assert_eq!(percentile(&[42], 0.95), Some(42));
        assert_eq!(percentile(&[], 0.95), None);
    }

    #[test]
    fn latency_summary_covers_one_series() {
        let summary = LatencySummary::from_sorted(&[100, 200, 300, 400]).unwrap();

        assert_eq!(summary.average_ms, 250.0);
        assert_eq!((summary.min_ms, summary.max_ms), (100, 400));
        assert_eq!((summary.p50_ms, summary.p95_ms), (200, 400));
        assert!(LatencySummary::from_sorted(&[]).is_none());
    }

    #[test]
    fn availability_needs_valid_checks() {
        assert_eq!(availability(0, 0), None);
        assert_eq!(availability(3, 4), Some(75.0));
    }

    #[test]
    fn overlapping_intervals_are_counted_once() {
        let incidents = [Interval::new(0, 10), Interval::new(5, 20), Interval::new(30, 40)];

        assert_eq!(covered(&incidents, Interval::new(0, 100)), 30);
        assert_eq!(covered(&incidents, Interval::new(15, 35)), 10);
    }

    #[test]
    fn holes_are_removed_from_intervals() {
        let remaining = subtract(
            &[Interval::new(0, 100)],
            &[Interval::new(20, 30), Interval::new(90, 120)],
        );

        assert_eq!(remaining, [Interval::new(0, 20), Interval::new(30, 90)]);
    }
}
