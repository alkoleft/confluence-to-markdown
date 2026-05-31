use std::collections::BTreeMap;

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
