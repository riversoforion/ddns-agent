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
                "config file not found: {}\n  Copy config.example to that path and fill in your credentials.",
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

pub const DEFAULT_API_URL: &str = "https://updates.opendns.com/nic/update";

pub struct Config {
    pub username: String,
    pub password: String,
    pub network: String,
    /// Update interval in seconds. Minimum 60.
    pub update_interval: u64,
    /// Umbrella API endpoint. Overridable via DDNS_API_URL for testing.
    pub api_url: String,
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
        dotenvy::from_filename_override(&path).map_err(|e| ConfigError::Parse(e.to_string()))?;

        let username = require_env("DDNS_USERNAME")?;
        let password = require_env("DDNS_PASSWORD")?;
        let network = require_env("DDNS_NETWORK")?;

        let update_interval = match std::env::var("UPDATE_INTERVAL") {
            Ok(val) => parse_interval(&val)?,
            Err(_) => 300,
        };

        let api_url = std::env::var("DDNS_API_URL").unwrap_or_else(|_| DEFAULT_API_URL.to_string());

        Ok(Config {
            username,
            password,
            network,
            update_interval,
            api_url,
        })
    }

    /// Return the platform-default config file path.
    pub fn path() -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            if unsafe { libc::geteuid() } == 0 {
                // LaunchDaemon mode (running as root)
                PathBuf::from("/etc/ddns-agent/config")
            } else {
                // LaunchAgent mode (running as logged-in user)
                let mut p = dirs_next::home_dir().expect("cannot determine home directory");
                p.push("Library/Application Support/ddns-agent/config");
                p
            }
        }
        #[cfg(target_os = "linux")]
        {
            linux_path(std::env::var_os("CREDENTIALS_DIRECTORY"))
        }
        #[cfg(target_os = "windows")]
        {
            let base =
                std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
            PathBuf::from(base).join("ddns-agent").join("config")
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            unimplemented!("unsupported platform");
        }
    }
}

/// Under systemd the unit passes the root-only config to the service via
/// `LoadCredential=config:/etc/ddns-agent/config`, which places a copy readable
/// by the service's DynamicUser in `$CREDENTIALS_DIRECTORY`. Outside systemd
/// (e.g. `sudo ddns-agent run`) fall back to the file itself.
#[cfg(target_os = "linux")]
fn linux_path(credentials_dir: Option<std::ffi::OsString>) -> PathBuf {
    match credentials_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("config"),
        _ => PathBuf::from("/etc/ddns-agent/config"),
    }
}

pub(crate) fn parse_interval(val: &str) -> Result<u64, ConfigError> {
    let n: u64 = val
        .parse()
        .map_err(|_| ConfigError::InvalidInterval(val.to_string()))?;
    if n < 60 {
        return Err(ConfigError::InvalidInterval(val.to_string()));
    }
    Ok(n)
}

fn require_env(key: &'static str) -> Result<String, ConfigError> {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or(ConfigError::MissingField(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- ConfigError display ---

    #[test]
    fn error_not_found_mentions_path() {
        let e = ConfigError::NotFound(PathBuf::from("/etc/ddns-agent/config"));
        let msg = e.to_string();
        assert!(msg.contains("/etc/ddns-agent/config"));
        assert!(msg.contains("config.example"));
    }

    #[test]
    fn error_missing_field_names_key() {
        let e = ConfigError::MissingField("DDNS_USERNAME");
        assert!(e.to_string().contains("DDNS_USERNAME"));
    }

    #[test]
    fn error_invalid_interval_includes_value() {
        let e = ConfigError::InvalidInterval("5".to_string());
        assert!(e.to_string().contains("5"));
        assert!(e.to_string().contains("60"));
    }

    // --- parse_interval ---

    #[test]
    fn interval_valid() {
        assert_eq!(parse_interval("60").unwrap(), 60);
        assert_eq!(parse_interval("300").unwrap(), 300);
        assert_eq!(parse_interval("3600").unwrap(), 3600);
    }

    #[test]
    fn interval_too_low_is_rejected() {
        assert!(matches!(
            parse_interval("59"),
            Err(ConfigError::InvalidInterval(_))
        ));
        assert!(matches!(
            parse_interval("0"),
            Err(ConfigError::InvalidInterval(_))
        ));
    }

    #[test]
    fn interval_non_numeric_is_rejected() {
        assert!(matches!(
            parse_interval("five"),
            Err(ConfigError::InvalidInterval(_))
        ));
        assert!(matches!(
            parse_interval(""),
            Err(ConfigError::InvalidInterval(_))
        ));
    }

    // --- Config::path ---

    #[test]
    fn path_is_absolute() {
        assert!(Config::path().is_absolute());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn path_daemon_mode_is_under_etc() {
        // Can only test non-root path in a normal test run.
        // Verify that the user-mode path is under the home directory.
        if unsafe { libc::geteuid() } != 0 {
            let p = Config::path();
            assert!(p.to_string_lossy().contains("Application Support"));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn path_linux_defaults_to_etc() {
        assert_eq!(linux_path(None), PathBuf::from("/etc/ddns-agent/config"));
        assert_eq!(
            linux_path(Some("".into())),
            PathBuf::from("/etc/ddns-agent/config")
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn path_linux_uses_systemd_credentials_dir() {
        assert_eq!(
            linux_path(Some("/run/credentials/ddns-agent.service".into())),
            PathBuf::from("/run/credentials/ddns-agent.service/config")
        );
    }
}
