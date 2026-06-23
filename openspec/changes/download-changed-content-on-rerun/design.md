## Context

The exporter already has lockfile-backed skip behavior. During `export`, each
page is fetched, rendered to a `RenderedPageExport`, converted to a
`PageLockRecord`, and skipped when `export.skip_unchanged` is enabled and the
lockfile says the page version, output path, and Markdown file still match.

That page-level decision is too coarse for repeated exports. Attachments have
their own Confluence identity, version, and output path, and the lockfile already
stores attachment entries under each page. Comment sidecars depend on inputs that
can change without a page version change. Draw.io source and preview files should
be refreshed as selected attachments, not parsed into Mermaid or other
diagram-derived Markdown during rerun freshness decisions. The new behavior
also supersedes the prior Draw.io conversion behavior from
`markdown-conversion-parity`: draw.io macros render exported files/links rather
than Mermaid or other diagram-derived Markdown. The new behavior should keep the
existing predictable CLI surface while making reruns refresh stale related files.

## Goals / Non-Goals

**Goals:**
- Detect and refresh changed pages, selected attachments including draw.io
  source/previews, and comment sidecars on repeated exports.
- Remove draw.io-to-Mermaid or other diagram-derived Markdown transformation
  from export rendering and rerun refresh behavior so draw.io attachment
  identity, version, or local file changes do not by themselves force Markdown
  rewrites. Draw.io path changes rewrite Markdown only when rendered source or
  preview link targets change.
- Keep unchanged outputs skipped when lockfile state and local files still match.
- Record comparison state only after the corresponding filesystem writes
  succeed.
- Remove stale recorded companion outputs only when they are exporter-managed,
  stay under the output root, and stale cleanup is enabled.
- Keep validation at export-state, Confluence response, and filesystem
  boundaries.
- Preserve existing lockfiles where possible and treat missing new metadata as a
  conservative "refresh once" signal.

**Non-Goals:**
- Add a new CLI mode or broad configuration surface for incremental export.
- Replace the Confluence page discovery flow or attachment selection rules.
- Implement remote checksum or ETag support unless existing Confluence metadata
  is insufficient for a required behavior test.
- Rework Markdown conversion or comment rendering beyond the agreed Draw.io
  file/link rendering contract and rerun refresh decision points.
- Add a broad filesystem cleanup pass for unrecorded attachment, draw.io, or
  sidecar files.

## Decisions

1. Add an export refresh plan between rendering and writing.

   The refresh plan should compare the rendered page, selected attachment list,
   lockfile entries, and local output files. It should produce explicit actions:
   write Markdown, download a subset of attachments, write comment sidecar,
   remove recorded stale outputs, and update lockfile state. This keeps
   orchestration readable and avoids burying cross-file decisions inside
   low-level writers.

   Alternative considered: make `LockfileManager::should_export` return a
   single richer enum. That would keep the decision in one type, but it would
   pull attachment, comments, draw.io, and filesystem concerns into the lockfile
   layer. A small export-layer plan preserves boundaries.

2. Keep attachment refresh independent from page Markdown refresh.

   A selected attachment should download when it has no prior lockfile entry,
   its recorded identity differs from the current Confluence attachment identity,
   its recorded version differs from the current Confluence attachment version,
   its rendered output path differs, its local file is missing, or the current
   attachment version is unknown. Attachment state should preserve whether a
   version was known rather than collapsing unknown into a normal numeric
   version. Ordinary changed attachments do not require Markdown rewrites when
   links and paths are unchanged. Draw.io source or preview changes follow the
   same rule: changed identity, version, rendered path, or missing local files
   refresh the exported files, but do not force Markdown regeneration when the
   rendered links and page state are unchanged.

   Alternative considered: force a full page rewrite whenever any attachment
   changes. That is simpler, but it rewrites unrelated Markdown and obscures
   whether the changed unit was the page body or a file attachment.

   Alternative considered: preserve draw.io source parsing and regenerate
   Mermaid or other diagram-derived Markdown whenever draw.io files change. That
   keeps richer inline diagrams, but it couples attachment freshness to Markdown
   conversion and makes reruns rewrite page output for file-only changes. The
   agreed scope treats draw.io exports as files/links instead.

3. Record companion artifact fingerprints in optional lockfile metadata.

   Comment sidecars need comparison data because Confluence page versions do not
   reliably represent comment and reply changes. Store a deterministic
   fingerprint of the rendered sidecar content, along with its relative path and
   export mode, after a successful write. When the configured mode or rendered
   sidecar path changes, refresh the sidecar and record the new metadata even if
   the rendered text happens to match. When the current mode or comment content
   produces no sidecar, remove the previously recorded sidecar only through safe
   stale-output cleanup and clear or mark the artifact state as absent after
   cleanup succeeds. Missing artifact metadata in existing lockfiles should not
   invalidate page or attachment state; it should only make the affected artifact
   eligible for refresh during the next run.

   Alternative considered: always rewrite comment sidecars when comments are
   enabled. That detects changes, but it loses the "skip unchanged work" property
   and makes repeated runs noisier for backup workflows.

4. Use current Confluence metadata before adding remote probes.

   Page version, resolved rendered path, and recorded rendered link target
   metadata for selected attachments or draw.io source/previews remain the page
   Markdown signal. Missing rendered-link metadata in a legacy lockfile is
   treated as a one-time stale signal when the current page has rendered links,
   so changed link style or path output is not silently blessed. Attachment
   version, id/file id, and resolved rendered path are the attachment signal.
   Comments may require fetching the configured
   comment sets and replies to compute the rendered sidecar fingerprint. Any
   additional remote requests should be introduced only where a behavior test
   shows existing data cannot distinguish stale from fresh output.

5. Stage state updates with writes.

   The lockfile should be updated only with state for outputs that were
   successfully written, safely removed as stale, or confirmed unchanged with an
   existing local file. When a replacement write succeeds but stale cleanup of
   the previous recorded path fails, keep the previous state rather than
   recording the replacement as fully current so a later rerun can retry cleanup.
   A failed attachment, sidecar, or stale-output cleanup operation should leave
   the previous state available so a later rerun can try again. Recorded paths
   are compared after safe normalization so legacy `.` segments or platform
   separators do not turn the current output file into its own stale cleanup
   target.

## Risks / Trade-offs

- Extra API calls for comment sidecars -> Limit comment fetching to configured
  comment modes and only when sidecar state is missing, stale, or must be
  compared to determine freshness.
- Unknown attachment versions -> Treat as changed so local archives do not keep
  potentially stale files forever, and preserve the unknown state explicitly so
  it is not confused with a real version number.
- Lockfile shape growth -> Use defaulted optional fields and compatibility tests
  before considering a lockfile version bump.
- Partial write failures -> Keep existing per-page error handling and stage
  lockfile updates after successful writes so failed outputs are retried.
- Companion-path cleanup could delete the wrong file -> Remove only lockfile
  recorded paths that resolve safely under the configured output root, and only
  when stale cleanup is enabled.
- Draw.io coupling -> Keep draw.io-specific attachment selection and link/path
  refresh logic in export orchestration, and remove diagram-derived Markdown
  replacement from export rendering.
