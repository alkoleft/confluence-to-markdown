use std::collections::BTreeMap;

use dom_query::Document;

const HTML_PLACEHOLDER_PREFIX: &str = "CTM_HTML_PLACEHOLDER_";
const HTML_PLACEHOLDER_SUFFIX: &str = "__";

pub struct Preprocessed {
    pub html: String,
    placeholder_prefix: String,
    replacements: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Options {
    pub enable_highlights: bool,
    pub enable_font_colors: bool,
    pub enable_status_badges: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enable_highlights: true,
            enable_font_colors: true,
            enable_status_badges: true,
        }
    }
}

#[must_use]
pub fn preprocess(html: &str, options: Options) -> Preprocessed {
    let document = Document::fragment(html);
    let color_ids = color_id_map(&document);
    let placeholder_prefix = unique_placeholder_prefix(html);
    let mut replacements = Vec::new();

    for node in document.select("style").nodes().to_vec() {
        node.replace_with_html("");
    }

    for node in document.select("a").nodes().to_vec() {
        if let Some(href) = node.attr("href")
            && let Some(anchor) = href.strip_prefix('#')
        {
            let slug = markdown_anchor_slug(anchor);
            node.replace_with_html(format!(
                r##"<a href="#{}">{}</a>"##,
                escape_html(&slug),
                node.inner_html()
            ));
        }
    }

    for node in document.select("span").nodes().to_vec() {
        if options.enable_status_badges && is_status_badge(&node) {
            let color = status_badge_color(&node).unwrap_or("#dfe1e6");
            replace_with_html_placeholder(
                &node,
                &placeholder_prefix,
                &mut replacements,
                mark_element("mark", "background", color, &node.inner_html()),
            );
            continue;
        }

        if let Some(style) = node.attr("style") {
            if options.enable_highlights
                && let Some(color) = rgb_style_color(&style, "background-color")
            {
                replace_with_html_placeholder(
                    &node,
                    &placeholder_prefix,
                    &mut replacements,
                    mark_element("mark", "background", &color, &node.inner_html()),
                );
                continue;
            }
            if options.enable_font_colors
                && let Some(color) = rgb_style_color(&style, "color")
            {
                replace_with_html_placeholder(
                    &node,
                    &placeholder_prefix,
                    &mut replacements,
                    mark_element("font", "color", &color, &node.inner_html()),
                );
                continue;
            }
        }

        if options.enable_font_colors
            && let Some(color_id) = node.attr("data-colorid")
            && let Some(color) = color_ids.get(color_id.as_ref())
        {
            replace_with_html_placeholder(
                &node,
                &placeholder_prefix,
                &mut replacements,
                mark_element("font", "color", color, &node.inner_html()),
            );
        }
    }

    Preprocessed {
        html: strip_style_blocks(&document.inner_html()),
        placeholder_prefix,
        replacements,
    }
}

#[must_use]
pub fn replace_placeholders(markdown: &str, preprocessed: &Preprocessed) -> String {
    let mut output = markdown.to_string();
    for (index, replacement) in preprocessed.replacements.iter().enumerate().rev() {
        let placeholder = html_placeholder(&preprocessed.placeholder_prefix, index);
        output = replace_placeholder(&output, &placeholder, replacement);
    }
    output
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

#[must_use]
pub fn escape_plain_square_brackets(markdown: &str) -> String {
    let chars = markdown.chars().collect::<Vec<_>>();
    let mut output = String::with_capacity(markdown.len());
    let mut index = 0;
    let mut in_code = false;

    while index < chars.len() {
        let ch = chars[index];
        if ch == '`' {
            in_code = !in_code;
            output.push(ch);
            index += 1;
            continue;
        }

        if !in_code
            && ch == '['
            && let Some(close) = matching_square_bracket_end(&chars, index)
        {
            let is_markdown_link = chars.get(close + 1).is_some_and(|next| *next == '(');
            let is_callout = chars.get(index + 1).is_some_and(|next| *next == '!');
            let is_wiki_link = chars.get(index + 1).is_some_and(|next| *next == '[');
            if is_markdown_link || is_callout || is_wiki_link {
                output.extend(chars[index..=close].iter());
            } else {
                output.push_str(r"\[");
                output.extend(chars[index + 1..close].iter());
                output.push_str(r"\]");
            }
            index = close + 1;
            continue;
        }

        output.push(ch);
        index += 1;
    }

    output
}

fn matching_square_bracket_end(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0_u32;
    let mut index = open;
    while index < chars.len() {
        match chars[index] {
            '\\' => {
                index += 2;
                continue;
            }
            '[' => depth += 1,
            ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn mark_element(tag: &str, property: &str, color: &str, inner_html: &str) -> String {
    format!(r#"<{tag} style="{property}: {color};">{inner_html}</{tag}>"#)
}

fn replace_with_html_placeholder(
    node: &dom_query::Node<'_>,
    placeholder_prefix: &str,
    replacements: &mut Vec<String>,
    html: String,
) {
    let placeholder = html_placeholder(placeholder_prefix, replacements.len());
    replacements.push(html);
    node.replace_with_html(format!("<span>{placeholder}</span>"));
}

fn html_placeholder(placeholder_prefix: &str, index: usize) -> String {
    format!("{placeholder_prefix}{index}{HTML_PLACEHOLDER_SUFFIX}")
}

fn unique_placeholder_prefix(html: &str) -> String {
    let mut index = 0_u64;
    loop {
        let prefix = format!("{HTML_PLACEHOLDER_PREFIX}{index}_");
        if !html.contains(&prefix) {
            return prefix;
        }
        index += 1;
    }
}

fn strip_style_blocks(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut offset = 0;
    while let Some(relative_start) = html[offset..].find("<style") {
        let start = offset + relative_start;
        output.push_str(&html[offset..start]);
        let Some(relative_tag_end) = html[start..].find('>') else {
            offset = start;
            break;
        };
        let content_start = start + relative_tag_end + 1;
        let Some(relative_end) = html[content_start..].find("</style>") else {
            offset = content_start;
            break;
        };
        offset = content_start + relative_end + "</style>".len();
    }
    output.push_str(&html[offset..]);
    output
}

fn color_id_map(document: &Document) -> BTreeMap<String, String> {
    let mut colors = BTreeMap::new();
    for node in document.select("style").nodes() {
        let css = node.text();
        let mut offset = 0;
        while let Some(relative_start) = css[offset..].find("[data-colorid=") {
            let start = offset + relative_start + "[data-colorid=".len();
            let Some(relative_end) = css[start..].find(']') else {
                break;
            };
            let id = css[start..start + relative_end]
                .trim_matches(|ch| ch == '"' || ch == '\'')
                .to_string();
            let Some(rule_start) = css[start + relative_end..].find('{') else {
                offset = start + relative_end;
                continue;
            };
            let rule_start = start + relative_end + rule_start + 1;
            let Some(rule_end) = css[rule_start..].find('}') else {
                break;
            };
            let rule = &css[rule_start..rule_start + rule_end];
            if let Some(color) = css_hex_color(rule, "color") {
                colors.insert(id, color);
            }
            offset = rule_start + rule_end + 1;
        }
    }
    colors
}

fn is_status_badge(node: &dom_query::Node<'_>) -> bool {
    node.attr("data-macro-name")
        .is_some_and(|name| name.as_ref() == "status")
        || node.attr("class").is_some_and(|classes| {
            classes
                .split_whitespace()
                .any(|class| class == "status-macro")
        })
}

fn status_badge_color(node: &dom_query::Node<'_>) -> Option<&'static str> {
    let classes = node.attr("class")?;
    if classes
        .split_whitespace()
        .any(|class| class == "aui-lozenge-complete")
    {
        Some("#cce0ff")
    } else if classes
        .split_whitespace()
        .any(|class| class == "aui-lozenge-success")
    {
        Some("#baf3db")
    } else if classes
        .split_whitespace()
        .any(|class| class == "aui-lozenge-current")
    {
        Some("#f8e6a0")
    } else if classes
        .split_whitespace()
        .any(|class| class == "aui-lozenge-error")
    {
        Some("#ffd5d2")
    } else if classes
        .split_whitespace()
        .any(|class| class == "aui-lozenge-progress")
    {
        Some("#dfd8fd")
    } else {
        Some("#dfe1e6")
    }
}

fn rgb_style_color(style: &str, property: &str) -> Option<String> {
    let value = style_property_value(style, property)?;
    let rgb = value.strip_prefix("rgb(")?.strip_suffix(')')?;
    let channels = rgb
        .split(',')
        .map(|channel| channel.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    (channels.len() == 3)
        .then(|| format!("#{:02x}{:02x}{:02x}", channels[0], channels[1], channels[2]))
}

fn style_property_value<'a>(style: &'a str, property: &str) -> Option<&'a str> {
    for declaration in style.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case(property) {
            return Some(value.trim());
        }
    }
    None
}

fn css_hex_color(style: &str, property: &str) -> Option<String> {
    let value = style_property_value(style, property)?.to_ascii_lowercase();
    is_hex_color(&value).then_some(value)
}

fn is_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

fn markdown_anchor_slug(anchor: &str) -> String {
    let mut slug = String::new();
    let mut previous_hyphen = false;
    for ch in anchor.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            slug.push(ch);
            previous_hyphen = false;
        } else if ch == '-' && !previous_hyphen {
            slug.push('-');
            previous_hyphen = true;
        }
    }
    slug.trim_matches('-').to_string()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
