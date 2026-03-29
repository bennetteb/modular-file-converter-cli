use clap::{Parser, Subcommand, Args};
use modular_file_converter_cli::{error::MFCCError};

#[derive(Parser)]
#[command(version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands
}

#[derive(Subcommand)]
enum Commands {
    Plugin(PluginArgs),
    Convert(ConvertArgs)
}

#[derive(Args)]
struct PluginArgs {
    #[command(subcommand)]
    action: PluginCommands
}

#[derive(Subcommand)]
enum PluginCommands {
    Install {
        name: String
    },
    Link {
        path: String
    }
}

#[derive(Args)]
struct ConvertArgs {
    input: String,
    output: String
}

fn main() -> Result<(), MFCCError> {
    let cli = Cli::parse();

    match &cli.command {
        Commands::Plugin(plugin_args) => match &plugin_args.action {
            PluginCommands::Install { name } => {
                println!("Installing Plugin: {}", name)
            },
            PluginCommands::Link { path } => {
                println!("Linking path: {}", path)
            }
        },
        Commands::Convert(convert_args) => {
            println!("Converting {} to {}", convert_args.input, convert_args.output)
        }

    }
    Ok(())
}