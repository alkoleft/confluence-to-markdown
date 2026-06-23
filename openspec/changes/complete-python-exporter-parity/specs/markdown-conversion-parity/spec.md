## ADDED Requirements

### Requirement: Core Markdown conversion parity
The system SHALL implement Confluence storage HTML to Markdown conversion behavior
covered by upstream conversion tests.

#### Scenario: Rich text parity
- **WHEN** a ported test converts headings, paragraphs, links, emphasis, lists, code, blockquotes, or non-breaking spaces
- **THEN** the Rust Markdown output matches the upstream observable output.

#### Scenario: Table parity
- **WHEN** a ported table converter test converts Confluence table HTML
- **THEN** the Rust output preserves the expected Markdown table shape, escaping, and cell content.

### Requirement: Macro conversion parity
The system SHALL implement upstream-tested Confluence macro conversion behavior.

#### Scenario: Alert and panel parity
- **WHEN** a ported alert, custom panel, or status badge test converts Confluence macro HTML
- **THEN** the Rust output matches the expected Markdown callout, emoji, or badge representation.

#### Scenario: Include macro parity
- **WHEN** a ported include or excerpt-include macro test runs in transclusion or inline mode
- **THEN** the Rust converter resolves, strips, falls back, or renders included content according to the upstream observable behavior.

#### Scenario: PlantUML parity
- **WHEN** a ported PlantUML or PlantUML code-block detection test converts storage content
- **THEN** the Rust output detects and renders the expected PlantUML Markdown representation.

#### Scenario: HTML storage macro code block
- **WHEN** Confluence storage content contains an `html` structured macro with an `ac:plain-text-body`
- **THEN** the Rust output renders the plain text body as an `html` fenced code block.

#### Scenario: Code storage macro code block
- **WHEN** Confluence storage content contains a `code` structured macro with a `language` parameter and an `ac:plain-text-body`
- **THEN** the Rust output renders the plain text body as a fenced code block using the macro language.

#### Scenario: Draw.io parity
- **WHEN** a ported draw.io converter test loads, extracts, parses, and formats diagram data
- **THEN** the Rust utility functions preserve Mermaid extraction and JSON parsing behavior for compatibility checks.
- **AND** Markdown-producing draw.io helpers render a Markdown link to the exported draw.io source attachment instead of Mermaid-derived Markdown.
- **AND** when a draw.io preview image href is available, the Rust output places that image before the source link.

### Requirement: Link and image conversion parity
The system SHALL implement upstream-tested link, anchor, image, caption, and
attachment-reference conversion behavior.

#### Scenario: Anchor and page link parity
- **WHEN** a ported link conversion test converts anchors, wiki links, ambiguous titles, or absolute page links
- **THEN** the Rust output matches the expected target, escaping, and disambiguation behavior.

#### Scenario: Image and caption parity
- **WHEN** a ported image conversion test converts Confluence image HTML, error images, captions, or attachment template variables
- **THEN** the Rust output matches the expected Markdown image, caption, and path behavior.

### Requirement: Metadata and front matter parity
The system SHALL implement upstream-tested page metadata, inline comment, page
properties, and Confluence URL front matter behavior.

#### Scenario: Page metadata front matter
- **WHEN** a ported front matter test exports a page with metadata fields
- **THEN** the Rust Markdown front matter contains the expected page id, space, title, URL, labels, timestamps, comments, and related metadata.

#### Scenario: Page properties parity
- **WHEN** a ported page properties test converts page properties tables or reports
- **THEN** the Rust output matches the expected Markdown or Dataview representation.

### Requirement: Formatting and escaping parity
The system SHALL implement upstream-tested escaping and formatting behavior.

#### Scenario: Escaping parity
- **WHEN** a ported test covers square brackets, template placeholders, character classes, font colors, highlights, or status text
- **THEN** the Rust output preserves the expected escaping and formatting.
