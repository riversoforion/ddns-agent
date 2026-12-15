//! systemd service installation.
//!
//! The unit (see `assets/ddns-agent.service.template`) runs the agent with
//! `DynamicUser=yes`. The agent needs no privileges beyond outbound HTTPS, so
//! it gets a throwaway unprivileged UID instead of root. That UID can't read
//! the root-only config, so the unit passes the config in with
//! `LoadCredential=` (see `config::linux_path`). As a result, config edits take
//! effect only after `systemctl restart`, unlike on macOS and Windows.
//!
//! Only systemd is supported. Other init systems can run `ddns-agent run` in
//! the foreground under their own supervisor.

use std::path::PathBuf;
use std::process::Command;

const UNIT_NAME: &str = "ddns-agent.service";
const UNIT_DIR: &str = "/etc/systemd/system";
const UNIT_TEMPLATE: &str = include_str!("../../assets/ddns-agent.service.template");
const BINARY_INSTALL_PATH: &str = "/usr/local/bin/ddns-agent";
const CONFIG_DIR: &str = "/etc/ddns-agent";

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub fn install() -> Result<(), Box<dyn std::error::Error>> {
    require_root()?;

    // The unit loads the config via LoadCredential=, so systemd refuses to
    // start the service if it's missing. Fail here with a clearer message.
    let config_path = PathBuf::from(CONFIG_DIR).join("config");
    if !config_path.exists() {
        return Err(crate::config::ConfigError::NotFound(config_path).into());
    }

    // Stop any running instance before replacing the binary; Linux rejects
    // writes to an executable that is currently mapped (ETXTBSY).
    let _ = systemctl(&["stop", UNIT_NAME]);

    let binary_dest = PathBuf::from(BINARY_INSTALL_PATH);
    super::install_binary(&binary_dest)?;

    // Write unit file.
    let unit = render_unit(&binary_dest);
    std::fs::create_dir_all(UNIT_DIR)?;
    std::fs::write(unit_path(), &unit)?;

    // Reload systemd, enable, and start.
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT_NAME])?;
    systemctl(&["start", UNIT_NAME])?;

    println!("Installed and started {UNIT_NAME}.");
    println!("Check status : systemctl status {UNIT_NAME}");
    println!("Watch logs   : journalctl -fu {UNIT_NAME}");
    println!("After editing {CONFIG_DIR}/config, run: systemctl restart {UNIT_NAME}");
    Ok(())
}

pub fn uninstall(yes: bool) -> Result<(), Box<dyn std::error::Error>> {
    require_root()?;

    // Stop and disable, tolerating errors if the unit isn't loaded.
    let _ = systemctl(&["stop", UNIT_NAME]);
    let _ = systemctl(&["disable", UNIT_NAME]);

    let unit_path = unit_path();
    if unit_path.exists() {
        std::fs::remove_file(&unit_path)?;
        println!("Removed {}", unit_path.display());
    } else {
        eprintln!("Unit file not found — nothing to remove.");
    }

    systemctl(&["daemon-reload"])?;

    // Optionally remove the installed binary.
    let binary_dest = PathBuf::from(BINARY_INSTALL_PATH);
    if binary_dest.exists()
        && super::confirm(&format!("Remove binary at {BINARY_INSTALL_PATH}?"), yes)?
    {
        std::fs::remove_file(&binary_dest)?;
        println!("Removed {BINARY_INSTALL_PATH}.");
    }

    // Optionally remove the config directory.
    let config_dir = PathBuf::from(CONFIG_DIR);
    if config_dir.exists()
        && super::confirm(&format!("Remove config directory at {CONFIG_DIR}?"), yes)?
    {
        std::fs::remove_dir_all(&config_dir)?;
        println!("Removed {CONFIG_DIR}.");
    }

    println!("Uninstalled.");
    Ok(())
}

// ---------------------------------------------------------------------------
// systemctl helper
// ---------------------------------------------------------------------------

fn systemctl(args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let status = Command::new("systemctl").args(args).status()?;
    if !status.success() {
        return Err(format!("systemctl {} failed (exit {})", args.join(" "), status).into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Path + rendering helpers
// ---------------------------------------------------------------------------

fn unit_path() -> PathBuf {
    PathBuf::from(UNIT_DIR).join(UNIT_NAME)
}

fn render_unit(binary: &std::path::Path) -> String {
    UNIT_TEMPLATE.replace("__BINARY__", binary.to_str().unwrap_or("ddns-agent"))
}

// ---------------------------------------------------------------------------
// Privilege check
// ---------------------------------------------------------------------------

fn require_root() -> Result<(), Box<dyn std::error::Error>> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("systemd service installation requires root — run with sudo".into());
    }
    Ok(())
}
