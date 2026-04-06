mod config;
mod logging;
mod service;
mod updater;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "opendns-updater", about = "OpenDNS / Umbrella dynamic IP updater")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the update loop in the foreground
    Run,
    /// Register as a system service
    Install,
    /// Remove the system service registration
    Uninstall,
}

fn main() {
    let cli = Cli::parse();
    logging::init();
    let result = match cli.command {
        Commands::Run => updater::run(),
        Commands::Install => service::install(),
        Commands::Uninstall => service::uninstall(),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
