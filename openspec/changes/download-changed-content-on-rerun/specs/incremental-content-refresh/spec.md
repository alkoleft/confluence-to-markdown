## ADDED Requirements

### Requirement: Rerun page refresh decisions
The system SHALL decide repeated page export work from current Confluence page
state, lockfile state, configured output paths, and local Markdown file
existence.

#### Scenario: Unchanged page output is skipped
- **WHEN** `export.skip_unchanged` is enabled, the current page version and rendered Markdown path match the lockfile, and the Markdown file exists
- **THEN** the system skips rewriting that Markdown file while still evaluating selected related outputs for refresh.

#### Scenario: Skip unchanged disabled performs full export
- **WHEN** `export.skip_unchanged` is disabled for a repeated export
- **THEN** the system does not use lockfile freshness to skip the page Markdown write or selected related-output writes for that page.

#### Scenario: Changed page output is refreshed
- **WHEN** `export.skip_unchanged` is enabled and the current page version differs from the lockfile entry
- **THEN** the system rewrites the page Markdown and records the new page state after the write succeeds.

#### Scenario: Moved or missing page output is refreshed
- **WHEN** `export.skip_unchanged` is enabled and the rendered Markdown path differs from the lockfile entry, or the recorded Markdown file is missing
- **THEN** the system writes the Markdown file at the current rendered path and records the new page state after the write succeeds.

#### Scenario: Changed rendered link target refreshes Markdown
- **WHEN** `export.skip_unchanged` is enabled, the current page version and rendered Markdown path match the lockfile, and the rendered link target for a referenced selected attachment differs because that attachment's rendered path differs from recorded attachment state
- **THEN** the system rewrites the page Markdown so it points to the current rendered attachment target and records the new page state after the write succeeds.

### Requirement: Rerun attachment refresh decisions
The system SHALL refresh selected attachments independently from page Markdown
refresh decisions.

#### Scenario: Changed attachment on unchanged page is downloaded
- **WHEN** a selected attachment belongs to a page whose Markdown output is otherwise unchanged, the rendered attachment path matches the recorded attachment path, and the attachment version or recorded identity differs from lockfile state
- **THEN** the system downloads that attachment and records its new attachment state after the file write succeeds.

#### Scenario: Unknown attachment version is downloaded
- **WHEN** a selected attachment has no current Confluence version value
- **THEN** the system treats that attachment as changed, downloads it, and does not record the unknown version as a normal numeric version match.

#### Scenario: Missing attachment file is downloaded
- **WHEN** a selected attachment matches lockfile state but its local exported file is missing
- **THEN** the system downloads that attachment again and keeps the page eligible for a successful lockfile update.

#### Scenario: Moved attachment path refreshes current output
- **WHEN** a selected attachment's rendered path differs from the recorded attachment path
- **THEN** the system downloads the attachment to the current path.
- **AND** if stale-output cleanup is enabled and the previous recorded path resolves safely under the output root, the system removes the previous exported attachment file after the current file write succeeds and records the new path only after the cleanup succeeds.
- **AND** if stale-output cleanup is disabled, the system records the new path after the file write succeeds and leaves the previous exported attachment file untouched.

#### Scenario: Unchanged attachment file is skipped
- **WHEN** a selected attachment matches lockfile state and its local exported file exists
- **THEN** the system skips downloading that attachment.

#### Scenario: Attachment export disabled remains disabled
- **WHEN** `export.attachments_export` disables attachment export
- **THEN** the system does not download attachments or require attachment lockfile entries to consider the page export complete.

#### Scenario: Changed draw.io source or preview refreshes files without Markdown rewrite
- **WHEN** a page contains a draw.io macro, the selected draw.io source or preview attachment has changed or is missing locally, the rendered draw.io attachment paths match recorded attachment paths, and the page Markdown file otherwise matches lockfile state
- **THEN** the system downloads the changed draw.io attachment files.
- **AND** the system does not rewrite page Markdown solely because the draw.io attachment identity, version, or local file state changed.

### Requirement: Draw.io file and link rendering
The system SHALL export draw.io source and preview attachments as files and
rendered links without generating Mermaid or other diagram-derived Markdown from
draw.io source content.

#### Scenario: Draw.io macro renders file links
- **WHEN** a page contains a draw.io macro and the configured attachment export mode selects its draw.io source or preview attachments
- **THEN** the system exports the selected draw.io files according to attachment export rules.
- **AND** the page Markdown contains rendered links or previews that target the exported draw.io files.
- **AND** the page Markdown does not contain Mermaid or other diagram-derived Markdown generated from draw.io source content.

### Requirement: Rerun companion artifact refresh decisions
The system SHALL refresh generated companion artifacts when their source content
or required local files change, even if the Confluence page version is unchanged.

#### Scenario: Changed comment sidecar is written
- **WHEN** comment export is enabled, the current rendered comments produce sidecar content, the rendered sidecar path matches the recorded sidecar path, and the rendered comment sidecar content or configured comment export mode differs from recorded companion-artifact state
- **THEN** the system writes the current comment sidecar and records its new artifact state after the write succeeds.

#### Scenario: Moved comment sidecar path refreshes current output
- **WHEN** comment export is enabled and the rendered sidecar path differs from the recorded sidecar path
- **THEN** the system writes the sidecar at the current path.
- **AND** if stale-output cleanup is enabled and the previous recorded sidecar path resolves safely under the output root, the system removes the previous sidecar file after the current sidecar write succeeds and records the new path only after the cleanup succeeds.
- **AND** if stale-output cleanup is disabled, the system records the new sidecar path after the write succeeds and leaves the previous sidecar file untouched.

#### Scenario: Missing comment sidecar is written
- **WHEN** comment export is enabled, lockfile state says the comment sidecar is unchanged, and the sidecar file is missing locally
- **THEN** the system writes the current comment sidecar again.

#### Scenario: Empty comment sidecar cleans recorded stale output
- **WHEN** comment export is enabled, the current rendered comments produce no sidecar content, a prior comment sidecar path is recorded, and stale-output cleanup is enabled
- **THEN** the system removes the recorded sidecar file only if it resolves safely under the output root and removes or marks absent the sidecar artifact state after cleanup succeeds.

#### Scenario: Disabled comment export cleans recorded stale output
- **WHEN** comment export is disabled, a prior comment sidecar path is recorded, and stale-output cleanup is enabled
- **THEN** the system removes the recorded sidecar file only if it resolves safely under the output root and does not record that sidecar as current for the repeated export.

### Requirement: Incremental export state recording
The system SHALL record stable comparison metadata for pages, selected
attachments, and companion artifacts without exposing adapter internals or unsafe
paths.

#### Scenario: Successful rerun records all current selected outputs
- **WHEN** a repeated export completes all required writes for a page
- **THEN** the lockfile records the current page state, selected attachment states, and companion-artifact states for later comparison.

#### Scenario: Existing lockfiles without new metadata remain usable
- **WHEN** a lockfile created before attachment metadata or companion-artifact state exists is loaded
- **THEN** the system preserves usable page and attachment state and conservatively refreshes only missing or untracked attachment metadata and companion-artifact state.

#### Scenario: Failed related output does not record fresh state
- **WHEN** an attachment download, Markdown write, companion-artifact write, or stale-output cleanup fails
- **THEN** the system does not record that failed output as current in the lockfile.

#### Scenario: Unsafe recorded paths are rejected
- **WHEN** lockfile state or rendered output paths would escape the configured output directory
- **THEN** the system rejects those paths instead of reading, writing, deleting, or trusting files outside the output root.

#### Scenario: Unsafe recorded stale cleanup path preserves prior state
- **WHEN** a previously recorded stale attachment or companion-artifact path would escape the configured output directory during cleanup
- **THEN** the system rejects the cleanup before deleting any file outside the output root.
- **AND** the system does not record the replacement or absent stale output as current until the unsafe recorded path is resolved.
