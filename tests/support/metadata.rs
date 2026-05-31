use serde::Deserialize;

const INVENTORY_JSON: &str = include_str!("../parity/upstream_cases.json");

#[derive(Debug, Deserialize)]
struct Inventory {
    files: Vec<SourceFile>,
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
    target: Option<String>,
}

pub fn assert_area_has_cases(area: &str) {
    let inventory = inventory();
    let case_count = inventory
        .files
        .iter()
        .filter(|source_file| source_file.area == area)
        .map(|source_file| source_file.cases.len())
        .sum::<usize>();

    assert!(
        case_count > 0,
        "parity area {area:?} must have source cases"
    );
}

pub fn assert_target_preserves_source_metadata(target: &str) {
    let inventory = inventory();
    let mut mapped_cases = Vec::new();

    for source_file in inventory.files {
        for source_case in source_file.cases {
            if source_case.mapping.target.as_deref() == Some(target) {
                mapped_cases.push((source_file.path.clone(), source_case.name));
            }
        }
    }

    assert!(
        !mapped_cases.is_empty(),
        "{target} must have at least one upstream case mapping"
    );
    for (source_file, source_case) in mapped_cases {
        let extension_is_python = std::path::Path::new(&source_file)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("py"));
        assert!(
            source_file.starts_with("tests/") && extension_is_python,
            "{target} mapping must preserve upstream source file, got {source_file:?}"
        );
        assert!(
            source_case.starts_with("test") || source_case.contains(".test"),
            "{target} mapping must preserve upstream test name, got {source_case:?}"
        );
    }
}

fn inventory() -> Inventory {
    serde_json::from_str(INVENTORY_JSON).expect("parity inventory must be valid JSON")
}
