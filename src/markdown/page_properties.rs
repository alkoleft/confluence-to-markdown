use std::collections::BTreeMap;
use std::fmt::Write as _;

use dom_query::{Document, Node};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PagePropertiesFormat {
    Frontmatter,
    Table,
    FrontmatterAndTable,
    DataviewInlineField,
    MetaBindViewFields,
}

impl PagePropertiesFormat {
    #[must_use]
    pub fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "frontmatter" => Some(Self::Frontmatter),
            "table" => Some(Self::Table),
            "frontmatter_and_table" => Some(Self::FrontmatterAndTable),
            "dataview-inline-field" => Some(Self::DataviewInlineField),
            "meta-bind-view-fields" => Some(Self::MetaBindViewFields),
            _ => None,
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct PagePropertiesConversion {
    pub markdown: String,
    pub properties: BTreeMap<String, String>,
}

pub struct PagePropertiesPreprocess {
    pub html: String,
    pub properties: BTreeMap<String, String>,
}

#[must_use]
pub fn convert_page_properties(
    html: &str,
    format: PagePropertiesFormat,
) -> PagePropertiesConversion {
    let preprocessed = preprocess_page_properties(html, format);
    PagePropertiesConversion {
        markdown: super::storage_body_to_markdown(&preprocessed.html),
        properties: preprocessed.properties,
    }
}

#[must_use]
pub fn preprocess_page_properties(
    html: &str,
    format: PagePropertiesFormat,
) -> PagePropertiesPreprocess {
    let document = Document::fragment(html);
    let mut all_properties = BTreeMap::new();

    for details in document
        .select(r#"[data-macro-name="details"]"#)
        .nodes()
        .to_vec()
    {
        let rows = property_rows(&details);
        match format {
            PagePropertiesFormat::Frontmatter => {
                insert_properties(&rows, &mut all_properties);
                details.replace_with_html("<p></p>");
            }
            PagePropertiesFormat::Table => {}
            PagePropertiesFormat::FrontmatterAndTable => {
                insert_properties(&rows, &mut all_properties);
            }
            PagePropertiesFormat::DataviewInlineField => {
                details.replace_with_html(dataview_inline_fields(&rows));
            }
            PagePropertiesFormat::MetaBindViewFields => {
                insert_properties(&rows, &mut all_properties);
                details.replace_with_html(meta_bind_view_table(&rows));
            }
        }
    }

    PagePropertiesPreprocess {
        html: document.inner_html().to_string(),
        properties: all_properties,
    }
}

fn property_rows(details: &Node<'_>) -> Vec<(String, String)> {
    details
        .descendants()
        .iter()
        .filter(|row| row.is("tr"))
        .filter_map(|row| {
            let cells = row
                .element_children()
                .into_iter()
                .filter(|cell| cell.is("th") || cell.is("td"))
                .collect::<Vec<_>>();
            let key = cells.first()?.formatted_text().trim().to_string();
            let value = cells.get(1).map_or_else(String::new, property_value);
            (!key.is_empty()).then_some((key, value))
        })
        .collect()
}

fn property_value(cell: &Node<'_>) -> String {
    super::storage_body_to_markdown(&cell.inner_html())
        .trim()
        .to_string()
}

fn insert_properties(rows: &[(String, String)], properties: &mut BTreeMap<String, String>) {
    for (display_key, value) in rows {
        let base_key = property_key(display_key);
        let key = unique_property_key(properties, &base_key);
        properties.insert(key, value.clone());
    }
}

fn unique_property_key(properties: &BTreeMap<String, String>, base_key: &str) -> String {
    if !properties.contains_key(base_key) {
        return base_key.to_string();
    }
    for suffix in 2.. {
        let candidate = format!("{base_key}_{suffix}");
        if !properties.contains_key(&candidate) {
            return candidate;
        }
    }
    unreachable!("unbounded suffix search must return");
}

fn dataview_inline_fields(rows: &[(String, String)]) -> String {
    let mut seen = BTreeMap::<String, usize>::new();
    let mut fields = String::new();
    for (key, value) in rows {
        let count = seen
            .entry(key.clone())
            .and_modify(|count| *count += 1)
            .or_insert(1);
        let display_key = if *count == 1 {
            key.clone()
        } else {
            format!("{key} {count}")
        };
        let _ = write!(
            fields,
            "<p>{}:: {}</p>",
            escape_html(&display_key),
            escape_html(value)
        );
    }
    fields
}

fn meta_bind_view_table(rows: &[(String, String)]) -> String {
    let mut cells = String::new();
    for (key, _) in rows {
        let property = property_key(key);
        let _ = write!(
            cells,
            "<tr><td><strong>{}</strong></td><td><code>VIEW[{{{property}}}][text(renderMarkdown)]</code></td></tr>",
            escape_html(key)
        );
    }
    format!("<table>{cells}</table>")
}

fn property_key(display_key: &str) -> String {
    let mut key = String::new();
    let mut previous_separator = false;

    for ch in display_key.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            key.push(ch);
            previous_separator = false;
        } else if !previous_separator {
            key.push('_');
            previous_separator = true;
        }
    }

    let key = key.trim_matches('_').to_string();
    if key.is_empty() {
        "property".to_string()
    } else {
        key
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
