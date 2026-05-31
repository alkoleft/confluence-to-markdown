use confluence_to_markdown::export_state::page_registry::PageTitleRegistry;

#[test]
fn page_registry_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_state_page_registry.rs",
    );
}

#[test]
fn unique_title_is_not_ambiguous() {
    let mut registry = PageTitleRegistry::new();

    registry.register(1, "Shared Title");

    assert!(!registry.is_ambiguous("Shared Title"));
}

#[test]
fn two_pages_with_same_title_are_ambiguous() {
    let mut registry = PageTitleRegistry::new();

    registry.register(1, "Shared Title");
    registry.register(2, "Shared Title");

    assert!(registry.is_ambiguous("Shared Title"));
}

#[test]
fn unknown_title_is_not_ambiguous() {
    let registry = PageTitleRegistry::new();

    assert!(!registry.is_ambiguous("Never Seen"));
}

#[test]
fn re_registering_same_id_does_not_inflate_count() {
    let mut registry = PageTitleRegistry::new();

    registry.register(1, "Shared Title");
    registry.register(1, "Shared Title");
    registry.register(1, "Shared Title");

    assert!(!registry.is_ambiguous("Shared Title"));
    assert_eq!(registry.title_count("Shared Title"), 1);
}

#[test]
fn renaming_page_updates_counts() {
    let mut registry = PageTitleRegistry::new();

    registry.register(1, "Old Title");
    registry.register(2, "Old Title");
    assert!(registry.is_ambiguous("Old Title"));

    registry.register(1, "New Title");

    assert!(!registry.is_ambiguous("Old Title"));
    assert_eq!(registry.title_count("Old Title"), 1);
    assert_eq!(registry.title_count("New Title"), 1);
}

#[test]
fn reset_clears_state() {
    let mut registry = PageTitleRegistry::new();

    registry.register(1, "X");
    registry.register(2, "X");
    registry.reset();

    assert!(!registry.is_ambiguous("X"));
    assert_eq!(registry.title_count("X"), 0);
}

#[test]
fn blank_inputs_are_ignored() {
    let mut registry = PageTitleRegistry::new();

    registry.register(0, "X");
    registry.register(1, "");

    assert_eq!(registry.title_count("X"), 0);
    assert_eq!(registry.title_count(""), 0);
}
