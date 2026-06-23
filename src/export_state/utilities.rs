use std::collections::BTreeMap;
use std::path::{Component, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilenameSanitizationOptions<'a> {
    pub encoding: &'a str,
    pub length: usize,
    pub lowercase: bool,
}

impl Default for FilenameSanitizationOptions<'_> {
    fn default() -> Self {
        Self {
            encoding: "",
            length: 255,
            lowercase: false,
        }
    }
}

#[must_use]
pub fn export_path_string(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(value) => Some(value.to_string_lossy().into_owned()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => None,
            Component::ParentDir => Some("..".to_string()),
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[must_use]
pub fn parse_encode_setting(encode_setting: &str) -> BTreeMap<String, String> {
    if encode_setting.is_empty() {
        return BTreeMap::new();
    }

    let Ok(serde_json::Value::Object(object)) =
        serde_json::from_str::<serde_json::Value>(&format!("{{{encode_setting}}}"))
    else {
        return BTreeMap::new();
    };

    object
        .into_iter()
        .filter_map(|(key, value)| value.as_str().map(|text| (key, text.to_string())))
        .collect()
}

#[must_use]
pub fn sanitize_filename(filename: &str, options: FilenameSanitizationOptions<'_>) -> String {
    let encode_map = parse_encode_setting(options.encoding);
    sanitize_filename_with_encode_map(filename, options, &encode_map)
}

#[must_use]
pub fn sanitize_filename_with_encode_map(
    filename: &str,
    options: FilenameSanitizationOptions<'_>,
    encode_map: &BTreeMap<String, String>,
) -> String {
    let mut sanitized = filename
        .chars()
        .filter(|ch| !ch.is_ascii_control() && *ch != '\u{7f}')
        .collect::<String>();

    if !encode_map.is_empty() {
        let mut encoded = String::with_capacity(sanitized.len());
        for ch in sanitized.chars() {
            let mut key = [0; 4];
            if let Some(replacement) = encode_map.get(ch.encode_utf8(&mut key)) {
                encoded.push_str(replacement);
            } else {
                encoded.push(ch);
            }
        }
        sanitized = encoded;
    }

    sanitized = sanitized.trim_end_matches([' ', '.']).to_string();

    if is_reserved_windows_name(&sanitized) {
        sanitized.push('_');
    }

    if options.lowercase {
        sanitized = sanitized.to_lowercase();
    }

    sanitized.chars().take(options.length).collect()
}

#[must_use]
pub fn sanitize_key(value: &str) -> String {
    sanitize_key_with_connector(value, '_')
}

#[must_use]
pub fn sanitize_key_with_connector(value: &str, connector: char) -> String {
    let mut output = String::new();
    let mut previous_was_connector = false;

    for ch in value.chars().flat_map(char::to_lowercase) {
        let mapped = if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == connector {
            ch
        } else {
            connector
        };
        if mapped == connector {
            if !previous_was_connector {
                output.push(connector);
            }
            previous_was_connector = true;
        } else {
            output.push(mapped);
            previous_was_connector = false;
        }
    }

    let trimmed = output.trim_matches(connector);
    if trimmed
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_lowercase())
    {
        trimmed.to_string()
    } else {
        format!("key{connector}{trimmed}")
    }
}

#[must_use]
pub fn github_heading_slug(text: &str) -> String {
    let mut output = String::new();
    let mut previous_was_hyphen = false;

    for ch in text.trim().chars().flat_map(char::to_lowercase) {
        let mapped = if ch.is_alphanumeric() || ch == '-' {
            Some(ch)
        } else if ch.is_whitespace() || ch == '_' {
            Some('-')
        } else {
            None
        };

        let Some(mapped) = mapped else {
            continue;
        };
        if mapped == '-' {
            if !previous_was_hyphen {
                output.push('-');
            }
            previous_was_hyphen = true;
        } else {
            output.push(mapped);
            previous_was_hyphen = false;
        }
    }

    output
}

#[must_use]
pub fn escape_character_class(value: &str) -> String {
    value
        .replace('\\', r"\\")
        .replace('-', r"\-")
        .replace(']', r"\]")
        .replace('^', r"\^")
}

fn is_reserved_windows_name(value: &str) -> bool {
    let stem = Path::new(value)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(value)
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}
