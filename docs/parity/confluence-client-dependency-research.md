# Confluence Client Dependency Research

## Decision

Do not replace the current direct `reqwest` Confluence client during
`complete-python-exporter-parity`.

The current Rust exporter needs tight control over URL parsing, context-path
handling, authentication lookup, v1 `/rest/api/content` storage-body export, and
Server/Data Center compatibility. The available Confluence crates either target
a narrower Cloud REST v2 surface, expose old XML/RPC-era behavior, or are CLI
tools rather than reusable client libraries.

## Candidates Reviewed

### `jc-conf`

- Version reviewed: `0.2.0`
- Source: <https://docs.rs/crate/jc-conf/latest>
- Fit: best candidate for a future Cloud-only spike.
- Limitation: the crate is explicitly a typed client for Confluence Cloud REST
  v2. Its page body path is ADF-oriented by default, while this exporter
  currently consumes Confluence storage HTML through v1-compatible content
  responses.

### `confluence`

- Version reviewed: `0.4.1`
- Source: <https://docs.rs/crate/confluence/latest>
- Fit: not suitable.
- Limitation: the API is session/RPC/XML oriented and depends on old `reqwest`
  0.9-era plumbing, which does not match the current async REST client boundary.

### `lib-client-confluence`

- Version reviewed: `0.1.0`
- Source: <https://docs.rs/lib-client-confluence/latest/lib_client_confluence/all.html>
- Fit: not suitable as a default dependency.
- Limitation: early 0.x crate with limited documentation and BSL-1.0 licensing,
  which is a poor default for this open-source exporter without a dedicated
  licensing decision.

### `atlas-confluence`

- Version reviewed: `0.2.0`
- Source: <https://docs.rs/atlas-confluence/latest/atlas_confluence/>
- Fit: not suitable as a default dependency.
- Limitation: the documented public surface is very small and does not show the
  export-specific contracts needed for parity.

### `confluence-cli`

- Version reviewed: `0.1.10`
- Source: <https://docs.rs/crate/confluence-cli/latest>
- Fit: useful as behavioral evidence, not as a library dependency.
- Limitation: docs.rs marks it as not a library. It is a separate CLI with its
  own workflow and storage model.

## Follow-up Option

If the project later decides to support a Cloud REST v2 mode separately from the
current parity path, run a bounded spike against `jc-conf` for:

- page fetch by id;
- space key resolution;
- attachment listing/download;
- storage HTML availability through `body-format=storage`;
- authentication and base URL handling for Atlassian Cloud.

That spike should not block the current Python parity work.
