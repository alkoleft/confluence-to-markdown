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

#[tokio::test]
async fn comments_export_all_writes_inline_then_page_sidecar_with_replies() {
    let workspace = crate::filesystem::TempWorkspace::new("export-comments-sidecar");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            inline_comments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &comment_replies_body("inline reply", "Carol", "2026-04-03T11:00:00Z"),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_comments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_comment_replies_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "all".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export page with comments");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    assert!(sidecar.contains("confluence_page_id: '123'"), "{sidecar}");
    assert!(
        sidecar.contains("confluence_page_title: \"My Page\""),
        "{sidecar}"
    );
    assert!(
        sidecar.contains(&format!(
            "confluence_webui_url: \"{base_url}/wiki/spaces/TEAM/pages/123\""
        )),
        "{sidecar}"
    );
    assert!(sidecar.contains("## Inline comments"), "{sidecar}");
    assert!(sidecar.contains("## Page comments"), "{sidecar}");
    assert!(
        sidecar.find("## Inline comments").expect("inline section")
            < sidecar.find("## Page comments").expect("page section")
    );
    assert!(sidecar.contains("> marked **excerpt**"), "{sidecar}");
    assert!(sidecar.contains("**Alice** · 2026-04-01"), "{sidecar}");
    assert!(sidecar.contains("nice"), "{sidecar}");
    assert!(sidecar.contains("inline reply"), "{sidecar}");
    assert!(sidecar.contains("### discussion body"), "{sidecar}");
    assert!(sidecar.contains("**Bob** · 2026-04-02"), "{sidecar}");
    assert!(sidecar.contains("page reply one"), "{sidecar}");
    assert!(sidecar.contains("page reply two"), "{sidecar}");
    assert!(
        sidecar.find("**Bob**").expect("parent") < sidecar.rfind("**Carol**").expect("first reply")
    );
    assert!(
        sidecar.rfind("**Carol**").expect("first reply")
            < sidecar.find("**Dave**").expect("second reply")
    );
    assert_eq!(requests.len(), 5);
    assert!(
        requests[1].contains("location=inline") && requests[3].contains("location=footer"),
        "{requests:#?}"
    );
}

#[tokio::test]
async fn comments_export_footer_writes_only_page_section_and_fallback_title() {
    let workspace = crate::filesystem::TempWorkspace::new("export-footer-comments-sidecar");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            empty_page_comment_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            empty_comments_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "footer".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export footer comments");

    let requests = server.requests();
    server.join();
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    assert!(sidecar.contains("## Page comments"), "{sidecar}");
    assert!(!sidecar.contains("## Inline comments"), "{sidecar}");
    assert!(sidecar.contains("### Comment abcdef12"), "{sidecar}");
    assert!(!sidecar.contains("\npage_id:"), "{sidecar}");
    assert!(!sidecar.contains("\npage_title:"), "{sidecar}");
    assert!(!sidecar.contains("\nsource:"), "{sidecar}");
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("location=footer"), "{requests:#?}");
}

#[tokio::test]
async fn comments_export_inline_writes_no_page_section() {
    let workspace = crate::filesystem::TempWorkspace::new("export-inline-comments-sidecar");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            inline_comments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            empty_comments_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export inline comments");

    let requests = server.requests();
    server.join();
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    assert!(sidecar.contains("## Inline comments"), "{sidecar}");
    assert!(!sidecar.contains("## Page comments"), "{sidecar}");
    assert!(sidecar.contains("> marked **excerpt**"), "{sidecar}");
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("location=inline"), "{requests:#?}");
}

#[tokio::test]
async fn comments_export_none_writes_no_sidecar_file() {
    let workspace = crate::filesystem::TempWorkspace::new("export-no-comments-sidecar");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        comments_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "none".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export page without comments");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 1);
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
}

#[tokio::test]
async fn comments_export_fetch_failure_keeps_page_without_sidecar() {
    let workspace = crate::filesystem::TempWorkspace::new("export-comments-fetch-failure");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 500 Internal Server Error",
            &[("content-type", "text/plain")],
            "comment service failed",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export page despite optional comment failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert!(
        workspace
            .read("TEAM/My Page.md")
            .contains("marked **excerpt**")
    );
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("location=inline"), "{requests:#?}");
}

#[tokio::test]
async fn comments_export_reply_failure_keeps_page_without_sidecar() {
    let workspace = crate::filesystem::TempWorkspace::new("export-comments-reply-failure");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            inline_comments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 500 Internal Server Error",
            &[("content-type", "text/plain")],
            "reply service failed",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export page despite optional reply failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert!(
        workspace
            .read("TEAM/My Page.md")
            .contains("marked **excerpt**")
    );
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
    assert_eq!(requests.len(), 3);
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

fn comments_page_body() -> &'static str {
    r#"{
        "id": "123",
        "title": "My Page",
        "type": "page",
        "space": {"key": "TEAM", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p><span class=\"inline-comment-marker\" data-ref=\"ref-1\">marked <strong>excerpt</strong></span></p>"
            },
            "storage": {"value": ""},
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {"attachment": {"results": []}},
        "ancestors": []
    }"#
}

fn inline_comments_body() -> &'static str {
    r#"{
        "results": [
            {
                "id": "c1",
                "extensions": {
                    "inlineProperties": {"markerRef": "ref-1"},
                    "resolution": {"status": "open"}
                },
                "history": {
                    "createdBy": {"displayName": "Alice"},
                    "createdDate": "2026-04-01T10:00:00Z"
                },
                "body": {"view": {"value": "<p>nice</p>"}}
            }
        ],
        "_links": {}
    }"#
}

fn page_comments_body() -> &'static str {
    r#"{
        "results": [
            {
                "id": "p1",
                "extensions": {"resolution": {"status": "open"}},
                "history": {
                    "createdBy": {"displayName": "Bob"},
                    "createdDate": "2026-04-02T11:00:00Z"
                },
                "body": {"view": {"value": "<p>discussion body</p>"}}
            },
            {
                "id": "resolved",
                "extensions": {"resolution": {"status": "resolved"}},
                "history": {
                    "createdBy": {"displayName": "Ignored"},
                    "createdDate": "2026-04-02T12:00:00Z"
                },
                "body": {"view": {"value": "<p>resolved body</p>"}}
            }
        ],
        "_links": {}
    }"#
}

fn empty_page_comment_body() -> &'static str {
    r#"{
        "results": [
            {
                "id": "abcdef1234567",
                "extensions": {"resolution": {"status": "open"}},
                "history": {
                    "createdBy": {"displayName": "Bob"},
                    "createdDate": "2026-04-02T11:00:00Z"
                },
                "body": {"view": {"value": ""}}
            }
        ],
        "_links": {}
    }"#
}

fn empty_comments_body() -> &'static str {
    r#"{"results": [], "_links": {}}"#
}

fn comment_replies_body(body: &str, author: &str, created: &str) -> String {
    format!(
        r#"{{
        "results": [
            {{
                "id": "r1",
                "history": {{
                    "createdBy": {{"displayName": "{author}"}},
                    "createdDate": "{created}"
                }},
                "body": {{"view": {{"value": "<p>{body}</p>"}}}}
            }}
        ],
        "_links": {{}}
    }}"#
    )
}

fn page_comment_replies_body() -> &'static str {
    r#"{
        "results": [
            {
                "id": "r1",
                "history": {
                    "createdBy": {"displayName": "Carol"},
                    "createdDate": "2026-04-03T11:00:00Z"
                },
                "body": {"view": {"value": "<p>page reply one</p>"}}
            },
            {
                "id": "r2",
                "history": {
                    "createdBy": {"displayName": "Dave"},
                    "createdDate": "2026-04-03T12:00:00Z"
                },
                "body": {"view": {"value": "<p>page reply two</p>"}}
            }
        ],
        "_links": {}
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
