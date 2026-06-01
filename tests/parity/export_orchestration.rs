use confluence_to_markdown::config::AppConfig;
use confluence_to_markdown::confluence::ConfluenceClient;
use confluence_to_markdown::export::{ExportScope, export};

use crate::http::{MockHttpResponse, MockHttpServer};

#[test]
fn export_orchestration_harness_is_available() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_orchestration.rs",
    );
}

#[tokio::test]
async fn default_referenced_attachment_export_rewrites_links_and_writes_selected_file() {
    let workspace = crate::filesystem::TempWorkspace::new("export-referenced-attachments");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            referenced_attachment_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "attachment bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 2);
    assert!(requests[1].starts_with(
        "GET /download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&api=v2 "
    ));
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("[Video Agenzia Entrate (2).mp4](../Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"),
        "{markdown}"
    );
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("read attachment"),
        b"attachment bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["path"],
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"
    );
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["version"],
        3
    );
    assert!(
        !workspace
            .path("Team Space/attachments/unused-guid.png")
            .exists(),
        "unreferenced attachment must not be exported by the default referenced mode"
    );
}

fn referenced_attachment_page_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p><a data-linked-resource-type=\"attachment\" data-linked-resource-id=\"88888\" data-linked-resource-default-alias=\"Video Agenzia Entrate (2).mp4\" href=\"/wiki/download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2\">Video Agenzia Entrate (2).mp4</a></p>"
            },
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {
            "attachment": {
                "results": [
                    {
                        "id": "88888",
                        "title": "Video Agenzia Entrate (2).mp4",
                        "version": {"number": 3},
                        "extensions": {
                            "fileId": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                            "mediaType": "video/mp4",
                            "comment": ""
                        },
                        "_links": {
                            "download": "/download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&api=v2"
                        }
                    },
                    {
                        "id": "77777",
                        "title": "unused.png",
                        "version": {"number": 1},
                        "extensions": {"fileId": "unused-guid", "mediaType": "image/png"},
                        "_links": {"download": "/download/attachments/347766919/unused.png?api=v2"}
                    }
                ]
            }
        },
        "ancestors": []
    }"#
}

#[tokio::test]
async fn disabled_attachment_export_rewrites_links_without_downloading() {
    let workspace = crate::filesystem::TempWorkspace::new("export-disabled-attachments");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachments_export = "disabled".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1, "disabled mode must not download");
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("[Video Agenzia Entrate (2).mp4](../Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"),
        "{markdown}"
    );
    assert!(
        !workspace
            .path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
            .exists(),
        "disabled mode rewrites links but does not write attachment files"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["export_path"],
        "TS/Test Page.md"
    );
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]
            .as_object()
            .expect("attachments object")
            .len(),
        0,
        "disabled mode records the page but no attachment lock entries"
    );
}

#[tokio::test]
async fn unchanged_page_uses_lockfile_to_skip_attachment_download_and_file_write() {
    let workspace = crate::filesystem::TempWorkspace::new("export-skip-unchanged-attachments");
    workspace.write("TS/Test Page.md", "existing markdown");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(&base_url).expect("serialize base URL key");
    workspace.write(
        ".confluence-markdown-exporter.lock",
        &format!(
            r#"{{
  "lockfile_version": 2,
  "last_export": "2025-01-01T00:00:00+00:00",
  "orgs": {{
    {base_url_key}: {{
      "spaces": {{
        "TS": {{
          "pages": {{
            "347766919": {{
              "title": "Test Page",
              "version": 1,
              "export_path": "TS/Test Page.md",
              "attachments": {{
                "88888": {{
                  "version": 1,
                  "path": "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"
                }}
              }}
            }}
          }}
        }}
      }}
    }}
  }}
}}"#,
        ),
    );

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1, "unchanged page must not download");
    assert_eq!(workspace.read("TS/Test Page.md"), "existing markdown");
    assert!(
        !workspace
            .path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
            .exists(),
        "unchanged page must not write attachment files"
    );
}

#[tokio::test]
async fn wiki_attachment_href_is_accepted_during_export() {
    let workspace = crate::filesystem::TempWorkspace::new("export-wiki-attachment-href");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachments_export = "disabled".to_string();
    config.export.attachment_href = "wiki".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{}/spaces/TS/pages/347766919/Test+Page",
            server.base_url()
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1);
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown
            .contains("[[f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4|Video Agenzia Entrate (2).mp4]]"),
        "{markdown}"
    );
}

#[tokio::test]
async fn attachment_export_all_fetches_paginated_attachment_results() {
    let workspace = crate::filesystem::TempWorkspace::new("export-paginated-attachments");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            paginated_attachment_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            full_attachment_list_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/pdf")],
            "second bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachments_export = "all".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{}/spaces/TS/pages/347766919/Test+Page",
            server.base_url()
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert!(
        requests[1].starts_with("GET /rest/api/content/347766919/child/attachment?"),
        "{requests:?}"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/first-guid.png"))
            .expect("read first attachment"),
        b"first bytes"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/second-guid.pdf"))
            .expect("read second attachment"),
        b"second bytes"
    );
}

fn attachment_link_page_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p><a data-linked-resource-type=\"attachment\" data-linked-resource-id=\"88888\" data-linked-resource-default-alias=\"Video Agenzia Entrate (2).mp4\" href=\"/wiki/download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2\">Video Agenzia Entrate (2).mp4</a></p>"
            },
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {
            "attachment": {
                "results": [
                    {
                        "id": "88888",
                        "title": "Video Agenzia Entrate (2).mp4",
                        "version": {"number": 3},
                        "extensions": {
                            "fileId": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                            "mediaType": "video/mp4",
                            "comment": ""
                        },
                        "_links": {
                            "download": "/download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&api=v2"
                        }
                    }
                ]
            }
        },
        "ancestors": []
    }"#
}

fn paginated_attachment_page_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {"value": "<p>body</p>"},
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {
            "attachment": {
                "limit": 1,
                "results": [
                    {
                        "id": "11111",
                        "title": "first.png",
                        "version": {"number": 1},
                        "extensions": {"fileId": "first-guid", "mediaType": "image/png"},
                        "_links": {"download": "/download/attachments/347766919/first.png?api=v2"}
                    }
                ],
                "_links": {"next": "/rest/api/content/347766919/child/attachment?start=1"}
            }
        },
        "ancestors": []
    }"#
}

fn full_attachment_list_body() -> &'static str {
    r#"{
        "limit": 100,
        "results": [
            {
                "id": "11111",
                "title": "first.png",
                "version": {"number": 1},
                "extensions": {"fileId": "first-guid", "mediaType": "image/png"},
                "_links": {"download": "/download/attachments/347766919/first.png?api=v2"}
            },
            {
                "id": "22222",
                "title": "second.pdf",
                "version": {"number": 2},
                "extensions": {"fileId": "second-guid", "mediaType": "application/pdf"},
                "_links": {"download": "/download/attachments/347766919/second.pdf?api=v2"}
            }
        ]
    }"#
}

fn read_lockfile(workspace: &crate::filesystem::TempWorkspace) -> serde_json::Value {
    serde_json::from_str(&workspace.read(".confluence-markdown-exporter.lock"))
        .expect("parse lockfile")
}

#[tokio::test]
async fn attachment_export_rejects_cross_origin_download_url() {
    let workspace = crate::filesystem::TempWorkspace::new("export-cross-origin-attachment");
    let page_body = r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p><a data-linked-resource-type=\"attachment\" data-linked-resource-id=\"88888\" data-linked-resource-default-alias=\"Video.mp4\" href=\"/wiki/download/attachments/347766919/Video.mp4?api=v2\">Video.mp4</a></p>"
            },
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {
            "attachment": {
                "results": [
                    {
                        "id": "88888",
                        "title": "Video.mp4",
                        "version": {"number": 3},
                        "extensions": {"fileId": "video-guid", "mediaType": "video/mp4"},
                        "_links": {
                            "download": "https://cdn.example.invalid/download/attachments/347766919/Video.mp4?api=v2"
                        }
                    }
                ]
            }
        },
        "ancestors": []
    }"#;
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        page_body,
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{}/spaces/TS/pages/347766919/Test+Page",
            server.base_url()
        )]),
    )
    .await
    .expect("export returns aggregate stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 1);
    assert!(
        !workspace
            .path("Team Space/attachments/video-guid.mp4")
            .exists(),
        "cross-origin attachment must not be downloaded"
    );
}

#[tokio::test]
async fn attachment_path_template_traversal_fails_before_file_write() {
    let workspace = crate::filesystem::TempWorkspace::new("export-attachment-path-traversal");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachment_path =
        "../leak/{attachment_file_id}{attachment_extension}".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{}/spaces/TS/pages/347766919/Test+Page",
            server.base_url()
        )]),
    )
    .await
    .expect("export returns aggregate stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(
        requests.len(),
        1,
        "invalid attachment path must fail before download"
    );
    assert!(!workspace.path("TS/Test Page.md").exists());
    assert!(!workspace.path("../leak").exists());
}

#[tokio::test]
async fn cleanup_stale_removes_deleted_page_after_export_loop() {
    let workspace = crate::filesystem::TempWorkspace::new("export-cleanup-stale-deleted");
    workspace.write("TS/Stale.md", "stale");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            r#"{"results":[]}"#,
        ),
    ]);
    let base_url = server.base_url();
    write_stale_lockfile(&workspace, &base_url);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].starts_with("GET /api/v2/pages?id=999&limit=1 "),
        "{requests:?}"
    );
    assert!(!workspace.path("TS/Stale.md").exists());
    let lockfile = read_lockfile(&workspace);
    assert!(lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"].is_object());
    assert!(lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["999"].is_null());
}

#[tokio::test]
async fn cleanup_stale_false_keeps_unseen_page_without_existence_check() {
    let workspace = crate::filesystem::TempWorkspace::new("export-cleanup-stale-disabled");
    workspace.write("TS/Stale.md", "stale");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        simple_page_body(),
    );
    let base_url = server.base_url();
    write_stale_lockfile(&workspace, &base_url);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.cleanup_stale = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1);
    assert_eq!(workspace.read("TS/Stale.md"), "stale");
    let lockfile = read_lockfile(&workspace);
    assert!(lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["999"].is_object());
}

fn simple_page_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {"value": "<p>body</p>"},
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {"attachment": {"results": []}},
        "ancestors": []
    }"#
}

fn write_stale_lockfile(workspace: &crate::filesystem::TempWorkspace, base_url: &str) {
    let base_url_key = serde_json::to_string(base_url).expect("serialize base URL key");
    workspace.write(
        ".confluence-markdown-exporter.lock",
        &format!(
            r#"{{
  "lockfile_version": 2,
  "last_export": "2025-01-01T00:00:00+00:00",
  "orgs": {{
    {base_url_key}: {{
      "spaces": {{
        "TS": {{
          "pages": {{
            "999": {{
              "title": "Stale",
              "version": 1,
              "export_path": "TS/Stale.md",
              "attachments": {{}}
            }}
          }}
        }}
      }}
    }}
  }}
}}"#,
        ),
    );
}
