use std::path::{Component, Path};

use dom_query::Document;
use url::Url;

use crate::confluence::ConfluenceRef;

const PAGE_LINK_PLACEHOLDER_PREFIX: &str = "CTM_PAGE_LINK_PLACEHOLDER_";
const PAGE_LINK_PLACEHOLDER_SUFFIX: &str = "__";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageLinkStyle {
    Relative,
    Wiki,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageLinkTarget<'a> {
    pub page_id: &'a str,
    pub title: &'a str,
    pub export_path: &'a str,
    pub title_is_ambiguous: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageLinkOptions<'a> {
    pub style: PageLinkStyle,
    pub base_url: &'a str,
    pub source_path: Option<&'a str>,
    pub targets: &'a [PageLinkTarget<'a>],
}

impl PageLinkOptions<'_> {
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            style: PageLinkStyle::Relative,
            base_url: "",
            source_path: None,
            targets: &[],
        }
    }
}

pub struct Preprocessed {
    pub html: String,
    placeholder_prefix: String,
    replacements: Vec<String>,
}

#[must_use]
pub fn preprocess(html: &str, options: PageLinkOptions<'_>) -> Preprocessed {
    if options.targets.is_empty()
        && options.base_url.is_empty()
        && options.style != PageLinkStyle::Wiki
    {
        return Preprocessed {
            html: html.to_string(),
            placeholder_prefix: String::new(),
            replacements: Vec::new(),
        };
    }

    let document = Document::fragment(html);
    let mut replacements = Vec::new();
    let placeholder_prefix = unique_placeholder_prefix(html, &options);
    for node in document.select("a").nodes().to_vec() {
        if options.style == PageLinkStyle::Wiki
            && let Some(anchor) = wiki_anchor_link(&node)
        {
            replace_with_placeholder(&node, &placeholder_prefix, &mut replacements, anchor);
            continue;
        }

        if let Some(autolink) = external_autolink(&node, options.base_url) {
            replace_with_placeholder(&node, &placeholder_prefix, &mut replacements, autolink);
            continue;
        }

        let Some(page_id) = page_id_from_link(&node, options.base_url) else {
            continue;
        };
        let Some(target) = options
            .targets
            .iter()
            .find(|target| target.page_id == page_id)
        else {
            continue;
        };
        replace_with_placeholder(
            &node,
            &placeholder_prefix,
            &mut replacements,
            render_link(*target, options),
        );
    }

    Preprocessed {
        html: document.inner_html().to_string(),
        placeholder_prefix,
        replacements,
    }
}

#[must_use]
pub fn replace_placeholders(markdown: &str, preprocessed: &Preprocessed) -> String {
    let mut output = markdown.to_string();
    for (index, replacement) in preprocessed.replacements.iter().enumerate().rev() {
        let placeholder = page_link_placeholder(&preprocessed.placeholder_prefix, index);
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

fn external_autolink(node: &dom_query::Node<'_>, base_url: &str) -> Option<String> {
    if base_url.is_empty() {
        return None;
    }
    let href = node.attr("href")?;
    let parsed = Url::parse(&href).ok()?;
    if same_confluence_base(&parsed, base_url) {
        return None;
    }
    let href = href.as_ref();
    (node.text().trim() == href).then(|| format!("<{href}>"))
}

fn page_id_from_link(node: &dom_query::Node<'_>, base_url: &str) -> Option<String> {
    if node
        .attr("data-linked-resource-type")
        .is_some_and(|value| value.contains("page"))
    {
        if href_is_outside_base(node, base_url) {
            return None;
        }
        let page_id = node.attr("data-linked-resource-id")?;
        if !page_id.is_empty() && page_id.as_ref() != "null" {
            return Some(page_id.to_string());
        }
    }

    let href = node.attr("href")?;
    let parsed = Url::parse(&href).ok()?;
    if !same_confluence_base(&parsed, base_url) {
        return None;
    }
    let query_page_id = parsed.query_pairs().find_map(|(key, value)| {
        key.eq_ignore_ascii_case("pageId")
            .then(|| value.into_owned())
    });
    if query_page_id
        .as_deref()
        .is_some_and(|page_id| page_id.chars().all(|ch| ch.is_ascii_digit()))
    {
        return query_page_id;
    }
    ConfluenceRef::parse(href.as_ref())
        .ok()
        .and_then(|reference| reference.page_id)
}

fn href_is_outside_base(node: &dom_query::Node<'_>, base_url: &str) -> bool {
    node.attr("href")
        .and_then(|href| parse_href_against_base(&href, base_url))
        .is_some_and(|url| !same_confluence_base(&url, base_url))
}

fn parse_href_against_base(href: &str, base_url: &str) -> Option<Url> {
    Url::parse(href).ok().or_else(|| {
        Url::parse(base_url)
            .ok()
            .and_then(|base| base.join(href).ok())
    })
}

fn same_confluence_base(parsed: &Url, base_url: &str) -> bool {
    let Ok(base) = Url::parse(base_url) else {
        return false;
    };
    parsed.scheme() == base.scheme()
        && parsed.host_str() == base.host_str()
        && parsed.port_or_known_default() == base.port_or_known_default()
        && path_matches_base(parsed.path(), base.path())
}

fn path_matches_base(path: &str, base_path: &str) -> bool {
    let base_path = base_path.trim_end_matches('/');
    if base_path.is_empty() {
        return true;
    }
    path == base_path || path.starts_with(&format!("{base_path}/"))
}

fn render_link(target: PageLinkTarget<'_>, options: PageLinkOptions<'_>) -> String {
    match options.style {
        PageLinkStyle::Wiki => {
            if target.title_is_ambiguous {
                format!(
                    "[[{}|{}]]",
                    strip_markdown_extension(target.export_path),
                    target.title
                )
            } else {
                format!("[[{}]]", target.title)
            }
        }
        PageLinkStyle::Relative => {
            let path = relative_href(target.export_path, options.source_path);
            format!("[{}]({})", target.title, path.replace(' ', "%20"))
        }
    }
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

fn strip_markdown_extension(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

fn replace_with_placeholder(
    node: &dom_query::Node<'_>,
    placeholder_prefix: &str,
    replacements: &mut Vec<String>,
    replacement: String,
) {
    let placeholder = page_link_placeholder(placeholder_prefix, replacements.len());
    replacements.push(replacement);
    node.replace_with_html(format!("<span>{placeholder}</span>"));
}

fn page_link_placeholder(placeholder_prefix: &str, index: usize) -> String {
    format!("{placeholder_prefix}{index}{PAGE_LINK_PLACEHOLDER_SUFFIX}")
}

fn unique_placeholder_prefix(html: &str, options: &PageLinkOptions<'_>) -> String {
    let mut index = 0_u64;
    loop {
        let prefix = format!("{PAGE_LINK_PLACEHOLDER_PREFIX}{index}_");
        if !html.contains(&prefix)
            && options
                .targets
                .iter()
                .all(|target| !target_contains(target, &prefix))
        {
            return prefix;
        }
        index += 1;
    }
}

fn target_contains(target: &PageLinkTarget<'_>, text: &str) -> bool {
    target.page_id.contains(text)
        || target.title.contains(text)
        || target.export_path.contains(text)
}

fn wiki_anchor_link(node: &dom_query::Node<'_>) -> Option<String> {
    let href = node.attr("href")?;
    href.strip_prefix('#')?;
    let text = node.text().trim().to_string();
    (!text.is_empty()).then(|| format!("[[#{text}]]"))
}
