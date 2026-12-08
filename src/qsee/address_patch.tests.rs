use super::AddressPatch;

#[test]
fn qsee_writes_only_the_selected_field_and_never_truncates_an_address() {
    let mut request = [0xa5; 8];
    let patch = AddressPatch::new(1, 0xcafe_1234).unwrap();
    assert!(AddressPatch::apply_all(&[patch], &mut request));
    assert_eq!(request, [0xa5, 0x34, 0x12, 0xfe, 0xca, 0xa5, 0xa5, 0xa5]);
    assert!(AddressPatch::new(0, 0x1_0000_0000).is_none());
    assert!(AddressPatch::new(0, 0).is_none());
}

#[test]
fn invalid_field_ranges_leave_the_request_unchanged() {
    let mut request = [0xa5; 8];
    for invalid_offset in [3, 5, usize::MAX] {
        let patches = [
            AddressPatch::new(0, 1).unwrap(),
            AddressPatch::new(invalid_offset, 1).unwrap(),
        ];
        assert!(!AddressPatch::apply_all(&patches, &mut request));
    }
    assert_eq!(request, [0xa5; 8]);
}
