//! Machine à états d'un moniteur : UNKNOWN, UP, SUSPECT, DOWN, PAUSED.
//!
//! Le premier échec met le moniteur en SUSPECT et programme les tentatives supplémentaires ;
//! la panne n'est confirmée qu'après `1 + max_retries` échecs consécutifs. Un résultat
//! inconnu (erreur interne, sonde sans permission) ne fait jamais avancer la séquence.

use pulsamet_monitoring::Status;

use crate::models::MonitorState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub state: MonitorState,
    pub failure_count: i32,
    pub max_retries: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Rien ne change.
    None,
    /// Premier échec ou échec intermédiaire : planifier la tentative `attempt`.
    ScheduleRetry {
        attempt: i32,
    },
    OpenIncident,
    CloseIncident,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub state: MonitorState,
    pub failure_count: i32,
    /// Premier échec d'une nouvelle séquence : l'heure du premier échec est à enregistrer.
    pub starts_sequence: bool,
    pub effect: Effect,
}

pub fn decide(snapshot: Snapshot, status: Status) -> Transition {
    match status {
        Status::Unknown => Transition {
            state: snapshot.state,
            failure_count: snapshot.failure_count,
            starts_sequence: false,
            effect: Effect::None,
        },
        Status::Up => Transition {
            state: MonitorState::Up,
            failure_count: 0,
            starts_sequence: false,
            effect: if snapshot.state == MonitorState::Down {
                Effect::CloseIncident
            } else {
                Effect::None
            },
        },
        Status::Down => failure(snapshot),
    }
}

fn failure(snapshot: Snapshot) -> Transition {
    let failure_count = snapshot.failure_count + 1;
    let starts_sequence = snapshot.failure_count == 0;

    if snapshot.state == MonitorState::Down {
        return Transition {
            state: MonitorState::Down,
            failure_count,
            starts_sequence: false,
            effect: Effect::None,
        };
    }

    if failure_count > i32::from(snapshot.max_retries) {
        Transition {
            state: MonitorState::Down,
            failure_count,
            starts_sequence,
            effect: Effect::OpenIncident,
        }
    } else {
        Transition {
            state: MonitorState::Suspect,
            failure_count,
            starts_sequence,
            effect: Effect::ScheduleRetry {
                attempt: failure_count + 1,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(max_retries: i16, outcomes: &[Status]) -> Vec<Transition> {
        let mut snapshot = Snapshot {
            state: MonitorState::Unknown,
            failure_count: 0,
            max_retries,
        };

        outcomes
            .iter()
            .map(|status| {
                let transition = decide(snapshot, *status);
                snapshot.state = transition.state;
                snapshot.failure_count = transition.failure_count;
                transition
            })
            .collect()
    }

    #[test]
    fn an_isolated_failure_followed_by_a_success_opens_no_incident() {
        let transitions = run(2, &[Status::Up, Status::Down, Status::Up]);

        assert_eq!(transitions[1].state, MonitorState::Suspect);
        assert_eq!(transitions[1].effect, Effect::ScheduleRetry { attempt: 2 });
        assert_eq!(transitions[2].state, MonitorState::Up);
        assert_eq!(transitions[2].effect, Effect::None);
    }

    #[test]
    fn three_failures_open_one_incident_and_a_success_closes_it() {
        let transitions = run(2, &[Status::Down, Status::Down, Status::Down, Status::Down, Status::Up]);

        let effects: Vec<Effect> = transitions.iter().map(|transition| transition.effect).collect();
        assert_eq!(
            effects,
            [
                Effect::ScheduleRetry { attempt: 2 },
                Effect::ScheduleRetry { attempt: 3 },
                Effect::OpenIncident,
                Effect::None,
                Effect::CloseIncident,
            ]
        );
        assert!(transitions[0].starts_sequence);
        assert!(!transitions[1].starts_sequence);
    }

    #[test]
    fn without_retries_the_first_failure_confirms_the_outage() {
        let transitions = run(0, &[Status::Down]);

        assert_eq!(transitions[0].state, MonitorState::Down);
        assert_eq!(transitions[0].effect, Effect::OpenIncident);
    }

    #[test]
    fn unknown_results_never_move_the_sequence() {
        let transitions = run(2, &[Status::Down, Status::Unknown, Status::Unknown]);

        assert_eq!(transitions[2].state, MonitorState::Suspect);
        assert_eq!(transitions[2].failure_count, 1);
        assert_eq!(transitions[2].effect, Effect::None);
    }
}
