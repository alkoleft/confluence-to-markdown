use std::path::{Path, PathBuf};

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

#[must_use]
pub fn render_attachment_relative_path(template: &str, parts: &AttachmentPathParts<'_>) -> PathBuf {
    let extension = attachment_extension(parts.media_type, parts.comment);
    let title = attachment_title_without_extension(parts.title, extension);
    let vars = AttachmentTemplateVars {
        space_key: sanitize_path_segment(parts.space_key),
        space_name: sanitize_path_segment(parts.space_name),
        homepage_id: parts.homepage_id,
        homepage_title: sanitize_optional_path_segment(parts.homepage_title),
        ancestor_ids: parts.ancestor_ids,
        ancestor_titles: sanitize_ancestor_titles(parts.ancestor_titles),
        attachment_id: parts.attachment_id,
        attachment_title: sanitize_path_segment(&title),
        attachment_file_id: attachment_file_id(parts.attachment_id, parts.file_id),
        attachment_extension: extension,
    };
    let relative = render_template_once(template, &vars);
    PathBuf::from(relative)
}

struct AttachmentTemplateVars<'a> {
    space_key: String,
    space_name: String,
    homepage_id: &'a str,
    homepage_title: String,
    ancestor_ids: &'a str,
    ancestor_titles: String,
    attachment_id: &'a str,
    attachment_title: String,
    attachment_file_id: &'a str,
    attachment_extension: &'static str,
}

impl AttachmentTemplateVars<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        match key {
            "space_key" => Some(&self.space_key),
            "space_name" => Some(&self.space_name),
            "homepage_id" => Some(self.homepage_id),
            "homepage_title" => Some(&self.homepage_title),
            "ancestor_ids" => Some(self.ancestor_ids),
            "ancestor_titles" => Some(&self.ancestor_titles),
            "attachment_id" => Some(self.attachment_id),
            "attachment_title" => Some(&self.attachment_title),
            "attachment_file_id" => Some(self.attachment_file_id),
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

fn attachment_extension(media_type: &str, comment: &str) -> &'static str {
    match (comment, media_type) {
        ("draw.io diagram", "application/vnd.jgraph.mxfile") => ".drawio",
        ("draw.io preview", "image/png") => ".drawio.png",
        (_, "image/png") => ".png",
        (_, "image/jpeg" | "image/jpg") => ".jpg",
        (_, "image/gif") => ".gif",
        (_, "image/svg+xml") => ".svg",
        (_, "application/pdf") => ".pdf",
        (_, "text/plain") => ".txt",
        _ => "",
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
