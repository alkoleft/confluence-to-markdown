#[test]
fn export_state_inventory_preserves_source_metadata() {
    crate::metadata::assert_area_has_cases("export-state");
    for target in [
        "tests/parity/export_state_attachment_paths.rs",
        "tests/parity/export_state_lockfile.rs",
        "tests/parity/export_state_page_registry.rs",
        "tests/parity/export_state_template_placeholders.rs",
        "tests/parity/export_state_utilities.rs",
    ] {
        crate::metadata::assert_target_preserves_source_metadata(target);
    }
}
