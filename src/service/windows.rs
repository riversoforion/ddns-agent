use std::ffi::OsString;
use std::path::PathBuf;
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

const SERVICE_NAME: &str = "opendns-updater";
const SERVICE_DISPLAY_NAME: &str = "OpenDNS / Umbrella Dynamic Network Updater";

// ---------------------------------------------------------------------------
// Public entry points (install / uninstall)
// ---------------------------------------------------------------------------

pub fn install() -> Result<(), Box<dyn std::error::Error>> {
    let binary = std::env::current_exe()?;

    let manager =
        ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CREATE_SERVICE)?;

    let service_info = ServiceInfo {
        name: OsString::from(SERVICE_NAME),
        display_name: OsString::from(SERVICE_DISPLAY_NAME),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: binary,
        // The SCM will invoke: <binary> --service
        launch_arguments: vec![OsString::from("--service")],
        dependencies: vec![],
        account_name: None,  // LocalSystem
        account_password: None,
    };

    manager.create_service(&service_info, ServiceAccess::CHANGE_CONFIG)?;

    println!("Service '{SERVICE_NAME}' installed.");
    println!("Start it with: sc start {SERVICE_NAME}");
    println!("Or open Services (services.msc) and start it from there.");
    Ok(())
}

pub fn uninstall() -> Result<(), Box<dyn std::error::Error>> {
    let manager =
        ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?;

    let service = manager.open_service(SERVICE_NAME, ServiceAccess::STOP | ServiceAccess::DELETE)?;

    // Stop the service if it's running; ignore errors (may already be stopped).
    let _ = service.stop();
    std::thread::sleep(Duration::from_secs(1));

    service.delete()?;
    println!("Service '{SERVICE_NAME}' uninstalled.");
    Ok(())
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
        // Errors here can't be propagated; log to stderr (captured by SCM).
        eprintln!("service error: {e}");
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
    crate::updater::run_loop(stop)?;

    // Report Stopped to SCM.
    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Path helper (exposed for use in logging::init on Windows)
// ---------------------------------------------------------------------------

pub fn log_dir() -> PathBuf {
    let base = std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    PathBuf::from(base).join(SERVICE_NAME).join("logs")
}
