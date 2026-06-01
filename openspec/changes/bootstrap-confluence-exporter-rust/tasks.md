## 1. Project Bootstrap

- [x] 1.1 Initialize the Rust Cargo binary/library project with edition 2024 and Rust 1.85 minimum.
- [x] 1.2 Add dependencies for CLI parsing, async HTTP, serialization, config paths, HTML-to-Markdown conversion, and error handling.
- [x] 1.3 Add OpenSpec proposal, design, specs, and task artifacts for the bootstrap change.

## 2. CLI And Configuration

- [x] 2.1 Implement the `ctm` CLI command tree with export commands, singular aliases, config commands, and version.
- [x] 2.2 Implement config loading from defaults and file.
- [x] 2.3 Implement environment and CLI overrides for output path and Confluence credentials.
- [x] 2.4 Implement non-interactive `config list`, `config get`, `config set`, `config path`, and guarded `config reset`.
- [x] 2.5 Ensure command errors are printed to stderr and return non-zero process status.

## 3. Confluence Content Fetching

- [x] 3.1 Implement Confluence Cloud and Server/Data Center URL parsing for page and space URLs.
- [x] 3.2 Implement authenticated REST API requests using Basic Auth and Bearer PAT.
- [x] 3.3 Implement page fetching by id and by title with storage body, version, space, and ancestor expansions.
- [x] 3.4 Implement descendant page fetching for page-tree exports.
- [x] 3.5 Implement paginated space page fetching.
- [x] 3.6 Skip inaccessible child-page listings during descendant traversal while preserving already discovered pages.

## 4. Markdown Export Output

- [x] 4.1 Implement storage HTML to Markdown conversion behind a replaceable module boundary.
- [x] 4.2 Implement generated title rendering controlled by `export.include_document_title`.
- [x] 4.3 Implement YAML front matter with Confluence page metadata.
- [x] 4.4 Implement configurable page path rendering with `{space_key}`, `{page_id}`, `{page_title}`, and `{ancestor_titles}` tokens.
- [x] 4.5 Implement filesystem-safe path segment sanitization.
- [x] 4.6 Write Markdown files under the configured output path.

## 5. Verification

- [x] 5.1 Add unit tests for URL parsing.
- [x] 5.2 Add unit tests for Markdown conversion and metadata output.
- [x] 5.3 Add unit tests for page path rendering and sanitization.
- [x] 5.4 Add or update CLI contract tests for supported export commands and aliases: `pages`, `page`, `pages-with-descendants`, `page-with-descendants`, `spaces`, and `space`.
- [x] 5.5 Add or update CLI/config tests for auth and output override precedence.
- [x] 5.6 Remove or rewrite tests that protect out-of-scope traversal behavior.
- [x] 5.7 Run `cargo fmt --check`.
- [x] 5.8 Run `cargo test`.
- [x] 5.9 Run `cargo clippy --all-targets --all-features`.
- [x] 5.10 Run `openspec validate bootstrap-confluence-exporter-rust --strict`.
- [x] 5.11 Run `openspec status --change bootstrap-confluence-exporter-rust`.

## 6. Documentation

- [x] 6.1 Document the initial CLI usage and authentication options in `README.md`.
- [x] 6.2 Document MVP scope and explicit non-goals for future parity changes.
