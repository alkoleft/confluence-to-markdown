## Context

The exporter already renders YAML front matter before the page title and body,
and it already has an `export.page_metadata_in_frontmatter` setting. That
setting is currently disabled by default and the emitted API-derived page
metadata is limited to page id, space key, content type, timestamps, authors,
and version when users explicitly enable it.

For this change, front matter should stay intentionally small: only creation
and last-modified timestamps are part of the new default page metadata contract.
Other page fields, attachment details, comments, labels, authors, URLs, and
hierarchy remain owned by their existing behavior or future explicit changes.

The exporter does not currently produce a single machine-readable catalog of
pages in the current export scope. Consumers that need an overview must scan
Markdown files or read internal state files. This change adds a public page
index output owned by export orchestration and filesystem writing.

## Goals / Non-Goals

**Goals:**
- Enable page metadata front matter by default for exported pages.
- Emit a deterministic YAML metadata schema for creation and last-modified
  timestamps already available on the fetched `Page` model.
- Emit a deterministic aggregate page index for every page in the current
  export scope whose output path is known, including unchanged pages skipped
  during Markdown rewriting.
- Support YAML index serialization by default, with an option to disable the
  index.
- Keep user-authored page properties authoritative when they define the same
  front matter key.
- Cover the behavior through public rendering/export/config tests.

**Non-Goals:**
- Do not add broad Confluence metadata expansion for labels, owners, watches, or
  restrictions unless required by a field in this change.
- Do not add page id, title, space, content type, author, version, ancestor,
  attachment, comment, or label fields to the front matter metadata contract.
- Do not change page path rendering, attachment export, comment sidecar output,
  URL front matter modes, or page properties formats beyond key precedence
  interactions.
- Do not include full page bodies, attachment inventories, comment bodies, or
  lockfile internals in the public page index.
- Do not add JSON index serialization or write `pages.json`.

## Decisions

1. Default the existing setting to enabled.

   `ExportConfig::default().page_metadata_in_frontmatter` should become `true`.
   The existing config and environment setting remains available so users who
   require sparse output can set it to `false`.

   Alternative considered: add a new flag for the expanded schema. That would
   duplicate the existing setting and make the output contract harder to reason
   about.

2. Reuse the current page model boundary.

   The implementation should use only fields already present on `Page`:
   `metadata.created` and `metadata.last_modified`.

   Alternative considered: include all metadata currently available on `Page`,
   such as id, title, space, authors, version, and ancestors. That would create
   a noisy front matter schema before there is a concrete need for those fields.

3. Keep scalar serialization simple and YAML-safe.

   Timestamp values should continue to be written as YAML-safe strings and
   omitted when absent or empty. The renderer should assemble front matter
   fields first, then write delimiter lines only when at least one field is
   present.

   Alternative considered: parse and normalize timestamps into a new date type.
   That is unnecessary because the exporter can preserve Confluence's timestamp
   text as source metadata.

4. Keep page property precedence.

   If page properties already provide `confluence_created` or
   `confluence_last_modified`, the renderer should not overwrite it with
   API-derived metadata. This preserves the existing page-property override
   contract.

   Alternative considered: always prefer API metadata. That would make system
   fields more predictable but would break established page-property behavior.

5. Add an export-owned page index.

   After export orchestration has resolved page paths and page metadata, it
   should write one index file under the export output root. The index should be
   a stable object with a `pages` array. Each entry should include the exported
   page path, Confluence page id, title, and space key as required non-empty
   fields. Optional fields should include space name, content type, creation
   timestamp, creator display name, last-modified timestamp, last-modifying
   display name, version, ancestor titles, and source URLs when available from
   the already fetched page/export-flow data. The serialized `path` should be
   export-root-relative, use `/` separators on every platform, include the
   rendered `.md` filename, and have no leading slash or `./`. Missing required
   index data should fail recoverably without creating, replacing, or removing
   `pages.yml`.

   Alternative considered: derive the index by scanning rendered Markdown after
   export. That couples the index to Markdown formatting and fails when metadata
   front matter is disabled.

6. Make the index output explicit.

   Add boolean `export.page_index` for aggregate index output, defaulting to
   `true`. Use the deterministic file name `pages.yml` at the output root. When
   cleanup of stale outputs is enabled, disabling the index should remove stale
   `pages.yml` so scripts do not consume obsolete data.

   The configuration boundary should follow existing export config behavior:
   config key `export.page_index`, environment variable
   `CME_EXPORT__PAGE_INDEX`, and any matching config command plumbing use the
   same boolean parsing as other export booleans. Invalid values should fail as
   recoverable configuration errors before any filesystem writes for the export
   run.

   Alternative considered: support multiple serialization formats. That is
   unnecessary for the current requirement and creates extra configuration
   without adding new information.

7. Write or clean up the index only after successful export scope completion.

   The page index should be written after export orchestration has resolved the
   current scope and page output paths. If a fatal page fetch, render, or write
   error aborts the export, the exporter should not create, replace, or remove
   `pages.yml` based on partial current-run state. A successful export scope
   with no indexable pages should still write `pages.yml` with an empty `pages`
   array when `export.page_index` is enabled. Index serialization or filesystem
   write failures should be recoverable and leave any existing `pages.yml`
   unchanged, without leaving a partial new index file.

   Alternative considered: write a partial index as pages complete. That can be
   useful for diagnostics, but it makes the public index ambiguous for scripts
   that expect it to describe a completed export scope.

## Risks / Trade-offs

- Exact-output consumers may see changed Markdown files by default -> retain the
  existing disable setting and update tests/docs to call out the new default.
- Manual YAML writing can mishandle timestamp-like strings -> keep serialization
  helpers focused and validate front matter by parsing it in tests.
- Some Confluence responses may omit history or version timestamps -> skip
  unavailable optional fields rather than emitting empty strings.
- Pages can have no front matter fields after optional values are skipped or
  disabled -> omit the entire front matter block instead of writing empty
  delimiter lines.
- Field naming can become hard to change later -> use the existing
  `confluence_*` namespace and add only the two requested timestamp keys to the
  default contract.
- The index may diverge from Markdown front matter if it has a broader schema ->
  treat it as the intentionally richer aggregate catalog and test it through
  export output files.
- Index behavior with skipped unchanged pages can be ambiguous -> define the
  index as the pages in the current export scope whose output path is known,
  including unchanged pages when they are part of the run.
- Stale index files can mislead downstream scripts after disabling the index ->
  remove stale `pages.yml` only after successful scope completion when cleanup is
  enabled.
- Fatal export errors can otherwise leave a partial current-run index -> create,
  replace, or remove `pages.yml` only after successful scope completion.
- Index serialization or write failures can corrupt the public catalog -> write
  atomically enough that existing `pages.yml` remains unchanged on failure.
