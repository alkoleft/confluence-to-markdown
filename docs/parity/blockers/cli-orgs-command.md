# Resolved Parity Blocker Report: CLI `orgs` Command

## Source Test

- File: `tests/unit/test_main.py`
- Test: `TestAppConfiguration.test_app_has_commands`

## Expected Python Behavior

The upstream Python test expects the Typer application to register top-level
commands named `pages`, `pages-with-descendants`, `spaces`, `orgs`, and
`version`.

## Intended Rust Behavior

The Rust CLI currently supports `pages`, `pages-with-descendants`, `spaces`,
`config`, and `version`. It rejects `orgs` as an invalid subcommand.

## Conflict Reason

The active OpenSpec design for `complete-python-exporter-parity` lists adding
whole-instance export or support-bundle commands as a non-goal. Adding `orgs`
would expand the command surface beyond the supported export scopes instead of
porting an already accepted Rust contract.

## Evidence

- `openspec/changes/complete-python-exporter-parity/design.md` says adding
  whole-instance export commands merely because they existed in earlier scope is
  a non-goal.
- `src/cli.rs` has a regression test named
  `rejects_out_of_scope_organization_export_command`.

## Decision Needed

Resolved: Rust keeps rejecting `orgs`, and this upstream expectation is an
accepted Rust behavior difference.

## Decision Record

- Decision: keep `orgs` unsupported in Rust.
- Decision source: user decision during implementation of
  `complete-python-exporter-parity`.
- Follow-up: document the accepted difference in
  `docs/parity/accepted-differences.md` and keep a regression test asserting
  that `orgs` is rejected.
