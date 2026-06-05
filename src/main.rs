use clap::{Args, Parser, Subcommand};

use modular_file_converter_cli::error::MFCCError;
use modular_file_converter_cli::{executor, plugins, registry};

#[derive(Parser)]
#[command(name = "omni", version, about = "unified offline file converter engine")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    // manage converter plugins
    #[command(about = "manage converter plugins")]
    Plugin(PluginArgs),
    // convert a file from one format to another
    #[command(about = "convert a file from one format to another")]
    Convert(ConvertArgs),
}

#[derive(Args)]
struct PluginArgs {
    #[command(subcommand)]
    action: PluginCommands,
}

#[derive(Subcommand)]
enum PluginCommands {
    #[command(about = "install a plugin from the registry")]
    Install { name: String },
    #[command(about = "sideload a plugin from a local path")]
    Link { path: String },
}

#[derive(Args)]
struct ConvertArgs {
    input: String,
    output: String,
}

fn main() -> Result<(), MFCCError> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Plugin(plugin_args) => match plugin_args.action {
            PluginCommands::Install { name } => {
                let plugin = plugins::by_name(&name)
                    .ok_or_else(|| MFCCError::PluginNotFound(name.clone()))?;
                let path = registry::download_install(&plugin.tool())?;
                println!("Installed {name} to {}", path.display());
            }
            PluginCommands::Link { path } => {
                println!("Linking path: {path}");
            }
        },
        Commands::Convert(convert_args) => {
            executor::convert(&convert_args.input, &convert_args.output)?;
            println!("Converted {} -> {}", convert_args.input, convert_args.output);
        }
    }

    Ok(())
}
