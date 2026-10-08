mod config;
mod logging;
mod service;
mod updater;

use clap::{Parser, Subcommand};
use service::Mode;

const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    env!("VERSION_SUFFIX"),
    "\n",
    env!("VERSION_LABEL"),
    "\nbuilt:  ",
    env!("BUILD_TIMESTAMP"),
);

#[derive(Parser)]
#[command(
    name = "ddns-agent",
    about = "DDNS client for OpenDNS / Cisco Umbrella",
    version = VERSION,
)]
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
        /// Remove the installed binary and config without prompting
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

fn main() {
    // On Windows, the SCM invokes the binary with --service. Detect this before
    // clap parses the arguments so the dispatcher can take over immediately.
    #[cfg(target_os = "windows")]
    if std::env::args().any(|a| a == "--service") {
        logging::init(true);
        if let Err(e) = service::run_service_dispatcher() {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }

    let cli = Cli::parse();
    logging::init(false);
    let result = match cli.command {
        Commands::Run => updater::run(),
        Commands::Install { mode } => service::install(mode),
        Commands::Uninstall { mode, yes } => service::uninstall(mode, yes),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        // Wrapper errors (e.g. windows_service::Error::Winapi) hide the real
        // cause in `source()`, so print the whole chain.
        let mut source = e.source();
        while let Some(cause) = source {
            eprintln!("  caused by: {cause}");
            source = cause.source();
        }
        std::process::exit(1);
    }
}
