use super::ArenaGate;

#[test]
fn claim_is_permanent_and_independent_for_each_owner() {
    let first = ArenaGate::new();
    let second = ArenaGate::new();
    assert!(first.claim());
    assert!(!first.claim());
    assert!(second.claim());
}

#[test]
fn concurrent_claims_have_exactly_one_winner() {
    let gate = ArenaGate::new();
    let winners = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..16).map(|_| scope.spawn(|| gate.claim())).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).filter(|won| *won).count()
    });
    assert_eq!(winners, 1);
}
