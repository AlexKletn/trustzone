#[path = "scm_lease/mod.rs"]
mod scm_lease;

use scm_lease::Gate;
use std::sync::{Arc, Barrier, atomic::{AtomicUsize, Ordering}};

#[test]
fn close_waits_for_admitted_lease_and_rejects_new_ones() {
    let gate = Gate::new();
    let lease = gate.acquire().unwrap();
    gate.close();
    assert!(gate.acquire().is_none());
    assert!(!gate.drained());
    drop(lease);
    assert!(gate.drained());
}

#[test]
fn retained_lease_keeps_unbind_fenced() {
    let gate = Gate::new();
    let lease = gate.acquire().unwrap();
    gate.close();
    core::mem::forget(lease);
    assert!(!gate.drained());
}

#[test]
fn waiting_unbind_completes_only_after_last_lease_is_returned() {
    let gate = Arc::new(Gate::new());
    let lease = gate.acquire().unwrap();
    gate.close();
    let (waiting, entered) = std::sync::mpsc::channel();
    let (completed, finished) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let gate = gate.clone();
        scope.spawn(move || {
            waiting.send(()).unwrap();
            gate.wait();
            completed.send(()).unwrap();
        });
        entered.recv().unwrap();
        assert!(finished.try_recv().is_err());
        drop(lease);
        finished.recv().unwrap();
    });
}

#[test]
fn close_races_with_concurrent_admission_without_unaccounted_leases() {
    let gate = Arc::new(Gate::new());
    let start = Arc::new(Barrier::new(17));
    let finish = Arc::new(Barrier::new(17));
    let release = Arc::new(Barrier::new(17));
    let accepted = Arc::new(AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..16 {
            let (gate, start, finish, release, accepted) = (gate.clone(), start.clone(), finish.clone(), release.clone(), accepted.clone());
            scope.spawn(move || {
                start.wait();
                let lease = gate.acquire();
                if lease.is_some() { accepted.fetch_add(1, Ordering::SeqCst); }
                finish.wait();
                release.wait();
                drop(lease);
            });
        }
        start.wait();
        gate.close();
        finish.wait();
        assert_eq!(gate.active(), accepted.load(Ordering::SeqCst));
        assert_eq!(gate.drained(), accepted.load(Ordering::SeqCst) == 0);
        release.wait();
    });
    assert!(gate.acquire().is_none());
    assert!(gate.drained());
}
