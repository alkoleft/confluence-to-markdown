## ADDED Requirements

### Requirement: Export command surface
The system SHALL provide CLI commands for exporting individual pages, pages with descendants, and spaces.

#### Scenario: Export a page
- **WHEN** the user runs `ctm pages <page-url>`
- **THEN** the system fetches the referenced Confluence page and writes a Markdown file.

#### Scenario: Export page descendants
- **WHEN** the user runs `ctm pages-with-descendants <page-url>`
- **THEN** the system fetches the referenced page and its descendant pages and writes Markdown files for them.

#### Scenario: Export a space
- **WHEN** the user runs `ctm spaces <space-url>`
- **THEN** the system fetches pages in the referenced Confluence space and writes Markdown files for them.

### Requirement: Singular aliases
The system SHALL provide singular aliases for export commands that behave identically to their plural commands.

#### Scenario: Page alias
- **WHEN** the user runs `ctm page <page-url>`
- **THEN** the system performs the same export as `ctm pages <page-url>`.

#### Scenario: Page descendants alias
- **WHEN** the user runs `ctm page-with-descendants <page-url>`
- **THEN** the system performs the same export as `ctm pages-with-descendants <page-url>`.

#### Scenario: Space alias
- **WHEN** the user runs `ctm space <space-url>`
- **THEN** the system performs the same export as `ctm spaces <space-url>`.

### Requirement: Configuration commands
The system SHALL provide non-interactive configuration commands for listing, reading, writing, locating, and resetting configuration.

#### Scenario: List configuration
- **WHEN** the user runs `ctm config list`
- **THEN** the system prints the effective configuration as YAML by default.

#### Scenario: Set configuration
- **WHEN** the user runs `ctm config set <key=value>`
- **THEN** the system persists the supported configuration value to the configured config file.

### Requirement: Configuration precedence
The system SHALL apply configuration precedence in the order CLI overrides, environment variables, config file, and defaults.

#### Scenario: CLI output override
- **WHEN** a config file contains one output path and the user passes `--output <path>`
- **THEN** the export writes to the CLI-provided output path.

#### Scenario: Environment credentials
- **WHEN** Confluence credentials are provided through `CME_AUTH__CONFLUENCE__USERNAME` and `CME_AUTH__CONFLUENCE__API_TOKEN`
- **THEN** export commands use those credentials unless CLI credential overrides are provided.

### Requirement: User-facing failures
The system SHALL report command failures to stderr and exit with a non-zero status.

#### Scenario: Invalid export URL
- **WHEN** the user passes an invalid URL to an export command
- **THEN** the system prints an error message to stderr and exits with a non-zero status.
