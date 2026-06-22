## ADDED Requirements

### Requirement: Default timestamp front matter
The system SHALL include Confluence page creation and last-modified timestamps
in the YAML front matter of exported Markdown pages by default.

#### Scenario: Page export includes timestamp metadata by default
- **WHEN** a page is exported with default export configuration
- **THEN** the Markdown file begins with YAML front matter containing
  `confluence_created` and `confluence_last_modified` when those values are
  available from Confluence.

#### Scenario: Timestamp front matter can be disabled
- **WHEN** `export.page_metadata_in_frontmatter` is explicitly set to `false`
- **THEN** the exporter does not emit API-derived `confluence_created` or
  `confluence_last_modified` keys in the YAML front matter.

### Requirement: Timestamp front matter fields
The system SHALL keep page front matter metadata limited to creation and
last-modified timestamps for this change.

#### Scenario: Only timestamp metadata is emitted
- **WHEN** the fetched page contains id, title, space, type, authors, version,
  ancestors, creation timestamp, and last-modified timestamp
- **THEN** API-derived page metadata in Markdown front matter is limited to
  `confluence_created` and `confluence_last_modified`.

#### Scenario: Optional timestamp metadata is omitted
- **WHEN** a creation or last-modified timestamp is missing or empty in the
  fetched page
- **THEN** the exporter omits that front matter key rather than emitting an
  empty scalar.

### Requirement: Timestamp front matter remains valid YAML
The system SHALL produce YAML front matter that can be parsed as YAML regardless
of timestamp text content returned by Confluence.

#### Scenario: YAML-sensitive timestamps remain parseable
- **WHEN** timestamp metadata contains YAML-sensitive characters, implicit
  scalar values, quotes, colons, brackets, or line breaks
- **THEN** the YAML front matter parses successfully and preserves those values
  as strings.

### Requirement: Empty front matter is omitted
The system SHALL omit YAML front matter delimiter lines when no front matter
fields remain after all front matter sources, omissions, and precedence rules
are applied.

#### Scenario: No delimiters for empty front matter
- **WHEN** all front matter sources have been evaluated for a page and the
  emitted front matter field set is empty
- **THEN** the exported Markdown does not include opening or closing `---`
  front matter delimiter lines.

### Requirement: Existing front matter precedence is preserved
The system SHALL preserve existing page-property behavior when adding
API-derived timestamp metadata.

#### Scenario: Page properties override timestamp metadata
- **WHEN** page properties produce `confluence_created` or
  `confluence_last_modified`
- **THEN** the page property value is emitted and the API-derived value for that
  key is not emitted.
