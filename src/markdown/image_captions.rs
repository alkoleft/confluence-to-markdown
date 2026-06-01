use std::{borrow::Cow, collections::BTreeMap};

use dom_query::Document;

pub struct Preprocessed<'a> {
    pub html: Cow<'a, str>,
    placeholder_prefix: String,
    replacements: Vec<CaptionReplacement>,
}

struct CaptionReplacement {
    block_markdown: String,
    table_cell_markdown: String,
}

#[must_use]
pub fn parse_image_captions(storage: &str) -> BTreeMap<String, String> {
    let mut captions = BTreeMap::new();
    let mut offset = 0;
    while let Some(relative_start) = storage[offset..].find("<ac:image") {
        let start = offset + relative_start;
        let Some(relative_end) = storage[start..].find("</ac:image>") else {
            break;
        };
        let end = start + relative_end + "</ac:image>".len();
        let block = &storage[start..end];
        if let (Some(filename), Some(caption)) = (image_filename(block), image_caption(block)) {
            captions.insert(filename, caption);
        }
        offset = end;
    }
    captions
}

#[must_use]
pub fn preprocess<'a>(html: &'a str, storage: &str, enabled: bool) -> Preprocessed<'a> {
    if !enabled {
        return Preprocessed {
            html: Cow::Borrowed(html),
            placeholder_prefix: String::new(),
            replacements: Vec::new(),
        };
    }
    let captions = parse_image_captions(storage);
    if captions.is_empty() {
        return Preprocessed {
            html: Cow::Borrowed(html),
            placeholder_prefix: String::new(),
            replacements: Vec::new(),
        };
    }

    let document = Document::fragment(html);
    let mut replacements = Vec::new();
    let placeholder_prefix = unique_placeholder_prefix(html, captions.values());
    for image in document.select("img").nodes().to_vec() {
        let Some(caption) = attachment_caption(&image, &captions) else {
            continue;
        };
        let image_html = image.html().to_string();
        let placeholder = format!("{placeholder_prefix}{}__", replacements.len());
        replacements.push(CaptionReplacement::new(caption));
        image.replace_with_html(format!("{image_html}<span>{placeholder}</span>"));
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

impl CaptionReplacement {
    fn new(caption: &str) -> Self {
        let caption = escaped_markdown_caption(caption);
        let table_caption = caption.replace('|', r"\|");
        Self {
            block_markdown: format!("\n*{caption}*"),
            table_cell_markdown: format!("<br/>*{table_caption}*"),
        }
    }
}

fn image_filename(block: &str) -> Option<String> {
    attr_value(block, "ri:filename")
        .or_else(|| attr_value(block, "filename"))
        .filter(|value| !value.is_empty())
}

fn image_caption(block: &str) -> Option<String> {
    let caption_start = block.find("<ac:caption")?;
    let tag_end = block[caption_start..].find('>')? + caption_start + 1;
    let caption_end = block[tag_end..].find("</ac:caption>")? + tag_end;
    let caption = &block[tag_end..caption_end];
    let text = plain_text_body(caption).unwrap_or_else(|| strip_html(caption));
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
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

fn strip_html(html: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => output.push(ch),
            _ => {}
        }
    }
    unescape_html(output.trim())
}

fn attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = tag.find(&needle) {
            let value_start = start + needle.len();
            let value_end = tag[value_start..].find(quote)? + value_start;
            return Some(unescape_html(&tag[value_start..value_end]));
        }
    }
    None
}

fn attachment_caption<'a>(
    node: &dom_query::Node<'_>,
    captions: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    for title in attachment_title_candidates(node) {
        if let Some(caption) = captions.get(&title) {
            return Some(caption);
        }
    }
    None
}

fn attachment_title_candidates(node: &dom_query::Node<'_>) -> Vec<String> {
    if !has_confluence_attachment_marker(node) {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    for attr in [
        "data-linked-resource-default-alias",
        "data-linked-resource-title",
    ] {
        if let Some(value) = node.attr(attr).filter(|value| !value.is_empty()) {
            candidates.push(value.to_string());
        }
    }
    if let Some(filename) = encoded_xml_attachment_filename(node) {
        candidates.push(filename);
    }
    if let Some(filename) = image_src_filename(node) {
        candidates.push(filename);
    }
    candidates
}

fn has_confluence_attachment_marker(node: &dom_query::Node<'_>) -> bool {
    node.attr("data-media-id")
        .or_else(|| node.attr("data-linked-resource-file-id"))
        .is_some()
        || node.attr("data-encoded-xml").is_some()
        || node
            .attr("data-linked-resource-type")
            .is_some_and(|value| value.contains("attachment"))
        || (node.attr("data-linked-resource-type").is_none()
            && node.attr("data-linked-resource-id").is_some())
}

fn encoded_xml_attachment_filename(node: &dom_query::Node<'_>) -> Option<String> {
    let encoded_xml = node.attr("data-encoded-xml")?;
    image_filename(&percent_decode(&encoded_xml))
}

fn image_src_filename(node: &dom_query::Node<'_>) -> Option<String> {
    let src = node.attr("src")?;
    let path = src.split(['?', '#']).next().unwrap_or(src.as_ref());
    let filename = path.rsplit('/').find(|part| !part.is_empty())?;
    let decoded = percent_decode(filename);
    (!decoded.is_empty()).then_some(decoded)
}

fn unique_placeholder_prefix<'a>(html: &str, captions: impl Iterator<Item = &'a String>) -> String {
    let captions = captions.collect::<Vec<_>>();
    let mut index = 0_u64;
    loop {
        let prefix = format!("CTM_IMAGE_CAPTION_PLACEHOLDER_{index}_");
        if !html.contains(&prefix) && captions.iter().all(|caption| !caption.contains(&prefix)) {
            return prefix;
        }
        index += 1;
    }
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

fn replace_placeholder(
    markdown: &str,
    placeholder: &str,
    replacement: &CaptionReplacement,
) -> String {
    let mut output = String::with_capacity(markdown.len());
    for line in markdown.split_inclusive('\n') {
        let replacement = if is_markdown_table_row(line) {
            replacement.table_cell_markdown.as_str()
        } else {
            replacement.block_markdown.as_str()
        };
        output.push_str(&line.replace(placeholder, replacement));
    }
    output
}

fn is_markdown_table_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.ends_with('|')
}

fn escaped_markdown_caption(caption: &str) -> String {
    caption.replace('\\', r"\\").replace('*', r"\*")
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
