## Why

The bootstrap change establishes a usable Rust MVP, but it does not yet define
the full behavior needed to replace `Spenhouet/confluence-markdown-exporter`.
The next change needs a complete parity contract driven by the Python project's
test cases so implementation gaps are visible and reviewable instead of hidden
behind ad hoc behavior.

## What Changes

- Expand the Rust exporter from MVP behavior to full Python-project parity for
  behavior covered by the upstream test suite.
- Port the upstream Python test cases into Rust tests or equivalent fixtures,
  preserving their observable intent and expected results.
- Implement Confluence storage conversion parity for alerts, emoticons, include
  macros, PlantUML, draw.io, tables, page properties, links, images, attachments,
  comments, front matter, and related formatting behavior.
- Implement export-state behavior covered by upstream tests, including lockfile,
  page registry, filename/key sanitization, heading slugs, and template
  placeholder handling.
- Implement configuration, API-client, CLI, and filesystem behavior covered by
  upstream tests.
- Require blockers for any upstream test case whose expected behavior conflicts
  with the Rust project's stated scope, Confluence API reality, security model,
  or maintainable design. Do not rewrite implementation merely to satisfy a
  mismatched test.

## Capabilities

### New Capabilities

- `python-parity-test-suite`: Upstream Python test-case inventory, porting rules,
  fixture handling, and blocker reporting for parity mismatches.
- `confluence-export-parity`: API-client, Confluence traversal, CLI, config, and
  filesystem export behavior covered by upstream tests.
- `markdown-conversion-parity`: Storage HTML, macro, table, link, image, metadata,
  and front matter conversion behavior covered by upstream tests.
- `export-state-parity`: Lockfile, page registry, incremental state, sanitization,
  heading slug, and template placeholder behavior covered by upstream tests.

### Modified Capabilities

None.

## Impact

- Adds a parity implementation plan under
  `openspec/changes/complete-python-exporter-parity/`.
- Adds or expands Rust test fixtures and tests based on upstream Python files
  under `tests/`.
- May add focused dependencies for HTML parsing, YAML/front matter handling,
  markdown rendering, snapshot testing, mock HTTP, or deterministic fixture
  comparison when existing dependencies are insufficient.
- Touches the CLI, config, Confluence API client, conversion pipeline, export
  orchestration, path rendering, attachment handling, lockfile/state, and tests.
