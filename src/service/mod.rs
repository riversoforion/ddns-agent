#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

pub fn install() {
    #[cfg(target_os = "macos")]
    macos::install();
    #[cfg(target_os = "linux")]
    linux::install();
    #[cfg(target_os = "windows")]
    windows::install();
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    unimplemented!("unsupported platform");
}

pub fn uninstall() {
    #[cfg(target_os = "macos")]
    macos::uninstall();
    #[cfg(target_os = "linux")]
    linux::uninstall();
    #[cfg(target_os = "windows")]
    windows::uninstall();
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    unimplemented!("unsupported platform");
}
