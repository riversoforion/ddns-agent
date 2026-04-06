/// Initialise logging.
///
/// Unix: tracing-subscriber writes INFO+ to stdout; WARN+ also goes to stderr
/// via the default behaviour of tracing-subscriber's fmt layer (events are
/// written to stderr when the level is WARN or ERROR if we use `with_writer`).
///
/// In practice launchd and systemd capture stdout/stderr to separate log files,
/// so we keep it simple: everything goes to stderr-aware fmt with timestamps.
///
/// Windows: tracing-appender writes to a daily-rotating file under
/// %PROGRAMDATA%\opendns-updater\logs\.
pub fn init() {
    #[cfg(not(target_os = "windows"))]
    {
        use tracing_subscriber::fmt;
        use tracing_subscriber::EnvFilter;

        fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("info")),
            )
            .with_target(false)
            .with_writer(std::io::stderr)
            .init();
    }

    #[cfg(target_os = "windows")]
    {
        use tracing_appender::rolling;
        use tracing_subscriber::fmt;
        use tracing_subscriber::EnvFilter;

        let log_dir = {
            let base = std::env::var("PROGRAMDATA")
                .unwrap_or_else(|_| r"C:\ProgramData".to_string());
            std::path::PathBuf::from(base)
                .join("opendns-updater")
                .join("logs")
        };
        let appender = rolling::daily(log_dir, "updater.log");
        let (non_blocking, _guard) = tracing_appender::non_blocking(appender);

        fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("info")),
            )
            .with_target(false)
            .with_writer(non_blocking)
            .init();

        // Intentionally leak _guard so the background writer thread lives
        // for the duration of the process.
        std::mem::forget(_guard);
    }
}
