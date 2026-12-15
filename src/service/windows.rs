use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use windows_service::{
    define_windows_service,
    service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
    service_manager::{ServiceManager, ServiceManagerAccess},
};

const SERVICE_NAME: &str = "ddns-agent";
const SERVICE_DISPLAY_NAME: &str = "DDNS Agent";

// ---------------------------------------------------------------------------
// Public entry points (install / uninstall)
// ---------------------------------------------------------------------------

// ERROR_ACCESS_DENIED (5): the process isn't elevated.
const ERROR_ACCESS_DENIED: i32 = 5;

fn is_access_denied(e: &windows_service::Error) -> bool {
    matches!(e, windows_service::Error::Winapi(io_err)
        if io_err.raw_os_error() == Some(ERROR_ACCESS_DENIED))
}

fn require_admin_hint(e: windows_service::Error) -> Box<dyn std::error::Error> {
    if is_access_denied(&e) {
        "access denied: run this command from an elevated (Administrator) PowerShell".into()
    } else {
        e.into()
    }
}

pub fn install() -> Result<(), Box<dyn std::error::Error>> {
    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(require_admin_hint)?;

    // Stop and remove any existing registration before replacing the binary.
    // Windows locks a running .exe, so the file copy must happen after the
    // process is no longer running (same ETXTBSY class of error as Linux).
    if let Ok(existing) =
        manager.open_service(SERVICE_NAME, ServiceAccess::STOP | ServiceAccess::DELETE)
    {
        let _ = existing.stop();
        std::thread::sleep(Duration::from_secs(1));
        existing.delete()?;
    }

    let binary_dest = binary_install_path();
    super::install_binary(&binary_dest)?;

    let service_info = ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(SERVICE_DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: binary_dest,
        // The SCM will invoke: <binary> --service
        launch_arguments: vec![OsString::from("--service")],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };

    manager.create_service(&service_info, ServiceAccess::CHANGE_CONFIG)?;

    println!("Service '{SERVICE_NAME}' installed.");
    println!("Start it with: Start-Service {SERVICE_NAME}");
    println!("Or open Services (services.msc) and start it from there.");
    Ok(())
}

fn binary_install_path() -> std::path::PathBuf {
    let base = std::env::var("PROGRAMFILES").unwrap_or_else(|_| r"C:\Program Files".to_string());
    std::path::PathBuf::from(base)
        .join(SERVICE_NAME)
        .join(format!("{SERVICE_NAME}.exe"))
}

// ERROR_SERVICE_DOES_NOT_EXIST (1060): service not found in SCM.
const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;

fn is_service_not_found(e: &windows_service::Error) -> bool {
    match e {
        windows_service::Error::Winapi(io_err) => {
            io_err.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST)
        }
        _ => false,
    }
}

pub fn uninstall(yes: bool) -> Result<(), Box<dyn std::error::Error>> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;

    match manager.open_service(SERVICE_NAME, ServiceAccess::STOP | ServiceAccess::DELETE) {
        Ok(service) => {
            // Stop the service if it's running; ignore errors (may already be stopped).
            let _ = service.stop();
            std::thread::sleep(Duration::from_secs(1));
            service.delete()?;
            println!("Service '{SERVICE_NAME}' uninstalled.");
        }
        Err(e) if is_service_not_found(&e) => {
            eprintln!("Service '{SERVICE_NAME}' not found — nothing to uninstall.");
        }
        Err(e) => return Err(require_admin_hint(e)),
    }

    // Optionally remove the installed binary directory.
    let binary_dir = binary_install_path()
        .parent()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(binary_install_path);
    let binary_dir_str = binary_dir.to_string_lossy().into_owned();
    if binary_dir.exists()
        && super::confirm(
            &format!("Remove binary directory at {binary_dir_str}?"),
            yes,
        )?
    {
        std::fs::remove_dir_all(&binary_dir)?;
        println!("Removed {binary_dir_str}.");
    }

    // Optionally remove the config directory.
    let config_dir = config_dir();
    let config_dir_str = config_dir.to_string_lossy().into_owned();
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

fn config_dir() -> std::path::PathBuf {
    let base = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    std::path::PathBuf::from(base).join(SERVICE_NAME)
}

// ---------------------------------------------------------------------------
// SCM service dispatcher — called when binary is invoked with --service
// ---------------------------------------------------------------------------

define_windows_service!(ffi_service_main, service_main);

pub fn run_service_dispatcher() -> Result<(), Box<dyn std::error::Error>> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)
        .map_err(|e| format!("service dispatcher failed: {e}").into())
}

fn service_main(_arguments: Vec<OsString>) {
    if let Err(e) = run_service() {
        // Errors can't be propagated out of the SCM callback, and a service
        // has no console for stderr, so the log file is the only place the
        // cause (e.g. a missing config key) shows up.
        tracing::error!("service stopped: {e}");
    }
}

fn run_service() -> Result<(), Box<dyn std::error::Error>> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_for_handler = Arc::clone(&stop);

    let event_handler = move |control_event| -> ServiceControlHandlerResult {
        match control_event {
            ServiceControl::Stop => {
                stop_for_handler.store(true, Ordering::Relaxed);
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };

    let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;

    // Report Running to SCM.
    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    // Run the update loop with the SCM-controlled stop flag.
    let result = crate::updater::run_loop(stop);

    // Report Stopped to SCM, with a non-zero exit code if the loop failed
    // (e.g. config unreadable at startup) so the failure is visible.
    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: if result.is_ok() {
            ServiceExitCode::Win32(0)
        } else {
            ServiceExitCode::ServiceSpecific(1)
        },
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    result
}
