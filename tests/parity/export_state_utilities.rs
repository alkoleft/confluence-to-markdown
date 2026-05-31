use std::collections::BTreeMap;
use std::path::Path;

use confluence_to_markdown::export_state::type_converter::{BoolParseError, str_to_bool};
use confluence_to_markdown::export_state::utilities::{
    FilenameSanitizationOptions, escape_character_class, github_heading_slug, parse_encode_setting,
    sanitize_filename, sanitize_key, sanitize_key_with_connector,
};
use confluence_to_markdown::output::{FileContent, save_file};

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

#[test]
fn parse_encode_setting_empty_string_returns_empty_mapping() {
    assert_eq!(parse_encode_setting(""), BTreeMap::new());
}

#[test]
fn parse_encode_setting_reads_simple_character_mapping() {
    assert_eq!(
        parse_encode_setting(r#"" ":"%2D","-":"%2D""#),
        BTreeMap::from([
            (" ".to_string(), "%2D".to_string()),
            ("-".to_string(), "%2D".to_string()),
        ])
    );
}

#[test]
fn parse_encode_setting_reads_mixed_replacements() {
    assert_eq!(
        parse_encode_setting(r#"" ":"dash","-":"%2D""#),
        BTreeMap::from([
            (" ".to_string(), "dash".to_string()),
            ("-".to_string(), "%2D".to_string()),
        ])
    );
}

#[test]
fn parse_encode_setting_reads_equals_sign_mapping() {
    assert_eq!(
        parse_encode_setting(r#""=":" equals ""#),
        BTreeMap::from([("=".to_string(), " equals ".to_string())])
    );
}

#[test]
fn parse_encode_setting_reads_escaped_special_characters() {
    assert_eq!(
        parse_encode_setting(r#""\"":" quote ","\\":" backslash ""#),
        BTreeMap::from([
            ("\"".to_string(), " quote ".to_string()),
            ("\\".to_string(), " backslash ".to_string()),
        ])
    );
}

#[test]
fn parse_encode_setting_invalid_json_returns_empty_mapping() {
    assert_eq!(parse_encode_setting("invalid json"), BTreeMap::new());
    assert_eq!(
        parse_encode_setting(r#""this is a string""#),
        BTreeMap::new()
    );
    assert_eq!(parse_encode_setting(r#""key":"value","#), BTreeMap::new());
}

#[test]
fn save_file_writes_string_content_as_utf8() {
    let workspace = crate::filesystem::TempWorkspace::new("export-save-string");
    let path = workspace.path("test.txt");

    save_file(&path, "Hello, World!").expect("save string content");

    assert_eq!(workspace.read("test.txt"), "Hello, World!");
}

#[test]
fn save_file_writes_bytes_content() {
    let workspace = crate::filesystem::TempWorkspace::new("export-save-bytes");
    let path = workspace.path("test.bin");

    save_file(&path, b"Binary content").expect("save bytes content");

    assert_eq!(
        std::fs::read(path).expect("read binary file"),
        b"Binary content"
    );
}

#[test]
fn save_file_creates_parent_directories() {
    let workspace = crate::filesystem::TempWorkspace::new("export-save-parents");
    let path = workspace.path("subdir/nested/test.txt");

    save_file(&path, "Test content").expect("save nested file");

    assert_eq!(workspace.read("subdir/nested/test.txt"), "Test content");
}

#[test]
fn save_file_overwrites_existing_file() {
    let workspace = crate::filesystem::TempWorkspace::new("export-save-overwrite");
    let path = workspace.path("test.txt");

    save_file(&path, "Original content").expect("save original content");
    save_file(&path, "New content").expect("save new content");

    assert_eq!(workspace.read("test.txt"), "New content");
}

#[test]
fn file_content_models_supported_save_file_content_types() {
    fn requires_supported_content(_: &Path, _: FileContent<'_>) {}

    requires_supported_content(Path::new("test.txt"), FileContent::from("text"));
    requires_supported_content(Path::new("test.bin"), FileContent::from(b"bytes"));
}

#[test]
fn sanitize_filename_keeps_name_when_no_encoding_is_configured() {
    assert_eq!(
        sanitize_filename("Test File.txt", FilenameSanitizationOptions::default()),
        "Test File.txt"
    );
}

#[test]
fn sanitize_filename_applies_encoding_mapping() {
    assert_eq!(
        sanitize_filename(
            "Test File: Name.txt",
            FilenameSanitizationOptions {
                encoding: r#"" ":"_",":":"_""#,
                ..FilenameSanitizationOptions::default()
            },
        ),
        "Test_File__Name.txt"
    );
}

#[test]
fn sanitize_filename_can_lowercase_after_encoding() {
    assert_eq!(
        sanitize_filename(
            "Test File: Name.txt",
            FilenameSanitizationOptions {
                encoding: r#"" ":"_",":":"_""#,
                lowercase: true,
                ..FilenameSanitizationOptions::default()
            },
        ),
        "test_file__name.txt"
    );
}

#[test]
fn sanitize_filename_trims_trailing_spaces_and_dots() {
    assert_eq!(
        sanitize_filename("filename . . ", FilenameSanitizationOptions::default()),
        "filename"
    );
}

#[test]
fn sanitize_filename_suffixes_reserved_windows_names_case_insensitively() {
    for name in ["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"] {
        assert_eq!(
            sanitize_filename(name, FilenameSanitizationOptions::default()),
            format!("{name}_")
        );

        let lowercase = name.to_ascii_lowercase();
        assert_eq!(
            sanitize_filename(&lowercase, FilenameSanitizationOptions::default()),
            format!("{lowercase}_")
        );
    }
}

#[test]
fn sanitize_filename_limits_character_length() {
    let long_filename = "very_long_filename_that_exceeds_limit";

    let result = sanitize_filename(
        long_filename,
        FilenameSanitizationOptions {
            length: 10,
            ..FilenameSanitizationOptions::default()
        },
    );

    assert_eq!(result.len(), 10);
    assert_eq!(result, "very_long_");
}

#[test]
fn sanitize_filename_combines_encoding_trimming_and_length_rules() {
    assert_eq!(
        sanitize_filename(
            "My Document: What? How?  . .",
            FilenameSanitizationOptions {
                encoding: r#"" ":"_","?":"_",":":"_""#,
                length: 50,
                ..FilenameSanitizationOptions::default()
            },
        ),
        "My_Document__What__How___._"
    );
}

#[test]
fn sanitize_filename_strips_control_characters() {
    assert_eq!(
        sanitize_filename("on-pr\x08emise", FilenameSanitizationOptions::default()),
        "on-premise"
    );
    assert_eq!(
        sanitize_filename(
            "test\x00\x08\x1fname",
            FilenameSanitizationOptions::default()
        ),
        "testname"
    );
}

#[test]
fn sanitize_key_generates_python_yaml_compatible_keys() {
    assert_eq!(sanitize_key("Test String"), "test_string");
    assert_eq!(
        sanitize_key("Test-Key: With @ Special % Characters!"),
        "test_key_with_special_characters"
    );
    assert_eq!(
        sanitize_key("test___multiple___underscores"),
        "test_multiple_underscores"
    );
    assert_eq!(sanitize_key("__test_key__"), "test_key");
    assert_eq!(sanitize_key("123test"), "key_123test");
    assert_eq!(sanitize_key("@test"), "test");
    assert_eq!(
        sanitize_key_with_connector("Test String", '-'),
        "test-string"
    );
    assert_eq!(sanitize_key("valid_key"), "valid_key");
    assert_eq!(sanitize_key(""), "key_");
    assert_eq!(sanitize_key("@#$%"), "key_");
}

#[test]
fn github_heading_slug_matches_upstream_observable_cases() {
    assert_eq!(github_heading_slug("- Final State"), "-final-state");
    assert_eq!(github_heading_slug("Final State"), "final-state");
    assert_eq!(github_heading_slug("Hello World"), "hello-world");
    assert_eq!(github_heading_slug("Hello, World!"), "hello-world");
    assert_eq!(github_heading_slug("Hello  World"), "hello-world");
    assert_eq!(github_heading_slug("Hello -"), "hello-");
    assert_eq!(github_heading_slug(""), "");
}

#[test]
fn escape_character_class_escapes_regex_character_class_specials() {
    assert_eq!(escape_character_class("\\"), r"\\");
    assert_eq!(escape_character_class("-"), r"\-");
    assert_eq!(escape_character_class("]"), r"\]");
    assert_eq!(escape_character_class("^"), r"\^");
    assert_eq!(escape_character_class(r"\-]^"), r"\\\-\]\^");
    assert_eq!(escape_character_class("abc123"), "abc123");
    assert_eq!(escape_character_class(r"a-b]c^d\e"), r"a\-b\]c\^d\\e");
    assert_eq!(escape_character_class(""), "");
}
