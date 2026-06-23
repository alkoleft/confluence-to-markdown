## 1. Upstream Test Inventory

- [x] 1.1 Record the upstream reference snapshot as `Spenhouet/confluence-markdown-exporter` commit `eb7257c261b317d8cb644884dd346a03f62732cc` and include the retrieval command in implementation notes.
- [x] 1.2 Create a parity inventory that lists every upstream test file: `tests/integration/test_cli_integration.py`, `tests/unit/test_alert_conversion.py`, `tests/unit/test_api_clients.py`, `tests/unit/test_confluence.py`, `tests/unit/test_emoticon_conversion.py`, `tests/unit/test_include_macro_conversion.py`, `tests/unit/test_main.py`, `tests/unit/test_nbsp_fix.py`, `tests/unit/test_plantuml_code_block_detection.py`, `tests/unit/test_plantuml_conversion.py`, `tests/unit/test_template_placeholders.py`, `tests/unit/utils/test_app_data_store_env.py`, `tests/unit/utils/test_drawio_converter.py`, `tests/unit/utils/test_export.py`, `tests/unit/utils/test_lockfile.py`, `tests/unit/utils/test_measure_time.py`, `tests/unit/utils/test_page_registry.py`, `tests/unit/utils/test_rich_console.py`, `tests/unit/utils/test_table_converter.py`, and `tests/unit/utils/test_type_converter.py`.
- [x] 1.3 Map each upstream test case to one of: Rust parity test, shared fixture, equivalent observable contract, or blocker.
- [x] 1.4 Add a blocker report template requiring source test, expected Python behavior, intended Rust behavior, conflict reason, evidence, and decision needed.
- [x] 1.5 Add an inventory verification check that fails when an upstream test case has no mapping.

## 2. Parity Test Harness

- [x] 2.1 Add Rust test modules and fixture directories organized by parity area: CLI/config, API client, conversion, export orchestration, export state, and utilities.
- [x] 2.2 Add fixture metadata that preserves upstream source file and test name for each ported case.
- [x] 2.3 Add mock HTTP support for Confluence API tests without live network access.
- [x] 2.4 Add deterministic filesystem test helpers for export output, lockfile, attachment, and config-file cases.
- [x] 2.5 Add snapshot or golden-file comparison support only where exact Markdown or YAML output is the observable contract.

## 3. CLI, Config, And API Parity

- [x] 3.1 Port and satisfy `tests/integration/test_cli_integration.py` for version, config listing, and supported CLI entry points.
- [x] 3.2 Port and satisfy `tests/unit/test_main.py` for version command and application configuration behavior.
- [x] 3.3 Port and satisfy `tests/unit/utils/test_app_data_store_env.py` for environment overrides, config loading, and supported migrations.
- [x] 3.4 Port and satisfy `tests/unit/test_api_clients.py` for Confluence path parsing, response handling, API client factory behavior, instance detection, and auth lookup with context paths.
- [x] 3.5 Block and report any CLI/config/API upstream expectation that conflicts with the Rust project's supported command surface or security model.

## 4. Markdown Conversion Parity

- [x] 4.1 Port and satisfy `tests/unit/test_alert_conversion.py` for alerts, table-cell alerts, and custom panel emoji conversion.
- [x] 4.2 Port and satisfy `tests/unit/test_emoticon_conversion.py` for Confluence emoticon conversion.
- [x] 4.3 Port and satisfy `tests/unit/test_include_macro_conversion.py` for include and excerpt-include macro modes and fallbacks.
- [x] 4.4 Port and satisfy `tests/unit/test_nbsp_fix.py` for non-breaking-space preservation.
- [x] 4.5 Port and satisfy `tests/unit/test_plantuml_code_block_detection.py` and `tests/unit/test_plantuml_conversion.py` for PlantUML detection and rendering.
- [x] 4.6 Port and satisfy `tests/unit/utils/test_drawio_converter.py` for draw.io loading, Mermaid extraction utilities, JSON parsing, file-link Markdown formatting, draw.io source-link output, and optional preview image placement before the source link.
- [x] 4.7 Port and satisfy `tests/unit/utils/test_table_converter.py` for table conversion.
- [x] 4.8 Port and satisfy the conversion-focused cases in `tests/unit/test_confluence.py`: square bracket escaping, anchor links, attachment links, markdown export, error images, image captions, highlights, font colors, status badges, page properties, front matter, inline comments, comments sidecar body, page properties reports, attachment template variables, wiki link disambiguation, and absolute URL page links.
- [x] 4.9 Block and report any conversion expectation that requires an unsupported or unsafe transformation instead of weakening the test.
- [x] 4.10 Render Confluence storage `html` structured macros as `html` fenced code blocks.
- [x] 4.11 Render Confluence storage `code` structured macros as fenced code blocks using their language parameter.

## 5. Export State And Filesystem Parity

- [x] 5.1 Port and satisfy `tests/unit/utils/test_export.py` for encoding settings, file saving, filename sanitization, key sanitization, heading slugs, and character class escaping.
- [x] 5.2 Port and satisfy `tests/unit/utils/test_page_registry.py` for title ambiguity tracking and registry reset behavior.
- [x] 5.3 Port and satisfy `tests/unit/utils/test_lockfile.py` for lockfile initialization, page recording, export decisions, seen-page cleanup, deleted page id fetching, sorted lockfile saving, and attachment entry tracking.
- [x] 5.4 Port and satisfy `tests/unit/test_template_placeholders.py` for placeholder escaping.
- [x] 5.5 Port and satisfy `tests/unit/utils/test_type_converter.py` for string-to-boolean conversion.
- [x] 5.6 Port and satisfy `tests/unit/utils/test_measure_time.py` and `tests/unit/utils/test_rich_console.py` only for observable timing/logging output that is part of the Rust CLI contract; otherwise create blocker reports.

## 6. Export Orchestration And Assets

- [x] 6.1 Implement attachment discovery, naming, export-flag handling, file writing, and link rewriting required by ported tests.
- [x] 6.2 Implement page comment metadata and sidecar output required by ported tests.
- [x] 6.3 Implement page metadata/front matter fields required by ported tests, including Confluence URL handling and inline comment metadata.
- [x] 6.4 Implement page properties extraction and Dataview/report rendering required by ported tests.
- [x] 6.5 Keep page, descendant, and space export orchestration separate from conversion and state modules.

## 7. Verification And Blocking Discipline

- [x] 7.1 Run the parity inventory check and ensure every upstream test case is mapped.
- [x] 7.2 Run all ported parity tests and ensure there are no ignored, unmapped, or failing cases unless the current task is blocked with a detailed report.
- [x] 7.3 Run `cargo fmt --check`.
- [x] 7.4 Run `cargo test`.
- [x] 7.5 Run `cargo clippy --all-targets --all-features`.
- [x] 7.6 Run `openspec validate complete-python-exporter-parity --strict`.
- [x] 7.7 Run `openspec status --change complete-python-exporter-parity`.

## 8. Documentation

- [x] 8.1 Document the parity snapshot, test inventory location, and blocker policy.
- [x] 8.2 Update README usage and scope only after behavior is implemented and verified.
- [x] 8.3 Document any accepted Rust behavior differences only after the user resolves the corresponding blocker.
