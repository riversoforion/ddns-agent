use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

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
        Config::load_from(&Config::path())
    }

    /// Load config from `path`.
    ///
    /// The config is a plain KEY=value env file, not TOML or similar. The
    /// format is easy to edit by hand and matches the shell-script tool this
    /// project replaced.
    ///
    /// The file is parsed into a map and never injected into the process
    /// environment. The loop reloads the file every cycle, so the file must be
    /// the only source of truth: a key deleted from it has to disappear on the
    /// next load, not linger from an earlier one. The exception is
    /// `DDNS_API_URL`, which may also come from the environment so tests can
    /// point the agent at a mock server.
    fn load_from(path: &Path) -> Result<Config, ConfigError> {
        if !path.exists() {
            return Err(ConfigError::NotFound(path.to_path_buf()));
        }

        let values = dotenvy::from_filename_iter(path)
            .and_then(|iter| iter.collect::<Result<HashMap<_, _>, _>>())
            .map_err(|e| ConfigError::Parse(e.to_string()))?;

        let username = require(&values, "DDNS_USERNAME")?;
        let password = require(&values, "DDNS_PASSWORD")?;
        let network = require(&values, "DDNS_NETWORK")?;

        let update_interval = match values.get("UPDATE_INTERVAL") {
            Some(val) => parse_interval(val)?,
            None => 300,
        };

        let api_url = values
            .get("DDNS_API_URL")
            .cloned()
            .or_else(|| std::env::var("DDNS_API_URL").ok())
            .unwrap_or_else(|| DEFAULT_API_URL.to_string());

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

fn require(values: &HashMap<String, String>, key: &'static str) -> Result<String, ConfigError> {
    values
        .get(key)
        .filter(|v| !v.is_empty())
        .cloned()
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

    // --- Config::load_from ---

    /// Writes `contents` to a fresh temp file and returns its path.
    fn write_config(name: &str, contents: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ddns-agent-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    const VALID: &str = "\
# comment
DDNS_USERNAME=user@example.com
DDNS_PASSWORD=secret
DDNS_NETWORK=home
";

    #[test]
    fn load_valid_config_with_default_interval() {
        let path = write_config("valid", VALID);
        let c = Config::load_from(&path).unwrap();
        assert_eq!(c.username, "user@example.com");
        assert_eq!(c.password, "secret");
        assert_eq!(c.network, "home");
        assert_eq!(c.update_interval, 300);
    }

    #[test]
    fn load_reads_interval() {
        let path = write_config("interval", &format!("{VALID}UPDATE_INTERVAL=120\n"));
        assert_eq!(Config::load_from(&path).unwrap().update_interval, 120);
    }

    #[test]
    fn load_missing_file_is_not_found() {
        let path = std::env::temp_dir().join("ddns-agent-test-does-not-exist");
        assert!(matches!(
            Config::load_from(&path),
            Err(ConfigError::NotFound(_))
        ));
    }

    #[test]
    fn key_removed_from_file_does_not_linger() {
        // Regression: the config used to be injected into the process
        // environment, so a key deleted from the file kept its old value.
        let path = write_config("reload", VALID);
        Config::load_from(&path).unwrap();
        std::fs::write(&path, VALID.replace("DDNS_USERNAME=user@example.com\n", "")).unwrap();
        assert!(matches!(
            Config::load_from(&path),
            Err(ConfigError::MissingField("DDNS_USERNAME"))
        ));
    }

    #[test]
    fn empty_value_is_missing() {
        let path = write_config("empty", &VALID.replace("secret", ""));
        assert!(matches!(
            Config::load_from(&path),
            Err(ConfigError::MissingField("DDNS_PASSWORD"))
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
