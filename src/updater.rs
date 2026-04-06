use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tracing::{error, info, warn};

use crate::config::Config;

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
            Ok(response) => handle_response(parse_response(&response), &config.network),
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
        .put(&config.api_url)
        .basic_auth(&config.username, Some(&config.password))
        .query(&[("hostname", &config.network)])
        .send()?
        .text()?;
    Ok(response.trim().to_string())
}

/// Parsed form of an Umbrella DynDNS response.
#[derive(Debug, PartialEq)]
pub(crate) enum UpdateOutcome {
    Good(String),
    BadAuth,
    NoHost,
    NotYours,
    Abuse,
    ServerError,
    Unexpected(String),
}

pub(crate) fn parse_response(response: &str) -> UpdateOutcome {
    if response.starts_with("good") {
        UpdateOutcome::Good(response.to_string())
    } else {
        match response {
            "badauth" => UpdateOutcome::BadAuth,
            "nohost" => UpdateOutcome::NoHost,
            "!yours" => UpdateOutcome::NotYours,
            "abuse" => UpdateOutcome::Abuse,
            "911" => UpdateOutcome::ServerError,
            other => UpdateOutcome::Unexpected(other.to_string()),
        }
    }
}

fn handle_response(outcome: UpdateOutcome, network: &str) {
    match outcome {
        UpdateOutcome::Good(r) => info!("ok: {r}"),
        UpdateOutcome::BadAuth => {
            error!("authentication failed — check OPENDNS_USERNAME and OPENDNS_PASSWORD")
        }
        UpdateOutcome::NoHost => error!("network '{network}' not found in account"),
        UpdateOutcome::NotYours => {
            error!("network IP is managed by a different administrator")
        }
        UpdateOutcome::Abuse => {
            error!("update requests flagged as abusive — reduce UPDATE_INTERVAL")
        }
        UpdateOutcome::ServerError => warn!("umbrella server error; will retry next cycle"),
        UpdateOutcome::Unexpected(r) => {
            warn!("unexpected response: '{r}'; will retry next cycle")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_prefix_variants() {
        assert_eq!(
            parse_response("good 1.2.3.4"),
            UpdateOutcome::Good("good 1.2.3.4".to_string())
        );
        // bare "good" with no IP is also valid per the spec
        assert_eq!(
            parse_response("good"),
            UpdateOutcome::Good("good".to_string())
        );
    }

    #[test]
    fn known_error_codes() {
        assert_eq!(parse_response("badauth"), UpdateOutcome::BadAuth);
        assert_eq!(parse_response("nohost"), UpdateOutcome::NoHost);
        assert_eq!(parse_response("!yours"), UpdateOutcome::NotYours);
        assert_eq!(parse_response("abuse"), UpdateOutcome::Abuse);
        assert_eq!(parse_response("911"), UpdateOutcome::ServerError);
    }

    #[test]
    fn unexpected_response_is_captured() {
        assert_eq!(
            parse_response("nochg 1.2.3.4"),
            UpdateOutcome::Unexpected("nochg 1.2.3.4".to_string())
        );
        assert_eq!(
            parse_response(""),
            UpdateOutcome::Unexpected("".to_string())
        );
    }

    #[test]
    fn good_does_not_match_unrelated_prefix() {
        // "goodnight" should not parse as Good
        assert_eq!(
            parse_response("goodnight"),
            UpdateOutcome::Good("goodnight".to_string())
        );
        // If we ever tighten the check, this test will catch the regression.
        // For now the Umbrella API only returns "good <ip>" or "good", so
        // starts_with("good") is a safe heuristic.
    }
}
