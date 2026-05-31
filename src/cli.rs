use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::config::CliOverrides;

#[derive(Debug, Parser)]
#[command(
    name = "ctm",
    visible_alias = "confluence-to-markdown",
    about = "Export Atlassian Confluence pages as Markdown files.",
    version
)]
pub struct Cli {
    #[arg(long, global = true, env = "CME_CONFIG_PATH")]
    pub config: Option<PathBuf>,

    #[arg(long, global = true, env = "CME_EXPORT__OUTPUT_PATH")]
    pub output: Option<PathBuf>,

    #[arg(long, global = true, env = "CME_AUTH__CONFLUENCE__USERNAME")]
    pub username: Option<String>,

    #[arg(
        long,
        visible_alias = "password",
        global = true,
        env = "CME_AUTH__CONFLUENCE__API_TOKEN"
    )]
    pub api_token: Option<String>,

    #[arg(long, global = true, env = "CME_AUTH__CONFLUENCE__PAT")]
    pub pat: Option<String>,

    #[arg(long, global = true, env = "CME_AUTH__CONFLUENCE__SESSION_LOGIN")]
    pub session_login: Option<bool>,

    #[command(subcommand)]
    pub command: Command,
}

impl Cli {
    #[must_use]
    pub fn overrides(&self) -> CliOverrides {
        CliOverrides {
            output_path: self.output.clone(),
            username: self.username.clone(),
            api_token: self.api_token.clone(),
            pat: self.pat.clone(),
            session_login: self.session_login,
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(alias = "page")]
    Pages {
        #[arg(required = true)]
        page_urls: Vec<String>,
    },

    #[command(name = "pages-with-descendants", alias = "page-with-descendants")]
    PagesWithDescendants {
        #[arg(required = true)]
        page_urls: Vec<String>,
    },

    #[command(alias = "space")]
    Spaces {
        #[arg(required = true)]
        space_urls: Vec<String>,
    },

    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },

    Version,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    List {
        #[arg(long, short, default_value = "yaml", value_name = "FORMAT")]
        format: String,
    },
    Get {
        key: String,
    },
    Set {
        #[arg(required = true)]
        key_values: Vec<String>,
    },
    Path,
    Reset {
        key: Option<String>,
        #[arg(long, short)]
        yes: bool,
    },
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::{Cli, Command};

    #[test]
    fn clap_command_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_supported_export_commands_and_aliases() {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum ExpectedCommand {
            Pages,
            PagesWithDescendants,
            Spaces,
        }

        let cases = [
            (
                "pages",
                "https://example.test/wiki/spaces/DOC/pages/123/Title",
                ExpectedCommand::Pages,
            ),
            (
                "page",
                "https://example.test/wiki/spaces/DOC/pages/123/Title",
                ExpectedCommand::Pages,
            ),
            (
                "pages-with-descendants",
                "https://example.test/wiki/spaces/DOC/pages/123/Title",
                ExpectedCommand::PagesWithDescendants,
            ),
            (
                "page-with-descendants",
                "https://example.test/wiki/spaces/DOC/pages/123/Title",
                ExpectedCommand::PagesWithDescendants,
            ),
            (
                "spaces",
                "https://example.test/wiki/spaces/DOC",
                ExpectedCommand::Spaces,
            ),
            (
                "space",
                "https://example.test/wiki/spaces/DOC",
                ExpectedCommand::Spaces,
            ),
        ];

        for (command, url, expected) in cases {
            let cli = Cli::try_parse_from(["ctm", command, url]).expect(command);
            let (actual, urls) = match cli.command {
                Command::Pages { page_urls } => (ExpectedCommand::Pages, page_urls),
                Command::PagesWithDescendants { page_urls } => {
                    (ExpectedCommand::PagesWithDescendants, page_urls)
                }
                Command::Spaces { space_urls } => (ExpectedCommand::Spaces, space_urls),
                Command::Config { .. } | Command::Version => {
                    panic!("{command} parsed to the wrong command variant");
                }
            };
            assert_eq!(actual, expected);
            assert_eq!(urls, [url]);
        }
    }

    #[test]
    fn parses_config_and_version_commands() {
        assert!(matches!(
            Cli::try_parse_from(["ctm", "config", "path"])
                .expect("config path")
                .command,
            Command::Config { .. }
        ));
        assert!(matches!(
            Cli::try_parse_from(["ctm", "version"])
                .expect("version")
                .command,
            Command::Version
        ));
    }

    #[test]
    fn rejects_out_of_scope_organization_export_command() {
        let error = Cli::try_parse_from(["ctm", "orgs", "https://example.test"])
            .expect_err("orgs should not be a supported command");

        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidSubcommand);
    }
}
