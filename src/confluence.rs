use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::{Client, RequestBuilder};
use serde::Deserialize;
use url::Url;

use crate::config::{ApiDetails, AppConfig, credential_for};

const PAGE_EXPAND: &str =
    "body.storage,body.view,body.export_view,body.editor2,version,history,space,ancestors";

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
        Ok(Page::from_response(base_url, response))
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
                .prepare_request(base_url, request)
                .await?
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
}

#[derive(Debug, Clone, Default)]
pub struct PageMetadata {
    pub created: Option<String>,
    pub created_by: Option<String>,
    pub last_modified: Option<String>,
    pub last_modified_by: Option<String>,
}

impl Page {
    fn from_response(base_url: &str, response: ContentResponse) -> Self {
        let id = response.id;
        let title = response.title;
        let page_type = response.content_type.unwrap_or_default();
        let space_key = response
            .space
            .map_or_else(|| "UNKNOWN".to_string(), |space| space.key);
        let (html, body_storage, body_export, editor2) = response.body.map_or_else(
            || (String::new(), String::new(), String::new(), String::new()),
            |body| {
                let body_storage = body
                    .storage
                    .map_or_else(String::new, |storage| storage.value);
                let html = body
                    .view
                    .map_or_else(|| body_storage.clone(), |view| view.value);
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
        Self {
            id,
            title,
            space_key,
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
        }
    }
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

fn web_url(base_url: &str, path: &str) -> Result<Url> {
    let mut base = Url::parse(base_url)?;
    let base_path = base.path().trim_end_matches('/');
    base.set_path(&format!("{base_path}/{}", path.trim_start_matches('/')));
    Ok(base)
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
struct Links {
    base: Option<String>,
    webui: Option<String>,
    tinyui: Option<String>,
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
