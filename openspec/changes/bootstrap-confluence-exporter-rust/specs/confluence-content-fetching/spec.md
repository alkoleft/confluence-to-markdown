## ADDED Requirements

### Requirement: Confluence page URL parsing
The system SHALL parse common Confluence Cloud and Server/Data Center page URLs into a base URL, space key, and page identifier or page title.

#### Scenario: Cloud page URL with id
- **WHEN** the input URL is `https://company.atlassian.net/wiki/spaces/KEY/pages/123/Page+Title`
- **THEN** the system resolves the base URL as `https://company.atlassian.net`, the space key as `KEY`, and the page id as `123`.

#### Scenario: Server page URL with context path
- **WHEN** the input URL is `https://wiki.example.test/confluence/display/KEY/Page+Title`
- **THEN** the system preserves `https://wiki.example.test/confluence` as the base URL.

### Requirement: Confluence space URL parsing
The system SHALL parse common Confluence Cloud and Server/Data Center space URLs into a base URL and space key.

#### Scenario: Cloud space URL
- **WHEN** the input URL is `https://company.atlassian.net/wiki/spaces/KEY`
- **THEN** the system resolves the base URL as `https://company.atlassian.net` and the space key as `KEY`.

### Requirement: Page content fetching
The system SHALL fetch Confluence pages with storage HTML, version, space, and ancestor data.

#### Scenario: Fetch page by id
- **WHEN** a page URL contains a page id
- **THEN** the system calls the Confluence content endpoint for that id with the required expansions.

#### Scenario: Fetch page by title
- **WHEN** a page URL contains a space key and page title but no page id
- **THEN** the system resolves the page through the Confluence content search query for that space and title.

### Requirement: Descendant traversal
The system SHALL fetch descendant pages for page-tree exports.

#### Scenario: Fetch descendants
- **WHEN** the user exports a page with descendants
- **THEN** the system calls the descendant page endpoint and includes both the root page and returned descendants in the export set.

#### Scenario: Skip inaccessible descendant branch
- **WHEN** the user exports a page with descendants and Confluence returns `401 Unauthorized` or `403 Forbidden` while fetching one page's child-page listing
- **THEN** the system skips that page's descendant branch and continues exporting the pages already discovered.

### Requirement: Space traversal
The system SHALL fetch pages for an explicitly requested Confluence space.

#### Scenario: Fetch space pages
- **WHEN** the user exports a space
- **THEN** the system fetches pages in that space through paginated Confluence content calls.

### Requirement: Authenticated requests
The system SHALL support Confluence Basic Auth with username and API token and Bearer Auth with a PAT.

#### Scenario: Basic Auth credentials
- **WHEN** username and API token credentials are configured for a Confluence base URL
- **THEN** Confluence API requests for that base URL use Basic Auth.

#### Scenario: PAT credentials
- **WHEN** a PAT is configured for a Confluence base URL
- **THEN** Confluence API requests for that base URL use Bearer Auth.
