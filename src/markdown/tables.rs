use dom_query::Document;
use quick_html2md::{MarkdownOptions, html_to_markdown_with_options};

const TABLE_PLACEHOLDER_PREFIX: &str = "CTM_TABLE_PLACEHOLDER_";
const TABLE_PLACEHOLDER_SUFFIX: &str = "__";

pub struct Preprocessed {
    pub html: String,
    placeholder_prefix: String,
    replacements: Vec<String>,
}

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

pub fn preprocess(html: &str, options: Options) -> Preprocessed {
    let document = Document::fragment(html);
    let placeholder_prefix = unique_placeholder_prefix(html);
    let mut replacements = Vec::new();
    let tables = document.select("table").nodes().to_vec();
    for table in tables {
        if is_inside_table(&table) {
            continue;
        }

        let placeholder = table_placeholder(&placeholder_prefix, replacements.len());
        replacements.push(table_to_markdown(&table, options));
        table.replace_with_html(format!("<p>{placeholder}</p>"));
    }
    Preprocessed {
        html: document.inner_html().to_string(),
        placeholder_prefix,
        replacements,
    }
}

#[must_use]
pub fn replace_placeholders(markdown: &str, preprocessed: &Preprocessed) -> String {
    let mut output = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(start) = rest.find(&preprocessed.placeholder_prefix) {
        output.push_str(&rest[..start]);
        let after_prefix = &rest[start + preprocessed.placeholder_prefix.len()..];
        let digit_len = after_prefix.bytes().take_while(u8::is_ascii_digit).count();
        if digit_len == 0 || !after_prefix[digit_len..].starts_with(TABLE_PLACEHOLDER_SUFFIX) {
            output.push_str(&preprocessed.placeholder_prefix);
            rest = after_prefix;
            continue;
        }

        let index = &after_prefix[..digit_len];
        let after_placeholder = &after_prefix[digit_len + TABLE_PLACEHOLDER_SUFFIX.len()..];
        if let Ok(index) = index.parse::<usize>()
            && let Some(replacement) = preprocessed.replacements.get(index)
        {
            output.push_str(replacement);
        } else {
            output.push_str(&preprocessed.placeholder_prefix);
            output.push_str(index);
            output.push_str(TABLE_PLACEHOLDER_SUFFIX);
        }
        rest = after_placeholder;
    }
    output.push_str(rest);
    output
}

fn table_placeholder(placeholder_prefix: &str, index: usize) -> String {
    format!("{placeholder_prefix}{index}{TABLE_PLACEHOLDER_SUFFIX}")
}

fn unique_placeholder_prefix(html: &str) -> String {
    let mut index = 0_u64;
    loop {
        let prefix = format!("{TABLE_PLACEHOLDER_PREFIX}{index}_");
        if !html.contains(&prefix) {
            return prefix;
        }
        index += 1;
    }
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
