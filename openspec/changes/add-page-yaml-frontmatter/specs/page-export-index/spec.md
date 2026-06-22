## ADDED Requirements

### Requirement: Aggregate page index
The system SHALL write a machine-readable aggregate index describing pages in
the current export scope.

#### Scenario: Default YAML index is written
- **WHEN** pages are exported successfully with default export configuration
- **THEN** the exporter writes `pages.yml` under the export output root.
- **AND** the index contains a top-level `pages` array.

#### Scenario: No JSON index is written
- **WHEN** pages are exported successfully with default export configuration
- **THEN** the exporter does not write `pages.json`.

#### Scenario: Page index can be disabled
- **WHEN** `export.page_index` is configured as `false` and the export scope
  completes successfully
- **THEN** the exporter does not write a page index file for the export run.

#### Scenario: Stale disabled index is cleaned up
- **WHEN** stale-output cleanup is enabled, `export.page_index` is set to
  `false`, and the export scope completes successfully
- **THEN** stale `pages.yml` is removed from the export output root.

#### Scenario: Stale index remains when cleanup is disabled
- **WHEN** stale-output cleanup is disabled, `export.page_index` is set to
  `false`, and the export scope completes successfully
- **THEN** the exporter does not remove a pre-existing `pages.yml`.

#### Scenario: Failed export does not mutate index
- **WHEN** a fatal page fetch, render, or write error aborts the export
- **THEN** the exporter does not create, replace, or remove `pages.yml` based on
  partial current-run state.

#### Scenario: Index write failure does not mutate existing index
- **WHEN** index serialization or filesystem writing fails after the export
  scope completes successfully
- **THEN** the exporter fails with a recoverable error and leaves any existing
  `pages.yml` unchanged without leaving a partial new index.

#### Scenario: Empty successful export writes empty index
- **WHEN** an export scope completes successfully with no pages whose output path
  is known and `export.page_index` is enabled
- **THEN** the exporter writes `pages.yml` with a top-level `pages` array
  containing no entries.

### Requirement: Page index configuration
The system SHALL expose a validated export configuration setting for aggregate
page index output.

#### Scenario: Page index accepts boolean configuration
- **WHEN** `export.page_index`, `CME_EXPORT__PAGE_INDEX`, or matching config
  command input is set to a supported boolean value
- **THEN** the exporter uses that boolean value to enable or disable page index
  output.

#### Scenario: Page index has no format selector
- **WHEN** the page index feature is configured
- **THEN** the supported public configuration surface is the boolean
  `export.page_index`, not a format selector.

#### Scenario: Invalid page index value is rejected
- **WHEN** the configured page index value is not a supported boolean
- **THEN** the exporter fails with a recoverable configuration error before any
  filesystem writes for the export run.

### Requirement: Page index entry schema
The system SHALL include a deterministic description for each indexed page using
metadata already available from the export flow.

| Field | Type | Required | Source and omission rule |
| --- | --- | --- | --- |
| `path` | string | yes | Export-root-relative Markdown file path using `/` separators, including the rendered `.md` filename, with no leading slash or `./`. |
| `confluence_page_id` | string | yes | Confluence page id from the fetched page. |
| `title` | string | yes | Confluence page title from the fetched page. |
| `space_key` | string | yes | Confluence space key from the fetched page. |
| `space_name` | string | no | Confluence space name; omit when unavailable or empty. |
| `type` | string | no | Confluence content type; omit when unavailable or empty. |
| `created` | string | no | Creation timestamp; omit when unavailable or empty. |
| `created_by` | string | no | Creator display name; omit when unavailable or empty. |
| `last_modified` | string | no | Last-modified timestamp; omit when unavailable or empty. |
| `last_modified_by` | string | no | Last-modifying display name; omit when unavailable or empty. |
| `version` | integer | no | Confluence page version number; omit when unavailable. |
| `ancestors` | string array | no | Ancestor titles in Confluence order; omit when unavailable or empty. |
| `webui_url` | string | no | Confluence web UI URL; omit when unavailable or empty. |
| `tinyui_url` | string | no | Confluence tiny UI URL; omit when unavailable or empty. |

#### Scenario: Indexed page entry contains page description
- **WHEN** an exported page has an output path, id, title, space key, space
  name, content type, creation timestamp, creator display name, last-modified
  timestamp, last-modifying display name, version, ancestor titles, web UI URL,
  and tiny UI URL
- **THEN** the corresponding index entry contains `path`,
  `confluence_page_id`, `title`, `space_key`, `space_name`, `type`, `created`,
  `created_by`, `last_modified`, `last_modified_by`, `version`, `ancestors`,
  `webui_url`, and `tinyui_url`.

#### Scenario: Required index fields are always emitted
- **WHEN** a page is included in the aggregate page index
- **THEN** its entry contains `path`, `confluence_page_id`, `title`, and
  `space_key`.

#### Scenario: Missing required index field fails safely
- **WHEN** a page selected for the aggregate page index lacks a non-empty
  required index field
- **THEN** the exporter fails with a recoverable error and does not create or
  replace or remove `pages.yml`.

#### Scenario: Unavailable optional index fields are omitted
- **WHEN** an optional page value is missing or empty
- **THEN** the exporter omits that field from the index entry rather than
  emitting an empty scalar.

#### Scenario: Index path is serialized portably
- **WHEN** an indexed page is rendered to a nested Markdown path on any platform
- **THEN** the entry `path` is export-root-relative, uses `/` separators,
  includes the rendered `.md` filename, and has no leading slash or `./`.

#### Scenario: Ancestors are structured in the index
- **WHEN** an indexed page contains ancestor titles
- **THEN** the `ancestors` field is serialized as an ordered array preserving
  the ancestor order from Confluence.

### Requirement: Page index is deterministic and parseable
The system SHALL produce deterministic, parseable YAML index output for script
consumers.

#### Scenario: Page index order is stable
- **WHEN** an export run indexes multiple pages
- **THEN** page entries are ordered lexicographically by the serialized `path`
  field.

#### Scenario: YAML-sensitive index values remain parseable
- **WHEN** indexed page values contain YAML-sensitive text
- **THEN** the generated YAML index parses successfully and preserves those
  values as strings or the intended structured values.

### Requirement: Page index reflects the current export scope
The system SHALL describe all pages in the current export scope whose output path
is known and whose export scope completes successfully.

#### Scenario: Unchanged pages remain indexed
- **WHEN** a page is part of the current export scope but its Markdown file is
  skipped because it is unchanged
- **THEN** the page still appears in the aggregate page index.
