## Why

Repeated exports currently rely on page lockfile state to skip unchanged pages,
but a page-level skip can miss updates to exported companion content such as
attachments, draw.io sources/previews, and comment sidecars. Users need reruns to
produce a fresh local archive whenever Confluence page content or exported
related files have changed, while still avoiding unnecessary downloads.

## What Changes

- Detect changed export inputs on rerun at the page and companion-content level.
- Refresh Markdown when a page version, rendered Markdown path, or rendered link
  targets change.
- Refresh exported attachments when their Confluence identity, version, output
  path, or missing local file state indicates a change.
- Refresh generated companion artifacts, including comment sidecars, when their
  source content changes.
- Refresh draw.io source and preview files as selected attachments without
  treating their contents as Markdown or Mermaid conversion inputs.
- Keep existing skip-unchanged behavior for pages and files whose recorded state
  still matches the current Confluence data and local output files.
- Preserve the current CLI/config surface unless implementation discovers a
  concrete need for a narrow option.

## Capabilities

### New Capabilities
- `incremental-content-refresh`: Detect and refresh changed pages, exported
  attachments, and generated companion artifacts during repeated exports.

### Modified Capabilities
- `markdown-conversion-parity`: Draw.io macros render exported source/preview
  files as Markdown links or previews instead of Mermaid or other
  diagram-derived Markdown generated from draw.io source content.

## Impact

- Export orchestration: split page skip decisions from companion-content refresh
  decisions so changed related files can be downloaded without forcing unrelated
  work.
- Lockfile/export state: persist enough stable metadata to compare page,
  attachment, and companion-artifact state across runs.
- Confluence API access: use already-fetched page, attachment, version, and
  comment metadata where possible; add bounded fetches only when required to
  detect changes.
- Filesystem writes: update stale or missing Markdown, attachment, and sidecar
  outputs predictably while keeping unsafe paths rejected.
- Tests: add behavior-level regression coverage for reruns with unchanged
  content, changed pages, changed attachments, changed draw.io attachments, and
  changed comment sidecars.
