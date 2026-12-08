#[path = "../src/qsee/mod.rs"]
mod qsee;

use qsee::FirmwareName;

#[test]
fn resolves_stock_segment_names_from_valid_application_name() {
    let source = FirmwareName::new(b"example-ta_1").unwrap();
    assert_eq!(source.metadata().to_bytes(), b"example-ta_1.mdt");
    assert_eq!(source.segment(0).unwrap().as_c_str().to_bytes(), b"example-ta_1.b00");
    assert_eq!(source.segment(98).unwrap().as_c_str().to_bytes(), b"example-ta_1.b98");
    assert!(source.segment(99).is_none());
}

#[test]
fn rejects_path_syntax_embedded_nul_and_excessive_length() {
    for name in [b"".as_slice(), b"../test", b"/test", b"a\\b", b"a\0b", b".", b".."] {
        assert!(FirmwareName::new(name).is_none());
    }
    assert!(FirmwareName::new(&[b'a'; 59]).is_some());
    assert!(FirmwareName::new(&[b'a'; 60]).is_none());
}
