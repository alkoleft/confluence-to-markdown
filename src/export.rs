use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

use crate::config::AppConfig;
use crate::confluence::{CommentLocation, ConfluenceClient, Page, PageAttachment, PageComment};
use crate::export_state::attachments::{
    AttachmentPathParts, AttachmentReference, AttachmentsExportMode, attachments_for_export,
    render_attachment_relative_path,
};
use crate::export_state::lockfile::{
    AttachmentEntry, CompanionArtifactEntry, LockfileManager, PageEntry, PageLockKey,
    PageLockRecord, output_file_exists, remove_stale_output_file, resolve_safe_output_path,
};
use crate::export_state::utilities::{
    FilenameSanitizationOptions, export_path_string, parse_encode_setting,
    sanitize_filename_with_encode_map,
};
use crate::logging::Logger;
use crate::markdown::{
    AttachmentHrefStyle, AttachmentLinkOptions, AttachmentLinkTarget, ConfluenceUrlFrontmatterMode,
    DrawioDiagramOptions, DrawioDiagramTarget, MarkdownConversionOptions, PageLinkOptions,
    PageMarkdownOptions, PagePropertiesFormat, PagePropertiesReportFormat,
    PagePropertiesReportOptions, format_drawio_markdown,
    render_page_markdown_with_options_and_marker_capture, storage_body_to_markdown,
};
use crate::output::save_file;

const EXPORT_PATH_SEGMENT_ENCODING: &str =
    r#""<":"_",">":"_",":":"_","\"":"_","/":"_","\\":"_","|":"_","?":"_","*":"_","[":"_","]":"_""#;
const CQL_EXISTENCE_CHECK_BATCH_SIZE: usize = 25;
const DRAWIO_LOG_TARGET: &str = "confluence_to_markdown::export::drawio";
const COMMENTS_ARTIFACT_KEY: &str = "comments";
const LINK_RENDERING_ARTIFACT_KEY: &str = "rendered-links";
const LINK_RENDERING_KIND: &str = "links:rendered-targets";
const DRAWIO_RENDERING_ARTIFACT_KEY: &str = "drawio-rendering";
const DRAWIO_RENDERING_KIND: &str = "drawio:file-links";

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
    let mut logger = None;
    export_inner(client, config, scope, &mut logger).await
}

/// Export all pages in the requested scope and write detailed records to the supplied logger.
///
/// # Errors
///
/// Returns an error when page discovery fails. Per-page filesystem failures are counted in the
/// returned stats and reported to stderr so other pages can continue exporting.
pub async fn export_with_logger(
    client: &ConfluenceClient,
    config: &AppConfig,
    scope: ExportScope,
    logger: &mut Logger,
) -> Result<ExportStats> {
    export_inner(client, config, scope, &mut Some(logger)).await
}

async fn export_inner(
    client: &ConfluenceClient,
    config: &AppConfig,
    scope: ExportScope,
    logger: &mut Option<&mut Logger>,
) -> Result<ExportStats> {
    let mut stats = ExportStats::default();
    let pages = resolve_pages(client, scope).await?;
    let path_renderer = ExportPathRenderer::new(
        &config.export.page_path,
        filename_length_limit(config.export.filename_length),
    );
    let mut lockfile =
        LockfileManager::init(&config.export.output_path, &config.export.lockfile_name);

    for page in pages {
        match export_page_with_path_renderer(
            client,
            config,
            &page,
            &path_renderer,
            &mut lockfile,
            logger,
        )
        .await
        {
            Ok(true) => stats.exported += 1,
            Ok(false) => {}
            Err(error) => {
                stats.failed += 1;
                eprintln!("failed to export '{}': {error:#}", page.title);
            }
        }
    }

    lockfile.save()?;
    if config.export.cleanup_stale {
        let deleted_pages = deleted_pages_for_cleanup(client, config, &lockfile).await;
        if let Err(error) = lockfile.remove_pages(&deleted_pages) {
            stats.failed += 1;
            eprintln!("failed to cleanup stale pages: {error:#}");
        }
    }

    Ok(stats)
}

async fn deleted_pages_for_cleanup(
    client: &ConfluenceClient,
    config: &AppConfig,
    lockfile: &LockfileManager,
) -> BTreeSet<PageLockKey> {
    let unseen_pages = lockfile.unseen_pages().into_iter().collect::<Vec<_>>();
    if unseen_pages.is_empty() {
        return BTreeSet::new();
    }

    let batch_size = cleanup_batch_size(config);
    let mut pages_by_base_url = BTreeMap::<String, Vec<PageLockKey>>::new();
    for page in unseen_pages {
        pages_by_base_url
            .entry(page.base_url.clone())
            .or_default()
            .push(page);
    }

    let mut deleted_pages = BTreeSet::new();
    for (base_url, pages) in pages_by_base_url {
        for batch in pages.chunks(batch_size) {
            let batch_ids = batch
                .iter()
                .map(|page| page.page_id.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            match client.existing_page_ids(&base_url, &batch_ids).await {
                Ok(existing_ids) => {
                    deleted_pages.extend(
                        batch
                            .iter()
                            .filter(|page| !existing_ids.contains(&page.page_id))
                            .cloned(),
                    );
                }
                Err(error) => {
                    eprintln!(
                        "failed to check stale pages for '{base_url}'; keeping {} lockfile entrie(s): {error:#}",
                        batch.len()
                    );
                }
            }
        }
    }
    deleted_pages
}

fn cleanup_batch_size(config: &AppConfig) -> usize {
    let configured = usize::try_from(config.export.existence_check_batch_size)
        .unwrap_or(usize::MAX)
        .max(1);
    if config.connection_config.use_v2_api {
        configured
    } else {
        configured.min(CQL_EXISTENCE_CHECK_BATCH_SIZE)
    }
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
    export_page_without_attachments(config, page, &path_renderer)
}

async fn export_page_with_path_renderer(
    client: &ConfluenceClient,
    config: &AppConfig,
    page: &Page,
    path_renderer: &ExportPathRenderer<'_>,
    lockfile: &mut LockfileManager,
    logger: &mut Option<&mut Logger>,
) -> Result<bool> {
    let rendered = render_page_export(config, page, path_renderer, logger)?;
    let lock_record = page_lock_record(page, &rendered.relative_path);
    let previous_page = lockfile.get_page_entry_for(&lock_record.key());
    let plan = build_refresh_plan(
        client,
        config,
        page,
        &rendered,
        &lock_record,
        previous_page.as_ref(),
        logger,
    )
    .await?;

    let changed = execute_refresh_plan(client, config, page, &plan).await?;
    lockfile.stage_page_with_artifacts(
        &lock_record,
        plan.attachment_entries(),
        plan.companion_artifacts(),
    );
    if changed { Ok(true) } else { Ok(false) }
}

struct ExportRefreshPlan<'a> {
    markdown: MarkdownRefreshPlan,
    attachments: Vec<AttachmentRefreshPlan<'a>>,
    comments: CommentSidecarRefreshPlan,
    link_rendering: Option<CompanionArtifactEntry>,
    drawio_rendering: Option<CompanionArtifactEntry>,
}

struct MarkdownRefreshPlan {
    relative_path: PathBuf,
    body: String,
    write: bool,
}

struct AttachmentRefreshPlan<'a> {
    rendered: &'a RenderedAttachment<'a>,
    download: bool,
    previous_path: Option<String>,
}

enum CommentSidecarRefreshPlan {
    Unavailable {
        previous: Option<CompanionArtifactEntry>,
    },
    Absent {
        previous: Option<CompanionArtifactEntry>,
        cleanup: bool,
    },
    Present {
        relative_path: PathBuf,
        body: String,
        entry: CompanionArtifactEntry,
        write: bool,
        previous_path: Option<String>,
        cleanup: bool,
    },
}

impl ExportRefreshPlan<'_> {
    fn changed(&self) -> bool {
        self.markdown.write
            || self
                .attachments
                .iter()
                .any(|attachment| attachment.download || attachment.previous_path.is_some())
            || self.comments.changed()
    }

    fn attachment_entries(&self) -> BTreeMap<String, AttachmentEntry> {
        self.attachments
            .iter()
            .map(|attachment| {
                (
                    attachment.rendered.attachment.id.clone(),
                    attachment_entry(attachment.rendered),
                )
            })
            .collect()
    }

    fn companion_artifacts(&self) -> BTreeMap<String, CompanionArtifactEntry> {
        let mut artifacts = BTreeMap::new();
        if let Some(entry) = self.link_rendering.clone() {
            artifacts.insert(LINK_RENDERING_ARTIFACT_KEY.to_string(), entry);
        }
        if let Some(entry) = self.drawio_rendering.clone() {
            artifacts.insert(DRAWIO_RENDERING_ARTIFACT_KEY.to_string(), entry);
        }
        let comments = match &self.comments {
            CommentSidecarRefreshPlan::Unavailable { previous } => previous
                .clone()
                .map(|entry| BTreeMap::from([(COMMENTS_ARTIFACT_KEY.to_string(), entry)]))
                .unwrap_or_default(),
            CommentSidecarRefreshPlan::Absent { previous, cleanup } => {
                if *cleanup {
                    BTreeMap::new()
                } else {
                    previous
                        .clone()
                        .map(|entry| BTreeMap::from([(COMMENTS_ARTIFACT_KEY.to_string(), entry)]))
                        .unwrap_or_default()
                }
            }
            CommentSidecarRefreshPlan::Present { entry, .. } => {
                BTreeMap::from([(COMMENTS_ARTIFACT_KEY.to_string(), entry.clone())])
            }
        };
        artifacts.extend(comments);
        artifacts
    }
}

impl CommentSidecarRefreshPlan {
    const fn changed(&self) -> bool {
        match self {
            Self::Unavailable { .. } => false,
            Self::Absent { previous, cleanup } => previous.is_some() && *cleanup,
            Self::Present {
                write,
                previous_path,
                cleanup,
                ..
            } => *write || (previous_path.is_some() && *cleanup),
        }
    }
}

async fn build_refresh_plan<'a>(
    client: &ConfluenceClient,
    config: &AppConfig,
    page: &Page,
    rendered: &'a RenderedPageExport<'a>,
    lock_record: &PageLockRecord,
    previous_page: Option<&PageEntry>,
    logger: &mut Option<&mut Logger>,
) -> Result<ExportRefreshPlan<'a>> {
    let attachments = rendered
        .attachments
        .iter()
        .map(|attachment| attachment_refresh_plan(config, attachment, previous_page))
        .collect::<Result<Vec<_>>>()?;
    let markdown_body = render_drawio_links(&rendered.markdown, &rendered.drawio_diagrams, logger);
    let rendered_link_targets_changed = attachments
        .iter()
        .any(|attachment| attachment.previous_path.is_some());
    let rendered_links_changed = companion_artifact_changed(
        previous_page,
        LINK_RENDERING_ARTIFACT_KEY,
        rendered.link_rendering.as_ref(),
    );
    let drawio_rendering =
        drawio_rendering_entry(&rendered.relative_path, &rendered.drawio_diagrams);
    let legacy_drawio_rendering = drawio_rendering_needs_migration(
        config,
        &rendered.relative_path,
        &rendered.drawio_diagrams,
        drawio_rendering.as_ref(),
        previous_page,
    )?;
    let markdown = MarkdownRefreshPlan {
        relative_path: rendered.relative_path.clone(),
        write: should_write_markdown(
            config,
            lock_record,
            previous_page,
            rendered_link_targets_changed,
            rendered_links_changed,
            legacy_drawio_rendering,
        )?,
        body: markdown_body,
    };
    let comments =
        comment_sidecar_refresh_plan(client, config, page, rendered, previous_page).await?;

    Ok(ExportRefreshPlan {
        markdown,
        attachments,
        comments,
        link_rendering: rendered.link_rendering.clone(),
        drawio_rendering,
    })
}

fn should_write_markdown(
    config: &AppConfig,
    lock_record: &PageLockRecord,
    previous_page: Option<&PageEntry>,
    rendered_link_targets_changed: bool,
    rendered_links_changed: bool,
    legacy_drawio_rendering: bool,
) -> Result<bool> {
    let output_path = &config.export.output_path;
    if !config.export.skip_unchanged {
        return Ok(true);
    }
    let Some(previous) = previous_page else {
        return Ok(true);
    };
    let Some(version) = lock_record.version else {
        return Ok(true);
    };
    let previous_exists = output_file_exists(output_path, &previous.export_path)?;
    let same_markdown_path =
        output_paths_equal(output_path, &previous.export_path, &lock_record.export_path)?;
    if previous.version != version || !same_markdown_path || !previous_exists {
        return Ok(true);
    }

    Ok(rendered_link_targets_changed || rendered_links_changed || legacy_drawio_rendering)
}

fn drawio_rendering_needs_migration(
    config: &AppConfig,
    relative_path: &Path,
    diagrams: &[RenderedDrawioDiagram],
    current_entry: Option<&CompanionArtifactEntry>,
    previous_page: Option<&PageEntry>,
) -> Result<bool> {
    if diagrams.is_empty() || !config.export.skip_unchanged {
        return Ok(false);
    }
    if let (Some(current), Some(previous)) = (
        current_entry,
        previous_page.and_then(|page| page.companion_artifacts.get(DRAWIO_RENDERING_ARTIFACT_KEY)),
    ) {
        if previous == current {
            return Ok(false);
        }
    }
    let current_path = resolve_safe_output_path(&config.export.output_path, relative_path)?;
    match std::fs::read_to_string(&current_path) {
        Ok(existing) => Ok(existing.contains("```mermaid")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Ok(true),
    }
}

fn attachment_refresh_plan<'a>(
    config: &AppConfig,
    rendered: &'a RenderedAttachment<'a>,
    previous_page: Option<&PageEntry>,
) -> Result<AttachmentRefreshPlan<'a>> {
    let output_path = &config.export.output_path;
    resolve_safe_output_path(output_path, &rendered.relative_path)?;
    if !config.export.skip_unchanged {
        let previous_path = previous_attachment_path(output_path, rendered, previous_page)?;
        if let Some(previous_path) = &previous_path {
            output_file_exists(output_path, previous_path)?;
        }
        return Ok(AttachmentRefreshPlan {
            rendered,
            download: true,
            previous_path,
        });
    }

    let previous = previous_page.and_then(|page| page.attachments.get(&rendered.attachment.id));
    let Some(previous) = previous else {
        return Ok(AttachmentRefreshPlan {
            rendered,
            download: true,
            previous_path: None,
        });
    };
    let previous_file_exists = output_file_exists(output_path, &previous.path)?;
    let current_file_exists = output_file_exists(output_path, &rendered.relative_path)?;
    let previous_path =
        previous_output_path_if_moved(output_path, &previous.path, &rendered.relative_path)?;
    let download = rendered.attachment.version.is_none()
        || previous.version_known != Some(true)
        || previous.version != rendered.attachment.version.unwrap_or_default()
        || previous.file_id.as_deref() != Some(rendered.attachment.file_id.as_str())
        || previous.title.as_deref() != Some(rendered.attachment.title.as_str())
        || previous_path.is_some()
        || !previous_file_exists
        || !current_file_exists;

    Ok(AttachmentRefreshPlan {
        rendered,
        download,
        previous_path,
    })
}

fn previous_attachment_path(
    output_path: &Path,
    rendered: &RenderedAttachment<'_>,
    previous_page: Option<&PageEntry>,
) -> Result<Option<String>> {
    let previous_path = previous_page
        .and_then(|page| page.attachments.get(&rendered.attachment.id))
        .map(|entry| entry.path.clone());
    previous_path.map_or(Ok(None), |previous_path| {
        previous_output_path_if_moved(output_path, &previous_path, &rendered.relative_path)
    })
}

async fn comment_sidecar_refresh_plan(
    client: &ConfluenceClient,
    config: &AppConfig,
    page: &Page,
    rendered: &RenderedPageExport<'_>,
    previous_page: Option<&PageEntry>,
) -> Result<CommentSidecarRefreshPlan> {
    let previous = previous_page
        .and_then(|entry| entry.companion_artifacts.get(COMMENTS_ARTIFACT_KEY))
        .cloned();
    if let Some(previous) = &previous {
        output_file_exists(&config.export.output_path, &previous.path)?;
    }
    if rendered.comments_mode == CommentsExportMode::None {
        return Ok(CommentSidecarRefreshPlan::Absent {
            previous,
            cleanup: config.export.cleanup_stale,
        });
    }

    let body = match comments_sidecar_body(client, page, rendered).await {
        Ok(body) => body,
        Err(error) => {
            eprintln!("failed to export comments for '{}': {error:#}", page.title);
            return Ok(CommentSidecarRefreshPlan::Unavailable { previous });
        }
    };
    let Some(body) = body else {
        return Ok(CommentSidecarRefreshPlan::Absent {
            previous,
            cleanup: config.export.cleanup_stale,
        });
    };

    let relative_path = comments_sidecar_path(&rendered.relative_path);
    resolve_safe_output_path(&config.export.output_path, &relative_path)?;
    let fingerprint = content_fingerprint(&body);
    let kind = rendered.comments_mode.lockfile_kind().to_string();
    let path = export_path_string(&relative_path);
    let entry = CompanionArtifactEntry::new(kind, path.clone(), fingerprint);
    let previous_path = previous
        .as_ref()
        .map(|previous| {
            previous_output_path_if_moved(
                &config.export.output_path,
                &previous.path,
                &relative_path,
            )
        })
        .transpose()?
        .flatten();
    let current_file_exists = output_file_exists(&config.export.output_path, &relative_path)?;
    let write = if config.export.skip_unchanged {
        previous.as_ref().is_none_or(|previous| {
            previous.kind != entry.kind
                || previous.fingerprint != entry.fingerprint
                || previous_path.is_some()
        }) || !current_file_exists
    } else {
        true
    };

    Ok(CommentSidecarRefreshPlan::Present {
        relative_path,
        body,
        entry,
        write,
        previous_path,
        cleanup: config.export.cleanup_stale,
    })
}

async fn execute_refresh_plan(
    client: &ConfluenceClient,
    config: &AppConfig,
    page: &Page,
    plan: &ExportRefreshPlan<'_>,
) -> Result<bool> {
    for attachment in &plan.attachments {
        if attachment.download {
            let path = resolve_safe_output_path(
                &config.export.output_path,
                &attachment.rendered.relative_path,
            )?;
            write_attachment_file(client, page, attachment.rendered, &path).await?;
        }
        if let (true, Some(previous_path)) = (
            attachment.download && config.export.cleanup_stale,
            &attachment.previous_path,
        ) {
            remove_stale_output_file(&config.export.output_path, previous_path)?;
        }
    }

    if plan.markdown.write {
        let path =
            resolve_safe_output_path(&config.export.output_path, &plan.markdown.relative_path)?;
        save_file(path, &plan.markdown.body)?;
    }

    execute_comment_sidecar_plan(config, &plan.comments)?;

    Ok(plan.changed())
}

fn execute_comment_sidecar_plan(
    config: &AppConfig,
    plan: &CommentSidecarRefreshPlan,
) -> Result<()> {
    match plan {
        CommentSidecarRefreshPlan::Unavailable { .. } => Ok(()),
        CommentSidecarRefreshPlan::Absent { previous, cleanup } => {
            if let (true, Some(previous)) = (*cleanup, previous) {
                remove_stale_output_file(&config.export.output_path, &previous.path)?;
            }
            Ok(())
        }
        CommentSidecarRefreshPlan::Present {
            relative_path,
            body,
            write,
            previous_path,
            cleanup,
            ..
        } => {
            if *write {
                let path = resolve_safe_output_path(&config.export.output_path, relative_path)?;
                save_file(path, body)?;
            }
            if let (true, Some(previous_path)) = (*write && *cleanup, previous_path) {
                remove_stale_output_file(&config.export.output_path, previous_path)?;
            }
            Ok(())
        }
    }
}

async fn comments_sidecar_body(
    client: &ConfluenceClient,
    page: &Page,
    rendered: &RenderedPageExport<'_>,
) -> Result<Option<String>> {
    let mode = rendered.comments_mode;
    if mode == CommentsExportMode::None {
        return Ok(None);
    }

    let inline_comments = if mode.includes_inline() {
        comments_with_replies(
            client,
            &page.base_url,
            client
                .page_comments(&page.base_url, &page.id, CommentLocation::Inline)
                .await?,
        )
        .await?
    } else {
        Vec::new()
    };
    let page_comments = if mode.includes_footer() {
        comments_with_replies(
            client,
            &page.base_url,
            client
                .page_comments(&page.base_url, &page.id, CommentLocation::Footer)
                .await?,
        )
        .await?
    } else {
        Vec::new()
    };
    Ok(comments_sidecar_markdown(
        page,
        &rendered.inline_comment_markers,
        &inline_comments,
        &page_comments,
    ))
}

async fn comments_with_replies(
    client: &ConfluenceClient,
    base_url: &str,
    comments: Vec<PageComment>,
) -> Result<Vec<PageComment>> {
    let mut resolved = Vec::with_capacity(comments.len());
    for mut comment in comments {
        comment.replies = client.comment_replies(base_url, &comment.id).await?;
        resolved.push(comment);
    }
    Ok(resolved)
}

async fn write_attachment_file(
    client: &ConfluenceClient,
    page: &Page,
    attachment: &RenderedAttachment<'_>,
    path: &Path,
) -> Result<()> {
    let tmp_path = temporary_output_path(path);
    let mut file = create_output_file(&tmp_path).await?;
    if let Err(error) = client
        .download_attachment_to_writer(page, attachment.attachment, &mut file)
        .await
    {
        drop(file);
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(error).with_context(|| {
            format!(
                "failed to fetch attachment '{}' for page '{}'",
                attachment.attachment.title, page.title
            )
        });
    }
    drop(file);
    tokio::fs::rename(&tmp_path, path)
        .await
        .with_context(|| format!("failed to write {}", path.display()))
}

async fn create_output_file(path: &Path) -> Result<tokio::fs::File> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    tokio::fs::File::create(path)
        .await
        .with_context(|| format!("failed to write {}", path.display()))
}

fn page_lock_record(page: &Page, relative_path: &Path) -> PageLockRecord {
    PageLockRecord::new(
        page.id.as_str(),
        page.title.as_str(),
        page.version,
        relative_path,
        page.base_url.as_str(),
        page.space_key.as_str(),
    )
}

fn attachment_entry(attachment: &RenderedAttachment<'_>) -> AttachmentEntry {
    AttachmentEntry::current(
        attachment.attachment.version,
        attachment.export_path.clone(),
        attachment.attachment.file_id.clone(),
        attachment.attachment.title.clone(),
    )
}

fn output_paths_equal(
    output_path: &Path,
    left: impl AsRef<Path>,
    right: impl AsRef<Path>,
) -> Result<bool> {
    Ok(resolve_safe_output_path(output_path, left)?
        == resolve_safe_output_path(output_path, right)?)
}

fn previous_output_path_if_moved(
    output_path: &Path,
    previous_path: &str,
    current_path: impl AsRef<Path>,
) -> Result<Option<String>> {
    if output_paths_equal(output_path, previous_path, current_path)? {
        Ok(None)
    } else {
        Ok(Some(previous_path.to_string()))
    }
}

fn companion_artifact_changed(
    previous_page: Option<&PageEntry>,
    key: &str,
    current: Option<&CompanionArtifactEntry>,
) -> bool {
    let Some(current) = current else {
        return false;
    };
    previous_page
        .and_then(|page| page.companion_artifacts.get(key))
        .is_none_or(|previous| previous != current)
}

fn link_rendering_entry(
    relative_path: &Path,
    targets: &[AttachmentLinkTarget<'_>],
    diagrams: &[RenderedDrawioDiagram],
    href_style: AttachmentHrefStyle,
) -> Option<CompanionArtifactEntry> {
    (!(targets.is_empty() && diagrams.is_empty())).then(|| {
        let mut state = String::new();
        for target in targets {
            state.push_str(target.attachment_id);
            state.push('\n');
            state.push_str(target.file_id);
            state.push('\n');
            state.push_str(target.title);
            state.push('\n');
            state.push_str(&drawio_attachment_href(
                target.export_path,
                href_style,
                relative_path,
            ));
            state.push('\n');
        }
        for diagram in diagrams {
            state.push_str(&diagram.diagram_name);
            state.push('\n');
            state.push_str(&diagram.source_href);
            state.push('\n');
            state.push_str(diagram.preview_href.as_deref().unwrap_or(""));
            state.push('\n');
        }
        CompanionArtifactEntry::new(
            LINK_RENDERING_KIND,
            export_path_string(relative_path),
            content_fingerprint(&state),
        )
    })
}

fn rendered_attachment_link_targets<'a>(
    markdown: &str,
    relative_path: &Path,
    targets: &'a [AttachmentLinkTarget<'a>],
    href_style: AttachmentHrefStyle,
) -> Vec<AttachmentLinkTarget<'a>> {
    targets
        .iter()
        .copied()
        .filter(|target| {
            let href = rendered_attachment_target(target.export_path, href_style, relative_path);
            match href_style {
                AttachmentHrefStyle::Relative | AttachmentHrefStyle::Absolute => {
                    markdown.contains(&format!("]({href})"))
                }
                AttachmentHrefStyle::Wiki => {
                    markdown.contains(&format!("[[{href}|"))
                        || markdown.contains(&format!("![[{href}]]"))
                }
            }
        })
        .collect()
}

fn rendered_attachment_target(
    export_path: &str,
    href_style: AttachmentHrefStyle,
    source_path: &Path,
) -> String {
    match href_style {
        AttachmentHrefStyle::Relative | AttachmentHrefStyle::Absolute => {
            drawio_attachment_href(export_path, href_style, source_path)
        }
        AttachmentHrefStyle::Wiki => Path::new(export_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(export_path)
            .to_string(),
    }
}

fn drawio_rendering_entry(
    relative_path: &Path,
    diagrams: &[RenderedDrawioDiagram],
) -> Option<CompanionArtifactEntry> {
    (!diagrams.is_empty()).then(|| {
        let mut state = String::new();
        for diagram in diagrams {
            state.push_str(&diagram.diagram_name);
            state.push('\n');
            state.push_str(&diagram.source_href);
            state.push('\n');
            state.push_str(diagram.preview_href.as_deref().unwrap_or(""));
            state.push('\n');
        }
        CompanionArtifactEntry::new(
            DRAWIO_RENDERING_KIND,
            export_path_string(relative_path),
            content_fingerprint(&state),
        )
    })
}

fn render_drawio_links(
    markdown: &str,
    diagrams: &[RenderedDrawioDiagram],
    logger: &mut Option<&mut Logger>,
) -> String {
    let mut output = markdown.to_string();
    for diagram in diagrams {
        log_drawio_debug(
            logger,
            format!(
                "rendering draw.io diagram '{}' as exported file links with source href '{}'",
                diagram.diagram_name, diagram.source_href
            ),
        );
        let rendered =
            format_drawio_markdown(&diagram.source_href, diagram.preview_href.as_deref());
        log_drawio_debug(
            logger,
            format!(
                "rendered draw.io diagram '{}' as source-link",
                diagram.diagram_name
            ),
        );
        output = output.replace(&diagram.placeholder, &rendered);
    }
    output
}

fn content_fingerprint(content: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in content.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn temporary_output_path(path: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("attachment");
    path.with_file_name(format!(".{file_name}.{}-{nanos}.tmp", std::process::id()))
}

#[cfg(test)]
fn export_page_without_attachments(
    config: &AppConfig,
    page: &Page,
    path_renderer: &ExportPathRenderer<'_>,
) -> Result<()> {
    let mut logger = None;
    let rendered = render_page_export(config, page, path_renderer, &mut logger)?;
    if !rendered.attachments.is_empty() {
        anyhow::bail!("test export helper cannot write attachments without a Confluence client");
    }
    save_file(
        config.export.output_path.join(rendered.relative_path),
        &rendered.markdown,
    )?;
    Ok(())
}

fn render_page_export<'a>(
    config: &AppConfig,
    page: &'a Page,
    path_renderer: &ExportPathRenderer<'_>,
    logger: &mut Option<&mut Logger>,
) -> Result<RenderedPageExport<'a>> {
    let modes = export_render_modes(config)?;
    let relative_path = path_renderer.render(page);
    let attachments = attachment_exports(config, page, modes.attachments_export, logger)?;
    let link_targets = attachment_link_targets(config, page)?;
    let attachment_href_style = if link_targets.is_empty() {
        AttachmentHrefStyle::Relative
    } else {
        AttachmentHrefStyle::from_config_value(&config.export.attachment_href).with_context(
            || {
                format!(
                    "unsupported export.attachment_href '{}'",
                    config.export.attachment_href
                )
            },
        )?
    };
    let targets = link_targets
        .iter()
        .map(|attachment| AttachmentLinkTarget {
            attachment_id: &attachment.attachment.id,
            file_id: &attachment.attachment.file_id,
            title: &attachment.attachment.title,
            export_path: &attachment.export_path,
        })
        .collect::<Vec<_>>();
    let drawio_diagrams = drawio_diagram_replacements(
        page,
        &relative_path,
        &attachments,
        attachment_href_style,
        logger,
    );
    let drawio_targets = drawio_diagrams
        .iter()
        .map(|diagram| DrawioDiagramTarget {
            diagram_name: &diagram.diagram_name,
            replacement: &diagram.placeholder,
        })
        .collect::<Vec<_>>();
    let rendered_markdown = render_page_markdown_with_options_and_marker_capture(
        page,
        PageMarkdownOptions {
            include_document_title: config.export.include_document_title,
            page_properties_format: modes.page_properties,
            page_properties_report: PagePropertiesReportOptions {
                format: modes.page_properties_report,
                source_path: relative_path.to_str(),
                rendered_html: Some(&page.body_export),
            },
            confluence_url_mode: modes.confluence_url,
            include_page_metadata: config.export.page_metadata_in_frontmatter,
            conversion: MarkdownConversionOptions {
                image_captions: config.export.image_captions,
                ..MarkdownConversionOptions::default()
            },
            drawio_diagrams: DrawioDiagramOptions {
                targets: &drawio_targets,
            },
            page_links: PageLinkOptions::disabled(),
            attachment_links: AttachmentLinkOptions {
                href_style: attachment_href_style,
                page_id: &page.id,
                source_path: relative_path.to_str(),
                targets: &targets,
            },
        },
        modes.comments.includes_inline(),
    );
    let rendered_link_targets = rendered_attachment_link_targets(
        &rendered_markdown.markdown,
        &relative_path,
        &targets,
        attachment_href_style,
    );
    let link_rendering = link_rendering_entry(
        &relative_path,
        &rendered_link_targets,
        &drawio_diagrams,
        attachment_href_style,
    );
    Ok(RenderedPageExport {
        relative_path,
        markdown: rendered_markdown.markdown,
        inline_comment_markers: rendered_markdown.inline_comment_markers,
        comments_mode: modes.comments,
        attachments,
        link_rendering,
        drawio_diagrams,
    })
}

#[derive(Clone, Copy)]
struct ExportRenderModes {
    page_properties: PagePropertiesFormat,
    page_properties_report: PagePropertiesReportFormat,
    confluence_url: ConfluenceUrlFrontmatterMode,
    attachments_export: AttachmentsExportMode,
    comments: CommentsExportMode,
}

fn export_render_modes(config: &AppConfig) -> Result<ExportRenderModes> {
    Ok(ExportRenderModes {
        page_properties: PagePropertiesFormat::from_config_value(
            &config.export.page_properties_format,
        )
        .with_context(|| {
            format!(
                "unsupported export.page_properties_format '{}'",
                config.export.page_properties_format
            )
        })?,
        page_properties_report: PagePropertiesReportFormat::from_config_value(
            &config.export.page_properties_report_format,
        )
        .with_context(|| {
            format!(
                "unsupported export.page_properties_report_format '{}'",
                config.export.page_properties_report_format
            )
        })?,
        confluence_url: ConfluenceUrlFrontmatterMode::from_config_value(
            &config.export.confluence_url_in_frontmatter,
        )
        .with_context(|| {
            format!(
                "unsupported export.confluence_url_in_frontmatter '{}'",
                config.export.confluence_url_in_frontmatter
            )
        })?,
        attachments_export: AttachmentsExportMode::from_config_value(
            &config.export.attachments_export,
        )
        .with_context(|| {
            format!(
                "unsupported export.attachments_export '{}'",
                config.export.attachments_export
            )
        })?,
        comments: CommentsExportMode::from_config_value(&config.export.comments_export)
            .with_context(|| {
                format!(
                    "unsupported export.comments_export '{}'",
                    config.export.comments_export
                )
            })?,
    })
}

struct RenderedPageExport<'a> {
    relative_path: PathBuf,
    markdown: String,
    inline_comment_markers: BTreeMap<String, String>,
    comments_mode: CommentsExportMode,
    attachments: Vec<RenderedAttachment<'a>>,
    link_rendering: Option<CompanionArtifactEntry>,
    drawio_diagrams: Vec<RenderedDrawioDiagram>,
}

struct RenderedAttachment<'a> {
    attachment: &'a PageAttachment,
    relative_path: PathBuf,
    export_path: String,
}

struct RenderedDrawioDiagram {
    diagram_name: String,
    placeholder: String,
    source_href: String,
    preview_href: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CommentsExportMode {
    None,
    Inline,
    Footer,
    All,
}

impl CommentsExportMode {
    fn from_config_value(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "inline" => Some(Self::Inline),
            "footer" => Some(Self::Footer),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    const fn includes_inline(self) -> bool {
        matches!(self, Self::Inline | Self::All)
    }

    const fn includes_footer(self) -> bool {
        matches!(self, Self::Footer | Self::All)
    }

    const fn lockfile_kind(self) -> &'static str {
        match self {
            Self::None => "comments:none",
            Self::Inline => "comments:inline",
            Self::Footer => "comments:footer",
            Self::All => "comments:all",
        }
    }
}

fn comments_sidecar_markdown(
    page: &Page,
    inline_comment_markers: &BTreeMap<String, String>,
    inline_comments: &[PageComment],
    page_comments: &[PageComment],
) -> Option<String> {
    if inline_comments.is_empty() && page_comments.is_empty() {
        return None;
    }

    let mut lines = vec![
        "---".to_string(),
        format!("confluence_page_id: '{}'", page.id.replace('\'', "''")),
        format!(
            "confluence_page_title: \"{}\"",
            escape_yaml_double(&page.title)
        ),
        format!(
            "confluence_webui_url: \"{}\"",
            escape_yaml_double(&comments_sidecar_url(page))
        ),
        "---".to_string(),
        String::new(),
    ];

    if !inline_comments.is_empty() {
        lines.push("## Inline comments".to_string());
        lines.push(String::new());
        render_inline_comments(&mut lines, inline_comment_markers, inline_comments);
    }
    if !page_comments.is_empty() {
        lines.push("## Page comments".to_string());
        lines.push(String::new());
        render_page_comments(&mut lines, page_comments);
    }

    Some(lines.join("\n"))
}

fn escape_yaml_double(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn comments_sidecar_url(page: &Page) -> String {
    page.web_url
        .clone()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| {
            format!(
                "{}/wiki/spaces/{}/pages/{}",
                page.base_url.trim_end_matches('/'),
                page.space_key,
                page.id
            )
        })
}

fn render_inline_comments(
    lines: &mut Vec<String>,
    inline_comment_markers: &BTreeMap<String, String>,
    comments: &[PageComment],
) {
    for comment in comments {
        let marked = comment
            .marker_ref
            .as_ref()
            .and_then(|reference| inline_comment_markers.get(reference))
            .map_or("", String::as_str);
        let title = short_comment_title(marked).unwrap_or_else(|| {
            let fallback = comment
                .marker_ref
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(8)
                .collect::<String>();
            format!("Comment {fallback}")
        });
        render_comment_heading(lines, &title);
        if !marked.is_empty() {
            for line in marked.lines() {
                if line.trim().is_empty() {
                    lines.push(">".to_string());
                } else {
                    lines.push(format!("> {line}"));
                }
            }
            lines.push(String::new());
        }
        render_comment_body(lines, comment);
    }
}

fn render_page_comments(lines: &mut Vec<String>, comments: &[PageComment]) {
    for comment in comments {
        let body = storage_body_to_markdown(&comment.body_html);
        let title = short_comment_title(&body).unwrap_or_else(|| {
            format!("Comment {}", comment.id.chars().take(8).collect::<String>())
        });
        render_comment_heading(lines, &title);
        render_comment_body_with_markdown(lines, comment, &body);
    }
}

fn render_comment_heading(lines: &mut Vec<String>, title: &str) {
    lines.push(format!("### {title}"));
    lines.push(String::new());
}

fn render_comment_body(lines: &mut Vec<String>, comment: &PageComment) {
    let body = storage_body_to_markdown(&comment.body_html);
    render_comment_body_with_markdown(lines, comment, &body);
}

fn render_comment_body_with_markdown(lines: &mut Vec<String>, comment: &PageComment, body: &str) {
    lines.push(format!(
        "**{}** · {}",
        comment.author,
        comment.created_date.chars().take(10).collect::<String>()
    ));
    lines.push(String::new());
    if !body.is_empty() {
        lines.push(body.to_string());
        lines.push(String::new());
    }
    for reply in &comment.replies {
        lines.push(format!(
            "**{}** · {}",
            reply.author,
            reply.created_date.chars().take(10).collect::<String>()
        ));
        lines.push(String::new());
        let reply_body = storage_body_to_markdown(&reply.body_html);
        if !reply_body.is_empty() {
            lines.push(reply_body);
            lines.push(String::new());
        }
    }
}

fn short_comment_title(markdown: &str) -> Option<String> {
    const MAX_LEN: usize = 60;

    let plain = markdown.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.is_empty() {
        return None;
    }
    if plain.chars().count() > MAX_LEN {
        Some(format!(
            "{}…",
            plain.chars().take(MAX_LEN).collect::<String>()
        ))
    } else {
        Some(plain)
    }
}

fn comments_sidecar_path(markdown_path: &Path) -> PathBuf {
    let stem = markdown_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("page");
    markdown_path.with_file_name(format!("{stem}.comments.md"))
}

fn attachment_exports<'a>(
    config: &AppConfig,
    page: &'a Page,
    mode: AttachmentsExportMode,
    logger: &mut Option<&mut Logger>,
) -> Result<Vec<RenderedAttachment<'a>>> {
    let attachment_refs = page
        .attachments
        .iter()
        .map(|attachment| {
            AttachmentReference::new(&attachment.id, &attachment.file_id, &attachment.title)
        })
        .collect::<Vec<_>>();
    let selected = attachments_for_export(
        mode,
        &page.id,
        &page.html,
        &page.body_export,
        &attachment_refs,
    );
    let selected = if matches!(mode, AttachmentsExportMode::Disabled) {
        selected
    } else {
        with_referenced_drawio_attachments(page, selected, logger)
    };
    selected
        .into_iter()
        .filter_map(|reference| {
            page.attachments
                .iter()
                .find(|attachment| {
                    attachment.id == reference.attachment_id
                        && attachment.file_id == reference.file_id
                        && attachment.title == reference.title
                })
                .map(|attachment| rendered_attachment(config, page, attachment))
        })
        .collect()
}

fn with_referenced_drawio_attachments<'a>(
    page: &'a Page,
    mut selected: Vec<AttachmentReference<'a>>,
    logger: &mut Option<&mut Logger>,
) -> Vec<AttachmentReference<'a>> {
    let diagram_names = drawio_diagram_names_for_page(page);
    let has_drawio_macro = page_has_drawio_macro(page);
    if diagram_names.is_empty() && !has_drawio_macro {
        return selected;
    }
    log_drawio_debug(
        logger,
        format!(
            "page '{}' has draw.io macro; diagram_names=[{}], attachments={}",
            page.title,
            diagram_names.join(", "),
            page.attachments.len()
        ),
    );

    let diagram_keys = diagram_names
        .iter()
        .map(|name| drawio_name_key(name))
        .collect::<BTreeSet<_>>();
    let selected_source_keys = page
        .attachments
        .iter()
        .filter(|attachment| is_drawio_source_attachment(attachment))
        .filter(|attachment| {
            diagram_keys.is_empty() || diagram_keys.contains(&drawio_name_key(&attachment.title))
        })
        .map(|attachment| drawio_name_key(&attachment.title))
        .collect::<BTreeSet<_>>();

    for attachment in &page.attachments {
        let is_source = if diagram_names.is_empty() {
            is_drawio_source_attachment(attachment)
                && selected_source_keys.contains(&drawio_name_key(&attachment.title))
        } else {
            diagram_names
                .iter()
                .any(|diagram_name| drawio_source_matches_diagram(attachment, diagram_name))
        };
        let is_preview = if diagram_names.is_empty() {
            drawio_looks_like_preview_attachment(attachment)
                && selected_source_keys.contains(&drawio_name_key(&attachment.title))
        } else {
            diagram_names
                .iter()
                .any(|diagram_name| drawio_preview_matches_diagram(attachment, diagram_name))
        };
        if is_source || is_preview {
            log_drawio_debug(
                logger,
                format!(
                    "selected draw.io {} attachment '{}' (id='{}', file_id='{}') for page '{}'",
                    if is_source { "source" } else { "preview" },
                    attachment.title,
                    attachment.id,
                    attachment.file_id,
                    page.title
                ),
            );
            push_unique_attachment_ref(
                &mut selected,
                AttachmentReference::new(&attachment.id, &attachment.file_id, &attachment.title),
            );
        }
    }

    selected
}

fn push_unique_attachment_ref<'a>(
    selected: &mut Vec<AttachmentReference<'a>>,
    reference: AttachmentReference<'a>,
) {
    if !selected.contains(&reference) {
        selected.push(reference);
    }
}

fn attachment_link_targets<'a>(
    config: &AppConfig,
    page: &'a Page,
) -> Result<Vec<RenderedAttachment<'a>>> {
    page.attachments
        .iter()
        .map(|attachment| rendered_attachment(config, page, attachment))
        .collect()
}

fn rendered_attachment<'a>(
    config: &AppConfig,
    page: &Page,
    attachment: &'a PageAttachment,
) -> Result<RenderedAttachment<'a>> {
    let ancestor_titles = page.ancestors.join("/");
    let parts = AttachmentPathParts {
        attachment_id: &attachment.id,
        file_id: &attachment.file_id,
        title: &attachment.title,
        media_type: &attachment.media_type,
        comment: &attachment.comment,
        space_key: &page.space_key,
        space_name: &page.space_name,
        homepage_id: "",
        homepage_title: "",
        ancestor_ids: "",
        ancestor_titles: &ancestor_titles,
    };
    let relative_path = render_attachment_relative_path(&config.export.attachment_path, &parts)
        .with_context(|| "invalid export.attachment_path")?;
    let export_path = export_path_string(&relative_path);
    Ok(RenderedAttachment {
        attachment,
        relative_path,
        export_path,
    })
}

fn drawio_diagram_replacements(
    page: &Page,
    relative_path: &Path,
    attachments: &[RenderedAttachment<'_>],
    href_style: AttachmentHrefStyle,
    logger: &mut Option<&mut Logger>,
) -> Vec<RenderedDrawioDiagram> {
    let diagram_names = drawio_diagram_names_for_page(page);
    if diagram_names.is_empty() && !page_has_drawio_macro(page) {
        return Vec::new();
    }
    let mut replacements = Vec::new();
    if !diagram_names.is_empty() {
        for diagram_name in diagram_names {
            let Some(attachment) = attachments.iter().find(|attachment| {
                drawio_source_matches_diagram(attachment.attachment, &diagram_name)
            }) else {
                log_drawio_warning(
                    logger,
                    format!(
                        "draw.io source attachment not found for diagram '{}' on page '{}'",
                        diagram_name, page.title
                    ),
                );
                continue;
            };
            push_drawio_replacement(
                &mut replacements,
                diagram_name,
                attachment,
                attachments,
                relative_path,
                href_style,
                logger,
            );
        }
        return replacements;
    }

    for attachment in attachments
        .iter()
        .filter(|attachment| is_drawio_source_attachment(attachment.attachment))
    {
        push_drawio_replacement(
            &mut replacements,
            attachment.attachment.title.clone(),
            attachment,
            attachments,
            relative_path,
            href_style,
            logger,
        );
    }

    replacements
}

fn push_drawio_replacement(
    replacements: &mut Vec<RenderedDrawioDiagram>,
    diagram_name: String,
    attachment: &RenderedAttachment<'_>,
    attachments: &[RenderedAttachment<'_>],
    relative_path: &Path,
    href_style: AttachmentHrefStyle,
    logger: &mut Option<&mut Logger>,
) {
    let preview = matching_drawio_preview(&diagram_name, attachments);
    let preview_href = preview
        .map(|preview| drawio_attachment_href(&preview.export_path, href_style, relative_path));
    log_drawio_debug(
        logger,
        format!(
            "draw.io diagram '{}' uses source '{}' -> href '{}'",
            diagram_name, attachment.attachment.title, attachment.export_path
        ),
    );
    match preview {
        Some(preview) => log_drawio_debug(
            logger,
            format!(
                "draw.io diagram '{}' uses preview '{}' -> href '{}'",
                diagram_name, preview.attachment.title, preview.export_path
            ),
        ),
        None => log_drawio_debug(
            logger,
            format!("draw.io preview attachment not found for diagram '{diagram_name}'"),
        ),
    }
    replacements.push(RenderedDrawioDiagram {
        diagram_name,
        placeholder: drawio_placeholder(replacements.len()),
        source_href: drawio_attachment_href(&attachment.export_path, href_style, relative_path),
        preview_href,
    });
}

fn matching_drawio_preview<'a>(
    diagram_name: &str,
    attachments: &'a [RenderedAttachment<'_>],
) -> Option<&'a RenderedAttachment<'a>> {
    attachments
        .iter()
        .find(|attachment| drawio_preview_matches_diagram(attachment.attachment, diagram_name))
}

fn drawio_placeholder(index: usize) -> String {
    format!("CTM_DRAWIO_ATTACHMENT_PLACEHOLDER_{index}__")
}

fn drawio_attachment_href(
    export_path: &str,
    href_style: AttachmentHrefStyle,
    source_path: &Path,
) -> String {
    let href = match href_style {
        AttachmentHrefStyle::Absolute => format!("/{}", export_path.trim_start_matches('/')),
        AttachmentHrefStyle::Relative => relative_attachment_href(export_path, source_path),
        AttachmentHrefStyle::Wiki => Path::new(export_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(export_path)
            .to_string(),
    };
    href.replace(' ', "%20")
}

fn relative_attachment_href(target_path: &str, source_path: &Path) -> String {
    let source_parent = source_path.parent().unwrap_or_else(|| Path::new(""));
    let target_components = normal_path_components(Path::new(target_path));
    let base_components = normal_path_components(source_parent);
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

fn normal_path_components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Normal(value) => value.to_str().map(ToOwned::to_owned),
            _ => None,
        })
        .collect()
}

fn page_has_drawio_macro(page: &Page) -> bool {
    [
        page.html.as_str(),
        page.body_storage.as_str(),
        page.editor2.as_str(),
    ]
    .iter()
    .any(|source| {
        source.contains(r#"data-macro-name="drawio""#)
            || source.contains(r#"data-macro-name="inc-drawio""#)
            || source.contains(r#"ac:name="drawio""#)
            || source.contains(r#"ac:name="inc-drawio""#)
            || source.contains(r#"ac:name="draw.io""#)
    })
}

fn drawio_diagram_names_for_page(page: &Page) -> Vec<String> {
    drawio_diagram_names_from_source(&page.body_storage)
        .into_iter()
        .chain(drawio_diagram_names_from_source(&page.editor2))
        .collect()
}

fn drawio_diagram_names_from_source(source: &str) -> Vec<String> {
    structured_macro_blocks(source)
        .into_iter()
        .filter_map(|block| {
            let name = macro_attr_value(block.opening_tag, "ac:name")
                .or_else(|| macro_attr_value(block.opening_tag, "name"))?;
            if !matches!(name.as_str(), "drawio" | "inc-drawio" | "draw.io") {
                return None;
            }
            macro_parameter_text(block.body, "diagramName")
                .or_else(|| macro_parameter_text(block.body, "diagramDisplayName"))
                .filter(|value| !value.is_empty())
        })
        .collect()
}

fn is_drawio_source_attachment(attachment: &PageAttachment) -> bool {
    attachment.media_type == "application/vnd.jgraph.mxfile"
        || title_has_extension(&attachment.title, "drawio")
}

fn drawio_source_matches_diagram(attachment: &PageAttachment, diagram_name: &str) -> bool {
    let title = attachment.title.trim();
    let diagram_name = diagram_name.trim();
    if title.eq_ignore_ascii_case(diagram_name) {
        return true;
    }
    if format!("{title}.drawio").eq_ignore_ascii_case(diagram_name) {
        return true;
    }
    if format!("{diagram_name}.drawio").eq_ignore_ascii_case(title) {
        return true;
    }
    is_drawio_source_attachment(attachment)
        && drawio_name_key(title) == drawio_name_key(diagram_name)
}

fn drawio_preview_matches_diagram(attachment: &PageAttachment, diagram_name: &str) -> bool {
    if !drawio_looks_like_preview_attachment(attachment) {
        return false;
    }
    let Some(preview_stem) = strip_title_extension(&attachment.title, "png") else {
        return false;
    };
    let diagram_name = diagram_name.trim();
    preview_stem.eq_ignore_ascii_case(diagram_name)
        || drawio_name_key(preview_stem) == drawio_name_key(diagram_name)
}

fn drawio_looks_like_preview_attachment(attachment: &PageAttachment) -> bool {
    attachment.media_type == "image/png" || title_has_extension(&attachment.title, "png")
}

fn drawio_name_key(title: &str) -> String {
    let normalized = title.trim().to_ascii_lowercase();
    normalized
        .trim_end_matches(".drawio.png")
        .trim_end_matches(".drawio")
        .trim_end_matches(".png")
        .to_string()
}

fn title_has_extension(title: &str, extension: &str) -> bool {
    std::path::Path::new(title)
        .extension()
        .is_some_and(|actual| actual.eq_ignore_ascii_case(extension))
}

fn strip_title_extension<'a>(title: &'a str, extension: &str) -> Option<&'a str> {
    let title = title.trim();
    let extension_with_dot = format!(".{extension}");
    (title.len() > extension_with_dot.len()
        && title[title.len() - extension_with_dot.len()..]
            .eq_ignore_ascii_case(&extension_with_dot))
    .then(|| &title[..title.len() - extension_with_dot.len()])
}

fn log_drawio_debug(logger: &mut Option<&mut Logger>, message: impl AsRef<str>) {
    if let Some(logger) = logger.as_deref_mut() {
        let _ = logger.debug(DRAWIO_LOG_TARGET, message.as_ref());
    }
}

fn log_drawio_warning(logger: &mut Option<&mut Logger>, message: impl AsRef<str>) {
    if let Some(logger) = logger.as_deref_mut() {
        let _ = logger.warning(DRAWIO_LOG_TARGET, message.as_ref());
    }
}

struct MacroBlock<'a> {
    opening_tag: &'a str,
    body: &'a str,
}

fn structured_macro_blocks(source: &str) -> Vec<MacroBlock<'_>> {
    let mut blocks = Vec::new();
    let mut offset = 0;
    while let Some(relative_start) = source[offset..].find("<ac:structured-macro") {
        let start = offset + relative_start;
        let Some(relative_tag_end) = source[start..].find('>') else {
            break;
        };
        let tag_end = start + relative_tag_end + 1;
        let Some(relative_end) = source[tag_end..].find("</ac:structured-macro>") else {
            break;
        };
        let end = tag_end + relative_end + "</ac:structured-macro>".len();
        blocks.push(MacroBlock {
            opening_tag: &source[start..tag_end],
            body: &source[start..end],
        });
        offset = end;
    }
    blocks
}

fn macro_parameter_text(block: &str, name: &str) -> Option<String> {
    let needle = format!(r#"<ac:parameter ac:name="{name}">"#);
    let start = block.find(&needle)? + needle.len();
    let end = block[start..].find("</ac:parameter>")? + start;
    Some(unescape_html(block[start..end].trim()))
}

fn macro_attr_value(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = tag.find(&needle) {
            let value_start = start + needle.len();
            let value_end = tag[value_start..].find(quote)? + value_start;
            return Some(unescape_html(&tag[value_start..value_end]));
        }
    }
    None
}

fn unescape_html(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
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
    use crate::confluence::{Page, PageAttachment, PageMetadata};

    use super::{
        RenderedAttachment, drawio_preview_matches_diagram, drawio_source_matches_diagram,
        export_page, is_drawio_source_attachment, matching_drawio_preview, render_page_path,
    };

    #[test]
    fn renders_basic_page_path() {
        let page = Page {
            id: "123".to_string(),
            title: "A/B: Page".to_string(),
            space_key: "DOC".to_string(),
            space_name: String::new(),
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
            attachments: Vec::new(),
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
            space_name: String::new(),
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
            attachments: Vec::new(),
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
            space_name: String::new(),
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
            attachments: Vec::new(),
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
            space_name: String::new(),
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
            attachments: Vec::new(),
        };

        export_page(&config, &page).expect("export page");

        let path = output_path.join("DOCS/Test Page.md");
        let markdown = fs::read_to_string(&path).expect("read exported markdown");
        let _ = fs::remove_dir_all(&output_path);
        assert!(markdown.contains("![]("), "{markdown}");
        assert!(markdown.contains("*My Caption*"), "{markdown}");
    }

    #[test]
    fn drawio_preview_matching_uses_diagram_name() {
        let source = PageAttachment {
            id: "source".to_string(),
            file_id: "source-file".to_string(),
            title: "storage-name.drawio".to_string(),
            version: Some(1),
            media_type: "application/vnd.jgraph.mxfile".to_string(),
            comment: "draw.io diagram".to_string(),
            download_path: None,
        };
        let preview = PageAttachment {
            id: "preview".to_string(),
            file_id: "preview-file".to_string(),
            title: "Business Process.png".to_string(),
            version: Some(1),
            media_type: String::new(),
            comment: String::new(),
            download_path: None,
        };
        let attachments = vec![
            RenderedAttachment {
                attachment: &source,
                relative_path: "attachments/source.drawio".into(),
                export_path: "attachments/source.drawio".to_string(),
            },
            RenderedAttachment {
                attachment: &preview,
                relative_path: "attachments/preview.png".into(),
                export_path: "attachments/preview.png".to_string(),
            },
        ];

        let matched = matching_drawio_preview("Business Process", &attachments)
            .expect("preview should match diagram name");

        assert_eq!(matched.attachment.id, "preview");
        assert!(
            matching_drawio_preview(&source.title, &attachments).is_none(),
            "source attachment title must not drive preview matching"
        );
    }

    #[test]
    fn drawio_attachment_matching_does_not_depend_on_comment() {
        let source = PageAttachment {
            id: "source".to_string(),
            file_id: "source-file".to_string(),
            title: "Business Process".to_string(),
            version: Some(1),
            media_type: "application/vnd.jgraph.mxfile".to_string(),
            comment: "ordinary attachment".to_string(),
            download_path: None,
        };
        let preview = PageAttachment {
            id: "preview".to_string(),
            file_id: "preview-file".to_string(),
            title: "Business Process.png".to_string(),
            version: Some(1),
            media_type: "image/png".to_string(),
            comment: "ordinary attachment".to_string(),
            download_path: None,
        };
        let comment_only_source = PageAttachment {
            id: "comment-source".to_string(),
            file_id: "comment-source-file".to_string(),
            title: "Business Process".to_string(),
            version: Some(1),
            media_type: String::new(),
            comment: "draw.io diagram".to_string(),
            download_path: None,
        };
        let comment_only_preview = PageAttachment {
            id: "comment-preview".to_string(),
            file_id: "comment-preview-file".to_string(),
            title: "Business Process".to_string(),
            version: Some(1),
            media_type: String::new(),
            comment: "draw.io preview".to_string(),
            download_path: None,
        };

        assert!(drawio_source_matches_diagram(&source, "Business Process"));
        assert!(drawio_preview_matches_diagram(&preview, "Business Process"));
        assert!(
            !is_drawio_source_attachment(&comment_only_source),
            "draw.io source detection must ignore attachment comments"
        );
        assert!(
            !drawio_preview_matches_diagram(&comment_only_preview, "Business Process"),
            "draw.io preview detection must ignore attachment comments"
        );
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
