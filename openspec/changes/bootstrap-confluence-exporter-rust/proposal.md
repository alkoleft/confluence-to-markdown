## Why

The repository needs an explicit starting contract for a Rust implementation of
`Spenhouet/confluence-markdown-exporter` before the codebase grows into a direct port.
The first step should establish a usable export path and clear boundaries for later
feature parity work.

## What Changes

- Create a Rust CLI application for exporting Confluence content to Markdown.
- Support the initial command families needed for export: pages, pages with descendants, spaces, configuration, and version.
- Implement Confluence REST API traversal for page, descendant, and space export scopes.
- Convert Confluence storage HTML to Markdown and write files to a configurable output layout.
- Provide configuration and authentication inputs through config file, environment variables, and CLI overrides.
- Document unsupported parity areas so follow-up changes can add them deliberately.

## Capabilities

### New Capabilities

- `confluence-export-cli`: CLI commands and configuration behavior for invoking exports.
- `confluence-content-fetching`: URL parsing and Confluence REST API traversal for pages, descendants, and spaces.
- `markdown-export-output`: Markdown conversion, front matter, path rendering, and filesystem output.

### Modified Capabilities

None.

## Impact

- Adds a new Rust Cargo application and library modules under `src/`.
- Adds runtime dependencies for CLI parsing, async HTTP, serialization, config paths, and HTML-to-Markdown conversion.
- Adds an OpenSpec change under `openspec/changes/bootstrap-confluence-exporter-rust/`.
- Does not cover attachments, incremental lockfiles, Jira enrichment, interactive configuration, or full Confluence macro parity.
