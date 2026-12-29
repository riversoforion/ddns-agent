# ddns-agent

Keeps your public IP address registered with [OpenDNS / Cisco Umbrella](https://umbrella.cisco.com) using the [Umbrella Dynamic Network Update API](https://developer.cisco.com/docs/cloud-security/umbrella-dynamic-network-update-api/).

A single native binary with no runtime dependencies. Runs as a background service on macOS, Linux, and Windows.

## Platforms

| Platform | Architecture | Service mechanism |
|----------|-------------|-------------------|
| macOS | aarch64 (Apple Silicon) | LaunchAgent (user) or LaunchDaemon (system) |
| Linux | x86_64, aarch64 | systemd (≥ 250) |
| Windows | x86_64, aarch64 | Windows Service |

## Installation

Download the binary for your platform from the [releases page](../../releases) and place it somewhere on your `PATH` (e.g. `/usr/local/bin` on macOS/Linux).

### 1. Create a config file

Copy `config.example` to the appropriate location and fill in your credentials:

| Platform | Config path |
|----------|-------------|
| macOS (LaunchAgent) | `~/Library/Application Support/ddns-agent/config` |
| macOS (LaunchDaemon) | `/etc/ddns-agent/config` |
| Linux | `/etc/ddns-agent/config` |
| Windows | `%PROGRAMDATA%\ddns-agent\config` |

```sh
DDNS_USERNAME=your@email.com
DDNS_PASSWORD=yourpassword
DDNS_NETWORK=your-network-label
UPDATE_INTERVAL=300
```

- `DDNS_NETWORK` is the label assigned to your network in the Umbrella dashboard under **Settings → Networks** — not a domain name.
- `UPDATE_INTERVAL` is in seconds (minimum 60; Umbrella flags excessive updates as abuse).
- Do not wrap values in quotes.

Lock down the file after creating it:

```sh
# macOS / Linux
chmod 600 /path/to/config

# Linux / macOS LaunchDaemon: the file must be owned by root
sudo chown root:root /etc/ddns-agent/config    # Linux
sudo chown root:wheel /etc/ddns-agent/config   # macOS

# Windows (PowerShell)
icacls "$env:PROGRAMDATA\ddns-agent\config" /inheritance:r /grant:r "$env:USERNAME:(R)"
```

### 2. Register as a system service

```sh
# macOS — install as LaunchAgent (runs as your user, default)
ddns-agent install

# macOS — install as LaunchDaemon (runs at boot as root, requires sudo)
sudo ddns-agent install --mode daemon

# Linux (requires root)
sudo ddns-agent install

# Windows (run as Administrator)
ddns-agent install
```

### 3. Verify

```sh
# macOS
launchctl list | grep ddns
tail -f ~/Library/Logs/ddns-agent/updater.log

# Linux (check the journal for a `good` response; status alone doesn't confirm updates succeed)
systemctl status ddns-agent
journalctl -u ddns-agent -f

# Windows (PowerShell)
Get-Service ddns-agent
# Logs rotate daily (updater.log.YYYY-MM-DD); this follows the newest one
Get-ChildItem "$env:PROGRAMDATA\ddns-agent\logs\updater.log.*" |
    Sort-Object LastWriteTime | Select-Object -Last 1 | Get-Content -Wait
```

## Uninstallation

```sh
# macOS (agent)
ddns-agent uninstall

# macOS (daemon)
sudo ddns-agent uninstall --mode daemon

# Linux
sudo ddns-agent uninstall

# Windows (Administrator)
ddns-agent uninstall
```

## Running in the foreground

```sh
ddns-agent run
```

Useful for testing config or verifying connectivity before installing as a service. Logs go to stdout. Press Ctrl-C to stop.

## Configuration

The config file is re-read on every update cycle — you can edit credentials or the update interval without restarting the service.

**Linux exception:** the service runs as an unprivileged dynamic user that cannot read the root-only config directly. systemd passes it a private copy (via `LoadCredential=`) when the service starts, so after editing the config run `sudo systemctl restart ddns-agent`.

If the config is missing or invalid when the service starts, it exits with an error, so the service manager shows it as failed. Problems introduced while it is running are logged and retried each cycle.

| Field | Required | Default | Notes |
|-------|----------|---------|-------|
| `DDNS_USERNAME` | Yes | — | Umbrella dashboard email |
| `DDNS_PASSWORD` | Yes | — | Umbrella dashboard password |
| `DDNS_NETWORK` | Yes | — | Network label from Settings → Networks |
| `UPDATE_INTERVAL` | No | `300` | Seconds between updates; minimum 60 |

## How it works

Each update cycle sends a `PUT` request to the Umbrella Dynamic Network Update API authenticated with your credentials. Umbrella detects the public IP of the outgoing request automatically — no separate IP lookup is needed. On an `abuse` response (interval too short), the updater backs off for one hour before resuming.

## Version

```sh
ddns-agent -V
```

Prints the version number, git commit, and build timestamp.
