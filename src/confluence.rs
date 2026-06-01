use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::Deserialize;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use url::Url;

use crate::config::{ApiDetails, AppConfig, credential_for};

const PAGE_EXPAND: &str = "body.storage,body.view,body.export_view,body.editor2,version,history,space,ancestors,children.attachment.metadata,children.attachment.extensions";

#[derive(Debug, Clone)]
pub struct ConfluenceClient {
    http: Client,
    cookie_jar: Arc<Jar>,
    config: AppConfig,
    session_logins: Arc<Mutex<HashSet<String>>>,
}

impl ConfluenceClient {
    /// Create a Confluence API client from app configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the HTTP client cannot be constructed.
    pub fn new(config: AppConfig) -> Result<Self> {
        let cookie_jar = Arc::new(Jar::default());
        let http = Client::builder()
            .timeout(Duration::from_secs(config.connection_config.timeout))
            .danger_accept_invalid_certs(!config.connection_config.verify_ssl)
            .cookie_provider(cookie_jar.clone())
            .user_agent(format!(
                "confluence-to-markdown/{}",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .context("failed to create HTTP client")?;
        Ok(Self {
            http,
            cookie_jar,
            config,
            session_logins: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    /// Fetch one page described by a Confluence page URL.
    ///
    /// # Errors
    ///
    /// Returns an error when the URL cannot be parsed, the page cannot be resolved, or the
    /// Confluence API request fails.
    pub async fn page_from_url(&self, page_url: &str) -> Result<Page> {
        let reference = ConfluenceRef::parse(page_url)?;
        if let Some(page_id) = reference.page_id.as_deref() {
            return self.page_by_id(&reference.base_url, page_id).await;
        }
        let (space_key, title) = reference
            .space_and_title()
            .with_context(|| format!("page URL does not contain a page id or title: {page_url}"))?;
        self.page_by_title(&reference.base_url, space_key, title)
            .await
    }

    /// Fetch a root page and all descendant pages described by a page URL.
    ///
    /// # Errors
    ///
    /// Returns an error when the root page or descendant API request fails.
    pub async fn pages_with_descendants_from_url(&self, page_url: &str) -> Result<Vec<Page>> {
        let root = self.page_from_url(page_url).await?;
        let descendants = self.descendants(&root.base_url, &root.id).await?;
        Ok(std::iter::once(root).chain(descendants).collect())
    }

    /// Fetch pages from a Confluence space URL.
    ///
    /// # Errors
    ///
    /// Returns an error when the URL cannot be parsed or the Confluence API request fails.
    pub async fn pages_in_space_url(&self, space_url: &str) -> Result<Vec<Page>> {
        let reference = ConfluenceRef::parse(space_url)?;
        let space_key = reference.space_key.with_context(|| {
            format!("space URL does not contain a Confluence space key: {space_url}")
        })?;
        self.pages_in_space(&reference.base_url, &space_key).await
    }

    async fn page_by_id(&self, base_url: &str, page_id: &str) -> Result<Page> {
        let url = api_url(base_url, &format!("/content/{page_id}"))?;
        let request = self
            .prepare_request(
                base_url,
                self.http.get(url).query(&[("expand", PAGE_EXPAND)]),
            )
            .await?;
        let response = request
            .send()
            .await?
            .error_for_status()?
            .json::<ContentResponse>()
            .await?;
        self.page_from_content_response(base_url, response).await
    }

    async fn page_by_title(&self, base_url: &str, space_key: &str, title: &str) -> Result<Page> {
        let url = api_url(base_url, "/content")?;
        let request = self
            .prepare_request(
                base_url,
                self.http.get(url).query(&[
                    ("spaceKey", space_key),
                    ("title", title),
                    ("type", "page"),
                    ("expand", PAGE_EXPAND),
                ]),
            )
            .await?;
        let response = request
            .send()
            .await?
            .error_for_status()?
            .json::<ListResponse<ContentResponse>>()
            .await?;
        let response = response
            .results
            .into_iter()
            .next()
            .with_context(|| format!("page '{title}' not found in space '{space_key}'"))?;
        self.page_from_content_response(base_url, response).await
    }

    async fn descendants(&self, base_url: &str, page_id: &str) -> Result<Vec<Page>> {
        let mut pages = Vec::new();
        let mut stack = self
            .child_pages(base_url, page_id)
            .await?
            .into_iter()
            .rev()
            .collect::<Vec<_>>();
        while let Some(page) = stack.pop() {
            let child_page_id = page.id.clone();
            pages.push(page);
            let children = self.child_pages(base_url, &child_page_id).await?;
            stack.extend(children.into_iter().rev());
        }
        Ok(pages)
    }

    async fn child_pages(&self, base_url: &str, page_id: &str) -> Result<Vec<Page>> {
        let path = format!("/content/{page_id}/child/page");
        self.paginated_pages(base_url, &path, &[("expand", PAGE_EXPAND)], Some(page_id))
            .await
            .with_context(|| format!("failed to fetch child pages for page '{page_id}'"))
    }

    async fn pages_in_space(&self, base_url: &str, space_key: &str) -> Result<Vec<Page>> {
        self.paginated_pages(
            base_url,
            "/content",
            &[
                ("spaceKey", space_key),
                ("type", "page"),
                ("expand", PAGE_EXPAND),
            ],
            None,
        )
        .await
    }

    async fn paginated_pages(
        &self,
        base_url: &str,
        path: &str,
        query: &[(&str, &str)],
        skip_inaccessible_child_listing_for: Option<&str>,
    ) -> Result<Vec<Page>> {
        let mut start = 0_u64;
        let mut pages = Vec::new();
        loop {
            let url = api_url(base_url, path)?;
            let start_text = start.to_string();
            let mut request = self
                .http
                .get(url)
                .query(&[("limit", "100"), ("start", &start_text)]);
            for (key, value) in query {
                request = request.query(&[(*key, *value)]);
            }
            let response = self
                .prepare_request(base_url, request)
                .await?
                .send()
                .await?;
            if let Some(page_id) = skip_inaccessible_child_listing_for
                && child_listing_is_inaccessible(response.status())
            {
                eprintln!(
                    "warning: skipping descendants for page '{page_id}' because Confluence returned {} for its child page listing",
                    response.status()
                );
                break;
            }
            let page = response
                .error_for_status()?
                .json::<ListResponse<ContentResponse>>()
                .await?;
            let count = page.results.len();
            for response in page.results {
                pages.push(self.page_from_content_response(base_url, response).await?);
            }
            if count < 100 {
                break;
            }
            start += 100;
        }
        Ok(pages)
    }

    async fn page_from_content_response(
        &self,
        base_url: &str,
        response: ContentResponse,
    ) -> Result<Page> {
        let attachments_may_continue = response
            .children
            .as_ref()
            .and_then(|children| children.attachment.as_ref())
            .is_some_and(ListResponse::may_continue);
        let mut page = Page::from_response(base_url, response);
        if attachments_may_continue || page_requires_attachment_lookup(&page) {
            page.attachments = self.attachments_for_page(base_url, &page.id).await?;
        }
        Ok(page)
    }

    async fn attachments_for_page(
        &self,
        base_url: &str,
        page_id: &str,
    ) -> Result<Vec<PageAttachment>> {
        if self.config.connection_config.use_v2_api && is_cloud_base_url(base_url) {
            return self.attachments_for_page_v2(base_url, page_id).await;
        }
        self.attachments_for_page_v1(base_url, page_id).await
    }

    async fn attachments_for_page_v1(
        &self,
        base_url: &str,
        page_id: &str,
    ) -> Result<Vec<PageAttachment>> {
        let mut start = 0_u64;
        let mut attachments = Vec::new();
        loop {
            let url = api_url(base_url, &format!("/content/{page_id}/child/attachment"))?;
            let start_text = start.to_string();
            let response = self
                .prepare_request(
                    base_url,
                    self.http.get(url).query(&[
                        ("limit", "100"),
                        ("start", &start_text),
                        ("expand", "metadata,extensions"),
                    ]),
                )
                .await?
                .send()
                .await?
                .error_for_status()?
                .json::<ListResponse<AttachmentResponse>>()
                .await?;
            let may_continue = response.may_continue();
            let count = response.results.len();
            attachments.extend(
                response
                    .results
                    .into_iter()
                    .map(PageAttachment::from_response),
            );
            if !may_continue || count == 0 {
                break;
            }
            start += count as u64;
        }
        Ok(attachments)
    }

    async fn attachments_for_page_v2(
        &self,
        base_url: &str,
        page_id: &str,
    ) -> Result<Vec<PageAttachment>> {
        let mut next = Some(api_v2_url(
            base_url,
            &format!("/pages/{page_id}/attachments"),
        )?);
        let mut attachments = Vec::new();
        while let Some(url) = next {
            let response = self
                .prepare_request(
                    base_url,
                    self.http
                        .get(url)
                        .query(&[("limit", "100"), ("status", "current")]),
                )
                .await?
                .send()
                .await?
                .error_for_status()?
                .json::<ListResponse<AttachmentV2Response>>()
                .await?;
            next = response
                .links
                .as_ref()
                .and_then(|links| links.next.as_deref())
                .filter(|next| !next.is_empty())
                .map(|next| confluence_link_url(base_url, next))
                .transpose()?;
            attachments.extend(
                response
                    .results
                    .into_iter()
                    .map(PageAttachment::from_v2_response),
            );
        }
        Ok(attachments)
    }

    /// Download a page attachment.
    ///
    /// # Errors
    ///
    /// Returns an error when the attachment download URL cannot be built or the HTTP request fails.
    pub async fn download_attachment_to_writer<W>(
        &self,
        page: &Page,
        attachment: &PageAttachment,
        writer: &mut W,
    ) -> Result<()>
    where
        W: AsyncWrite + Unpin,
    {
        let (url, auth_base_url) = attachment_download_request(page, attachment)?;
        let request = self
            .prepare_request(&auth_base_url, self.http.get(url))
            .await?;
        let mut response = request
            .send()
            .await
            .with_context(|| format!("failed to download attachment '{}'", attachment.title))?
            .error_for_status()
            .with_context(|| format!("attachment download failed for '{}'", attachment.title))?;
        while let Some(chunk) = response
            .chunk()
            .await
            .with_context(|| format!("failed to read attachment '{}'", attachment.title))?
        {
            writer
                .write_all(&chunk)
                .await
                .with_context(|| format!("failed to write attachment '{}'", attachment.title))?;
        }
        writer
            .flush()
            .await
            .with_context(|| format!("failed to flush attachment '{}'", attachment.title))
    }

    /// Fetch unresolved page comments for the requested Confluence comment location.
    ///
    /// # Errors
    ///
    /// Returns an error when the comment request fails or returns invalid JSON.
    pub async fn page_comments(
        &self,
        base_url: &str,
        page_id: &str,
        location: CommentLocation,
    ) -> Result<Vec<PageComment>> {
        let location_value = location.as_str();
        let expand = match location {
            CommentLocation::Inline => {
                "extensions.inlineProperties,extensions.resolution,body.view,history.createdBy"
            }
            CommentLocation::Footer => "extensions.resolution,body.view,history.createdBy",
        };
        let path = format!("/content/{page_id}/child/comment");
        let response = self
            .comment_pages(
                base_url,
                &path,
                &[
                    ("location", location_value),
                    ("expand", expand),
                    ("limit", "50"),
                ],
                true,
            )
            .await?;
        Ok(response)
    }

    /// Fetch replies for a Confluence comment.
    ///
    /// # Errors
    ///
    /// Returns an error when the reply request fails or returns invalid JSON.
    pub async fn comment_replies(
        &self,
        base_url: &str,
        comment_id: &str,
    ) -> Result<Vec<PageComment>> {
        let path = format!("/content/{comment_id}/child/comment");
        self.comment_pages(
            base_url,
            &path,
            &[("expand", "body.view,history.createdBy"), ("limit", "50")],
            false,
        )
        .await
    }

    async fn comment_pages(
        &self,
        base_url: &str,
        path: &str,
        query: &[(&str, &str)],
        filter_resolved: bool,
    ) -> Result<Vec<PageComment>> {
        let mut comments = Vec::new();
        let mut next_url = Some(api_url(base_url, path)?);
        let mut first_page = true;
        while let Some(url) = next_url.take() {
            let request = if first_page {
                self.http.get(url).query(query)
            } else {
                self.http.get(url)
            };
            first_page = false;
            let response = self
                .prepare_request(base_url, request)
                .await?
                .send()
                .await?
                .error_for_status()?
                .json::<ListResponse<CommentResponse>>()
                .await?;
            next_url = response
                .links
                .as_ref()
                .and_then(|links| links.next.as_deref())
                .filter(|next| !next.is_empty())
                .map(|next| confluence_link_url(base_url, next))
                .transpose()?;
            comments.extend(
                response
                    .results
                    .into_iter()
                    .filter(|comment| !filter_resolved || comment.is_open())
                    .map(PageComment::from_response),
            );
        }
        Ok(comments)
    }

    /// Fetch the subset of page IDs that currently exists in Confluence.
    ///
    /// # Errors
    ///
    /// Returns an error when the existence-check request fails.
    pub async fn existing_page_ids(
        &self,
        base_url: &str,
        page_ids: &[String],
    ) -> Result<BTreeSet<String>> {
        if page_ids.is_empty() {
            return Ok(BTreeSet::new());
        }
        if self.config.connection_config.use_v2_api {
            self.existing_page_ids_v2(base_url, page_ids).await
        } else {
            self.existing_page_ids_cql(base_url, page_ids).await
        }
    }

    async fn existing_page_ids_v2(
        &self,
        base_url: &str,
        page_ids: &[String],
    ) -> Result<BTreeSet<String>> {
        let url = api_v2_url(base_url, "/pages")?;
        let limit = page_ids.len().to_string();
        let mut query = page_ids
            .iter()
            .map(|id| ("id", id.as_str()))
            .collect::<Vec<_>>();
        query.push(("limit", limit.as_str()));
        let response = self
            .prepare_request(base_url, self.http.get(url).query(&query))
            .await?
            .send()
            .await?
            .error_for_status()?
            .json::<ListResponse<PageIdResponse>>()
            .await?;
        Ok(response.results.into_iter().map(|page| page.id).collect())
    }

    async fn existing_page_ids_cql(
        &self,
        base_url: &str,
        page_ids: &[String],
    ) -> Result<BTreeSet<String>> {
        let url = api_url(base_url, "/content/search")?;
        let cql = format!("id in ({})", page_ids.join(","));
        let limit = page_ids.len().to_string();
        let response = self
            .prepare_request(
                base_url,
                self.http.get(url).query(&[
                    ("cql", cql.as_str()),
                    ("limit", limit.as_str()),
                    ("fields", "id"),
                ]),
            )
            .await?
            .send()
            .await?
            .error_for_status()?
            .json::<ListResponse<PageIdResponse>>()
            .await?;
        Ok(response.results.into_iter().map(|page| page.id).collect())
    }

    async fn prepare_request(
        &self,
        base_url: &str,
        request: RequestBuilder,
    ) -> Result<RequestBuilder> {
        let request = match credential_for(&self.config.auth, base_url).cloned() {
            Some(ApiDetails { pat, .. }) if !pat.is_empty() => request.bearer_auth(pat),
            Some(ApiDetails {
                username,
                api_token,
                session_login: false,
                ..
            }) if !username.is_empty() && !api_token.is_empty() => {
                request.basic_auth(username, Some(api_token))
            }
            Some(details) if details.session_login => {
                self.ensure_session_login(base_url, &details).await?;
                request
            }
            _ => request,
        };
        Ok(request)
    }

    async fn ensure_session_login(&self, base_url: &str, credentials: &ApiDetails) -> Result<()> {
        if self.has_session_login(base_url) {
            return Ok(());
        }
        if credentials.username.is_empty() || credentials.api_token.is_empty() {
            anyhow::bail!("session login for {base_url} requires username and password");
        }
        if is_cloud_base_url(base_url) {
            anyhow::bail!("session login is only supported for Confluence Server/Data Center URLs");
        }

        let login_url = web_url(base_url, "/dologin.action")?;
        let response = self
            .http
            .post(login_url)
            .form(&[
                ("os_username", credentials.username.as_str()),
                ("os_password", credentials.api_token.as_str()),
                ("login", "Log in"),
            ])
            .send()
            .await
            .with_context(|| {
                format!("failed to perform Confluence session login for {base_url}")
            })?;
        response
            .error_for_status()
            .with_context(|| format!("Confluence session login failed for {base_url}"))?;
        if !self.has_cookie_for_base(base_url)? {
            anyhow::bail!(
                "Confluence session login for {base_url} did not return a session cookie"
            );
        }
        self.session_logins
            .lock()
            .expect("session login state")
            .insert(base_url.to_string());
        Ok(())
    }

    fn has_session_login(&self, base_url: &str) -> bool {
        self.session_logins
            .lock()
            .expect("session login state")
            .contains(base_url)
    }

    fn has_cookie_for_base(&self, base_url: &str) -> Result<bool> {
        let url = web_url(base_url, "/")?;
        Ok(self.cookie_jar.cookies(&url).is_some())
    }
}

#[derive(Debug, Clone)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub space_key: String,
    pub space_name: String,
    pub page_type: String,
    pub html: String,
    pub body_storage: String,
    pub body_export: String,
    pub editor2: String,
    pub base_url: String,
    pub web_url: Option<String>,
    pub tiny_url: Option<String>,
    pub version: Option<u64>,
    pub metadata: PageMetadata,
    pub ancestors: Vec<String>,
    pub attachments: Vec<PageAttachment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageAttachment {
    pub id: String,
    pub file_id: String,
    pub title: String,
    pub version: Option<u64>,
    pub media_type: String,
    pub comment: String,
    pub download_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PageMetadata {
    pub created: Option<String>,
    pub created_by: Option<String>,
    pub last_modified: Option<String>,
    pub last_modified_by: Option<String>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum CommentLocation {
    Inline,
    Footer,
}

impl CommentLocation {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Footer => "footer",
        }
    }
}

#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct PageComment {
    pub id: String,
    pub marker_ref: Option<String>,
    pub body_html: String,
    pub author: String,
    pub created_date: String,
    pub replies: Vec<PageComment>,
}

impl PageComment {
    fn from_response(response: CommentResponse) -> Self {
        let marker_ref = response
            .extensions
            .inline_properties
            .and_then(|properties| properties.marker_ref)
            .filter(|reference| !reference.is_empty());
        let body_html = response
            .body
            .and_then(|body| body.view)
            .map_or_else(String::new, |view| view.value);
        let author = response
            .history
            .created_by
            .display_name
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unknown".to_string());
        Self {
            id: response.id,
            marker_ref,
            body_html,
            author,
            created_date: response.history.created_date.unwrap_or_default(),
            replies: Vec::new(),
        }
    }
}

impl Page {
    fn from_response(base_url: &str, response: ContentResponse) -> Self {
        let id = response.id;
        let title = response.title;
        let page_type = response.content_type.unwrap_or_default();
        let (space_key, space_name) = response.space.map_or_else(
            || ("UNKNOWN".to_string(), "UNKNOWN".to_string()),
            |space| {
                let name = space.name.unwrap_or_else(|| space.key.clone());
                (space.key, name)
            },
        );
        let (html, body_storage, body_export, editor2) = response.body.map_or_else(
            || (String::new(), String::new(), String::new(), String::new()),
            |body| {
                let storage = body.storage.map(|storage| storage.value);
                let view = body.view.map(|view| view.value);
                let body_storage = storage.unwrap_or_default();
                let html = view.unwrap_or_else(|| body_storage.clone());
                let body_export = body
                    .export_view
                    .map_or_else(String::new, |export_view| export_view.value);
                let editor2 = body
                    .editor2
                    .map_or_else(String::new, |editor2| editor2.value);
                (html, body_storage, body_export, editor2)
            },
        );
        let (web_url, tiny_url) = response.links.map_or((None, None), |links| {
            let link_base = links.base.as_deref().unwrap_or(base_url);
            (
                links.webui.map(|path| join_web_url(link_base, &path)),
                links.tinyui.map(|path| join_web_url(link_base, &path)),
            )
        });
        let version = response.version.as_ref().map(|version| version.number);
        let metadata = PageMetadata {
            created: response
                .history
                .as_ref()
                .and_then(|history| history.created.clone()),
            created_by: response
                .history
                .as_ref()
                .and_then(|history| history.created_by.display_name.clone()),
            last_modified: response
                .version
                .as_ref()
                .and_then(|version| version.when.clone()),
            last_modified_by: response
                .version
                .as_ref()
                .and_then(|version| version.by.display_name.clone()),
        };
        let ancestors = response
            .ancestors
            .into_iter()
            .map(|ancestor| ancestor.title)
            .collect();
        let attachments = response
            .children
            .and_then(|children| children.attachment)
            .map_or_else(Vec::new, |attachments| {
                attachments
                    .results
                    .into_iter()
                    .map(PageAttachment::from_response)
                    .collect()
            });
        Self {
            id,
            title,
            space_key,
            space_name,
            page_type,
            html,
            body_storage,
            body_export,
            editor2,
            base_url: base_url.to_string(),
            web_url,
            tiny_url,
            version,
            metadata,
            ancestors,
            attachments,
        }
    }
}

impl PageAttachment {
    fn from_response(response: AttachmentResponse) -> Self {
        let AttachmentResponse {
            id,
            title,
            version,
            metadata,
            extensions,
            links,
        } = response;
        let media_type = extensions
            .as_ref()
            .and_then(|extensions| extensions.media_type.clone())
            .or_else(|| {
                metadata
                    .as_ref()
                    .and_then(|metadata| metadata.media_type.clone())
            })
            .unwrap_or_default();
        let comment = extensions
            .as_ref()
            .and_then(|extensions| extensions.comment.clone())
            .or_else(|| metadata.and_then(|metadata| metadata.comment))
            .unwrap_or_default();
        Self {
            id,
            file_id: extensions
                .and_then(|extensions| extensions.file_id)
                .unwrap_or_default(),
            title,
            version: version.map(|version| version.number),
            media_type,
            comment,
            download_path: links.and_then(|links| links.download),
        }
    }

    fn from_v2_response(response: AttachmentV2Response) -> Self {
        let download_path = response
            .download_link
            .filter(|link| !link.is_empty())
            .or_else(|| response.links.and_then(|links| links.download));
        Self {
            id: response.id,
            file_id: response.file_id.unwrap_or_default(),
            title: response.title,
            version: response.version.map(|version| version.number),
            media_type: response.media_type.unwrap_or_default(),
            comment: response.comment.unwrap_or_default(),
            download_path,
        }
    }

    fn lacks_attachment_details(&self) -> bool {
        self.file_id.is_empty()
            && self.media_type.is_empty()
            && self.comment.is_empty()
            && self.download_path.is_none()
    }
}

fn page_requires_attachment_lookup(page: &Page) -> bool {
    page.attachments
        .iter()
        .any(PageAttachment::lacks_attachment_details)
        || (page.attachments.is_empty() && page_body_references_attachments(page))
}

fn page_body_references_attachments(page: &Page) -> bool {
    [
        page.html.as_str(),
        page.body_storage.as_str(),
        page.body_export.as_str(),
        page.editor2.as_str(),
    ]
    .iter()
    .any(|source| {
        source.contains(r#"data-linked-resource-type="attachment""#)
            || source.contains(r#"data-macro-name="drawio""#)
            || source.contains(r#"data-macro-name="inc-drawio""#)
            || source.contains(r#"ac:name="drawio""#)
            || source.contains(r#"ac:name="inc-drawio""#)
            || source.contains(r#"ac:name="draw.io""#)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfluenceRef {
    pub base_url: String,
    pub space_key: Option<String>,
    pub page_id: Option<String>,
    pub page_title: Option<String>,
}

impl ConfluenceRef {
    /// Parse a full Confluence URL into a typed reference.
    ///
    /// # Errors
    ///
    /// Returns an error when the URL is invalid or cannot be mapped to a Confluence reference.
    pub fn parse(raw_url: &str) -> Result<Self> {
        let url = Url::parse(raw_url).with_context(|| format!("invalid URL '{raw_url}'"))?;
        let base_url = extract_base_url(&url);
        let query_page_id = url
            .query_pairs()
            .find_map(|(key, value)| (key == "pageId").then(|| value.into_owned()));

        Self::from_parts(base_url, query_page_id, path_segments_after_base(&url))
            .with_context(|| format!("URL does not contain a Confluence reference: {raw_url}"))
    }

    #[must_use]
    pub fn parse_path(path: &str) -> Option<Self> {
        if path.contains("://") {
            return Self::parse(path).ok();
        }
        let url = Url::parse(&format!(
            "https://placeholder.test/{}",
            path.trim_start_matches('/')
        ))
        .ok()?;
        Self::from_parts(String::new(), None, path_segments_after_base(&url))
    }

    fn from_parts(
        base_url: String,
        query_page_id: Option<String>,
        mut segments: Vec<String>,
    ) -> Option<Self> {
        if segments.first().is_some_and(|segment| segment == "wiki") {
            segments.remove(0);
        }

        let mut space_key = None;
        let mut page_id = query_page_id;
        let mut page_title = None;

        if let Some(index) = segments.iter().position(|segment| segment == "spaces") {
            space_key = segments.get(index + 1).cloned();
            if segments
                .get(index + 2)
                .is_some_and(|segment| segment == "pages")
            {
                let parsed_page_id = segments.get(index + 3)?;
                if !parsed_page_id
                    .chars()
                    .all(|character| character.is_ascii_digit())
                {
                    return None;
                }
                page_id = page_id.or_else(|| Some(parsed_page_id.clone()));
                page_title = segments.get(index + 4).cloned();
            }
        } else if segments.first().is_some_and(|segment| segment == "display") {
            space_key = segments.get(1).cloned();
            page_title = segments.get(2).cloned();
        } else if !segments.is_empty() {
            space_key = segments.first().cloned();
            page_title = segments.get(1).cloned();
        }

        if page_id
            .as_deref()
            .is_some_and(|id| !id.chars().all(|character| character.is_ascii_digit()))
        {
            return None;
        }

        Some(Self {
            base_url,
            space_key,
            page_id,
            page_title,
        })
    }

    fn space_and_title(&self) -> Option<(&str, &str)> {
        Some((self.space_key.as_deref()?, self.page_title.as_deref()?))
    }
}

fn extract_base_url(url: &Url) -> String {
    let origin = url.origin().ascii_serialization();
    let segments = url
        .path_segments()
        .map(|parts| parts.map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default();

    if segments.len() >= 3 && segments[0] == "ex" && segments[1] == "confluence" {
        return format!("{origin}/ex/confluence/{}", segments[2]);
    }

    if url
        .host_str()
        .is_some_and(|host| host.ends_with(".atlassian.net"))
    {
        return origin;
    }

    let route_segments = [
        "wiki",
        "display",
        "spaces",
        "rest",
        "pages",
        "plugins",
        "dosearchsite.action",
    ];
    let route_index = segments
        .iter()
        .position(|segment| route_segments.contains(&segment.as_str()));
    let context = route_index.map_or_else(Vec::new, |index| segments[..index].to_vec());

    if context.is_empty() {
        origin
    } else {
        format!("{origin}/{}", context.join("/"))
    }
}

fn path_segments_after_base(url: &Url) -> Vec<String> {
    let mut segments = url
        .path_segments()
        .map(|parts| parts.map(decode_segment).collect::<Vec<_>>())
        .unwrap_or_default();

    if segments.len() >= 3 && segments[0] == "ex" && segments[1] == "confluence" {
        segments.drain(0..3);
        return segments;
    }

    let route_segments = [
        "wiki",
        "display",
        "spaces",
        "rest",
        "pages",
        "plugins",
        "dosearchsite.action",
    ];
    if let Some(index) = segments
        .iter()
        .position(|segment| route_segments.contains(&segment.as_str()))
    {
        segments.drain(0..index);
    }
    segments
}

fn decode_segment(segment: &str) -> String {
    segment.replace('+', " ")
}

fn api_url(base_url: &str, path: &str) -> Result<Url> {
    let mut base = Url::parse(base_url)?;
    let prefix = if is_cloud_url(&base) {
        "wiki/rest/api"
    } else {
        "rest/api"
    };
    let base_path = base.path().trim_end_matches('/');
    base.set_path(&format!(
        "{base_path}/{prefix}/{}",
        path.trim_start_matches('/')
    ));
    Ok(base)
}

fn api_v2_url(base_url: &str, path: &str) -> Result<Url> {
    let mut base = Url::parse(base_url)?;
    let prefix = if is_cloud_url(&base) && !base.path().contains("/ex/confluence/") {
        "wiki/api/v2"
    } else {
        "api/v2"
    };
    let base_path = base.path().trim_end_matches('/');
    base.set_path(&format!(
        "{base_path}/{prefix}/{}",
        path.trim_start_matches('/')
    ));
    Ok(base)
}

fn child_listing_is_inaccessible(status: StatusCode) -> bool {
    matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

fn web_url(base_url: &str, path: &str) -> Result<Url> {
    let mut base = Url::parse(base_url)?;
    let base_path = base.path().trim_end_matches('/');
    base.set_path(&format!("{base_path}/{}", path.trim_start_matches('/')));
    Ok(base)
}

fn confluence_link_url(base_url: &str, link: &str) -> Result<Url> {
    let base = Url::parse(base_url)?;
    let url = if let Ok(url) = Url::parse(link) {
        url
    } else {
        let mut join_base = base.clone();
        let join_base_path = format!("{}/", join_base.path().trim_end_matches('/'));
        join_base.set_path(&join_base_path);
        join_base.set_query(None);
        join_base.set_fragment(None);
        let base_path = base.path().trim_end_matches('/');
        let relative_link = if link.starts_with('/')
            && !base_path.is_empty()
            && !path_stays_under_base(base.path(), link.split('?').next().unwrap_or(link))
        {
            format!("{base_path}/{}", link.trim_start_matches('/'))
        } else {
            link.to_string()
        };
        join_base.join(&relative_link)?
    };
    if !is_within_confluence_base(&base, &url) {
        anyhow::bail!("Confluence pagination link must stay under base URL '{base_url}': {url}");
    }
    Ok(url)
}

fn attachment_download_request(page: &Page, attachment: &PageAttachment) -> Result<(Url, String)> {
    if let Some(path) = attachment
        .download_path
        .as_deref()
        .filter(|path| !path.is_empty())
    {
        if let Ok(url) = Url::parse(path) {
            if !is_within_confluence_base(&Url::parse(&page.base_url)?, &url) {
                anyhow::bail!(
                    "attachment download URL for '{}' must stay under Confluence base URL '{}': {url}",
                    attachment.title,
                    page.base_url
                );
            }
            return Ok((url, page.base_url.clone()));
        }

        let url = Url::parse(&join_web_url(&page.base_url, path))
            .with_context(|| format!("invalid attachment download path '{path}'"))?;
        if !is_within_confluence_base(&Url::parse(&page.base_url)?, &url) {
            anyhow::bail!(
                "attachment download URL for '{}' must stay under Confluence base URL '{}': {url}",
                attachment.title,
                page.base_url
            );
        }
        return Ok((url, page.base_url.clone()));
    }

    let mut url = Url::parse(&page.base_url)?;
    url.path_segments_mut()
        .map_err(|()| anyhow::anyhow!("base URL cannot be used for attachment downloads"))?
        .extend(["download", "attachments", &page.id, &attachment.title]);
    url.query_pairs_mut().append_pair("api", "v2");
    Ok((url, page.base_url.clone()))
}

fn is_same_origin(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme()
        && left.host_str() == right.host_str()
        && left.port_or_known_default() == right.port_or_known_default()
}

fn is_within_confluence_base(base: &Url, candidate: &Url) -> bool {
    is_same_origin(base, candidate) && path_stays_under_base(base.path(), candidate.path())
}

fn path_stays_under_base(base_path: &str, candidate_path: &str) -> bool {
    let base_path = base_path.trim_matches('/');
    if base_path.is_empty() {
        return true;
    }
    let candidate_path = candidate_path.trim_matches('/');
    candidate_path == base_path
        || candidate_path
            .strip_prefix(base_path)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

fn is_cloud_base_url(base_url: &str) -> bool {
    Url::parse(base_url).is_ok_and(|url| is_cloud_url(&url))
}

fn is_cloud_url(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host.ends_with(".atlassian.net"))
        || url.path().contains("/ex/confluence/")
}

fn join_web_url(base_url: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }
}

#[derive(Debug, Deserialize)]
struct ListResponse<T> {
    results: Vec<T>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(
        default,
        rename = "_links",
        deserialize_with = "deserialize_optional_links"
    )]
    links: Option<Links>,
}

#[derive(Debug, Deserialize)]
struct PageIdResponse {
    id: String,
}

impl<T> ListResponse<T> {
    fn may_continue(&self) -> bool {
        self.links
            .as_ref()
            .and_then(|links| links.next.as_deref())
            .is_some_and(|next| !next.is_empty())
            || self
                .limit
                .is_some_and(|limit| limit > 0 && self.results.len() >= limit)
    }
}

#[derive(Debug, Deserialize)]
struct ContentResponse {
    id: String,
    title: String,
    #[serde(default, rename = "type")]
    content_type: Option<String>,
    #[serde(default)]
    space: Option<Space>,
    #[serde(default)]
    body: Option<Body>,
    #[serde(default)]
    version: Option<Version>,
    #[serde(default)]
    history: Option<History>,
    #[serde(default)]
    ancestors: Vec<Ancestor>,
    #[serde(default)]
    children: Option<ContentChildren>,
    #[serde(
        default,
        rename = "_links",
        deserialize_with = "deserialize_optional_links"
    )]
    links: Option<Links>,
}

#[derive(Debug, Deserialize)]
struct Space {
    key: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Body {
    #[serde(default)]
    storage: Option<BodyRepresentation>,
    #[serde(default)]
    view: Option<BodyRepresentation>,
    #[serde(default)]
    export_view: Option<BodyRepresentation>,
    #[serde(default)]
    editor2: Option<BodyRepresentation>,
}

#[derive(Debug, Deserialize)]
struct BodyRepresentation {
    value: String,
}

#[derive(Debug, Deserialize)]
struct Version {
    number: u64,
    #[serde(default)]
    when: Option<String>,
    #[serde(default)]
    by: VersionUser,
}

#[derive(Debug, Default, Deserialize)]
struct VersionUser {
    #[serde(default, rename = "displayName")]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct History {
    #[serde(default)]
    created: Option<String>,
    #[serde(default, rename = "createdBy")]
    created_by: VersionUser,
}

#[derive(Debug, Deserialize)]
struct Ancestor {
    title: String,
}

#[derive(Debug, Deserialize)]
struct ContentChildren {
    #[serde(default)]
    attachment: Option<ListResponse<AttachmentResponse>>,
}

#[derive(Debug, Deserialize)]
struct AttachmentResponse {
    id: String,
    title: String,
    #[serde(default)]
    version: Option<Version>,
    #[serde(default)]
    metadata: Option<AttachmentMetadata>,
    #[serde(default)]
    extensions: Option<AttachmentExtensions>,
    #[serde(
        default,
        rename = "_links",
        deserialize_with = "deserialize_optional_links"
    )]
    links: Option<Links>,
}

#[derive(Debug, Deserialize)]
struct AttachmentV2Response {
    id: String,
    title: String,
    #[serde(default)]
    version: Option<Version>,
    #[serde(default, rename = "mediaType")]
    media_type: Option<String>,
    #[serde(default)]
    comment: Option<String>,
    #[serde(default, rename = "fileId")]
    file_id: Option<String>,
    #[serde(default, rename = "downloadLink")]
    download_link: Option<String>,
    #[serde(
        default,
        rename = "_links",
        deserialize_with = "deserialize_optional_links"
    )]
    links: Option<Links>,
}

#[derive(Debug, Deserialize)]
struct AttachmentMetadata {
    #[serde(default, rename = "mediaType")]
    media_type: Option<String>,
    #[serde(default)]
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AttachmentExtensions {
    #[serde(default, rename = "fileId")]
    file_id: Option<String>,
    #[serde(default, rename = "mediaType")]
    media_type: Option<String>,
    #[serde(default)]
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CommentResponse {
    id: String,
    #[serde(default)]
    extensions: CommentExtensions,
    #[serde(default)]
    body: Option<CommentBody>,
    #[serde(default)]
    history: CommentHistory,
}

impl CommentResponse {
    fn is_open(&self) -> bool {
        self.extensions
            .resolution
            .as_ref()
            .and_then(|resolution| resolution.status.as_deref())
            .unwrap_or("open")
            == "open"
    }
}

#[derive(Debug, Default, Deserialize)]
struct CommentExtensions {
    #[serde(default, rename = "inlineProperties")]
    inline_properties: Option<CommentInlineProperties>,
    #[serde(default)]
    resolution: Option<CommentResolution>,
}

#[derive(Debug, Deserialize)]
struct CommentInlineProperties {
    #[serde(default, rename = "markerRef")]
    marker_ref: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CommentResolution {
    #[serde(default)]
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CommentBody {
    #[serde(default)]
    view: Option<BodyRepresentation>,
}

#[derive(Debug, Default, Deserialize)]
struct CommentHistory {
    #[serde(default, rename = "createdBy")]
    created_by: VersionUser,
    #[serde(default, rename = "createdDate")]
    created_date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Links {
    base: Option<String>,
    webui: Option<String>,
    tinyui: Option<String>,
    download: Option<String>,
    next: Option<String>,
}

fn deserialize_optional_links<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Links>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        Some(value @ serde_json::Value::Object(_)) => serde_json::from_value(value)
            .map(Some)
            .map_err(serde::de::Error::custom),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ConfluenceRef, Page, PageAttachment, PageMetadata, attachment_download_request,
        confluence_link_url,
    };

    #[test]
    fn parses_cloud_page_url() {
        let reference = ConfluenceRef::parse(
            "https://company.atlassian.net/wiki/spaces/KEY/pages/123/Page+Title",
        )
        .unwrap();

        assert_eq!(reference.base_url, "https://company.atlassian.net");
        assert_eq!(reference.space_key.as_deref(), Some("KEY"));
        assert_eq!(reference.page_id.as_deref(), Some("123"));
        assert_eq!(reference.page_title.as_deref(), Some("Page Title"));
    }

    #[test]
    fn parses_server_context_space_url() {
        let reference =
            ConfluenceRef::parse("https://wiki.example.test/confluence/display/ABC/Home").unwrap();

        assert_eq!(reference.base_url, "https://wiki.example.test/confluence");
        assert_eq!(reference.space_key.as_deref(), Some("ABC"));
        assert_eq!(reference.page_title.as_deref(), Some("Home"));
    }

    #[test]
    fn attachment_download_request_rejects_absolute_url_outside_context_path() {
        let page = Page {
            id: "347766919".to_string(),
            title: "Test Page".to_string(),
            space_key: "TS".to_string(),
            space_name: "Team Space".to_string(),
            page_type: "page".to_string(),
            html: String::new(),
            body_storage: String::new(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://wiki.example.test/confluence".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
            attachments: Vec::new(),
        };
        let attachment = PageAttachment {
            id: "88888".to_string(),
            file_id: "video-guid".to_string(),
            title: "Video.mp4".to_string(),
            version: None,
            media_type: "video/mp4".to_string(),
            comment: String::new(),
            download_path: Some(
                "https://wiki.example.test/jira/download/attachments/347766919/Video.mp4"
                    .to_string(),
            ),
        };

        let error = attachment_download_request(&page, &attachment).expect_err("reject URL");

        assert!(
            error
                .to_string()
                .contains("must stay under Confluence base URL"),
            "{error:#}"
        );
    }

    #[test]
    fn attachment_download_request_allows_absolute_url_inside_context_path() {
        let page = Page {
            id: "347766919".to_string(),
            title: "Test Page".to_string(),
            space_key: "TS".to_string(),
            space_name: "Team Space".to_string(),
            page_type: "page".to_string(),
            html: String::new(),
            body_storage: String::new(),
            body_export: String::new(),
            editor2: String::new(),
            base_url: "https://wiki.example.test/confluence".to_string(),
            web_url: None,
            tiny_url: None,
            version: None,
            metadata: PageMetadata::default(),
            ancestors: Vec::new(),
            attachments: Vec::new(),
        };
        let attachment = PageAttachment {
            id: "88888".to_string(),
            file_id: "video-guid".to_string(),
            title: "Video.mp4".to_string(),
            version: None,
            media_type: "video/mp4".to_string(),
            comment: String::new(),
            download_path: Some(
                "https://wiki.example.test/confluence/download/attachments/347766919/Video.mp4"
                    .to_string(),
            ),
        };

        let (download_url, auth_base_url) =
            attachment_download_request(&page, &attachment).expect("build request");

        assert_eq!(
            download_url.as_str(),
            "https://wiki.example.test/confluence/download/attachments/347766919/Video.mp4"
        );
        assert_eq!(auth_base_url, "https://wiki.example.test/confluence");
    }

    #[test]
    fn confluence_link_url_preserves_base_context_for_root_relative_api_links() {
        let next = confluence_link_url(
            "https://wiki.example.test/confluence",
            "/rest/api/content/123/child/comment?start=50&limit=50",
        )
        .expect("resolve next link");

        assert_eq!(
            next.as_str(),
            "https://wiki.example.test/confluence/rest/api/content/123/child/comment?start=50&limit=50"
        );
    }
}
