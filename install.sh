#!/bin/sh
# install.sh — Sets up the OpenDNS updater on macOS 26.
# Run with: ./install.sh
# Idempotent: safe to run multiple times (e.g. after updating updater.sh).

set -e

PLIST_LABEL="com.opendns.updater"
PLIST_SRC="$(cd "$(dirname "$0")" && pwd)/com.opendns.updater.plist"
PLIST_DEST="${HOME}/Library/LaunchAgents/${PLIST_LABEL}.plist"
CONFIG_DIR="${HOME}/Library/Application Support/opendns-updater"
CONFIG_FILE="${CONFIG_DIR}/config"
CONFIG_EXAMPLE="$(cd "$(dirname "$0")" && pwd)/config.example"
SUPPORT_DIR="${HOME}/Library/Application Support/opendns-updater"
APP_BUNDLE="${SUPPORT_DIR}/OpenDNS Updater.app"
LAUNCH_SCRIPT="${APP_BUNDLE}/Contents/MacOS/opendns-updater-launch"
LOG_DIR="${HOME}/Library/Logs/opendns-updater"
IMAGE_NAME="opendns-updater:latest"
PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
CURRENT_USER="$(whoami)"
MIN_MACOS_MAJOR=26

log() { printf '[install] %s\n' "$*"; }
die() { printf '[install] ERROR: %s\n' "$*" >&2; exit 1; }

# --- 1. macOS version check ---
os_version="$(sw_vers -productVersion)"
os_major="$(printf '%s' "$os_version" | cut -d. -f1)"
if [ "$os_major" -lt "$MIN_MACOS_MAJOR" ]; then
    die "Requires macOS $MIN_MACOS_MAJOR or later. Detected: $os_version"
fi
log "macOS $os_version — OK."

# --- 2. Pre-authenticate sudo ---
# Only a few steps below require administrator privileges.
# Authenticating once here avoids repeated password prompts.
log "Some steps require administrator privileges. You may be prompted for your password."
sudo -v

# --- 3. Install container CLI if not present ---
if command -v container >/dev/null 2>&1; then
    log "container CLI already installed."
else
    log "container CLI not found. Looking for installer package..."

    RELEASES_API="https://api.github.com/repos/apple/container/releases/latest"
    LOCAL_PKG="${PROJECT_DIR}/container-installer.pkg"
    TMP_PKG=""
    TMP_DIR=""

    if [ -f "$LOCAL_PKG" ]; then
        log "Found local package: $LOCAL_PKG"
        PKG_TO_INSTALL="$LOCAL_PKG"
    else
        log "Querying GitHub for latest release..."
        PKG_URL="$(curl --silent --fail --max-time 10 "$RELEASES_API" | \
            grep -o '"browser_download_url": *"[^"]*installer-signed\.pkg"' | \
            grep -o 'https://[^"]*')"

        if [ -n "$PKG_URL" ]; then
            log "Found signed package: $PKG_URL"
            TMP_DIR="$(mktemp -d /tmp/container-installer-XXXXXX)"
            TMP_PKG="${TMP_DIR}/container-installer.pkg"
            log "Downloading..."
            if curl --location --fail --progress-bar --output "$TMP_PKG" "$PKG_URL"; then
                PKG_TO_INSTALL="$TMP_PKG"
            else
                rm -rf "$TMP_DIR"
                TMP_PKG=""
                PKG_URL=""
            fi
        fi

        if [ -z "$PKG_URL" ]; then
            log ""
            log "Could not download the container CLI automatically."
            log ""
            log "To install it manually:"
            log "  1. Download the installer from:"
            log "       https://github.com/apple/container/releases"
            log "  2. Either:"
            log "     a) Place it as container-installer.pkg next to install.sh and re-run:"
            log "          ./install.sh"
            log "     b) Install it yourself and re-run:"
            log "          sudo installer -pkg /path/to/container-installer.pkg -target /"
            log "          ./install.sh"
            log ""
            die "container CLI is required. Install it and re-run this script."
        fi
    fi

    log "Verifying package signature..."
    if ! pkgutil --check-signature "$PKG_TO_INSTALL" | grep -q "Status: signed by"; then
        rm -rf "$TMP_DIR"
        die "Package signature verification failed. The package may be corrupt or tampered with."
    fi
    log "Signature OK."

    log "Installing container CLI..."
    sudo installer -pkg "$PKG_TO_INSTALL" -target / || {
        rm -rf "$TMP_DIR"
        die "Installation failed."
    }
    rm -rf "$TMP_DIR"

    command -v container >/dev/null 2>&1 || \
        die "container CLI installed but not found in PATH."
    log "container CLI installed."
fi

# --- 4. Start container system ---
log "Starting container system..."
if container system status >/dev/null 2>&1; then
    log "Container system already running."
elif ! container system start; then
    die "container system start failed."
else
    log "Container system started."
fi

# Ensure required container data directories exist before any container commands.
# The container system should create these on first run but does not always do so reliably.
CONTAINER_BASE="${HOME}/Library/Application Support/com.apple.container"
for dir in \
    "${CONTAINER_BASE}/content/blobs/sha256" \
    "${CONTAINER_BASE}/kernels"; do
    if [ ! -d "$dir" ]; then
        log "Creating missing directory: $dir"
        mkdir -p "$dir"
    fi
done
if [ ! -d "/var/lib/container-builder-shim/exports" ]; then
    log "Creating missing directory: /var/lib/container-builder-shim/exports"
    sudo mkdir -p "/var/lib/container-builder-shim/exports"
fi
sudo chown "$CURRENT_USER" "/var/lib/container-builder-shim/exports"

# Install the recommended kernel if one is not already present.
# Must run after the kernels directory is created above.
if [ -z "$(ls -A "${CONTAINER_BASE}/kernels" 2>/dev/null)" ]; then
    log "Installing recommended kernel..."
    if ! container system kernel set --recommended; then
        die "Failed to install kernel. Try running: container system kernel set --recommended"
    fi
else
    log "Kernel already installed."
fi

# --- 5. Create support and log directories ---
mkdir -p "$SUPPORT_DIR"
mkdir -p "$LOG_DIR"
mkdir -p "${HOME}/Library/LaunchAgents"
mkdir -p "${APP_BUNDLE}/Contents/MacOS"
cp "${PROJECT_DIR}/Info.plist" "${APP_BUNDLE}/Contents/Info.plist"

# --- 6. Deploy config if not already customized ---
CONFIG_MISSING=0
if [ ! -f "$CONFIG_FILE" ]; then
    cp "$CONFIG_EXAMPLE" "$CONFIG_FILE"
    chmod 600 "$CONFIG_FILE"
    CONFIG_MISSING=1
elif grep -q "your@email.com" "$CONFIG_FILE"; then
    CONFIG_MISSING=1
fi
if [ "$CONFIG_MISSING" = "1" ]; then
    log ""
    log "IMPORTANT: Edit $CONFIG_FILE with your OpenDNS credentials:"
    log "  OPENDNS_USERNAME, OPENDNS_PASSWORD, OPENDNS_NETWORK"
    log ""
fi

# --- 7. Write launcher script ---
log "Writing launcher script to $LAUNCH_SCRIPT..."
sed "s|__CONFIG_FILE__|${CONFIG_FILE}|g" "${PROJECT_DIR}/launch.sh" > "$LAUNCH_SCRIPT"
chmod 755 "$LAUNCH_SCRIPT"

# --- 8. Build container image ---
log "Starting builder..."
container builder start
log "Building image '$IMAGE_NAME'..."
container build --tag "$IMAGE_NAME" "$PROJECT_DIR"
log "Image built."

log "Stopping builder..."
container builder stop 2>/dev/null || true

# --- 9. Install LaunchAgent plist ---
log "Installing LaunchAgent plist..."
sed \
    -e "s|__LAUNCH_SCRIPT__|${LAUNCH_SCRIPT}|g" \
    -e "s|__LOG_DIR__|${LOG_DIR}|g" \
    "$PLIST_SRC" > "$PLIST_DEST"
chmod 644 "$PLIST_DEST"

# Unload first if already loaded (handles re-installation)
if launchctl print "gui/$(id -u)/${PLIST_LABEL}" >/dev/null 2>&1; then
    launchctl bootout "gui/$(id -u)/${PLIST_LABEL}" 2>/dev/null || true
    attempt=0
    while launchctl print "gui/$(id -u)/${PLIST_LABEL}" >/dev/null 2>&1; do
        attempt=$((attempt + 1))
        [ $attempt -ge 60 ] && { echo "ERROR: Agent did not stop in time." >&2; exit 1; }
        sleep 0.5
    done
fi

if [ "$CONFIG_MISSING" = "1" ]; then
    log ""
    log "Agent NOT loaded — credentials have not been configured yet."
    log "After editing $CONFIG_FILE, run:"
    log "  launchctl bootstrap gui/\$(id -u) $PLIST_DEST"
    log ""
else
    launchctl bootstrap "gui/$(id -u)" "$PLIST_DEST"
    log "Agent loaded and running."
    log ""
    log "Check status : launchctl print gui/$(id -u)/${PLIST_LABEL}"
    log "Watch logs   : tail -f ${LOG_DIR}/updater.log"
fi

log "Installation complete."
