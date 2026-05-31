use confluence_to_markdown::markdown::{
    IncludeMacroMode, storage_body_to_markdown_with_include_mode,
};

const INCLUDE_EDITOR2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ac:structured-macro ac:name="include" ac:schema-version="1"
    ac:local-id="local-1" ac:macro-id="macro-include-1">
    <ac:parameter ac:name="">
        <ac:link><ri:page ri:content-title="Shared Reference Page"
            ri:version-at-save="1" /></ac:link>
    </ac:parameter>
</ac:structured-macro>"#;

const EXCERPT_INCLUDE_EDITOR2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ac:structured-macro ac:name="excerpt-include" ac:schema-version="1"
    ac:local-id="local-2" ac:macro-id="macro-excerpt-1">
    <ac:parameter ac:name="">
        <ac:link><ri:page ri:content-title="Source Page" /></ac:link>
    </ac:parameter>
    <ac:parameter ac:name="name">Named Excerpt</ac:parameter>
</ac:structured-macro>"#;

fn convert(html: &str, editor2: &str, mode: IncludeMacroMode) -> String {
    storage_body_to_markdown_with_include_mode(html, editor2, mode)
}

#[test]
fn include_macro_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/conversion_include_macros.rs",
    );
}

#[test]
fn include_macro_transclusion_mode() {
    let html = concat!(
        r#"<div data-macro-name="include" data-macro-id="macro-include-1">"#,
        r#"<p>fallback inline text</p></div>"#
    );

    let out = convert(html, INCLUDE_EDITOR2, IncludeMacroMode::Transclusion);

    assert_eq!(out, "![[Shared Reference Page]]");
}

#[test]
fn excerpt_include_macro_transclusion_mode() {
    let html = concat!(
        r#"<div data-macro-name="excerpt-include" data-macro-id="macro-excerpt-1">"#,
        r#"<p>resolved excerpt body</p></div>"#
    );

    let out = convert(
        html,
        EXCERPT_INCLUDE_EDITOR2,
        IncludeMacroMode::Transclusion,
    );

    assert_eq!(out, "![[Source Page]]");
}

#[test]
fn include_macro_inline_mode_keeps_expanded_body() {
    let html = concat!(
        r#"<div data-macro-name="include" data-macro-id="macro-include-1">"#,
        r#"<p>inlined content</p></div>"#
    );

    let out = convert(html, INCLUDE_EDITOR2, IncludeMacroMode::Inline);

    assert!(!out.contains("![["), "{out}");
    assert!(out.contains("inlined content"), "{out}");
}

#[test]
fn excerpt_include_inline_strips_source_page_title_panel() {
    let html = concat!(
        r#"<div class="panel conf-macro output-inline" data-macro-name="excerpt-include""#,
        r#" data-macro-id="macro-excerpt-1">"#,
        r#"<div class="panelHeader"><b>Source Page</b></div>"#,
        r#"<div class="panelContent"><table><tr><td>body cell</td></tr></table></div>"#,
        r#"</div>"#
    );

    let out = convert(html, EXCERPT_INCLUDE_EDITOR2, IncludeMacroMode::Inline);

    assert!(!out.contains("Source Page"), "{out}");
    assert!(!out.contains("panelHeader"), "{out}");
    assert!(!out.contains("panelContent"), "{out}");
    assert!(out.contains("body cell"), "{out}");
}

#[test]
fn excerpt_include_inline_keeps_body_when_no_panel() {
    let html = concat!(
        r#"<span class="conf-macro output-inline" data-macro-name="excerpt-include""#,
        r#" data-macro-id="macro-excerpt-1">actual excerpt body</span>"#
    );

    let out = convert(html, EXCERPT_INCLUDE_EDITOR2, IncludeMacroMode::Inline);

    assert!(out.contains("actual excerpt body"), "{out}");
    assert!(!out.contains("![["), "{out}");
}

#[test]
fn include_macro_transclusion_falls_back_when_target_unresolvable() {
    let html = concat!(
        r#"<div data-macro-name="include" data-macro-id="missing-id">"#,
        r#"<p>inlined content</p></div>"#
    );

    let out = convert(html, INCLUDE_EDITOR2, IncludeMacroMode::Transclusion);

    assert!(!out.contains("![["), "{out}");
    assert!(out.contains("inlined content"), "{out}");
}
