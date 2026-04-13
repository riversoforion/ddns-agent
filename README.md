# opendns-updater

Keeps your public IP address registered with [OpenDNS / Cisco Umbrella](https://umbrella.cisco.com) using the [Umbrella Dynamic Network Update API](https://developer.cisco.com/docs/cloud-security/umbrella-dynamic-network-update-api/).

A single native binary with no runtime dependencies. Runs as a background service on macOS, Linux, and Windows.

## Platforms

| Platform | Architecture | Service mechanism |
|----------|-------------|-------------------|
| macOS | aarch64, x86_64 | LaunchAgent (user) or LaunchDaemon (system) |
| Linux | x86_64, aarch64 | systemd |
| Windows | x86_64, aarch64 | Windows Service |

## Installation

Download the binary for your platform from the [releases page](../../releases) and place it somewhere on your `PATH` (e.g. `/usr/local/bin` on macOS/Linux).

### 1. Create a config file

Copy `config.example` to the appropriate location and fill in your credentials:

| Platform | Config path |
|----------|-------------|
| macOS (LaunchAgent) | `~/Library/Application Support/opendns-updater/config` |
| macOS (LaunchDaemon) | `/etc/opendns-updater/config` |
| Linux | `/etc/opendns-updater/config` |
| Windows | `%PROGRAMDATA%\opendns-updater\config` |

```sh
OPENDNS_USERNAME=your@email.com
OPENDNS_PASSWORD=yourpassword
OPENDNS_NETWORK=your-network-label
UPDATE_INTERVAL=300
```

- `OPENDNS_NETWORK` is the label assigned to your network in the Umbrella dashboard under **Settings → Networks** — not a domain name.
- `UPDATE_INTERVAL` is in seconds (minimum 60; Umbrella flags excessive updates as abuse).
- Do not wrap values in quotes.

Lock down the file after creating it:

```sh
# macOS / Linux
chmod 600 /path/to/config

# Windows (PowerShell)
icacls "$env:PROGRAMDATA\opendns-updater\config" /inheritance:r /grant:r "$env:USERNAME:(R)"
```

### 2. Register as a system service

```sh
# macOS — install as LaunchAgent (runs as your user, default)
opendns-updater install

# macOS — install as LaunchDaemon (runs at boot as root, requires sudo)
sudo opendns-updater install --mode daemon

# Linux (requires root)
sudo opendns-updater install

# Windows (run as Administrator)
opendns-updater install
```

### 3. Verify

```sh
# macOS
launchctl list | grep opendns
tail -f ~/Library/Logs/opendns-updater/updater.log

# Linux
systemctl status opendns-updater
journalctl -u opendns-updater -f

# Windows (PowerShell)
Get-Service opendns-updater
Get-Content "$env:PROGRAMDATA\opendns-updater\logs\updater.log" -Wait
```

## Uninstallation

```sh
# macOS (agent)
opendns-updater uninstall

# macOS (daemon)
sudo opendns-updater uninstall --mode daemon

# Linux
sudo opendns-updater uninstall

# Windows (Administrator)
opendns-updater uninstall
```

## Running in the foreground

```sh
opendns-updater run
```

Useful for testing config or verifying connectivity before installing as a service. Logs go to stderr. Press Ctrl-C to stop.

## Configuration

The config file is re-read on every update cycle — you can edit credentials or the update interval without restarting the service.

| Field | Required | Default | Notes |
|-------|----------|---------|-------|
| `OPENDNS_USERNAME` | Yes | — | Umbrella dashboard email |
| `OPENDNS_PASSWORD` | Yes | — | Umbrella dashboard password |
| `OPENDNS_NETWORK` | Yes | — | Network label from Settings → Networks |
| `UPDATE_INTERVAL` | No | `300` | Seconds between updates; minimum 60 |

## How it works

Each update cycle sends a `PUT` request to the Umbrella Dynamic Network Update API authenticated with your credentials. Umbrella detects the public IP of the outgoing request automatically — no separate IP lookup is needed. On an `abuse` response (interval too short), the updater backs off for one hour before resuming.

## Version

```sh
opendns-updater -V
```

Prints the version number, git commit, and build timestamp.
