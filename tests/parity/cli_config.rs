use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use confluence_to_markdown::config::ExportConfig;
use serde_json::json;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_confluence-to-markdown")
}

fn temp_config_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "confluence-to-markdown-parity-{name}-{}-{nanos}.json",
        std::process::id()
    ))
}

#[test]
fn cli_config_inventory_preserves_source_metadata() {
    crate::metadata::assert_area_has_cases("cli-config");
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/cli_config.rs");
}

#[test]
fn version_command_matches_upstream_observable_contract() {
    let output = Command::new(binary())
        .arg("version")
        .output()
        .expect("run version command");

    assert!(output.status.success(), "status: {:?}", output.status);
    assert_eq!(output.stderr, b"");
    let stdout = String::from_utf8(output.stdout).expect("version stdout must be UTF-8");
    assert!(stdout.contains("confluence-to-markdown"));
    assert!(stdout.trim().len() > "confluence-to-markdown".len());
}

#[test]
fn config_list_outputs_yaml_sections() {
    let path = temp_config_path("list");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "list"])
        .output()
        .expect("run config list");
    let _ = fs::remove_file(&path);

    assert!(output.status.success(), "status: {:?}", output.status);
    assert_eq!(output.stderr, b"");
    let stdout = String::from_utf8(output.stdout).expect("config list stdout must be UTF-8");
    assert!(stdout.contains("auth:"));
    assert!(stdout.contains("export:"));
    assert!(stdout.contains("connection_config:"));

    let value: serde_yaml::Value = serde_yaml::from_str(&stdout).expect("config list is YAML");
    assert!(value.get("auth").is_some());
    assert!(value.get("export").is_some());
    assert!(value.get("connection_config").is_some());
    assert_eq!(value["export"]["image_captions"], false);
}

#[test]
fn supported_cli_entry_points_are_invokable() {
    for args in [
        &["pages", "--help"][..],
        &["pages-with-descendants", "--help"],
        &["spaces", "--help"],
        &["config", "--help"],
        &["version", "--help"],
    ] {
        let output = Command::new(binary())
            .args(args)
            .output()
            .expect("run CLI help");

        assert!(
            output.status.success(),
            "{args:?} failed: {:?}",
            output.status
        );
    }
}

#[test]
fn orgs_command_is_an_accepted_rust_behavior_difference() {
    let output = Command::new(binary())
        .args(["orgs", "https://example.test"])
        .output()
        .expect("run unsupported orgs command");

    assert!(!output.status.success(), "orgs must remain unsupported");
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("unrecognized subcommand"));
    assert!(stderr.contains("orgs"));
}

#[test]
fn env_overrides_take_precedence_without_persisting_to_config_file() {
    let path = temp_config_path("env-overrides");
    fs::write(
        &path,
        r#"{
  "export": {
    "log_level": "WARNING",
    "output_path": "from-file",
    "skip_unchanged": true,
    "save_log_to_file": false
  },
  "connection_config": {
    "timeout": 30,
    "max_workers": 5,
    "use_v2_api": false
  }
}"#,
    )
    .expect("write config fixture");

    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "list", "--format", "json"])
        .env("CME_EXPORT__LOG_LEVEL", "ERROR")
        .env("CME_EXPORT__OUTPUT_PATH", "/some/custom/export")
        .env("CME_EXPORT__FILENAME_LENGTH", "100")
        .env("CME_EXPORT__SKIP_UNCHANGED", "false")
        .env("CME_EXPORT__SAVE_LOG_TO_FILE", "true")
        .env("CME_EXPORT__ATTACHMENTS_EXPORT", "all")
        .env("CME_EXPORT__COMMENTS_EXPORT", "all")
        .env("CME_EXPORT__CONFLUENCE_URL_IN_FRONTMATTER", "both")
        .env("CME_EXPORT__PAGE_METADATA_IN_FRONTMATTER", "true")
        .env("CME_EXPORT__IMAGE_CAPTIONS", "true")
        .env(
            "CME_EXPORT__PAGE_PROPERTIES_FORMAT",
            "dataview-inline-field",
        )
        .env("CME_EXPORT__PAGE_PROPERTIES_REPORT_FORMAT", "dataview")
        .env("CME_EXPORT__PAGE_HREF", "absolute")
        .env("CME_EXPORT__ATTACHMENT_HREF", "absolute")
        .env("CME_EXPORT__CLEANUP_STALE", "false")
        .env("CME_EXPORT__ENABLE_JIRA_ENRICHMENT", "false")
        .env("CME_EXPORT__LOCKFILE_NAME", "my-lock.json")
        .env("CME_EXPORT__EXISTENCE_CHECK_BATCH_SIZE", "50")
        .env("CME_CONNECTION_CONFIG__TIMEOUT", "60")
        .env("CME_CONNECTION_CONFIG__MAX_WORKERS", "3")
        .env("CME_CONNECTION_CONFIG__VERIFY_SSL", "false")
        .env("CME_CONNECTION_CONFIG__USE_V2_API", "true")
        .env("CME_CONNECTION_CONFIG__BACKOFF_AND_RETRY", "false")
        .env("CME_CONNECTION_CONFIG__MAX_BACKOFF_SECONDS", "120")
        .output()
        .expect("run config list with env overrides");

    assert!(output.status.success(), "status: {:?}", output.status);
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("config list JSON");

    assert_eq!(value["export"]["log_level"], "ERROR");
    assert_eq!(value["export"]["output_path"], "/some/custom/export");
    assert_eq!(value["export"]["filename_length"], 100);
    assert_eq!(value["export"]["skip_unchanged"], false);
    assert_eq!(value["export"]["save_log_to_file"], true);
    assert_eq!(value["export"]["attachments_export"], "all");
    assert_eq!(value["export"]["comments_export"], "all");
    assert_eq!(value["export"]["confluence_url_in_frontmatter"], "both");
    assert_eq!(value["export"]["page_metadata_in_frontmatter"], true);
    assert_eq!(value["export"]["image_captions"], true);
    assert_eq!(
        value["export"]["page_properties_format"],
        "dataview-inline-field"
    );
    assert_eq!(value["export"]["page_properties_report_format"], "dataview");
    assert_eq!(value["export"]["page_href"], "absolute");
    assert_eq!(value["export"]["attachment_href"], "absolute");
    assert_eq!(value["export"]["cleanup_stale"], false);
    assert_eq!(value["export"]["enable_jira_enrichment"], false);
    assert_eq!(value["export"]["lockfile_name"], "my-lock.json");
    assert_eq!(value["export"]["existence_check_batch_size"], 50);
    assert_eq!(value["connection_config"]["timeout"], 60);
    assert_eq!(value["connection_config"]["max_workers"], 3);
    assert_eq!(value["connection_config"]["verify_ssl"], false);
    assert_eq!(value["connection_config"]["use_v2_api"], true);
    assert_eq!(value["connection_config"]["backoff_and_retry"], false);
    assert_eq!(value["connection_config"]["max_backoff_seconds"], 120);

    let stored = fs::read_to_string(&path).expect("read original config");
    let _ = fs::remove_file(&path);
    assert!(stored.contains("\"log_level\": \"WARNING\""));
    assert!(!stored.contains("ERROR"));
    assert!(!stored.contains("/some/custom/export"));
}

#[test]
fn config_set_supports_image_captions() {
    let path = temp_config_path("image-captions");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "set", "export.image_captions=true"])
        .output()
        .expect("run config set");

    assert!(output.status.success(), "status: {:?}", output.status);
    let stored = fs::read_to_string(&path).expect("read written config");
    let _ = fs::remove_file(&path);
    let value: serde_json::Value = serde_json::from_str(&stored).expect("config JSON");
    assert_eq!(value["export"]["image_captions"], true);
}

#[test]
fn export_config_deserializes_image_captions_from_config_file() {
    let config: ExportConfig =
        serde_json::from_value(json!({ "image_captions": true })).expect("deserialize config");

    assert!(config.image_captions);
    assert!(!ExportConfig::default().image_captions);
}

#[test]
fn config_set_supports_page_properties_format() {
    let path = temp_config_path("page-properties-format");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args([
            "config",
            "set",
            "export.page_properties_format=meta-bind-view-fields",
        ])
        .output()
        .expect("run config set");

    assert!(output.status.success(), "status: {:?}", output.status);
    let stored = fs::read_to_string(&path).expect("read written config");
    let _ = fs::remove_file(&path);
    let value: serde_json::Value = serde_json::from_str(&stored).expect("config JSON");
    assert_eq!(
        value["export"]["page_properties_format"],
        "meta-bind-view-fields"
    );
}

#[test]
fn config_set_supports_page_properties_report_format() {
    let path = temp_config_path("page-properties-report-format");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args([
            "config",
            "set",
            "export.page_properties_report_format=dataview",
        ])
        .output()
        .expect("run config set");

    assert!(output.status.success(), "status: {:?}", output.status);
    let stored = fs::read_to_string(&path).expect("read written config");
    let _ = fs::remove_file(&path);
    let value: serde_json::Value = serde_json::from_str(&stored).expect("config JSON");
    assert_eq!(value["export"]["page_properties_report_format"], "dataview");
}

#[test]
fn invalid_page_properties_format_fails_at_config_boundary() {
    let path = temp_config_path("invalid-page-properties-format");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "set", "export.page_properties_format=bogus"])
        .output()
        .expect("run invalid config set");
    let _ = fs::remove_file(&path);

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("export.page_properties_format"), "{stderr}");
    assert!(stderr.contains("bogus"), "{stderr}");

    let path = temp_config_path("invalid-page-properties-format-file");
    fs::write(&path, r#"{"export":{"page_properties_format":"bogus"}}"#)
        .expect("write invalid page properties config");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "list", "--format", "json"])
        .output()
        .expect("run config list with invalid file config");
    let _ = fs::remove_file(&path);

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("export.page_properties_format"), "{stderr}");
    assert!(stderr.contains("bogus"), "{stderr}");

    let output = Command::new(binary())
        .args(["config", "list", "--format", "json"])
        .env("CME_EXPORT__PAGE_PROPERTIES_FORMAT", "bogus")
        .output()
        .expect("run config list with invalid env");

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("export.page_properties_format"), "{stderr}");
    assert!(stderr.contains("bogus"), "{stderr}");
}

#[test]
fn invalid_page_properties_report_format_fails_at_config_boundary() {
    let path = temp_config_path("invalid-page-properties-report-format");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args([
            "config",
            "set",
            "export.page_properties_report_format=bogus",
        ])
        .output()
        .expect("run invalid config set");
    let _ = fs::remove_file(&path);

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(
        stderr.contains("export.page_properties_report_format"),
        "{stderr}"
    );
    assert!(stderr.contains("bogus"), "{stderr}");

    let path = temp_config_path("invalid-page-properties-report-format-file");
    fs::write(
        &path,
        r#"{"export":{"page_properties_report_format":"bogus"}}"#,
    )
    .expect("write invalid page properties report config");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "list", "--format", "json"])
        .output()
        .expect("run config list with invalid file config");
    let _ = fs::remove_file(&path);

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(
        stderr.contains("export.page_properties_report_format"),
        "{stderr}"
    );
    assert!(stderr.contains("bogus"), "{stderr}");

    let output = Command::new(binary())
        .args(["config", "list", "--format", "json"])
        .env("CME_EXPORT__PAGE_PROPERTIES_REPORT_FORMAT", "bogus")
        .output()
        .expect("run config list with invalid env");

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(
        stderr.contains("export.page_properties_report_format"),
        "{stderr}"
    );
    assert!(stderr.contains("bogus"), "{stderr}");
}

#[test]
fn env_overrides_support_password_backed_session_login() {
    let output = Command::new(binary())
        .args(["config", "list", "--format", "json"])
        .env("CME_AUTH__CONFLUENCE__USERNAME", "user@example.test")
        .env("CME_AUTH__CONFLUENCE__PASSWORD", "server-password")
        .env("CME_AUTH__CONFLUENCE__SESSION_LOGIN", "true")
        .output()
        .expect("run config list with session auth env");

    assert!(output.status.success(), "status: {:?}", output.status);
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("config list JSON");
    let auth = &value["auth"]["default_confluence"];
    assert_eq!(auth["username"], "[redacted]");
    assert_eq!(auth["api_token"], "[redacted]");
    assert_eq!(auth["session_login"], true);
    assert!(
        !String::from_utf8(output.stdout)
            .unwrap()
            .contains("server-password")
    );
}

#[test]
fn invalid_log_level_env_var_fails_at_config_boundary() {
    let output = Command::new(binary())
        .args(["config", "list"])
        .env("CME_EXPORT__LOG_LEVEL", "INVALID")
        .output()
        .expect("run config list with invalid env");

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("CME_EXPORT__LOG_LEVEL"));
    assert!(stderr.contains("INVALID"));
}

#[test]
fn empty_and_invalid_config_files_load_defaults() {
    for (name, content) in [("empty", ""), ("invalid", "not json {")] {
        let path = temp_config_path(name);
        fs::write(&path, content).expect("write config fixture");

        let output = Command::new(binary())
            .arg("--config")
            .arg(&path)
            .args(["config", "list", "--format", "json"])
            .output()
            .expect("run config list");

        let _ = fs::remove_file(&path);
        assert!(
            output.status.success(),
            "{name} status: {:?}",
            output.status
        );
        let value: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("config list JSON");
        assert_eq!(value["export"]["log_level"], "INFO");
        assert_eq!(value["connection_config"]["timeout"], 30);
    }
}

#[test]
fn attachment_and_comment_legacy_config_migrations_apply() {
    let attachment_true: ExportConfig =
        serde_json::from_value(json!({ "attachment_export_all": true }))
            .expect("legacy attachment true");
    assert_eq!(attachment_true.attachments_export, "all");

    let attachment_false: ExportConfig =
        serde_json::from_value(json!({ "attachment_export_all": false }))
            .expect("legacy attachment false");
    assert_eq!(attachment_false.attachments_export, "referenced");

    let attachment_new_wins: ExportConfig = serde_json::from_value(json!({
        "attachment_export_all": true,
        "attachments_export": "disabled"
    }))
    .expect("new attachment field wins");
    assert_eq!(attachment_new_wins.attachments_export, "disabled");

    let comments_true: ExportConfig =
        serde_json::from_value(json!({ "inline_comments": true })).expect("legacy comments true");
    assert_eq!(comments_true.comments_export, "inline");

    let comments_false: ExportConfig =
        serde_json::from_value(json!({ "inline_comments": false })).expect("legacy comments false");
    assert_eq!(comments_false.comments_export, "none");

    let comments_new_wins: ExportConfig = serde_json::from_value(json!({
        "inline_comments": true,
        "comments_export": "footer"
    }))
    .expect("new comments field wins");
    assert_eq!(comments_new_wins.comments_export, "footer");
}

#[test]
fn page_properties_format_legacy_config_migrations_apply() {
    let legacy_true: ExportConfig =
        serde_json::from_value(json!({ "page_properties_as_front_matter": true }))
            .expect("legacy true config");
    assert_eq!(legacy_true.page_properties_format, "frontmatter");

    let legacy_false: ExportConfig =
        serde_json::from_value(json!({ "page_properties_as_front_matter": false }))
            .expect("legacy false config");
    assert_eq!(legacy_false.page_properties_format, "table");

    let new_field_wins: ExportConfig = serde_json::from_value(json!({
        "page_properties_as_front_matter": true,
        "page_properties_format": "table"
    }))
    .expect("new page properties format wins");
    assert_eq!(new_field_wins.page_properties_format, "table");

    assert_eq!(
        ExportConfig::default().page_properties_format,
        "frontmatter_and_table"
    );
}

#[test]
fn attachment_path_template_migration_preserves_extension_placeholder() {
    let from_config: ExportConfig = serde_json::from_value(json!({
        "attachment_path": "{space_name}/attachments/{attachment_title}"
    }))
    .expect("deserialize attachment path");
    assert_eq!(
        from_config.attachment_path,
        "{space_name}/attachments/{attachment_title}{attachment_extension}"
    );

    let path = temp_config_path("attachment-path-env");
    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "list", "--format", "json"])
        .env(
            "CME_EXPORT__ATTACHMENT_PATH",
            "{space_name}/attachments/{attachment_title}",
        )
        .output()
        .expect("run config list with attachment path env");
    let _ = fs::remove_file(&path);

    assert!(output.status.success(), "status: {:?}", output.status);
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("config list JSON");
    assert_eq!(
        value["export"]["attachment_path"],
        "{space_name}/attachments/{attachment_title}{attachment_extension}"
    );
}
