# Parity Blocker Report: Jira API Client Factory

## Source Test

- File: `tests/unit/test_api_clients.py`
- Tests:
  - `TestApiClientFactory.test_create_jira_success`
  - `TestApiClientFactory.test_create_jira_connection_failure`

## Expected Python Behavior

The upstream Python API client factory can create Jira SDK clients and report
Jira connection failures.

## Intended Rust Behavior

The Rust project exports Confluence content to Markdown and does not construct
Jira API clients.

## Conflict Reason

Jira support expands the current exporter API surface beyond the accepted Rust
scope for `complete-python-exporter-parity`.

## Evidence

- `src/confluence.rs` owns Confluence API access only.
- `docs/parity/accepted-differences.md` records the user decision to keep Jira
  client factory support out of scope.

## Decision

Accepted difference: keep Jira client factory support unsupported.
