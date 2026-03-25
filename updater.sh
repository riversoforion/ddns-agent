#!/bin/sh
# updater.sh — Umbrella Dynamic Network Update API client
# Runs inside an Alpine container. Credentials injected via environment variables.
# Umbrella detects the source IP of the PUT request automatically — no myip parameter needed.

# --- Validate required environment variables ---
missing=""
for var in OPENDNS_USERNAME OPENDNS_PASSWORD OPENDNS_NETWORK; do
    eval val=\$$var
    if [ -z "$val" ]; then
        missing="$missing $var"
    fi
done
if [ -n "$missing" ]; then
    printf '%s [opendns-updater] ERROR: Missing required environment variables:%s\n' \
        "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$missing" >&2
    exit 1
fi

# --- Configuration ---
UPDATE_INTERVAL="${UPDATE_INTERVAL:-300}"
OPENDNS_API="https://updates.opendns.com/nic/update"

log() {
    printf '%s [opendns-updater] %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$*"
}

err() {
    printf '%s [opendns-updater] %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$*" >&2
}

log "Starting. Network: ${OPENDNS_NETWORK}. Interval: ${UPDATE_INTERVAL}s."

while true; do
    (
        response="$(curl \
            --silent \
            --show-error \
            --fail \
            --max-time 15 \
            --retry 2 \
            --retry-delay 5 \
            --request PUT \
            --header 'Content-Type: application/json' \
            --user "${OPENDNS_USERNAME}:${OPENDNS_PASSWORD}" \
            "${OPENDNS_API}?hostname=${OPENDNS_NETWORK}" \
            2>&1)" || {
            err "WARNING: Request failed: ${response}. Will retry next cycle."
            exit 0
        }

        case "$response" in
            good*)
                log "OK: ${response}" ;;
            badauth)
                err "ERROR: Authentication failed. Check OPENDNS_USERNAME and OPENDNS_PASSWORD." ;;
            nohost)
                err "ERROR: Network '${OPENDNS_NETWORK}' not found in account." ;;
            '!yours')
                err "ERROR: Network IP is managed by a different administrator." ;;
            abuse)
                err "ERROR: Update requests flagged as abusive. Reduce UPDATE_INTERVAL." ;;
            911)
                err "WARNING: Umbrella server error. Will retry next cycle." ;;
            *)
                err "WARNING: Unexpected response: '${response}'. Will retry next cycle." ;;
        esac
    )

    sleep "$UPDATE_INTERVAL"
done
