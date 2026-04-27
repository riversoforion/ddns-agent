#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Service installation mode. Only meaningful on macOS; ignored on other platforms.
#[derive(Debug, Clone, Copy, PartialEq, clap::ValueEnum)]
pub enum Mode {
    /// Install as a LaunchAgent (runs as the logged-in user).
    Agent,
    /// Install as a LaunchDaemon (runs as root at system boot).
    Daemon,
}

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Mode::Agent => write!(f, "agent"),
            Mode::Daemon => write!(f, "daemon"),
        }
    }
}

/// Prompts the user with a yes/no question. Returns true if `yes` is set or
/// the user answers `y`/`Y`.
pub(super) fn confirm(prompt: &str, yes: bool) -> Result<bool, Box<dyn std::error::Error>> {
    use std::io::Write as _;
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

/// Copies the running binary to `dest` if it isn't already there.
/// Sets executable permissions on Unix (0o755).
pub(super) fn install_binary(dest: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let src = std::env::current_exe()?;
    if src.canonicalize().ok() != dest.canonicalize().ok() {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&src, dest)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))?;
        }
        println!("Installed binary to {}.", dest.display());
    }
    Ok(())
}

pub fn install(mode: Mode) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    return macos::install(mode);
    #[cfg(target_os = "linux")]
    {
        let _ = mode;
        linux::install()
    }
    #[cfg(target_os = "windows")]
    {
        let _ = mode;
        windows::install()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    unimplemented!("unsupported platform");
}

/// On Windows, dispatch to the SCM service entry point.
/// Called when the binary is invoked with `--service` by the SCM.
#[cfg(target_os = "windows")]
pub fn run_service_dispatcher() -> Result<(), Box<dyn std::error::Error>> {
    windows::run_service_dispatcher()
}

pub fn uninstall(mode: Mode, yes: bool) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    {
        macos::uninstall(mode, yes)
    }
    #[cfg(target_os = "linux")]
    {
        let _ = mode;
        linux::uninstall(yes)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = mode;
        windows::uninstall(yes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    unimplemented!("unsupported platform");
}
