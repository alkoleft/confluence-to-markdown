use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TARGET: &str = "confluence_to_markdown::logging";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warning,
    Error,
}

impl LogLevel {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_uppercase().as_str() {
            "TRACE" => Some(Self::Trace),
            "DEBUG" => Some(Self::Debug),
            "INFO" => Some(Self::Info),
            "WARNING" | "WARN" => Some(Self::Warning),
            "ERROR" => Some(Self::Error),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
        }
    }
}

pub struct Logger {
    level: LogLevel,
    file: Option<File>,
}

impl Logger {
    #[must_use]
    pub const fn new(level: LogLevel) -> Self {
        Self { level, file: None }
    }

    /// Create a logger that also appends records to a plain text file.
    ///
    /// # Errors
    ///
    /// Returns an error when the log file's parent directory cannot be created
    /// or the log file cannot be opened.
    pub fn with_file(level: LogLevel, path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            level,
            file: Some(file),
        })
    }

    /// Write a debug record when the configured level allows it.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to stderr or the optional log file fails.
    pub fn debug(&mut self, target: &str, message: &str) -> io::Result<()> {
        self.log(LogLevel::Debug, target, message)
    }

    /// Write an info record when the configured level allows it.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to stderr or the optional log file fails.
    pub fn info(&mut self, target: &str, message: &str) -> io::Result<()> {
        self.log(LogLevel::Info, target, message)
    }

    /// Write a warning record when the configured level allows it.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to stderr or the optional log file fails.
    pub fn warning(&mut self, target: &str, message: &str) -> io::Result<()> {
        self.log(LogLevel::Warning, target, message)
    }

    /// Write an error record when the configured level allows it.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to stderr or the optional log file fails.
    pub fn error(&mut self, target: &str, message: &str) -> io::Result<()> {
        self.log(LogLevel::Error, target, message)
    }

    /// Write a record at the requested level.
    ///
    /// # Errors
    ///
    /// Returns an error when writing to stderr or the optional log file fails.
    pub fn log(&mut self, level: LogLevel, target: &str, message: &str) -> io::Result<()> {
        if level < self.level {
            return Ok(());
        }

        let line = format!(
            "{} {} {}: {}\n",
            unix_timestamp_seconds(),
            level.label(),
            target,
            message
        );
        if let Some(file) = &mut self.file {
            file.write_all(line.as_bytes())?;
            file.flush()?;
        }

        let mut stderr = io::stderr().lock();
        writeln!(stderr, "{} {}", level.label(), message)?;
        Ok(())
    }
}

/// Configure logging for a single command invocation.
///
/// Invalid levels fall back to `INFO`, matching the upstream helper. Normal
/// application configuration still validates log levels before this boundary.
///
/// # Errors
///
/// Returns an error when the optional log file or its parent directory cannot be
/// created.
pub fn setup_logging(log_level: &str, log_file: Option<&Path>) -> io::Result<Logger> {
    let level = LogLevel::parse(log_level).unwrap_or(LogLevel::Info);
    match log_file {
        Some(path) => Logger::with_file(level, path),
        None => Ok(Logger::new(level)),
    }
}

/// Run a fallible operation and log its function-style elapsed time on success.
///
/// The operation's error is returned unchanged and no completion message is
/// emitted on failure.
///
/// # Errors
///
/// Returns the operation error unchanged. Logger write failures are intentionally
/// ignored so measurement does not change the wrapped operation's contract.
pub fn measure_time_result<T, E>(
    logger: &mut Logger,
    function_name: &str,
    operation: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    let start = Instant::now();
    let result = operation();
    if result.is_ok() {
        let seconds = start.elapsed().as_secs_f64();
        let _ = logger.info(
            TARGET,
            &format!("Function '{function_name}' took {seconds:.4} seconds to execute."),
        );
    }
    result
}

/// Run an infallible operation and log its function-style elapsed time.
pub fn measure_time<T>(
    logger: &mut Logger,
    function_name: &str,
    operation: impl FnOnce() -> T,
) -> T {
    match measure_time_result(logger, function_name, || Ok::<T, ()>(operation())) {
        Ok(value) => value,
        Err(()) => unreachable!("infallible operation cannot return an error"),
    }
}

#[derive(Debug)]
pub struct Measurement {
    step: String,
    start: Instant,
}

impl Measurement {
    /// Start a named measurement and log its wall-clock start at debug level.
    ///
    /// # Errors
    ///
    /// Returns an error when the logger cannot write the start record.
    pub fn start(logger: &mut Logger, step: impl Into<String>) -> io::Result<Self> {
        let step = step.into();
        logger.debug(
            TARGET,
            &format!("Started at {} for {step}", unix_timestamp_seconds()),
        )?;
        Ok(Self {
            step,
            start: Instant::now(),
        })
    }

    /// Log successful completion for the measurement.
    ///
    /// # Errors
    ///
    /// Returns an error when the logger cannot write the completion record.
    pub fn finish_success(self, logger: &mut Logger) -> io::Result<()> {
        logger.info(
            TARGET,
            &format!(
                "{} completed in {}",
                self.step,
                format_duration(self.start.elapsed())
            ),
        )
    }

    /// Log failed completion for the measurement.
    ///
    /// # Errors
    ///
    /// Returns an error when the logger cannot write the failure record.
    pub fn finish_failure(self, logger: &mut Logger) -> io::Result<()> {
        logger.error(
            TARGET,
            &format!(
                "{} failed after {}",
                self.step,
                format_duration(self.start.elapsed())
            ),
        )
    }
}

/// Run a fallible operation inside a named measurement.
///
/// The operation's error is returned unchanged and is never suppressed.
///
/// # Errors
///
/// Returns the operation error unchanged. Logger write failures are intentionally
/// ignored so measurement does not change the wrapped operation's contract.
pub fn measure_result<T, E>(
    logger: &mut Logger,
    step: &str,
    operation: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    let measurement = Measurement::start(logger, step).ok();
    let result = operation();
    if let Some(measurement) = measurement {
        if result.is_ok() {
            let _ = measurement.finish_success(logger);
        } else {
            let _ = measurement.finish_failure(logger);
        }
    }
    result
}

#[must_use]
pub fn format_duration(duration: Duration) -> String {
    let total_seconds = duration.as_secs();
    let hours = total_seconds / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    let seconds = total_seconds % 60;

    let mut parts = Vec::new();
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes}m"));
    }
    if seconds > 0 || parts.is_empty() {
        parts.push(format!("{seconds}s"));
    }
    parts.join(" ")
}

fn unix_timestamp_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
