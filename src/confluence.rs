use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::{Client, RequestBuilder};
use serde::Deserialize;
use url::Url;

use crate::config::{ApiDetails, AppConfig, credential_for};

const PAGE_EXPAND: &str = "body.storage,version,space,ancestors";

#[derive(Debug, Clone)]
pub struct ConfluenceClient {
    http: Client,
    config: AppConfig,
}

impl ConfluenceClient {
    /// Create a Confluence API client from app configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when the HTTP client cannot be constructed.
    pub fn new(config: AppConfig) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(config.connection_config.timeout))
            .danger_accept_invalid_certs(!config.connection_config.verify_ssl)
            .user_agent(format!(
                "confluence-to-markdown/{}",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .context("failed to create HTTP client")?;
        Ok(Self { http, config })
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

    /// Fetch pages from every current global space in a Confluence organization.
    ///
    /// # Errors
    ///
    /// Returns an error when the base URL cannot be parsed or a Confluence API request fails.
    pub async fn pages_in_organization(&self, base_url: &str) -> Result<Vec<Page>> {
        let base_url = normalize_base_url(base_url)?;
        let spaces = self.spaces(&base_url).await?;
        let mut pages = Vec::new();
        for space in spaces {
            pages.extend(self.pages_in_space(&base_url, &space.key).await?);
        }
        Ok(pages)
    }

    async fn page_by_id(&self, base_url: &str, page_id: &str) -> Result<Page> {
        let url = api_url(base_url, &format!("/content/{page_id}"))?;
        let response = self
            .request(
                base_url,
                self.http.get(url).query(&[("expand", PAGE_EXPAND)]),
            )
            .send()
            .await?
            .error_for_status()?
            .json::<ContentResponse>()
            .await?;
        Ok(Page::from_response(base_url, response))
    }

    async fn page_by_title(&self, base_url: &str, space_key: &str, title: &str) -> Result<Page> {
        let url = api_url(base_url, "/content")?;
        let response = self
            .request(
                base_url,
                self.http.get(url).query(&[
                    ("spaceKey", space_key),
                    ("title", title),
                    ("type", "page"),
                    ("expand", PAGE_EXPAND),
                ]),
            )
            .send()
            .await?
            .error_for_status()?
            .json::<ListResponse<ContentResponse>>()
            .await?;
        response
            .results
            .into_iter()
            .next()
            .map(|page| Page::from_response(base_url, page))
            .with_context(|| format!("page '{title}' not found in space '{space_key}'"))
    }

    async fn descendants(&self, base_url: &str, page_id: &str) -> Result<Vec<Page>> {
        let path = format!("/content/{page_id}/descendant/page");
        self.paginated_pages(base_url, &path, &[("expand", PAGE_EXPAND)])
            .await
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
        )
        .await
    }

    async fn spaces(&self, base_url: &str) -> Result<Vec<Space>> {
        let mut start = 0_u64;
        let mut spaces = Vec::new();
        loop {
            let url = api_url(base_url, "/space")?;
            let page = self
                .request(
                    base_url,
                    self.http.get(url).query(&[
                        ("type", "global"),
                        ("status", "current"),
                        ("limit", "100"),
                        ("start", &start.to_string()),
                    ]),
                )
                .send()
                .await?
                .error_for_status()?
                .json::<ListResponse<Space>>()
                .await?;
            let count = page.results.len();
            spaces.extend(page.results);
            if count < 100 {
                break;
            }
            start += 100;
        }
        Ok(spaces)
    }

    async fn paginated_pages(
        &self,
        base_url: &str,
        path: &str,
        query: &[(&str, &str)],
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
            let page = self
                .request(base_url, request)
                .send()
                .await?
                .error_for_status()?
                .json::<ListResponse<ContentResponse>>()
                .await?;
            let count = page.results.len();
            for response in page.results {
                pages.push(Page::from_response(base_url, response));
            }
            if count < 100 {
                break;
            }
            start += 100;
        }
        Ok(pages)
    }

    fn request(&self, base_url: &str, request: RequestBuilder) -> RequestBuilder {
        match credential_for(&self.config.auth, base_url) {
            Some(ApiDetails { pat, .. }) if !pat.is_empty() => request.bearer_auth(pat),
            Some(ApiDetails {
                username,
                api_token,
                ..
            }) if !username.is_empty() && !api_token.is_empty() => {
                request.basic_auth(username, Some(api_token))
            }
            _ => request,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub space_key: String,
    pub html: String,
    pub base_url: String,
    pub web_url: Option<String>,
    pub version: Option<u64>,
    pub ancestors: Vec<String>,
}

impl Page {
    fn from_response(base_url: &str, response: ContentResponse) -> Self {
        let id = response.id;
        let title = response.title;
        let space_key = response
            .space
            .map_or_else(|| "UNKNOWN".to_string(), |space| space.key);
        let html = response
            .body
            .map_or_else(String::new, |body| body.storage.value);
        let web_url = response
            .links
            .and_then(|links| links.webui)
            .map(|path| join_web_url(base_url, &path));
        let version = response.version.map(|version| version.number);
        let ancestors = response
            .ancestors
            .into_iter()
            .map(|ancestor| ancestor.title)
            .collect();
        Self {
            id,
            title,
            space_key,
            html,
            base_url: base_url.to_string(),
            web_url,
            version,
            ancestors,
        }
    }
}

#[derive(Debug, Clone)]
struct ConfluenceRef {
    base_url: String,
    space_key: Option<String>,
    page_id: Option<String>,
    page_title: Option<String>,
}

impl ConfluenceRef {
    fn parse(raw_url: &str) -> Result<Self> {
        let url = Url::parse(raw_url).with_context(|| format!("invalid URL '{raw_url}'"))?;
        let base_url = extract_base_url(&url);
        let query_page_id = url
            .query_pairs()
            .find_map(|(key, value)| (key == "pageId").then(|| value.into_owned()));

        let mut segments = path_segments_after_base(&url);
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
                page_id = page_id.or_else(|| segments.get(index + 3).cloned());
                page_title = segments.get(index + 4).cloned();
            }
        } else if segments.first().is_some_and(|segment| segment == "display") {
            space_key = segments.get(1).cloned();
            page_title = segments.get(2).cloned();
        } else if !segments.is_empty() {
            space_key = segments.first().cloned();
            page_title = segments.get(1).cloned();
        }

        Ok(Self {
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

fn normalize_base_url(raw_url: &str) -> Result<String> {
    let url = Url::parse(raw_url).with_context(|| format!("invalid URL '{raw_url}'"))?;
    Ok(extract_base_url(&url))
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
    let context = segments
        .iter()
        .take_while(|segment| !route_segments.contains(&segment.as_str()))
        .cloned()
        .collect::<Vec<_>>();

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
    while segments
        .first()
        .is_some_and(|segment| !route_segments.contains(&segment.as_str()))
    {
        segments.remove(0);
    }
    segments
}

fn decode_segment(segment: &str) -> String {
    segment.replace('+', " ")
}

fn api_url(base_url: &str, path: &str) -> Result<Url> {
    let mut base = Url::parse(base_url)?;
    let prefix = if base.path().contains("/ex/confluence/") {
        "/wiki/rest/api"
    } else {
        "/rest/api"
    };
    base.set_path(&format!("{prefix}/{}", path.trim_start_matches('/')));
    Ok(base)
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
}

#[derive(Debug, Deserialize)]
struct ContentResponse {
    id: String,
    title: String,
    #[serde(default)]
    space: Option<Space>,
    #[serde(default)]
    body: Option<Body>,
    #[serde(default)]
    version: Option<Version>,
    #[serde(default)]
    ancestors: Vec<Ancestor>,
    #[serde(default, rename = "_links")]
    links: Option<Links>,
}

#[derive(Debug, Deserialize)]
struct Space {
    key: String,
}

#[derive(Debug, Deserialize)]
struct Body {
    storage: Storage,
}

#[derive(Debug, Deserialize)]
struct Storage {
    value: String,
}

#[derive(Debug, Deserialize)]
struct Version {
    number: u64,
}

#[derive(Debug, Deserialize)]
struct Ancestor {
    title: String,
}

#[derive(Debug, Deserialize)]
struct Links {
    webui: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::ConfluenceRef;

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
}
