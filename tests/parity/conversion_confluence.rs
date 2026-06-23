use confluence_to_markdown::config::AppConfig;
use confluence_to_markdown::confluence::{
    CommentLocation, ConfluenceClient, ConfluenceRef, Page, PageMetadata,
};
use confluence_to_markdown::export_state::attachments::{
    AttachmentPathParts, AttachmentReference, AttachmentsExportMode, attachments_for_export,
    render_attachment_relative_path,
};
use confluence_to_markdown::export_state::utilities::export_path_string;
use confluence_to_markdown::markdown::{
    AttachmentHrefStyle, AttachmentLinkOptions, AttachmentLinkTarget, ConfluenceUrlFrontmatterMode,
    DrawioDiagramOptions, IncludeMacroMode, MarkdownConversionOptions, PageLinkOptions,
    PageLinkStyle, PageLinkTarget, PageMarkdownOptions, PagePropertiesFormat,
    PagePropertiesReportFormat, PagePropertiesReportOptions, RichFormattingOptions,
    TableConversionOptions, convert_page_properties, page_to_markdown,
    page_to_markdown_with_options, parse_image_captions, render_page_markdown_with_options,
    storage_body_to_markdown, storage_body_to_markdown_with_attachment_links,
    storage_body_to_markdown_with_context_and_options, storage_body_to_markdown_with_options,
    storage_body_to_markdown_with_page_links,
};
use std::fmt::Write as _;

#[test]
fn confluence_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata(
        "tests/parity/conversion_confluence.rs",
    );
}

#[test]
fn html_storage_macro_renders_plain_text_body_as_code_block() {
    let html = r#"<ac:structured-macro ac:macro-id="aa10d93a-3fc1-4d1e-9011-71dff68d634d" ac:name="html"
            ac:schema-version="1"><ac:plain-text-body>
                <![CDATA[<div branchName="phase4" serviceName="calc-data-hub-manager" tags=["price-modifier"]>
<script>create_swagger()</script>
</div>
]]>
            </ac:plain-text-body></ac:structured-macro>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "```html\n<div branchName=\"phase4\" serviceName=\"calc-data-hub-manager\" tags=[\"price-modifier\"]>\n<script>create_swagger()</script>\n</div>\n```"
    );
}

#[test]
fn code_storage_macro_uses_language_parameter_for_code_block() {
    let html = r#"<ac:structured-macro ac:name="code" ac:schema-version="1"
                    ac:macro-id="79ed8aaa-09ea-43fe-9787-95d94b0a3894">
                    <ac:parameter ac:name="language">xml</ac:parameter>
                    <ac:parameter ac:name="title">Вот итоговый пакет по Пушкину</ac:parameter><ac:plain-text-body>
                        <![CDATA[<?xml version="1.0" encoding="UTF-8"?>

<publishReference id="pushkin">
    <title>Вот итоговый пакет по Пушкину</title>
</publishReference>
]]>
                    </ac:plain-text-body></ac:structured-macro>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "```xml\n<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\n<publishReference id=\"pushkin\">\n    <title>Вот итоговый пакет по Пушкину</title>\n</publishReference>\n```"
    );
}

#[test]
fn code_storage_macro_handles_escaped_attributes_and_preserves_raw_body() {
    let html = r#"<ac:structured-macro ac:name=\"code\" ac:schema-version=\"1\"
                    ac:macro-id=\"79ed8aaa-09ea-43fe-9787-95d94b0a3894\">
                    <ac:parameter ac:name=\"language\">xml</ac:parameter>
                    <ac:parameter ac:name=\"title\">Вот итоговый пакет по Пушкину</ac:parameter><ac:plain-text-body>
                        <![CDATA[<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\n<publishReference xmlns=\"http://global.dellin.ru/bus/common_DataPublishing\">]]>
                    </ac:plain-text-body></ac:structured-macro>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "```xml\n<?xml version=\\\"1.0\\\" encoding=\\\"UTF-8\\\"?>\\n\\n<publishReference xmlns=\\\"http://global.dellin.ru/bus/common_DataPublishing\\\">\n```"
    );
}

#[test]
fn code_storage_macro_uses_non_xml_language_parameter() {
    let html = r#"<ac:structured-macro ac:name="code">
                    <ac:parameter ac:name="language">javascript</ac:parameter>
                    <ac:plain-text-body><![CDATA[console.log("<publishReference>");]]></ac:plain-text-body>
                </ac:structured-macro>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "```javascript\nconsole.log(\"<publishReference>\");\n```"
    );
}

#[test]
fn code_storage_macro_fence_starts_on_new_line_after_inline_title() {
    let html = r#"<p><strong>Вот итоговый пакет по Пушкину</strong> <ac:structured-macro ac:name="code">
                    <ac:parameter ac:name="language">xml</ac:parameter>
                    <ac:plain-text-body><![CDATA[<publishReference/>]]></ac:plain-text-body>
                </ac:structured-macro></p>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "**Вот итоговый пакет по Пушкину**\n\n```xml\n<publishReference/>\n```"
    );
}

#[test]
fn code_storage_macro_trims_generated_separator_before_following_text() {
    let html = r#"<p><ac:structured-macro ac:name="code">
                    <ac:parameter ac:name="language">xml</ac:parameter>
                    <ac:plain-text-body><![CDATA[<first/>]]></ac:plain-text-body>
                </ac:structured-macro> after</p>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(result, "```xml\n<first/>\n```\n\nafter");
}

#[test]
fn code_storage_macro_trims_generated_separators_between_multiple_inline_macros() {
    let html = r#"<p><ac:structured-macro ac:name="code">
                    <ac:parameter ac:name="language">xml</ac:parameter>
                    <ac:plain-text-body><![CDATA[<first/>]]></ac:plain-text-body>
                </ac:structured-macro> middle <ac:structured-macro ac:name="code">
                    <ac:parameter ac:name="language">xml</ac:parameter>
                    <ac:plain-text-body><![CDATA[<second/>]]></ac:plain-text-body>
                </ac:structured-macro> after</p>"#;

    let result = storage_body_to_markdown(html);

    assert_eq!(
        result,
        "```xml\n<first/>\n```\n\nmiddle\n\n```xml\n<second/>\n```\n\nafter"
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
fn wiki_anchor_links_use_link_text_as_anchor_target() {
    let result = storage_body_to_markdown_with_page_links(
        r##"<a href="#1.-Request-Service">Request Service</a>"##,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "",
            source_path: None,
            targets: &[],
        },
    );

    assert_eq!(result, "[[#Request Service]]");
}

#[test]
fn video_download_link_uses_exported_attachment_path() {
    let export_path = render_attachment_relative_path(
        "{space_name}/attachments/{attachment_file_id}{attachment_extension}",
        &AttachmentPathParts::new(
            "88888",
            "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
            "Video Agenzia Entrate (2).mp4",
            "video/mp4",
            "TS",
            "Test",
        ),
    )
    .expect("render attachment path");
    let export_path = export_path_string(&export_path);
    assert_eq!(
        export_path,
        "Test/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4"
    );

    let targets = [AttachmentLinkTarget {
        attachment_id: "88888",
        file_id: "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
        title: "Video Agenzia Entrate (2).mp4",
        export_path: &export_path,
    }];
    let result = storage_body_to_markdown_with_attachment_links(
        concat!(
            r#"<a href="/wiki/download/attachments/347766919/"#,
            r#"Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2&amp;width=760">"#,
            "Video Agenzia Entrate (2).mp4</a>"
        ),
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "347766919",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        result,
        "[Video Agenzia Entrate (2).mp4](attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
    );

    let page = Page {
        id: "1".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: concat!(
            r#"<a href="/wiki/download/attachments/347766919/"#,
            r#"Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2&amp;width=760">"#,
            "Video Agenzia Entrate (2).mp4</a>"
        )
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: None,
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };
    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions {
                href_style: AttachmentHrefStyle::Relative,
                page_id: "347766919",
                source_path: Some("Test/Test Page.md"),
                targets: &targets,
            },
        },
    );
    assert!(
        markdown.contains(
            "[Video Agenzia Entrate (2).mp4](attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
        ),
        "{markdown}"
    );
}

#[test]
fn absolute_attachment_href_uses_root_relative_export_path() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "88888",
        file_id: "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
        title: "Video Agenzia Entrate (2).mp4",
        export_path: "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
    }];

    let result = storage_body_to_markdown_with_attachment_links(
        concat!(
            r#"<a href="/wiki/download/attachments/347766919/"#,
            r#"Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2&amp;width=760">"#,
            "Video Agenzia Entrate (2).mp4</a>"
        ),
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Absolute,
            page_id: "347766919",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        result,
        "[Video Agenzia Entrate (2).mp4](/Team%20Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
    );
}

#[test]
fn wiki_attachment_href_uses_obsidian_attachment_links() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "88888",
        file_id: "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
        title: "Video Agenzia Entrate (2).mp4",
        export_path: "Team Space/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
    }];

    let result = storage_body_to_markdown_with_attachment_links(
        concat!(
            r#"<a href="/wiki/download/attachments/347766919/"#,
            r#"Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2">"#,
            "Video Agenzia Entrate (2).mp4</a>",
            r#"<img data-linked-resource-id="88888" alt="Video preview">"#
        ),
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Wiki,
            page_id: "347766919",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert!(
        result
            .contains("[[f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4|Video Agenzia Entrate (2).mp4]]"),
        "{result}"
    );
    assert!(
        result.contains("![[f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4]]"),
        "{result}"
    );
}

#[test]
fn attachment_link_placeholder_prefix_ignores_page_text_collisions() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "88888",
        file_id: "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
        title: "Video Agenzia Entrate (2).mp4",
        export_path: "Test/attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4",
    }];
    let result = storage_body_to_markdown_with_attachment_links(
        concat!(
            "<p>CTM_ATTACHMENT_LINK_PLACEHOLDER_0 ",
            "CTM_ATTACHMENT_LINK_PLACEHOLDER_0_0__</p>",
            r#"<p><a href="/wiki/download/attachments/347766919/"#,
            r#"Video%20Agenzia%20Entrate%20(2).mp4?version=3&amp;api=v2&amp;width=760">"#,
            "Video Agenzia Entrate (2).mp4</a></p>"
        ),
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "347766919",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert!(
        result.contains("CTM_ATTACHMENT_LINK_PLACEHOLDER_0 CTM_ATTACHMENT_LINK_PLACEHOLDER_0_0__"),
        "{result}"
    );
    assert!(
        result.contains(
            "[Video Agenzia Entrate (2).mp4](attachments/f5a14888-2775-4394-b5a4-ac0ffc0c39f5.mp4)"
        ),
        "{result}"
    );
}

#[test]
fn attachment_links_preserve_square_brackets_in_link_text() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "88888",
        file_id: "q1-final-guid",
        title: "Q1 [final].png",
        export_path: "Test/attachments/q1-final-guid.png",
    }];

    let result = storage_body_to_markdown_with_attachment_links(
        r#"<a data-linked-resource-id="88888" data-linked-resource-type="attachment" href="/download/attachments/347766919/Q1%20%5Bfinal%5D.png">Q1 [final].png</a>"#,
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "347766919",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[Q1 [final].png](attachments/q1-final-guid.png)");
}

#[test]
fn referenced_attachment_selection_matches_body_and_export_view_references() {
    let by_file_id = AttachmentReference::new("111", "abc-guid-111", "file.png");
    let by_attachment_id = AttachmentReference::new("99999", "xyz-guid-99", "image.svg");
    let by_export_id = AttachmentReference::new("88888", "xyz-guid-88", "video.mp4");
    let by_src_title = AttachmentReference::new("66666", "xyz-guid-66", "MEP-Symbol_CH-REP.svg");
    let by_encoded_src_title = AttachmentReference::new("55555", "xyz-guid-55", "my video.mp4");
    let unused = AttachmentReference::new("77777", "xyz-guid-77", "unused.png");
    let attachments = [
        by_file_id,
        by_attachment_id,
        by_export_id,
        by_src_title,
        by_encoded_src_title,
        unused,
    ];

    let result = attachments_for_export(
        AttachmentsExportMode::Referenced,
        "12345",
        r#"<img data-media-id="abc-guid-111" src="...">
           <img data-linked-resource-id="99999" src="...">
           <img src="/download/attachments/12345/MEP-Symbol_CH-REP.svg?version=1">"#,
        r#"<a data-linked-resource-id="88888" href="...">video.mp4</a>
           <img src="/download/attachments/12345/my%20video.mp4">"#,
        &attachments,
    );

    assert_eq!(
        result,
        vec![
            by_file_id,
            by_attachment_id,
            by_export_id,
            by_src_title,
            by_encoded_src_title
        ]
    );
    assert!(!result.contains(&unused));

    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Referenced,
            "12345",
            "no references here",
            "",
            &[unused],
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::All,
            "12345",
            "",
            "",
            &[by_file_id, unused]
        ),
        vec![by_file_id, unused]
    );
    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Disabled,
            "12345",
            "",
            "",
            &[by_file_id]
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Referenced,
            "12345",
            r#"<img src="https://cdn.example.com/unused.png">"#,
            "",
            &[unused],
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Referenced,
            "12345",
            r#"<a data-linked-resource-type="page" data-linked-resource-title="unused.png" href="https://cdn.example.com/download/attachments/1/unused.png">doc</a>"#,
            "",
            &[unused],
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Referenced,
            "12345",
            r#"<img src="//cdn.example.com/download/attachments/1/unused.png">"#,
            "",
            &[unused],
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
}

#[test]
fn referenced_attachment_selection_ignores_other_page_download_urls() {
    let unused = AttachmentReference::new("77777", "xyz-guid-77", "unused.png");

    assert_eq!(
        attachments_for_export(
            AttachmentsExportMode::Referenced,
            "12345",
            r#"<img src="/download/attachments/99999/unused.png">"#,
            "",
            &[unused],
        ),
        Vec::<AttachmentReference<'_>>::new()
    );
}

#[test]
fn external_images_with_matching_filename_are_not_rewritten_as_attachments() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "77777",
        file_id: "xyz-guid-77",
        title: "unused.png",
        export_path: "Test/attachments/unused.png",
    }];

    let result = storage_body_to_markdown_with_attachment_links(
        r#"<img src="https://cdn.example.com/unused.png" alt="External">"#,
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "12345",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "![External](https://cdn.example.com/unused.png)");

    let page_link = storage_body_to_markdown_with_attachment_links(
        r#"<a data-linked-resource-type="page" data-linked-resource-title="unused.png" href="https://cdn.example.com/download/attachments/1/unused.png">doc</a>"#,
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "12345",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        page_link,
        "[doc](https://cdn.example.com/download/attachments/1/unused.png)"
    );

    let protocol_relative = storage_body_to_markdown_with_attachment_links(
        r#"<img src="//cdn.example.com/download/attachments/1/unused.png" alt="External">"#,
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "12345",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        protocol_relative,
        "![External](//cdn.example.com/download/attachments/1/unused.png)"
    );

    let other_page_attachment = storage_body_to_markdown_with_attachment_links(
        r#"<a href="/download/attachments/99999/unused.png">unused.png</a>"#,
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "12345",
            source_path: Some("Test/Test Page.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        other_page_attachment,
        "[unused.png](/download/attachments/99999/unused.png)"
    );
}

#[test]
fn transform_error_image_resolves_attachment_by_encoded_xml() {
    let targets = [AttachmentLinkTarget {
        attachment_id: "",
        file_id: "",
        title: "MEP-Symbol_CH-REP.svg",
        export_path: "TEST/attachments/guid123.svg",
    }];
    let result = storage_body_to_markdown_with_attachment_links(
        concat!(
            r#"<img class="transform-error" "#,
            r#"data-encoded-xml="%3Cac%3Aimage%3E%3Cri%3Aattachment%20ri%3Afilename%3D%22MEP-Symbol_CH-REP.svg%22%2F%3E%3C%2Fac%3Aimage%3E" "#,
            r#"src="https://example.com/placeholder/error" title="">"#
        ),
        AttachmentLinkOptions {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "12345",
            source_path: Some("TEST/Instructions for Use.md"),
            targets: &targets,
        },
    );

    assert!(!result.contains("placeholder/error"), "{result}");
    assert!(result.contains("attachments/guid123.svg"), "{result}");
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
fn rich_formatting_placeholders_do_not_overlap_after_ten_tables() {
    let mut html = String::new();
    for index in 0..12 {
        write!(
            html,
            r#"<table><tr><td><span style="background-color: rgb(248,230,160);">Value {index}</span></td></tr></table>"#
        )
        .expect("write HTML fixture");
    }

    let result = storage_body_to_markdown(&html);

    for index in 0..12 {
        assert!(
            result.contains(&format!(
                r#"<mark style="background: #f8e6a0;">Value {index}</mark>"#
            )),
            "{result}"
        );
    }
    assert!(!result.contains("CTM_HTML_PLACEHOLDER"), "{result}");
}

#[test]
fn rich_formatting_placeholder_prefix_ignores_page_text_collisions() {
    let result = storage_body_to_markdown(
        r#"<p>CTM_HTML_PLACEHOLDER_0__</p><p><span style="background-color: rgb(248,230,160);">Styled</span></p>"#,
    );

    assert!(result.contains("CTM_HTML_PLACEHOLDER_0__"), "{result}");
    assert!(
        result.contains(r#"<mark style="background: #f8e6a0;">Styled</mark>"#),
        "{result}"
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

#[test]
fn image_caption_enabled_renders_italic_caption_below_image() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<img data-media-id="abc-guid-111" src="/download/testbild.jpeg" alt="">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="testbild.jpeg"/><ac:caption><ac:plain-text-body><![CDATA[My Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    assert!(result.contains("![]("), "{result}");
    assert!(result.contains("*My Caption*"), "{result}");
    let lines = result.lines().collect::<Vec<_>>();
    let image_line = lines
        .iter()
        .position(|line| line.contains("![]("))
        .expect("image line");
    assert_eq!(lines.get(image_line + 1), Some(&"*My Caption*"));
}

#[test]
fn image_caption_matching_handles_url_encoding_queries_and_placeholder_text() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<p>CTM_IMAGE_CAPTION_PLACEHOLDER_0_0</p><img data-media-id="abc-guid-222" src="/download/My%20Image.png?version=1" alt="">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="My Image.png"/><ac:caption><ac:plain-text-body><![CDATA[Encoded Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    assert!(
        result.contains("CTM_IMAGE_CAPTION_PLACEHOLDER_0_0"),
        "{result}"
    );
    assert!(result.contains("*Encoded Caption*"), "{result}");
    let lines = result.lines().collect::<Vec<_>>();
    let image_line = lines
        .iter()
        .position(|line| line.contains("![]("))
        .expect("image line");
    assert_eq!(lines.get(image_line + 1), Some(&"*Encoded Caption*"));
}

#[test]
fn image_caption_placeholders_do_not_overlap_after_ten_images() {
    let mut html = String::new();
    let mut storage = String::new();
    for index in 0..11 {
        write!(
            html,
            r#"<img data-media-id="guid-{index}" src="/download/{index}.png" alt="Image {index}">"#
        )
        .expect("write HTML fixture");
        write!(
            storage,
            r#"<ac:image><ri:attachment ri:filename="{index}.png"/><ac:caption><ac:plain-text-body><![CDATA[Caption {index}]]></ac:plain-text-body></ac:caption></ac:image>"#
        )
        .expect("write storage fixture");
    }

    let result = storage_body_to_markdown_with_context_and_options(
        &html,
        "",
        &storage,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    for index in 0..11 {
        assert!(result.contains(&format!("![Image {index}](")), "{result}");
        assert!(result.contains(&format!("*Caption {index}*")), "{result}");
    }
    assert!(
        !result.contains("CTM_IMAGE_CAPTION_PLACEHOLDER"),
        "{result}"
    );
}

#[test]
fn image_caption_placeholder_prefix_ignores_caption_text_collisions() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<img data-media-id="guid-a" src="/download/a.png" alt="A"><img data-media-id="guid-b" src="/download/b.png" alt="B">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="a.png"/><ac:caption><ac:plain-text-body><![CDATA[CTM_IMAGE_CAPTION_PLACEHOLDER_0_1__]]></ac:plain-text-body></ac:caption></ac:image><ac:image><ri:attachment ri:filename="b.png"/><ac:caption><ac:plain-text-body><![CDATA[Second]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    assert!(
        result.contains("*CTM_IMAGE_CAPTION_PLACEHOLDER_0_1__*"),
        "{result}"
    );
    assert!(result.contains("*Second*"), "{result}");
}

#[test]
fn image_caption_disabled_preserves_original_alt_without_caption() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<img data-media-id="abc-guid-111" src="/download/testbild.jpeg" alt="Original Alt">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="testbild.jpeg"/><ac:caption><ac:plain-text-body><![CDATA[My Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions::default(),
        PageLinkOptions::disabled(),
    );

    assert!(result.contains("![Original Alt]("), "{result}");
    assert!(!result.contains("My Caption"), "{result}");
}

#[test]
fn image_caption_inside_table_cell_keeps_markdown_row_single_line() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<table><tr><td><img data-media-id="guid-a" src="/download/a.png" alt="A"></td></tr></table>"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="a.png"/><ac:caption><ac:plain-text-body><![CDATA[A | B]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    let image_row = result
        .lines()
        .find(|line| line.contains("![A]("))
        .expect("image table row");
    assert_eq!(image_row, r"| ![A](/download/a.png)<br/>*A \| B* |");
    assert!(!result.lines().any(|line| line == "*A | B*"), "{result}");
}

#[test]
fn image_caption_skips_external_image_with_same_filename() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<img src="https://cdn.example.test/download/a.png" alt="External">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="a.png"/><ac:caption><ac:plain-text-body><![CDATA[Attachment Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    assert!(result.contains("![External]("), "{result}");
    assert!(!result.contains("Attachment Caption"), "{result}");
}

#[test]
fn image_caption_matches_attachment_alias_when_src_uses_generated_name() {
    let result = storage_body_to_markdown_with_context_and_options(
        r#"<img data-linked-resource-type="attachment" data-linked-resource-default-alias="a.png" src="/wiki/download/thumbnails/42/generated-preview" alt="A">"#,
        "",
        r#"<ac:image><ri:attachment ri:filename="a.png"/><ac:caption><ac:plain-text-body><![CDATA[Alias Caption]]></ac:plain-text-body></ac:caption></ac:image>"#,
        IncludeMacroMode::Inline,
        MarkdownConversionOptions {
            image_captions: true,
            ..Default::default()
        },
        PageLinkOptions::disabled(),
    );

    assert!(result.contains("![A]("), "{result}");
    assert!(result.contains("*Alias Caption*"), "{result}");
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
        space_name: String::new(),
        page_type: "page".to_string(),
        html: DETAILS_HTML.to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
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

const PAGE_PROPERTIES_REPORT_HTML: &str = r#"
<table class="aui metadata-summary-macro null"
    data-cql='label = "tool-validation" and parent = "42"'
    data-current-content-id="42"
    data-current-space-key="TS"
    data-first-column-heading="Title"
    data-headings="Tool Version,Approved for Use"
    data-sort-by="Title"
    data-reverse-sort="false">
</table>
"#;

const PAGE_PROPERTIES_REPORT_FROZEN_HTML: &str = r#"
<table class="aui metadata-summary-macro null" data-cql='label = "tool-validation" and parent = "42"'>
    <tr><th>Title</th><th>Tool Version</th><th>Approved for Use</th></tr>
    <tr><td>Page A</td><td>1.0</td><td>Yes</td></tr>
</table>
"#;

#[test]
fn page_properties_report_dataview_renders_query_from_macro_attributes() {
    let page = Page {
        id: "42".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: PAGE_PROPERTIES_REPORT_HTML.to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Dataview,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: None,
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("```dataview"), "{markdown}");
    assert!(
        markdown.contains(
            r#"TABLE tool_version AS "Tool Version", approved_for_use AS "Approved for Use""#
        ),
        "{markdown}"
    );
    assert!(
        markdown.contains(r#"FROM "Test Space/Test Page""#),
        "{markdown}"
    );
    assert!(markdown.contains("#tool-validation"), "{markdown}");
    assert!(markdown.contains("SORT title ASC"), "{markdown}");
}

#[test]
fn page_properties_report_current_content_ancestor_uses_current_page_folder() {
    let page = Page {
        id: "99".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <table class="aui metadata-summary-macro null"
                data-cql='label = "tool" and ancestor = currentContent()'
                data-current-content-id="99"
                data-current-space-key="TS"
                data-first-column-heading="Name"
                data-headings="Vendor"
                data-sort-by="Name"
                data-reverse-sort="false">
            </table>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Dataview,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: None,
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(
        markdown.contains(r#"FROM "Test Space/Test Page""#),
        "{markdown}"
    );
    assert!(markdown.contains("#tool"), "{markdown}");
    assert!(
        markdown.contains(r#"TABLE vendor AS "Vendor""#),
        "{markdown}"
    );
}

#[test]
fn page_properties_report_dataview_accepts_compact_current_parent_cql() {
    let page = Page {
        id: "42".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <table class="aui metadata-summary-macro null"
                data-cql='label = "tool" and parent=42'
                data-current-content-id="42"
                data-current-space-key="TS"
                data-headings="Vendor"
                data-sort-by="Title"
                data-reverse-sort="false">
            </table>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Dataview,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: None,
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(
        markdown.contains(r#"FROM "Test Space/Test Page" AND #tool"#),
        "{markdown}"
    );
}

#[test]
fn page_properties_report_dataview_omits_current_folder_for_other_parent() {
    let page = Page {
        id: "42".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <table class="aui metadata-summary-macro null"
                data-cql='label = "tool" and parent = "999"'
                data-current-content-id="42"
                data-current-space-key="TS"
                data-headings="Vendor"
                data-sort-by="Title"
                data-reverse-sort="false">
            </table>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Dataview,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: None,
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("FROM #tool"), "{markdown}");
    assert!(
        !markdown.contains(r#"FROM "Test Space/Test Page""#),
        "{markdown}"
    );
}

#[test]
fn page_properties_report_frozen_keeps_rendered_table() {
    let page = Page {
        id: "42".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: PAGE_PROPERTIES_REPORT_HTML.to_string(),
        body_storage: String::new(),
        body_export: PAGE_PROPERTIES_REPORT_FROZEN_HTML.to_string(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Frozen,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: Some(PAGE_PROPERTIES_REPORT_FROZEN_HTML),
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(!markdown.contains("```dataview"), "{markdown}");
    assert!(markdown.contains("Page A"), "{markdown}");
    assert!(
        markdown.contains("| Title | Tool Version | Approved for Use |"),
        "{markdown}"
    );
}

#[test]
fn page_properties_report_frozen_matches_rendered_table_by_cql() {
    let page = Page {
        id: "42".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <table class="aui metadata-summary-macro null"
                data-cql='label = "first" and parent = "42"'
                data-current-content-id="42">
            </table>
            <table class="aui metadata-summary-macro null"
                data-cql='label = "second" and parent = "42"'
                data-current-content-id="42">
            </table>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: r#"
            <table class="aui metadata-summary-macro null" data-cql='label = "second" and parent = "42"'>
                <tr><th>Title</th></tr>
                <tr><td>Second Report</td></tr>
            </table>
        "#
        .to_string(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Frozen,
                source_path: Some("Test Space/Test Page/Test Page.md"),
                rendered_html: Some(&page.body_export),
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("Second Report"), "{markdown}");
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
fn unique_page_title_emits_short_wiki_link() {
    let targets = [PageLinkTarget {
        page_id: "101",
        title: "Unique Page",
        export_path: "ALPHA/Unique Page.md",
        title_is_ambiguous: false,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<a data-linked-resource-type="page" data-linked-resource-id="101">x</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("ALPHA/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[[Unique Page]]");
}

#[test]
fn colliding_page_title_emits_path_qualified_wiki_link() {
    let targets = [PageLinkTarget {
        page_id: "201",
        title: "Shared Title",
        export_path: "ALPHA/Shared Title.md",
        title_is_ambiguous: true,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<a data-linked-resource-type="page" data-linked-resource-id="201">x</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("BETA/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[[ALPHA/Shared Title|Shared Title]]");
}

#[test]
fn ambiguous_wiki_page_link_escapes_alias_separator_inside_table_cell() {
    let targets = [PageLinkTarget {
        page_id: "201",
        title: "Shared Title",
        export_path: "ALPHA/Shared Title.md",
        title_is_ambiguous: true,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<table><tr><th>Link</th></tr><tr><td><a data-linked-resource-type="page" data-linked-resource-id="201">x</a></td></tr></table>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("BETA/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(
        result,
        "| Link |\n| --- |\n| [[ALPHA/Shared Title\\|Shared Title]] |"
    );
}

#[test]
fn page_link_placeholders_do_not_overlap_after_ten_tables() {
    let ids = (0..12).map(|index| index.to_string()).collect::<Vec<_>>();
    let titles = (0..12)
        .map(|index| format!("Page {index}"))
        .collect::<Vec<_>>();
    let paths = titles
        .iter()
        .map(|title| format!("ALPHA/{title}.md"))
        .collect::<Vec<_>>();
    let targets = (0..12)
        .map(|index| PageLinkTarget {
            page_id: &ids[index],
            title: &titles[index],
            export_path: &paths[index],
            title_is_ambiguous: false,
        })
        .collect::<Vec<_>>();
    let mut html = String::new();
    for index in 0..12 {
        write!(
            html,
            r#"<table><tr><td><a data-linked-resource-type="page" data-linked-resource-id="{index}">link</a></td></tr></table>"#
        )
        .expect("write HTML fixture");
    }

    let result = storage_body_to_markdown_with_page_links(
        &html,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("BETA/Source.md"),
            targets: &targets,
        },
    );

    for index in 0..12 {
        assert!(result.contains(&format!("[[Page {index}]]")), "{result}");
    }
    assert!(!result.contains("CTM_PAGE_LINK_PLACEHOLDER"), "{result}");
}

#[test]
fn page_link_placeholder_prefix_ignores_page_text_collisions() {
    let targets = [PageLinkTarget {
        page_id: "101",
        title: "Linked Page",
        export_path: "ALPHA/Linked Page.md",
        title_is_ambiguous: false,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<p>CTM_PAGE_LINK_PLACEHOLDER_0__</p><p><a data-linked-resource-type="page" data-linked-resource-id="101">x</a></p>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("ALPHA/Source.md"),
            targets: &targets,
        },
    );

    assert!(result.contains("CTM_PAGE_LINK_PLACEHOLDER_0__"), "{result}");
    assert!(result.contains("[[Linked Page]]"), "{result}");
}

#[test]
fn relative_page_link_uses_target_href_without_wiki_disambiguation() {
    let targets = [PageLinkTarget {
        page_id: "201",
        title: "Shared Title",
        export_path: "ALPHA/Shared Title.md",
        title_is_ambiguous: true,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<a data-linked-resource-type="page" data-linked-resource-id="201">x</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Relative,
            base_url: "https://example.com",
            source_path: Some("ALPHA/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[Shared Title](Shared%20Title.md)");
}

#[test]
fn absolute_url_same_host_resolves_page_link() {
    let targets = [PageLinkTarget {
        page_id: "1437663233",
        title: "Linked Page",
        export_path: "STRUCT/Linked Page.md",
        title_is_ambiguous: false,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<a href="https://example.com/wiki/spaces/STRUCT/pages/1437663233">https://example.com/wiki/spaces/STRUCT/pages/1437663233</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("STRUCT/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[[Linked Page]]");
}

#[test]
fn absolute_url_different_host_is_left_unchanged() {
    let result = storage_body_to_markdown_with_page_links(
        r#"<a href="https://other.atlassian.net/wiki/spaces/X/pages/9/T">https://other.atlassian.net/wiki/spaces/X/pages/9/T</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("X/Source.md"),
            targets: &[],
        },
    );

    assert_eq!(
        result,
        "<https://other.atlassian.net/wiki/spaces/X/pages/9/T>"
    );
}

#[test]
fn absolute_url_outside_confluence_base_is_left_unchanged() {
    let targets = [PageLinkTarget {
        page_id: "9",
        title: "Remote Page",
        export_path: "X/Remote Page.md",
        title_is_ambiguous: false,
    }];

    for (base_url, href) in [
        (
            "https://example.com/confluence",
            "https://example.com/jira/spaces/X/pages/9/T",
        ),
        (
            "https://example.com/confluence",
            "http://example.com/confluence/spaces/X/pages/9/T",
        ),
        (
            "https://example.com:8443/confluence",
            "https://example.com/confluence/spaces/X/pages/9/T",
        ),
    ] {
        let html = format!(r#"<a href="{href}">{href}</a>"#);
        let result = storage_body_to_markdown_with_page_links(
            &html,
            PageLinkOptions {
                style: PageLinkStyle::Wiki,
                base_url,
                source_path: Some("X/Source.md"),
                targets: &targets,
            },
        );

        assert_eq!(result, format!("<{href}>"));
    }
}

#[test]
fn data_page_link_outside_confluence_base_is_left_unchanged() {
    let targets = [PageLinkTarget {
        page_id: "9",
        title: "Remote Page",
        export_path: "X/Remote Page.md",
        title_is_ambiguous: false,
    }];

    for (base_url, href) in [
        (
            "https://example.com/confluence",
            "https://example.com/jira/spaces/X/pages/9/T",
        ),
        (
            "https://example.com/confluence",
            "http://example.com/confluence/spaces/X/pages/9/T",
        ),
        (
            "https://example.com:8443/confluence",
            "https://example.com/confluence/spaces/X/pages/9/T",
        ),
        ("https://example.com/confluence", "/jira/spaces/X/pages/9/T"),
    ] {
        let html = format!(
            r#"<a data-linked-resource-type="page" data-linked-resource-id="9" href="{href}">x</a>"#
        );
        let result = storage_body_to_markdown_with_page_links(
            &html,
            PageLinkOptions {
                style: PageLinkStyle::Wiki,
                base_url,
                source_path: Some("X/Source.md"),
                targets: &targets,
            },
        );

        assert_eq!(result, format!("[x]({href})"));
    }
}

#[test]
fn legacy_pageid_query_resolves_page_link() {
    let targets = [PageLinkTarget {
        page_id: "555",
        title: "Legacy Page",
        export_path: "OLD/Legacy Page.md",
        title_is_ambiguous: false,
    }];

    let result = storage_body_to_markdown_with_page_links(
        r#"<a href="https://example.com/pages/viewpage.action?pageId=555">x</a>"#,
        PageLinkOptions {
            style: PageLinkStyle::Wiki,
            base_url: "https://example.com",
            source_path: Some("OLD/Source.md"),
            targets: &targets,
        },
    );

    assert_eq!(result, "[[Legacy Page]]");
}

#[test]
fn frontmatter_contains_confluence_web_url_when_available() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: "<p>body</p>".to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: Some("https://example.com/display/TS/Test+Page".to_string()),
        tiny_url: Some("https://example.com/x/AbCdEf".to_string()),
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Webui,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("confluence_webui_url: https://example.com/display/TS/Test+Page"));
    assert!(!markdown.contains("confluence_tinyui_url"));
}

#[test]
fn frontmatter_contains_tinyui_or_both_urls_by_mode() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: "<p>body</p>".to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: Some("https://example.com/display/TS/Test+Page".to_string()),
        tiny_url: Some("https://example.com/x/AbCdEf".to_string()),
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let tiny = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Tinyui,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(tiny.contains("confluence_tinyui_url: https://example.com/x/AbCdEf"));
    assert!(!tiny.contains("confluence_webui_url"));

    let both = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Both,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(both.contains("confluence_webui_url"));
    assert!(both.contains("confluence_tinyui_url"));
}

#[test]
fn frontmatter_omits_urls_for_none_empty_or_page_property_override() {
    let page_without_property = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: "<p>body</p>".to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: Some("https://example.com/display/TS/Test+Page".to_string()),
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };
    let page_with_property = Page {
        html: r#"
            <div data-macro-name="details">
                <table>
                    <tr><th>confluence_webui_url</th><td>manual-override</td></tr>
                </table>
            </div>
            <p>body</p>
        "#
        .to_string(),
        ..page_without_property.clone()
    };

    let none = page_to_markdown_with_options(
        &page_without_property,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(!none.contains("confluence_webui_url"));
    assert!(!none.contains("confluence_tinyui_url"));

    let empty = page_to_markdown_with_options(
        &Page {
            web_url: Some(String::new()),
            tiny_url: Some(String::new()),
            ..page_without_property.clone()
        },
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Both,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(!empty.contains("confluence_webui_url"));
    assert!(!empty.contains("confluence_tinyui_url"));

    let overridden = page_to_markdown_with_options(
        &page_with_property,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Both,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(overridden.contains("confluence_webui_url: manual-override"));
    assert!(!overridden.contains("https://example.com/display/TS/Test+Page"));
    assert!(!overridden.contains("confluence_tinyui_url"));
}

#[test]
fn page_metadata_frontmatter_is_configurable_and_skips_empty_fields() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TEAM".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: "<p>body</p>".to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(7),
        metadata: PageMetadata {
            created: Some("2024-08-15T08:34:12.000+02:00".to_string()),
            created_by: Some("Sam Creator".to_string()),
            last_modified: Some("2026-04-12T10:34:00.000+02:00".to_string()),
            last_modified_by: Some("Alex Johnson".to_string()),
        },
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let disabled = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(!disabled.contains("confluence_page_id"));
    assert!(!disabled.contains("confluence_space_key"));
    assert!(!disabled.contains("confluence_type"));
    assert!(!disabled.contains("confluence_created"));
    assert!(!disabled.contains("confluence_created_by"));
    assert!(!disabled.contains("confluence_last_modified"));
    assert!(!disabled.contains("confluence_last_modified_by"));
    assert!(!disabled.contains("confluence_version"));

    let enabled = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    for expected in [
        "confluence_page_id: '123'",
        "confluence_space_key: TEAM",
        "confluence_type: page",
        "confluence_created: '2024-08-15T08:34:12.000+02:00'",
        "confluence_created_by: Sam Creator",
        "confluence_last_modified: '2026-04-12T10:34:00.000+02:00'",
        "confluence_last_modified_by: Alex Johnson",
        "confluence_version: 7",
    ] {
        assert!(enabled.contains(expected), "{enabled}");
    }

    let empty_values = page_to_markdown_with_options(
        &Page {
            page_type: String::new(),
            metadata: PageMetadata {
                created_by: Some(String::new()),
                last_modified_by: Some(String::new()),
                ..page.metadata.clone()
            },
            ..page
        },
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(!empty_values.contains("confluence_type"));
    assert!(!empty_values.contains("confluence_created_by"));
    assert!(!empty_values.contains("confluence_last_modified_by"));
    assert!(empty_values.contains("confluence_page_id: '123'"));
}

#[test]
fn page_property_metadata_values_take_precedence_over_api_metadata() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TEAM".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <div data-macro-name="details">
                <table>
                    <tr><th>confluence_page_id</th><td>macro-page</td></tr>
                    <tr><th>confluence_type</th><td>macro-type</td></tr>
                    <tr><th>confluence_created</th><td>macro-created</td></tr>
                    <tr><th>confluence_created_by</th><td>macro-author</td></tr>
                </table>
            </div>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(7),
        metadata: PageMetadata {
            created: Some("2024-08-15T08:34:12.000+02:00".to_string()),
            created_by: Some("Sam Creator".to_string()),
            last_modified: None,
            last_modified_by: None,
        },
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    for expected in [
        "confluence_page_id: macro-page",
        "confluence_type: macro-type",
        "confluence_created: macro-created",
        "confluence_created_by: macro-author",
    ] {
        assert!(markdown.contains(expected), "{markdown}");
    }
    assert!(!markdown.contains("confluence_page_id: '123'"));
    assert!(!markdown.contains("2024-08-15T08:34:12.000+02:00"));
    assert!(!markdown.contains("Sam Creator"));
}

#[test]
fn confluence_frontmatter_values_with_yaml_sensitive_text_remain_valid_yaml() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TEAM".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <div data-macro-name="details">
                <table>
                    <tr><th>confluence_created_by</th><td>Macro: Author</td></tr>
                    <tr><th>confluence_webui_url</th><td>manual # override</td></tr>
                </table>
            </div>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: Some("https://example.com/display/TEAM/Test+Page".to_string()),
        tiny_url: None,
        version: Some(7),
        metadata: PageMetadata {
            created: Some("2024-08-15T08:34:12.000+02:00".to_string()),
            created_by: Some("Sam # Creator".to_string()),
            last_modified: None,
            last_modified_by: None,
        },
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::Webui,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("confluence_created_by: 'Macro: Author'"));
    assert!(markdown.contains("confluence_webui_url: 'manual # override'"));
    let frontmatter = frontmatter_yaml(&markdown);
    let parsed: serde_yaml::Value =
        serde_yaml::from_str(frontmatter).expect("front matter must remain YAML");
    assert_eq!(
        parsed["confluence_created_by"].as_str(),
        Some("Macro: Author")
    );
    assert_eq!(
        parsed["confluence_webui_url"].as_str(),
        Some("manual # override")
    );

    let api_markdown = page_to_markdown_with_options(
        &Page {
            html: "<p>body</p>".to_string(),
            metadata: PageMetadata {
                created_by: Some("Sam # Creator".to_string()),
                last_modified_by: Some("Alex: Johnson".to_string()),
                ..page.metadata.clone()
            },
            ..page.clone()
        },
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );
    assert!(api_markdown.contains("confluence_created_by: 'Sam # Creator'"));
    assert!(api_markdown.contains("confluence_last_modified_by: 'Alex: Johnson'"));
    let parsed: serde_yaml::Value =
        serde_yaml::from_str(frontmatter_yaml(&api_markdown)).expect("API metadata YAML");
    assert_eq!(
        parsed["confluence_created_by"].as_str(),
        Some("Sam # Creator")
    );
    assert_eq!(
        parsed["confluence_last_modified_by"].as_str(),
        Some("Alex: Johnson")
    );
}

#[test]
fn confluence_frontmatter_yaml_implicit_scalars_remain_strings() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TEAM".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"
            <div data-macro-name="details">
                <table>
                    <tr><th>confluence_page_id</th><td>123</td></tr>
                    <tr><th>confluence_type</th><td>true</td></tr>
                    <tr><th>confluence_space_key</th><td>null</td></tr>
                </table>
            </div>
        "#
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(7),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let markdown = page_to_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Frontmatter,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(markdown.contains("confluence_page_id: '123'"), "{markdown}");
    assert!(markdown.contains("confluence_type: 'true'"), "{markdown}");
    assert!(
        markdown.contains("confluence_space_key: 'null'"),
        "{markdown}"
    );
    let parsed: serde_yaml::Value =
        serde_yaml::from_str(frontmatter_yaml(&markdown)).expect("front matter must remain YAML");
    assert_eq!(parsed["confluence_page_id"].as_str(), Some("123"));
    assert_eq!(parsed["confluence_type"].as_str(), Some("true"));
    assert_eq!(parsed["confluence_space_key"].as_str(), Some("null"));
}

#[test]
fn inline_comment_markers_are_collected_for_comment_sidecars() {
    let page = Page {
        id: "123".to_string(),
        title: "My Page".to_string(),
        space_key: "TEAM".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r#"<p>A <span class="inline-comment-marker" data-ref="ref-1">marked <strong>excerpt</strong></span>.</p>"#
            .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.atlassian.net".to_string(),
        web_url: None,
        tiny_url: None,
        version: None,
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
    };

    let rendered = render_page_markdown_with_options(
        &page,
        PageMarkdownOptions {
            include_document_title: false,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions::default(),
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: false,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    );

    assert!(
        rendered.markdown.contains("A marked **excerpt**."),
        "{rendered:?}"
    );
    assert_eq!(
        rendered
            .inline_comment_markers
            .get("ref-1")
            .map(String::as_str),
        Some("marked **excerpt**")
    );
}

#[tokio::test]
async fn confluence_response_metadata_populates_page_model() {
    let page_body = r#"{
        "id": "123",
        "type": "blogpost",
        "title": "Test Page",
        "space": {"key": "TEAM", "name": "Team Space"},
        "body": {
            "storage": {"value": "<p>Hello</p>"},
            "export_view": {"value": "<table class=\"metadata-summary-macro\"><tr><td>Page A</td></tr></table>"}
        },
        "version": {
            "number": 7,
            "when": "2026-04-12T10:34:00.000+02:00",
            "by": {"displayName": "Alex Johnson"}
        },
        "history": {
            "created": "2024-08-15T08:34:12.000+02:00",
            "createdBy": {"displayName": "Sam Creator"}
        },
        "children": {
            "attachment": {
                "results": [
                    {
                        "id": "88888",
                        "title": "Video Agenzia Entrate (2)",
                        "version": {"number": 3},
                        "extensions": {
                            "fileId": "f5a14888-2775-4394-b5a4-ac0ffc0c39f5",
                            "mediaType": "video/mp4",
                            "comment": "draw.io preview"
                        }
                    }
                ]
            }
        },
        "ancestors": []
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        page_body,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!("{}/spaces/TEAM/pages/123/Test+Page", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0].contains("history"),
        "metadata fetch must request history expansion: {}",
        requests[0]
    );
    assert!(
        requests[0].contains("body.export_view"),
        "frozen page properties reports require export-view expansion: {}",
        requests[0]
    );
    assert!(
        requests[0].contains("children.attachment.metadata")
            && requests[0].contains("children.attachment.extensions"),
        "attachment link rewriting requires attachment expansion: {}",
        requests[0]
    );
    assert_eq!(page.page_type, "blogpost");
    assert_eq!(page.space_name, "Team Space");
    assert!(page.body_export.contains("Page A"), "{page:?}");
    assert_eq!(page.attachments.len(), 1);
    assert_eq!(page.attachments[0].id, "88888");
    assert_eq!(
        page.attachments[0].file_id,
        "f5a14888-2775-4394-b5a4-ac0ffc0c39f5"
    );
    assert_eq!(page.attachments[0].version, Some(3));
    assert_eq!(page.attachments[0].media_type, "video/mp4");
    assert_eq!(page.attachments[0].comment, "draw.io preview");
    assert_eq!(
        page.metadata.created.as_deref(),
        Some("2024-08-15T08:34:12.000+02:00")
    );
    assert_eq!(page.metadata.created_by.as_deref(), Some("Sam Creator"));
    assert_eq!(
        page.metadata.last_modified.as_deref(),
        Some("2026-04-12T10:34:00.000+02:00")
    );
    assert_eq!(
        page.metadata.last_modified_by.as_deref(),
        Some("Alex Johnson")
    );
}

#[tokio::test]
async fn confluence_response_fetches_missing_attachment_details_from_child_endpoint() {
    let page_body = r#"{
        "id": "123",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TEAM", "name": "Team Space"},
        "body": {"storage": {"value": "<p>Hello</p>"}},
        "children": {
            "attachment": {
                "results": [
                    {"id": "att-1", "title": "Process.drawio"}
                ]
            }
        },
        "ancestors": []
    }"#;
    let attachment_body = r#"{
        "results": [
            {
                "id": "att-1",
                "title": "Process.drawio",
                "version": {"number": 2},
                "extensions": {
                    "fileId": "process-source",
                    "mediaType": "application/vnd.jgraph.mxfile",
                    "comment": "draw.io diagram"
                },
                "_links": {
                    "download": "/download/attachments/123/Process.drawio?api=v2"
                }
            }
        ]
    }"#;
    let server = crate::http::MockHttpServer::respond_sequence(vec![
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_body,
        ),
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_body,
        ),
    ]);
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!("{}/spaces/TEAM/pages/123/Test+Page", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].starts_with("GET /rest/api/content/123/child/attachment?"),
        "{requests:?}"
    );
    assert!(
        requests[1].contains("expand=metadata%2Cextensions"),
        "{requests:?}"
    );
    assert_eq!(page.attachments.len(), 1);
    assert_eq!(page.attachments[0].file_id, "process-source");
    assert_eq!(
        page.attachments[0].media_type,
        "application/vnd.jgraph.mxfile"
    );
    assert_eq!(page.attachments[0].comment, "draw.io diagram");
}

#[tokio::test]
async fn cloud_response_fetches_drawio_attachment_details_from_v2_endpoint() {
    let page_body = r#"{
        "id": "123",
        "title": "Test Page",
        "type": "page",
        "space": {"key": "TEAM", "name": "Team Space"},
        "body": {
            "storage": {
                "value": "<ac:structured-macro ac:name=\"drawio\"><ac:parameter ac:name=\"diagramName\">Process.drawio</ac:parameter></ac:structured-macro>"
            }
        },
        "ancestors": []
    }"#;
    let attachment_body = r#"{
        "results": [
            {
                "id": "att-1",
                "title": "Process.drawio",
                "mediaType": "application/vnd.jgraph.mxfile",
                "comment": "draw.io diagram",
                "fileId": "process-source",
                "downloadLink": "/download/attachments/123/Process.drawio?api=v2",
                "version": {"number": 2}
            }
        ],
        "_links": {}
    }"#;
    let server = crate::http::MockHttpServer::respond_sequence(vec![
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_body,
        ),
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            attachment_body,
        ),
    ]);
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!(
        "{}/ex/confluence/cloud-123/spaces/TEAM/pages/123/Test+Page",
        server.base_url()
    );

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 2);
    assert!(
        requests[1].starts_with("GET /ex/confluence/cloud-123/api/v2/pages/123/attachments?"),
        "{requests:?}"
    );
    assert_eq!(page.attachments.len(), 1);
    assert_eq!(page.attachments[0].file_id, "process-source");
    assert_eq!(
        page.attachments[0].media_type,
        "application/vnd.jgraph.mxfile"
    );
    assert_eq!(page.attachments[0].comment, "draw.io diagram");
    assert_eq!(
        page.attachments[0].download_path.as_deref(),
        Some("/download/attachments/123/Process.drawio?api=v2")
    );
}

#[tokio::test]
async fn confluence_response_prefers_view_html_for_page_markdown() {
    let page_body = r#"{
        "id": "123",
        "type": "page",
        "title": "Test Page",
        "space": {"key": "TEAM", "name": "Team Space"},
        "body": {
            "storage": {"value": "<p><ac:image><ri:attachment ri:filename=\"Image.png\" /></ac:image></p><ac:link><ri:attachment ri:filename=\"Spec.pdf\" /></ac:link><table><tr><th>Name</th><th>Status</th></tr><tr><td>Plan</td><td>Ready</td></tr></table>"},
            "view": {"value": "<p><img src=\"/download/attachments/123/Image.png\" alt=\"Image.png\" /></p><p><a href=\"/download/attachments/123/Spec.pdf\">Spec.pdf</a></p><div data-macro-name=\"details\"><table><tr><th>When</th><th>Who</th></tr><tr><td>2026-05-31</td><td>Alice changed the page</td></tr></table></div>"}
        },
        "version": {"number": 1},
        "ancestors": []
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        page_body,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!("{}/spaces/TEAM/pages/123/Test+Page", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");
    server.join();
    let markdown = page_to_markdown(&page, false);

    assert!(page.body_storage.contains("<ac:image>"), "{page:?}");
    assert!(
        page.html.contains("data-macro-name=\"details\""),
        "{page:?}"
    );
    assert!(markdown.contains("Image.png"), "{markdown}");
    assert!(markdown.contains("Spec.pdf"), "{markdown}");
    assert!(markdown.contains("Alice changed the page"), "{markdown}");
    assert!(markdown.contains("| When | Who |"), "{markdown}");
    assert!(!markdown.contains("| Name | Status |"), "{markdown}");
    assert!(!markdown.contains("<ac:image>"), "{markdown}");
}

#[tokio::test]
async fn confluence_page_comments_filter_resolved_and_map_metadata() {
    let body = r#"{
        "results": [
            {
                "id": "open1",
                "extensions": {
                    "inlineProperties": {"markerRef": "ref-1"},
                    "resolution": {"status": "open"}
                },
                "history": {
                    "createdBy": {"displayName": "Alice"},
                    "createdDate": "2026-04-01T10:00:00Z"
                },
                "body": {"view": {"value": "<p>open one</p>"}}
            },
            {
                "id": "resolved1",
                "extensions": {"resolution": {"status": "resolved"}},
                "history": {
                    "createdBy": {"displayName": "Bob"},
                    "createdDate": "2026-04-02T10:00:00Z"
                },
                "body": {"view": {"value": "<p>resolved one</p>"}}
            },
            {
                "id": "open2",
                "extensions": {"resolution": {"status": "open"}},
                "history": {
                    "createdBy": {"displayName": "Carol"},
                    "createdDate": "2026-04-03T10:00:00Z"
                },
                "body": {"view": {"value": "<p>open two</p>"}}
            }
        ],
        "_links": {}
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        body,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");

    let comments = client
        .page_comments(&server.base_url(), "123", CommentLocation::Inline)
        .await
        .expect("fetch comments");

    let requests = server.requests();
    server.join();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].id, "open1");
    assert_eq!(comments[0].marker_ref.as_deref(), Some("ref-1"));
    assert_eq!(comments[0].author, "Alice");
    assert_eq!(comments[0].created_date, "2026-04-01T10:00:00Z");
    assert_eq!(comments[0].body_html, "<p>open one</p>");
    assert_eq!(comments[1].id, "open2");
    assert!(
        requests[0].contains("location=inline")
            && requests[0].contains("extensions.inlineProperties")
            && requests[0].contains("extensions.resolution"),
        "{}",
        requests[0]
    );
}

#[tokio::test]
async fn confluence_page_comments_follow_same_base_next_links() {
    let first_page = r#"{
        "results": [
            {
                "id": "open1",
                "extensions": {"resolution": {"status": "open"}},
                "history": {
                    "createdBy": {"displayName": "Alice"},
                    "createdDate": "2026-04-01T10:00:00Z"
                },
                "body": {"view": {"value": "<p>open one</p>"}}
            }
        ],
        "_links": {"next": "/rest/api/content/123/child/comment?start=50&limit=50"}
    }"#;
    let second_page = r#"{
        "results": [
            {
                "id": "open2",
                "extensions": {"resolution": {"status": "open"}},
                "history": {
                    "createdBy": {"displayName": "Carol"},
                    "createdDate": "2026-04-03T10:00:00Z"
                },
                "body": {"view": {"value": "<p>open two</p>"}}
            }
        ],
        "_links": {}
    }"#;
    let server = crate::http::MockHttpServer::respond_sequence(vec![
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            first_page,
        ),
        crate::http::MockHttpResponse::new(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            second_page,
        ),
    ]);
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");

    let comments = client
        .page_comments(&server.base_url(), "123", CommentLocation::Footer)
        .await
        .expect("fetch paginated comments");

    let requests = server.requests();
    server.join();
    assert_eq!(
        comments
            .iter()
            .map(|comment| comment.id.as_str())
            .collect::<Vec<_>>(),
        ["open1", "open2"]
    );
    assert!(
        requests[1].starts_with("GET /rest/api/content/123/child/comment?start=50&limit=50 "),
        "{}",
        requests[1]
    );
}

#[tokio::test]
async fn confluence_page_comments_reject_cross_base_next_links() {
    let first_page = r#"{
        "results": [],
        "_links": {"next": "https://evil.example/rest/api/content/123/child/comment?start=50"}
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        first_page,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");

    let error = client
        .page_comments(&server.base_url(), "123", CommentLocation::Footer)
        .await
        .expect_err("cross-base next link must fail before follow-up request");

    let requests = server.requests();
    server.join();
    assert_eq!(requests.len(), 1);
    assert!(
        error
            .to_string()
            .contains("pagination link must stay under base URL"),
        "{error:#}"
    );
}

fn frontmatter_yaml(markdown: &str) -> &str {
    let body = markdown
        .strip_prefix("---\n")
        .expect("markdown must start with front matter");
    let (frontmatter, _) = body
        .split_once("\n---\n")
        .expect("markdown must close front matter");
    frontmatter
}

#[tokio::test]
async fn confluence_response_links_build_webui_and_tinyui_urls() {
    let page_body = r#"{
        "id": "123",
        "title": "Test Page",
        "space": {"key": "TEST"},
        "body": {"storage": {"value": "<p>Hello</p>"}},
        "ancestors": [],
        "_links": {
            "base": "https://example.atlassian.net/wiki/",
            "webui": "/spaces/TEST/pages/123/Test+Page",
            "tinyui": "/x/AbCdEf"
        }
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        page_body,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let url = format!("{}/spaces/TEST/pages/123/Test+Page", server.base_url());

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    server.join();
    assert_eq!(
        page.web_url.as_deref(),
        Some("https://example.atlassian.net/wiki/spaces/TEST/pages/123/Test+Page")
    );
    assert_eq!(
        page.tiny_url.as_deref(),
        Some("https://example.atlassian.net/wiki/x/AbCdEf")
    );
}

#[tokio::test]
async fn confluence_response_links_without_item_base_fall_back_to_request_base_url() {
    let page_body = r#"{
        "id": "123",
        "title": "Test Page",
        "space": {"key": "TEST"},
        "body": {"storage": {"value": "<p>Hello</p>"}},
        "ancestors": [],
        "_links": {
            "webui": "/display/TEST/Test+Page",
            "tinyui": "/x/AbCdEf"
        }
    }"#;
    let server = crate::http::MockHttpServer::respond_once(
        "HTTP/1.1 200 OK",
        &[("content-type", "application/json")],
        page_body,
    );
    let client =
        ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
    let base_url = server.base_url();
    let url = format!("{base_url}/spaces/TEST/pages/123/Test+Page");

    let page = client
        .page_from_url(&url)
        .await
        .expect("page fetch succeeds");

    server.join();
    assert_eq!(
        page.web_url.as_deref(),
        Some(format!("{base_url}/display/TEST/Test+Page").as_str())
    );
    assert_eq!(
        page.tiny_url.as_deref(),
        Some(format!("{base_url}/x/AbCdEf").as_str())
    );
}

#[tokio::test]
async fn confluence_response_links_missing_or_invalid_yield_no_urls() {
    for page_body in [
        r#"{
            "id": "123",
            "title": "Test Page",
            "space": {"key": "TEST"},
            "body": {"storage": {"value": "<p>Hello</p>"}},
            "ancestors": []
        }"#,
        r#"{
            "id": "123",
            "title": "Test Page",
            "space": {"key": "TEST"},
            "body": {"storage": {"value": "<p>Hello</p>"}},
            "ancestors": [],
            "_links": "broken"
        }"#,
        r#"{
            "id": "123",
            "title": "Test Page",
            "space": {"key": "TEST"},
            "body": {"storage": {"value": "<p>Hello</p>"}},
            "ancestors": [],
            "_links": {"base": "https://example.atlassian.net/wiki"}
        }"#,
    ] {
        let server = crate::http::MockHttpServer::respond_once(
            "HTTP/1.1 200 OK",
            &[("content-type", "application/json")],
            page_body,
        );
        let client =
            ConfluenceClient::new(AppConfig::default()).expect("create Confluence client for test");
        let url = format!("{}/spaces/TEST/pages/123/Test+Page", server.base_url());

        let page = client
            .page_from_url(&url)
            .await
            .expect("page fetch succeeds");

        server.join();
        assert!(page.web_url.is_none(), "{page_body}");
        assert!(page.tiny_url.is_none(), "{page_body}");
    }
}

#[test]
fn page_markdown_preserves_nested_table_html_in_main_output() {
    let page = Page {
        id: "123".to_string(),
        title: "Test Page".to_string(),
        space_key: "TS".to_string(),
        space_name: String::new(),
        page_type: "page".to_string(),
        html: r"
            <table>
                <tr><td>Outer</td></tr>
                <tr><td><table><tr><td>Inner</td></tr></table></td></tr>
            </table>
        "
        .to_string(),
        body_storage: String::new(),
        body_export: String::new(),
        editor2: String::new(),
        base_url: "https://example.com".to_string(),
        web_url: None,
        tiny_url: None,
        version: Some(1),
        metadata: PageMetadata::default(),
        ancestors: Vec::new(),
        attachments: Vec::new(),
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
