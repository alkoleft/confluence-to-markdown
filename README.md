# confluence-to-markdown

Rust implementation of the core ideas from
[`Spenhouet/confluence-markdown-exporter`](https://github.com/Spenhouet/confluence-markdown-exporter):
export Confluence pages, page trees, and spaces to Markdown.

This repository currently contains an MVP CLI and library:

- `ctm pages <page-url>`
- `ctm page <page-url>`
- `ctm pages-with-descendants <page-url>`
- `ctm page-with-descendants <page-url>`
- `ctm spaces <space-url>`
- `ctm space <space-url>`
- `ctm config list|get|set|path|reset`

## Authentication

Use a Confluence username plus API token, or a PAT:

```sh
export CME_AUTH__CONFLUENCE__USERNAME="user@example.com"
export CME_AUTH__CONFLUENCE__API_TOKEN="..."

# or
export CME_AUTH__CONFLUENCE__PAT="..."
```

You can also store URL-specific credentials:

```sh
ctm config set \
  auth.confluence.https://company.atlassian.net.username=user@example.com \
  auth.confluence.https://company.atlassian.net.api_token=...
```

## Output

By default files are written to the current directory using:

```text
{space_key}/{page_title}.md
```

Override it with:

```sh
ctm --output ./export pages https://company.atlassian.net/wiki/spaces/DOC/pages/123/Title
ctm config set export.output_path=./export
ctm config set 'export.page_path={space_key}/{ancestor_titles}/{page_title}.md'
```

## Scope

Implemented now:

- Confluence REST API v1 page, descendant, and space traversal
- Cloud and Server/Data Center URL parsing for common page and space URLs
- Basic Auth and Bearer PAT authentication
- HTML storage body to Markdown conversion
- YAML front matter with Confluence page metadata

Not yet implemented:

- Attachment download and link rewriting
- Incremental lockfile and skip-unchanged behavior
- Jira enrichment
- Confluence macro parity with the Python exporter
- Interactive config editor
