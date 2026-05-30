use std::fmt::Write as _;

use quick_html2md::{MarkdownOptions, html_to_markdown_with_options};

use crate::confluence::Page;

#[must_use]
pub fn page_to_markdown(page: &Page, include_document_title: bool) -> String {
    let options = MarkdownOptions::new()
        .include_links(true)
        .include_images(true)
        .preserve_tables(true)
        .preserve_code(true)
        .preserve_lists(true)
        .preserve_blockquotes(true);

    let mut body = html_to_markdown_with_options(&page.html, &options);
    body = body.trim().to_string();

    let mut output = String::new();
    output.push_str("---\n");
    let _ = writeln!(output, "confluence_page_id: \"{}\"", escape_yaml(&page.id));
    let _ = writeln!(
        output,
        "confluence_space_key: \"{}\"",
        escape_yaml(&page.space_key)
    );
    if let Some(version) = page.version {
        let _ = writeln!(output, "confluence_version: {version}");
    }
    if let Some(web_url) = &page.web_url {
        let _ = writeln!(output, "confluence_web_url: \"{}\"", escape_yaml(web_url));
    }
    output.push_str("---\n\n");

    if include_document_title {
        output.push_str("# ");
        output.push_str(&page.title);
        output.push_str("\n\n");
    }
    output.push_str(&body);
    output.push('\n');
    output
}

fn escape_yaml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use crate::confluence::Page;

    use super::page_to_markdown;

    #[test]
    fn converts_basic_page() {
        let page = Page {
            id: "123".to_string(),
            title: "Title".to_string(),
            space_key: "DOC".to_string(),
            html: "<p>Hello <strong>world</strong></p>".to_string(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            version: Some(2),
            ancestors: Vec::new(),
        };

        let markdown = page_to_markdown(&page, true);

        assert!(markdown.contains("# Title"));
        assert!(markdown.contains("Hello **world**"));
        assert!(markdown.contains("confluence_page_id"));
    }
}
