use std::borrow::Cow;
use std::path::{Component, Path};

use dom_query::Document;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttachmentHrefStyle {
    Relative,
    Absolute,
    Wiki,
}

impl AttachmentHrefStyle {
    #[must_use]
    pub fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "relative" => Some(Self::Relative),
            "absolute" => Some(Self::Absolute),
            "wiki" => Some(Self::Wiki),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttachmentLinkTarget<'a> {
    pub attachment_id: &'a str,
    pub file_id: &'a str,
    pub title: &'a str,
    pub export_path: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AttachmentLinkOptions<'a> {
    pub href_style: AttachmentHrefStyle,
    pub page_id: &'a str,
    pub source_path: Option<&'a str>,
    pub targets: &'a [AttachmentLinkTarget<'a>],
}

impl AttachmentLinkOptions<'_> {
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            href_style: AttachmentHrefStyle::Relative,
            page_id: "",
            source_path: None,
            targets: &[],
        }
    }
}

pub struct Preprocessed<'a> {
    pub html: Cow<'a, str>,
    placeholder_prefix: String,
    replacements: Vec<String>,
}

#[must_use]
pub fn preprocess<'a>(html: &'a str, options: AttachmentLinkOptions<'_>) -> Preprocessed<'a> {
    if options.targets.is_empty() {
        return Preprocessed {
            html: Cow::Borrowed(html),
            placeholder_prefix: String::new(),
            replacements: Vec::new(),
        };
    }

    let document = Document::fragment(html);
    let mut replacements = Vec::new();
    let placeholder_prefix = unique_placeholder_prefix(html, options.targets);

    for node in document.select("a, img").nodes().to_vec() {
        let Some(target) = attachment_target(&node, options.page_id, options.targets) else {
            continue;
        };
        let replacement = if node.is("img") {
            let alt = node
                .attr("alt")
                .or_else(|| node.attr("title"))
                .map_or_else(String::new, |value| value.to_string());
            render_image(target, &alt, options)
        } else {
            let text = node.text().trim().to_string();
            let text = if text.is_empty() { target.title } else { &text };
            render_link(target, text, options)
        };
        replace_with_placeholder(&node, &placeholder_prefix, &mut replacements, replacement);
    }

    Preprocessed {
        html: Cow::Owned(document.inner_html().to_string()),
        placeholder_prefix,
        replacements,
    }
}

#[must_use]
pub fn replace_placeholders<'a>(
    markdown: &'a str,
    preprocessed: &Preprocessed<'_>,
) -> Cow<'a, str> {
    if preprocessed.replacements.is_empty() {
        return Cow::Borrowed(markdown);
    }

    let mut output = markdown.to_string();
    for (index, replacement) in preprocessed.replacements.iter().enumerate().rev() {
        let placeholder = format!("{}{index}__", preprocessed.placeholder_prefix);
        output = replace_placeholder(&output, &placeholder, replacement);
    }
    Cow::Owned(output)
}

fn attachment_target<'a>(
    node: &dom_query::Node<'_>,
    page_id: &str,
    targets: &'a [AttachmentLinkTarget<'a>],
) -> Option<AttachmentLinkTarget<'a>> {
    let ids = attachment_id_candidates(node);
    let file_ids = attachment_file_id_candidates(node);
    let titles = attachment_title_candidates(node, page_id);

    targets
        .iter()
        .copied()
        .find(|target| {
            !target.file_id.is_empty() && file_ids.iter().any(|file_id| file_id == target.file_id)
        })
        .or_else(|| {
            targets.iter().copied().find(|target| {
                !target.attachment_id.is_empty()
                    && ids
                        .iter()
                        .any(|attachment_id| attachment_id == target.attachment_id)
            })
        })
        .or_else(|| {
            targets
                .iter()
                .copied()
                .find(|target| titles.iter().any(|title| title == target.title))
        })
}

fn attachment_id_candidates(node: &dom_query::Node<'_>) -> Vec<String> {
    ["data-linked-resource-id"]
        .into_iter()
        .filter_map(|attr| node.attr(attr).filter(|value| !value.is_empty()))
        .map(|value| value.to_string())
        .collect()
}

fn attachment_file_id_candidates(node: &dom_query::Node<'_>) -> Vec<String> {
    ["data-media-id", "data-linked-resource-file-id"]
        .into_iter()
        .filter_map(|attr| node.attr(attr).filter(|value| !value.is_empty()))
        .map(|value| value.to_string())
        .collect()
}

fn attachment_title_candidates(node: &dom_query::Node<'_>, page_id: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let has_marker = has_attachment_marker(node);
    if has_marker {
        for attr in [
            "data-linked-resource-default-alias",
            "data-linked-resource-title",
        ] {
            if let Some(value) = node.attr(attr).filter(|value| !value.is_empty()) {
                candidates.push(value.to_string());
            }
        }
    }
    if let Some(filename) = encoded_xml_attachment_filename(node) {
        candidates.push(filename);
    }
    for attr in ["href", "src"] {
        if let Some(value) = node.attr(attr)
            && let Some(filename) = attachment_download_filename_for_page(&value, page_id)
        {
            candidates.push(filename);
        }
    }
    candidates
}

fn has_attachment_marker(node: &dom_query::Node<'_>) -> bool {
    if let Some(resource_type) = node.attr("data-linked-resource-type") {
        return resource_type.contains("attachment");
    }
    node.attr("data-media-id")
        .or_else(|| node.attr("data-linked-resource-file-id"))
        .or_else(|| node.attr("data-linked-resource-id"))
        .or_else(|| node.attr("data-encoded-xml"))
        .is_some()
}

fn encoded_xml_attachment_filename(node: &dom_query::Node<'_>) -> Option<String> {
    let encoded_xml = node.attr("data-encoded-xml")?;
    attr_value(&percent_decode(&encoded_xml), "ri:filename")
        .or_else(|| attr_value(&percent_decode(&encoded_xml), "filename"))
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = tag.find(&needle) {
            let value_start = start + needle.len();
            let value_end = tag[value_start..].find(quote)? + value_start;
            return Some(percent_decode(&tag[value_start..value_end]));
        }
    }
    None
}

fn attachment_download_filename_for_page(value: &str, page_id: &str) -> Option<String> {
    if page_id.is_empty() {
        return None;
    }
    let path = value.split(['?', '#']).next().unwrap_or(value);
    if path.starts_with("//") || path.contains("://") {
        return None;
    }
    let segments = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    let download = segments.windows(4).find(|window| {
        window[0] == "download"
            && matches!(window[1], "attachments" | "thumbnails")
            && window[2] == page_id
    })?;
    let decoded = percent_decode(download[3]);
    (!decoded.is_empty()).then_some(decoded)
}

fn render_link(
    target: AttachmentLinkTarget<'_>,
    text: &str,
    options: AttachmentLinkOptions<'_>,
) -> String {
    if options.href_style == AttachmentHrefStyle::Wiki {
        return format!(
            "[[{}|{}]]",
            wiki_attachment_target(target.export_path),
            text
        );
    }
    let href = render_href(target.export_path, options);
    format!("[{text}]({href})")
}

fn render_image(
    target: AttachmentLinkTarget<'_>,
    alt: &str,
    options: AttachmentLinkOptions<'_>,
) -> String {
    if options.href_style == AttachmentHrefStyle::Wiki {
        return format!("![[{}]]", wiki_attachment_target(target.export_path));
    }
    let href = render_href(target.export_path, options);
    format!("![{alt}]({href})")
}

fn render_href(export_path: &str, options: AttachmentLinkOptions<'_>) -> String {
    let href = match options.href_style {
        AttachmentHrefStyle::Absolute => format!("/{}", export_path.trim_start_matches('/')),
        AttachmentHrefStyle::Relative => relative_href(export_path, options.source_path),
        AttachmentHrefStyle::Wiki => unreachable!("wiki attachment links are not href links"),
    };
    encode_href_spaces(&href)
}

fn wiki_attachment_target(export_path: &str) -> &str {
    Path::new(export_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(export_path)
}

fn encode_href_spaces(value: &str) -> String {
    value.replace(' ', "%20")
}

fn relative_href(target_path: &str, source_path: Option<&str>) -> String {
    let Some(source_path) = source_path else {
        return target_path.to_string();
    };
    let source_parent = Path::new(source_path)
        .parent()
        .unwrap_or_else(|| Path::new(""));
    relative_path(Path::new(target_path), source_parent)
}

fn relative_path(target: &Path, base: &Path) -> String {
    let target_components = normal_components(target);
    let base_components = normal_components(base);
    let common = target_components
        .iter()
        .zip(&base_components)
        .take_while(|(left, right)| left == right)
        .count();

    let mut parts = Vec::new();
    parts.extend(std::iter::repeat_n(
        "..".to_string(),
        base_components.len() - common,
    ));
    parts.extend(target_components[common..].iter().cloned());
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn normal_components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(value) => Some(value.to_string_lossy().to_string()),
            _ => None,
        })
        .collect()
}

fn replace_with_placeholder(
    node: &dom_query::Node<'_>,
    placeholder_prefix: &str,
    replacements: &mut Vec<String>,
    replacement: String,
) {
    let placeholder = format!("{placeholder_prefix}{}__", replacements.len());
    replacements.push(replacement);
    node.replace_with_html(format!("<span>{placeholder}</span>"));
}

fn unique_placeholder_prefix(html: &str, targets: &[AttachmentLinkTarget<'_>]) -> String {
    let mut index = 0_u64;
    loop {
        let prefix = format!("CTM_ATTACHMENT_LINK_PLACEHOLDER_{index}_");
        if !html.contains(&prefix)
            && targets
                .iter()
                .all(|target| !target_contains(target, &prefix))
        {
            return prefix;
        }
        index += 1;
    }
}

fn target_contains(target: &AttachmentLinkTarget<'_>, needle: &str) -> bool {
    target.attachment_id.contains(needle)
        || target.file_id.contains(needle)
        || target.title.contains(needle)
        || target.export_path.contains(needle)
}

fn replace_placeholder(markdown: &str, placeholder: &str, replacement: &str) -> String {
    let mut output = String::with_capacity(markdown.len());
    let mut offset = 0;
    while let Some(relative_start) = markdown[offset..].find(placeholder) {
        let start = offset + relative_start;
        output.push_str(&markdown[offset..start]);
        if placeholder_is_inside_table_row(markdown, start) {
            output.push_str(&replacement.replace('|', r"\|"));
        } else {
            output.push_str(replacement);
        }
        offset = start + placeholder.len();
    }
    output.push_str(&markdown[offset..]);
    output
}

fn placeholder_is_inside_table_row(markdown: &str, placeholder_start: usize) -> bool {
    let line_start = markdown[..placeholder_start]
        .rfind('\n')
        .map_or(0, |index| index + 1);
    let line_end = markdown[placeholder_start..]
        .find('\n')
        .map_or(markdown.len(), |index| placeholder_start + index);
    let line = markdown[line_start..line_end].trim();
    line.starts_with('|') && line.ends_with('|')
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(value.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
        {
            output.push((high << 4) | low);
            index += 3;
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
