#[test]
fn utilities_inventory_preserves_source_metadata() {
    crate::metadata::assert_area_has_cases("utilities");
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/utilities_logging.rs");
}
