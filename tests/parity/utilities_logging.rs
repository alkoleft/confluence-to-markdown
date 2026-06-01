use std::fs;
use std::time::Duration;

use confluence_to_markdown::logging::{
    format_duration, measure_result, measure_time, measure_time_result, setup_logging,
};

#[test]
fn logging_inventory_preserves_source_metadata() {
    crate::metadata::assert_target_preserves_source_metadata("tests/parity/utilities_logging.rs");
}

#[test]
fn setup_logging_writes_to_file() {
    let workspace = crate::filesystem::TempWorkspace::new("logging-file");
    let log_file = workspace.path("nested/cme.log");
    let mut logger = setup_logging("DEBUG", Some(&log_file)).expect("setup file logger");

    logger
        .debug("cme.test", "a debug message")
        .expect("write debug record");
    logger
        .info("cme.test", "an info message")
        .expect("write info record");

    let contents = workspace.read("nested/cme.log");
    assert!(contents.contains("a debug message"), "{contents}");
    assert!(contents.contains("an info message"), "{contents}");
    assert!(contents.contains("DEBUG cme.test:"), "{contents}");
    assert!(contents.contains("INFO cme.test:"), "{contents}");
}

#[test]
fn setup_logging_without_file_does_not_create_one() {
    let workspace = crate::filesystem::TempWorkspace::new("logging-no-file");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", None).expect("setup stderr logger");

    logger.info("cme.test", "hello").expect("write stderr log");

    assert!(!log_file.exists());
}

#[test]
fn measure_time_logs_success_elapsed_time() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-time-success");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", Some(&log_file)).expect("setup logger");

    let result = measure_time(&mut logger, "test_function", || 2 + 3);

    assert_eq!(result, 5);
    let contents = workspace.read("cme.log");
    assert!(
        contents.contains("Function 'test_function' took"),
        "{contents}"
    );
    assert!(contents.contains("seconds to execute"), "{contents}");
}

#[test]
fn measure_time_preserves_error_without_success_log() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-time-error");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", Some(&log_file)).expect("setup logger");

    let error = measure_time_result(&mut logger, "failing_function", || {
        Err::<(), _>("Test error")
    })
    .expect_err("operation error must be returned");

    assert_eq!(error, "Test error");
    let contents = fs::read_to_string(log_file).expect("read log file");
    assert!(!contents.contains("failing_function"), "{contents}");
}

#[test]
fn measure_time_preserves_return_value() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-time-return");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", Some(&log_file)).expect("setup logger");

    let result = measure_time(&mut logger, "function_with_return", || "test_result");

    assert_eq!(result, "test_result");
}

#[test]
fn measure_time_accepts_parameters_through_closure() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-time-params");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", Some(&log_file)).expect("setup logger");

    let result = measure_time(&mut logger, "function_with_params", || {
        let (a, b, c) = (1, 2, 4);
        a + b + c
    });

    assert_eq!(result, 7);
}

#[test]
fn measure_context_logs_success_and_debug_start() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-context-success");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("DEBUG", Some(&log_file)).expect("setup logger");

    let result = measure_result(&mut logger, "Debug Operation", || Ok::<_, ()>(()));

    assert_eq!(result, Ok(()));
    let contents = workspace.read("cme.log");
    assert!(contents.contains("Started at"), "{contents}");
    assert!(
        contents.contains("Debug Operation completed in"),
        "{contents}"
    );
}

#[test]
fn measure_context_returns_operation_error() {
    let workspace = crate::filesystem::TempWorkspace::new("measure-context-error");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("DEBUG", Some(&log_file)).expect("setup logger");

    let error = measure_result(&mut logger, "Failing Operation", || {
        Err::<(), _>("Test error")
    })
    .expect_err("operation error must be returned");

    assert_eq!(error, "Test error");
    let contents = workspace.read("cme.log");
    assert!(
        contents.contains("Failing Operation failed after"),
        "{contents}"
    );
}

#[test]
fn measure_context_does_not_suppress_custom_error() {
    #[derive(Debug, Eq, PartialEq)]
    struct CustomError(&'static str);

    let workspace = crate::filesystem::TempWorkspace::new("measure-context-custom-error");
    let log_file = workspace.path("cme.log");
    let mut logger = setup_logging("INFO", Some(&log_file)).expect("setup logger");

    let error = measure_result(&mut logger, "Exception Test", || {
        Err::<(), _>(CustomError("Custom error message"))
    })
    .expect_err("custom error must be returned");

    assert_eq!(error, CustomError("Custom error message"));
}

#[test]
fn measure_duration_uses_human_readable_units() {
    assert_eq!(format_duration(Duration::from_secs(5)), "5s");
    assert_eq!(format_duration(Duration::from_secs(125)), "2m 5s");
    assert_eq!(format_duration(Duration::from_secs(3_665)), "1h 1m 5s");
}
