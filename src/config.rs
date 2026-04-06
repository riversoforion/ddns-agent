use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum ConfigError {
    NotFound(PathBuf),
    Parse(String),
    MissingField(&'static str),
    InvalidInterval(String),
}

impl std::error::Error for ConfigError {}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::NotFound(p) => write!(
                f,
                "config file not found: {}\n  Copy assets/config.example to that path and fill in your credentials.",
                p.display()
            ),
            ConfigError::Parse(msg) => write!(f, "failed to parse config: {msg}"),
            ConfigError::MissingField(key) => write!(f, "missing required config key: {key}"),
            ConfigError::InvalidInterval(val) => write!(
                f,
                "UPDATE_INTERVAL must be a number >= 60, got: {val}"
            ),
        }
    }
}

pub struct Config {
    pub username: String,
    pub password: String,
    pub network: String,
    /// Update interval in seconds. Minimum 60.
    pub update_interval: u64,
}

impl Config {
    /// Load config from the platform-default path.
    pub fn load() -> Result<Config, ConfigError> {
        let path = Config::path();
        if !path.exists() {
            return Err(ConfigError::NotFound(path));
        }

        // dotenvy::from_filename_override parses KEY=value, strips comments,
        // and injects into the process environment.
        dotenvy::from_filename_override(&path)
            .map_err(|e| ConfigError::Parse(e.to_string()))?;

        let username = require_env("OPENDNS_USERNAME")?;
        let password = require_env("OPENDNS_PASSWORD")?;
        let network = require_env("OPENDNS_NETWORK")?;

        let update_interval = match std::env::var("UPDATE_INTERVAL") {
            Ok(val) => {
                let n: u64 = val
                    .parse()
                    .map_err(|_| ConfigError::InvalidInterval(val.clone()))?;
                if n < 60 {
                    return Err(ConfigError::InvalidInterval(val));
                }
                n
            }
            Err(_) => 300,
        };

        Ok(Config {
            username,
            password,
            network,
            update_interval,
        })
    }

    /// Return the platform-default config file path.
    pub fn path() -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            if unsafe { libc::geteuid() } == 0 {
                // LaunchDaemon mode (running as root)
                PathBuf::from("/etc/opendns-updater/config")
            } else {
                // LaunchAgent mode (running as logged-in user)
                let mut p = dirs_next::home_dir()
                    .expect("cannot determine home directory");
                p.push("Library/Application Support/opendns-updater/config");
                p
            }
        }
        #[cfg(target_os = "linux")]
        {
            PathBuf::from("/etc/opendns-updater/config")
        }
        #[cfg(target_os = "windows")]
        {
            let base = std::env::var("PROGRAMDATA")
                .unwrap_or_else(|_| r"C:\ProgramData".to_string());
            PathBuf::from(base).join("opendns-updater").join("config")
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            unimplemented!("unsupported platform");
        }
    }
}

fn require_env(key: &'static str) -> Result<String, ConfigError> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or(ConfigError::MissingField(key))
}
