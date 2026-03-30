#!/bin/sh
# launch.sh — Invoked by the com.opendns.updater LaunchAgent.
# Runs as the current user, so container commands work without privilege juggling.
# __CONFIG_FILE__ is substituted with the actual path by install.sh.

set -e

# launchd provides a minimal PATH that excludes /usr/local/bin where container lives.
export PATH="/usr/local/bin:/usr/bin:/bin"

CONTAINER_NAME="opendns-updater"
IMAGE_NAME="opendns-updater:latest"
CONFIG_FILE="__CONFIG_FILE__"

log() {
    printf '%s [opendns-launcher] %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$*"
}

err() {
    printf '%s [opendns-launcher] %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$*" >&2
}

if [ ! -f "$CONFIG_FILE" ]; then
    err "ERROR: $CONFIG_FILE not found. Edit it with your OpenDNS credentials, then:"
    err "  launchctl bootstrap gui/\$(id -u) ~/Library/LaunchAgents/com.opendns.updater.plist"
    exit 1
fi

# Wait for the container system to be ready (may still be initializing at login)
log "Waiting for container system..."
attempt=0
max_attempts=12  # 12 * 5s = 60s max
while [ $attempt -lt $max_attempts ]; do
    if container system status >/dev/null 2>&1 || \
       container system start --disable-kernel-install >/dev/null 2>&1; then
        log "Container system ready."
        break
    fi
    attempt=$((attempt + 1))
    log "Not ready yet (attempt $attempt/$max_attempts). Retrying in 5s..."
    sleep 5
done

if [ $attempt -eq $max_attempts ]; then
    err "ERROR: Container system did not become ready after 60s."
    exit 1
fi

# Remove any stale container left from a previous crashed run
container rm --force "$CONTAINER_NAME" 2>/dev/null || true

# Run the container in the foreground.
# exec replaces this shell's PID so launchd supervises the container directly.
log "Starting container..."
exec container run \
    --name "$CONTAINER_NAME" \
    --rm \
    --dns 1.1.1.1 \
    --dns 8.8.8.8 \
    --env-file "$CONFIG_FILE" \
    "$IMAGE_NAME"
