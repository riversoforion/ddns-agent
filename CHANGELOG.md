# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.0] - 2026-12-28

First stable release. ddns-agent is a rewrite in Rust that ships as a single native binary with no runtime dependencies.

### Added

- Update loop that keeps your public IP registered with OpenDNS / Cisco Umbrella through the Dynamic Network Update API, with handling for each API response (`good`, `badauth`, `nohost`, `!yours`, `abuse`, `911`).
- Backoff of one hour when the API flags requests as abusive.
- Configuration reloaded on every cycle, so credentials, network label and update interval can be changed without restarting the service.
- `install` and `uninstall` subcommands that register or remove the system service, with `--yes` to skip prompts on uninstall.
- macOS support (Apple Silicon) as a LaunchAgent (default, runs as your user and needs no sudo) or a LaunchDaemon (`--mode daemon`, runs at boot as root).
- Linux support (x86_64, aarch64) as a systemd service, including `sd_notify` readiness and root-only config access through systemd credentials.
- Windows support (x86_64, aarch64) as a Windows Service.
- `run` subcommand to run the update loop in the foreground for testing.
- `--version` output that includes the commit hash and build timestamp.
- macOS release binaries are signed with a Developer ID certificate and notarized by Apple.
- Release archives for all five supported targets, each including `config.example`.

### Changed

- The macOS agent-mode binary installs to `~/.local/bin/ddns-agent` so that installation needs no root.
- The LaunchAgent/LaunchDaemon label is `io.github.riversoforion.ddns-agent`.
- The project is named `ddns-agent` (previously `opendns-updater`).
- Licensed under Apache-2.0.

### Fixed

- Re-installing while the service is running no longer fails with `Text file busy` (Linux) or a file-lock error (Windows). The service is stopped before the binary is replaced.
- Windows install is idempotent, and uninstall tolerates a missing service. Service errors now show the underlying cause.
- `run` no longer hangs on Windows without output, because foreground logs go to stdout.
- macOS `uninstall --yes` removes the binary and config without a permission error.
- The missing-config error message points to the correct location of `config.example`.

[Unreleased]: https://github.com/riversoforion/ddns-agent/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/riversoforion/ddns-agent/releases/tag/v1.0.0
