use std::path::PathBuf;
use std::process::Command;

use crate::service::Mode;

// Reverse-DNS label in the `io.github.<owner>.<project>` form usual for
// GitHub-hosted projects. It also names the plist file, so changing it orphans
// existing installs: the old plist stays loaded until it is booted out by hand.
const LABEL: &str = "io.github.riversoforion.ddns-agent";
const PLIST_TEMPLATE: &str =
    include_str!("../../assets/io.github.riversoforion.ddns-agent.plist.template");

// Agent mode installs to a user-writable path so no root is required.
// Daemon mode uses the system-wide path (install already requires sudo).
fn binary_install_path(mode: Mode) -> PathBuf {
    match mode {
        Mode::Agent => {
            let mut p = dirs_next::home_dir().expect("cannot determine home directory");
            p.push(".local/bin/ddns-agent");
            p
        }
        Mode::Daemon => PathBuf::from("/usr/local/bin/ddns-agent"),
    }
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub fn install(mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    require_mode_privilege(mode)?;

    let binary_dest = binary_install_path(mode);
    let log_dir = log_dir(mode);
    let plist_path = plist_path(mode);

    // Create required directories.
    std::fs::create_dir_all(&log_dir)?;
    if let Some(parent) = plist_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Unload any existing instance before replacing the binary to avoid
    // ETXTBSY if the OS refuses to overwrite a mapped executable.
    let domain = launchctl_domain(mode);
    let service_target = format!("{domain}/{LABEL}");
    if service_loaded(&service_target) {
        bootout(&domain, &plist_path)?;
    }

    // Binary replacement is now safe.
    super::install_binary(&binary_dest)?;

    // Write plist.
    let plist = render_plist(&binary_dest, &log_dir);
    std::fs::write(&plist_path, &plist)?;
    set_permissions(&plist_path, 0o644)?;

    // Bootstrap the service.
    bootstrap(&domain, &plist_path)?;

    println!("Installed ({mode} mode).");
    println!("Check status : launchctl print {service_target}");
    println!("Watch logs   : tail -f {}/updater.log", log_dir.display());
    if mode == Mode::Agent {
        println!(
            "Note         : binary installed to {}; add ~/.local/bin to PATH if needed",
            binary_dest.display()
        );
    }
    Ok(())
}

pub fn uninstall(mode: Mode, yes: bool) -> Result<(), Box<dyn std::error::Error>> {
    require_mode_privilege(mode)?;

    let domain = launchctl_domain(mode);
    let plist_path = plist_path(mode);
    let service_target = format!("{domain}/{LABEL}");

    if service_loaded(&service_target) {
        bootout(&domain, &plist_path)?;
    } else {
        eprintln!("Service not loaded — nothing to stop.");
    }

    if plist_path.exists() {
        std::fs::remove_file(&plist_path)?;
        println!("Removed {}", plist_path.display());
    }

    // Optionally remove the installed binary.
    let binary = binary_install_path(mode);
    let binary_str = binary.to_string_lossy();
    if binary.exists() && super::confirm(&format!("Remove binary at {binary_str}?"), yes)? {
        std::fs::remove_file(&binary)?;
        println!("Removed {binary_str}.");
    }

    // Optionally remove the config directory.
    let config_dir = config_dir(mode);
    let config_dir_str = config_dir.to_string_lossy();
    if config_dir.exists()
        && super::confirm(
            &format!("Remove config directory at {config_dir_str}?"),
            yes,
        )?
    {
        std::fs::remove_dir_all(&config_dir)?;
        println!("Removed {config_dir_str}.");
    }

    println!("Uninstalled.");
    Ok(())
}

// ---------------------------------------------------------------------------
// launchctl helpers
//
// Uses the domain-based `bootstrap` / `bootout` / `print` subcommands. The
// legacy `load` / `unload` are deprecated and often exit 0 even when they fail,
// which makes reinstall error handling unreliable.
// ---------------------------------------------------------------------------

fn launchctl_domain(mode: Mode) -> String {
    match mode {
        Mode::Agent => format!("gui/{}", unsafe { libc::getuid() }),
        Mode::Daemon => "system".to_string(),
    }
}

fn service_loaded(service_target: &str) -> bool {
    Command::new("launchctl")
        .args(["print", service_target])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn bootstrap(domain: &str, plist_path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let status = Command::new("launchctl")
        .args(["bootstrap", domain, plist_path.to_str().unwrap()])
        .status()?;
    if !status.success() {
        return Err(format!("launchctl bootstrap failed (exit {})", status).into());
    }
    Ok(())
}

fn bootout(domain: &str, plist_path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    // launchctl bootout can be passed the plist path or the service target;
    // passing the path is more reliable during reinstall.
    let status = Command::new("launchctl")
        .args(["bootout", domain, plist_path.to_str().unwrap()])
        .status()?;
    if !status.success() {
        return Err(format!("launchctl bootout failed (exit {})", status).into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Path helpers
// ---------------------------------------------------------------------------

fn plist_path(mode: Mode) -> PathBuf {
    match mode {
        Mode::Agent => {
            let mut p = dirs_next::home_dir().expect("cannot determine home directory");
            p.push(format!("Library/LaunchAgents/{LABEL}.plist"));
            p
        }
        Mode::Daemon => PathBuf::from(format!("/Library/LaunchDaemons/{LABEL}.plist")),
    }
}

fn config_dir(mode: Mode) -> PathBuf {
    match mode {
        Mode::Agent => {
            let mut p = dirs_next::home_dir().expect("cannot determine home directory");
            p.push("Library/Application Support/ddns-agent");
            p
        }
        Mode::Daemon => PathBuf::from("/etc/ddns-agent"),
    }
}

fn log_dir(mode: Mode) -> PathBuf {
    match mode {
        Mode::Agent => {
            let mut p = dirs_next::home_dir().expect("cannot determine home directory");
            p.push("Library/Logs/ddns-agent");
            p
        }
        Mode::Daemon => PathBuf::from("/var/log/ddns-agent"),
    }
}

// ---------------------------------------------------------------------------
// Plist rendering
// ---------------------------------------------------------------------------

fn render_plist(binary: &std::path::Path, log_dir: &std::path::Path) -> String {
    PLIST_TEMPLATE
        .replace("__BINARY__", binary.to_str().unwrap_or("ddns-agent"))
        .replace(
            "__LOG_DIR__",
            log_dir.to_str().unwrap_or("/var/log/ddns-agent"),
        )
}

// ---------------------------------------------------------------------------
// Privilege check
// ---------------------------------------------------------------------------

fn require_mode_privilege(mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    if mode == Mode::Daemon && unsafe { libc::geteuid() } != 0 {
        return Err("daemon mode requires root — run with sudo".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// File permissions
// ---------------------------------------------------------------------------

fn set_permissions(path: &std::path::Path, mode: u32) -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let perms = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(path, perms)?;
    Ok(())
}
