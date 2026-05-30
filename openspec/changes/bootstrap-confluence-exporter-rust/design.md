## Context

This change starts a Rust implementation of `Spenhouet/confluence-markdown-exporter`.
The source project is a Python CLI that exports Confluence content to Markdown.
The Rust repository is new, so this design establishes module boundaries and the
first executable contract rather than a feature-complete port.

The implementation is a CLI-first application with a reusable library surface. The
domain is I/O-bound: it calls Confluence REST APIs, converts returned storage HTML,
and writes Markdown files. Rust async is used for HTTP operations, while filesystem
writes remain straightforward synchronous operations in the command flow.

## Goals / Non-Goals

**Goals:**

- Provide a runnable Rust CLI with the initial command set: pages, pages with descendants, spaces, config, and version.
- Keep command parsing, configuration, API access, export orchestration, and Markdown conversion in separate modules.
- Support common Confluence Cloud and Server/Data Center page and space URL formats.
- Use explicit error propagation and user-facing stderr messages for failures.
- Create a narrow MVP that can be validated with unit tests and `cargo check/test/clippy`.

**Non-Goals:**

- Full macro parity with the Python exporter.
- Attachment download, rewrite, and cleanup behavior.
- Incremental lockfile or skip-unchanged behavior.
- Jira enrichment.
- Interactive configuration menus.
- Parallel export tuning beyond the async HTTP-ready structure.

## Decisions

1. Use `clap` derive for CLI parsing.

   Rationale: the command surface is stable and subcommand-heavy, and `clap` gives
   typed arguments, aliases, env support, and generated help without custom parsing.
   Alternative considered: handwritten parsing, rejected because it would reduce
   scriptability and increase validation code.

2. Use `tokio` plus `reqwest` for Confluence API calls.

   Rationale: export is network I/O-bound, so async HTTP is the right foundation for
   later controlled concurrency. `reqwest` is the Rust ecosystem default for HTTPS,
   JSON, Basic Auth, Bearer Auth, and timeouts. Alternative considered: blocking
   `ureq`, rejected because descendant and space export will benefit from async
   fan-out if the scope later needs it.

3. Keep configuration as serde-serializable domain data.

   Rationale: config must be loaded from a file, overridden by env/CLI, printed,
   redacted, and updated by `config set`. A typed `AppConfig` keeps this behavior
   explicit. Alternative considered: dynamic JSON-only config, rejected because it
   weakens validation and makes later migrations harder.

4. Start with REST API v1 and a small Confluence domain model.

   Rationale: the Python project already uses v1-compatible endpoints for the core
   flows, and v1 returns the storage HTML expansion needed for Markdown conversion.
   Alternative considered: v2-first implementation, deferred because v2 shape and
   Server/Data Center support need separate compatibility work.

5. Treat HTML-to-Markdown conversion as a replaceable adapter.

   Rationale: the first MVP needs usable Markdown output, while Confluence-specific
   macro parity will require custom preprocessing and converters. The module boundary
   allows replacing or extending the converter without changing API traversal.

## Risks / Trade-offs

- Basic HTML conversion will not preserve every Confluence macro → keep parity gaps
  documented and add macro-specific specs later.
- REST API v1 may not cover all newer Cloud behaviors → isolate API calls in one
  module so v2 support can be added behind the same export contract.
- URL parsing can be brittle across Server/Data Center context paths → add unit tests
  for each supported URL family and keep failures explicit.
- Config keys containing URLs are awkward with dotted `config set` syntax → support
  env/CLI credentials for MVP and revisit persistent auth editing separately.
- Synchronous file writes are acceptable for MVP but may become a bottleneck on large
  spaces → introduce bounded concurrency only after correctness and output contracts
  are stable.
