use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_confluence-to-markdown")
}

fn temp_config_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after Unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "confluence-to-markdown-{name}-{}-{nanos}.json",
        std::process::id()
    ))
}

#[test]
fn version_does_not_read_invalid_config_file() {
    let path = temp_config_path("version");
    fs::write(&path, "not json").expect("write invalid config");

    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .arg("version")
        .output()
        .expect("run version");

    let _ = fs::remove_file(&path);

    assert!(output.status.success(), "status: {:?}", output.status);
    assert!(String::from_utf8_lossy(&output.stdout).contains("confluence-to-markdown"));
    assert_eq!(output.stderr, b"");
}

#[test]
fn config_path_does_not_read_invalid_config_file() {
    let path = temp_config_path("path");
    fs::write(&path, "not json").expect("write invalid config");

    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "path"])
        .output()
        .expect("run config path");

    let _ = fs::remove_file(&path);

    assert!(output.status.success(), "status: {:?}", output.status);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        path.display().to_string()
    );
    assert_eq!(output.stderr, b"");
}

#[test]
fn config_set_does_not_persist_environment_credentials() {
    let path = temp_config_path("set");

    let output = Command::new(binary())
        .arg("--config")
        .arg(&path)
        .args(["config", "set", "export.output_path=./out"])
        .env("CME_AUTH__CONFLUENCE__USERNAME", "env-user")
        .env("CME_AUTH__CONFLUENCE__API_TOKEN", "env-token")
        .output()
        .expect("run config set");

    assert!(output.status.success(), "status: {:?}", output.status);
    let config = fs::read_to_string(&path).expect("read written config");
    let _ = fs::remove_file(&path);

    assert!(config.contains("\"output_path\": \"./out\""));
    assert!(!config.contains("env-user"));
    assert!(!config.contains("env-token"));
}
