## Context

The bootstrap change creates a Rust MVP for exporting explicit Confluence pages,
page trees, and spaces to Markdown. The Python source project has a much wider
behavior surface captured by its test suite: conversion details, Confluence API
helpers, attachment handling, lockfile state, page registry behavior, CLI/config
integration, and utility functions.

This change treats the upstream Python tests as the parity evidence set. The
reference snapshot is `Spenhouet/confluence-markdown-exporter` commit
`eb7257c261b317d8cb644884dd346a03f62732cc` (`5.2.0`, 2026-05-22), inspected from
the upstream repository. It contains 25 Python test files under `tests/`.

## Goals / Non-Goals

**Goals:**

- Port every upstream Python test case into Rust tests or equivalent deterministic
  fixtures with an explicit mapping from source test file to Rust test coverage.
- Implement the behavior needed for those ported tests to pass when it is
  compatible with the Rust project goal: exporting Confluence content to
  Markdown.
- Preserve observable behavior rather than Python internal APIs. Rust module
  boundaries may differ when the same contract is easier to express through typed
  models.
- Block implementation and report details when a Python test expectation
  conflicts with project scope, Confluence API reality, security, or a
  maintainable Rust design.
- Prefer maintained Rust libraries for HTML parsing, Markdown conversion, YAML,
  HTTP mocking, and fixture comparison where they reduce bespoke code.

**Non-Goals:**

- Reproducing Python module names, private classes, or helper call order as Rust
  public API.
- Making tests pass by weakening assertions, changing expected fixtures without
  evidence, or hard-coding behavior only for a test input.
- Adding whole-instance export or support-bundle commands merely because they
  existed in an earlier draft scope.
- Replacing the upstream test suite with broader speculative behavior not covered
  by the parity inventory.

## Decisions

1. Maintain a parity inventory before implementation.

   Rationale: the upstream test suite is large enough that silent omissions would
   hide behavioral gaps. Each Python test file must have a mapped Rust test module,
   fixture, or documented blocker. Alternative considered: implement features first
   and backfill tests, rejected because it makes parity unmeasurable.

2. Port observable contracts, not Python internals.

   Rationale: Rust should keep typed domain boundaries for CLI, config, API,
   conversion, export state, and filesystem effects. Tests should assert the same
   inputs, outputs, files, HTTP requests, and errors rather than requiring Python
   object shapes. Alternative considered: mirror Python APIs one-for-one, rejected
   because it would preserve incidental structure.

3. Use blockers for disputed parity.

   Rationale: the user explicitly requires stopping when expected Python behavior
   conflicts with the Rust project instead of bending implementation to the test.
   A blocker must include the source test, expected behavior, observed or intended
   Rust behavior, conflict reason, and a concrete decision needed. Alternative
   considered: mark tests ignored, rejected because ignored tests drift.

4. Build conversion parity as explicit adapters.

   Rationale: Python behavior covers Confluence-specific HTML and macro handling
   beyond generic HTML-to-Markdown conversion. The Rust converter should use
   libraries where possible but keep Confluence-specific preprocessing and
   postprocessing in named adapters. Alternative considered: one generic converter
   pass, rejected because upstream tests cover macro-specific behavior.

5. Keep stateful export behavior isolated.

   Rationale: lockfile, attachment tracking, page registry, slug generation, and
   sanitization are durable export-state contracts. They should not be mixed into
   HTTP fetching or Markdown conversion. Alternative considered: add state to the
   orchestrator directly, rejected because it would blur ownership and complicate
   tests.

## Risks / Trade-offs

- Upstream tests may encode incidental Python implementation details -> classify
  those cases as contract, adapter, or blocker before coding.
- Generic Rust crates may produce different Markdown whitespace or escaping ->
  preserve upstream-observable output where it is a real export contract, and
  record a blocker when the difference is a deliberate Rust design decision.
- Attachment, comment, and lockfile behavior expands the MVP surface
  substantially -> implement behind separate modules and focused fixtures.
- Upstream dependencies and Confluence APIs may have behavior not reproducible
  without network access -> use mock HTTP fixtures and deterministic sample data.
- A complete parity change can become too large for one implementation pass ->
  keep tasks grouped by upstream test categories and stop on the first unresolved
  blocker rather than partially redefining acceptance.

## Migration Plan

1. Keep the bootstrap MVP behavior as the baseline.
2. Add the parity inventory and ported test scaffolding.
3. Implement each parity category behind the existing module boundaries or new
   narrow modules.
4. Remove any obsolete MVP-only assumptions only when replaced by passing parity
   tests.
5. Run the full Rust and OpenSpec verification set before marking the change
   complete.

## Open Questions

- None for proposal creation. During implementation, any source-test conflict
  becomes a blocker report rather than an open-ended code decision.
