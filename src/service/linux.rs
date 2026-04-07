use std::path::PathBuf;
use std::process::Command;

const UNIT_NAME: &str = "opendns-updater.service";
const UNIT_DIR: &str = "/etc/systemd/system";
const UNIT_TEMPLATE: &str = include_str!("../../assets/opendns-updater.service.template");

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub fn install() -> Result<(), Box<dyn std::error::Error>> {
    require_root()?;

    let binary = current_binary()?;
    let unit_path = unit_path();

    // Write unit file.
    let unit = render_unit(&binary);
    std::fs::create_dir_all(UNIT_DIR)?;
    std::fs::write(&unit_path, &unit)?;

    // Reload systemd, enable, and start.
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT_NAME])?;
    systemctl(&["start", UNIT_NAME])?;

    println!("Installed and started {UNIT_NAME}.");
    println!("Check status : systemctl status {UNIT_NAME}");
    println!("Watch logs   : journalctl -fu {UNIT_NAME}");
    Ok(())
}

pub fn uninstall() -> Result<(), Box<dyn std::error::Error>> {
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

fn current_binary() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(std::env::current_exe()?)
}

fn render_unit(binary: &std::path::Path) -> String {
    UNIT_TEMPLATE.replace("__BINARY__", binary.to_str().unwrap_or("opendns-updater"))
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
