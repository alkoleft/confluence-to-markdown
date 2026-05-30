## ADDED Requirements

### Requirement: CLI and config parity
The system SHALL implement CLI, config, environment override, version, and
entry-point behavior covered by the upstream CLI and main/config tests.

#### Scenario: CLI integration parity
- **WHEN** a ported CLI integration test invokes version, config listing, or supported entry points
- **THEN** the Rust CLI returns the expected stdout, stderr, exit status, and config data.

#### Scenario: Environment override parity
- **WHEN** a ported config test supplies environment variables for export, auth, attachment, comment, or connection settings
- **THEN** the effective Rust configuration matches the upstream observable setting behavior or blocks with a documented conflict.

### Requirement: API client parity
The system SHALL implement Confluence API-client behavior covered by upstream
API-client tests.

#### Scenario: URL and path parsing parity
- **WHEN** a ported API-client test parses Confluence Cloud, Server/Data Center, or context-path URLs
- **THEN** the Rust parser returns the same base URL, path, and authentication lookup behavior.

#### Scenario: Response handling parity
- **WHEN** a ported API-client test exercises response hooks, client factory behavior, or Confluence instance discovery
- **THEN** the Rust API layer produces equivalent observable requests, errors, and parsed values.

### Requirement: Export orchestration parity
The system SHALL implement page, descendant, space, attachment, and comment export
orchestration covered by upstream Confluence/export tests.

#### Scenario: Page export parity
- **WHEN** a ported test exports a page with mocked Confluence data
- **THEN** the Rust exporter fetches the expected data, renders Markdown, writes expected files, and reports errors consistently.

#### Scenario: Attachment export parity
- **WHEN** a ported test enables attachment export behavior
- **THEN** the Rust exporter discovers, names, writes, rewrites, or skips attachments according to the upstream observable contract.

#### Scenario: Comment export parity
- **WHEN** a ported test enables comment export behavior
- **THEN** the Rust exporter writes comment front matter or sidecar body content according to the upstream observable contract.

### Requirement: Filesystem effect parity
The system SHALL implement file creation, overwrite, directory creation, and
encoding behavior covered by upstream export utility tests.

#### Scenario: Save file parity
- **WHEN** a ported test writes export output with configured encoding and paths
- **THEN** the Rust filesystem effect matches the expected content, path, and error behavior.
