use thiserror::Error;

#[derive(Debug, Error, Eq, PartialEq)]
pub enum BoolParseError {
    #[error("Invalid boolean string: '{value}'")]
    Invalid { value: String },
}

/// Converts common string boolean spellings to `bool`.
///
/// # Errors
///
/// Returns [`BoolParseError::Invalid`] when the trimmed string is not one of
/// `true`, `1`, `yes`, `on`, `false`, `0`, `no`, or `off`, ignoring ASCII case.
pub fn str_to_bool(value: &str) -> Result<bool, BoolParseError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(BoolParseError::Invalid {
            value: value.to_string(),
        }),
    }
}
