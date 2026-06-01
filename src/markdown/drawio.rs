use std::fs;
use std::path::Path;

#[must_use]
pub fn load_drawio_file(file_path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(file_path).ok()
}

#[must_use]
pub fn extract_mermaid_data(xml_content: &str) -> Option<String> {
    let document = roxmltree::Document::parse(xml_content).ok()?;
    document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "UserObject")?
        .attribute("mermaidData")
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

#[must_use]
pub fn parse_mermaid_json(mermaid_data: &str) -> String {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(mermaid_data) else {
        return mermaid_data.to_string();
    };

    parsed
        .get("data")
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| mermaid_data.to_string(), ToOwned::to_owned)
}

#[must_use]
pub fn format_mermaid_markdown(mermaid_diagram: &str) -> String {
    format!("```mermaid\n{mermaid_diagram}\n```")
}

#[must_use]
pub fn format_drawio_markdown(source_href: &str, preview_href: Option<&str>) -> String {
    let source_link = format!("[draw.io source]({source_href})");
    match preview_href.filter(|href| !href.is_empty()) {
        Some(href) => format!("![draw.io preview]({href})\n\n{source_link}"),
        None => source_link,
    }
}

#[must_use]
pub fn load_and_parse_drawio(file_path: impl AsRef<Path>) -> Option<String> {
    let file_path = file_path.as_ref();
    let source_href = file_path.to_string_lossy();
    load_and_parse_drawio_with_links(file_path, None, &source_href)
}

#[must_use]
pub fn load_and_parse_drawio_with_preview(
    file_path: impl AsRef<Path>,
    preview_href: Option<&str>,
) -> Option<String> {
    let file_path = file_path.as_ref();
    let source_href = file_path.to_string_lossy();
    load_and_parse_drawio_with_links(file_path, preview_href, &source_href)
}

#[must_use]
pub fn load_and_parse_drawio_with_links(
    file_path: impl AsRef<Path>,
    preview_href: Option<&str>,
    source_href: &str,
) -> Option<String> {
    let xml_content = load_drawio_file(file_path)?;
    let markdown = extract_mermaid_data(&xml_content).map_or_else(
        || format_drawio_markdown(source_href, preview_href),
        |mermaid_data| {
            let mermaid_diagram = parse_mermaid_json(&mermaid_data);
            format_mermaid_markdown(&mermaid_diagram)
        },
    );
    Some(markdown)
}
