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
- **WHEN** `export.skip_unchanged` is enabled, the current page version and rendered Markdown path match the lockfile, and the rendered link target for a referenced selected attachment differs because that attachment's rendered path or configured attachment href style differs from recorded rendering state, or because the page has current rendered-link state that is missing from a legacy lockfile
- **THEN** the system rewrites the page Markdown so it points to the current rendered attachment target and records the new page state after the write succeeds.

#### Scenario: Legacy draw.io-derived Markdown refreshes once
- **WHEN** `export.skip_unchanged` is enabled, a page contains a draw.io macro, the current page version and rendered Markdown path match the lockfile, and lockfile state lacks the current draw.io file-link rendering metadata or records legacy diagram-derived rendering
- **THEN** the system rewrites the page Markdown using draw.io file-link rendering and records the current draw.io rendering state after the write succeeds.

### Requirement: Rerun attachment refresh decisions
The system SHALL refresh selected attachments independently from page Markdown
refresh decisions.

#### Scenario: Changed attachment on unchanged page is downloaded
- **WHEN** a selected attachment belongs to a page whose Markdown output is otherwise unchanged, the rendered attachment path matches the recorded attachment path, and the attachment version or recorded identity differs from lockfile state
- **THEN** the system downloads that attachment and records its new attachment state after the file write succeeds.

#### Scenario: Untracked selected attachment is downloaded
- **WHEN** a selected attachment belongs to a page whose Markdown output is otherwise unchanged and the page lockfile state has no prior entry for that attachment
- **THEN** the system downloads that attachment and records its attachment state after the file write succeeds.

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

#### Scenario: Equivalent normalized attachment paths are not stale
- **WHEN** a selected attachment's recorded path differs from its rendered path only by path normalization such as `.` segments or platform separators and both paths resolve to the same output file
- **THEN** the system does not download or remove the attachment solely because the recorded path string differs.
- **AND** the system records the normalized current attachment path after confirming the local file exists.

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

#### Scenario: Moved draw.io source or preview path refreshes files and links
- **WHEN** a page contains a draw.io macro, the selected draw.io source or preview attachment's rendered path differs from recorded attachment state, and the page Markdown file otherwise matches lockfile state
- **THEN** the system downloads the draw.io attachment to the current path.
- **AND** the system rewrites page Markdown so rendered draw.io source or preview links target the current path.
- **AND** stale cleanup for the previous recorded draw.io attachment path follows attachment stale-output cleanup rules.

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

#### Scenario: Unchanged comment sidecar is skipped
- **WHEN** comment export is enabled, the current rendered comments produce sidecar content, the rendered sidecar path, configured comment export mode, and rendered sidecar fingerprint match recorded companion-artifact state, and the local sidecar file exists
- **THEN** the system skips writing that comment sidecar.

#### Scenario: Comment comparison failure preserves prior sidecar state
- **WHEN** comment export is enabled and fetching comments, fetching replies, rendering comments, or computing the sidecar fingerprint fails before the current sidecar can be compared or written
- **THEN** the system preserves the previous companion-artifact state for the comment sidecar.
- **AND** the system records page or attachment state only for outputs that were independently written, safely removed, or confirmed unchanged.

#### Scenario: Empty comment sidecar cleans recorded stale output
- **WHEN** comment export is enabled, the current rendered comments produce no sidecar content, a prior comment sidecar path is recorded, and stale-output cleanup is enabled
- **THEN** the system removes the recorded sidecar file only if it resolves safely under the output root and removes or marks absent the sidecar artifact state after cleanup succeeds.

#### Scenario: Empty comment sidecar with cleanup disabled preserves prior state
- **WHEN** comment export is enabled, the current rendered comments produce no sidecar content, a prior comment sidecar path is recorded, and stale-output cleanup is disabled
- **THEN** the system leaves the previous sidecar file untouched and preserves prior sidecar artifact state so a later cleanup-enabled rerun can remove it.

#### Scenario: Disabled comment export cleans recorded stale output
- **WHEN** comment export is disabled, a prior comment sidecar path is recorded, and stale-output cleanup is enabled
- **THEN** the system removes the recorded sidecar file only if it resolves safely under the output root and removes or marks absent the sidecar artifact state after cleanup succeeds.

#### Scenario: Equivalent normalized sidecar paths are not stale
- **WHEN** a recorded comment sidecar path differs from the current rendered sidecar path only by path normalization such as `.` segments or platform separators and both paths resolve to the same output file
- **THEN** the system does not rewrite or remove the sidecar solely because the recorded path string differs.
- **AND** the system records the normalized current sidecar path after confirming the rendered sidecar content and local file still match.

#### Scenario: Disabled comment export with cleanup disabled preserves prior state
- **WHEN** comment export is disabled, a prior comment sidecar path is recorded, and stale-output cleanup is disabled
- **THEN** the system leaves the previous sidecar file untouched and preserves prior sidecar artifact state so a later cleanup-enabled rerun can remove it.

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

#### Scenario: Equivalent normalized page paths are not stale
- **WHEN** a recorded page Markdown path differs from the current rendered Markdown path only by path normalization such as `.` segments or platform separators and both paths resolve to the same output file
- **THEN** the system does not rewrite or remove the page Markdown solely because the recorded path string differs.
- **AND** the system records the normalized current page Markdown path after confirming the local file exists.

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
