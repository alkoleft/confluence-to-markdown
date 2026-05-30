## ADDED Requirements

### Requirement: Lockfile parity
The system SHALL implement upstream-tested lockfile behavior for page and
attachment export state.

#### Scenario: Lockfile initialization
- **WHEN** a ported lockfile test initializes or loads export state
- **THEN** the Rust lockfile model reads, defaults, migrates, and writes the expected state.

#### Scenario: Page export decision
- **WHEN** a ported lockfile test records pages, checks whether a page should export, marks pages seen, or cleans stale pages
- **THEN** the Rust lockfile behavior matches the expected page-state contract.

#### Scenario: Attachment tracking
- **WHEN** a ported lockfile test records or compares attachment entries
- **THEN** the Rust lockfile tracks attachment metadata and export decisions according to the upstream observable contract.

### Requirement: Page registry parity
The system SHALL implement upstream-tested page title registry behavior.

#### Scenario: Ambiguous title detection
- **WHEN** a ported page registry test registers unique, duplicate, renamed, blank, or reset page titles
- **THEN** the Rust registry reports ambiguity and counts according to the expected contract.

### Requirement: Path and slug utility parity
The system SHALL implement upstream-tested path, key, filename, heading slug, and
template placeholder utilities.

#### Scenario: Filename and key sanitization
- **WHEN** a ported export utility test sanitizes filenames or keys
- **THEN** the Rust output matches the expected safe segment or key.

#### Scenario: Heading slug parity
- **WHEN** a ported export utility test generates GitHub-style heading slugs
- **THEN** the Rust output matches the expected slug.

#### Scenario: Template placeholder parity
- **WHEN** a ported template placeholder test expands or escapes placeholders
- **THEN** the Rust output matches the expected path or text.

### Requirement: Utility behavior parity
The system SHALL implement or intentionally map upstream-tested utility behavior
that affects export observability.

#### Scenario: Type conversion parity
- **WHEN** a ported utility test converts string values to booleans or export settings
- **THEN** the Rust conversion result matches the upstream observable result.

#### Scenario: Logging and timing parity
- **WHEN** a ported utility test checks logging setup or timing output that affects files or user-visible output
- **THEN** the Rust behavior matches the expected observable output or blocks if the behavior is not part of the Rust CLI contract.
