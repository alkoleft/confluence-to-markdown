## 1. Behavioral Coverage

- [ ] 1.1 Add or update rendering/export tests showing default front matter emits only `confluence_created` and `confluence_last_modified` from API-derived page metadata.
- [ ] 1.2 Add a config/env contract test showing `export.page_metadata_in_frontmatter=false` still suppresses API-derived timestamp metadata.
- [ ] 1.3 Add a YAML parsing regression test for timestamp values containing YAML-sensitive text.
- [ ] 1.4 Add a precedence regression test showing page properties override `confluence_created` and `confluence_last_modified`.
- [ ] 1.5 Add a rendering/export test showing no `---` front matter delimiter lines are emitted when no front matter fields remain.
- [ ] 1.6 Add export tests for default YAML page index, disabled page index, and absence of `pages.json`.
- [ ] 1.7 Add config command and env contract tests for `export.page_index`, `CME_EXPORT__PAGE_INDEX`, supported boolean values, invalid-value errors before export filesystem writes, and absence of a public index format selector.
- [ ] 1.8 Add export tests showing the page index emits required fields, omits unavailable optional fields, keeps ordered ancestor arrays, normalizes nested paths with `/`, sorts by serialized `path`, and remains parseable with sensitive text.
- [ ] 1.9 Add export cleanup tests showing stale `pages.yml` is removed when cleanup is enabled and `export.page_index=false` after successful export completion, and is preserved when cleanup is disabled.
- [ ] 1.10 Add export failure regression tests showing fatal page fetch, render, write, index serialization, or index filesystem write errors do not create, replace, or remove `pages.yml` and leave no partial new index.
- [ ] 1.11 Add an export test showing a successful scope with no indexable pages writes `pages.yml` with `pages: []` when `export.page_index=true`.
- [ ] 1.12 Add an export/index validation test showing a missing required index field fails recoverably without creating, replacing, or removing `pages.yml`.

## 2. Front Matter Rendering

- [ ] 2.1 Limit API-derived page metadata front matter to `confluence_created` and `confluence_last_modified`.
- [ ] 2.2 Keep timestamp front matter YAML-safe and skip missing or empty timestamp values.
- [ ] 2.3 Preserve page-property precedence for the two timestamp metadata keys.
- [ ] 2.4 Render YAML front matter delimiter lines only when at least one front matter field is emitted.
- [ ] 2.5 Change the default `export.page_metadata_in_frontmatter` value to `true` while preserving explicit config-file and environment overrides.

## 3. Page Index Output

- [ ] 3.1 Add boolean `export.page_index` configuration defaulting to `true`, with config-file, environment, and config command override support.
- [ ] 3.2 Reject unsupported `export.page_index` values with recoverable configuration errors before any filesystem writes for the export run.
- [ ] 3.3 Define a serializable page index model with a top-level `pages` array and required `path`, `confluence_page_id`, `title`, and `space_key` fields.
- [ ] 3.4 Add optional index fields sourced only from already fetched page/export-flow data: `space_name`, `type`, `created`, `created_by`, `last_modified`, `last_modified_by`, `version`, `ancestors`, `webui_url`, and `tinyui_url`.
- [ ] 3.5 Serialize `path` as an export-root-relative Markdown file path using `/` separators, no leading slash, no leading `./`, and the rendered `.md` filename.
- [ ] 3.6 Collect index entries from export orchestration for all pages in the current export scope whose output path is known, including unchanged pages that are skipped during Markdown rewriting.
- [ ] 3.7 Sort page index entries lexicographically by serialized `path` before serialization.
- [ ] 3.8 Write `pages.yml` under the export output root only after successful export scope completion, and write no index when `export.page_index=false`.
- [ ] 3.9 Serialize YAML through a structured serializer rather than manual string construction.
- [ ] 3.10 Remove stale `pages.yml` only after successful export scope completion when cleanup is enabled and `export.page_index=false`, and preserve it when cleanup is disabled or the export fails.
- [ ] 3.11 Validate required index fields before writing `pages.yml`; if any required field is missing or empty, return a recoverable error without creating, replacing, or removing the index.
- [ ] 3.12 Write `pages.yml` atomically enough that serialization or filesystem write failures leave any existing index unchanged and do not leave a partial new index.

## 4. Documentation And Validation

- [ ] 4.1 Update README configuration/output documentation to describe timestamp front matter defaults and the aggregate page index.
- [ ] 4.2 Update expected default config snapshots or assertions affected by the new defaults and index settings.
- [ ] 4.3 Run `openspec validate add-page-yaml-frontmatter --strict`.
- [ ] 4.4 Run `openspec status --change add-page-yaml-frontmatter`.
- [ ] 4.5 Run `cargo fmt --check`.
- [ ] 4.6 Run `cargo test`.
- [ ] 4.7 Run `cargo clippy --all-targets --all-features`.
