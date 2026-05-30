## ADDED Requirements

### Requirement: Markdown conversion
The system SHALL convert Confluence storage HTML into Markdown for exported pages.

#### Scenario: Basic rich text conversion
- **WHEN** a fetched page contains headings, paragraphs, links, lists, tables, images, code, or emphasis in storage HTML
- **THEN** the exported file contains Markdown representing the supported HTML elements.

### Requirement: Document title rendering
The system SHALL include the Confluence page title as a top-level Markdown heading when document-title rendering is enabled.

#### Scenario: Include document title
- **WHEN** `export.include_document_title` is true
- **THEN** the exported Markdown begins its content body with `# <page title>` after front matter.

#### Scenario: Omit document title
- **WHEN** `export.include_document_title` is false
- **THEN** the exported Markdown does not add a generated top-level heading.

### Requirement: Front matter metadata
The system SHALL write YAML front matter containing Confluence page metadata.

#### Scenario: Page metadata output
- **WHEN** a page is exported
- **THEN** the Markdown file includes front matter with at least the Confluence page id and space key.

#### Scenario: Optional web URL metadata
- **WHEN** the Confluence API response contains a web UI link
- **THEN** the Markdown front matter includes the Confluence web URL.

### Requirement: Configurable page path
The system SHALL render exported page paths from a configurable template.

#### Scenario: Default page path
- **WHEN** no page path template is configured
- **THEN** the system writes the page to `{space_key}/{page_title}.md` under the output path.

#### Scenario: Ancestor path token
- **WHEN** the page path template contains `{ancestor_titles}`
- **THEN** the system replaces it with a slash-separated sanitized ancestor title path.

### Requirement: Filesystem-safe paths
The system SHALL sanitize path segments before writing exported files.

#### Scenario: Invalid filename characters
- **WHEN** a page title contains characters invalid in common filesystems
- **THEN** the rendered filename replaces those characters with safe substitutes.
