#!/bin/sh
# uninstall.sh — Removes the OpenDNS updater and optionally the container CLI.
# Run with: ./uninstall.sh

set -e

PLIST_LABEL="com.opendns.updater"
PLIST_DEST="/Library/LaunchDaemons/${PLIST_LABEL}.plist"
LAUNCHER="/usr/local/bin/opendns-updater-launch.sh"
CONFIG_DIR="/etc/opendns-updater"
NEWSYSLOG_CONF="/etc/newsyslog.d/opendns-updater.conf"
IMAGE_NAME="opendns-updater:latest"
CONTAINER_UNINSTALLER="/usr/local/bin/uninstall-container.sh"

log() { printf '[uninstall] %s\n' "$*"; }

# --- Pre-authenticate sudo ---
log "Some steps require administrator privileges. You may be prompted for your password."
sudo -v

# --- 1. Stop and unload the LaunchDaemon ---
if sudo launchctl print "system/$PLIST_LABEL" >/dev/null 2>&1; then
    log "Stopping daemon..."
    sudo launchctl bootout "system/$PLIST_LABEL" 2>/dev/null || true
else
    log "Daemon not loaded — skipping."
fi

# --- 2. Remove the container (if running) and image ---
if command -v container >/dev/null 2>&1; then
    container rm --force opendns-updater 2>/dev/null || true
    if container images 2>/dev/null | grep -q "opendns-updater"; then
        log "Removing container image..."
        container rmi "$IMAGE_NAME" 2>/dev/null || true
    fi
fi

# --- 3. Remove installed files ---
for path in "$PLIST_DEST" "$LAUNCHER" "$NEWSYSLOG_CONF"; do
    if [ -e "$path" ]; then
        log "Removing $path..."
        sudo rm -f "$path"
    fi
done

# --- 4. Remove log files ---
sudo rm -f /var/log/opendns-updater.log /var/log/opendns-updater.error.log
log "Removed log files."

# --- 5. Remove config directory (contains credentials) ---
if [ -d "$CONFIG_DIR" ]; then
    log "Removing $CONFIG_DIR (contains credentials)..."
    sudo rm -rf "$CONFIG_DIR"
fi

# --- 6. Optionally uninstall the container CLI ---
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
