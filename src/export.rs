use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config::AppConfig;
use crate::confluence::{ConfluenceClient, Page};
use crate::markdown::{
    ConfluenceUrlFrontmatterMode, MarkdownConversionOptions, PageMarkdownOptions,
    PagePropertiesFormat, page_to_markdown_with_options,
};

#[derive(Debug)]
pub enum ExportScope {
    Pages(Vec<String>),
    PagesWithDescendants(Vec<String>),
    Spaces(Vec<String>),
}

#[derive(Debug, Default)]
pub struct ExportStats {
    pub exported: usize,
    pub failed: usize,
}

/// Export all pages in the requested scope and return aggregate stats.
///
/// # Errors
///
/// Returns an error when page discovery fails. Per-page filesystem failures are counted in the
/// returned stats and reported to stderr so other pages can continue exporting.
pub async fn export(
    client: &ConfluenceClient,
    config: &AppConfig,
    scope: ExportScope,
) -> Result<ExportStats> {
    let mut stats = ExportStats::default();
    let pages = resolve_pages(client, scope).await?;

    for page in pages {
        match export_page(config, &page) {
            Ok(()) => stats.exported += 1,
            Err(error) => {
                stats.failed += 1;
                eprintln!("failed to export '{}': {error:#}", page.title);
            }
        }
    }

    Ok(stats)
}

async fn resolve_pages(client: &ConfluenceClient, scope: ExportScope) -> Result<Vec<Page>> {
    let mut pages = Vec::new();
    match scope {
        ExportScope::Pages(urls) => {
            for url in urls {
                pages.push(client.page_from_url(&url).await?);
            }
        }
        ExportScope::PagesWithDescendants(urls) => {
            for url in urls {
                pages.extend(client.pages_with_descendants_from_url(&url).await?);
            }
        }
        ExportScope::Spaces(urls) => {
            for url in urls {
                pages.extend(client.pages_in_space_url(&url).await?);
            }
        }
    }
    Ok(pages)
}

fn export_page(config: &AppConfig, page: &Page) -> Result<()> {
    let page_properties_format =
        PagePropertiesFormat::from_config_value(&config.export.page_properties_format)
            .with_context(|| {
                format!(
                    "unsupported export.page_properties_format '{}'",
                    config.export.page_properties_format
                )
            })?;
    let confluence_url_mode = ConfluenceUrlFrontmatterMode::from_config_value(
        &config.export.confluence_url_in_frontmatter,
    )
    .with_context(|| {
        format!(
            "unsupported export.confluence_url_in_frontmatter '{}'",
            config.export.confluence_url_in_frontmatter
        )
    })?;
    let markdown = page_to_markdown_with_options(
        page,
        PageMarkdownOptions {
            include_document_title: config.export.include_document_title,
            page_properties_format,
            confluence_url_mode,
            include_page_metadata: config.export.page_metadata_in_frontmatter,
            conversion: MarkdownConversionOptions::default(),
        },
    );
    let path = render_page_path(&config.export.output_path, &config.export.page_path, page);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&path, markdown).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn render_page_path(output_path: &Path, template: &str, page: &Page) -> PathBuf {
    let ancestor_titles = page
        .ancestors
        .iter()
        .map(|title| sanitize_path_segment(title))
        .collect::<Vec<_>>()
        .join("/");
    let relative = template
        .replace("{space_key}", &sanitize_path_segment(&page.space_key))
        .replace("{page_id}", &sanitize_path_segment(&page.id))
        .replace("{page_title}", &sanitize_path_segment(&page.title))
        .replace("{ancestor_titles}", &ancestor_titles);
    output_path.join(relative)
}

fn sanitize_path_segment(value: &str) -> String {
    let mut sanitized = value
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0' | '[' | ']' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string();
    if sanitized.is_empty() {
        sanitized = "_".to_string();
    }
    sanitized.truncate(240);
    sanitized
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::confluence::{Page, PageMetadata};

    use super::render_page_path;

    #[test]
    fn renders_basic_page_path() {
        let page = Page {
            id: "123".to_string(),
            title: "A/B: Page".to_string(),
            space_key: "DOC".to_string(),
            page_type: "page".to_string(),
            html: String::new(),
            body_storage: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: vec!["Root".to_string()],
        };

        let path = render_page_path(
            Path::new("out"),
            "{space_key}/{ancestor_titles}/{page_title}.md",
            &page,
        );

        assert_eq!(path, Path::new("out/DOC/Root/A_B_ Page.md"));
    }
}
