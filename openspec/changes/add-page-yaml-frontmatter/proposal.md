## Why

Exports should carry enough Confluence metadata to be useful in archives,
static sites, search indexes, and note systems without consulting Confluence
again. The current exporter has partial front matter support, but the minimal
page-level front matter contract and aggregate page index should be explicit.

## What Changes

- **BREAKING**: Enable page metadata YAML front matter for exported pages by
  default, while retaining the existing configuration option to disable it.
- **BREAKING for users who enabled the existing optional metadata setting**:
  narrow API-derived page metadata in Markdown front matter to creation
  timestamp and last-modified timestamp. The current default has this metadata
  disabled.
- Generate a summary page index in YAML that describes pages in the
  current export scope whose output path is known, including unchanged pages
  skipped during Markdown rewriting, controlled by `export.page_index`.
- Do not add JSON index serialization or write `pages.json`.
- Preserve valid YAML output by quoting or serializing values safely and skipping
  unavailable or empty optional values.
- Omit front matter delimiter lines when no front matter fields remain.
- Keep page property front matter precedence: user-authored page properties with
  the same key continue to override API-derived metadata.
- Avoid additional Confluence requests unless implementation evidence shows a
  required field cannot be supplied by the already fetched page payload.
- Populate the page index from already fetched page/export-flow data and omit
  optional index fields that are unavailable.

## Capabilities

### New Capabilities
- `page-frontmatter-metadata`: YAML front matter contract for Confluence page
  metadata emitted with exported Markdown pages.
- `page-export-index`: Aggregate YAML index describing pages in the current
  export scope.

### Modified Capabilities

## Impact

- Affected code: Markdown rendering, Confluence page model mapping, export
  orchestration, filesystem writes, export configuration defaults or flags,
  config command/environment contract tests, and parity tests.
- Affected output: exported `.md` files gain deterministic creation and
  last-modified YAML metadata fields by default. Users who had explicitly
  enabled the existing broader page metadata front matter will see that Markdown
  front matter narrowed to those timestamp fields; broader page details move to
  the deterministic page index file.
- Dependencies: no new dependency is expected; existing `serde` and
  `serde_yaml` support should be reused where appropriate.
