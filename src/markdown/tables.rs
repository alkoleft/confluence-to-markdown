use dom_query::Document;
use quick_html2md::{MarkdownOptions, html_to_markdown_with_options};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Options {
    pub enable_cell_highlights: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enable_cell_highlights: true,
        }
    }
}

pub fn preprocess(html: &str, replacements: &mut Vec<String>, options: Options) -> String {
    let document = Document::fragment(html);
    let tables = document.select("table").nodes().to_vec();
    for table in tables {
        if is_inside_table(&table) {
            continue;
        }

        let placeholder = format!("CTM_TABLE_PLACEHOLDER_{}", replacements.len());
        replacements.push(table_to_markdown(&table, options));
        table.replace_with_html(format!("<p>{placeholder}</p>"));
    }
    document.inner_html().to_string()
}

#[must_use]
pub fn replace_placeholders(markdown: &str, replacements: &[String]) -> String {
    let mut output = markdown.to_string();
    for (index, replacement) in replacements.iter().enumerate() {
        let placeholder = format!("CTM_TABLE_PLACEHOLDER_{index}");
        output = output.replace(&placeholder, replacement);
    }
    output
}

fn is_inside_table(node: &dom_query::Node<'_>) -> bool {
    node.ancestors(None)
        .iter()
        .any(|ancestor| ancestor.is("table"))
}

fn table_to_markdown(table: &dom_query::Node<'_>, options: Options) -> String {
    let rows = table_rows(table);
    if rows.is_empty() {
        return String::new();
    }

    let column_count = rows.iter().map(Vec::len).max().unwrap_or_default();
    if column_count == 0 {
        return String::new();
    }

    let has_header = rows
        .first()
        .is_some_and(|row| row.iter().all(|cell| cell.is("th")));
    let mut rendered_rows = rows
        .iter()
        .map(|row| {
            let mut cells = row
                .iter()
                .map(|cell| table_cell_markdown(cell, options))
                .collect::<Vec<_>>();
            cells.resize(column_count, String::new());
            cells
        })
        .collect::<Vec<_>>();

    if !has_header {
        rendered_rows.insert(0, vec![String::new(); column_count]);
    }

    let mut output = String::new();
    output.push_str(&markdown_table_row(&rendered_rows[0]));
    output.push('\n');
    output.push_str(&markdown_table_separator(column_count));
    for row in rendered_rows.iter().skip(1) {
        output.push('\n');
        output.push_str(&markdown_table_row(row));
    }
    output
}

fn table_rows<'a>(table: &dom_query::Node<'a>) -> Vec<Vec<dom_query::Node<'a>>> {
    let mut rows = Vec::new();
    for child in table.element_children() {
        if child.is("tr") {
            rows.push(table_row_cells(&child));
        } else if child.is("thead") || child.is("tbody") || child.is("tfoot") {
            for row in child
                .element_children()
                .into_iter()
                .filter(|node| node.is("tr"))
            {
                rows.push(table_row_cells(&row));
            }
        }
    }
    rows.into_iter().filter(|row| !row.is_empty()).collect()
}

fn table_row_cells<'a>(row: &dom_query::Node<'a>) -> Vec<dom_query::Node<'a>> {
    row.element_children()
        .into_iter()
        .filter(|node| node.is("td") || node.is("th"))
        .collect()
}

fn table_cell_markdown(cell: &dom_query::Node<'_>, options: Options) -> String {
    let highlight = options
        .enable_cell_highlights
        .then(|| {
            cell.attr("data-highlight-colour").and_then(|color| {
                let normalized = color.to_ascii_lowercase();
                is_user_highlight_color(&normalized).then_some(normalized)
            })
        })
        .flatten();

    if cell.descendants().iter().any(|node| node.is("table")) {
        let content = normalize_table_cell_text(&cell.inner_html());
        return highlighted_table_cell(content, highlight.as_deref());
    }

    let content = if let Some(list) = cell
        .element_children()
        .into_iter()
        .find(|node| node.is("ul") || node.is("ol"))
    {
        if list.is("ul") {
            unordered_list_cell_markdown(&list)
        } else {
            ordered_list_cell_markdown(&list)
        }
    } else {
        normalize_table_cell_text(&inline_html_to_markdown(&cell.inner_html()))
    };
    highlighted_table_cell(content, highlight.as_deref())
}

fn unordered_list_cell_markdown(list: &dom_query::Node<'_>) -> String {
    let items = list_items(list);
    if items.len() == 1 {
        return normalize_table_cell_text(&items[0]);
    }
    items
        .iter()
        .map(|item| format!("- {}", normalize_table_cell_text(item)))
        .collect::<Vec<_>>()
        .join("<br>")
}

fn ordered_list_cell_markdown(list: &dom_query::Node<'_>) -> String {
    let start = list
        .attr("start")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1);
    list_items(list)
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let number = start + index;
            let item = normalize_table_cell_text(item);
            if item.is_empty() {
                number.to_string()
            } else {
                format!("{number}. {item}")
            }
        })
        .collect::<Vec<_>>()
        .join("<br>")
}

fn list_items(list: &dom_query::Node<'_>) -> Vec<String> {
    list.element_children()
        .into_iter()
        .filter(|node| node.is("li"))
        .map(|node| {
            inline_html_to_markdown(&node.inner_html())
                .trim()
                .to_string()
        })
        .collect()
}

fn inline_html_to_markdown(html: &str) -> String {
    let options = MarkdownOptions::new()
        .include_links(true)
        .include_images(true)
        .preserve_code(true)
        .preserve_lists(true)
        .preserve_blockquotes(true);
    html_to_markdown_with_options(&format!("<div>{html}</div>"), &options)
        .trim()
        .to_string()
}

fn normalize_table_cell_text(text: &str) -> String {
    text.replace('|', r"\|")
        .replace('\n', "<br/>")
        .trim_matches(|ch: char| ch.is_whitespace())
        .trim_start_matches("<br/>")
        .trim_end_matches("<br/>")
        .to_string()
}

fn markdown_table_row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn markdown_table_separator(column_count: usize) -> String {
    format!("| {} |", vec!["---"; column_count].join(" | "))
}

fn highlighted_table_cell(content: String, color: Option<&str>) -> String {
    let Some(color) = color else {
        return content;
    };
    let content = if content.is_empty() {
        "&nbsp;".to_string()
    } else {
        content
    };
    format!(r#"<mark style="background: {color};">{content}</mark>"#)
}

fn is_user_highlight_color(color: &str) -> bool {
    is_hex_color(color) && color != "#f4f5f7"
}

fn is_hex_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}
