#[test]
fn conversion_inventory_preserves_source_metadata() {
    crate::metadata::assert_area_has_cases("conversion");
    for target in [
        "tests/parity/conversion_alerts.rs",
        "tests/parity/conversion_confluence.rs",
        "tests/parity/conversion_drawio.rs",
        "tests/parity/conversion_emoticons.rs",
        "tests/parity/conversion_include_macros.rs",
        "tests/parity/conversion_nbsp.rs",
        "tests/parity/conversion_plantuml.rs",
        "tests/parity/conversion_tables.rs",
    ] {
        crate::metadata::assert_target_preserves_source_metadata(target);
    }
}
