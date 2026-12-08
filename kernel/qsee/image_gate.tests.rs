use super::ImageGate;

#[test]
fn unexposed_attempt_can_be_retried() {
    let gate = ImageGate::new();
    let attempt = gate.begin().unwrap();
    assert!(gate.begin().is_none());
    drop(attempt);
    assert!(gate.begin().is_some());
}

#[test]
fn exposure_blocks_only_its_own_resource_domain() {
    let first = ImageGate::new();
    let second = ImageGate::new();
    let attempt = first.begin().unwrap();
    attempt.expose();
    drop(attempt);
    assert!(first.begin().is_none());
    assert!(second.begin().is_some());
}
