#[path = "../src/contract/mod.rs"]
mod contract;
#[path = "../src/qsee/mod.rs"]
mod qsee;

use contract::{ApplicationBinding, ApplicationCatalog, ApplicationCatalogError, ApplicationId};
use qsee::{ApplicationTarget, FirmwareName, ResidentName};

#[test]
fn logical_id_resolves_to_a_validated_qsee_firmware_target() {
    let id = ApplicationId::new([3; 16]).unwrap();
    let bindings = [ApplicationBinding {
        id,
        target: ApplicationTarget::Firmware {
            name: ResidentName::new(b"test.service").unwrap(),
            image: FirmwareName::new(b"test-image").unwrap(),
            image_limit: 4096.try_into().unwrap(),
        },
    }];
    let catalog = ApplicationCatalog::new(&bindings).unwrap();
    let ApplicationTarget::Firmware { name, image, image_limit } = catalog.resolve(id).unwrap() else {
        panic!("expected a firmware target");
    };
    assert_eq!(name.as_c_str(), c"test.service");
    assert_eq!(image.metadata(), c"test-image.mdt");
    assert_eq!(image_limit.get(), 4096);
    assert!(ResidentName::new(b"test\0other").is_none());
    assert!(ResidentName::new(b"../test").is_none());
}

#[test]
fn selected_configuration_resolves_the_same_id_to_its_own_target() {
    let id = ApplicationId::new([1; 16]).unwrap();
    let other = ApplicationId::new([2; 16]).unwrap();
    let named = [ApplicationBinding { id, target: "resident-app" }];
    let numeric = [ApplicationBinding { id, target: 42u32 }];
    let named = ApplicationCatalog::new(&named).unwrap();
    let numeric = ApplicationCatalog::new(&numeric).unwrap();
    assert_eq!(named.resolve(id), Ok(&"resident-app"));
    assert_eq!(numeric.resolve(id), Ok(&42));
    assert_eq!(named.resolve(other), Err(ApplicationCatalogError::UnknownId));
}

#[test]
fn nil_and_ambiguous_ids_are_rejected() {
    assert_eq!(ApplicationId::new([0; 16]), Err(ApplicationCatalogError::NilId));
    let id = ApplicationId::new([1; 16]).unwrap();
    let bindings = [
        ApplicationBinding { id, target: "first" },
        ApplicationBinding { id, target: "second" },
    ];
    assert_eq!(ApplicationCatalog::new(&bindings).unwrap_err(), ApplicationCatalogError::DuplicateId);
}
