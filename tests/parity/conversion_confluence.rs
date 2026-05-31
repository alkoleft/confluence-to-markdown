use confluence_to_markdown::confluence::{ConfluenceRef, Page};
use confluence_to_markdown::markdown::{
    page_to_markdown, parse_image_captions, storage_body_to_markdown,
};

#[test]
fn confluence_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/conversion_confluence.rs",
    );
}

#[test]
fn bracket_notation_is_escaped_without_touching_code_or_links() {
    assert_eq!(
        storage_body_to_markdown("<p>test [R1] test</p>"),
        r"test \[R1\] test"
    );
    assert_eq!(
        storage_body_to_markdown("<p>[A1] and [B2]</p>"),
        r"\[A1\] and \[B2\]"
    );
    assert_eq!(storage_body_to_markdown("<code>[R1]</code>"), "`[R1]`");
    assert_eq!(
        storage_body_to_markdown(r#"<a href="https://example.com">click here</a>"#),
        "[click here](https://example.com)"
    );
}

#[test]
fn anchor_links_use_markdown_heading_slug_from_href() {
    assert_eq!(
        storage_body_to_markdown(r##"<a href="#1.-Request-Service">request service</a>"##),
        "[request service](#1-request-service)"
    );
    assert_eq!(
        storage_body_to_markdown(r##"<a href="#My-Heading">My Heading</a>"##),
        "[My Heading](#my-heading)"
    );
    assert_eq!(
        storage_body_to_markdown(r##"<a href="#2.-Setup-Steps">setup steps</a>"##),
        "[setup steps](#2-setup-steps)"
    );
}

#[test]
fn rich_confluence_spans_preserve_highlights_font_colors_and_status_badges() {
    let highlight = storage_body_to_markdown(
        r#"<p><span style="background-color: rgb(248,230,160);">hello</span></p>"#,
    );
    assert!(
        highlight.contains(r#"<mark style="background: #f8e6a0;">hello</mark>"#),
        "{highlight}"
    );

    let font =
        storage_body_to_markdown(r#"<p><span style="color: rgb(7,71,166);">blue text</span></p>"#);
    assert!(
        font.contains(r#"<font style="color: #0747a6;">blue text</font>"#),
        "{font}"
    );

    let colorid = storage_body_to_markdown(
        r#"<style>[data-colorid=abc123]{color:#ff5630}</style><p><span data-colorid="abc123">colored</span></p>"#,
    );
    assert_eq!(colorid, r#"<font style="color: #ff5630;">colored</font>"#);

    let badge = storage_body_to_markdown(
        r#"<p><span class="status-macro aui-lozenge aui-lozenge-error" data-macro-name="status">BLOCKED</span></p>"#,
    );
    assert!(
        badge.contains(r#"<mark style="background: #ffd5d2;">BLOCKED</mark>"#),
        "{badge}"
    );
}

#[test]
fn table_cell_highlight_attributes_wrap_cell_content() {
    let result = storage_body_to_markdown(
        r##"<table><tbody><tr><td data-highlight-colour="#fff0b3"><p>2</p></td></tr></tbody></table>"##,
    );
    assert!(
        result.contains(r#"<mark style="background: #fff0b3;">2</mark>"#),
        "{result}"
    );

    let default_header = storage_body_to_markdown(
        r##"<table><tbody><tr><th data-highlight-colour="#f4f5f7"><p><strong>P / S</strong></p></th></tr></tbody></table>"##,
    );
    assert!(!default_header.contains("<mark"), "{default_header}");

    let empty = storage_body_to_markdown(
        r##"<table><tbody><tr><td data-highlight-colour="#ff8f73"></td></tr></tbody></table>"##,
    );
    assert!(
        empty.contains(r#"<mark style="background: #ff8f73;">&nbsp;</mark>"#),
        "{empty}"
    );
}

#[test]
fn image_caption_metadata_is_extracted_from_storage_body() {
    let captions = parse_image_captions(
        r#"<ac:image ac:align="center"><ri:attachment ri:filename="testbild.jpeg"/><ac:caption><ac:plain-text-body><![CDATA[My Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
    );
    assert_eq!(
        captions.get("testbild.jpeg").map(String::as_str),
        Some("My Caption")
    );

    let captions = parse_image_captions(
        r#"<ac:image><ri:attachment ri:filename="photo.png"/><ac:caption><ac:plain-text-body>Plain Caption</ac:plain-text-body></ac:caption></ac:image>"#,
    );
    assert_eq!(
        captions.get("photo.png").map(String::as_str),
        Some("Plain Caption")
    );

    let captions = parse_image_captions(
        r#"<ac:image><ri:attachment ri:filename="screenshot.png"/><ac:caption><p>Dialog in VS Code to create a new branch</p></ac:caption></ac:image>"#,
    );
    assert_eq!(
        captions.get("screenshot.png").map(String::as_str),
        Some("Dialog in VS Code to create a new branch")
    );
}

#[test]
fn image_caption_metadata_handles_attributes_missing_captions_and_mixed_images() {
    let captions = parse_image_captions(
        r#"<ac:image ac:align="center" ac:width="544"><ri:attachment ri:filename="TissueMap.png" ri:version-at-save="1"/><ac:caption ac:local-id="6a5ac213-73a0"><p>Exemplary Tissue Map</p></ac:caption></ac:image>"#,
    );
    assert_eq!(
        captions.get("TissueMap.png").map(String::as_str),
        Some("Exemplary Tissue Map")
    );

    let captions = parse_image_captions(
        r#"<ac:image><ri:attachment ri:filename="no-caption.png"/></ac:image>"#,
    );
    assert!(captions.is_empty());

    let captions = parse_image_captions(
        r#"<ac:image><ri:attachment ri:filename="a.png"/><ac:caption><ac:plain-text-body><![CDATA[Caption A]]></ac:plain-text-body></ac:caption></ac:image><ac:image><ri:attachment ri:filename="b.png"/></ac:image><ac:image><ri:attachment ri:filename="c.jpg"/><ac:caption><ac:plain-text-body><![CDATA[Caption C]]></ac:plain-text-body></ac:caption></ac:image>"#,
    );
    assert_eq!(captions.get("a.png").map(String::as_str), Some("Caption A"));
    assert_eq!(captions.get("c.jpg").map(String::as_str), Some("Caption C"));
    assert!(!captions.contains_key("b.png"));

    assert!(parse_image_captions("").is_empty());
}

#[test]
fn page_from_url_prefers_legacy_page_id_query_parameter() {
    let reference = ConfluenceRef::parse(
        "https://wiki.example.com/pages/viewpage.action?pageId=317425825&src=contextnavpagetreemode",
    )
    .expect("legacy page URL should parse");

    assert_eq!(reference.base_url, "https://wiki.example.com");
    assert_eq!(reference.page_id.as_deref(), Some("317425825"));
}

#[test]
fn frontmatter_contains_confluence_web_url_when_available() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        html: "<p>body</p>".to_string(),
        body_storage: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: Some("https://example.com/display/TS/Test+Page".to_string()),
        version: Some(1),
        ancestors: Vec::new(),
    };

    let markdown = page_to_markdown(&page, false);

    assert!(markdown.contains(r#"confluence_web_url: "https://example.com/display/TS/Test+Page""#));
}

#[test]
fn page_markdown_preserves_nested_table_html_in_main_output() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        html: r"
            <table>
                <tr><td>Outer</td></tr>
                <tr><td><table><tr><td>Inner</td></tr></table></td></tr>
            </table>
        "
        .to_string(),
        body_storage: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        version: Some(1),
        ancestors: Vec::new(),
    };

    let markdown = page_to_markdown(&page, false);

    assert!(markdown.contains("<table>"), "{markdown}");
    assert!(markdown.contains("<td>Inner</td>"), "{markdown}");
    assert!(
        !markdown
            .lines()
            .any(|line| line.trim_start().starts_with("| Inner")),
        "{markdown}"
    );
}
