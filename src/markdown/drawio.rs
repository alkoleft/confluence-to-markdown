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
pub fn load_and_parse_drawio(file_path: impl AsRef<Path>) -> Option<String> {
    let xml_content = load_drawio_file(file_path)?;
    let mermaid_data = extract_mermaid_data(&xml_content)?;
    let mermaid_diagram = parse_mermaid_json(&mermaid_data);
    Some(format_mermaid_markdown(&mermaid_diagram))
}
