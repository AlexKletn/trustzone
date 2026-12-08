use super::Stage;

#[test]
fn answer_is_consumed_once_and_next_request_is_allowed() {
    let mut state = Stage::Idle;
    assert!(state.begin(10));
    assert!(!state.begin(0x2000));
    assert!(state.answer(-7));
    assert!(!state.answer(0));
    assert_eq!(state.consume(), Some(-7));
    assert_eq!(state.consume(), None);
    assert!(state.begin(0x2000));
}

#[test]
fn timeout_or_disconnect_rejects_late_answer_and_reuse() {
    let mut state = Stage::Idle;
    assert!(state.begin(10));
    state.abort();
    assert_eq!(state, Stage::Poisoned);
    assert!(!state.answer(0));
    assert!(!state.begin(10));
    assert_eq!(state.consume(), None);
}

#[test]
fn completed_answer_is_not_lost_to_timeout_race() {
    let mut state = Stage::Idle;
    assert!(state.begin(10));
    assert!(state.answer(3));
    state.abort();
    assert_eq!(state.consume(), Some(3));
}
