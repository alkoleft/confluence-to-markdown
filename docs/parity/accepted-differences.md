# Accepted Python Parity Differences

This file records upstream Python parity expectations that were reviewed and
accepted as deliberate Rust behavior differences.

## CLI `orgs` Command

- Source test: `tests/unit/test_main.py::TestAppConfiguration.test_app_has_commands`
- Decision: keep `orgs` unsupported in Rust.
- Rust contract: the CLI supports page, page-with-descendants, space, config,
  and version workflows. Organization export remains outside the supported
  command surface for `complete-python-exporter-parity`.
- Verification: `tests/parity/cli_config.rs` asserts supported CLI entry points
  and asserts that `orgs` is rejected.
- Blocker report: `docs/parity/blockers/cli-orgs-command.md`

## Jira API Client Factory

- Source tests:
  - `tests/unit/test_api_clients.py::TestApiClientFactory.test_create_jira_success`
  - `tests/unit/test_api_clients.py::TestApiClientFactory.test_create_jira_connection_failure`
- Decision: keep Jira client factory support out of scope.
- Rust contract: this project exports Confluence content to Markdown. Jira
  enrichment/client construction is not part of the supported API surface for
  `complete-python-exporter-parity`.
- Verification: `tests/parity/api_client.rs` covers the supported Confluence API
  path parsing, error propagation, and auth lookup contracts.
- Blocker report: `docs/parity/blockers/api-client-jira.md`
