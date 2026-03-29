#!/bin/sh
# uninstall.sh — Removes the OpenDNS updater and optionally the container CLI.
# Run with: ./uninstall.sh

set -e

PLIST_LABEL="com.opendns.updater"
PLIST_DEST="${HOME}/Library/LaunchAgents/${PLIST_LABEL}.plist"
SUPPORT_DIR="${HOME}/Library/Application Support/opendns-updater"
APP_BUNDLE="${SUPPORT_DIR}/OpenDNS Updater.app"
LOG_DIR="${HOME}/Library/Logs/opendns-updater"
IMAGE_NAME="opendns-updater:latest"
CONTAINER_UNINSTALLER="/usr/local/bin/uninstall-container.sh"

log() { printf '[uninstall] %s\n' "$*"; }

# --- 1. Unload the LaunchAgent ---
if launchctl print "gui/$(id -u)/${PLIST_LABEL}" >/dev/null 2>&1; then
    log "Stopping agent..."
    launchctl bootout "gui/$(id -u)/${PLIST_LABEL}" 2>/dev/null || true
else
    log "Agent not loaded — skipping."
fi

# --- 2. Remove the container (if running) and image ---
if command -v container >/dev/null 2>&1; then
    container rm --force opendns-updater 2>/dev/null || true
    if container images 2>/dev/null | grep -q "opendns-updater"; then
        log "Removing container image..."
        container rmi "$IMAGE_NAME" 2>/dev/null || true
    fi
fi

# --- 3. Remove plist ---
rm -f "$PLIST_DEST"
log "Removed plist."

# --- 4. Remove support directory (contains config and launcher) ---
if [ -d "$SUPPORT_DIR" ]; then
    log "Removing $SUPPORT_DIR (contains config and launcher)..."
    rm -rf "$SUPPORT_DIR"
fi

# --- 5. Remove log directory ---
if [ -d "$LOG_DIR" ]; then
    log "Removing $LOG_DIR..."
    rm -rf "$LOG_DIR"
fi

# --- 6. Remove builder shim exports directory ---
if [ -d "/var/lib/container-builder-shim/exports" ]; then
    log "Removing /var/lib/container-builder-shim/exports..."
    sudo rm -rf "/var/lib/container-builder-shim/exports"
fi

# --- 7. Optionally uninstall the container CLI ---
log ""
printf '[uninstall] Uninstall the container CLI as well? [y/N] '
read -r answer
case "$answer" in
    [yY]*)
        if [ -x "$CONTAINER_UNINSTALLER" ]; then
            log ""
            printf '[uninstall] Delete container user data as well? [y/N] '
            read -r data_answer
            case "$data_answer" in
                [yY]*) cli_flag="-d" ;;
                *)     cli_flag="-k" ;;
            esac
            log "Running $CONTAINER_UNINSTALLER $cli_flag..."
            sudo "$CONTAINER_UNINSTALLER" "$cli_flag"
        else
            log "Uninstaller not found at $CONTAINER_UNINSTALLER — skipping."
        fi
        ;;
    *)
        log "Keeping container CLI."
        ;;
esac

log ""
log "Uninstall complete."
