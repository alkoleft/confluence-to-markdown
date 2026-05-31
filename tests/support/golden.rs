use std::fs;
use std::path::Path;

pub fn assert_golden_eq(actual: &str, expected_path: &Path) {
    let expected = fs::read_to_string(expected_path).expect("read golden file");
    assert_eq!(
        actual,
        expected,
        "golden output changed: {}",
        expected_path.display()
    );
}
