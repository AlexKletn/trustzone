// SPDX-License-Identifier: GPL-2.0
//! The stages of completing a single call of a trusted application.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Prepared,
    Submitted,
    TransportSucceeded,
    CpuSynchronized,
    Completed,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Transition {
    Submit,
    TransportSucceeded,
    CpuSynchronized,
    Complete,
    Uncertain,
}

pub(crate) fn may_advance(stage: Stage, transition: Transition) -> bool {
    matches!(
        (stage, transition),
        (Stage::Prepared, Transition::Submit)
            | (Stage::Submitted, Transition::TransportSucceeded)
            | (Stage::TransportSucceeded, Transition::CpuSynchronized)
            | (Stage::CpuSynchronized, Transition::Complete)
            | (
                Stage::Submitted | Stage::TransportSucceeded,
                Transition::Uncertain
            )
    )
}

pub(crate) fn advance(stage: Stage, transition: Transition) -> Option<Stage> {
    if !may_advance(stage, transition) {
        return None;
    }
    Some(match transition {
        Transition::Submit => Stage::Submitted,
        Transition::TransportSucceeded => Stage::TransportSucceeded,
        Transition::CpuSynchronized => Stage::CpuSynchronized,
        Transition::Complete => Stage::Completed,
        Transition::Uncertain => Stage::Unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_requires_transport_and_cpu_sync_in_order() {
        assert_eq!(advance(Stage::Prepared, Transition::Complete), None);
        assert_eq!(advance(Stage::Submitted, Transition::Complete), None);
        assert_eq!(
            advance(Stage::TransportSucceeded, Transition::Complete),
            None
        );
        let mut stage = Stage::Prepared;
        for transition in [
            Transition::Submit,
            Transition::TransportSucceeded,
            Transition::CpuSynchronized,
            Transition::Complete,
        ] {
            stage = advance(stage, transition).unwrap();
        }
        assert_eq!(stage, Stage::Completed);
        assert_eq!(advance(Stage::Unknown, Transition::CpuSynchronized), None);
        assert_eq!(advance(Stage::Completed, Transition::Submit), None);
    }

    #[test]
    fn failure_cannot_be_mistaken_for_completed_request() {
        for stage in [Stage::Submitted, Stage::TransportSucceeded] {
            assert_eq!(advance(stage, Transition::Uncertain), Some(Stage::Unknown));
        }
        assert_eq!(advance(Stage::Prepared, Transition::Uncertain), None);
        assert_eq!(advance(Stage::Unknown, Transition::Complete), None);
    }
}
