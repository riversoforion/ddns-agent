# opendns-updater

Keeps your public IP address registered with [OpenDNS / Cisco Umbrella](https://umbrella.cisco.com) using the [Umbrella Dynamic Network Update API](https://developer.cisco.com/docs/cloud-security/umbrella-dynamic-network-update-api/). Runs as a macOS LaunchAgent inside an Alpine container using Apple's native `container` CLI (macOS 26+).

## Requirements

- macOS 26 or later
- An [OpenDNS](https://www.opendns.com) or Cisco Umbrella account with at least one network configured

The `container` CLI will be installed automatically if not already present.

## Installation

```sh
./install.sh
```

The installer will:

1. Install the `container` CLI if needed (downloads the signed package from GitHub)
2. Start the container system and install the recommended kernel
3. Build the updater image
4. Create a config file at `~/Library/Application Support/opendns-updater/config`
5. Install and start a LaunchAgent that runs at login

If the config file has not been filled in, the agent will not be started until you edit it and run `./install.sh` again.

## Configuration

Edit `~/Library/Application Support/opendns-updater/config`:

```sh
OPENDNS_USERNAME=your@email.com
OPENDNS_PASSWORD=yourpassword
OPENDNS_NETWORK=your-network-label
UPDATE_INTERVAL=300
```

- `OPENDNS_NETWORK` is the label you assigned to your network in the Umbrella dashboard under **Settings > Networks** — not a domain name.
- `UPDATE_INTERVAL` is in seconds. Do not set below 60; Umbrella will flag excessive updates as abuse.
- Do not wrap values in quotes.

After editing the config, restart the agent:

```sh
./stop.sh --restart
```

## Usage

```sh
./stop.sh             # Stop the agent
./stop.sh --restart   # Restart the agent (e.g. after editing config)
./uninstall.sh        # Remove everything
```

## Logs

```sh
# Normal output
tail -f ~/Library/Logs/opendns-updater/updater.log

# Warnings and errors
tail -f ~/Library/Logs/opendns-updater/updater.error.log
```

## Uninstallation

```sh
./uninstall.sh
```

Removes the LaunchAgent, container image, config, app bundle, and logs. Optionally uninstalls the `container` CLI.

## How it works

A minimal Alpine container runs `updater.sh` in a loop. Each cycle it sends a `PUT` request to the Umbrella Dynamic Network Update API authenticated with your credentials. Umbrella detects the public IP of the request automatically — no IP address lookup is needed. The container uses `1.1.1.1` and `8.8.8.8` for DNS so that updates succeed even if your host DNS is filtered by OpenDNS itself.

## File layout

```
opendns-updater/
├── install.sh          # Install and start the agent
├── uninstall.sh        # Remove everything
├── stop.sh             # Stop or restart the agent
└── src/
    ├── Containerfile           # Alpine image definition
    ├── updater.sh              # Runs inside the container
    ├── launch.sh               # LaunchAgent entry point (template)
    ├── com.opendns.updater.plist  # LaunchAgent plist (template)
    ├── Info.plist              # App bundle metadata
    └── config.example          # Config template
```
