mod config;
mod logging;
mod service;
mod updater;

use clap::{Parser, Subcommand};
use service::Mode;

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
    Install {
        /// Service mode (macOS only)
        #[arg(long, value_enum, default_value_t = Mode::Agent)]
        mode: Mode,
    },
    /// Remove the system service registration
    Uninstall {
        /// Service mode (macOS only)
        #[arg(long, value_enum, default_value_t = Mode::Agent)]
        mode: Mode,
    },
}

fn main() {
    let cli = Cli::parse();
    logging::init();
    let result = match cli.command {
        Commands::Run => updater::run(),
        Commands::Install { mode } => service::install(mode),
        Commands::Uninstall { mode } => service::uninstall(mode),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
