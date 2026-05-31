use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Clone, Debug, Default)]
pub struct CliOverrides {
    pub output_path: Option<PathBuf>,
    pub username: Option<String>,
    pub api_token: Option<String>,
    pub pat: Option<String>,
    pub session_login: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct AppConfig {
    #[serde(default)]
    pub export: ExportConfig,
    #[serde(default)]
    pub connection_config: ConnectionConfig,
    #[serde(default)]
    pub auth: AuthConfig,
}

impl AppConfig {
    #[must_use]
    pub fn with_overrides(&self, overrides: &CliOverrides) -> Self {
        let mut config = self.clone();
        if let Some(path) = &overrides.output_path {
            config.export.output_path.clone_from(path);
        }
        if overrides.username.is_some()
            || overrides.api_token.is_some()
            || overrides.pat.is_some()
            || overrides.session_login.is_some()
        {
            let mut details = config.auth.default_confluence.clone().unwrap_or_default();
            if let Some(username) = &overrides.username {
                details.username.clone_from(username);
            }
            if let Some(api_token) = &overrides.api_token {
                details.api_token.clone_from(api_token);
            }
            if let Some(pat) = &overrides.pat {
                details.pat.clone_from(pat);
            }
            if let Some(session_login) = overrides.session_login {
                details.session_login = session_login;
            }
            config.auth.default_confluence = Some(details);
        }
        config
    }

    /// Apply supported `CME_` environment overrides without mutating stored configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when an environment value cannot be parsed as the target type.
    pub fn with_env_overrides(&self) -> Result<Self> {
        self.with_env_vars(|key| std::env::var(key).ok())
    }

    fn with_env_vars(&self, get: impl Fn(&str) -> Option<String>) -> Result<Self> {
        let mut config = self.clone();
        apply_env_vars(&mut config, get)?;
        Ok(config)
    }

    /// Read a configuration value by dotted key.
    ///
    /// # Errors
    ///
    /// Returns an error when serialization fails or the key is not present.
    pub fn get(&self, key: &str) -> Result<Value> {
        let value = serde_json::to_value(self)?;
        dotted_get(&value, key)
            .cloned()
            .with_context(|| format!("configuration key '{key}' not found; try `ctm config list`"))
    }

    /// Serialize configuration for display with credential values redacted.
    ///
    /// # Errors
    ///
    /// Returns an error when the configuration cannot be serialized.
    pub fn redacted_value(&self) -> Result<Value> {
        let mut value = serde_json::to_value(self)?;
        redact(&mut value);
        Ok(value)
    }
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Serialize)]
pub struct ExportConfig {
    #[serde(default)]
    pub output_path: PathBuf,
    #[serde(default = "default_page_path")]
    pub page_path: String,
    #[serde(default = "default_true")]
    pub include_document_title: bool,
    #[serde(default = "default_log_level")]
    pub log_level: String,
    #[serde(default = "default_true")]
    pub skip_unchanged: bool,
    #[serde(default)]
    pub save_log_to_file: bool,
    #[serde(default = "default_attachments_export")]
    pub attachments_export: String,
    #[serde(default = "default_comments_export")]
    pub comments_export: String,
    #[serde(default = "default_confluence_url_in_frontmatter")]
    pub confluence_url_in_frontmatter: String,
    #[serde(default)]
    pub page_metadata_in_frontmatter: bool,
    #[serde(default)]
    pub image_captions: bool,
    #[serde(default = "default_page_properties_format")]
    pub page_properties_format: String,
    #[serde(default = "default_page_properties_report_format")]
    pub page_properties_report_format: String,
    #[serde(default = "default_filename_length")]
    pub filename_length: u64,
    #[serde(default = "default_link_href")]
    pub page_href: String,
    #[serde(default = "default_link_href")]
    pub attachment_href: String,
    #[serde(default = "default_true")]
    pub cleanup_stale: bool,
    #[serde(default = "default_true")]
    pub enable_jira_enrichment: bool,
    #[serde(default = "default_lockfile_name")]
    pub lockfile_name: String,
    #[serde(default = "default_existence_check_batch_size")]
    pub existence_check_batch_size: u64,
    #[serde(default = "default_attachment_path")]
    pub attachment_path: String,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            output_path: PathBuf::from("."),
            page_path: default_page_path(),
            include_document_title: true,
            log_level: default_log_level(),
            skip_unchanged: true,
            save_log_to_file: false,
            attachments_export: default_attachments_export(),
            comments_export: default_comments_export(),
            confluence_url_in_frontmatter: default_confluence_url_in_frontmatter(),
            page_metadata_in_frontmatter: false,
            image_captions: false,
            page_properties_format: default_page_properties_format(),
            page_properties_report_format: default_page_properties_report_format(),
            filename_length: default_filename_length(),
            page_href: default_link_href(),
            attachment_href: default_link_href(),
            cleanup_stale: true,
            enable_jira_enrichment: true,
            lockfile_name: default_lockfile_name(),
            existence_check_batch_size: default_existence_check_batch_size(),
            attachment_path: default_attachment_path(),
        }
    }
}

impl<'de> Deserialize<'de> for ExportConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawExportConfig::deserialize(deserializer)?;
        raw.into_config().map_err(serde::de::Error::custom)
    }
}

#[derive(Default, Deserialize)]
struct RawExportConfig {
    output_path: Option<PathBuf>,
    page_path: Option<String>,
    include_document_title: Option<bool>,
    log_level: Option<String>,
    skip_unchanged: Option<bool>,
    save_log_to_file: Option<bool>,
    attachments_export: Option<String>,
    attachment_export_all: Option<bool>,
    comments_export: Option<String>,
    inline_comments: Option<bool>,
    confluence_url_in_frontmatter: Option<String>,
    page_metadata_in_frontmatter: Option<bool>,
    image_captions: Option<bool>,
    page_properties_format: Option<String>,
    page_properties_report_format: Option<String>,
    page_properties_as_front_matter: Option<bool>,
    filename_length: Option<u64>,
    page_href: Option<String>,
    attachment_href: Option<String>,
    cleanup_stale: Option<bool>,
    enable_jira_enrichment: Option<bool>,
    lockfile_name: Option<String>,
    existence_check_batch_size: Option<u64>,
    attachment_path: Option<String>,
}

impl RawExportConfig {
    fn into_config(self) -> std::result::Result<ExportConfig, String> {
        let attachments_export =
            self.attachments_export
                .unwrap_or_else(|| match self.attachment_export_all {
                    Some(true) => "all".to_string(),
                    Some(false) | None => default_attachments_export(),
                });
        let comments_export = self
            .comments_export
            .unwrap_or_else(|| match self.inline_comments {
                Some(true) => "inline".to_string(),
                Some(false) | None => default_comments_export(),
            });
        let attachment_path = normalize_attachment_path(
            &self.attachment_path.unwrap_or_else(default_attachment_path),
        );
        let page_properties_format = if let Some(value) = self.page_properties_format {
            normalized_page_properties_format(&value)
                .map(str::to_string)
                .ok_or_else(|| page_properties_format_error(&value))?
        } else {
            match self.page_properties_as_front_matter {
                Some(true) => "frontmatter".to_string(),
                Some(false) => "table".to_string(),
                None => default_page_properties_format(),
            }
        };

        Ok(ExportConfig {
            output_path: self.output_path.unwrap_or_else(|| PathBuf::from(".")),
            page_path: self.page_path.unwrap_or_else(default_page_path),
            include_document_title: self.include_document_title.unwrap_or(true),
            log_level: self.log_level.unwrap_or_else(default_log_level),
            skip_unchanged: self.skip_unchanged.unwrap_or(true),
            save_log_to_file: self.save_log_to_file.unwrap_or(false),
            attachments_export,
            comments_export,
            confluence_url_in_frontmatter: self
                .confluence_url_in_frontmatter
                .unwrap_or_else(default_confluence_url_in_frontmatter),
            page_metadata_in_frontmatter: self.page_metadata_in_frontmatter.unwrap_or(false),
            image_captions: self.image_captions.unwrap_or(false),
            page_properties_format,
            page_properties_report_format: self
                .page_properties_report_format
                .map(|value| {
                    normalized_page_properties_report_format(&value)
                        .map(str::to_string)
                        .ok_or_else(|| page_properties_report_format_error(&value))
                })
                .transpose()?
                .unwrap_or_else(default_page_properties_report_format),
            filename_length: self.filename_length.unwrap_or_else(default_filename_length),
            page_href: self.page_href.unwrap_or_else(default_link_href),
            attachment_href: self.attachment_href.unwrap_or_else(default_link_href),
            cleanup_stale: self.cleanup_stale.unwrap_or(true),
            enable_jira_enrichment: self.enable_jira_enrichment.unwrap_or(true),
            lockfile_name: self.lockfile_name.unwrap_or_else(default_lockfile_name),
            existence_check_batch_size: self
                .existence_check_batch_size
                .unwrap_or_else(default_existence_check_batch_size),
            attachment_path,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConnectionConfig {
    #[serde(default = "default_true")]
    pub verify_ssl: bool,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default = "default_max_workers")]
    pub max_workers: u64,
    #[serde(default = "default_true")]
    pub use_v2_api: bool,
    #[serde(default = "default_true")]
    pub backoff_and_retry: bool,
    #[serde(default = "default_max_backoff_seconds")]
    pub max_backoff_seconds: u64,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            verify_ssl: true,
            timeout: default_timeout(),
            max_workers: default_max_workers(),
            use_v2_api: true,
            backoff_and_retry: true,
            max_backoff_seconds: default_max_backoff_seconds(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct AuthConfig {
    #[serde(default)]
    pub confluence: HashMap<String, ApiDetails>,
    #[serde(default)]
    pub default_confluence: Option<ApiDetails>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ApiDetails {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub api_token: String,
    #[serde(default)]
    pub pat: String,
    #[serde(default)]
    pub session_login: bool,
}

impl ApiDetails {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.username.is_empty()
            && self.api_token.is_empty()
            && self.pat.is_empty()
            && !self.session_login
    }
}

#[derive(Debug)]
pub struct ConfigStore {
    path: PathBuf,
    config: AppConfig,
}

impl ConfigStore {
    /// Load configuration from an explicit path, `CME_CONFIG_PATH`, or the platform config dir.
    ///
    /// # Errors
    ///
    /// Returns an error when the config path cannot be determined, when the file cannot be read,
    /// or when the JSON content is invalid.
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let path = Self::path_for(path)?;
        let config = if path.exists() {
            let text = fs::read_to_string(&path)
                .with_context(|| format!("failed to read config {}", path.display()))?;
            if text.trim().is_empty() {
                AppConfig::default()
            } else {
                match serde_json::from_str::<AppConfig>(&text) {
                    Ok(config) => config,
                    Err(_) if serde_json::from_str::<Value>(&text).is_err() => AppConfig::default(),
                    Err(error) => {
                        return Err(error)
                            .with_context(|| format!("failed to parse config {}", path.display()));
                    }
                }
            }
        } else {
            AppConfig::default()
        };
        Ok(Self { path, config })
    }

    /// Resolve the config path without reading or parsing the file.
    ///
    /// # Errors
    ///
    /// Returns an error when the platform config directory cannot be determined.
    pub fn path_for(path: Option<&Path>) -> Result<PathBuf> {
        config_path(path)
    }

    #[must_use]
    pub const fn config(&self) -> &AppConfig {
        &self.config
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        self.path.as_path()
    }

    /// Persist configuration to disk.
    ///
    /// # Errors
    ///
    /// Returns an error when the parent directory or config file cannot be written.
    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let json = serde_json::to_string_pretty(&self.config)?;
        fs::write(&self.path, format!("{json}\n"))
            .with_context(|| format!("failed to write config {}", self.path.display()))?;
        Ok(())
    }

    /// Read a configuration value by dotted key.
    ///
    /// # Errors
    ///
    /// Returns an error when serialization fails or the key is not present.
    pub fn get(&self, key: &str) -> Result<Value> {
        self.config.get(key)
    }

    /// Set one `key=value` assignment.
    ///
    /// # Errors
    ///
    /// Returns an error when the assignment is malformed or the key/value type is unsupported.
    pub fn set_key_value(&mut self, item: &str) -> Result<()> {
        let (key, raw_value) = item
            .split_once('=')
            .with_context(|| format!("invalid config assignment '{item}': expected key=value"))?;
        let value = parse_value(raw_value);
        self.set(key, value)
    }

    /// Set a configuration value by dotted key.
    ///
    /// # Errors
    ///
    /// Returns an error when the key is unsupported or the value has the wrong type.
    pub fn set(&mut self, key: &str, value: Value) -> Result<()> {
        match key {
            "export.output_path" => {
                self.config.export.output_path = PathBuf::from(as_string(value, key)?);
            }
            "export.page_path" => self.config.export.page_path = as_string(value, key)?,
            "export.include_document_title" => {
                self.config.export.include_document_title = as_bool(value, key)?;
            }
            "export.log_level" => {
                self.config.export.log_level = validate_log_level(&as_string(value, key)?)?;
            }
            "export.skip_unchanged" => self.config.export.skip_unchanged = as_bool(value, key)?,
            "export.save_log_to_file" => {
                self.config.export.save_log_to_file = as_bool(value, key)?;
            }
            "export.attachments_export" => {
                self.config.export.attachments_export = as_string(value, key)?;
            }
            "export.comments_export" => self.config.export.comments_export = as_string(value, key)?,
            "export.confluence_url_in_frontmatter" => {
                self.config.export.confluence_url_in_frontmatter = as_string(value, key)?;
            }
            "export.page_metadata_in_frontmatter" => {
                self.config.export.page_metadata_in_frontmatter = as_bool(value, key)?;
            }
            "export.image_captions" => {
                self.config.export.image_captions = as_bool(value, key)?;
            }
            "export.page_properties_format" => {
                self.config.export.page_properties_format =
                    validate_page_properties_format(&as_string(value, key)?)?;
            }
            "export.page_properties_report_format" => {
                self.config.export.page_properties_report_format =
                    validate_page_properties_report_format(&as_string(value, key)?)?;
            }
            "export.filename_length" => self.config.export.filename_length = as_u64(value, key)?,
            "export.page_href" => self.config.export.page_href = as_string(value, key)?,
            "export.attachment_href" => self.config.export.attachment_href = as_string(value, key)?,
            "export.cleanup_stale" => self.config.export.cleanup_stale = as_bool(value, key)?,
            "export.enable_jira_enrichment" => {
                self.config.export.enable_jira_enrichment = as_bool(value, key)?;
            }
            "export.lockfile_name" => self.config.export.lockfile_name = as_string(value, key)?,
            "export.existence_check_batch_size" => {
                self.config.export.existence_check_batch_size = as_u64(value, key)?;
            }
            "export.attachment_path" => {
                self.config.export.attachment_path =
                    normalize_attachment_path(&as_string(value, key)?);
            }
            "connection_config.verify_ssl" => {
                self.config.connection_config.verify_ssl = as_bool(value, key)?;
            }
            "connection_config.timeout" => {
                self.config.connection_config.timeout = as_u64(value, key)?;
            }
            "connection_config.max_workers" => {
                self.config.connection_config.max_workers = as_u64(value, key)?;
            }
            "connection_config.use_v2_api" => {
                self.config.connection_config.use_v2_api = as_bool(value, key)?;
            }
            "connection_config.backoff_and_retry" => {
                self.config.connection_config.backoff_and_retry = as_bool(value, key)?;
            }
            "connection_config.max_backoff_seconds" => {
                self.config.connection_config.max_backoff_seconds = as_u64(value, key)?;
            }
            key if key.starts_with("auth.confluence.") => {
                set_auth_key(&mut self.config.auth, key, value)?;
            }
            other => anyhow::bail!("unsupported configuration key '{other}'"),
        }
        Ok(())
    }

    /// Reset the full config or a supported top-level section.
    ///
    /// # Errors
    ///
    /// Returns an error when a non-resettable key is requested.
    pub fn reset(&mut self, key: Option<&str>) -> Result<()> {
        match key {
            None => self.config = AppConfig::default(),
            Some("export") => self.config.export = ExportConfig::default(),
            Some("connection_config") => {
                self.config.connection_config = ConnectionConfig::default();
            }
            Some("auth") => self.config.auth = AuthConfig::default(),
            Some(other) => anyhow::bail!("unsupported reset key '{other}'"),
        }
        Ok(())
    }

    #[must_use]
    pub fn redacted_yaml(&self) -> String {
        let mut value = serde_json::to_value(&self.config).unwrap_or(Value::Null);
        redact(&mut value);
        serde_yaml::to_string(&value).unwrap_or_default()
    }
}

#[must_use]
pub fn credential_for<'a>(auth: &'a AuthConfig, base_url: &str) -> Option<&'a ApiDetails> {
    if let Some(details) = auth.confluence.get(base_url) {
        return Some(details);
    }

    let Ok(base) = Url::parse(base_url) else {
        return auth
            .default_confluence
            .as_ref()
            .filter(|details| !details.is_empty());
    };
    let base_gateway_id = confluence_gateway_id(&base);

    for (key, details) in &auth.confluence {
        if let Ok(url) = Url::parse(key) {
            let stored_gateway_id = confluence_gateway_id(&url);
            if (base_gateway_id.is_some() || stored_gateway_id.is_some())
                && base_gateway_id != stored_gateway_id
            {
                continue;
            }
            if url.host_str() == base.host_str()
                && url.scheme() == base.scheme()
                && url.port_or_known_default() == base.port_or_known_default()
                && stored_path_matches_lookup(&url, &base)
            {
                return Some(details);
            }
        }
    }

    auth.default_confluence
        .as_ref()
        .filter(|details| !details.is_empty())
}

fn confluence_gateway_id(url: &Url) -> Option<String> {
    let segments = url
        .path_segments()
        .map(|parts| parts.map(str::to_string).collect::<Vec<_>>())
        .unwrap_or_default();

    (segments.len() >= 3 && segments[0] == "ex" && segments[1] == "confluence")
        .then(|| segments[2].clone())
}

fn stored_path_matches_lookup(stored: &Url, lookup: &Url) -> bool {
    let stored_path = normalize_url_path(stored.path());
    if stored_path.is_empty() {
        return true;
    }
    let lookup_path = normalize_url_path(lookup.path());
    lookup_path == stored_path
        || lookup_path
            .strip_prefix(&stored_path)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

fn normalize_url_path(path: &str) -> String {
    path.trim_matches('/').to_string()
}

fn set_auth_key(auth: &mut AuthConfig, key: &str, value: Value) -> Result<()> {
    let remainder = key.trim_start_matches("auth.confluence.");
    let (url, field) = remainder.rsplit_once('.').with_context(
                || "auth keys must look like auth.confluence.<base-url>.username/api_token/password/pat/session_login",
    )?;
    let entry = auth.confluence.entry(url.to_string()).or_default();
    match field {
        "username" => entry.username = as_string(value, key)?,
        "api_token" | "password" => entry.api_token = as_string(value, key)?,
        "pat" => entry.pat = as_string(value, key)?,
        "session_login" => entry.session_login = as_bool(value, key)?,
        other => anyhow::bail!("unsupported auth field '{other}'"),
    }
    Ok(())
}

fn config_path(path: Option<&Path>) -> Result<PathBuf> {
    if let Some(path) = path {
        return Ok(path.to_path_buf());
    }
    if let Ok(path) = std::env::var("CME_CONFIG_PATH") {
        return Ok(PathBuf::from(path));
    }
    let dirs = ProjectDirs::from("dev", "alko", "confluence-to-markdown")
        .context("could not determine a config directory")?;
    Ok(dirs.config_dir().join("app_data.json"))
}

fn apply_env_vars(config: &mut AppConfig, get: impl Fn(&str) -> Option<String>) -> Result<()> {
    apply_export_env_vars(&mut config.export, &get)?;
    apply_connection_env_vars(&mut config.connection_config, &get)?;
    apply_auth_env_vars(&mut config.auth, get)?;
    Ok(())
}

fn apply_export_env_vars(
    export: &mut ExportConfig,
    get: impl Fn(&str) -> Option<String>,
) -> Result<()> {
    if let Some(value) = get("CME_EXPORT__OUTPUT_PATH") {
        export.output_path = PathBuf::from(value);
    }
    if let Some(value) = get("CME_EXPORT__LOG_LEVEL") {
        export.log_level = validate_log_level(&value)?;
    } else {
        export.log_level = validate_log_level(&export.log_level)?;
    }
    apply_bool_env(
        &mut export.skip_unchanged,
        "CME_EXPORT__SKIP_UNCHANGED",
        &get,
    )?;
    apply_bool_env(
        &mut export.save_log_to_file,
        "CME_EXPORT__SAVE_LOG_TO_FILE",
        &get,
    )?;
    apply_string_env(
        &mut export.attachments_export,
        "CME_EXPORT__ATTACHMENTS_EXPORT",
        &get,
    );
    apply_string_env(
        &mut export.comments_export,
        "CME_EXPORT__COMMENTS_EXPORT",
        &get,
    );
    apply_string_env(
        &mut export.confluence_url_in_frontmatter,
        "CME_EXPORT__CONFLUENCE_URL_IN_FRONTMATTER",
        &get,
    );
    apply_bool_env(
        &mut export.page_metadata_in_frontmatter,
        "CME_EXPORT__PAGE_METADATA_IN_FRONTMATTER",
        &get,
    )?;
    apply_bool_env(
        &mut export.image_captions,
        "CME_EXPORT__IMAGE_CAPTIONS",
        &get,
    )?;
    if let Some(value) = get("CME_EXPORT__PAGE_PROPERTIES_FORMAT") {
        export.page_properties_format = validate_page_properties_format(&value)?;
    }
    if let Some(value) = get("CME_EXPORT__PAGE_PROPERTIES_REPORT_FORMAT") {
        export.page_properties_report_format = validate_page_properties_report_format(&value)?;
    }
    apply_u64_env(
        &mut export.filename_length,
        "CME_EXPORT__FILENAME_LENGTH",
        &get,
    )?;
    apply_string_env(&mut export.page_href, "CME_EXPORT__PAGE_HREF", &get);
    apply_string_env(
        &mut export.attachment_href,
        "CME_EXPORT__ATTACHMENT_HREF",
        &get,
    );
    apply_bool_env(&mut export.cleanup_stale, "CME_EXPORT__CLEANUP_STALE", &get)?;
    apply_bool_env(
        &mut export.enable_jira_enrichment,
        "CME_EXPORT__ENABLE_JIRA_ENRICHMENT",
        &get,
    )?;
    apply_string_env(&mut export.lockfile_name, "CME_EXPORT__LOCKFILE_NAME", &get);
    apply_u64_env(
        &mut export.existence_check_batch_size,
        "CME_EXPORT__EXISTENCE_CHECK_BATCH_SIZE",
        &get,
    )?;
    if let Some(value) = get("CME_EXPORT__ATTACHMENT_PATH") {
        export.attachment_path = normalize_attachment_path(&value);
    }
    Ok(())
}

fn apply_connection_env_vars(
    connection: &mut ConnectionConfig,
    get: impl Fn(&str) -> Option<String>,
) -> Result<()> {
    if let Some(value) = get("CME_CONNECTION_CONFIG__VERIFY_SSL") {
        connection.verify_ssl = parse_bool_env("CME_CONNECTION_CONFIG__VERIFY_SSL", &value)?;
    }
    apply_u64_env(
        &mut connection.timeout,
        "CME_CONNECTION_CONFIG__TIMEOUT",
        &get,
    )?;
    apply_u64_env(
        &mut connection.max_workers,
        "CME_CONNECTION_CONFIG__MAX_WORKERS",
        &get,
    )?;
    apply_bool_env(
        &mut connection.use_v2_api,
        "CME_CONNECTION_CONFIG__USE_V2_API",
        &get,
    )?;
    apply_bool_env(
        &mut connection.backoff_and_retry,
        "CME_CONNECTION_CONFIG__BACKOFF_AND_RETRY",
        &get,
    )?;
    apply_u64_env(
        &mut connection.max_backoff_seconds,
        "CME_CONNECTION_CONFIG__MAX_BACKOFF_SECONDS",
        &get,
    )?;
    Ok(())
}

fn apply_auth_env_vars(auth: &mut AuthConfig, get: impl Fn(&str) -> Option<String>) -> Result<()> {
    let username = get("CME_AUTH__CONFLUENCE__USERNAME");
    let api_token =
        get("CME_AUTH__CONFLUENCE__API_TOKEN").or_else(|| get("CME_AUTH__CONFLUENCE__PASSWORD"));
    let pat = get("CME_AUTH__CONFLUENCE__PAT");
    let session_login = get("CME_AUTH__CONFLUENCE__SESSION_LOGIN");
    if username.is_some() || api_token.is_some() || pat.is_some() || session_login.is_some() {
        let mut details = auth.default_confluence.clone().unwrap_or_default();
        if let Some(username) = username {
            details.username = username;
        }
        if let Some(api_token) = api_token {
            details.api_token = api_token;
        }
        if let Some(pat) = pat {
            details.pat = pat;
        }
        if let Some(value) = session_login {
            details.session_login = parse_bool_env("CME_AUTH__CONFLUENCE__SESSION_LOGIN", &value)?;
        }
        auth.default_confluence = Some(details);
    }
    Ok(())
}

fn apply_string_env(target: &mut String, key: &str, get: impl Fn(&str) -> Option<String>) {
    if let Some(value) = get(key) {
        *target = value;
    }
}

fn apply_bool_env(
    target: &mut bool,
    key: &str,
    get: impl Fn(&str) -> Option<String>,
) -> Result<()> {
    if let Some(value) = get(key) {
        *target = parse_bool_env(key, &value)?;
    }
    Ok(())
}

fn apply_u64_env(target: &mut u64, key: &str, get: impl Fn(&str) -> Option<String>) -> Result<()> {
    if let Some(value) = get(key) {
        *target = value
            .parse()
            .with_context(|| format!("environment variable {key} expects a positive integer"))?;
    }
    Ok(())
}

fn parse_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

fn dotted_get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    let mut current = value;
    for part in key.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn as_string(value: Value, key: &str) -> Result<String> {
    match value {
        Value::String(value) => Ok(value),
        other => anyhow::bail!("configuration key '{key}' expects a string, got {other}"),
    }
}

fn as_bool(value: Value, key: &str) -> Result<bool> {
    match value {
        Value::Bool(value) => Ok(value),
        Value::String(value) => parse_bool(&value)
            .with_context(|| format!("configuration key '{key}' expects a boolean")),
        other => anyhow::bail!("configuration key '{key}' expects a boolean, got {other}"),
    }
}

fn as_u64(value: Value, key: &str) -> Result<u64> {
    match value {
        Value::Number(value) => value
            .as_u64()
            .with_context(|| format!("configuration key '{key}' expects a positive integer")),
        Value::String(value) => value
            .parse()
            .with_context(|| format!("configuration key '{key}' expects a positive integer")),
        other => anyhow::bail!("configuration key '{key}' expects a positive integer, got {other}"),
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_bool_env(key: &str, value: &str) -> Result<bool> {
    parse_bool(value).with_context(|| format!("environment variable {key} expects a boolean"))
}

fn validate_log_level(value: &str) -> Result<String> {
    let upper = value.to_ascii_uppercase();
    match upper.as_str() {
        "TRACE" | "DEBUG" | "INFO" | "WARNING" | "WARN" | "ERROR" => Ok(upper),
        _ => {
            anyhow::bail!("environment variable CME_EXPORT__LOG_LEVEL has invalid value '{value}'")
        }
    }
}

fn redact(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                if matches!(key.as_str(), "username" | "api_token" | "pat") {
                    *value = Value::String("[redacted]".to_string());
                } else {
                    redact(value);
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                redact(value);
            }
        }
        _ => {}
    }
}

fn default_page_path() -> String {
    "{space_key}/{page_title}.md".to_string()
}

fn default_log_level() -> String {
    "INFO".to_string()
}

fn default_attachments_export() -> String {
    "referenced".to_string()
}

fn default_comments_export() -> String {
    "none".to_string()
}

fn default_confluence_url_in_frontmatter() -> String {
    "none".to_string()
}

fn default_page_properties_format() -> String {
    "frontmatter_and_table".to_string()
}

fn default_page_properties_report_format() -> String {
    "frozen".to_string()
}

fn validate_page_properties_format(value: &str) -> Result<String> {
    normalized_page_properties_format(value)
        .map(str::to_string)
        .with_context(|| page_properties_format_error(value))
}

fn normalized_page_properties_format(value: &str) -> Option<&'static str> {
    match value {
        "frontmatter" => Some("frontmatter"),
        "table" => Some("table"),
        "frontmatter_and_table" => Some("frontmatter_and_table"),
        "dataview-inline-field" => Some("dataview-inline-field"),
        "meta-bind-view-fields" => Some("meta-bind-view-fields"),
        _ => None,
    }
}

fn page_properties_format_error(value: &str) -> String {
    format!(
        "export.page_properties_format has invalid value '{value}'; expected one of frontmatter, table, frontmatter_and_table, dataview-inline-field, meta-bind-view-fields"
    )
}

fn validate_page_properties_report_format(value: &str) -> Result<String> {
    normalized_page_properties_report_format(value)
        .map(str::to_string)
        .with_context(|| page_properties_report_format_error(value))
}

fn normalized_page_properties_report_format(value: &str) -> Option<&'static str> {
    match value {
        "frozen" => Some("frozen"),
        "dataview" => Some("dataview"),
        _ => None,
    }
}

fn page_properties_report_format_error(value: &str) -> String {
    format!(
        "export.page_properties_report_format has invalid value '{value}'; expected one of frozen, dataview"
    )
}

const fn default_filename_length() -> u64 {
    255
}

fn default_link_href() -> String {
    "relative".to_string()
}

fn default_lockfile_name() -> String {
    ".confluence-markdown-exporter.lock".to_string()
}

const fn default_existence_check_batch_size() -> u64 {
    100
}

fn default_attachment_path() -> String {
    "{space_name}/attachments/{attachment_file_id}{attachment_extension}".to_string()
}

fn normalize_attachment_path(path: &str) -> String {
    if path.contains("{attachment_title}") && !path.contains("{attachment_extension}") {
        path.replace(
            "{attachment_title}",
            "{attachment_title}{attachment_extension}",
        )
    } else {
        path.to_string()
    }
}

const fn default_true() -> bool {
    true
}

const fn default_timeout() -> u64 {
    30
}

const fn default_max_workers() -> u64 {
    5
}

const fn default_max_backoff_seconds() -> u64 {
    60
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::{ApiDetails, AppConfig, AuthConfig, CliOverrides, ExportConfig, apply_env_vars};

    #[test]
    fn environment_values_override_config_file_values() {
        let mut config = AppConfig {
            export: ExportConfig {
                output_path: PathBuf::from("from-file"),
                ..ExportConfig::default()
            },
            auth: AuthConfig {
                default_confluence: Some(ApiDetails {
                    username: "file-user".to_string(),
                    api_token: "file-token".to_string(),
                    pat: String::new(),
                    session_login: false,
                }),
                ..AuthConfig::default()
            },
            ..AppConfig::default()
        };
        let values = HashMap::from([
            ("CME_EXPORT__OUTPUT_PATH", "from-env".to_string()),
            ("CME_AUTH__CONFLUENCE__USERNAME", "env-user".to_string()),
            ("CME_AUTH__CONFLUENCE__API_TOKEN", "env-token".to_string()),
        ]);

        apply_env_vars(&mut config, |key| values.get(key).cloned()).expect("env override succeeds");

        let credentials = config
            .auth
            .default_confluence
            .as_ref()
            .expect("env credentials");
        assert_eq!(config.export.output_path, PathBuf::from("from-env"));
        assert_eq!(credentials.username, "env-user");
        assert_eq!(credentials.api_token, "env-token");
    }

    #[test]
    fn cli_overrides_take_precedence_over_loaded_config() {
        let config = AppConfig {
            export: ExportConfig {
                output_path: PathBuf::from("from-config"),
                ..ExportConfig::default()
            },
            auth: AuthConfig {
                default_confluence: Some(ApiDetails {
                    username: "config-user".to_string(),
                    api_token: "config-token".to_string(),
                    pat: String::new(),
                    session_login: false,
                }),
                ..AuthConfig::default()
            },
            ..AppConfig::default()
        };
        let overrides = CliOverrides {
            output_path: Some(PathBuf::from("from-cli")),
            username: Some("cli-user".to_string()),
            api_token: Some("cli-token".to_string()),
            pat: None,
            session_login: None,
        };

        let effective = config.with_overrides(&overrides);
        let credentials = effective
            .auth
            .default_confluence
            .as_ref()
            .expect("cli credentials");

        assert_eq!(effective.export.output_path, PathBuf::from("from-cli"));
        assert_eq!(credentials.username, "cli-user");
        assert_eq!(credentials.api_token, "cli-token");
    }

    #[test]
    fn environment_overrides_do_not_mutate_stored_config() {
        let config = AppConfig::default();
        let values = HashMap::from([
            ("CME_AUTH__CONFLUENCE__USERNAME", "env-user".to_string()),
            ("CME_AUTH__CONFLUENCE__API_TOKEN", "env-token".to_string()),
        ]);

        let effective = config
            .with_env_vars(|key| values.get(key).cloned())
            .expect("env override succeeds");

        assert!(config.auth.default_confluence.is_none());
        let credentials = effective
            .auth
            .default_confluence
            .as_ref()
            .expect("env credentials");
        assert_eq!(credentials.username, "env-user");
        assert_eq!(credentials.api_token, "env-token");
    }
}
