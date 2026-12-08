use super::{Event, Stage};

pub(crate) fn advance(stage: Stage, event: Event) -> Option<Stage> {
    match (stage, event) {
        (Stage::Ready, Event::Prepare) => Some(Stage::Prepared),
        (Stage::Prepared, Event::Submit) => Some(Stage::Submitted),
        (Stage::Submitted, Event::Observe) => Some(Stage::Observed),
        (Stage::Observed, Event::Deliver) | (Stage::Prepared, Event::AbortBeforeSubmit) => {
            Some(Stage::Ready)
        }
        (Stage::Submitted | Stage::Observed, Event::Uncertain) => Some(Stage::Poisoned),
        _ => None,
    }
}
