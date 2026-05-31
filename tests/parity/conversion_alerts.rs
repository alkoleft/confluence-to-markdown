use confluence_to_markdown::markdown::storage_body_to_markdown_with_editor2;

fn convert(html: &str) -> String {
    storage_body_to_markdown_with_editor2(html, "")
}

#[test]
fn alert_conversion_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/conversion_alerts.rs");
}

#[test]
fn panel_renders_as_note_alert_outside_table() {
    let out = convert(r#"<div data-macro-name="panel"><p>body text</p></div>"#);

    assert!(out.contains("> [!NOTE]"));
    assert!(out.contains("body text"));
}

#[test]
fn warning_renders_as_caution_alert_outside_table() {
    let out = convert(r#"<div data-macro-name="warning"><p>danger</p></div>"#);

    assert!(out.contains("> [!CAUTION]"));
}

#[test]
fn alerts_inside_table_cells_emit_emoji_without_blockquote() {
    let cases = [
        ("panel", "\u{1f4dd}", "Klinische Abteilung"),
        ("info", "\u{2757}", "info text"),
        ("warning", "\u{1f6d1}", "danger"),
        ("tip", "\u{1f4a1}", "helpful"),
        ("note", "\u{26a0}\u{fe0f}", "watch out"),
    ];

    for (macro_name, emoji, text) in cases {
        let html = format!(
            r#"<table><tr><td><div data-macro-name="{macro_name}"><p>{text}</p></div></td></tr></table>"#
        );

        let out = convert(&html);

        assert!(!out.contains("[!"), "{macro_name}: {out}");
        assert!(
            out.contains(&format!("{emoji} {text}")),
            "{macro_name}: {out}"
        );
    }
}

#[test]
fn panel_inside_header_cell_emits_emoji_without_blockquote() {
    let out = convert(
        r#"<table><tr><th><div data-macro-name="panel"><p>header note</p></div></th></tr></table>"#,
    );

    assert!(!out.contains("[!NOTE]"));
    assert!(out.contains("\u{1f4dd} header note"));
}

#[test]
fn custom_panel_icon_text_is_used_inside_table_cell() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="panel" ac:macro-id="abc-1">"#,
        r#"<ac:parameter ac:name="panelIconId">1f6e0</ac:parameter>"#,
        r#"<ac:parameter ac:name="panelIcon">:tools:</ac:parameter>"#,
        r#"<ac:parameter ac:name="panelIconText">"#,
        "\u{1f6e0}\u{fe0f}",
        r#"</ac:parameter>"#,
        r#"<ac:rich-text-body><p>Klinische Abteilung</p></ac:rich-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let html = r#"<table><tr><td><div data-macro-name="panel" data-macro-id="abc-1"><p>Klinische Abteilung</p></div></td></tr></table>"#;

    let out = storage_body_to_markdown_with_editor2(html, editor2);

    assert!(out.contains("\u{1f6e0}\u{fe0f} Klinische Abteilung"));
    assert!(!out.contains("\u{1f4dd}"));
}

#[test]
fn custom_panel_icon_id_is_decoded_when_text_is_absent() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="panel" ac:macro-id="abc-2">"#,
        r#"<ac:parameter ac:name="panelIconId">1f6e0</ac:parameter>"#,
        r#"<ac:rich-text-body><p>x</p></ac:rich-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let html = r#"<table><tr><td><div data-macro-name="panel" data-macro-id="abc-2"><p>x</p></div></td></tr></table>"#;

    let out = storage_body_to_markdown_with_editor2(html, editor2);

    assert!(out.contains("\u{1f6e0} x"));
}

#[test]
fn panel_without_custom_icon_falls_back_to_default() {
    let editor2 = concat!(
        r#"<ac:structured-macro ac:name="panel" ac:macro-id="plain-1">"#,
        r#"<ac:rich-text-body><p>plain</p></ac:rich-text-body>"#,
        r#"</ac:structured-macro>"#
    );
    let html = r#"<table><tr><td><div data-macro-name="panel" data-macro-id="plain-1"><p>plain</p></div></td></tr></table>"#;

    let out = storage_body_to_markdown_with_editor2(html, editor2);

    assert!(out.contains("\u{1f4dd} plain"));
}

#[test]
fn unknown_macro_id_falls_back_to_default() {
    let html = r#"<table><tr><td><div data-macro-name="panel" data-macro-id="missing"><p>y</p></div></td></tr></table>"#;

    let out = convert(html);

    assert!(out.contains("\u{1f4dd} y"));
}
