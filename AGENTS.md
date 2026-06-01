# Project Rules for Agents

These rules apply to the whole repository.

## Source Of Truth

Use the active OpenSpec change artifacts as the implementation task ledger when
they exist:

- `openspec/changes/<change>/proposal.md`
- `openspec/changes/<change>/design.md`
- `openspec/changes/<change>/tasks.md`

`README.md` is user-facing documentation. OpenSpec artifacts describe intended
scope and task status for in-progress changes. When README, code comments, chat,
or task text conflict, reconcile the intended behavior in the relevant OpenSpec
artifact before broad implementation.

If a request refers to OpenSpec work but does not name a change and more than
one change is plausible, ask for the change name before editing.

## Agent Role

Act as a system utilities developer for this repository.

Primary engineering goals are correctness, scriptability, predictable output,
and maintainable boundaries. Performance work must start from clear contracts,
measurement, and the actual bottleneck rather than speculative optimization.

The most important design concern is a small, explicit boundary surface:

- Keep responsibilities clear and owned by the narrowest fitting layer.
- Keep CLI, configuration, remote API access, export orchestration, conversion,
  path rendering, and filesystem writes as separate concerns.
- Minimize public interfaces between layers; expose only the operations real
  consumers need now.
- Prefer streaming, incremental, or allocation-conscious designs on hot paths
  when they do not blur ownership or layer boundaries.

## Context Boundaries

Keep context boundaries explicit and narrow.

- Public consumers should see typed models and errors, not adapter internals or
  raw JSON plumbing.
- Validation belongs at boundaries: CLI input, config loading, URL parsing,
  network responses, serialization, filesystem writes, and public APIs.
- Do not scatter defensive validation through internal flows when data has
  already crossed a checked boundary and is represented by domain types.
- Legacy-compatible flags, aliases, or output formats are adapters for concrete
  users, not constraints on the internal model.

Prefer typed data and clear error context over stringly typed plumbing or
panics. Use recoverable errors for network, config, parsing, filesystem, and
export failures.

## Design Principles

Optimize for simple, direct, maintainable code.

- KISS: choose the smallest design that expresses the current behavior clearly.
- YAGNI: do not add compatibility layers, extension points, caches, generic
  pipelines, or configuration knobs until there is a concrete requirement.
- DRY: extract shared behavior when duplication starts encoding the same rule in
  more than one place. Do not create premature abstractions for merely similar
  code.
- Big Design Up Front: do enough upfront design to define context boundaries,
  data contracts, invariants, and failure modes before implementation. Do not
  turn this into speculative architecture for unvalidated future integrations.
- Occam's Razor: when two designs satisfy the same contract, choose the one with
  fewer moving parts.
- Law of Demeter: keep modules talking through their immediate public
  interfaces. Avoid reaching through nested internals or binding one context to
  another context's representation details.
- SRP: each module/type should have one reason to change.
- ISP: expose small interfaces focused on real consumers. Do not force CLI,
  exporter, converter, and library users through one broad facade.
- Minimize boilerplate. Prefer language features, small helpers, and clear
  domain types over repetitive templates.

## Testing And Verification

Test behavior, not implementation.

- Treat the unit of testing as a unit of behavior: a public API contract,
  command result, parse result, conversion result, path rendering result,
  serialized output, filesystem effect, or user-facing error.
- Do not test private implementation details, helper call order, internal struct
  layout, or incidental decomposition.
- Favor externally observable contracts: returned data, output files, stdout,
  stderr, exit status, errors, sanitized paths, and serialized output.
- Use small deterministic fixtures that represent realistic external input, not
  invented cases that only satisfy current code.
- Regression tests should describe the user-visible or contract-visible
  behavior being protected.
- When fixing a user-reported failure, parser/converter mismatch, export bug,
  or integration regression, add or update a focused regression test that
  reproduces the problem through a public behavior boundary before or alongside
  the fix. Prefer deterministic fixtures based on the real external payload
  shape when the issue depends on remote API data. Close with code-only changes
  only when the behavior cannot be tested practically, and call out that
  exception explicitly.
- When refactoring without behavior change, existing behavior tests should
  remain valid.
- Add broader tests when a change crosses module boundaries or changes a public
  contract; keep tests focused for local implementation changes.

Before finishing Rust code changes, run the relevant checks:

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features
```

For OpenSpec-backed changes, also run the relevant validation/status command,
for example:

```sh
openspec validate <change> --strict
openspec status --change <change>
```

## Subagent Usage

- Use subagents for non-trivial implementation, performance, parser/converter,
  export, architecture, or cross-module changes when subagents are available and
  the task has meaningful behavioral or resource-impact risk.
- Prefer independent subagent passes for evidence gathering, test execution, and
  code review before finalizing risky changes.
- Keep deterministic repository operations in the main session: spec updates,
  final verification, staging, commits, and reconciliation of findings.
- Delegate only bounded, self-contained work with clear read/write scope. Do not
  use subagents for trivial docs-only edits or tasks where delegation would add
  more coordination than value.

## Rust Skills Policy

For any Rust-related request, use the `rust-router` skill first.

Rust-related means the prompt or current repository contains Rust, Cargo,
`Cargo.toml`, `.rs` files, compiler diagnostics, ownership, borrowing,
lifetimes, traits, generics, async, Tokio, unsafe, Clippy, Rust code generation,
review, refactoring, debugging, architecture, or crate selection.

After `rust-router`, use the specialized skill it selects, such as
`m01-ownership`, `m03-mutability`, `m06-error-handling`, `m07-concurrency`,
`unsafe-checker`, `domain-cli`, or another matching Rust/domain skill.

Do not patch symptoms with `.clone()`, `Arc<Mutex<T>>`, `Box::leak`, or
`'static` before checking the ownership, design, and domain reason.

## Implementation Discipline

For non-trivial work, follow this order:

1. Read the relevant README section, active OpenSpec change artifacts, and the
   modules owning the behavior.
2. If requested behavior is not covered by existing scope, update the
   appropriate OpenSpec artifact before implementation.
3. Add or update acceptance notes, fixtures, or tests when behavior is visible
   through APIs, CLI, files, exports, or diagnostics.
4. Add or update the active OpenSpec task list when task status or scope
   changes.
5. Implement only that task and its direct verification unless the prompt
   explicitly asks for broader scope.
6. After verification, update README/OpenSpec when implemented behavior,
   measurements, task status, or durable conclusions changed.

Follow the active implementation plan before adding new scope. Keep public
contracts provisional unless the plan explicitly stabilizes them.

Prefer Rust-native models and algorithms over reproducing Python reference APIs.
Use `Spenhouet/confluence-markdown-exporter` as source evidence and parity
guidance, not as a public API compatibility target.

Keep generated outputs, acceptance artifacts, and experimental data out of
source files unless the plan asks for durable artifacts.

Do not introduce unrelated refactors while making a requested change.
