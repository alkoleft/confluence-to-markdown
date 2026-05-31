use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::config::AppConfig;
use crate::confluence::{ConfluenceClient, Page};
use crate::export_state::utilities::{
    FilenameSanitizationOptions, parse_encode_setting, sanitize_filename_with_encode_map,
};
use crate::markdown::{
    ConfluenceUrlFrontmatterMode, MarkdownConversionOptions, PageLinkOptions, PageMarkdownOptions,
    PagePropertiesFormat, PagePropertiesReportFormat, PagePropertiesReportOptions,
    page_to_markdown_with_options,
};
use crate::output::save_file;

const EXPORT_PATH_SEGMENT_ENCODING: &str =
    r#""<":"_",">":"_",":":"_","\"":"_","/":"_","\\":"_","|":"_","?":"_","*":"_","[":"_","]":"_""#;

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
    let path_renderer = ExportPathRenderer::new(
        &config.export.page_path,
        filename_length_limit(config.export.filename_length),
    );

    for page in pages {
        match export_page_with_path_renderer(config, &page, &path_renderer) {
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

#[cfg(test)]
fn export_page(config: &AppConfig, page: &Page) -> Result<()> {
    let path_renderer = ExportPathRenderer::new(
        &config.export.page_path,
        filename_length_limit(config.export.filename_length),
    );
    export_page_with_path_renderer(config, page, &path_renderer)
}

fn export_page_with_path_renderer(
    config: &AppConfig,
    page: &Page,
    path_renderer: &ExportPathRenderer<'_>,
) -> Result<()> {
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
    let page_properties_report_format =
        PagePropertiesReportFormat::from_config_value(&config.export.page_properties_report_format)
            .with_context(|| {
                format!(
                    "unsupported export.page_properties_report_format '{}'",
                    config.export.page_properties_report_format
                )
            })?;
    let relative_path = path_renderer.render(page);
    let markdown = page_to_markdown_with_options(
        page,
        PageMarkdownOptions {
            include_document_title: config.export.include_document_title,
            page_properties_format,
            page_properties_report: PagePropertiesReportOptions {
                format: page_properties_report_format,
                source_path: relative_path.to_str(),
                rendered_html: Some(&page.body_export),
            },
            confluence_url_mode,
            include_page_metadata: config.export.page_metadata_in_frontmatter,
            conversion: MarkdownConversionOptions {
                image_captions: config.export.image_captions,
                ..MarkdownConversionOptions::default()
            },
            page_links: PageLinkOptions::disabled(),
        },
    );
    let path = config.export.output_path.join(relative_path);
    save_file(&path, &markdown)?;
    Ok(())
}

struct ExportPathRenderer<'a> {
    template: &'a str,
    filename_length: usize,
    segment_encoding: BTreeMap<String, String>,
}

impl<'a> ExportPathRenderer<'a> {
    fn new(template: &'a str, filename_length: usize) -> Self {
        Self {
            template,
            filename_length,
            segment_encoding: parse_encode_setting(EXPORT_PATH_SEGMENT_ENCODING),
        }
    }

    fn render(&self, page: &Page) -> PathBuf {
        render_page_relative_path(
            self.template,
            page,
            self.filename_length,
            &self.segment_encoding,
        )
    }
}

#[cfg(test)]
fn render_page_path(
    output_path: &std::path::Path,
    template: &str,
    page: &Page,
    filename_length: usize,
) -> PathBuf {
    let encoding = parse_encode_setting(EXPORT_PATH_SEGMENT_ENCODING);
    output_path.join(render_page_relative_path(
        template,
        page,
        filename_length,
        &encoding,
    ))
}

fn render_page_relative_path(
    template: &str,
    page: &Page,
    filename_length: usize,
    segment_encoding: &BTreeMap<String, String>,
) -> PathBuf {
    let ancestor_titles = page
        .ancestors
        .iter()
        .map(|title| sanitize_path_segment(title, filename_length, segment_encoding))
        .collect::<Vec<_>>()
        .join("/");
    let relative = template
        .replace(
            "{space_key}",
            &sanitize_path_segment(&page.space_key, filename_length, segment_encoding),
        )
        .replace(
            "{page_id}",
            &sanitize_path_segment(&page.id, filename_length, segment_encoding),
        )
        .replace(
            "{page_title}",
            &sanitize_path_segment(&page.title, filename_length, segment_encoding),
        )
        .replace("{ancestor_titles}", &ancestor_titles);
    PathBuf::from(relative)
}

fn sanitize_path_segment(
    value: &str,
    filename_length: usize,
    segment_encoding: &BTreeMap<String, String>,
) -> String {
    let mut sanitized = sanitize_filename_with_encode_map(
        value,
        FilenameSanitizationOptions {
            encoding: EXPORT_PATH_SEGMENT_ENCODING,
            length: filename_length,
            ..FilenameSanitizationOptions::default()
        },
        segment_encoding,
    );
    if sanitized.is_empty() {
        sanitized = "_".to_string();
    }
    sanitized
}

fn filename_length_limit(length: u64) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::config::AppConfig;
    use crate::confluence::{Page, PageMetadata};

    use super::{export_page, render_page_path};

    #[test]
    fn renders_basic_page_path() {
        let page = Page {
            id: "123".to_string(),
            title: "A/B: Page".to_string(),
            space_key: "DOC".to_string(),
            page_type: "page".to_string(),
            html: String::new(),
            body_storage: String::new(),
            body_export: String::new(),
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
            255,
        );

        assert_eq!(path, Path::new("out/DOC/Root/A_B_ Page.md"));
    }

    #[test]
    fn export_page_applies_configured_filename_length_to_output_path() {
        let output_path = temp_export_dir("ctm-filename-length");
        let mut config = AppConfig::default();
        config.export.output_path = output_path.clone();
        config.export.page_path = "{space_key}/{page_title}.md".to_string();
        config.export.filename_length = 4;
        config.export.include_document_title = false;

        let page = Page {
            id: "42".to_string(),
            title: "Very Long Page Title".to_string(),
            space_key: "DOCS".to_string(),
            page_type: "page".to_string(),
            html: "body".to_string(),
            body_storage: String::new(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
        };

        export_page(&config, &page).expect("export page");

        let expected_path = output_path.join("DOCS/Very.md");
        let markdown = fs::read_to_string(&expected_path).expect("read exported markdown");
        let _ = fs::remove_dir_all(&output_path);
        assert!(markdown.contains("body"), "{markdown}");
    }

    #[test]
    fn export_page_passes_page_properties_report_config_and_relative_path() {
        let output_path = temp_export_dir("ctm-page-properties-report");
        let mut config = AppConfig::default();
        config.export.output_path = output_path.clone();
        config.export.page_path = "{space_key}/{page_title}/{page_title}.md".to_string();
        config.export.page_properties_report_format = "dataview".to_string();
        config.export.include_document_title = false;

        let page = Page {
            id: "42".to_string(),
            title: "Test Page".to_string(),
            space_key: "Test Space".to_string(),
            page_type: "page".to_string(),
            html: r#"
                <table class="aui metadata-summary-macro null"
                    data-cql='label = "tool-validation" and parent = "42"'
                    data-current-content-id="42"
                    data-headings="Tool Version"
                    data-sort-by="Title"
                    data-reverse-sort="false">
                </table>
            "#
            .to_string(),
            body_storage: String::new(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
        };

        export_page(&config, &page).expect("export page");

        let path = output_path.join("Test Space/Test Page/Test Page.md");
        let markdown = fs::read_to_string(&path).expect("read exported markdown");
        let _ = fs::remove_dir_all(&output_path);
        assert!(markdown.contains("```dataview"), "{markdown}");
        assert!(
            markdown.contains(r#"FROM "Test Space/Test Page""#),
            "{markdown}"
        );
        assert!(markdown.contains("#tool-validation"), "{markdown}");
    }

    #[test]
    fn export_page_passes_image_caption_config_to_markdown() {
        let output_path = temp_export_dir("ctm-image-captions");
        let mut config = AppConfig::default();
        config.export.output_path = output_path.clone();
        config.export.page_path = "{space_key}/{page_title}.md".to_string();
        config.export.include_document_title = false;
        config.export.image_captions = true;

        let page = Page {
            id: "42".to_string(),
            title: "Test Page".to_string(),
            space_key: "DOCS".to_string(),
            page_type: "page".to_string(),
            html: r#"<img data-media-id="abc-guid-111" src="/download/testbild.jpeg" alt="">"#
                .to_string(),
            body_storage: r#"<ac:image><ri:attachment ri:filename="testbild.jpeg"/><ac:caption><ac:plain-text-body><![CDATA[My Caption]]></ac:plain-text-body></ac:caption></ac:image>"#
                .to_string(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://example.test".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
        };

        export_page(&config, &page).expect("export page");

        let path = output_path.join("DOCS/Test Page.md");
        let markdown = fs::read_to_string(&path).expect("read exported markdown");
        let _ = fs::remove_dir_all(&output_path);
        assert!(markdown.contains("![]("), "{markdown}");
        assert!(markdown.contains("*My Caption*"), "{markdown}");
    }

    fn temp_export_dir(prefix: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock after epoch")
                .as_nanos()
        ))
    }
}
