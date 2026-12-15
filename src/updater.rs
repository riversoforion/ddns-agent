use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tracing::{error, info, warn};

use crate::config::Config;

const ABUSE_BACKOFF_SECS: u64 = 3600;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    // Set up a stop flag toggled by SIGTERM / SIGINT on Unix.
    let stop = Arc::new(AtomicBool::new(false));

    #[cfg(unix)]
    {
        signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&stop))?;
        signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&stop))?;
    }

    run_loop(stop)
}

/// Run the update loop with a caller-supplied stop flag.
///
/// Used on Windows so the SCM stop handler can inject its own flag.
///
/// Fails immediately if the config can't be loaded at startup, so the service
/// manager reports the failure instead of showing a healthy service that
/// silently retries. Later load failures are logged and retried.
pub(crate) fn run_loop(stop: Arc<AtomicBool>) -> Result<(), Box<dyn std::error::Error>> {
    let initial = Config::load()?;

    // The unit is `Type=notify`, so systemd reports the service as started
    // only after this call. Sending it after the config check means a bad
    // config leaves the unit in `activating (auto-restart)` rather than
    // showing `active (running)`. Outside systemd this is a no-op.
    #[cfg(target_os = "linux")]
    let _ = sd_notify::notify(&[sd_notify::NotifyState::Ready]);

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;

    // Tracks the last successfully loaded interval so we have a sensible sleep
    // duration even when the config file is temporarily unreadable.
    let mut fallback_interval = initial.update_interval;

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }

        // Re-read config on every cycle so the operator can fix credentials,
        // network label, or UPDATE_INTERVAL without restarting the service.
        let config = match Config::load() {
            Ok(c) => {
                fallback_interval = c.update_interval;
                c
            }
            Err(e) => {
                error!("failed to load config: {e}; retrying in {fallback_interval}s");
                signal_aware_sleep(fallback_interval, &stop);
                continue;
            }
        };

        info!(
            network = %config.network,
            interval_secs = config.update_interval,
            "checking"
        );

        let outcome = match send_update(&client, &config) {
            Ok(response) => parse_response(&response),
            Err(e) => {
                warn!("request failed: {e}; will retry next cycle");
                signal_aware_sleep(config.update_interval, &stop);
                continue;
            }
        };

        handle_response(&outcome, &config.network);

        // Abuse means we are updating too frequently. Back off for an hour so
        // the flag has time to clear, then re-read config. If the operator has
        // reduced UPDATE_INTERVAL in the meantime, normal operation resumes.
        if outcome == UpdateOutcome::Abuse {
            warn!(
                backoff_secs = ABUSE_BACKOFF_SECS,
                "entering backoff; reduce UPDATE_INTERVAL then service will resume automatically"
            );
            signal_aware_sleep(ABUSE_BACKOFF_SECS, &stop);
        } else {
            signal_aware_sleep(config.update_interval, &stop);
        }
    }

    info!("shutting down");
    Ok(())
}

/// Sleep for `secs` seconds, waking every second to check the stop flag.
///
/// Polling once a second is deliberate. Shutdown takes at most about a second,
/// with no condvar, extra thread, or self-pipe. It also works the same way
/// whether the flag is set by a Unix signal handler (where only async-signal-
/// safe work is allowed, so signal-hook just stores to the flag) or by the
/// Windows SCM control handler.
fn signal_aware_sleep(secs: u64, stop: &Arc<AtomicBool>) {
    for _ in 0..secs {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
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

fn handle_response(outcome: &UpdateOutcome, network: &str) {
    match outcome {
        UpdateOutcome::Good(r) => info!("ok: {r}"),
        UpdateOutcome::BadAuth => {
            error!("authentication failed — check DDNS_USERNAME and DDNS_PASSWORD")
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

    // --- parse_response ---

    #[test]
    fn good_prefix_variants() {
        assert_eq!(
            parse_response("good 1.2.3.4"),
            UpdateOutcome::Good("good 1.2.3.4".to_string())
        );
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
        assert_eq!(
            parse_response("goodnight"),
            UpdateOutcome::Good("goodnight".to_string())
        );
    }

    // --- signal_aware_sleep ---

    #[test]
    fn sleep_exits_immediately_when_stop_flag_set() {
        let stop = Arc::new(AtomicBool::new(true));
        let start = std::time::Instant::now();
        signal_aware_sleep(60, &stop);
        // Should return in well under 1 second since the flag is already set.
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn sleep_runs_for_requested_duration() {
        let stop = Arc::new(AtomicBool::new(false));
        let start = std::time::Instant::now();
        signal_aware_sleep(2, &stop);
        assert!(start.elapsed() >= Duration::from_secs(2));
    }
}
