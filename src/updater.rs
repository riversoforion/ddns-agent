use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tracing::{error, info, warn};

use crate::config::Config;

const API_URL: &str = "https://updates.opendns.com/nic/update";

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::load()?;

    // Set up a stop flag toggled by SIGTERM / SIGINT on Unix.
    let stop = Arc::new(AtomicBool::new(false));

    #[cfg(unix)]
    {
        signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;
        signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;

    info!(
        network = %config.network,
        interval_secs = config.update_interval,
        "starting"
    );

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }

        match send_update(&client, &config) {
            Ok(response) => handle_response(&response, &config.network),
            Err(e) => warn!("request failed: {e}; will retry next cycle"),
        }

        // Signal-aware sleep: wake up every second to check the stop flag.
        for _ in 0..config.update_interval {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    info!("shutting down");
    Ok(())
}

fn send_update(
    client: &reqwest::blocking::Client,
    config: &Config,
) -> Result<String, reqwest::Error> {
    let response = client
        .put(API_URL)
        .basic_auth(&config.username, Some(&config.password))
        .query(&[("hostname", &config.network)])
        .send()?
        .text()?;
    Ok(response.trim().to_string())
}

fn handle_response(response: &str, network: &str) {
    // Umbrella DynDNS response codes — mirrors updater.sh case statement.
    if response.starts_with("good") {
        info!("ok: {response}");
    } else if response == "badauth" {
        error!("authentication failed — check OPENDNS_USERNAME and OPENDNS_PASSWORD");
    } else if response == "nohost" {
        error!("network '{network}' not found in account");
    } else if response == "!yours" {
        error!("network IP is managed by a different administrator");
    } else if response == "abuse" {
        error!("update requests flagged as abusive — reduce UPDATE_INTERVAL");
    } else if response == "911" {
        warn!("umbrella server error; will retry next cycle");
    } else {
        warn!("unexpected response: '{response}'; will retry next cycle");
    }
}
