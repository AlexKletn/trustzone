#[allow(dead_code)]
#[path = "../kernel/shared/application_owner.rs"]
mod core;
#[allow(dead_code)]
#[path = "../kernel/shared/application_sessions.rs"]
mod sessions;

use core::{ApplicationId, ApplicationKind, OwnerKey, Stage};
use std::num::NonZeroU32;

#[test]
fn non_biometric_application_keeps_unfinished_call_fenced() {
    let key = OwnerKey::new();
    let mut sessions = sessions::Sessions::<1>::new(&key).unwrap();
    sessions
        .publish(
            ApplicationKind::named("example-service"),
            ApplicationId(NonZeroU32::new(7).unwrap()),
        )
        .unwrap();
    let context = sessions.open().unwrap();
    let binding = sessions.current_binding().unwrap();
    assert_eq!(binding.kind(), ApplicationKind::named("example-service"));
    let authorization = unsafe { sessions.authorize(&context, binding) }.unwrap();
    sessions.bind(&context, authorization).unwrap();
    let call = sessions.admit(&context).unwrap();
    sessions.fence().unwrap();
    assert!(sessions.revoke().is_err());
    assert_eq!(sessions.stage(), Stage::Closing);
    unsafe { sessions.finish(call) }.unwrap_or_else(|_| panic!("ошибка завершения вызова"));
    sessions.revoke().unwrap();
    sessions.release_uncertain().unwrap();
    assert_eq!(sessions.stage(), Stage::ReleaseUncertain);
    assert!(
        sessions
            .publish(
                ApplicationKind::named("example-service"),
                ApplicationId(NonZeroU32::new(8).unwrap())
            )
            .is_err()
    );
}
