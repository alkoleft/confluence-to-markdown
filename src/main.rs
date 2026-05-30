use anyhow::Result;
use clap::Parser;
use confluence_to_markdown::cli::{Cli, Command, ConfigCommand};
use confluence_to_markdown::config::{CliOverrides, ConfigStore};
use confluence_to_markdown::confluence::ConfluenceClient;
use confluence_to_markdown::export::{ExportScope, export};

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
    let mut store = ConfigStore::load(cli.config.as_deref())?;

    match cli.command {
        Command::Pages { page_urls } => {
            run_export(&store, &overrides, ExportScope::Pages(page_urls)).await?;
        }
        Command::PagesWithDescendants { page_urls } => {
            run_export(
                &store,
                &overrides,
                ExportScope::PagesWithDescendants(page_urls),
            )
            .await?;
        }
        Command::Spaces { space_urls } => {
            run_export(&store, &overrides, ExportScope::Spaces(space_urls)).await?;
        }
        Command::Orgs { base_urls } => {
            run_export(&store, &overrides, ExportScope::Organizations(base_urls)).await?;
        }
        Command::Config { command } => handle_config_command(command, &mut store)?,
        Command::Version => println!("confluence-to-markdown {}", env!("CARGO_PKG_VERSION")),
        Command::Bugreport => print_bugreport(&store),
    }

    Ok(())
}

async fn run_export(
    store: &ConfigStore,
    overrides: &CliOverrides,
    scope: ExportScope,
) -> Result<()> {
    let config = store.config().with_overrides(overrides);
    let client = ConfluenceClient::new(config.clone())?;
    let stats = export(&client, &config, scope).await?;
    eprintln!(
        "Export complete: {} exported, {} failed. Output: {}",
        stats.exported,
        stats.failed,
        config.export.output_path.display()
    );
    Ok(())
}

fn handle_config_command(command: ConfigCommand, store: &mut ConfigStore) -> Result<()> {
    match command {
        ConfigCommand::List { output } => {
            let value = serde_json::to_value(store.config())?;
            match output.as_str() {
                "json" => println!("{}", serde_json::to_string_pretty(&value)?),
                "yaml" | "yml" => print!("{}", serde_yaml::to_string(&value)?),
                other => anyhow::bail!("unknown output format '{other}': expected yaml or json"),
            }
        }
        ConfigCommand::Get { key } => {
            let value = store.get(&key)?;
            match value {
                serde_json::Value::String(text) => println!("{text}"),
                other => println!("{}", serde_json::to_string_pretty(&other)?),
            }
        }
        ConfigCommand::Set { key_values } => {
            for item in key_values {
                store.set_key_value(&item)?;
            }
            store.save()?;
            println!("Configuration updated: {}", store.path().display());
        }
        ConfigCommand::Path => println!("{}", store.path().display()),
        ConfigCommand::Reset { key, yes } => {
            if !yes {
                anyhow::bail!("refusing to reset without --yes");
            }
            store.reset(key.as_deref())?;
            store.save()?;
            println!("Configuration reset: {}", store.path().display());
        }
    }
    Ok(())
}

fn print_bugreport(store: &ConfigStore) {
    println!("## Bug Report Diagnostic Info");
    println!();
    println!("### Version");
    println!("confluence-to-markdown {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("### System");
    println!(
        "Rust: {}",
        option_env!("RUSTC_VERSION").unwrap_or("unknown")
    );
    println!("OS: {}", std::env::consts::OS);
    println!("Arch: {}", std::env::consts::ARCH);
    println!();
    println!("### Config");
    println!("Config file: [redacted]");
    println!("```yaml");
    print!("{}", store.redacted_yaml());
    println!("```");
}
