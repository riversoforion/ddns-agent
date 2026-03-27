#!/bin/sh
# install.sh — Sets up the OpenDNS updater on macOS 26.
# Run with: ./install.sh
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
# Several steps below require administrator privileges.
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
# --enable-kernel-install downloads the default kernel automatically if not present.
# We check status first so we can treat "already running" as success.
log "Starting container system..."
if container system status 2>/dev/null | grep -q "running"; then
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

# Install the recommended kernel if one is not already configured.
# Must run after the kernels directory is created above.
log "Installing recommended kernel..."
if ! container system kernel set --recommended; then
    die "Failed to install kernel. Try running: container system kernel set --recommended"
fi

# --- 5. Create config directory ---
sudo install -d -m 700 "$CONFIG_DIR"
sudo chown root:wheel "$CONFIG_DIR"

# --- 6. Deploy config template if no config exists yet ---
CONFIG_MISSING=0
if [ ! -f "$CONFIG_FILE" ]; then
    TMPCONF="$(mktemp)"
    cp "$CONFIG_EXAMPLE" "$TMPCONF"
    sudo mv "$TMPCONF" "$CONFIG_FILE"
    sudo chmod 600 "$CONFIG_FILE"
    sudo chown root:wheel "$CONFIG_FILE"
    CONFIG_MISSING=1
    log ""
    log "IMPORTANT: Edit $CONFIG_FILE with your OpenDNS credentials:"
    log "  OPENDNS_USERNAME, OPENDNS_PASSWORD, OPENDNS_NETWORK"
    log ""
fi

# --- 7. Write launcher wrapper script ---
log "Installing launcher script to $LAUNCHER_DEST..."
TMPLAUNCHER="$(mktemp)"
cat > "$TMPLAUNCHER" << 'EOF'
#!/bin/sh
# opendns-updater-launch.sh
# Invoked by the com.opendns.updater LaunchDaemon. Runs as root.

set -e

CONTAINER_NAME="opendns-updater"
IMAGE_NAME="opendns-updater:latest"
CONFIG_FILE="/etc/opendns-updater/config"
# container commands must run as the user whose API server manages the images.
# __CONTAINER_USER__ is substituted with the actual username by install.sh.
RUN_AS="sudo -u __CONTAINER_USER__"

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
    if $RUN_AS container system status 2>/dev/null | grep -q "running" || \
       $RUN_AS container system start --disable-kernel-install 2>/dev/null; then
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
$RUN_AS container rm --force "$CONTAINER_NAME" 2>/dev/null || true

# Run the container in the foreground.
# exec replaces this shell's PID so launchd supervises the container directly.
log "Starting container..."
exec $RUN_AS container run \
    --name "$CONTAINER_NAME" \
    --rm \
    --dns 1.1.1.1 \
    --dns 8.8.8.8 \
    --env-file "$CONFIG_FILE" \
    "$IMAGE_NAME"
EOF
# Substitute the real username into the placeholder
sed -i '' "s/__CONTAINER_USER__/${CURRENT_USER}/g" "$TMPLAUNCHER"
sudo mv "$TMPLAUNCHER" "$LAUNCHER_DEST"
sudo chmod 755 "$LAUNCHER_DEST"
sudo chown root:wheel "$LAUNCHER_DEST"

# --- 8. Build container image ---
log "Building image '$IMAGE_NAME'..."
container build --tag "$IMAGE_NAME" "$PROJECT_DIR"
log "Image built."

# --- 9. Install newsyslog rotation config ---
# Rotates each log file daily, keeps 7 archives, compresses with gzip.
NEWSYSLOG_CONF="/etc/newsyslog.d/opendns-updater.conf"
log "Installing log rotation config to $NEWSYSLOG_CONF..."
TMPNEWSYSLOG="$(mktemp)"
cat > "$TMPNEWSYSLOG" << 'NEWSYSLOG_EOF'
# logfile                           owner       mode  count  size  when  flags
/var/log/opendns-updater.log        root:wheel  644   7      *     @T00  J
/var/log/opendns-updater.error.log  root:wheel  644   7      *     @T00  J
NEWSYSLOG_EOF
sudo mv "$TMPNEWSYSLOG" "$NEWSYSLOG_CONF"
sudo chmod 644 "$NEWSYSLOG_CONF"
sudo chown root:wheel "$NEWSYSLOG_CONF"

# --- 10. Install and (optionally) load LaunchDaemon ---
log "Installing LaunchDaemon plist..."
sudo cp "$PLIST_SRC" "$PLIST_DEST"
sudo chmod 644 "$PLIST_DEST"
sudo chown root:wheel "$PLIST_DEST"

# Unload first if already loaded (handles re-installation)
sudo launchctl bootout "system/$PLIST_LABEL" 2>/dev/null || true

if [ "$CONFIG_MISSING" = "1" ]; then
    log ""
    log "Daemon NOT loaded — credentials have not been configured yet."
    log "After editing $CONFIG_FILE, run:"
    log "  sudo launchctl bootstrap system $PLIST_DEST"
    log ""
else
    sudo launchctl bootstrap system "$PLIST_DEST"
    log "Daemon loaded and running."
    log ""
    log "Check status : sudo launchctl print system/$PLIST_LABEL"
    log "Watch logs   : tail -f /var/log/opendns-updater.log"
fi

log "Installation complete."
