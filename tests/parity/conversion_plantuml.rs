use confluence_to_markdown::markdown::{
    IncludeMacroMode, storage_body_to_markdown, storage_body_to_markdown_with_context,
};

fn convert_with_sources(html: &str, editor2: &str, body_storage: &str) -> String {
    storage_body_to_markdown_with_context(html, editor2, body_storage, IncludeMacroMode::Inline)
}

#[test]
fn plantuml_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/conversion_plantuml.rs");
}

#[test]
fn pre_with_startuml_uses_plantuml_fence() {
    let html = concat!(
        r#"<pre data-syntaxhighlighter-params="brush: java; gutter: false">"#,
        "@startuml\nA -> B\n@enduml</pre>"
    );

    let out = storage_body_to_markdown(html);

    assert!(out.contains("```plantuml"), "{out}");
    assert!(!out.contains("```java"), "{out}");
}

#[test]
fn pre_without_startuml_keeps_original_language() {
    let html = concat!(
        r#"<pre data-syntaxhighlighter-params="brush: java; gutter: false">"#,
        "public class Foo {}</pre>"
    );

    let out = storage_body_to_markdown(html);

    assert!(out.contains("```java"), "{out}");
    assert!(!out.contains("```plantuml"), "{out}");
}

#[test]
fn pre_empty_text_returns_empty() {
    assert_eq!(storage_body_to_markdown("<pre></pre>"), "");
}

#[test]
fn pre_no_language_with_startuml_uses_plantuml_fence() {
    let out = storage_body_to_markdown("<pre>@startuml\nBob -> Alice\n@enduml</pre>");

    assert!(out.contains("```plantuml"), "{out}");
}

#[test]
fn plantuml_cloud_editor2_macro_converts_to_fence() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="plantuml" ac:schema-version="1" ac:macro-id="test-macro-id-123">"#,
        r#"<ac:parameter ac:name="fileName">plantuml_test</ac:parameter>"#,
        r#"<ac:plain-text-body><![CDATA[{"umlDefinition":"@startuml\nAlice -> Bob: Hello\n@enduml"}]]></ac:plain-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let html = r#"<div data-macro-name="plantuml" data-macro-id="test-macro-id-123"></div>"#;

    let out = convert_with_sources(html, editor2, "");

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("@startuml"), "{out}");
    assert!(out.contains("Alice -> Bob: Hello"), "{out}");
    assert!(out.contains("@enduml"), "{out}");
}

#[test]
fn plantuml_server_storage_macro_converts_to_fence() {
    let body_storage = concat!(
        r#"<ac:structured-macro ac:name="plantuml">"#,
        r#"<ac:plain-text-body><![CDATA[@startuml"#,
        "\nAlice -> Bob: Hello\n@enduml",
        r#"]]></ac:plain-text-body></ac:structured-macro>"#
    );
    let html = r#"<span class="plantuml-svg-image" data-macro-name="plantuml"></span>"#;

    let out = convert_with_sources(html, "", body_storage);

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("Alice -> Bob: Hello"), "{out}");
}

#[test]
fn plantuml_server_multiple_diagrams_match_by_position() {
    let body_storage = concat!(
        r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
        "<![CDATA[@startuml\nAlice -> Bob: First\n@enduml]]>",
        r#"</ac:plain-text-body></ac:structured-macro>"#,
        "<p>Some text between diagrams</p>",
        r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
        "<![CDATA[@startuml\nBob -> Carol: Second\n@enduml]]>",
        r#"</ac:plain-text-body></ac:structured-macro>"#
    );
    let html = concat!(
        r#"<span data-macro-name="plantuml"></span>"#,
        r#"<span data-macro-name="plantuml"></span>"#
    );

    let out = convert_with_sources(html, "", body_storage);

    assert!(out.contains("Alice -> Bob: First"), "{out}");
    assert!(out.contains("Bob -> Carol: Second"), "{out}");
}

#[test]
fn plantuml_no_source_available_emits_comment() {
    let out = convert_with_sources(r#"<div data-macro-name="plantuml"></div>"#, "", "");

    assert!(out.contains("PlantUML diagram"), "{out}");
    assert!(out.contains("source not found"), "{out}");
}

#[test]
fn plantuml_complex_editor2_diagram_converts_to_fence() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="plantuml" ac:macro-id="complex-macro-id">"#,
        r#"<ac:plain-text-body><![CDATA[{"umlDefinition":"@startuml\nskinparam backgroundColor white\ntitle Test Diagram\n\n|Actor|\nstart\n:Action 1;\n:Action 2;\nstop\n@enduml"}]]></ac:plain-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let html = r#"<div data-macro-name="plantuml" data-macro-id="complex-macro-id"></div>"#;

    let out = convert_with_sources(html, editor2, "");

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("skinparam backgroundColor white"), "{out}");
    assert!(out.contains("title Test Diagram"), "{out}");
    assert!(out.contains("@enduml"), "{out}");
}

#[test]
fn plantuml_editor2_miss_falls_back_to_storage() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="plantuml" ac:macro-id="different-id">"#,
        r#"<ac:plain-text-body><![CDATA[{"umlDefinition":"@startuml\nwrong\n@enduml"}]]></ac:plain-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let body_storage = concat!(
        r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
        "<![CDATA[@startuml\nCorrect from storage\n@enduml]]>",
        r#"</ac:plain-text-body></ac:structured-macro>"#
    );
    let html = r#"<div data-macro-name="plantuml" data-macro-id="nonexistent-id"></div>"#;

    let out = convert_with_sources(html, editor2, body_storage);

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("Correct from storage"), "{out}");
    assert!(!out.contains("wrong"), "{out}");
}

#[test]
fn plantuml_invalid_json_falls_back_to_storage() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="plantuml" ac:macro-id="json-error-id">"#,
        r#"<ac:plain-text-body><![CDATA[{invalid json}]]></ac:plain-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let body_storage = concat!(
        r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
        "<![CDATA[@startuml\nFallback content\n@enduml]]>",
        r#"</ac:plain-text-body></ac:structured-macro>"#
    );
    let html = r#"<div data-macro-name="plantuml" data-macro-id="json-error-id"></div>"#;

    let out = convert_with_sources(html, editor2, body_storage);

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("Fallback content"), "{out}");
}

#[test]
fn plantuml_span_macro_dispatches_to_converter() {
    let body_storage = concat!(
        r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
        "<![CDATA[@startuml\nAlice -> Bob: Hello\n@enduml]]>",
        r#"</ac:plain-text-body></ac:structured-macro>"#
    );
    let html = concat!(
        r#"<span class="plantuml-svg-image conf-macro output-inline" "#,
        r#"data-hasbody="true" data-macro-name="plantuml"><svg>...</svg></span>"#
    );

    let out = convert_with_sources(html, "", body_storage);

    assert!(out.contains("```plantuml"), "{out}");
    assert!(out.contains("@startuml"), "{out}");
}
