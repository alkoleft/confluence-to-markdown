## ADDED Requirements

### Requirement: Upstream test inventory
The system SHALL maintain an implementation-facing inventory of every upstream
Python test file and test case used as parity evidence.

#### Scenario: Inventory covers upstream snapshot
- **WHEN** the parity work starts from upstream commit `eb7257c261b317d8cb644884dd346a03f62732cc`
- **THEN** the inventory lists every test file under `tests/` and maps each test case to a Rust test, fixture, or blocker.

#### Scenario: Inventory preserves source traceability
- **WHEN** a Rust parity test is added
- **THEN** the test or nearby fixture metadata identifies the upstream Python test file and test name it ports.

### Requirement: Test-case porting
The system SHALL port upstream Python test cases into Rust tests or equivalent
deterministic fixtures that assert the same observable behavior.

#### Scenario: Observable behavior port
- **WHEN** an upstream test asserts rendered Markdown, generated files, HTTP requests, config values, or errors
- **THEN** the Rust parity test asserts the same observable contract without depending on Python-private APIs.

#### Scenario: Fixture preservation
- **WHEN** an upstream test uses representative Confluence HTML, API responses, or filesystem fixtures
- **THEN** the Rust test suite keeps an equivalent fixture with the source test mapping.

### Requirement: Blocker reporting
The system SHALL block implementation when an upstream test expectation conflicts
with the Rust project scope, Confluence API behavior, security, or maintainable
design.

#### Scenario: Conflict blocks work
- **WHEN** a ported upstream test expectation conflicts with the intended Rust contract
- **THEN** implementation stops and reports the source test, expected Python behavior, intended Rust behavior, conflict reason, and decision needed.

#### Scenario: No silent ignore
- **WHEN** a Python test case cannot be ported directly
- **THEN** it is recorded as a blocker or explicitly mapped to an equivalent Rust observable test, not silently skipped.

### Requirement: Parity verification gate
The system SHALL expose a repeatable verification command set for the ported
parity tests.

#### Scenario: Full parity test run
- **WHEN** implementation is complete
- **THEN** the documented Rust test command runs all ported parity tests and fails on any missing, ignored, or failing parity case.
