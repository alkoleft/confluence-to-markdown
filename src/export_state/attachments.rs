use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use dom_query::Document;

#[derive(Debug, Clone, Copy)]
pub struct AttachmentPathParts<'a> {
    pub attachment_id: &'a str,
    pub file_id: &'a str,
    pub title: &'a str,
    pub media_type: &'a str,
    pub comment: &'a str,
    pub space_key: &'a str,
    pub space_name: &'a str,
    pub homepage_id: &'a str,
    pub homepage_title: &'a str,
    pub ancestor_ids: &'a str,
    pub ancestor_titles: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentsExportMode {
    Disabled,
    Referenced,
    All,
}

impl AttachmentsExportMode {
    #[must_use]
    pub fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "disabled" => Some(Self::Disabled),
            "referenced" => Some(Self::Referenced),
            "all" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentReference<'a> {
    pub attachment_id: &'a str,
    pub file_id: &'a str,
    pub title: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentPathError {
    path: String,
}

impl fmt::Display for AttachmentPathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "unsafe attachment path template rendered '{}'",
            self.path
        )
    }
}

impl std::error::Error for AttachmentPathError {}

impl<'a> AttachmentReference<'a> {
    #[must_use]
    pub const fn new(attachment_id: &'a str, file_id: &'a str, title: &'a str) -> Self {
        Self {
            attachment_id,
            file_id,
            title,
        }
    }
}

impl<'a> AttachmentPathParts<'a> {
    #[must_use]
    pub const fn new(
        attachment_id: &'a str,
        file_id: &'a str,
        title: &'a str,
        media_type: &'a str,
        space_key: &'a str,
        space_name: &'a str,
    ) -> Self {
        Self {
            attachment_id,
            file_id,
            title,
            media_type,
            comment: "",
            space_key,
            space_name,
            homepage_id: "",
            homepage_title: "",
            ancestor_ids: "",
            ancestor_titles: "",
        }
    }
}

#[must_use]
pub fn attachment_file_id<'a>(attachment_id: &'a str, file_id: &'a str) -> &'a str {
    if file_id.is_empty() {
        attachment_id
    } else {
        file_id
    }
}

/// Render an attachment path template into a safe relative path.
///
/// # Errors
///
/// Returns an error when literal template components render an absolute path or contain `..`.
pub fn render_attachment_relative_path(
    template: &str,
    parts: &AttachmentPathParts<'_>,
) -> Result<PathBuf, AttachmentPathError> {
    let extension = attachment_extension(parts.title, parts.media_type, parts.comment);
    let title = attachment_title_without_extension(parts.title, &extension);
    let vars = AttachmentTemplateVars {
        space_key: sanitize_path_segment(parts.space_key),
        space_name: sanitize_path_segment(parts.space_name),
        homepage_id: sanitize_optional_path_segment(parts.homepage_id),
        homepage_title: sanitize_optional_path_segment(parts.homepage_title),
        ancestor_ids: sanitize_ancestor_titles(parts.ancestor_ids),
        ancestor_titles: sanitize_ancestor_titles(parts.ancestor_titles),
        attachment_id: sanitize_path_segment(parts.attachment_id),
        attachment_title: sanitize_path_segment(&title),
        attachment_file_id: sanitize_path_segment(attachment_file_id(
            parts.attachment_id,
            parts.file_id,
        )),
        attachment_extension: &extension,
    };
    let relative = render_template_once(template, &vars);
    safe_relative_path(&relative).ok_or(AttachmentPathError { path: relative })
}

#[must_use]
pub fn attachments_for_export<'a>(
    mode: AttachmentsExportMode,
    page_id: &str,
    body: &str,
    body_export: &str,
    attachments: &'a [AttachmentReference<'a>],
) -> Vec<AttachmentReference<'a>> {
    match mode {
        AttachmentsExportMode::Disabled => Vec::new(),
        AttachmentsExportMode::All => attachments.to_vec(),
        AttachmentsExportMode::Referenced => {
            let references = AttachmentReferences::from_html(page_id, body, body_export);
            attachments
                .iter()
                .copied()
                .filter(|attachment| references.contains(*attachment))
                .collect()
        }
    }
}

struct AttachmentTemplateVars<'a> {
    space_key: String,
    space_name: String,
    homepage_id: String,
    homepage_title: String,
    ancestor_ids: String,
    ancestor_titles: String,
    attachment_id: String,
    attachment_title: String,
    attachment_file_id: String,
    attachment_extension: &'a str,
}

impl AttachmentTemplateVars<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        match key {
            "space_key" => Some(&self.space_key),
            "space_name" => Some(&self.space_name),
            "homepage_id" => Some(&self.homepage_id),
            "homepage_title" => Some(&self.homepage_title),
            "ancestor_ids" => Some(&self.ancestor_ids),
            "ancestor_titles" => Some(&self.ancestor_titles),
            "attachment_id" => Some(&self.attachment_id),
            "attachment_title" => Some(&self.attachment_title),
            "attachment_file_id" => Some(&self.attachment_file_id),
            "attachment_extension" => Some(self.attachment_extension),
            _ => None,
        }
    }
}

fn render_template_once(template: &str, vars: &AttachmentTemplateVars<'_>) -> String {
    let mut output = String::with_capacity(template.len());
    let mut remaining = template;

    while let Some(open) = remaining.find('{') {
        output.push_str(&remaining[..open]);
        let after_open = &remaining[open + 1..];
        let Some(close) = after_open.find('}') else {
            output.push_str(&remaining[open..]);
            return output;
        };
        let key = &after_open[..close];
        if let Some(value) = vars.get(key) {
            output.push_str(value);
        } else {
            output.push('{');
            output.push_str(key);
            output.push('}');
        }
        remaining = &after_open[close + 1..];
    }

    output.push_str(remaining);
    output
}

fn safe_relative_path(path: &str) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            std::path::Component::Normal(segment) => relative.push(segment),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => return None,
        }
    }
    Some(relative)
}

fn attachment_extension(title: &str, media_type: &str, comment: &str) -> String {
    match (comment, media_type) {
        ("draw.io diagram", "application/vnd.jgraph.mxfile") => ".drawio".to_string(),
        ("draw.io preview", "image/png") => ".drawio.png".to_string(),
        (_, "image/png") => ".png".to_string(),
        (_, "image/jpeg" | "image/jpg") => ".jpg".to_string(),
        (_, "image/gif") => ".gif".to_string(),
        (_, "image/svg+xml") => ".svg".to_string(),
        (_, "video/mp4") => ".mp4".to_string(),
        (_, "application/pdf") => ".pdf".to_string(),
        (_, "text/plain") => ".txt".to_string(),
        _ => extension_from_title(title).unwrap_or_default(),
    }
}

fn extension_from_title(title: &str) -> Option<String> {
    let extension = Path::new(title).extension()?.to_str()?;
    (!extension.is_empty()).then(|| format!(".{extension}"))
}

#[derive(Default)]
struct AttachmentReferences {
    ids: BTreeSet<String>,
    file_ids: BTreeSet<String>,
    titles: BTreeSet<String>,
}

impl AttachmentReferences {
    fn from_html(page_id: &str, body: &str, body_export: &str) -> Self {
        let mut references = Self::default();
        references.collect_html(page_id, body);
        references.collect_html(page_id, body_export);
        references
    }

    fn collect_html(&mut self, page_id: &str, html: &str) {
        if html.is_empty() {
            return;
        }
        let document = Document::fragment(html);
        for node in document.select("a, img").nodes() {
            self.collect_node(page_id, node);
        }
    }

    fn collect_node(&mut self, page_id: &str, node: &dom_query::Node<'_>) {
        for attr in ["data-linked-resource-id"] {
            if let Some(value) = node.attr(attr).filter(|value| !value.is_empty()) {
                self.ids.insert(value.to_string());
            }
        }
        for attr in ["data-media-id", "data-linked-resource-file-id"] {
            if let Some(value) = node.attr(attr).filter(|value| !value.is_empty()) {
                self.file_ids.insert(value.to_string());
            }
        }
        let has_marker = has_attachment_marker(node);
        if has_marker {
            for attr in [
                "data-linked-resource-default-alias",
                "data-linked-resource-title",
            ] {
                if let Some(value) = node.attr(attr).filter(|value| !value.is_empty()) {
                    self.titles.insert(value.to_string());
                }
            }
        }
        if let Some(title) = node.attr("data-encoded-xml").and_then(|xml| {
            let decoded = percent_decode(&xml);
            attr_value(&decoded, "ri:filename").or_else(|| attr_value(&decoded, "filename"))
        }) {
            self.titles.insert(title);
        }
        for attr in ["href", "src"] {
            if let Some(value) = node.attr(attr)
                && let Some(filename) = attachment_download_filename_for_page(&value, page_id)
            {
                self.titles.insert(filename);
            }
        }
    }

    fn contains(&self, attachment: AttachmentReference<'_>) -> bool {
        (!attachment.file_id.is_empty() && self.file_ids.contains(attachment.file_id))
            || (!attachment.attachment_id.is_empty() && self.ids.contains(attachment.attachment_id))
            || self.titles.contains(attachment.title)
    }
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

fn attachment_title_without_extension(title: &str, extension: &str) -> String {
    if !extension.is_empty() && title.ends_with(extension) {
        title[..title.len() - extension.len()].to_string()
    } else {
        Path::new(title)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(title)
            .to_string()
    }
}

fn sanitize_ancestor_titles(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    value
        .split('/')
        .map(sanitize_optional_path_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn sanitize_optional_path_segment(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        sanitize_path_segment(value)
    }
}

fn sanitize_path_segment(value: &str) -> String {
    let mut sanitized = value
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0' | '[' | ']' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string();
    if sanitized.is_empty() {
        sanitized = "_".to_string();
    }
    truncate_at_char_boundary(&mut sanitized, 240);
    sanitized
}

fn truncate_at_char_boundary(value: &mut String, max_len: usize) {
    if value.len() <= max_len {
        return;
    }
    let boundary = value
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| *index <= max_len)
        .last()
        .unwrap_or(0);
    value.truncate(boundary);
}
