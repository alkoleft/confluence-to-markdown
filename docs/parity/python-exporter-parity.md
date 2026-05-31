# Python Exporter Parity

This change uses the upstream Python test suite as parity evidence for the Rust
exporter.

## Upstream Snapshot

- Repository: `Spenhouet/confluence-markdown-exporter`
- Commit: `eb7257c261b317d8cb644884dd346a03f62732cc`
- Version tag in that snapshot: `5.2.0`

Retrieval command used for the implementation inventory:

```sh
git init /tmp/confluence-markdown-exporter-parity
git -C /tmp/confluence-markdown-exporter-parity remote add origin https://github.com/Spenhouet/confluence-markdown-exporter.git
git -C /tmp/confluence-markdown-exporter-parity fetch --depth 1 origin eb7257c261b317d8cb644884dd346a03f62732cc
git -C /tmp/confluence-markdown-exporter-parity checkout --detach FETCH_HEAD
```

## Inventory

The implementation-facing inventory is
`tests/parity/upstream_cases.json`. It lists every upstream test file and every
test case discovered under the pinned snapshot's `tests/` tree.

Each case maps to one of:

- `rust-parity-test`: a planned or implemented Rust test that asserts the same
  observable behavior.
- `shared-fixture`: a source fixture used by multiple Rust tests.
- `equivalent-observable-contract`: a Python-internal assertion mapped to the
  Rust command, file, API, or data contract that exposes the same user-visible
  behavior.
- `blocker`: an upstream expectation that conflicts with the Rust project scope,
  Confluence API behavior, security, or maintainable design.

Run the inventory gate with:

```sh
cargo test --test parity_inventory
```

The gate fails when an upstream file is missing, a test case has no mapping, a
mapping kind is invalid, or a blocker lacks the required report fields.

Accepted Rust behavior differences are recorded in
`docs/parity/accepted-differences.md` after the corresponding blocker is
resolved.

## Blocker Policy

Do not weaken a parity test to make it pass. When an upstream expectation is not
compatible with the intended Rust contract, create a report from
`docs/parity/blocker-template.md`, reference the source test case, and pause for
a decision before implementation continues.
