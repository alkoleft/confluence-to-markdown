use confluence_to_markdown::markdown::{
    extract_mermaid_data, format_drawio_markdown, format_mermaid_markdown, load_and_parse_drawio,
    load_and_parse_drawio_with_links, load_and_parse_drawio_with_preview, load_drawio_file,
    parse_mermaid_json,
};

#[test]
fn drawio_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/conversion_drawio.rs");
}

#[test]
fn load_existing_drawio_file_returns_xml_content() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-load-existing");
    let content = "<mxfile><diagram>test</diagram></mxfile>";
    workspace.write("test.drawio", content);

    let result = load_drawio_file(workspace.path("test.drawio"));

    assert_eq!(result.as_deref(), Some(content));
}

#[test]
fn load_missing_drawio_file_returns_none() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-load-missing");

    let result = load_drawio_file(workspace.path("missing.drawio"));

    assert_eq!(result, None);
}

#[test]
fn extract_valid_mermaid_data_from_user_object() {
    let xml_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<mxfile>
  <diagram>
    <mxGraphModel>
      <root>
        <UserObject mermaidData='{"data": "graph TB\n  A --> B"}' />
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>"#;

    let result = extract_mermaid_data(xml_content);

    assert!(
        result
            .as_deref()
            .is_some_and(|mermaid_data| mermaid_data.contains("graph TB")),
        "{result:?}"
    );
}

#[test]
fn extract_mermaid_data_returns_none_when_attribute_is_missing() {
    let xml_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<mxfile>
  <diagram>
    <mxGraphModel>
      <root>
        <UserObject />
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>"#;

    let result = extract_mermaid_data(xml_content);

    assert_eq!(result, None);
}

#[test]
fn extract_mermaid_data_returns_none_for_invalid_xml_without_user_object() {
    let result = extract_mermaid_data("<invalid>xml");

    assert_eq!(result, None);
}

#[test]
fn extract_mermaid_data_ignores_user_object_text_inside_comment() {
    let result =
        extract_mermaid_data(r#"<!-- <UserObject mermaidData='{"data": "graph TB"}' /> -->"#);

    assert_eq!(result, None);
}

#[test]
fn extract_mermaid_data_requires_exact_user_object_element_name() {
    let result =
        extract_mermaid_data(r#"<mxfile><UserObjectExtra mermaidData="graph TB" /></mxfile>"#);

    assert_eq!(result, None);
}

#[test]
fn extract_mermaid_data_accepts_xml_attribute_spacing_and_entities() {
    let result = extract_mermaid_data(
        r#"<mxfile><UserObject mermaidData = "graph TB&amp;flow" /></mxfile>"#,
    );

    assert_eq!(result.as_deref(), Some("graph TB&flow"));
}

#[test]
fn parse_mermaid_json_extracts_data_field() {
    let result = parse_mermaid_json(r#"{"data": "graph TB\n  A --> B"}"#);

    assert_eq!(result, "graph TB\n  A --> B");
}

#[test]
fn parse_mermaid_json_keeps_plain_diagram() {
    let diagram = "graph TB\n  A --> B";

    let result = parse_mermaid_json(diagram);

    assert_eq!(result, diagram);
}

#[test]
fn parse_mermaid_json_keeps_malformed_json() {
    let malformed = r#"{"incomplete": "#;

    let result = parse_mermaid_json(malformed);

    assert_eq!(result, malformed);
}

#[test]
fn format_mermaid_diagram_as_markdown_fence() {
    let diagram = "graph TB\n  A --> B";

    let result = format_mermaid_markdown(diagram);

    assert_eq!(result, "```mermaid\ngraph TB\n  A --> B\n```");
}

#[test]
fn format_drawio_diagram_with_preview_before_source_link() {
    let source_href = "attachments/example.drawio";

    let result = format_drawio_markdown(source_href, Some("attachments/example.drawio.png"));

    assert_eq!(
        result,
        "![draw.io preview](attachments/example.drawio.png)\n\n[draw.io source](attachments/example.drawio)"
    );
}

#[test]
fn format_drawio_diagram_skips_empty_preview() {
    let source_href = "attachments/example.drawio";

    let result = format_drawio_markdown(source_href, Some(""));

    assert_eq!(result, "[draw.io source](attachments/example.drawio)");
}

#[test]
fn load_and_parse_drawio_runs_full_pipeline() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-full-pipeline");
    let mermaid_data = r#"{"data": "graph TB\n    A[Start]\n    B[End]\n    A --> B"}"#;
    let xml_content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<mxfile>
  <diagram>
    <mxGraphModel>
      <root>
        <UserObject mermaidData='{mermaid_data}' />
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>"#
    );
    workspace.write("test.drawio", &xml_content);

    let result = load_and_parse_drawio(workspace.path("test.drawio"));

    let markdown = result.expect("drawio file should render a source link");
    assert!(!markdown.contains("```mermaid"), "{markdown}");
    assert!(!markdown.contains("A[Start]"), "{markdown}");
    assert!(markdown.contains("[draw.io source]"), "{markdown}");
}

#[test]
fn load_and_parse_drawio_returns_none_for_missing_file() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-pipeline-missing");

    let result = load_and_parse_drawio(workspace.path("missing.drawio"));

    assert_eq!(result, None);
}

#[test]
fn load_and_parse_drawio_falls_back_to_source_link_without_mermaid_data() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-pipeline-no-data");
    let xml_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<mxfile>
  <diagram>
    <mxGraphModel>
      <root>
        <mxCell />
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>"#;
    workspace.write("test.drawio", xml_content);

    let result = load_and_parse_drawio(workspace.path("test.drawio"));
    let expected = format!(
        "[draw.io source]({})",
        workspace.path("test.drawio").to_string_lossy()
    );

    assert_eq!(result.as_deref(), Some(expected.as_str()));
}

#[test]
fn load_and_parse_drawio_falls_back_to_source_link_for_invalid_xml() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-pipeline-invalid-xml");
    let xml_content = "<invalid>xml";
    workspace.write("test.drawio", xml_content);

    let result = load_and_parse_drawio(workspace.path("test.drawio"));
    let expected = format!(
        "[draw.io source]({})",
        workspace.path("test.drawio").to_string_lossy()
    );

    assert_eq!(result.as_deref(), Some(expected.as_str()));
}

#[test]
fn load_and_parse_drawio_adds_preview_before_source_link_fallback() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-pipeline-preview");
    let xml_content = "<mxfile><diagram>raw</diagram></mxfile>";
    workspace.write("test.drawio", xml_content);

    let result = load_and_parse_drawio_with_links(
        workspace.path("test.drawio"),
        Some("preview.png"),
        "source.drawio",
    );

    assert_eq!(
        result.as_deref(),
        Some("![draw.io preview](preview.png)\n\n[draw.io source](source.drawio)")
    );
}

#[test]
fn load_and_parse_drawio_keeps_preview_when_mermaid_data_exists() {
    let workspace = crate::filesystem::TempWorkspace::new("drawio-pipeline-mermaid-preview");
    let xml_content =
        r#"<mxfile><UserObject mermaidData='{"data": "graph TB\nA --> B"}' /></mxfile>"#;
    workspace.write("test.drawio", xml_content);

    let result =
        load_and_parse_drawio_with_preview(workspace.path("test.drawio"), Some("preview.png"));
    let expected = format!(
        "![draw.io preview](preview.png)\n\n[draw.io source]({})",
        workspace.path("test.drawio").to_string_lossy()
    );

    assert_eq!(result.as_deref(), Some(expected.as_str()));
}
