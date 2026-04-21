use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

const UNIT_NAME: &str = "opendns-updater.service";
const UNIT_DIR: &str = "/etc/systemd/system";
const UNIT_TEMPLATE: &str = include_str!("../../assets/opendns-updater.service.template");
const BINARY_INSTALL_PATH: &str = "/usr/local/bin/opendns-updater";
const CONFIG_DIR: &str = "/etc/opendns-updater";

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub fn install() -> Result<(), Box<dyn std::error::Error>> {
    require_root()?;

    let binary_src = current_binary()?;
    let binary_dest = PathBuf::from(BINARY_INSTALL_PATH);

    // Copy binary to system path so DynamicUser can execute it, unless it is
    // already running from there (copying a file onto itself truncates it).
    if std::fs::canonicalize(&binary_src)? != std::fs::canonicalize(&binary_dest).unwrap_or_default() {
        std::fs::copy(&binary_src, &binary_dest)?;
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&binary_dest, std::fs::Permissions::from_mode(0o755))?;
        println!("Installed binary to {BINARY_INSTALL_PATH}.");
    }

    // Write unit file.
    let unit = render_unit(&binary_dest);
    std::fs::create_dir_all(UNIT_DIR)?;
    std::fs::write(&unit_path(), &unit)?;

    // Reload systemd, enable, and start.
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT_NAME])?;
    systemctl(&["start", UNIT_NAME])?;

    println!("Installed and started {UNIT_NAME}.");
    println!("Check status : systemctl status {UNIT_NAME}");
    println!("Watch logs   : journalctl -fu {UNIT_NAME}");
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
    if binary_dest.exists() && confirm(&format!("Remove binary at {BINARY_INSTALL_PATH}?"), yes)? {
        std::fs::remove_file(&binary_dest)?;
        println!("Removed {BINARY_INSTALL_PATH}.");
    }

    // Optionally remove the config directory.
    let config_dir = PathBuf::from(CONFIG_DIR);
    if config_dir.exists() && confirm(&format!("Remove config directory at {CONFIG_DIR}?"), yes)? {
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

fn current_binary() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(std::env::current_exe()?)
}

fn render_unit(binary: &std::path::Path) -> String {
    UNIT_TEMPLATE.replace("__BINARY__", binary.to_str().unwrap_or("opendns-updater"))
}

/// Prompt the user with a yes/no question. Returns true if `yes` is set or they answer `y`/`Y`.
fn confirm(prompt: &str, yes: bool) -> Result<bool, Box<dyn std::error::Error>> {
    if yes {
        println!("{prompt} y");
        return Ok(true);
    }
    print!("{prompt} [y/N] ");
    std::io::stdout().flush()?;
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    Ok(matches!(input.trim(), "y" | "Y"))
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
