use std::collections::BTreeMap;
use std::fmt::Write as _;

use dom_query::Document;
use quick_html2md::{MarkdownOptions, html_to_markdown_with_options};

use crate::confluence::Page;

mod attachment_links;
mod drawio;
mod image_captions;
mod page_links;
mod page_properties;
mod rich_formatting;
mod tables;

pub use attachment_links::{AttachmentHrefStyle, AttachmentLinkOptions, AttachmentLinkTarget};
pub use drawio::{
    extract_mermaid_data, format_drawio_markdown, format_mermaid_markdown, load_and_parse_drawio,
    load_and_parse_drawio_with_links, load_and_parse_drawio_with_preview, load_drawio_file,
    parse_mermaid_json,
};
pub use image_captions::parse_image_captions;
pub use page_links::{PageLinkOptions, PageLinkStyle, PageLinkTarget};
pub use page_properties::{
    PagePropertiesConversion, PagePropertiesFormat, PagePropertiesReportFormat,
    PagePropertiesReportOptions, convert_page_properties,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfluenceUrlFrontmatterMode {
    None,
    Webui,
    Tinyui,
    Both,
}

impl ConfluenceUrlFrontmatterMode {
    #[must_use]
    pub fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "webui" => Some(Self::Webui),
            "tinyui" => Some(Self::Tinyui),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    const fn includes_webui(self) -> bool {
        matches!(self, Self::Webui | Self::Both)
    }

    const fn includes_tinyui(self) -> bool {
        matches!(self, Self::Tinyui | Self::Both)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IncludeMacroMode {
    Inline,
    Transclusion,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageMarkdownOptions<'a> {
    pub include_document_title: bool,
    pub page_properties_format: PagePropertiesFormat,
    pub page_properties_report: PagePropertiesReportOptions<'a>,
    pub confluence_url_mode: ConfluenceUrlFrontmatterMode,
    pub include_page_metadata: bool,
    pub conversion: MarkdownConversionOptions,
    pub drawio_diagrams: DrawioDiagramOptions<'a>,
    pub page_links: PageLinkOptions<'a>,
    pub attachment_links: AttachmentLinkOptions<'a>,
}

impl PageMarkdownOptions<'_> {
    #[must_use]
    pub const fn new(include_document_title: bool) -> Self {
        Self {
            include_document_title,
            page_properties_format: PagePropertiesFormat::Table,
            page_properties_report: PagePropertiesReportOptions {
                format: PagePropertiesReportFormat::Frozen,
                source_path: None,
                rendered_html: None,
            },
            confluence_url_mode: ConfluenceUrlFrontmatterMode::None,
            include_page_metadata: true,
            conversion: MarkdownConversionOptions::default_enabled(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions::disabled(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DrawioDiagramTarget<'a> {
    pub diagram_name: &'a str,
    pub replacement: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DrawioDiagramOptions<'a> {
    pub targets: &'a [DrawioDiagramTarget<'a>],
}

impl DrawioDiagramOptions<'_> {
    #[must_use]
    pub const fn disabled() -> Self {
        Self { targets: &[] }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MarkdownConversionOptions {
    pub rich_formatting: RichFormattingOptions,
    pub tables: TableConversionOptions,
    pub image_captions: bool,
}

impl MarkdownConversionOptions {
    #[must_use]
    pub const fn default_enabled() -> Self {
        Self {
            rich_formatting: RichFormattingOptions::default_enabled(),
            tables: TableConversionOptions::default_enabled(),
            image_captions: false,
        }
    }
}

impl Default for MarkdownConversionOptions {
    fn default() -> Self {
        Self::default_enabled()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RichFormattingOptions {
    pub enable_highlights: bool,
    pub enable_font_colors: bool,
    pub enable_status_badges: bool,
}

impl RichFormattingOptions {
    #[must_use]
    pub const fn default_enabled() -> Self {
        Self {
            enable_highlights: true,
            enable_font_colors: true,
            enable_status_badges: true,
        }
    }
}

impl Default for RichFormattingOptions {
    fn default() -> Self {
        Self::default_enabled()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableConversionOptions {
    pub enable_cell_highlights: bool,
}

impl TableConversionOptions {
    #[must_use]
    pub const fn default_enabled() -> Self {
        Self {
            enable_cell_highlights: true,
        }
    }
}

impl Default for TableConversionOptions {
    fn default() -> Self {
        Self::default_enabled()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderedPageMarkdown {
    pub markdown: String,
    pub inline_comment_markers: BTreeMap<String, String>,
}

#[must_use]
pub fn page_to_markdown(page: &Page, include_document_title: bool) -> String {
    page_to_markdown_with_options(page, PageMarkdownOptions::new(include_document_title))
}

#[must_use]
pub fn page_to_markdown_with_options(page: &Page, options: PageMarkdownOptions<'_>) -> String {
    render_page_markdown_with_options_and_marker_capture(page, options, false).markdown
}

#[must_use]
pub fn render_page_markdown_with_options(
    page: &Page,
    options: PageMarkdownOptions<'_>,
) -> RenderedPageMarkdown {
    render_page_markdown_with_options_and_marker_capture(page, options, true)
}

#[must_use]
pub fn render_page_markdown_with_options_and_marker_capture(
    page: &Page,
    options: PageMarkdownOptions<'_>,
    capture_inline_comment_markers: bool,
) -> RenderedPageMarkdown {
    let page_properties = page_properties::preprocess_page_properties_with_report(
        &page.html,
        options.page_properties_format,
        options.page_properties_report,
    );
    let inline_comment_markers = if capture_inline_comment_markers {
        inline_comment_markers(&page_properties.html)
    } else {
        BTreeMap::new()
    };
    let body = storage_body_to_markdown_with_context_options_and_attachment_links(
        &page_properties.html,
        &page.editor2,
        &page.body_storage,
        StorageMarkdownPipelineOptions {
            include_macro_mode: IncludeMacroMode::Inline,
            conversion: options.conversion,
            drawio_diagrams: options.drawio_diagrams,
            page_links: options.page_links,
            attachment_links: options.attachment_links,
        },
    );

    let mut output = String::new();
    output.push_str("---\n");
    let page_properties = page_properties.properties;
    if options.include_page_metadata {
        write_page_metadata(&mut output, page, &page_properties);
    }
    if options.confluence_url_mode.includes_webui()
        && let Some(web_url) = &page.web_url
        && !web_url.is_empty()
        && !page_properties.contains_key("confluence_webui_url")
    {
        write_frontmatter_plain_or_quoted(&mut output, "confluence_webui_url", web_url);
    }
    if options.confluence_url_mode.includes_tinyui()
        && let Some(tiny_url) = &page.tiny_url
        && !tiny_url.is_empty()
        && !page_properties.contains_key("confluence_tinyui_url")
    {
        write_frontmatter_plain_or_quoted(&mut output, "confluence_tinyui_url", tiny_url);
    }
    for (key, value) in page_properties {
        if is_confluence_frontmatter_key(&key) {
            write_frontmatter_plain_or_quoted(&mut output, &key, &value);
        } else {
            let _ = writeln!(output, "{key}: \"{}\"", escape_yaml(&value));
        }
    }
    output.push_str("---\n\n");

    if options.include_document_title {
        output.push_str("# ");
        output.push_str(&page.title);
        output.push_str("\n\n");
    }
    output.push_str(&body);
    output.push('\n');
    RenderedPageMarkdown {
        markdown: output,
        inline_comment_markers,
    }
}

fn inline_comment_markers(html: &str) -> BTreeMap<String, String> {
    let document = Document::fragment(html);
    let mut markers = BTreeMap::new();
    for node in document.select(".inline-comment-marker").nodes() {
        let Some(reference) = node
            .attr("data-ref")
            .filter(|reference| !reference.is_empty())
        else {
            continue;
        };
        markers
            .entry(reference.to_string())
            .or_insert_with(|| storage_body_to_markdown(&node.inner_html()));
    }
    markers
}

fn write_page_metadata(
    output: &mut String,
    page: &Page,
    page_properties: &std::collections::BTreeMap<String, String>,
) {
    write_frontmatter_single_quoted_if_absent(
        output,
        page_properties,
        "confluence_page_id",
        &page.id,
    );
    write_frontmatter_raw_if_absent(
        output,
        page_properties,
        "confluence_space_key",
        &page.space_key,
    );
    write_frontmatter_raw_if_absent(output, page_properties, "confluence_type", &page.page_type);
    if let Some(created) = &page.metadata.created {
        write_frontmatter_single_quoted_if_absent(
            output,
            page_properties,
            "confluence_created",
            created,
        );
    }
    if let Some(created_by) = &page.metadata.created_by {
        write_frontmatter_raw_if_absent(
            output,
            page_properties,
            "confluence_created_by",
            created_by,
        );
    }
    if let Some(last_modified) = &page.metadata.last_modified {
        write_frontmatter_single_quoted_if_absent(
            output,
            page_properties,
            "confluence_last_modified",
            last_modified,
        );
    }
    if let Some(last_modified_by) = &page.metadata.last_modified_by {
        write_frontmatter_raw_if_absent(
            output,
            page_properties,
            "confluence_last_modified_by",
            last_modified_by,
        );
    }
    if let Some(version) = page.version
        && !page_properties.contains_key("confluence_version")
    {
        let _ = writeln!(output, "confluence_version: {version}");
    }
}

fn write_frontmatter_raw_if_absent(
    output: &mut String,
    page_properties: &std::collections::BTreeMap<String, String>,
    key: &str,
    value: &str,
) {
    if value.is_empty() || page_properties.contains_key(key) {
        return;
    }
    write_frontmatter_plain_or_quoted(output, key, value);
}

fn write_frontmatter_single_quoted_if_absent(
    output: &mut String,
    page_properties: &std::collections::BTreeMap<String, String>,
    key: &str,
    value: &str,
) {
    if value.is_empty() || page_properties.contains_key(key) {
        return;
    }
    let _ = writeln!(output, "{key}: '{}'", value.replace('\'', "''"));
}

fn write_frontmatter_plain_or_quoted(output: &mut String, key: &str, value: &str) {
    if is_yaml_plain_safe(value) {
        let _ = writeln!(output, "{key}: {value}");
    } else {
        let _ = writeln!(output, "{key}: '{}'", value.replace('\'', "''"));
    }
}

fn is_yaml_plain_safe(value: &str) -> bool {
    if value.is_empty()
        || value.trim() != value
        || value.contains('\n')
        || value.contains('\r')
        || value.contains(": ")
        || value.contains(" #")
    {
        return false;
    }
    if value.chars().next().is_some_and(|ch| {
        matches!(
            ch,
            '-' | '?'
                | ':'
                | ','
                | '['
                | ']'
                | '{'
                | '}'
                | '#'
                | '&'
                | '*'
                | '!'
                | '|'
                | '>'
                | '\''
                | '"'
                | '%'
                | '@'
                | '`'
        )
    }) {
        return false;
    }
    matches!(
        serde_yaml::from_str::<serde_yaml::Value>(value),
        Ok(serde_yaml::Value::String(parsed)) if parsed == value
    )
}

fn is_confluence_frontmatter_key(key: &str) -> bool {
    matches!(
        key,
        "confluence_page_id"
            | "confluence_space_key"
            | "confluence_type"
            | "confluence_created"
            | "confluence_created_by"
            | "confluence_last_modified"
            | "confluence_last_modified_by"
            | "confluence_version"
            | "confluence_webui_url"
            | "confluence_tinyui_url"
    )
}

#[must_use]
pub fn storage_body_to_markdown(html: &str) -> String {
    storage_body_to_markdown_with_editor2(html, "")
}

#[must_use]
pub fn storage_body_to_markdown_with_editor2(html: &str, editor2: &str) -> String {
    storage_body_to_markdown_with_include_mode(html, editor2, IncludeMacroMode::Inline)
}

#[must_use]
pub fn storage_body_to_markdown_with_include_mode(
    html: &str,
    editor2: &str,
    include_macro_mode: IncludeMacroMode,
) -> String {
    storage_body_to_markdown_with_context(html, editor2, "", include_macro_mode)
}

#[must_use]
pub fn storage_body_to_markdown_with_context(
    html: &str,
    editor2: &str,
    body_storage: &str,
    include_macro_mode: IncludeMacroMode,
) -> String {
    storage_body_to_markdown_with_context_and_options(
        html,
        editor2,
        body_storage,
        include_macro_mode,
        MarkdownConversionOptions::default(),
        PageLinkOptions::disabled(),
    )
}

#[must_use]
pub fn storage_body_to_markdown_with_options(
    html: &str,
    options: MarkdownConversionOptions,
) -> String {
    storage_body_to_markdown_with_context_and_options(
        html,
        "",
        "",
        IncludeMacroMode::Inline,
        options,
        PageLinkOptions::disabled(),
    )
}

#[must_use]
pub fn storage_body_to_markdown_with_page_links(
    html: &str,
    page_links: PageLinkOptions<'_>,
) -> String {
    storage_body_to_markdown_with_context_and_options(
        html,
        "",
        "",
        IncludeMacroMode::Inline,
        MarkdownConversionOptions::default(),
        page_links,
    )
}

#[must_use]
pub fn storage_body_to_markdown_with_context_and_options(
    html: &str,
    editor2: &str,
    body_storage: &str,
    include_macro_mode: IncludeMacroMode,
    conversion_options: MarkdownConversionOptions,
    page_links: PageLinkOptions<'_>,
) -> String {
    storage_body_to_markdown_with_context_options_and_attachment_links(
        html,
        editor2,
        body_storage,
        StorageMarkdownPipelineOptions {
            include_macro_mode,
            conversion: conversion_options,
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links,
            attachment_links: AttachmentLinkOptions::disabled(),
        },
    )
}

#[must_use]
pub fn storage_body_to_markdown_with_attachment_links(
    html: &str,
    attachment_links: AttachmentLinkOptions<'_>,
) -> String {
    storage_body_to_markdown_with_context_options_and_attachment_links(
        html,
        "",
        "",
        StorageMarkdownPipelineOptions {
            include_macro_mode: IncludeMacroMode::Inline,
            conversion: MarkdownConversionOptions::default(),
            drawio_diagrams: DrawioDiagramOptions::disabled(),
            page_links: PageLinkOptions::disabled(),
            attachment_links,
        },
    )
}

#[derive(Clone, Copy)]
struct StorageMarkdownPipelineOptions<'a> {
    include_macro_mode: IncludeMacroMode,
    conversion: MarkdownConversionOptions,
    drawio_diagrams: DrawioDiagramOptions<'a>,
    page_links: PageLinkOptions<'a>,
    attachment_links: AttachmentLinkOptions<'a>,
}

#[must_use]
fn storage_body_to_markdown_with_context_options_and_attachment_links(
    html: &str,
    editor2: &str,
    body_storage: &str,
    pipeline_options: StorageMarkdownPipelineOptions<'_>,
) -> String {
    let options = MarkdownOptions::new()
        .include_links(true)
        .include_images(true)
        .preserve_tables(true)
        .preserve_code(true)
        .preserve_lists(true)
        .preserve_blockquotes(true);

    let storage_code_macros = preprocess_confluence_storage_code_macros(html);
    let html = normalize_html_unicode_whitespace(&storage_code_macros.html);
    let html = preprocess_confluence_emoticons(&html);
    let html =
        preprocess_confluence_include_macros(&html, editor2, pipeline_options.include_macro_mode);
    let html = preprocess_confluence_plantuml(&html, editor2, body_storage);
    let html = preprocess_confluence_drawio(
        &html,
        editor2,
        body_storage,
        pipeline_options.drawio_diagrams,
    );
    let html = preprocess_confluence_alerts(&html, editor2);
    let image_captions = image_captions::preprocess(
        &html,
        body_storage,
        pipeline_options.conversion.image_captions,
    );
    let html = image_captions.html.as_ref();
    let attachment_links = attachment_links::preprocess(html, pipeline_options.attachment_links);
    let html = attachment_links.html.as_ref();
    let page_links = page_links::preprocess(html, pipeline_options.page_links);
    let html = page_links.html.as_str();
    let rich_formatting = rich_formatting::preprocess(
        html,
        rich_formatting::Options {
            enable_highlights: pipeline_options
                .conversion
                .rich_formatting
                .enable_highlights,
            enable_font_colors: pipeline_options
                .conversion
                .rich_formatting
                .enable_font_colors,
            enable_status_badges: pipeline_options
                .conversion
                .rich_formatting
                .enable_status_badges,
        },
    );
    let html = rich_formatting.html.as_str();
    let tables = tables::preprocess(
        html,
        tables::Options {
            enable_cell_highlights: pipeline_options
                .conversion
                .rich_formatting
                .enable_highlights
                && pipeline_options.conversion.tables.enable_cell_highlights,
        },
    );
    let html = tables.html.as_str();
    let wrapped_html = format!("<div>{html}</div>");
    let markdown = html_to_markdown_with_options(&wrapped_html, &options);
    let markdown = tables::replace_placeholders(markdown.trim(), &tables);
    let markdown = rich_formatting::replace_placeholders(&markdown, &rich_formatting);
    let markdown = page_links::replace_placeholders(&markdown, &page_links);
    let markdown = attachment_links::replace_placeholders(&markdown, &attachment_links);
    let markdown = image_captions::replace_placeholders(&markdown, &image_captions);
    let markdown = replace_storage_code_macro_placeholders(markdown.as_ref(), &storage_code_macros);
    rich_formatting::escape_plain_square_brackets(&markdown)
}

#[must_use]
pub fn normalize_unicode_whitespace(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_whitespace() && !matches!(ch, ' ' | '\n' | '\r' | '\t') {
                ' '
            } else {
                ch
            }
        })
        .collect()
}

fn normalize_html_unicode_whitespace(html: &str) -> String {
    let html = normalize_unicode_whitespace(html)
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&#xA0;", " ")
        .replace("&#xa0;", " ");
    move_inline_boundary_spaces(&html)
}

fn move_inline_boundary_spaces(html: &str) -> String {
    const INLINE_SELECTOR: &str = "em, strong, code, i, b, del, s, strike, u";

    let document = Document::fragment(html);
    let nodes = document.select(INLINE_SELECTOR).nodes().to_vec();
    for node in nodes.into_iter().rev() {
        let Some(tag_name) = inline_whitespace_tag_name(&node) else {
            continue;
        };
        let inner = node.inner_html().to_string();
        let trimmed_inner = trim_inline_boundary_html(&inner);
        let leading_space = previous_sibling_ends_with_non_whitespace(&node);
        let trailing_space = next_sibling_starts_with_non_whitespace(&node);
        if trimmed_inner == inner && !leading_space && !trailing_space {
            continue;
        }

        let replacement = format!(
            "{}<{tag_name}>{}</{tag_name}>{}",
            if leading_space { " " } else { "" },
            trimmed_inner,
            if trailing_space { " " } else { "" }
        );
        node.replace_with_html(replacement);
    }
    document.inner_html().to_string()
}

fn inline_whitespace_tag_name(node: &dom_query::Node<'_>) -> Option<&'static str> {
    ["em", "strong", "code", "i", "b", "del", "s", "strike", "u"]
        .into_iter()
        .find(|tag_name| node.is(tag_name))
}

fn trim_inline_boundary_html(html: &str) -> String {
    let document = Document::fragment(html);
    let nodes = document
        .root()
        .descendants_it()
        .filter(dom_query::NodeRef::is_text)
        .collect::<Vec<_>>();
    trim_start_text_boundary(&nodes);
    trim_end_text_boundary(&nodes);
    document.inner_html().to_string()
}

fn trim_start_text_boundary(nodes: &[dom_query::Node<'_>]) {
    for node in nodes {
        let text = node.text().to_string();
        let trimmed = text.trim_start();
        if trimmed.len() != text.len() {
            node.set_text(trimmed);
        }
        if !trimmed.is_empty() {
            break;
        }
    }
}

fn trim_end_text_boundary(nodes: &[dom_query::Node<'_>]) {
    for node in nodes.iter().rev() {
        let text = node.text().to_string();
        let trimmed = text.trim_end();
        if trimmed.len() != text.len() {
            node.set_text(trimmed);
        }
        if !trimmed.is_empty() {
            break;
        }
    }
}

fn previous_sibling_ends_with_non_whitespace(node: &dom_query::Node<'_>) -> bool {
    node.prev_sibling()
        .is_some_and(|sibling| ends_with_non_whitespace(sibling.text().as_ref()))
}

fn next_sibling_starts_with_non_whitespace(node: &dom_query::Node<'_>) -> bool {
    node.next_sibling()
        .is_some_and(|sibling| starts_with_non_whitespace(sibling.text().as_ref()))
}

fn starts_with_non_whitespace(text: &str) -> bool {
    text.chars().next().is_some_and(|ch| !ch.is_whitespace())
}

fn ends_with_non_whitespace(text: &str) -> bool {
    text.chars().last().is_some_and(|ch| !ch.is_whitespace())
}

fn escape_yaml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

struct StorageCodeMacroPreprocessed {
    html: String,
    placeholder_prefix: String,
    replacements: Vec<String>,
}

fn preprocess_confluence_storage_code_macros(html: &str) -> StorageCodeMacroPreprocessed {
    let placeholder_prefix = unique_storage_code_macro_placeholder_prefix(html);
    let mut replacements = Vec::new();
    let mut output = String::with_capacity(html.len());
    let mut offset = 0;

    for block in structured_macro_blocks(html) {
        let Some(name) = attr_value(block.opening_tag, "ac:name")
            .or_else(|| attr_value(block.opening_tag, "name"))
        else {
            continue;
        };
        let Some(language) = storage_code_macro_language(&name, block.body) else {
            continue;
        };
        let Some(source) = plain_text_body(block.body).filter(|source| !source.is_empty()) else {
            continue;
        };

        let placeholder = storage_code_macro_placeholder(&placeholder_prefix, replacements.len());
        replacements.push(format!("```{language}\n{source}\n```"));
        output.push_str(&html[offset..block.start]);
        output.push_str("<p>");
        output.push_str(&placeholder);
        output.push_str("</p>");
        offset = block.end;
    }

    let html = if replacements.is_empty() {
        html.to_string()
    } else {
        output.push_str(&html[offset..]);
        output
    };
    StorageCodeMacroPreprocessed {
        html,
        placeholder_prefix,
        replacements,
    }
}

fn storage_code_macro_language(macro_name: &str, block: &str) -> Option<String> {
    match macro_name {
        "html" => Some("html".to_string()),
        "code" => parameter_text(block, "language")
            .filter(|language| !language.is_empty())
            .or_else(|| Some(String::new())),
        _ => None,
    }
}

fn replace_storage_code_macro_placeholders(
    markdown: &str,
    preprocessed: &StorageCodeMacroPreprocessed,
) -> String {
    let mut output = markdown.to_string();
    for (index, replacement) in preprocessed.replacements.iter().enumerate() {
        output = replace_storage_code_macro_placeholder(
            &output,
            &storage_code_macro_placeholder(&preprocessed.placeholder_prefix, index),
            replacement,
        );
    }
    output
}

fn replace_storage_code_macro_placeholder(
    markdown: &str,
    placeholder: &str,
    replacement: &str,
) -> String {
    let mut output = String::with_capacity(markdown.len() + replacement.len());
    let mut offset = 0;
    while let Some(relative_start) = markdown[offset..].find(placeholder) {
        let start = offset + relative_start;
        output.push_str(&markdown[offset..start]);
        trim_trailing_inline_whitespace(&mut output);
        ensure_markdown_block_boundary(&mut output);
        output.push_str(replacement);

        offset = start + placeholder.len();
        consume_placeholder_suffix_whitespace(markdown, &mut offset);
        if offset < markdown.len() {
            output.push_str("\n\n");
        }
    }
    output.push_str(&markdown[offset..]);
    output
}

fn consume_placeholder_suffix_whitespace(markdown: &str, offset: &mut usize) {
    while let Some(remaining) = markdown.get(*offset..) {
        if remaining.starts_with("\r\n") {
            *offset += 2;
        } else if matches!(
            remaining.as_bytes().first(),
            Some(b'\n' | b'\r' | b' ' | b'\t')
        ) {
            *offset += 1;
        } else {
            break;
        }
    }
}

fn trim_trailing_inline_whitespace(output: &mut String) {
    while matches!(output.as_bytes().last(), Some(b' ' | b'\t')) {
        output.pop();
    }
}

fn ensure_markdown_block_boundary(output: &mut String) {
    if output.is_empty() || output.ends_with("\n\n") {
        return;
    }
    if output.ends_with('\n') {
        output.push('\n');
    } else {
        output.push_str("\n\n");
    }
}

fn storage_code_macro_placeholder(placeholder_prefix: &str, index: usize) -> String {
    format!("{placeholder_prefix}{index}__")
}

fn unique_storage_code_macro_placeholder_prefix(html: &str) -> String {
    for index in 0.. {
        let prefix = format!("CTM_STORAGE_CODE_MACRO_PLACEHOLDER_{index}_");
        if !html.contains(&prefix) {
            return prefix;
        }
    }
    unreachable!("unbounded placeholder prefix search should return");
}

fn preprocess_confluence_plantuml(html: &str, editor2: &str, body_storage: &str) -> String {
    let html = html.replace("<pre></pre>", "");
    let document = Document::fragment(html);

    for node in document.select("pre").nodes().to_vec() {
        let text = node.text().to_string();
        if text.trim().is_empty() || node.inner_html().trim().is_empty() {
            node.replace_with_html("");
            continue;
        }
        let language = if text.contains("@startuml") {
            "plantuml".to_string()
        } else {
            node.attr("data-syntaxhighlighter-params")
                .and_then(|params| syntaxhighlighter_brush(&params))
                .unwrap_or_default()
        };
        node.replace_with_html(code_block_html(&language, &text));
    }

    let storage_sources = plantuml_storage_sources(body_storage);
    let mut storage_index = 0;
    for node in document
        .select(r#"[data-macro-name="plantuml"]"#)
        .nodes()
        .to_vec()
    {
        let editor2_source = node
            .attr("data-macro-id")
            .and_then(|macro_id| plantuml_editor2_source(editor2, &macro_id));
        let source = editor2_source.or_else(|| {
            let source = storage_sources.get(storage_index).cloned();
            storage_index += 1;
            source
        });

        if let Some(source) = source {
            node.replace_with_html(code_block_html("plantuml", &source));
        } else {
            node.replace_with_html(
                "<p>&lt;!-- PlantUML diagram (source not found) --&gt;</p>".to_string(),
            );
        }
    }

    document.inner_html().to_string()
}

fn syntaxhighlighter_brush(params: &str) -> Option<String> {
    let start = params.find("brush:")? + "brush:".len();
    let end = params[start..]
        .find(';')
        .map_or(params.len(), |relative_end| start + relative_end);
    let language = params[start..end].trim();
    (!language.is_empty()).then(|| language.to_string())
}

fn code_block_html(language: &str, text: &str) -> String {
    format!(
        r#"<pre><code class="language-{}">{}</code></pre>"#,
        escape_html(language),
        escape_html(text)
    )
}

fn plantuml_editor2_source(editor2: &str, macro_id: &str) -> Option<String> {
    for block in structured_macro_blocks(editor2) {
        let name = attr_value(block.opening_tag, "ac:name")
            .or_else(|| attr_value(block.opening_tag, "name"))?;
        if name != "plantuml" {
            continue;
        }
        let block_macro_id = attr_value(block.opening_tag, "ac:macro-id")
            .or_else(|| attr_value(block.opening_tag, "macro-id"))?;
        if block_macro_id != macro_id {
            continue;
        }
        let body = plain_text_body(block.body)?;
        let value: serde_json::Value = serde_json::from_str(&body).ok()?;
        return value
            .get("umlDefinition")
            .and_then(serde_json::Value::as_str)
            .filter(|source| !source.is_empty())
            .map(ToOwned::to_owned);
    }
    None
}

fn plantuml_storage_sources(body_storage: &str) -> Vec<String> {
    structured_macro_blocks(body_storage)
        .into_iter()
        .filter(|block| {
            attr_value(block.opening_tag, "ac:name")
                .or_else(|| attr_value(block.opening_tag, "name"))
                .is_some_and(|name| name == "plantuml")
        })
        .filter_map(|block| plain_text_body(block.body))
        .filter(|source| !source.is_empty())
        .collect()
}

fn preprocess_confluence_drawio(
    html: &str,
    editor2: &str,
    body_storage: &str,
    options: DrawioDiagramOptions<'_>,
) -> String {
    if options.targets.is_empty() {
        return html.to_string();
    }

    let html = replace_drawio_structured_macros(html, options);
    let document = Document::fragment(html);
    let storage_diagrams = drawio_diagram_names(body_storage);
    let editor2_diagrams = drawio_diagram_names(editor2);
    let mut storage_index = 0;

    for node in document.select(drawio_macro_selector()).nodes().to_vec() {
        let diagram_name = node
            .attr("data-diagram-name")
            .or_else(|| node.attr("data-linked-resource-title"))
            .or_else(|| node.attr("data-linked-resource-default-alias"))
            .map(|value| value.to_string())
            .or_else(|| {
                node.attr("data-macro-id")
                    .and_then(|macro_id| {
                        editor2_diagrams
                            .iter()
                            .chain(storage_diagrams.iter())
                            .find(|diagram| diagram.macro_id.as_deref() == Some(macro_id.as_ref()))
                    })
                    .map(|diagram| diagram.diagram_name.clone())
            })
            .or_else(|| {
                let diagram = storage_diagrams.get(storage_index);
                storage_index += 1;
                diagram.map(|diagram| diagram.diagram_name.clone())
            });
        let Some(diagram_name) = diagram_name else {
            continue;
        };
        let Some(target) = options
            .targets
            .iter()
            .find(|target| target.diagram_name == diagram_name)
        else {
            continue;
        };
        node.replace_with_html(format!("<p>{}</p>", escape_html(target.replacement)));
    }

    document.inner_html().to_string()
}

fn replace_drawio_structured_macros(html: &str, options: DrawioDiagramOptions<'_>) -> String {
    let mut output = String::with_capacity(html.len());
    let mut offset = 0;
    let mut replaced = false;

    for block in structured_macro_blocks(html) {
        let Some(name) = attr_value(block.opening_tag, "ac:name")
            .or_else(|| attr_value(block.opening_tag, "name"))
        else {
            continue;
        };
        if !matches!(name.as_str(), "drawio" | "inc-drawio" | "draw.io") {
            continue;
        }
        let Some(diagram_name) = parameter_text(block.body, "diagramName")
            .or_else(|| parameter_text(block.body, "diagramDisplayName"))
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let Some(target) = options
            .targets
            .iter()
            .find(|target| target.diagram_name == diagram_name)
        else {
            continue;
        };

        output.push_str(&html[offset..block.start]);
        output.push_str("<p>");
        output.push_str(&escape_html(target.replacement));
        output.push_str("</p>");
        offset = block.end;
        replaced = true;
    }

    if replaced {
        output.push_str(&html[offset..]);
        output
    } else {
        html.to_string()
    }
}

fn drawio_macro_selector() -> &'static str {
    concat!(
        r#"[data-macro-name="drawio"], "#,
        r#"[data-macro-name="inc-drawio"], "#,
        r#"[data-macro-name="draw.io"]"#
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct DrawioDiagramName {
    macro_id: Option<String>,
    diagram_name: String,
}

fn drawio_diagram_names(source: &str) -> Vec<DrawioDiagramName> {
    structured_macro_blocks(source)
        .into_iter()
        .filter_map(|block| {
            let name = attr_value(block.opening_tag, "ac:name")
                .or_else(|| attr_value(block.opening_tag, "name"))?;
            if !matches!(name.as_str(), "drawio" | "inc-drawio" | "draw.io") {
                return None;
            }
            let diagram_name = parameter_text(block.body, "diagramName")
                .or_else(|| parameter_text(block.body, "diagramDisplayName"))
                .filter(|value| !value.is_empty())?;
            Some(DrawioDiagramName {
                macro_id: attr_value(block.opening_tag, "ac:macro-id")
                    .or_else(|| attr_value(block.opening_tag, "macro-id")),
                diagram_name,
            })
        })
        .collect()
}

fn plain_text_body(block: &str) -> Option<String> {
    let start = block.find("<ac:plain-text-body")?;
    let tag_end = block[start..].find('>')? + start + 1;
    let end = block[tag_end..].find("</ac:plain-text-body>")? + tag_end;
    let raw = block[tag_end..end].trim();
    let raw = raw
        .strip_prefix("<![CDATA[")
        .and_then(|value| value.strip_suffix("]]>"))
        .unwrap_or(raw);
    Some(unescape_html(raw.trim()))
}

fn preprocess_confluence_include_macros(
    html: &str,
    editor2: &str,
    include_macro_mode: IncludeMacroMode,
) -> String {
    const INCLUDE_SELECTOR: &str =
        r#"[data-macro-name="include"], [data-macro-name="excerpt-include"]"#;

    let document = Document::fragment(html);
    let nodes = document.select(INCLUDE_SELECTOR).nodes().to_vec();
    for node in nodes {
        let macro_name = node
            .attr("data-macro-name")
            .map(|value| value.to_string())
            .unwrap_or_default();
        let target_title = node
            .attr("data-macro-id")
            .and_then(|macro_id| include_target_title(editor2, &macro_id));

        if include_macro_mode == IncludeMacroMode::Transclusion
            && let Some(target_title) = target_title
        {
            node.replace_with_html(format!("<p>![[{}]]</p>", escape_html(&target_title)));
            continue;
        }

        if macro_name == "excerpt-include" {
            node.replace_with_html(excerpt_include_body_html(&node));
        } else {
            node.replace_with_html(node.inner_html().to_string());
        }
    }
    document.inner_html().to_string()
}

fn excerpt_include_body_html(node: &dom_query::Node<'_>) -> String {
    let is_panel = node
        .attr("class")
        .is_some_and(|classes| classes.split_whitespace().any(|class| class == "panel"));
    if is_panel {
        let inner_html = node.inner_html().to_string();
        let document = Document::fragment(inner_html);
        if let Some(content) = document.select("div.panelContent").nodes().first() {
            return content.inner_html().to_string();
        }
    }
    node.inner_html().to_string()
}

fn preprocess_confluence_emoticons(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut offset = 0;
    while let Some(relative_start) = html[offset..].find("<img") {
        let start = offset + relative_start;
        let Some(relative_end) = html[start..].find('>') else {
            break;
        };
        let end = start + relative_end + 1;
        let tag = &html[start..end];
        output.push_str(&html[offset..start]);
        if let Some(emoticon) = emoticon_text_from_tag(tag) {
            output.push_str("<span>");
            output.push_str(&escape_html(&emoticon));
            output.push_str("</span>");
        } else {
            output.push_str(tag);
        }
        offset = end;
    }
    output.push_str(&html[offset..]);
    output
}

fn emoticon_text_from_tag(tag: &str) -> Option<String> {
    let classes = attr_value(tag, "class")?;
    if !classes.split_whitespace().any(|class| class == "emoticon") {
        return None;
    }

    let emoji_id = attr_value(tag, "data-emoji-id").unwrap_or_default();
    let fallback = attr_value(tag, "data-emoji-fallback").unwrap_or_default();
    if !fallback.is_empty() && !fallback.starts_with(':') {
        return Some(fallback);
    }
    if !emoji_id.is_empty() {
        if let Some(decoded) = decode_emoji_id(&emoji_id) {
            return Some(decoded);
        }
        if let Some(atlassian) = atlassian_emoticon(&emoji_id) {
            return Some(atlassian.to_string());
        }
    }
    attr_value(tag, "data-emoji-shortname")
        .filter(|value| !value.is_empty())
        .or_else(|| (!fallback.is_empty()).then_some(fallback))
        .or_else(|| attr_value(tag, "alt").filter(|value| !value.is_empty()))
}

fn decode_emoji_id(emoji_id: &str) -> Option<String> {
    let mut emoji = String::new();
    for codepoint in emoji_id.split('-') {
        let value = u32::from_str_radix(codepoint, 16).ok()?;
        emoji.push(char::from_u32(value)?);
    }
    Some(emoji)
}

fn atlassian_emoticon(emoji_id: &str) -> Option<&'static str> {
    match emoji_id {
        "atlassian-check_mark" => Some("\u{2705}"),
        "atlassian-cross_mark" => Some("\u{274c}"),
        "atlassian-yes" => Some("\u{1f44d}"),
        "atlassian-no" => Some("\u{1f44e}"),
        "atlassian-information" => Some("\u{2139}\u{fe0f}"),
        "atlassian-warning" => Some("\u{26a0}\u{fe0f}"),
        "atlassian-forbidden" => Some("\u{1f6ab}"),
        "atlassian-plus" => Some("\u{2795}"),
        "atlassian-minus" => Some("\u{2796}"),
        "atlassian-question" => Some("\u{2753}"),
        "atlassian-exclamation" => Some("\u{2757}"),
        "atlassian-light_on" | "atlassian-light_off" => Some("\u{1f4a1}"),
        "atlassian-star_yellow" => Some("\u{2b50}"),
        "atlassian-blue_star" => Some("\u{1f535}"),
        "atlassian-smile" => Some("\u{1f60a}"),
        "atlassian-sad" => Some("\u{1f61e}"),
        "atlassian-tongue" => Some("\u{1f61b}"),
        "atlassian-biggrin" => Some("\u{1f601}"),
        "atlassian-wink" => Some("\u{1f609}"),
        _ => None,
    }
}

fn preprocess_confluence_alerts(html: &str, editor2: &str) -> String {
    const ALERT_SELECTOR: &str = r#"div[data-macro-name="panel"], div[data-macro-name="info"], div[data-macro-name="note"], div[data-macro-name="tip"], div[data-macro-name="warning"]"#;

    let document = Document::fragment(html);
    let panel_icons = panel_icon_map(editor2);
    let nodes = document.select(ALERT_SELECTOR).nodes().to_vec();
    for node in nodes {
        let Some(macro_name) = node.attr("data-macro-name") else {
            continue;
        };
        let alert_type = alert_type(&macro_name);
        let macro_id = node.attr("data-macro-id").map(|value| value.to_string());
        let custom_emoji = macro_id
            .as_deref()
            .and_then(|id| panel_icons.iter().find(|(key, _)| key == id))
            .map(|(_, value)| value.as_str());
        let emoji = custom_emoji.unwrap_or_else(|| alert_emoji(alert_type));

        if is_inside_table_cell(&node) {
            let text = node.formatted_text();
            node.replace_with_html(format!(
                "<span>{} {}</span>",
                escape_html(emoji),
                escape_html(text.trim())
            ));
        } else {
            node.replace_with_html(format!(
                "<blockquote><p>[!{alert_type}]</p>{}</blockquote>",
                node.inner_html()
            ));
        }
    }
    document.inner_html().to_string()
}

fn is_inside_table_cell(node: &dom_query::Node<'_>) -> bool {
    node.ancestors(None)
        .iter()
        .any(|ancestor| ancestor.is("td") || ancestor.is("th"))
}

fn alert_type(macro_name: &str) -> &'static str {
    match macro_name {
        "info" => "IMPORTANT",
        "tip" => "TIP",
        "note" => "WARNING",
        "warning" => "CAUTION",
        _ => "NOTE",
    }
}

fn alert_emoji(alert_type: &str) -> &'static str {
    match alert_type {
        "TIP" => "\u{1f4a1}",
        "IMPORTANT" => "\u{2757}",
        "WARNING" => "\u{26a0}\u{fe0f}",
        "CAUTION" => "\u{1f6d1}",
        _ => "\u{1f4dd}",
    }
}

fn panel_icon_map(editor2: &str) -> Vec<(String, String)> {
    let mut icons = Vec::new();
    for block in structured_macro_blocks(editor2) {
        let Some(name) = attr_value(block.opening_tag, "ac:name") else {
            continue;
        };
        if !matches!(name.as_str(), "panel" | "info" | "note" | "tip" | "warning") {
            continue;
        }
        let Some(macro_id) = attr_value(block.opening_tag, "ac:macro-id") else {
            continue;
        };
        if let Some(emoji) = panel_emoji(block.body) {
            icons.push((macro_id, emoji));
        }
    }
    icons
}

struct StructuredMacroBlock<'a> {
    start: usize,
    end: usize,
    opening_tag: &'a str,
    body: &'a str,
}

fn structured_macro_blocks(editor2: &str) -> Vec<StructuredMacroBlock<'_>> {
    let mut blocks = Vec::new();
    let mut offset = 0;
    while let Some(relative_start) = editor2[offset..].find("<ac:structured-macro") {
        let start = offset + relative_start;
        let Some(relative_tag_end) = editor2[start..].find('>') else {
            break;
        };
        let tag_end = start + relative_tag_end + 1;
        let Some(relative_end) = editor2[tag_end..].find("</ac:structured-macro>") else {
            break;
        };
        let end = tag_end + relative_end + "</ac:structured-macro>".len();
        blocks.push(StructuredMacroBlock {
            start,
            end,
            opening_tag: &editor2[start..tag_end],
            body: &editor2[start..end],
        });
        offset = end;
    }
    blocks
}

fn include_target_title(editor2: &str, macro_id: &str) -> Option<String> {
    for block in structured_macro_blocks(editor2) {
        let name = attr_value(block.opening_tag, "ac:name")
            .or_else(|| attr_value(block.opening_tag, "name"))?;
        if !matches!(name.as_str(), "include" | "excerpt-include") {
            continue;
        }
        let block_macro_id = attr_value(block.opening_tag, "ac:macro-id")
            .or_else(|| attr_value(block.opening_tag, "macro-id"))?;
        if block_macro_id != macro_id {
            continue;
        }
        return attr_value(block.body, "ri:content-title")
            .or_else(|| attr_value(block.body, "content-title"))
            .filter(|title| !title.is_empty());
    }
    None
}

fn panel_emoji(block: &str) -> Option<String> {
    parameter_text(block, "panelIconText")
        .filter(|text| !text.is_empty())
        .or_else(|| {
            parameter_text(block, "panelIconId").and_then(|icon_id| {
                let mut emoji = String::new();
                for codepoint in icon_id.split('-') {
                    let value = u32::from_str_radix(codepoint, 16).ok()?;
                    emoji.push(char::from_u32(value)?);
                }
                Some(emoji)
            })
        })
}

fn parameter_text(block: &str, name: &str) -> Option<String> {
    let mut offset = 0;
    while let Some(relative_start) = block[offset..].find("<ac:parameter") {
        let start = offset + relative_start;
        let Some(relative_tag_end) = block[start..].find('>') else {
            break;
        };
        let tag_end = start + relative_tag_end + 1;
        let opening_tag = &block[start..tag_end];
        let Some(relative_end) = block[tag_end..].find("</ac:parameter>") else {
            break;
        };
        let end = tag_end + relative_end;
        let parameter_name = attr_value(opening_tag, "ac:name")
            .or_else(|| attr_value(opening_tag, "name"))
            .unwrap_or_default();
        if parameter_name == name {
            return Some(unescape_html(block[tag_end..end].trim()));
        }
        offset = end + "</ac:parameter>".len();
    }
    None
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = tag.find(&needle) {
            let value_start = start + needle.len();
            let value_end = tag[value_start..].find(quote)? + value_start;
            return Some(unescape_html(&tag[value_start..value_end]));
        }
        let escaped_needle = format!("{name}=\\{quote}");
        if let Some(start) = tag.find(&escaped_needle) {
            let value_start = start + escaped_needle.len();
            let escaped_quote = format!("\\{quote}");
            let value_end = tag[value_start..].find(&escaped_quote)? + value_start;
            return Some(unescape_html(&tag[value_start..value_end]));
        }
    }
    None
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use crate::confluence::{Page, PageMetadata};

    use super::{IncludeMacroMode, page_to_markdown, storage_body_to_markdown};

    #[test]
    fn converts_basic_page() {
        let page = Page {
            id: "123".to_string(),
            title: "Title".to_string(),
            space_key: "DOC".to_string(),
            space_name: String::new(),
            page_type: "page".to_string(),
            html: "<p>Hello <strong>world</strong></p>".to_string(),
            body_storage: String::new(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: Some(2),
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
            attachments: Vec::new(),
        };

        let markdown = page_to_markdown(&page, true);

        assert!(markdown.contains("# Title"));
        assert!(markdown.contains("Hello **world**"));
        assert!(markdown.contains("confluence_page_id"));
    }

    #[test]
    fn converts_alert_macro_before_markdown_rendering() {
        let markdown = storage_body_to_markdown(r#"<div data-macro-name="tip"><p>hint</p></div>"#);

        assert!(markdown.contains("> [!TIP]"));
        assert!(markdown.contains("hint"));
    }

    #[test]
    fn converts_include_macro_to_transclusion_when_target_resolves() {
        let editor2 = concat!(
            r#"<ac:structured-macro ac:name="include" ac:macro-id="macro-include-1">"#,
            r#"<ac:parameter ac:name=""><ac:link>"#,
            r#"<ri:page ri:content-title="Shared Reference Page" />"#,
            r#"</ac:link></ac:parameter></ac:structured-macro>"#
        );
        let markdown = super::storage_body_to_markdown_with_include_mode(
            r#"<div data-macro-name="include" data-macro-id="macro-include-1"><p>fallback inline text</p></div>"#,
            editor2,
            IncludeMacroMode::Transclusion,
        );

        assert_eq!(markdown, "![[Shared Reference Page]]");
    }

    #[test]
    fn page_conversion_uses_storage_context_for_plantuml_macros() {
        let page = Page {
            id: "123".to_string(),
            title: "Title".to_string(),
            space_key: "DOC".to_string(),
            space_name: String::new(),
            page_type: "page".to_string(),
            html: r#"<span data-macro-name="plantuml"></span>"#.to_string(),
            body_storage: concat!(
                r#"<ac:structured-macro ac:name="plantuml"><ac:plain-text-body>"#,
                "<![CDATA[@startuml\nAlice -> Bob: Hello\n@enduml]]>",
                r#"</ac:plain-text-body></ac:structured-macro>"#
            )
            .to_string(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
            attachments: Vec::new(),
        };

        let markdown = page_to_markdown(&page, false);

        assert!(markdown.contains("```plantuml"));
        assert!(markdown.contains("Alice -> Bob: Hello"));
    }
}
