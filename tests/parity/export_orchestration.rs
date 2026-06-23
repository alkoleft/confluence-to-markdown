use confluence_to_markdown::config::AppConfig;
use confluence_to_markdown::confluence::ConfluenceClient;
use confluence_to_markdown::export::{ExportScope, export, export_with_logger};
use confluence_to_markdown::logging::setup_logging;

use crate::http::{MockHttpResponse, MockHttpServer};

#[test]
fn export_orchestration_harness_is_available() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/export_orchestration.rs",
    );
}

#[tokio::test]
async fn pages_with_descendants_recursively_fetches_self_hosted_child_pages() {
    let workspace = crate::filesystem::TempWorkspace::new("export-self-hosted-child-pages");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_body("100", "Root Page", "<p>Root body</p>"),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_list_body(&[page_body("101", "Child Page", "<p>Child body</p>")]),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_list_body(&[page_body(
                "102",
                "Grandchild Page",
                "<p>Grandchild body</p>",
            )]),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_list_body(&[]),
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
        ExportScope::PagesWithDescendants(vec![format!(
            "{base_url}/spaces/TS/pages/100/Root+Page"
        )]),
    )
    .await
    .expect("export page tree");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 3);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(
        requests[1].starts_with("GET /rest/api/content/100/child/page?"),
        "{requests:?}"
    );
    assert!(
        requests[2].starts_with("GET /rest/api/content/101/child/page?"),
        "{requests:?}"
    );
    assert!(
        requests[3].starts_with("GET /rest/api/content/102/child/page?"),
        "{requests:?}"
    );
    assert!(workspace.read("TS/Root Page.md").contains("Root body"));
    assert!(workspace.read("TS/Child Page.md").contains("Child body"));
    assert!(
        workspace
            .read("TS/Grandchild Page.md")
            .contains("Grandchild body")
    );
}

#[tokio::test]
async fn pages_with_descendants_skips_inaccessible_child_page_listing() {
    let workspace = crate::filesystem::TempWorkspace::new("export-inaccessible-child-pages");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_body("100", "Root Page", "<p>Root body</p>"),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &page_list_body(&[page_body("101", "Child Page", "<p>Child body</p>")]),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 401 Unauthorized",
            &[("content-type", "application/json")],
            r#"{"message":"Unauthorized"}"#,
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
        ExportScope::PagesWithDescendants(vec![format!(
            "{base_url}/spaces/TS/pages/100/Root+Page"
        )]),
    )
    .await
    .expect("export accessible part of page tree");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 2);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3);
    assert!(
        requests[2].starts_with("GET /rest/api/content/101/child/page?"),
        "{requests:?}"
    );
    assert!(workspace.read("TS/Root Page.md").contains("Root body"));
    assert!(workspace.read("TS/Child Page.md").contains("Child body"));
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
async fn referenced_drawio_export_embeds_preview_before_source_link() {
    let workspace = crate::filesystem::TempWorkspace::new("export-referenced-drawio");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>raw drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "preview bytes",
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
    .expect("export page with drawio");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3);
    assert!(
        requests[1].starts_with("/GET /download/attachments/347766919/Process.drawio")
            || requests[1].starts_with("GET /download/attachments/347766919/Process.drawio"),
        "{requests:?}"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown
            .contains("![draw.io preview](../Team%20Space/attachments/process-preview.drawio.png)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("[draw.io source](../Team%20Space/attachments/process-source.drawio)"),
        "{markdown}"
    );
    assert!(
        markdown.find("![draw.io preview]").expect("preview")
            < markdown.find("[draw.io source]").expect("source link"),
        "{markdown}"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.path("Team Space/attachments/process-source.drawio"))
            .expect("read drawio source"),
        "<mxfile><diagram>raw drawio</diagram></mxfile>"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/process-preview.drawio.png"))
            .expect("read drawio preview"),
        b"preview bytes"
    );
}

#[tokio::test]
async fn drawio_export_renders_file_links_without_mermaid_from_source_content() {
    let workspace = crate::filesystem::TempWorkspace::new("export-drawio-no-mermaid");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            r#"<mxfile><UserObject mermaidData='{"data":"graph TB\nA --> B"}' /></mxfile>"#,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "preview bytes",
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
    .expect("export page with drawio");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3);
    let markdown = workspace.read("TS/Test Page.md");
    assert!(!markdown.contains("```mermaid"), "{markdown}");
    assert!(
        markdown
            .contains("![draw.io preview](../Team%20Space/attachments/process-preview.drawio.png)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("[draw.io source](../Team%20Space/attachments/process-source.drawio)"),
        "{markdown}"
    );
}

#[tokio::test]
async fn disabled_drawio_export_does_not_download_or_lock_attachments() {
    let workspace = crate::filesystem::TempWorkspace::new("export-disabled-drawio");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        drawio_page_body(),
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
    .expect("export page with drawio disabled");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(
        requests.len(),
        1,
        "disabled mode must not download draw.io attachments"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(markdown.contains("Before"), "{markdown}");
    assert!(markdown.contains("After"), "{markdown}");
    assert!(!markdown.contains("draw.io source"), "{markdown}");
    assert!(
        !workspace
            .path("Team Space/attachments/process-source.drawio")
            .exists(),
        "disabled mode must not write draw.io source attachments"
    );
    assert!(
        !workspace
            .path("Team Space/attachments/process-preview.drawio.png")
            .exists(),
        "disabled mode must not write draw.io preview attachments"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]
            .as_object()
            .expect("attachments object")
            .len(),
        0,
        "disabled mode records the page but no draw.io attachment lock entries"
    );
}

#[tokio::test]
async fn referenced_drawio_export_matches_source_and_preview_by_diagram_name_without_metadata() {
    let workspace = crate::filesystem::TempWorkspace::new("export-drawio-name-only-attachments");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_without_embedded_attachments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_name_only_attachment_list_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/octet-stream")],
            "<mxfile><diagram>raw drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/octet-stream")],
            "preview bytes",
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
    .expect("export page with drawio attachments matched by name");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(
        requests[1].starts_with("GET /rest/api/content/347766919/child/attachment?"),
        "{requests:?}"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("![draw.io preview](../Team%20Space/attachments/process-preview.png)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("[draw.io source](../Team%20Space/attachments/process-source)"),
        "{markdown}"
    );
    assert!(
        markdown.find("![draw.io preview]").expect("preview")
            < markdown.find("[draw.io source]").expect("source link"),
        "{markdown}"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.path("Team Space/attachments/process-source"))
            .expect("read drawio source"),
        "<mxfile><diagram>raw drawio</diagram></mxfile>"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/process-preview.png"))
            .expect("read drawio preview"),
        b"preview bytes"
    );
}

#[tokio::test]
async fn drawio_export_writes_debug_diagnostics_to_logger() {
    let workspace = crate::filesystem::TempWorkspace::new("export-drawio-logging");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_without_embedded_attachments_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_name_only_attachment_list_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/octet-stream")],
            "<mxfile><diagram>raw drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/octet-stream")],
            "preview bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let mut logger =
        setup_logging("DEBUG", Some(&workspace.path("cme.log"))).expect("setup logger");

    let stats = export_with_logger(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
        &mut logger,
    )
    .await
    .expect("export page with drawio logging");

    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    let log = workspace.read("cme.log");
    assert!(
        log.contains("page 'Test Page' has draw.io macro; diagram_names=[Business Process]"),
        "{log}"
    );
    assert!(
        log.contains("selected draw.io source attachment 'Business Process'"),
        "{log}"
    );
    assert!(
        log.contains("selected draw.io preview attachment 'Business Process.png'"),
        "{log}"
    );
    assert!(
        log.contains("rendered draw.io diagram 'Business Process' as source-link"),
        "{log}"
    );
}

#[tokio::test]
async fn referenced_drawio_export_matches_real_server_shape_without_comment_dependency() {
    let workspace = crate::filesystem::TempWorkspace::new("export-drawio-real-server-shape");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_cyrillic_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_real_server_attachment_list_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "preview bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>raw drawio</diagram></mxfile>",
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
            "{base_url}/spaces/PRAAZL/pages/824326516/Test+Page"
        )]),
    )
    .await
    .expect("export page with real drawio attachment shape");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    let markdown = workspace.read("PRAAZL/Test Page.md");
    assert!(
        markdown.contains("![draw.io preview](../Team%20Space/attachments/840419804.png)"),
        "{markdown}"
    );
    assert!(
        markdown.contains("[draw.io source](../Team%20Space/attachments/840419803.drawio)"),
        "{markdown}"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.path("Team Space/attachments/840419803.drawio"))
            .expect("read drawio source"),
        "<mxfile><diagram>raw drawio</diagram></mxfile>"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/840419804.png"))
            .expect("read drawio preview"),
        b"preview bytes"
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

#[tokio::test]
async fn changed_comment_sidecar_rerun_rewrites_sidecar_and_lockfile_fingerprint() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-changed");
    let changed_inline_comments = inline_comments_body().replace("nice", "changed nice");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_inline_comments,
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let first_fingerprint = read_lockfile(&workspace)["orgs"][base_url.as_str()]["spaces"]["TEAM"]
        ["pages"]["123"]["companion_artifacts"]["comments"]["fingerprint"]
        .clone();
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun changed comments");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    assert!(sidecar.contains("changed nice"), "{sidecar}");
    let lockfile = read_lockfile(&workspace);
    assert_ne!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["fingerprint"],
        first_fingerprint
    );
}

#[tokio::test]
async fn missing_comment_sidecar_rerun_rewrites_sidecar() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-missing");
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    std::fs::remove_file(workspace.path("TEAM/My Page.comments.md")).expect("remove sidecar");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun missing comments sidecar");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    assert!(workspace.read("TEAM/My Page.comments.md").contains("nice"));
}

#[tokio::test]
async fn unchanged_comment_sidecar_rerun_keeps_existing_sidecar_file() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-unchanged");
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let sidecar_path = workspace.path("TEAM/My Page.comments.md");
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    make_readonly(&sidecar_path);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun unchanged comments");

    make_writable(&sidecar_path);
    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    assert_eq!(workspace.read("TEAM/My Page.comments.md"), sidecar);
}

#[tokio::test]
async fn comment_sidecar_mode_and_path_change_writes_new_sidecar_and_cleans_old_path() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-moved-mode");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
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
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    config.export.comments_export = "footer".to_string();
    config.export.page_path = "{space_key}/{page_title}/index.md".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun moved comment sidecar");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
    let sidecar = workspace.read("TEAM/My Page/index.comments.md");
    assert!(sidecar.contains("## Page comments"), "{sidecar}");
    assert!(!sidecar.contains("## Inline comments"), "{sidecar}");
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["kind"],
        "comments:footer"
    );
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["path"],
        "TEAM/My Page/index.comments.md"
    );
}

#[tokio::test]
async fn normalized_recorded_comment_sidecar_path_does_not_delete_current_output() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-normalized-comment-path");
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let sidecar = workspace.read("TEAM/My Page.comments.md");
    let lockfile_text = workspace
        .read(".confluence-markdown-exporter.lock")
        .replace(
            r#""path": "TEAM/My Page.comments.md""#,
            r#""path": "TEAM/./My Page.comments.md""#,
        );
    workspace.write(".confluence-markdown-exporter.lock", &lockfile_text);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun comments export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    assert_eq!(workspace.read("TEAM/My Page.comments.md"), sidecar);
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["path"],
        "TEAM/My Page.comments.md"
    );
}

#[tokio::test]
async fn disabled_comment_export_rerun_cleans_recorded_sidecar_and_artifact_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-disabled-clean");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    config.export.comments_export = "none".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun comments disabled");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
    let lockfile = read_lockfile(&workspace);
    assert!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]
            ["companion_artifacts"]["comments"]
            .is_null()
    );
}

#[tokio::test]
async fn disabled_comment_export_with_cleanup_disabled_keeps_sidecar_and_artifact_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-disabled-keep");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    config.export.comments_export = "none".to_string();
    config.export.cleanup_stale = false;
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun comments disabled with cleanup off");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(workspace.path("TEAM/My Page.comments.md").exists());
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["path"],
        "TEAM/My Page.comments.md"
    );
}

#[tokio::test]
async fn stale_comment_sidecar_cleanup_failure_preserves_prior_lockfile_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-clean-fail");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.comments_export = "inline".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let sidecar_path = workspace.path("TEAM/My Page.comments.md");
    std::fs::remove_file(&sidecar_path).expect("remove sidecar file");
    std::fs::create_dir_all(&sidecar_path).expect("block sidecar cleanup with directory");
    config.export.comments_export = "none".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun reports aggregate failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 4);
    assert!(sidecar_path.is_dir());
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["path"],
        "TEAM/My Page.comments.md"
    );
}

#[tokio::test]
async fn now_empty_comment_sidecar_rerun_cleans_recorded_sidecar() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-comments-empty-clean");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun empty comments");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 5);
    assert!(!workspace.path("TEAM/My Page.comments.md").exists());
    let lockfile = read_lockfile(&workspace);
    assert!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]
            ["companion_artifacts"]["comments"]
            .is_null()
    );
}

fn page_body(id: &str, title: &str, storage: &str) -> String {
    format!(
        r#"{{
        "id": "{id}",
        "title": "{title}",
        "type": "page",
        "space": {{"key": "TS", "name": "Team Space"}},
        "body": {{"storage": {{"value": "{storage}"}}}},
        "version": {{"number": 1}},
        "ancestors": []
    }}"#
    )
}

fn page_list_body(pages: &[String]) -> String {
    format!(r#"{{"results": [{}]}}"#, pages.join(","))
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

fn drawio_page_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p>Before</p><div data-macro-name=\"drawio\" data-macro-id=\"drawio-1\"></div><p>After</p>"
            },
            "storage": {
                "value": "<ac:structured-macro ac:name=\"drawio\" ac:macro-id=\"drawio-1\"><ac:parameter ac:name=\"diagramName\">Process.drawio</ac:parameter></ac:structured-macro>"
            },
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "children": {
            "attachment": {
                "results": [
                    {
                        "id": "drawio-source",
                        "title": "Process.drawio",
                        "version": {"number": 2},
                        "extensions": {
                            "fileId": "process-source",
                            "mediaType": "application/vnd.jgraph.mxfile",
                            "comment": "draw.io diagram"
                        },
                        "_links": {
                            "download": "/download/attachments/347766919/Process.drawio?version=2&api=v2"
                        }
                    },
                    {
                        "id": "drawio-preview",
                        "title": "Process.drawio.png",
                        "version": {"number": 2},
                        "extensions": {
                            "fileId": "process-preview",
                            "mediaType": "image/png",
                            "comment": "draw.io preview"
                        },
                        "_links": {
                            "download": "/download/attachments/347766919/Process.drawio.png?version=2&api=v2"
                        }
                    }
                ]
            }
        },
        "ancestors": []
    }"#
}

fn drawio_page_body_with_source_version(version: u64) -> String {
    drawio_page_body()
        .replacen(
            r#""version": {"number": 2}"#,
            &format!(r#""version": {{"number": {version}}}"#),
            1,
        )
        .replacen(
            "Process.drawio?version=2",
            &format!("Process.drawio?version={version}"),
            1,
        )
}

fn drawio_page_without_embedded_attachments_body() -> &'static str {
    r#"{
        "id": "347766919",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TS", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p>Before</p><div data-macro-name=\"drawio\" data-macro-id=\"drawio-1\"></div><p>After</p>"
            },
            "storage": {
                "value": "<ac:structured-macro ac:name=\"drawio\" ac:macro-id=\"drawio-1\"><ac:parameter ac:name=\"diagramName\">Business Process</ac:parameter></ac:structured-macro>"
            },
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "ancestors": []
    }"#
}

fn drawio_name_only_attachment_list_body() -> &'static str {
    r#"{
        "limit": 100,
        "results": [
            {
                "id": "drawio-source",
                "title": "Business Process",
                "version": {"number": 2},
                "extensions": {"fileId": "process-source"},
                "_links": {
                    "download": "/download/attachments/347766919/Business%20Process?version=2&api=v2"
                }
            },
            {
                "id": "drawio-preview",
                "title": "Business Process.png",
                "version": {"number": 2},
                "extensions": {"fileId": "process-preview"},
                "_links": {
                    "download": "/download/attachments/347766919/Business%20Process.png?version=2&api=v2"
                }
            }
        ]
    }"#
}

fn drawio_cyrillic_page_body() -> &'static str {
    r#"{
        "id": "824326516",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "PRAAZL", "name": "Team Space"},
        "body": {
            "view": {
                "value": "<p>Before</p><div data-macro-name=\"drawio\" data-macro-id=\"drawio-1\"></div><p>After</p>"
            },
            "storage": {
                "value": "<ac:structured-macro ac:name=\"drawio\" ac:macro-id=\"drawio-1\"><ac:parameter ac:name=\"diagramName\">Точки МТ</ac:parameter></ac:structured-macro>"
            },
            "export_view": {"value": ""},
            "editor2": {"value": ""}
        },
        "version": {"number": 1},
        "ancestors": []
    }"#
}

fn drawio_real_server_attachment_list_body() -> &'static str {
    r#"{
        "limit": 100,
        "results": [
            {
                "id": "840419804",
                "type": "attachment",
                "status": "current",
                "title": "Точки МТ.png",
                "version": {"number": 6},
                "metadata": {
                    "comment": "not a draw.io marker",
                    "mediaType": "image/png"
                },
                "extensions": {
                    "mediaType": "image/png",
                    "fileSize": 120779,
                    "comment": "not a draw.io marker"
                },
                "_links": {
                    "download": "/download/attachments/824326516/%D0%A2%D0%BE%D1%87%D0%BA%D0%B8%20%D0%9C%D0%A2.png?version=6&modificationDate=1779266019164&api=v2"
                }
            },
            {
                "id": "840419803",
                "type": "attachment",
                "status": "current",
                "title": "Точки МТ",
                "version": {"number": 6},
                "metadata": {
                    "comment": "not a draw.io marker",
                    "mediaType": "application/vnd.jgraph.mxfile"
                },
                "extensions": {
                    "mediaType": "application/vnd.jgraph.mxfile",
                    "fileSize": 9161,
                    "comment": "not a draw.io marker"
                },
                "_links": {
                    "download": "/download/attachments/824326516/%D0%A2%D0%BE%D1%87%D0%BA%D0%B8%20%D0%9C%D0%A2?version=6&modificationDate=1779266019086&api=v2"
                }
            }
        ]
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
async fn unchanged_page_rerun_refreshes_missing_attachment_without_rewriting_markdown() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-missing-attachment-only");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "refreshed bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let markdown_path = workspace.path("TS/Test Page.md");
    let attachment_path =
        workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4");
    std::fs::remove_file(&attachment_path).expect("remove attachment for rerun");
    make_readonly(&markdown_path);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun export");

    make_writable(&markdown_path);
    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert_eq!(
        std::fs::read(&attachment_path).expect("read refreshed attachment"),
        b"refreshed bytes"
    );
}

#[tokio::test]
async fn unchanged_page_rerun_downloads_changed_attachment_without_rewriting_markdown() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-changed-attachment-only");
    let changed_attachment = attachment_link_page_body_with_attachment_version(4);
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_attachment,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "changed bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let markdown_path = workspace.path("TS/Test Page.md");
    make_readonly(&markdown_path);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun export");

    make_writable(&markdown_path);
    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("read changed attachment"),
        b"changed bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["version"],
        4
    );
}

#[tokio::test]
async fn unknown_attachment_version_is_downloaded_on_each_rerun() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-unknown-attachment");
    let unknown_attachment = attachment_link_page_body_with_unknown_attachment_version();
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &unknown_attachment,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first unknown bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &unknown_attachment,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "second unknown bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun unknown attachment");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("read unknown attachment"),
        b"second unknown bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["version_known"],
        false
    );
}

#[tokio::test]
async fn normalized_recorded_attachment_path_does_not_delete_current_output() {
    let workspace =
        crate::filesystem::TempWorkspace::new("export-rerun-normalized-attachment-path");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    workspace.write(
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
        "existing bytes",
    );
    let mut lockfile = read_lockfile(&workspace);
    lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
        ["path"] =
        serde_json::json!("Team Space/./attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4");
    workspace.write(
        ".confluence-markdown-exporter.lock",
        &serde_json::to_string_pretty(&lockfile).expect("serialize lockfile"),
    );

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3);
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("current attachment remains"),
        b"existing bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["path"],
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"
    );
}

#[tokio::test]
async fn moved_attachment_path_downloads_new_file_cleans_stale_and_rewrites_links() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-moved-attachment");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "moved bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    config.export.attachment_path =
        "{space_name}/attachments/{attachment_title}{attachment_extension}".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun moved attachment");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(
        !workspace
            .path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
            .exists(),
        "stale attachment path should be cleaned"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/attachments/Video Agenzia Entrate (2).mp4"))
            .expect("read moved attachment"),
        b"moved bytes"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("../Team%20Space/attachments/Video%20Agenzia%20Entrate%20(2).mp4"),
        "{markdown}"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["path"],
        "Team Space/attachments/Video Agenzia Entrate (2).mp4"
    );
}

#[tokio::test]
async fn changed_attachment_href_style_rewrites_markdown_without_downloading_attachment() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-attachment-href-style");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    config.export.attachment_href = "absolute".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3);
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains(
            "[Video Agenzia Entrate (2).mp4](/Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
        ),
        "{markdown}"
    );
}

#[tokio::test]
async fn legacy_missing_link_rendering_metadata_rewrites_changed_href_markdown() {
    let workspace = crate::filesystem::TempWorkspace::new("export-legacy-attachment-href-style");
    workspace.write(
        "TS/Test Page.md",
        "[Video Agenzia Entrate (2).mp4](../Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)",
    );
    workspace.write(
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
        "existing bytes",
    );
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(base_url.as_str()).expect("serialize base URL key");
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
                  "version": 3,
                  "version_known": true,
                  "path": "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
                  "file_id": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                  "title": "Video Agenzia Entrate (2).mp4"
                }}
              }},
              "companion_artifacts": {{}}
            }}
          }}
        }}
      }}
    }}
  }}
}}"#,
        ),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachment_href = "absolute".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1, "rerun must not download attachment");
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains(
            "[Video Agenzia Entrate (2).mp4](/Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
        ),
        "{markdown}"
    );
    assert_eq!(
        workspace.read("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"),
        "existing bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]
            ["companion_artifacts"]["rendered-links"]
            .is_object()
    );
}

#[tokio::test]
async fn legacy_missing_link_metadata_rewrites_wiki_href_with_spaced_filename() {
    let workspace = crate::filesystem::TempWorkspace::new("export-legacy-wiki-attachment-href");
    workspace.write(
        "TS/Test Page.md",
        "[Video Agenzia Entrate (2).mp4](../Team%20Space/attachments/Video%20Agenzia%20Entrate%20(2).mp4)",
    );
    workspace.write(
        "Team Space/attachments/Video Agenzia Entrate (2).mp4",
        "existing bytes",
    );
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        attachment_link_page_body(),
    );
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(base_url.as_str()).expect("serialize base URL key");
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
                  "version": 3,
                  "version_known": true,
                  "path": "Team Space/attachments/Video Agenzia Entrate (2).mp4",
                  "file_id": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                  "title": "Video Agenzia Entrate (2).mp4"
                }}
              }},
              "companion_artifacts": {{}}
            }}
          }}
        }}
      }}
    }}
  }}
}}"#,
        ),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachment_path =
        "{space_name}/attachments/{attachment_title}{attachment_extension}".to_string();
    config.export.attachment_href = "wiki".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1, "rerun must not download attachment");
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("[[Video Agenzia Entrate (2).mp4|Video Agenzia Entrate (2).mp4]]"),
        "{markdown}"
    );
}

#[tokio::test]
async fn legacy_missing_link_metadata_does_not_rewrite_unlinked_attachment_page() {
    let workspace = crate::filesystem::TempWorkspace::new("export-legacy-unlinked-attachment");
    workspace.write("TS/Test Page.md", "local markdown edit");
    workspace.write(
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
        "existing bytes",
    );
    let page_without_link = attachment_link_page_body().replace(
        r#"<p><a data-linked-resource-type=\"attachment\" data-linked-resource-id=\"88888\" data-linked-resource-default-alias=\"Video Agenzia Entrate (2).mp4\" href=\"/wiki/download/attachments/347766919/Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2\">Video Agenzia Entrate (2).mp4</a></p>"#,
        "<p>body</p>",
    );
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        &page_without_link,
    );
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(base_url.as_str()).expect("serialize base URL key");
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
                  "version": 3,
                  "version_known": true,
                  "path": "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
                  "file_id": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                  "title": "Video Agenzia Entrate (2).mp4"
                }}
              }},
              "companion_artifacts": {{}}
            }}
          }}
        }}
      }}
    }}
  }}
}}"#,
        ),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.attachments_export = "all".to_string();
    config.export.attachment_href = "absolute".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1, "rerun must not download attachment");
    assert_eq!(workspace.read("TS/Test Page.md"), "local markdown edit");
}

#[tokio::test]
async fn moved_attachment_path_with_cleanup_disabled_keeps_stale_file_and_records_new_path() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-moved-attachment-keep");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "moved bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    config.export.cleanup_stale = false;
    config.export.attachment_path =
        "{space_name}/attachments/{attachment_title}{attachment_extension}".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun moved attachment");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert!(
        workspace
            .path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
            .exists(),
        "cleanup disabled leaves stale attachment path"
    );
    assert!(
        workspace
            .path("Team Space/attachments/Video Agenzia Entrate (2).mp4")
            .exists()
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["path"],
        "Team Space/attachments/Video Agenzia Entrate (2).mp4"
    );
}

#[tokio::test]
async fn moved_attachment_cleanup_failure_preserves_prior_lockfile_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-moved-attachment-fail");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "moved bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let old_path =
        workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4");
    std::fs::remove_file(&old_path).expect("remove old attachment file");
    std::fs::create_dir_all(&old_path).expect("block stale cleanup with directory");
    config.export.attachment_path =
        "{space_name}/attachments/{attachment_title}{attachment_extension}".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun reports aggregate failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 4);
    assert!(old_path.is_dir());
    assert!(
        workspace
            .path("Team Space/attachments/Video Agenzia Entrate (2).mp4")
            .exists()
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["path"],
        "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"
    );
}

#[tokio::test]
async fn changed_drawio_source_downloads_without_rewriting_unchanged_markdown() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-changed-drawio");
    let changed_drawio = drawio_page_body_with_source_version(3);
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>first drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "preview bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_drawio,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>changed drawio</diagram></mxfile>",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let markdown_path = workspace.path("TS/Test Page.md");
    let markdown = workspace.read("TS/Test Page.md");
    make_readonly(&markdown_path);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun changed drawio");

    make_writable(&markdown_path);
    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 5);
    assert_eq!(workspace.read("TS/Test Page.md"), markdown);
    assert_eq!(
        std::fs::read_to_string(workspace.path("Team Space/attachments/process-source.drawio"))
            .expect("read changed drawio source"),
        "<mxfile><diagram>changed drawio</diagram></mxfile>"
    );
}

#[tokio::test]
async fn moved_drawio_paths_download_files_rewrite_links_and_clean_stale_outputs() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-moved-drawio");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>first drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "first preview",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/vnd.jgraph.mxfile")],
            "<mxfile><diagram>moved drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "moved preview",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    config.export.attachment_path =
        "{space_name}/drawio/{attachment_title}{attachment_extension}".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun moved drawio");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 6);
    assert!(
        !workspace
            .path("Team Space/attachments/process-source.drawio")
            .exists()
    );
    assert!(
        !workspace
            .path("Team Space/attachments/process-preview.drawio.png")
            .exists()
    );
    assert_eq!(
        std::fs::read_to_string(workspace.path("Team Space/drawio/Process.drawio"))
            .expect("read moved drawio source"),
        "<mxfile><diagram>moved drawio</diagram></mxfile>"
    );
    assert_eq!(
        std::fs::read(workspace.path("Team Space/drawio/Process.drawio.png"))
            .expect("read moved drawio preview"),
        b"moved preview"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(
        markdown.contains("../Team%20Space/drawio/Process.drawio"),
        "{markdown}"
    );
    assert!(
        markdown.contains("../Team%20Space/drawio/Process.drawio.png"),
        "{markdown}"
    );
}

#[tokio::test]
async fn legacy_drawio_mermaid_markdown_is_rewritten_once_to_file_links() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-drawio-legacy-mermaid");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        drawio_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(base_url.as_str()).expect("serialize base URL key");
    workspace.write("TS/Test Page.md", "```mermaid\ngraph TB\nA --> B\n```");
    workspace.write(
        "Team Space/attachments/process-source.drawio",
        "<mxfile><diagram>existing drawio</diagram></mxfile>",
    );
    workspace.write(
        "Team Space/attachments/process-preview.drawio.png",
        "preview",
    );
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
                "drawio-source": {{
                  "version_known": true,
                  "version": 2,
                  "path": "Team Space/attachments/process-source.drawio",
                  "file_id": "process-source",
                  "title": "Process.drawio"
                }},
                "drawio-preview": {{
                  "version_known": true,
                  "version": 2,
                  "path": "Team Space/attachments/process-preview.drawio.png",
                  "file_id": "process-preview",
                  "title": "Process.drawio.png"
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
    .expect("rerun legacy drawio page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(
        requests.len(),
        1,
        "current attachment files should not be downloaded"
    );
    let markdown = workspace.read("TS/Test Page.md");
    assert!(!markdown.contains("```mermaid"), "{markdown}");
    assert!(
        markdown.contains("[draw.io source](../Team%20Space/attachments/process-source.drawio)"),
        "{markdown}"
    );
}

#[tokio::test]
async fn skip_unchanged_false_performs_full_rerun_for_page_and_selected_outputs() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-skip-unchanged-false");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "second bytes",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.skip_unchanged = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("full rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("read rerun attachment"),
        b"second bytes"
    );
}

#[tokio::test]
async fn current_drawio_rendering_metadata_prevents_repeated_mermaid_migration() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-drawio-rendering-metadata");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/octet-stream")],
            "<mxfile><diagram>raw drawio</diagram></mxfile>",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "image/png")],
            "preview",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            drawio_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial drawio export");
    let markdown = workspace.read("TS/Test Page.md");
    let local_mermaid = format!("{markdown}\n```mermaid\ngraph TD\nLocal --> Edit\n```\n");
    workspace.write("TS/Test Page.md", &local_mermaid);

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun drawio export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 4);
    assert_eq!(workspace.read("TS/Test Page.md"), local_mermaid);
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["companion_artifacts"]
            ["drawio-rendering"]["kind"],
        "drawio:file-links"
    );
}

#[tokio::test]
async fn failed_markdown_write_preserves_prior_lockfile_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-markdown-write-fails");
    let changed_page = simple_page_body()
        .replace(
            r#""view": {"value": "<p>body</p>"}"#,
            r#""view": {"value": "<p>updated body</p>"}"#,
        )
        .replace(r#""version": {"number": 1}"#, r#""version": {"number": 2}"#);
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_page,
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let markdown_path = workspace.path("TS/Test Page.md");
    std::fs::remove_file(&markdown_path).expect("remove markdown file");
    std::fs::create_dir_all(&markdown_path).expect("block markdown write with directory");

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun reports aggregate failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 2);
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["version"],
        1
    );
}

#[tokio::test]
async fn failed_attachment_download_preserves_prior_lockfile_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-attachment-download-fails");
    let changed_attachment = attachment_link_page_body_with_attachment_version(4);
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "first bytes",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_attachment,
        ),
        MockHttpResponse::new(
            "HTTP/1.1 500 Internal Server Error",
            &[("content-type", "text/plain")],
            "download failed",
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun reports aggregate failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 4);
    assert_eq!(
        std::fs::read(
            workspace.path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
        )
        .expect("read prior attachment"),
        b"first bytes"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["attachments"]["88888"]
            ["version"],
        3
    );
}

#[tokio::test]
async fn failed_comment_sidecar_write_preserves_prior_lockfile_state() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-sidecar-write-fails");
    let changed_inline_comments = inline_comments_body().replace("nice", "changed nice");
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
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            comments_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_inline_comments,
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
    let url = format!("{base_url}/spaces/TEAM/pages/123/My+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial comments export");
    let first_fingerprint = read_lockfile(&workspace)["orgs"][base_url.as_str()]["spaces"]["TEAM"]
        ["pages"]["123"]["companion_artifacts"]["comments"]["fingerprint"]
        .clone();
    let sidecar_path = workspace.path("TEAM/My Page.comments.md");
    std::fs::remove_file(&sidecar_path).expect("remove sidecar file");
    std::fs::create_dir_all(&sidecar_path).expect("block sidecar write with directory");

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun reports aggregate failure");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 6);
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["fingerprint"],
        first_fingerprint
    );
}

#[tokio::test]
async fn unsafe_recorded_page_path_is_rejected_before_rerun_write() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-unsafe-page-path");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        simple_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(&base_url).expect("serialize base URL key");
    let outside = workspace.path("../unsafe-page.md");
    std::fs::write(&outside, "outside").expect("write outside file");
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
              "export_path": "../unsafe-page.md",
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

    let stats = export(
        &client,
        &config,
        ExportScope::Pages(vec![format!(
            "{base_url}/spaces/TS/pages/347766919/Test+Page"
        )]),
    )
    .await
    .expect("export returns aggregate stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read outside"),
        "outside"
    );
    assert!(!workspace.path("TS/Test Page.md").exists());
    let _ = std::fs::remove_file(outside);
}

#[tokio::test]
async fn unsafe_rendered_page_path_is_rejected_before_file_write() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rendered-page-path-traversal");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        simple_page_body(),
    );
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    config.export.page_path = "../{page_title}.md".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let outside = workspace.path("../Test Page.md");
    std::fs::write(&outside, "outside").expect("write outside file");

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
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read outside"),
        "outside"
    );
    let _ = std::fs::remove_file(outside);
}

#[tokio::test]
async fn unsafe_recorded_attachment_path_is_rejected_before_download_or_cleanup() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-unsafe-attachment-path");
    workspace.write("TS/Test Page.md", "stale markdown");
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
    let outside = workspace.path("../unsafe-attachment.mp4");
    std::fs::write(&outside, "outside").expect("write outside file");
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
                  "version": 3,
                  "path": "../unsafe-attachment.mp4"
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
    .expect("export returns aggregate stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(
        requests.len(),
        1,
        "unsafe recorded attachment must fail before download"
    );
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read outside"),
        "outside"
    );
    assert!(
        !workspace
            .path("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4")
            .exists()
    );
    let _ = std::fs::remove_file(outside);
}

#[tokio::test]
async fn unsafe_recorded_comment_sidecar_path_is_rejected_before_cleanup() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-unsafe-sidecar-path");
    workspace.write("TEAM/My Page.md", "stale markdown");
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
    let base_url_key = serde_json::to_string(&base_url).expect("serialize base URL key");
    let outside = workspace.path("../unsafe-sidecar.md");
    std::fs::write(&outside, "outside").expect("write outside file");
    workspace.write(
        ".confluence-markdown-exporter.lock",
        &format!(
            r#"{{
  "lockfile_version": 2,
  "last_export": "2025-01-01T00:00:00+00:00",
  "orgs": {{
    {base_url_key}: {{
      "spaces": {{
        "TEAM": {{
          "pages": {{
            "123": {{
              "title": "My Page",
              "version": 1,
              "export_path": "TEAM/My Page.md",
              "attachments": {{}},
              "companion_artifacts": {{
                "comments": {{
                  "kind": "comments:inline",
                  "path": "../unsafe-sidecar.md",
                  "fingerprint": "old"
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
        ExportScope::Pages(vec![format!("{base_url}/spaces/TEAM/pages/123/My+Page")]),
    )
    .await
    .expect("export returns aggregate stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&outside).expect("read outside"),
        "outside"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TEAM"]["pages"]["123"]["companion_artifacts"]
            ["comments"]["path"],
        "../unsafe-sidecar.md"
    );
    let _ = std::fs::remove_file(outside);
}

#[tokio::test]
async fn changed_page_version_rerun_rewrites_markdown_and_updates_lockfile() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-changed-page");
    let changed_page = simple_page_body()
        .replace(
            r#""view": {"value": "<p>body</p>"}"#,
            r#""view": {"value": "<p>updated body</p>"}"#,
        )
        .replace(r#""version": {"number": 1}"#, r#""version": {"number": 2}"#);
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            &changed_page,
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun changed page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 2);
    assert!(workspace.read("TS/Test Page.md").contains("updated body"));
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["version"],
        2
    );
}

#[tokio::test]
async fn missing_page_markdown_rerun_rewrites_output_and_keeps_lockfile_current() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-missing-markdown");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    std::fs::remove_file(workspace.path("TS/Test Page.md")).expect("remove markdown");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun missing markdown");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 2);
    assert!(workspace.read("TS/Test Page.md").contains("body"));
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["export_path"],
        "TS/Test Page.md"
    );
}

#[tokio::test]
async fn moved_page_markdown_rerun_writes_new_path_and_updates_lockfile() {
    let workspace = crate::filesystem::TempWorkspace::new("export-rerun-moved-markdown");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            simple_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");

    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    config.export.page_path = "{space_key}/{page_title}/index.md".to_string();
    let client = ConfluenceClient::new(config.clone()).expect("create rerun client");
    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("rerun moved markdown");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 2);
    assert!(workspace.read("TS/Test Page/index.md").contains("body"));
    assert!(
        !workspace.path("TS/Test Page.md").exists(),
        "moved page cleanup should remove previous Markdown path"
    );
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["export_path"],
        "TS/Test Page/index.md"
    );
}

#[tokio::test]
async fn unchanged_page_uses_lockfile_to_skip_attachment_download_and_file_write() {
    let workspace = crate::filesystem::TempWorkspace::new("export-skip-unchanged-attachments");
    let server = MockHttpServer::respond_sequence(vec![
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "video/mp4")],
            "existing attachment",
        ),
        MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_link_page_body(),
        ),
    ]);
    let mut config = AppConfig::default();
    config.export.output_path = workspace.path("");
    config.export.include_document_title = false;
    let client = ConfluenceClient::new(config.clone()).expect("create client");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TS/pages/347766919/Test+Page");
    export(&client, &config, ExportScope::Pages(vec![url.clone()]))
        .await
        .expect("initial export");
    workspace.write(
        "TS/Test Page.md",
        "local edit should survive unchanged rerun",
    );

    let stats = export(&client, &config, ExportScope::Pages(vec![url]))
        .await
        .expect("export page");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 3, "unchanged rerun must not download");
    assert_eq!(
        workspace.read("TS/Test Page.md"),
        "local edit should survive unchanged rerun"
    );
    assert_eq!(
        workspace.read("Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"),
        "existing attachment"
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

fn make_readonly(path: &std::path::Path) {
    let mut permissions = std::fs::metadata(path)
        .expect("file metadata")
        .permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(path, permissions).expect("make file read-only");
}

#[cfg(unix)]
fn make_writable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = std::fs::metadata(path)
        .expect("file metadata")
        .permissions();
    permissions.set_mode(permissions.mode() | 0o600);
    std::fs::set_permissions(path, permissions).expect("restore file permissions");
}

#[cfg(not(unix))]
#[allow(clippy::permissions_set_readonly_false)]
fn make_writable(path: &std::path::Path) {
    let mut permissions = std::fs::metadata(path)
        .expect("file metadata")
        .permissions();
    permissions.set_readonly(false);
    std::fs::set_permissions(path, permissions).expect("restore file permissions");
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

fn attachment_link_page_body_with_attachment_version(version: u64) -> String {
    attachment_link_page_body()
        .replace(
            r#""version": {"number": 3}"#,
            &format!(r#""version": {{"number": {version}}}"#),
        )
        .replace("version=3", &format!("version={version}"))
}

fn attachment_link_page_body_with_unknown_attachment_version() -> String {
    attachment_link_page_body()
        .replace(r#""version": {"number": 3},"#, "")
        .replace("version=3&", "")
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
async fn normalized_recorded_page_path_does_not_delete_current_markdown() {
    let workspace = crate::filesystem::TempWorkspace::new("export-cleanup-normalized-page-path");
    workspace.write("TS/Test Page.md", "existing markdown");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        simple_page_body(),
    );
    let base_url = server.base_url();
    let base_url_key = serde_json::to_string(base_url.as_str()).expect("serialize base URL key");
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
              "export_path": "TS/./Test Page.md",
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
    .expect("rerun export");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 0);
    assert_eq!(stats.failed, 0);
    assert_eq!(requests.len(), 1);
    assert_eq!(workspace.read("TS/Test Page.md"), "existing markdown");
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["export_path"],
        "TS/Test Page.md"
    );
}

#[tokio::test]
async fn moved_page_cleanup_failure_is_counted_in_export_stats() {
    let workspace = crate::filesystem::TempWorkspace::new("export-cleanup-moved-page-fail");
    std::fs::create_dir_all(workspace.path("TS/Old Test Page.md"))
        .expect("block moved page cleanup with directory");
    let server = MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        simple_page_body(),
    );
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
              "export_path": "TS/Old Test Page.md",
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
    .expect("export returns aggregate cleanup stats");

    let requests = server.requests();
    server.join();
    assert_eq!(stats.exported, 1);
    assert_eq!(stats.failed, 1);
    assert_eq!(requests.len(), 1);
    assert!(workspace.path("TS/Test Page.md").exists());
    assert!(workspace.path("TS/Old Test Page.md").is_dir());
    let lockfile = read_lockfile(&workspace);
    assert_eq!(
        lockfile["orgs"][base_url.as_str()]["spaces"]["TS"]["pages"]["347766919"]["export_path"],
        "TS/Old Test Page.md"
    );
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
