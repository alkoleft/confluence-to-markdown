use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

#[derive(Clone, Debug, Default)]
pub struct CliOverrides {
    pub output_path: Option<PathBuf>,
    pub username: Option<String>,
    pub api_token: Option<String>,
    pub pat: Option<String>,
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
        if overrides.username.is_some() || overrides.api_token.is_some() || overrides.pat.is_some()
        {
            config.auth.default_confluence = Some(ApiDetails {
                username: overrides.username.clone().unwrap_or_default(),
                api_token: overrides.api_token.clone().unwrap_or_default(),
                pat: overrides.pat.clone().unwrap_or_default(),
            });
        }
        config
    }

    #[must_use]
    pub fn with_env_overrides(&self) -> Self {
        self.with_env_vars(|key| std::env::var(key).ok())
    }

    fn with_env_vars(&self, get: impl Fn(&str) -> Option<String>) -> Self {
        let mut config = self.clone();
        apply_env_vars(&mut config, get);
        config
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
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ExportConfig {
    #[serde(default)]
    pub output_path: PathBuf,
    #[serde(default = "default_page_path")]
    pub page_path: String,
    #[serde(default = "default_true")]
    pub include_document_title: bool,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            output_path: PathBuf::from("."),
            page_path: default_page_path(),
            include_document_title: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConnectionConfig {
    #[serde(default = "default_true")]
    pub verify_ssl: bool,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            verify_ssl: true,
            timeout: default_timeout(),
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
}

impl ApiDetails {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.username.is_empty() && self.api_token.is_empty() && self.pat.is_empty()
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
            serde_json::from_str(&text)
                .with_context(|| format!("failed to parse config {}", path.display()))?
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
            "connection_config.verify_ssl" => {
                self.config.connection_config.verify_ssl = as_bool(value, key)?;
            }
            "connection_config.timeout" => {
                self.config.connection_config.timeout = as_u64(value, key)?;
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

    for (key, details) in &auth.confluence {
        if let Ok(url) = Url::parse(key) {
            if url.host_str() == base.host_str()
                && url.port_or_known_default() == base.port_or_known_default()
            {
                return Some(details);
            }
        }
    }

    auth.default_confluence
        .as_ref()
        .filter(|details| !details.is_empty())
}

fn set_auth_key(auth: &mut AuthConfig, key: &str, value: Value) -> Result<()> {
    let remainder = key.trim_start_matches("auth.confluence.");
    let (url, field) = remainder.rsplit_once('.').with_context(
        || "auth keys must look like auth.confluence.<base-url>.username/api_token/pat",
    )?;
    let entry = auth.confluence.entry(url.to_string()).or_default();
    match field {
        "username" => entry.username = as_string(value, key)?,
        "api_token" => entry.api_token = as_string(value, key)?,
        "pat" => entry.pat = as_string(value, key)?,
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

fn apply_env_vars(config: &mut AppConfig, get: impl Fn(&str) -> Option<String>) {
    if let Some(value) = get("CME_EXPORT__OUTPUT_PATH") {
        config.export.output_path = PathBuf::from(value);
    }
    if let Some(value) = get("CME_CONNECTION_CONFIG__VERIFY_SSL") {
        if let Some(parsed) = parse_bool(&value) {
            config.connection_config.verify_ssl = parsed;
        }
    }
    if let Some(value) = get("CME_CONNECTION_CONFIG__TIMEOUT") {
        if let Ok(parsed) = value.parse() {
            config.connection_config.timeout = parsed;
        }
    }

    let username = get("CME_AUTH__CONFLUENCE__USERNAME");
    let api_token = get("CME_AUTH__CONFLUENCE__API_TOKEN");
    let pat = get("CME_AUTH__CONFLUENCE__PAT");
    if username.is_some() || api_token.is_some() || pat.is_some() {
        config.auth.default_confluence = Some(ApiDetails {
            username: username.unwrap_or_default(),
            api_token: api_token.unwrap_or_default(),
            pat: pat.unwrap_or_default(),
        });
    }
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

const fn default_true() -> bool {
    true
}

const fn default_timeout() -> u64 {
    30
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

        apply_env_vars(&mut config, |key| values.get(key).cloned());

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

        let effective = config.with_env_vars(|key| values.get(key).cloned());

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
