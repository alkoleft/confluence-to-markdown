use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileContent<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

impl<'a> From<&'a str> for FileContent<'a> {
    fn from(value: &'a str) -> Self {
        Self::Text(value)
    }
}

impl<'a> From<&'a String> for FileContent<'a> {
    fn from(value: &'a String) -> Self {
        Self::Text(value)
    }
}

impl<'a> From<&'a [u8]> for FileContent<'a> {
    fn from(value: &'a [u8]) -> Self {
        Self::Bytes(value)
    }
}

impl<'a, const N: usize> From<&'a [u8; N]> for FileContent<'a> {
    fn from(value: &'a [u8; N]) -> Self {
        Self::Bytes(value)
    }
}

/// Save UTF-8 text or raw bytes, creating parent directories first.
///
/// The Python reference raises a runtime `TypeError` for unsupported content
/// values. Rust keeps that failure at the type boundary with `FileContent`.
///
/// # Errors
///
/// Returns an error when parent directory creation or file writing fails.
pub fn save_file<'a>(path: impl AsRef<Path>, content: impl Into<FileContent<'a>>) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    match content.into() {
        FileContent::Text(text) => fs::write(path, text.as_bytes()),
        FileContent::Bytes(bytes) => fs::write(path, bytes),
    }
    .with_context(|| format!("failed to write {}", path.display()))
}
