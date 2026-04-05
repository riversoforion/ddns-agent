use std::path::PathBuf;

pub struct Config {
    pub username: String,
    pub password: String,
    pub network: String,
    pub update_interval: u64,
}

impl Config {
    /// Load config from the platform-default path.
    pub fn load() -> Config {
        todo!()
    }

    /// Return the platform-default config file path.
    pub fn path() -> PathBuf {
        todo!()
    }
}
