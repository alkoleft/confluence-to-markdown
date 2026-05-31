use confluence_to_markdown::confluence::{ConfluenceRef, Page};
use confluence_to_markdown::markdown::{
    MarkdownConversionOptions, PageMarkdownOptions, PagePropertiesFormat, RichFormattingOptions,
    TableConversionOptions, convert_page_properties, page_to_markdown,
    page_to_markdown_with_options, parse_image_captions, storage_body_to_markdown,
    storage_body_to_markdown_with_options,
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

    let colorid_background = storage_body_to_markdown(
        r#"<style>[data-colorid=abc123]{background-color:#ff5630}</style><p><span data-colorid="abc123">plain</span></p>"#,
    );
    assert_eq!(colorid_background, "plain");

    let unknown_colorid =
        storage_body_to_markdown(r#"<p><span data-colorid="unknown999">text</span></p>"#);
    assert!(!unknown_colorid.contains("<font"), "{unknown_colorid}");
    assert!(unknown_colorid.contains("text"), "{unknown_colorid}");

    let badge = storage_body_to_markdown(
        r#"<p><span class="status-macro aui-lozenge aui-lozenge-error" data-macro-name="status">BLOCKED</span></p>"#,
    );
    assert!(
        badge.contains(r#"<mark style="background: #ffd5d2;">BLOCKED</mark>"#),
        "{badge}"
    );
}

#[test]
fn status_badge_colors_follow_confluence_lozenge_classes() {
    for (class, label, color) in [
        ("", "IN PROGRESS", "#dfe1e6"),
        ("aui-lozenge-complete", "DONE", "#cce0ff"),
        ("aui-lozenge-success", "SUCCESS", "#baf3db"),
        ("aui-lozenge-current", "ORANGE", "#f8e6a0"),
        ("aui-lozenge-progress", "VIOLET", "#dfd8fd"),
    ] {
        let classes = format!("status-macro aui-lozenge aui-lozenge-visual-refresh {class}");
        let html =
            format!(r#"<p><span class="{classes}" data-macro-name="status">{label}</span></p>"#);
        let result = storage_body_to_markdown(&html);
        let expected = format!(r#"<mark style="background: {color};">{label}</mark>"#);
        assert!(result.contains(&expected), "{result}");
    }
}

#[test]
fn disabled_rich_formatting_options_return_plain_text() {
    let highlight = storage_body_to_markdown_with_options(
        r#"<p><span style="background-color: rgb(248,230,160);">hello</span></p>"#,
        MarkdownConversionOptions {
            rich_formatting: RichFormattingOptions {
                enable_highlights: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(highlight, "hello");

    let font = storage_body_to_markdown_with_options(
        r#"<style>[data-colorid=abc123]{color:#ff5630}</style><p><span data-colorid="abc123">colored</span></p>"#,
        MarkdownConversionOptions {
            rich_formatting: RichFormattingOptions {
                enable_font_colors: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(font, "colored");

    let badge = storage_body_to_markdown_with_options(
        r#"<p><span class="status-macro aui-lozenge aui-lozenge-error" data-macro-name="status">BLOCKED</span></p>"#,
        MarkdownConversionOptions {
            rich_formatting: RichFormattingOptions {
                enable_status_badges: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(badge, "BLOCKED");

    let table_cell = storage_body_to_markdown_with_options(
        r##"<table><tbody><tr><td data-highlight-colour="#fff0b3"><p>2</p></td></tr></tbody></table>"##,
        MarkdownConversionOptions {
            rich_formatting: RichFormattingOptions {
                enable_highlights: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    assert_eq!(table_cell, "|  |\n| --- |\n| 2 |");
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

    let highlighted_header = storage_body_to_markdown(
        r##"<table><tbody><tr><th data-highlight-colour="#ffd5d2"><p><strong>P / S</strong></p></th></tr></tbody></table>"##,
    );
    assert!(
        highlighted_header.contains(r#"<mark style="background: #ffd5d2;">**P / S**</mark>"#),
        "{highlighted_header}"
    );

    for html in [
        r#"<table><tbody><tr><td data-highlight-colour="transparent"><p>plain</p></td></tr></tbody></table>"#,
        r"<table><tbody><tr><td><p>plain</p></td></tr></tbody></table>",
        r#"<table><tbody><tr><td data-highlight-colour="not-a-color"><p>x</p></td></tr></tbody></table>"#,
    ] {
        let result = storage_body_to_markdown(html);
        assert!(!result.contains("<mark"), "{result}");
    }

    let empty = storage_body_to_markdown(
        r##"<table><tbody><tr><td data-highlight-colour="#ff8f73"></td></tr></tbody></table>"##,
    );
    assert!(
        empty.contains(r#"<mark style="background: #ff8f73;">&nbsp;</mark>"#),
        "{empty}"
    );
}

#[test]
fn disabled_table_cell_highlights_return_plain_text_cells() {
    let options = MarkdownConversionOptions {
        tables: TableConversionOptions {
            enable_cell_highlights: false,
        },
        ..Default::default()
    };

    let table_cell = storage_body_to_markdown_with_options(
        r##"<table><tbody><tr><td data-highlight-colour="#fff0b3"><p>2</p></td></tr></tbody></table>"##,
        options,
    );
    assert_eq!(table_cell, "|  |\n| --- |\n| 2 |");

    let span = storage_body_to_markdown_with_options(
        r#"<p><span style="background-color: rgb(248,230,160);">hello</span></p>"#,
        options,
    );
    assert_eq!(span, r#"<mark style="background: #f8e6a0;">hello</mark>"#);
}

#[test]
fn disabled_text_highlights_return_plain_text_cells() {
    let result = storage_body_to_markdown_with_options(
        r##"<table><tbody><tr><td data-highlight-colour="#fff0b3"><p>2</p></td></tr></tbody></table>"##,
        MarkdownConversionOptions {
            rich_formatting: RichFormattingOptions {
                enable_highlights: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );

    assert_eq!(result, "|  |\n| --- |\n| 2 |");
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

const DETAILS_HTML: &str = r#"
<div data-macro-name="details">
    <table>
        <tr><th>Author</th><td>John Doe</td></tr>
        <tr><th>Status</th><td>Active</td></tr>
    </table>
</div>
"#;

#[test]
fn page_properties_frontmatter_mode_removes_table_and_collects_properties() {
    let conversion = convert_page_properties(DETAILS_HTML, PagePropertiesFormat::Frontmatter);

    assert!(!conversion.markdown.contains("Author"), "{conversion:?}");
    assert_eq!(
        conversion.properties.get("author").map(String::as_str),
        Some("John Doe")
    );
    assert_eq!(
        conversion.properties.get("status").map(String::as_str),
        Some("Active")
    );
}

#[test]
fn page_properties_values_preserve_markdown_conversion() {
    let html = r#"
    <div data-macro-name="details">
        <table>
            <tr><th>Reference</th><td><a href="https://example.com">docs</a></td></tr>
        </table>
    </div>
    "#;
    let conversion = convert_page_properties(html, PagePropertiesFormat::Frontmatter);

    assert_eq!(
        conversion.properties.get("reference").map(String::as_str),
        Some("[docs](https://example.com)")
    );
}

#[test]
fn page_properties_partial_rows_do_not_panic() {
    let html = r#"
    <div data-macro-name="details">
        <table>
            <tr><th>Only Key</th></tr>
        </table>
    </div>
    "#;
    let conversion = convert_page_properties(html, PagePropertiesFormat::Frontmatter);

    assert_eq!(
        conversion.properties.get("only_key").map(String::as_str),
        Some("")
    );
}

#[test]
fn page_markdown_applies_page_properties_format_to_real_output() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        html: DETAILS_HTML.to_string(),
        body_storage: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        version: Some(1),
        ancestors: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            conversion: MarkdownConversionOptions::default(),
        },
    );

    assert!(markdown.contains(r#"author: "John Doe""#), "{markdown}");
    assert!(!markdown.contains("| Author |"), "{markdown}");
}

#[test]
fn page_properties_table_mode_keeps_table_without_collecting_properties() {
    let conversion = convert_page_properties(DETAILS_HTML, PagePropertiesFormat::Table);

    assert!(conversion.markdown.contains("Author"), "{conversion:?}");
    assert!(conversion.properties.is_empty(), "{conversion:?}");
}

#[test]
fn page_properties_frontmatter_and_table_mode_keeps_both_outputs() {
    let conversion =
        convert_page_properties(DETAILS_HTML, PagePropertiesFormat::FrontmatterAndTable);

    assert!(conversion.markdown.contains("Author"), "{conversion:?}");
    assert_eq!(
        conversion.properties.get("author").map(String::as_str),
        Some("John Doe")
    );
}

#[test]
fn page_properties_dataview_inline_fields_replace_table() {
    let conversion =
        convert_page_properties(DETAILS_HTML, PagePropertiesFormat::DataviewInlineField);

    assert!(
        conversion.markdown.contains("Author:: John Doe"),
        "{conversion:?}"
    );
    assert!(
        conversion.markdown.contains("Status:: Active"),
        "{conversion:?}"
    );
    assert!(!conversion.markdown.contains('|'), "{conversion:?}");
    assert!(conversion.properties.is_empty(), "{conversion:?}");
}

#[test]
fn page_properties_meta_bind_view_fields_render_property_views() {
    let conversion =
        convert_page_properties(DETAILS_HTML, PagePropertiesFormat::MetaBindViewFields);

    assert!(
        conversion
            .markdown
            .contains("| **Author** | `VIEW[{author}][text(renderMarkdown)]` |"),
        "{conversion:?}"
    );
    assert!(
        conversion
            .markdown
            .contains("| **Status** | `VIEW[{status}][text(renderMarkdown)]` |"),
        "{conversion:?}"
    );
    assert!(
        conversion.properties.contains_key("author"),
        "{conversion:?}"
    );
    assert!(
        conversion.properties.contains_key("status"),
        "{conversion:?}"
    );
}

#[test]
fn page_properties_duplicate_keys_get_numeric_suffixes() {
    let html = r#"
    <div data-macro-name="details">
        <table>
            <tr><th>Status</th><td>Draft</td></tr>
            <tr><th>Status</th><td>Review</td></tr>
            <tr><th>Status</th><td>Final</td></tr>
        </table>
    </div>
    "#;
    let conversion = convert_page_properties(html, PagePropertiesFormat::Frontmatter);

    assert_eq!(
        conversion.properties.get("status").map(String::as_str),
        Some("Draft")
    );
    assert_eq!(
        conversion.properties.get("status_2").map(String::as_str),
        Some("Review")
    );
    assert_eq!(
        conversion.properties.get("status_3").map(String::as_str),
        Some("Final")
    );
}

#[test]
fn page_properties_duplicate_dataview_inline_fields_use_display_suffixes() {
    let html = r#"
    <div data-macro-name="details">
        <table>
            <tr><th>Tag</th><td>foo</td></tr>
            <tr><th>Tag</th><td>bar</td></tr>
        </table>
    </div>
    "#;
    let conversion = convert_page_properties(html, PagePropertiesFormat::DataviewInlineField);

    assert!(conversion.markdown.contains("Tag:: foo"), "{conversion:?}");
    assert!(
        conversion.markdown.contains("Tag 2:: bar"),
        "{conversion:?}"
    );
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
