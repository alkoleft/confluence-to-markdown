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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PagePropertiesReportFormat {
    Frozen,
    Dataview,
}

impl PagePropertiesReportFormat {
    #[must_use]
    pub fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "frozen" => Some(Self::Frozen),
            "dataview" => Some(Self::Dataview),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PagePropertiesReportOptions<'a> {
    pub format: PagePropertiesReportFormat,
    pub source_path: Option<&'a str>,
    pub rendered_html: Option<&'a str>,
}

impl Default for PagePropertiesReportOptions<'_> {
    fn default() -> Self {
        Self {
            format: PagePropertiesReportFormat::Frozen,
            source_path: None,
            rendered_html: None,
        }
    }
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
    preprocess_page_properties_with_report(html, format, PagePropertiesReportOptions::default())
}

#[must_use]
pub fn preprocess_page_properties_with_report(
    html: &str,
    format: PagePropertiesFormat,
    report_options: PagePropertiesReportOptions<'_>,
) -> PagePropertiesPreprocess {
    let document = Document::fragment(html);
    let mut all_properties = BTreeMap::new();

    preprocess_page_properties_reports(&document, report_options);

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

fn preprocess_page_properties_reports(
    document: &Document,
    options: PagePropertiesReportOptions<'_>,
) {
    match options.format {
        PagePropertiesReportFormat::Frozen => {
            let mut rendered_reports =
                rendered_page_properties_reports(options.rendered_html.unwrap_or_default());
            for report in document
                .select("table.metadata-summary-macro")
                .nodes()
                .to_vec()
            {
                let Some(cql) = report.attr("data-cql").map(|value| value.to_string()) else {
                    continue;
                };
                if let Some(index) = rendered_reports
                    .iter()
                    .position(|rendered| rendered.cql == cql)
                {
                    let rendered = rendered_reports.remove(index).html;
                    report.replace_with_html(rendered);
                }
            }
        }
        PagePropertiesReportFormat::Dataview => {
            for report in document
                .select("table.metadata-summary-macro")
                .nodes()
                .to_vec()
            {
                report.replace_with_html(page_properties_report_dataview(
                    &report,
                    options.source_path,
                ));
            }
        }
    }
}

struct RenderedPagePropertiesReport {
    cql: String,
    html: String,
}

fn rendered_page_properties_reports(html: &str) -> Vec<RenderedPagePropertiesReport> {
    let document = Document::fragment(html);
    document
        .select("table.metadata-summary-macro")
        .nodes()
        .iter()
        .filter_map(|node| {
            Some(RenderedPagePropertiesReport {
                cql: node.attr("data-cql")?.to_string(),
                html: node.html().to_string(),
            })
        })
        .collect::<Vec<_>>()
}

fn page_properties_report_dataview(report: &Node<'_>, source_path: Option<&str>) -> String {
    code_block_html(
        "dataview",
        &page_properties_report_dataview_query(report, source_path),
    )
}

fn page_properties_report_dataview_query(report: &Node<'_>, source_path: Option<&str>) -> String {
    let mut query = String::new();
    let headings = report.attr("data-headings").unwrap_or_default();
    let columns = headings
        .split(',')
        .map(str::trim)
        .filter(|heading| !heading.is_empty())
        .map(|heading| format!(r#"{} AS "{}""#, property_key(heading), heading))
        .collect::<Vec<_>>()
        .join(", ");
    if columns.is_empty() {
        query.push_str("TABLE");
    } else {
        let _ = write!(query, "TABLE {columns}");
    }

    let from = page_properties_report_from_clause(report, source_path);
    if !from.is_empty() {
        let _ = write!(query, "\nFROM {from}");
    }

    if let Some(sort_by) = report.attr("data-sort-by") {
        let sort_by = sort_by.trim();
        if !sort_by.is_empty() {
            let direction = if report
                .attr("data-reverse-sort")
                .is_some_and(|value| value.as_ref() == "true")
            {
                "DESC"
            } else {
                "ASC"
            };
            let _ = write!(query, "\nSORT {} {direction}", property_key(sort_by));
        }
    }
    query
}

fn page_properties_report_from_clause(report: &Node<'_>, source_path: Option<&str>) -> String {
    let cql = report.attr("data-cql");
    let source = cql
        .as_deref()
        .filter(|cql| cql_targets_current_content(report, cql))
        .and(source_path)
        .and_then(dataview_source_folder)
        .map(|folder| format!(r#""{}""#, folder.replace('"', r#"\""#)));
    let label = cql
        .as_deref()
        .and_then(cql_label)
        .map(|label| format!("#{label}"));

    match (source, label) {
        (Some(source), Some(label)) => format!("{source} AND {label}"),
        (Some(source), None) => source,
        (None, Some(label)) => label,
        (None, None) => String::new(),
    }
}

fn cql_targets_current_content(report: &Node<'_>, cql: &str) -> bool {
    cql_relation_values(cql, "parent").any(|value| value == "currentContent()")
        || cql_relation_values(cql, "ancestor").any(|value| value == "currentContent()")
        || report
            .attr("data-current-content-id")
            .is_some_and(|id| cql_relation_values(cql, "parent").any(|value| value == id.as_ref()))
}

fn cql_relation_values<'a>(cql: &'a str, relation: &'a str) -> impl Iterator<Item = String> + 'a {
    cql.split(" and ").filter_map(move |clause| {
        let (key, value) = clause.split_once('=')?;
        (key.trim() == relation).then(|| unquote_cql_value(value.trim()).to_string())
    })
}

fn unquote_cql_value(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        })
        .unwrap_or(value)
}

fn dataview_source_folder(path: &str) -> Option<String> {
    let path = path.trim().trim_matches('/');
    if path.is_empty() {
        return None;
    }
    path.rsplit_once('/').map_or_else(
        || Some(path.to_string()),
        |(parent, _)| Some(parent.to_string()),
    )
}

fn cql_label(cql: &str) -> Option<String> {
    let label_start = cql.find("label")?;
    let after_label = &cql[label_start + "label".len()..];
    let equals_start = after_label.find('=')?;
    let after_equals = after_label[equals_start + 1..].trim_start();
    quoted_value(after_equals)
}

fn quoted_value(value: &str) -> Option<String> {
    let quote = value.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &value[quote.len_utf8()..];
    let end = rest.find(quote)?;
    Some(rest[..end].to_string())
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

fn code_block_html(language: &str, text: &str) -> String {
    format!(
        r#"<pre data-syntaxhighlighter-params="brush: {}; gutter: false">{}</pre>"#,
        escape_html(language),
        escape_html(text)
    )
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
