#[path = "support/filesystem.rs"]
mod filesystem;
#[path = "support/golden.rs"]
mod golden;
#[path = "support/http.rs"]
mod http;
#[path = "support/metadata.rs"]
mod metadata;

#[path = "parity/api_client.rs"]
mod api_client;
#[path = "parity/cli_config.rs"]
mod cli_config;
#[path = "parity/conversion.rs"]
mod conversion;
#[path = "parity/conversion_alerts.rs"]
mod conversion_alerts;
#[path = "parity/conversion_confluence.rs"]
mod conversion_confluence;
#[path = "parity/conversion_drawio.rs"]
mod conversion_drawio;
#[path = "parity/conversion_emoticons.rs"]
mod conversion_emoticons;
#[path = "parity/conversion_include_macros.rs"]
mod conversion_include_macros;
#[path = "parity/conversion_nbsp.rs"]
mod conversion_nbsp;
#[path = "parity/conversion_plantuml.rs"]
mod conversion_plantuml;
#[path = "parity/conversion_tables.rs"]
mod conversion_tables;
#[path = "parity/export_orchestration.rs"]
mod export_orchestration;
#[path = "parity/export_state.rs"]
mod export_state;
#[path = "parity/export_state_attachment_paths.rs"]
mod export_state_attachment_paths;
#[path = "parity/export_state_lockfile.rs"]
mod export_state_lockfile;
#[path = "parity/export_state_page_registry.rs"]
mod export_state_page_registry;
#[path = "parity/export_state_template_placeholders.rs"]
mod export_state_template_placeholders;
#[path = "parity/export_state_utilities.rs"]
mod export_state_utilities;
#[path = "parity/utilities.rs"]
mod utilities;
#[path = "parity/utilities_logging.rs"]
mod utilities_logging;

#[test]
fn filesystem_helper_writes_deterministic_files() {
    let workspace = filesystem::TempWorkspace::new("parity-filesystem");
    workspace.write("nested/output.md", "# Title\n");

    assert_eq!(workspace.read("nested/output.md"), "# Title\n");
}

#[test]
fn golden_helper_compares_exact_output() {
    let workspace = filesystem::TempWorkspace::new("parity-golden");
    workspace.write("expected.md", "exact\nmarkdown\n");
    let golden_path = workspace.path("expected.md");

    golden::assert_golden_eq("exact\nmarkdown\n", &golden_path);
}

#[test]
fn mock_http_support_serves_without_live_network() {
    let server = http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        r#"{"ok":true}"#,
    );

    let response = server.get("/");

    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains(r#"{"ok":true}"#));
    server.join();
}
