//! Estimation des visites potentiellement perdues pendant un incident.
//!
//! Chaque tranche de l'incident est comparée aux mêmes créneaux des semaines précédentes. La
//! médiane des visites de référence, proratisée sur la part de la tranche couverte par l'incident,
//! donne le trafic attendu. Ce n'est qu'une estimation : une corrélation n'est pas une causalité.

use serde::Serialize;

pub const MIN_COMPARABLES: usize = 3;

/// Une tranche touchée par l'incident.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    /// Début de la tranche en millisecondes Unix.
    pub start_ms: i64,
    /// Part de la tranche couverte par l'incident, entre 0 et 1.
    pub fraction: f64,
    /// Visites observées pendant la partie couverte.
    pub observed: u64,
    /// Visites des tranches de référence retenues (hors incidents, maintenances et collecte non fiable).
    pub references: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Estimate {
    Available {
        expected: f64,
        observed: u64,
        lost: f64,
        /// Pertes avec les références les plus basses et les plus hautes de chaque tranche.
        lost_low: f64,
        lost_high: f64,
        slots: usize,
        /// Plus petit nombre de comparables valides parmi les tranches.
        comparables: usize,
    },
    Unavailable {
        reason: String,
    },
}

pub fn estimate(slots: &[Slot]) -> Estimate {
    if slots.is_empty() {
        return unavailable("Aucune tranche à comparer.");
    }

    let comparables = slots.iter().map(|slot| slot.references.len()).min().unwrap_or(0);
    if comparables < MIN_COMPARABLES {
        return unavailable("Historique insuffisant : moins de trois créneaux comparables.");
    }

    let mut expected = 0.0;
    let mut low = 0.0;
    let mut high = 0.0;
    for slot in slots {
        let mut references = slot.references.clone();
        references.sort_unstable();
        let fraction = slot.fraction.clamp(0.0, 1.0);
        expected += median(&references) * fraction;
        low += references[0] as f64 * fraction;
        high += references[references.len() - 1] as f64 * fraction;
    }

    let observed: u64 = slots.iter().map(|slot| slot.observed).sum();
    let lost = |expected: f64| (expected - observed as f64).max(0.0);

    Estimate::Available {
        expected,
        observed,
        lost: lost(expected),
        lost_low: lost(low),
        lost_high: lost(high),
        slots: slots.len(),
        comparables,
    }
}

fn median(sorted: &[u64]) -> f64 {
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[middle - 1] + sorted[middle]) as f64 / 2.0
    } else {
        sorted[middle] as f64
    }
}

fn unavailable(reason: &str) -> Estimate {
    Estimate::Unavailable {
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(fraction: f64, observed: u64, references: &[u64]) -> Slot {
        Slot {
            start_ms: 0,
            fraction,
            observed,
            references: references.to_vec(),
        }
    }

    #[test]
    fn lost_visits_use_the_prorated_median() {
        let estimate = estimate(&[slot(1.0, 2, &[10, 12, 30, 8]), slot(0.5, 0, &[20, 20, 40])]);

        assert_eq!(
            estimate,
            Estimate::Available {
                expected: 21.0,
                observed: 2,
                lost: 19.0,
                lost_low: 16.0,
                lost_high: 48.0,
                slots: 2,
                comparables: 3,
            }
        );
    }

    #[test]
    fn more_observed_than_expected_loses_nothing() {
        let Estimate::Available { lost, .. } = estimate(&[slot(1.0, 50, &[10, 10, 10])]) else {
            panic!("estimate expected");
        };

        assert_eq!(lost, 0.0);
    }

    #[test]
    fn fewer_than_three_comparables_is_unavailable() {
        assert!(matches!(
            estimate(&[slot(1.0, 0, &[10, 10, 10]), slot(1.0, 0, &[10, 10])]),
            Estimate::Unavailable { .. }
        ));
    }
}
