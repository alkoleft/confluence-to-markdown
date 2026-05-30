use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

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

    #[arg(long, global = true, env = "CME_AUTH__CONFLUENCE__API_TOKEN")]
    pub api_token: Option<String>,

    #[arg(long, global = true, env = "CME_AUTH__CONFLUENCE__PAT")]
    pub pat: Option<String>,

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

    #[command(alias = "org")]
    Orgs {
        #[arg(required = true)]
        base_urls: Vec<String>,
    },

    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },

    Version,

    Bugreport,
}

#[derive(Clone, Debug, ValueEnum)]
pub enum OutputFormat {
    Json,
    Yaml,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    List {
        #[arg(long, short, default_value = "yaml")]
        output: String,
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
