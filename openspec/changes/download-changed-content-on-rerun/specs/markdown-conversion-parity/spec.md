## ADDED Requirements

### Requirement: Draw.io file-link rendering
The system SHALL render draw.io macros as Markdown links or previews targeting
the exported draw.io source and preview attachments, without generating Mermaid
or other diagram-derived Markdown from draw.io source content.

#### Scenario: Draw.io macro renders file links
- **WHEN** a page contains a draw.io macro, the configured attachment export mode selects its draw.io source or preview attachments, and the draw.io source attachment contains embedded `mermaidData`
- **THEN** the system exports the selected draw.io files according to attachment export rules.
- **AND** the page Markdown contains rendered links or previews that target the exported draw.io files.
- **AND** the page Markdown does not contain a Mermaid code fence, extracted Mermaid diagram text, or other diagram-derived Markdown generated from draw.io source content.
