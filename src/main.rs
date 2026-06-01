use anyhow::Result;
use clap::Parser;
use confluence_to_markdown::cli::{Cli, Command, ConfigCommand};
use confluence_to_markdown::config::{AppConfig, CliOverrides, ConfigStore};
use confluence_to_markdown::confluence::ConfluenceClient;
use confluence_to_markdown::export::{ExportScope, export_with_logger};
use confluence_to_markdown::logging::{Measurement, setup_logging};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let overrides = cli.overrides();
    let config_path = cli.config.clone();

    match cli.command {
        Command::Pages { page_urls } => {
            let store = ConfigStore::load(config_path.as_deref())?;
            run_export(&store, &overrides, ExportScope::Pages(page_urls)).await?;
        }
        Command::PagesWithDescendants { page_urls } => {
            let store = ConfigStore::load(config_path.as_deref())?;
            run_export(
                &store,
                &overrides,
                ExportScope::PagesWithDescendants(page_urls),
            )
            .await?;
        }
        Command::Spaces { space_urls } => {
            let store = ConfigStore::load(config_path.as_deref())?;
            run_export(&store, &overrides, ExportScope::Spaces(space_urls)).await?;
        }
        Command::Config { command } => {
            handle_config_command(command, config_path.as_deref(), &overrides)?;
        }
        Command::Version => println!("confluence-to-markdown {}", env!("CARGO_PKG_VERSION")),
    }

    Ok(())
}

async fn run_export(
    store: &ConfigStore,
    overrides: &CliOverrides,
    scope: ExportScope,
) -> Result<()> {
    let config = effective_config(store.config(), overrides)?;
    let log_path = config
        .export
        .save_log_to_file
        .then(|| log_file_path(store.path()));
    let mut logger = setup_logging(&config.export.log_level, log_path.as_deref())?;
    let measurement = Measurement::start(&mut logger, "Export")?;
    let client = ConfluenceClient::new(config.clone())?;
    let export_result = export_with_logger(&client, &config, scope, &mut logger).await;
    match export_result {
        Ok(stats) => {
            measurement.finish_success(&mut logger)?;
            eprintln!(
                "Export complete: {} exported, {} failed. Output: {}",
                stats.exported,
                stats.failed,
                config.export.output_path.display()
            );
        }
        Err(error) => {
            let _ = measurement.finish_failure(&mut logger);
            return Err(error);
        }
    }
    Ok(())
}

fn log_file_path(config_path: &std::path::Path) -> std::path::PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("cme.log")
}

fn handle_config_command(
    command: ConfigCommand,
    config_path: Option<&std::path::Path>,
    overrides: &CliOverrides,
) -> Result<()> {
    match command {
        ConfigCommand::List { format } => {
            let store = ConfigStore::load(config_path)?;
            let config = effective_config(store.config(), overrides)?;
            let value = config.redacted_value()?;
            match format.as_str() {
                "json" => println!("{}", serde_json::to_string_pretty(&value)?),
                "yaml" | "yml" => print!("{}", serde_yaml::to_string(&value)?),
                other => anyhow::bail!("unknown output format '{other}': expected yaml or json"),
            }
        }
        ConfigCommand::Get { key } => {
            let store = ConfigStore::load(config_path)?;
            let config = effective_config(store.config(), overrides)?;
            let value = config.get(&key)?;
            match value {
                serde_json::Value::String(text) => println!("{text}"),
                other => println!("{}", serde_json::to_string_pretty(&other)?),
            }
        }
        ConfigCommand::Set { key_values } => {
            let mut store = ConfigStore::load(config_path)?;
            for item in key_values {
                store.set_key_value(&item)?;
            }
            store.save()?;
            println!("Configuration updated: {}", store.path().display());
        }
        ConfigCommand::Path => {
            let path = ConfigStore::path_for(config_path)?;
            println!("{}", path.display());
        }
        ConfigCommand::Reset { key, yes } => {
            if !yes {
                anyhow::bail!("refusing to reset without --yes");
            }
            let mut store = ConfigStore::load(config_path)?;
            store.reset(key.as_deref())?;
            store.save()?;
            println!("Configuration reset: {}", store.path().display());
        }
    }
    Ok(())
}

fn effective_config(config: &AppConfig, overrides: &CliOverrides) -> Result<AppConfig> {
    Ok(config.with_env_overrides()?.with_overrides(overrides))
}
