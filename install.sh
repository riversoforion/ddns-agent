#!/bin/sh
# install.sh — Sets up the OpenDNS updater on macOS 26.
# Run with: sudo ./install.sh
# Idempotent: safe to run multiple times (e.g. after updating updater.sh).

set -e

PLIST_LABEL="com.opendns.updater"
PLIST_SRC="$(cd "$(dirname "$0")" && pwd)/com.opendns.updater.plist"
PLIST_DEST="/Library/LaunchDaemons/${PLIST_LABEL}.plist"
CONFIG_DIR="/etc/opendns-updater"
CONFIG_FILE="${CONFIG_DIR}/config"
CONFIG_EXAMPLE="$(cd "$(dirname "$0")" && pwd)/config.example"
LAUNCHER_DEST="/usr/local/bin/opendns-updater-launch.sh"
IMAGE_NAME="opendns-updater:latest"
PROJECT_DIR="$(cd "$(dirname "$0")" && pwd)"
MIN_MACOS_MAJOR=26

log() { printf '[install] %s\n' "$*"; }
die() { printf '[install] ERROR: %s\n' "$*" >&2; exit 1; }

# --- 1. Root check ---
if [ "$(id -u)" -ne 0 ]; then
    die "Must be run as root. Use: sudo ./install.sh"
fi

# --- 2. macOS version check ---
os_version="$(sw_vers -productVersion)"
os_major="$(printf '%s' "$os_version" | cut -d. -f1)"
if [ "$os_major" -lt "$MIN_MACOS_MAJOR" ]; then
    die "Requires macOS $MIN_MACOS_MAJOR or later. Detected: $os_version"
fi
log "macOS $os_version — OK."

# --- 3. Install container CLI if not present ---
if command -v container >/dev/null 2>&1; then
    log "container CLI already installed."
else
    log "container CLI not found. Checking for installer package..."

    # The .pkg is distributed via the open-source release at:
    # https://github.com/apple/containerization/releases
    # Verify the asset name at that URL before running this script.
    PKG_URL="https://github.com/apple/containerization/releases/latest/download/container-installer.pkg"
    TMP_PKG="$(mktemp /tmp/container-installer-XXXXXX.pkg)"

    log "Downloading from: $PKG_URL"
    if ! curl --location --fail --progress-bar --output "$TMP_PKG" "$PKG_URL"; then
        rm -f "$TMP_PKG"
        die "Download failed. Verify the package URL at https://github.com/apple/containerization/releases and update PKG_URL in this script."
    fi

    log "Installing container CLI..."
    installer -pkg "$TMP_PKG" -target / || {
        rm -f "$TMP_PKG"
        die "Installation failed."
    }
    rm -f "$TMP_PKG"

    command -v container >/dev/null 2>&1 || \
        die "container CLI installed but not found in PATH."
    log "container CLI installed."
fi

# --- 4. Start container system ---
# This is required before building the image.
# On first run it may need to download a Linux kernel — this is interactive.
log "Starting container system (may prompt for kernel download on first run)..."
if ! container system start; then
    die "container system start failed. If prompted for a kernel download, accept it and re-run this script."
fi
log "Container system started."

# --- 5. Create config directory ---
install -d -m 700 "$CONFIG_DIR"
chown root:wheel "$CONFIG_DIR"

# --- 6. Deploy config template if no config exists yet ---
CONFIG_MISSING=0
if [ ! -f "$CONFIG_FILE" ]; then
    cp "$CONFIG_EXAMPLE" "$CONFIG_FILE"
    chmod 600 "$CONFIG_FILE"
    chown root:wheel "$CONFIG_FILE"
    CONFIG_MISSING=1
    log ""
    log "IMPORTANT: Edit $CONFIG_FILE with your OpenDNS credentials:"
    log "  OPENDNS_USERNAME, OPENDNS_PASSWORD, OPENDNS_NETWORK"
    log ""
fi

# --- 7. Write launcher wrapper script ---
log "Installing launcher script to $LAUNCHER_DEST..."
cat > "$LAUNCHER_DEST" << 'EOF'
#!/bin/sh
# opendns-updater-launch.sh
# Invoked by the com.opendns.updater LaunchDaemon. Runs as root.

set -e

CONTAINER_NAME="opendns-updater"
IMAGE_NAME="opendns-updater:latest"
CONFIG_FILE="/etc/opendns-updater/config"

log() {
    printf '%s [opendns-launcher] %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "$*"
}

# Verify config file is present
if [ ! -f "$CONFIG_FILE" ]; then
    log "ERROR: $CONFIG_FILE not found. Fill in credentials from config.example, then:"
    log "  sudo launchctl bootstrap system /Library/LaunchDaemons/com.opendns.updater.plist"
    exit 1
fi

# Wait for container system to be healthy (it may still be initializing at boot)
log "Waiting for container system..."
attempt=0
max_attempts=12  # 12 * 5s = 60s max
while [ $attempt -lt $max_attempts ]; do
    if container system start 2>/dev/null; then
        log "Container system ready."
        break
    fi
    attempt=$((attempt + 1))
    log "Not ready yet (attempt $attempt/$max_attempts). Retrying in 5s..."
    sleep 5
done

if [ $attempt -eq $max_attempts ]; then
    log "ERROR: Container system did not become ready after 60s."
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
EOF
chmod 755 "$LAUNCHER_DEST"
chown root:wheel "$LAUNCHER_DEST"

# --- 8. Build container image ---
log "Building image '$IMAGE_NAME'..."
container build --tag "$IMAGE_NAME" "$PROJECT_DIR"
log "Image built."

# --- 9. Install newsyslog rotation config ---
# Rotates each log file daily, keeps 7 archives, compresses with gzip.
NEWSYSLOG_CONF="/etc/newsyslog.d/opendns-updater.conf"
log "Installing log rotation config to $NEWSYSLOG_CONF..."
cat > "$NEWSYSLOG_CONF" << 'NEWSYSLOG_EOF'
# logfile                           owner       mode  count  size  when  flags
/var/log/opendns-updater.log        root:wheel  644   7      *     @T00  J
/var/log/opendns-updater.error.log  root:wheel  644   7      *     @T00  J
NEWSYSLOG_EOF
chmod 644 "$NEWSYSLOG_CONF"
chown root:wheel "$NEWSYSLOG_CONF"

# --- 10. Install and (optionally) load LaunchDaemon ---
log "Installing LaunchDaemon plist..."
cp "$PLIST_SRC" "$PLIST_DEST"
chmod 644 "$PLIST_DEST"
chown root:wheel "$PLIST_DEST"

# Unload first if already loaded (handles re-installation)
launchctl bootout "system/$PLIST_LABEL" 2>/dev/null || true

if [ "$CONFIG_MISSING" = "1" ]; then
    log ""
    log "Daemon NOT loaded — credentials have not been configured yet."
    log "After editing $CONFIG_FILE, run:"
    log "  sudo launchctl bootstrap system $PLIST_DEST"
    log ""
else
    launchctl bootstrap system "$PLIST_DEST"
    log "Daemon loaded and running."
    log ""
    log "Check status : sudo launchctl print system/$PLIST_LABEL"
    log "Watch logs   : tail -f /var/log/opendns-updater.log"
fi

log "Installation complete."
