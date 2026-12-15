//! ddns-agent: keeps a network's public IP registered with OpenDNS / Cisco
//! Umbrella.
//!
//! Design notes:
//!
//! - **One binary for every platform.** Platform-specific code lives behind
//!   `#[cfg(target_os = ...)]`, mostly in `service/`. The update loop, config
//!   parsing, and HTTP client are shared. The same binary is both the CLI
//!   (`install` / `uninstall`) and the long-running service (`run`, or
//!   `--service` on Windows).
//! - **No async runtime.** The work is one HTTP request every few minutes, so
//!   a blocking loop is enough. Leaving out tokio keeps the binary small and
//!   keeps the Windows service entry point simple.
//! - **Shutdown uses a stop flag.** Each platform's stop mechanism (SIGTERM /
//!   SIGINT through signal-hook on Unix, the SCM stop control on Windows) sets
//!   an `AtomicBool` that the update loop polls. See
//!   `updater::signal_aware_sleep`.
//! - **The service manager owns the process.** launchd, systemd, and the SCM
//!   handle starting, restarting, and logging. The binary doesn't daemonize,
//!   write a PID file, or supervise itself. Supported init systems are
//!   systemd, launchd, and the Windows SCM. Under anything else (sysvinit,
//!   OpenRC, …), run `ddns-agent run` under that system's own supervisor.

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
        let guard = logging::init(true);
        if let Err(e) = service::run_service_dispatcher() {
            tracing::error!("{e}");
            // process::exit skips destructors; drop the guard to flush logs.
            drop(guard);
            std::process::exit(1);
        }
        return;
    }

    let cli = Cli::parse();
    let _log_guard = logging::init(false);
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
