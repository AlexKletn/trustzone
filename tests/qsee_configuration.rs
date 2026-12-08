#![allow(dead_code, unused_imports)]

#[path = "../src/qsee/configuration/mod.rs"]
mod configuration;
#[path = "../src/contract/mod.rs"]
mod contract;
#[path = "../src/qsee/mod.rs"]
mod qsee;

use configuration::{CallerAccess, ConfigurationError, QseeConfiguration};
use contract::{ApplicationCatalogError, ApplicationId};
use qsee::ApplicationTarget;

const UUID: &str = "01234567-89ab-cdef-fedc-ba9876543210";
const PROFILE: &str = "trustzone-qsee-v1";
const UUID_BYTES: [u8; 16] = [
    0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10,
];

#[test]
fn profile_resolves_uuid_bytes_to_a_validated_firmware_target() {
    let input = format!("{PROFILE}\n# package profile\n{UUID} firmware svc trusted_image 16384\n");
    let config = QseeConfiguration::parse(input.as_bytes()).unwrap();
    let id = ApplicationId::new(UUID_BYTES).unwrap();
    let target = config.authorize(id, CallerAccess::for_test(true)).unwrap();
    let ApplicationTarget::Firmware {
        name,
        image,
        image_limit,
    } = target
    else {
        panic!("expected a firmware target");
    };
    assert_eq!(name.as_c_str(), c"svc");
    assert_eq!(image.metadata(), c"trusted_image.mdt");
    assert_eq!(image_limit.get(), 16384);
}

#[test]
fn denied_callers_cannot_distinguish_known_and_unknown_uuids() {
    let input = format!("{PROFILE}\n{UUID} resident svc\n");
    let config = QseeConfiguration::parse(input.as_bytes()).unwrap();
    for bytes in [UUID_BYTES, [1; 16]] {
        let id = ApplicationId::new(bytes).unwrap();
        assert!(matches!(
            config.authorize(id, CallerAccess::for_test(false)),
            Err(ConfigurationError::AccessDenied),
        ));
    }
    let unknown = ApplicationId::new([1; 16]).unwrap();
    assert!(matches!(
        config.authorize(unknown, CallerAccess::for_test(true)),
        Err(ConfigurationError::Catalog(
            ApplicationCatalogError::UnknownId
        )),
    ));
}

#[test]
fn duplicate_or_unsafe_targets_reject_the_whole_profile() {
    let duplicate = format!("{PROFILE}\n{UUID} resident one\n{UUID} resident two\n");
    assert!(matches!(
        QseeConfiguration::parse(duplicate.as_bytes()),
        Err(ConfigurationError::Catalog(
            ApplicationCatalogError::DuplicateId
        )),
    ));
    for target in [
        "firmware svc ../../image 42",
        "firmware svc image 0",
        "resident svc extra",
    ] {
        let input = format!("{PROFILE}\n{UUID} {target}\n");
        assert!(matches!(
            QseeConfiguration::parse(input.as_bytes()),
            Err(ConfigurationError::InvalidEntry),
        ));
    }
}
