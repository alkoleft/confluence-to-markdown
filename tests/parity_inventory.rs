use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::Value;

const INVENTORY_JSON: &str = include_str!("parity/upstream_cases.json");

const EXPECTED_TEST_FILES: &[&str] = &[
    "tests/integration/test_cli_integration.py",
    "tests/unit/test_alert_conversion.py",
    "tests/unit/test_api_clients.py",
    "tests/unit/test_confluence.py",
    "tests/unit/test_emoticon_conversion.py",
    "tests/unit/test_include_macro_conversion.py",
    "tests/unit/test_main.py",
    "tests/unit/test_nbsp_fix.py",
    "tests/unit/test_plantuml_code_block_detection.py",
    "tests/unit/test_plantuml_conversion.py",
    "tests/unit/test_template_placeholders.py",
    "tests/unit/utils/test_app_data_store_env.py",
    "tests/unit/utils/test_drawio_converter.py",
    "tests/unit/utils/test_export.py",
    "tests/unit/utils/test_lockfile.py",
    "tests/unit/utils/test_measure_time.py",
    "tests/unit/utils/test_page_registry.py",
    "tests/unit/utils/test_rich_console.py",
    "tests/unit/utils/test_table_converter.py",
    "tests/unit/utils/test_type_converter.py",
];

const COMPLETED_SOURCE_FILES: &[&str] = &[
    "tests/integration/test_cli_integration.py",
    "tests/unit/test_alert_conversion.py",
    "tests/unit/test_api_clients.py",
    "tests/unit/test_emoticon_conversion.py",
    "tests/unit/test_include_macro_conversion.py",
    "tests/unit/test_main.py",
    "tests/unit/test_nbsp_fix.py",
    "tests/unit/test_plantuml_code_block_detection.py",
    "tests/unit/test_plantuml_conversion.py",
    "tests/unit/test_template_placeholders.py",
    "tests/unit/utils/test_app_data_store_env.py",
    "tests/unit/utils/test_drawio_converter.py",
    "tests/unit/utils/test_export.py",
    "tests/unit/utils/test_lockfile.py",
    "tests/unit/utils/test_measure_time.py",
    "tests/unit/utils/test_table_converter.py",
    "tests/unit/utils/test_rich_console.py",
    "tests/unit/utils/test_type_converter.py",
];

#[derive(Debug, Deserialize)]
struct Inventory {
    upstream: Upstream,
    mapping_kinds: Vec<String>,
    files: Vec<SourceFile>,
}

#[derive(Debug, Deserialize)]
struct Upstream {
    repository: String,
    commit: String,
    retrieval_command: String,
}

#[derive(Debug, Deserialize)]
struct SourceFile {
    path: String,
    area: String,
    cases: Vec<SourceCase>,
}

#[derive(Debug, Deserialize)]
struct SourceCase {
    name: String,
    mapping: Mapping,
}

#[derive(Debug, Deserialize)]
struct Mapping {
    kind: String,
    status: String,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    blocker_report: Option<Value>,
}

fn inventory() -> Inventory {
    serde_json::from_str(INVENTORY_JSON).expect("parity inventory must be valid JSON")
}

#[test]
fn inventory_records_pinned_upstream_snapshot() {
    let inventory = inventory();

    assert_eq!(
        inventory.upstream.repository,
        "Spenhouet/confluence-markdown-exporter"
    );
    assert_eq!(
        inventory.upstream.commit,
        "eb7257c261b317d8cb644884dd346a03f62732cc"
    );
    assert!(
        inventory
            .upstream
            .retrieval_command
            .contains("eb7257c261b317d8cb644884dd346a03f62732cc"),
        "retrieval command must include the pinned commit"
    );
}

#[test]
fn inventory_lists_every_upstream_test_file() {
    let inventory = inventory();
    let actual_files = inventory
        .files
        .iter()
        .map(|source_file| source_file.path.as_str())
        .collect::<BTreeSet<_>>();
    let expected_files = EXPECTED_TEST_FILES.iter().copied().collect::<BTreeSet<_>>();

    assert_eq!(actual_files, expected_files);
    for source_file in inventory.files {
        assert!(
            !source_file.area.trim().is_empty(),
            "{} must declare a parity area",
            source_file.path
        );
        assert!(
            !source_file.cases.is_empty(),
            "{} must list at least one upstream test case",
            source_file.path
        );
    }
}

#[test]
fn completed_source_files_have_no_planned_mappings() {
    let completed_files = COMPLETED_SOURCE_FILES
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();

    for source_file in inventory().files {
        if !completed_files.contains(source_file.path.as_str()) {
            continue;
        }
        for source_case in source_file.cases {
            assert_ne!(
                source_case.mapping.status, "planned",
                "{}::{} is in a completed source file but remains planned",
                source_file.path, source_case.name
            );
        }
    }
}

#[test]
fn every_upstream_test_case_has_a_valid_mapping() {
    let inventory = inventory();
    let allowed_kinds = inventory
        .mapping_kinds
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        allowed_kinds,
        BTreeSet::from([
            "blocker",
            "equivalent-observable-contract",
            "rust-parity-test",
            "shared-fixture",
        ])
    );

    for source_file in inventory.files {
        for source_case in source_file.cases {
            let case_id = format!("{}::{}", source_file.path, source_case.name);
            assert!(
                !source_case.name.trim().is_empty(),
                "{} has an empty upstream test name",
                source_file.path
            );
            assert!(
                allowed_kinds.contains(source_case.mapping.kind.as_str()),
                "{case_id} uses unsupported mapping kind {:?}",
                source_case.mapping.kind
            );
            assert!(
                !source_case.mapping.status.trim().is_empty(),
                "{case_id} must declare mapping status"
            );

            match source_case.mapping.kind.as_str() {
                "blocker" => assert_complete_blocker(&case_id, &source_case.mapping),
                "equivalent-observable-contract" => {
                    assert_non_empty(&case_id, "target", source_case.mapping.target.as_deref());
                    assert_non_empty(&case_id, "notes", source_case.mapping.notes.as_deref());
                }
                "rust-parity-test" | "shared-fixture" => {
                    assert_non_empty(&case_id, "target", source_case.mapping.target.as_deref());
                }
                other => unreachable!("mapping kind was validated before match: {other}"),
            }
        }
    }
}

fn assert_non_empty(case_id: &str, field: &str, value: Option<&str>) {
    assert!(
        value.is_some_and(|text| !text.trim().is_empty()),
        "{case_id} must declare a non-empty {field}"
    );
}

fn assert_complete_blocker(case_id: &str, mapping: &Mapping) {
    let Some(report) = &mapping.blocker_report else {
        panic!("{case_id} is a blocker but does not include blocker_report");
    };
    for field in [
        "source_test",
        "expected_python_behavior",
        "intended_rust_behavior",
        "conflict_reason",
        "evidence",
        "decision_needed",
    ] {
        let value = report.get(field).and_then(Value::as_str);
        assert_non_empty(case_id, field, value);
    }
}
