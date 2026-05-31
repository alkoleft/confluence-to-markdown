use confluence_to_markdown::export_state::type_converter::{BoolParseError, str_to_bool};

#[test]
fn type_converter_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_state_utilities.rs",
    );
}

#[test]
fn string_to_boolean_accepts_true_values_case_insensitively() {
    for value in [
        "true", "True", "TRUE", "1", "yes", "Yes", "YES", "on", "On", "ON",
    ] {
        assert_eq!(str_to_bool(value), Ok(true), "{value}");
    }
}

#[test]
fn string_to_boolean_accepts_false_values_case_insensitively() {
    for value in [
        "false", "False", "FALSE", "0", "no", "No", "NO", "off", "Off", "OFF",
    ] {
        assert_eq!(str_to_bool(value), Ok(false), "{value}");
    }
}

#[test]
fn string_to_boolean_strips_surrounding_whitespace() {
    assert_eq!(str_to_bool("  true  "), Ok(true));
    assert_eq!(str_to_bool("\tfalse\t"), Ok(false));
    assert_eq!(str_to_bool("\n1\n"), Ok(true));
    assert_eq!(str_to_bool("  0  "), Ok(false));
}

#[test]
fn string_to_boolean_rejects_invalid_values_with_original_input() {
    for value in ["maybe", "2", "invalid", "", "true false", "truthy"] {
        let error = str_to_bool(value).expect_err("invalid value should fail");
        assert_eq!(
            error,
            BoolParseError::Invalid {
                value: value.to_string()
            }
        );
        assert_eq!(
            error.to_string(),
            format!("Invalid boolean string: '{value}'")
        );
    }
}

#[test]
fn string_to_boolean_empty_string_is_invalid() {
    let error = str_to_bool("").expect_err("empty string should fail");

    assert_eq!(error.to_string(), "Invalid boolean string: ''");
}

#[test]
fn string_to_boolean_none_is_rejected_by_type_boundary() {
    fn requires_string_input(_: fn(&str) -> Result<bool, BoolParseError>) {}

    requires_string_input(str_to_bool);
}
