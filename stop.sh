#!/bin/sh
# stop.sh — Stops the OpenDNS updater LaunchAgent.
# Usage: ./stop.sh [--restart]

PLIST_LABEL="com.opendns.updater"
PLIST_DEST="${HOME}/Library/LaunchAgents/${PLIST_LABEL}.plist"

log() { printf '[stop] %s\n' "$*"; }
die() { printf '[stop] ERROR: %s\n' "$*" >&2; exit 1; }

RESTART=0
for arg in "$@"; do
    case "$arg" in
        --restart) RESTART=1 ;;
        *) die "Unknown argument: $arg" ;;
    esac
done

if ! launchctl print "gui/$(id -u)/${PLIST_LABEL}" >/dev/null 2>&1; then
    log "Agent is not loaded."
    exit 0
fi

log "Stopping agent..."
launchctl bootout "gui/$(id -u)/${PLIST_LABEL}" 2>/dev/null || true

if [ "$RESTART" = "1" ]; then
    # Wait for bootout to complete before bootstrapping
    attempt=0
    while launchctl print "gui/$(id -u)/${PLIST_LABEL}" >/dev/null 2>&1; do
        attempt=$((attempt + 1))
        if [ $attempt -ge 60 ]; then
            die "Agent did not stop after 30s."
        fi
        sleep 0.5
    done

    log "Restarting agent..."
    launchctl bootstrap "gui/$(id -u)" "$PLIST_DEST"
    log "Agent restarted."
else
    log "Done."
fi
