/// Initialise logging.
///
/// Unix: writes to stdout so launchd/systemd route output to the primary log
/// file (StandardOutPath / journal) rather than the error log.
///
/// Windows service: tracing-appender writes to a daily-rotating file under
/// %PROGRAMDATA%\ddns-agent\logs\ so the SCM captures output.
///
/// Windows foreground (`ddns-agent run` in a terminal): writes to stdout so
/// the user can see output directly, matching the Unix behaviour.
pub fn init(is_service: bool) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = is_service;
        use tracing_subscriber::fmt;
        use tracing_subscriber::EnvFilter;

        fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
            )
            .with_target(false)
            .with_writer(std::io::stdout)
            .init();
    }

    #[cfg(target_os = "windows")]
    {
        use tracing_subscriber::fmt;
        use tracing_subscriber::EnvFilter;

        let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

        if is_service {
            use tracing_appender::rolling;

            let log_dir = {
                let base =
                    std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
                std::path::PathBuf::from(base)
                    .join("ddns-agent")
                    .join("logs")
            };
            let appender = rolling::daily(log_dir, "updater.log");
            let (non_blocking, _guard) = tracing_appender::non_blocking(appender);

            fmt()
                .with_env_filter(filter)
                .with_target(false)
                .with_ansi(false)
                .with_writer(non_blocking)
                .init();

            // Intentionally leak _guard so the background writer thread lives
            // for the duration of the process.
            std::mem::forget(_guard);
        } else {
            fmt()
                .with_env_filter(filter)
                .with_target(false)
                .with_ansi(false)
                .with_writer(std::io::stdout)
                .init();
        }
    }
}
