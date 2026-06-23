## 1. Regression Coverage

- [x] 1.1 Add export orchestration tests for rerunning an unchanged page while still evaluating related outputs.
- [x] 1.2 Add a rerun test where a changed page version rewrites Markdown and updates lockfile state.
- [x] 1.3 Add rerun tests where moved and missing page Markdown outputs are refreshed and lockfile state is updated.
- [x] 1.4 Add rerun tests where changed, missing, unchanged, unknown-version, moved-path, and disabled-export selected attachments are handled independently from the page Markdown decision.
- [x] 1.5 Add rerun tests for stale attachment path cleanup success, cleanup disabled, and cleanup failure preserving prior lockfile state.
- [x] 1.6 Add a rerun test where a changed draw.io source or preview attachment is downloaded without regenerating page Markdown when rendered links and page state are unchanged.
- [x] 1.7 Add rerun tests where changed, missing, unchanged, moved-path, mode-changed, disabled, and now-empty comment sidecars are handled through observable files and lockfile state.
- [x] 1.8 Add rerun tests for stale sidecar cleanup success, cleanup disabled, and cleanup failure preserving prior lockfile state.
- [x] 1.9 Add a rerun test showing `export.skip_unchanged=false` preserves full export behavior instead of applying incremental skip decisions.
- [x] 1.10 Add failure-path tests proving failed Markdown writes, attachment downloads, comment fetch/reply fetch/fingerprint computation, companion-artifact writes, and stale-output cleanup do not record fresh lockfile state for the failed output.
- [x] 1.11 Add safe-path rejection tests for recorded or rendered page, attachment, and companion-artifact paths that would escape the output root, including stale cleanup preserving prior state when a recorded stale path is unsafe.
- [x] 1.12 Add a rerun test where a referenced attachment path change rewrites page Markdown so rendered links point to the current attachment target.
- [x] 1.13 Add a draw.io rendering test using a source attachment with embedded `mermaidData`, proving draw.io macros export selected files/links without Mermaid fences, extracted Mermaid diagram text, or other diagram-derived Markdown in page output.
- [x] 1.14 Add a rerun test where a moved draw.io source or preview path downloads the current file, rewrites page Markdown to the new source/preview hrefs, and applies attachment stale-output cleanup rules.
- [x] 1.15 Add a rerun test where existing lockfile state lacks current draw.io file-link rendering metadata or records legacy diagram-derived rendering, causing one Markdown rewrite to migrate the page to draw.io file-link rendering.

## 2. Export State Model

- [x] 2.1 Extend attachment lockfile entries with defaulted metadata needed to distinguish known versions from unknown versions and compare stable attachment identity.
- [x] 2.2 Extend page lockfile entries with defaulted companion-artifact metadata for path, mode or kind, and deterministic content fingerprint.
- [x] 2.3 Add lockfile compatibility tests proving existing v2 page and attachment state loads when attachment metadata or companion-artifact metadata is absent.
- [x] 2.4 Add safe-path, stale-cleanup, and local-file-existence helpers for comparing recorded page, attachment, and companion-artifact outputs under the configured output root.
- [x] 2.5 Add attachment comparison helpers that treat missing entries, changed versions, changed paths, changed identities, unknown versions, and missing files as refresh signals.
- [x] 2.6 Add defaulted page-level metadata or equivalent state needed to distinguish current draw.io file-link rendering from legacy diagram-derived Markdown output and preserve old lockfiles.

## 3. Refresh Planning

- [x] 3.1 Introduce an export-layer refresh plan that returns explicit actions for Markdown writes, attachment downloads, comment sidecar writes, and lockfile updates.
- [x] 3.2 Keep ordinary attachment refresh independent from Markdown rewrites when attachment links and paths are unchanged.
- [x] 3.3 Treat draw.io source and preview refresh as attachment refresh, not as a Markdown rewrite trigger when rendered links and page state are unchanged.
- [x] 3.4 Compute deterministic comment sidecar fingerprints from rendered sidecar content without exposing raw Confluence response details in public APIs.
- [x] 3.5 Include comment export mode changes, empty rendered sidecars, disabled comment export, and cleanup-stale decisions in the refresh plan.
- [x] 3.6 Remove draw.io-to-Mermaid or other diagram-derived Markdown transformation logic so draw.io attachments are exported as files/links rather than Markdown conversion inputs.
- [x] 3.7 Include rendered link target changes from moved referenced attachments in the refresh plan's Markdown write decision.
- [x] 3.8 Include legacy or missing draw.io rendering state in the refresh plan as a one-time Markdown rewrite trigger for pages containing draw.io macros.

## 4. Export Orchestration

- [x] 4.1 Refactor `export_page_with_path_renderer` to build and execute the refresh plan instead of returning early on page-level `should_export`.
- [x] 4.2 Download only attachments selected by the refresh plan and preserve existing atomic temporary-file behavior.
- [x] 4.3 Rewrite Markdown when page state changes, Markdown output is missing or moved, or rendered links change; do not rewrite solely for draw.io file content or version changes.
- [x] 4.4 Fetch, write, or safely clean comment sidecars only when the configured comment mode and recorded artifact state require comparison, refresh, or stale-output cleanup.
- [x] 4.5 Safely remove recorded stale attachment or moved-sidecar paths only after replacement writes succeed and `export.cleanup_stale` is enabled.
- [x] 4.6 Safely remove recorded stale sidecar paths for empty or disabled current sidecars when no replacement write exists and `export.cleanup_stale` is enabled.
- [x] 4.7 Stage lockfile state only for outputs successfully written, safely removed as stale, or confirmed unchanged with existing local files.

## 5. Verification And Documentation

- [x] 5.1 Run `cargo fmt --check` and fix formatting if needed.
- [x] 5.2 Run `cargo test` and address any behavior regressions.
- [x] 5.3 Run `cargo clippy --all-targets --all-features` and address actionable diagnostics.
- [x] 5.4 Run `openspec validate download-changed-content-on-rerun --strict`.
- [x] 5.5 Run `openspec status --change download-changed-content-on-rerun` and update this task list or README if implementation changes durable behavior or user-facing documentation.
