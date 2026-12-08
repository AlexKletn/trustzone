use super::ApplicationKind;

#[test]
fn names_distinguish_applications_without_device_specific_variants() {
    let first = ApplicationKind::named("first-ta");
    assert_eq!(first, ApplicationKind::named("first-ta"));
    assert_ne!(first, ApplicationKind::named("second-ta"));
}

#[test]
fn dynamic_name_is_owned_and_compares_by_exact_bytes() {
    let mut source = *b"ta-7";
    let name = ApplicationKind::from_bytes(&source).unwrap();
    source.fill(b'x');
    assert_eq!(name.as_bytes(), b"ta-7");
    assert_eq!(name, ApplicationKind::named("ta-7"));
    assert_ne!(name, ApplicationKind::from_bytes(b"ta-70").unwrap());
}

#[test]
fn invalid_or_oversized_names_are_rejected_without_allocation() {
    assert!(ApplicationKind::from_bytes(b"").is_err());
    assert!(ApplicationKind::from_bytes(b"a\0b").is_err());
    assert!(ApplicationKind::from_bytes(&[b'a'; 64]).is_err());
    assert!(ApplicationKind::from_bytes(&[b'a'; 63]).is_ok());
    assert_eq!(ApplicationKind::from_bytes(&[0xff]).unwrap().as_bytes(), &[0xff]);
}
