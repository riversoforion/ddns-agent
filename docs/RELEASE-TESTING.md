# Release Testing

Manual test plan to run before every release. Automated CI (`just ci`) covers
formatting, clippy on all targets, and unit tests; this checklist covers what
CI can't: real service managers, real credentials, and the signed release
artifacts.

## Release flow

1. Bump `version` in `Cargo.toml` and commit.
2. Push a pre-release tag, e.g. `v1.1.0-rc.1`. The release workflow builds all
   targets and publishes a GitHub **pre-release** (any tag containing `-` is
   marked as a pre-release).
3. Download the artifacts from that pre-release and work through this checklist.
4. Fix issues, then tag `rc.2`, `rc.3`, … as needed. Re-run any affected sections.
5. When everything passes, push the final tag (e.g. `v1.1.0`).

For a patch release, it's reasonable to run only §1–3 on every platform plus
the service sections for the platforms the change touches.

## Platforms

| ID | Platform | Target | Required |
| --- | --- | --- | --- |
| **A** | macOS / Apple Silicon | `aarch64-apple-darwin` | Yes |
| **B** | Linux / x86_64 (systemd ≥ 250) | `x86_64-unknown-linux-gnu` | Yes |
| **B2** | Linux / aarch64 (e.g. Raspberry Pi) | `aarch64-unknown-linux-gnu` | Smoke test (§1, §3.1–3.2, §5.2–5.4) |
| **C** | Windows / x86_64 | `x86_64-pc-windows-msvc` | Yes |
| **D** | Windows / ARM64 | `aarch64-pc-windows-msvc` | Yes |

## 0. Setup

### Config file

Create a config at the platform default path before running the service tests:

| Platform | Path |
| -------- | ---- |
| macOS (LaunchAgent) | `~/Library/Application Support/ddns-agent/config` |
| macOS (LaunchDaemon) | `/etc/ddns-agent/config` |
| Linux | `/etc/ddns-agent/config` (`root:root`, `0600`) |
| Windows | `%PROGRAMDATA%\ddns-agent\config` |

Minimum valid config:

```sh
DDNS_USERNAME=you@example.com
DDNS_PASSWORD=yourpassword
DDNS_NETWORK=YourNetworkLabel
UPDATE_INTERVAL=300
```

`DDNS_NETWORK` is the label from the Umbrella dashboard under
**Settings → Networks**. It is not a domain name.

Umbrella flags frequent updates as `abuse`. Keep `UPDATE_INTERVAL` at 60 or
higher, and don't run several platforms at a 60s interval against the same
network at the same time.

### Release artifacts

| # | Steps | Expected | Platforms |
| --- | --- | --- | --- |
| 0.1 | Download the archive from the GitHub pre-release | Archive contains the binary and `config.example` | All |
| 0.2 | Download through a browser (so the file is quarantined), extract, then run `./ddns-agent -V` | Runs with no Gatekeeper prompt | A |
| 0.3 | `codesign -dv --verbose=2 ./ddns-agent` | `Authority=Developer ID Application: …`; `flags=0x10000(runtime)`; a timestamp is present | A |

## 1. Version and help

| # | Steps | Expected | Platforms |
| --- | --- | --- | --- |
| 1.1 | `ddns-agent -V` | Prints version, `commit: <hash>`, and build timestamp. Version matches the tag, including any `-rc.N` suffix; no `-dev` suffix | All |
| 1.2 | `ddns-agent --version` | Same as 1.1 | All |
| 1.3 | `ddns-agent --help` | Lists `-V, --version` and the `run`, `install`, `uninstall` subcommands | All |

## 2. Config validation

Each case should exit non-zero with a clear error on stderr.

| # | Setup | Steps | Expected | Platforms |
| --- | --- | --- | --- | --- |
| 2.1 | No config file | `ddns-agent run` | Error names the expected config path and mentions `config.example` | All |
| 2.2 | `DDNS_USERNAME` missing | `ddns-agent run` | `missing required config key: DDNS_USERNAME` | All |
| 2.3 | `DDNS_PASSWORD` missing | `ddns-agent run` | `missing required config key: DDNS_PASSWORD` | All |
| 2.4 | `DDNS_NETWORK` missing | `ddns-agent run` | `missing required config key: DDNS_NETWORK` | All |
| 2.5 | `UPDATE_INTERVAL=30` | `ddns-agent run` | Error: interval must be ≥ 60 | All |
| 2.6 | `UPDATE_INTERVAL=abc` | `ddns-agent run` | Error: interval must be a number | All |

## 3. Foreground run

| # | Setup | Steps | Expected | Platforms |
| --- | --- | --- | --- | --- |
| 3.1 | Valid config | `ddns-agent run` | Starts loop; logs a `checking` line to stdout | All |
| 3.2 | Valid config, correct credentials | Let it run one cycle | Logs `ok: good …` | All |
| 3.3 | Wrong password | `ddns-agent run` | Logs an authentication error (`badauth`); loop keeps running | All |
| 3.4 | Unknown network label | `ddns-agent run` | Logs `network '…' not found` (`nohost`); loop keeps running | All |
| 3.5 | `UPDATE_INTERVAL=60` | Let it run 2 cycles | Cycles are ~60s apart | All |
| 3.6 | Valid config | Ctrl-C while sleeping | Logs `shutting down`; exits within ~1s | A B |
| 3.7 | Valid config | `kill -TERM <pid>` while sleeping | Logs `shutting down`; exits within ~1s | A B |
| 3.8 | Running with bad credentials | Fix credentials in the config; wait one cycle | New credentials picked up without restart | All |
| 3.9 | `RUST_LOG=debug` set | `ddns-agent run` | Debug-level entries visible | All |
| 3.10 | No network connectivity | `ddns-agent run`, then restore the network | Logs `request failed … will retry`; recovers on the next cycle | Any one |

## 4. Service — macOS (A)

### Agent mode (no sudo)

| # | Steps | Expected |
| --- | --- | --- |
| 4.1 | `ddns-agent install` | Binary copied to `~/.local/bin/ddns-agent`; plist at `~/Library/LaunchAgents/io.github.riversoforion.ddns-agent.plist`; service started; status/log hints and a `~/.local/bin` PATH note printed |
| 4.2 | `ls -l` the plist | `-rw-r--r--` (0644) |
| 4.3 | `launchctl print gui/$(id -u)/io.github.riversoforion.ddns-agent` | `state = running` with a PID |
| 4.4 | `tail -f ~/Library/Logs/ddns-agent/updater.log` | Update output visible; `updater.error.log` absent or empty |
| 4.5 | `ddns-agent install` again | Old instance booted out and reloaded; no error |
| 4.6 | `ddns-agent uninstall` | Service stopped and plist removed; prompts to remove the binary and config dir |
| 4.7 | Reinstall, then `ddns-agent uninstall --yes` | Binary and config dir removed without prompting |
| 4.8 | `ddns-agent uninstall` when not installed | Prints `Service not loaded`; exits 0 |
| 4.9 | Install, log out, and log back in | Service is running again after login |

### Daemon mode (sudo)

| # | Steps | Expected |
| --- | --- | --- |
| 4.10 | `ddns-agent install --mode daemon` (no sudo) | Error: daemon mode requires root |
| 4.11 | `sudo ddns-agent install --mode daemon` | Binary at `/usr/local/bin/ddns-agent`; plist at `/Library/LaunchDaemons/io.github.riversoforion.ddns-agent.plist`; service started |
| 4.12 | Check config path | Reads from `/etc/ddns-agent/config`, not the user path |
| 4.13 | Check logs | Written under `/var/log/ddns-agent/` |
| 4.14 | Reboot without logging in (or check before login) | Service running |
| 4.15 | `ddns-agent uninstall --mode daemon` (no sudo) | Error: daemon mode requires root |
| 4.16 | `sudo ddns-agent uninstall --mode daemon` | Service stopped; plist removed |

## 5. Service — Linux (B)

| # | Steps | Expected |
| --- | --- | --- |
| 5.1 | `ddns-agent install` (no sudo) | Error: requires root |
| 5.2 | `sudo ddns-agent install` | Binary at `/usr/local/bin/ddns-agent`; unit at `/etc/systemd/system/ddns-agent.service`; enabled and started; hints printed |
| 5.3 | `systemctl status ddns-agent` | `active (running)` |
| 5.4 | `journalctl -u ddns-agent -f` | Update output with a `good` response |
| 5.5 | `sudo ddns-agent install` again | Service stopped, binary replaced, restarted; no `Text file busy` error |
| 5.6 | `sudo ddns-agent uninstall` | Service stopped, disabled, unit removed; prompts to remove binary and config dir |
| 5.7 | Reinstall, then `sudo ddns-agent uninstall --yes` | Binary and config dir removed without prompting |
| 5.8 | Uninstall when not installed | Prints `Unit file not found`; exits 0 |
| 5.9 | `systemctl cat ddns-agent`; `ps -o user= -p $(systemctl show -p MainPID --value ddns-agent)` | Unit has `DynamicUser=yes`; process does not run as root |
| 5.10 | Config is `root:root` 0600; `sudo ddns-agent install` | Unit has `LoadCredential=config:/etc/ddns-agent/config`; journal shows `good` and no `Permission denied` |
| 5.11 | Remove `/etc/ddns-agent/config`; `sudo ddns-agent install` | Error naming the missing path; nothing started |
| 5.12 | Remove `DDNS_USERNAME` from the config; `sudo systemctl restart ddns-agent` | Unit never reaches `active (running)` and stays in `activating (auto-restart)`; journal names the missing key; restoring the config recovers it automatically |
| 5.13 | Reboot | Service starts after `network-online.target` and logs `good` |

## 6. Service — Windows (C, D)

Run from PowerShell. "Elevated" means **Run as Administrator**.

| # | Steps | Expected |
| --- | --- | --- |
| 6.1 | `ddns-agent install` (not elevated) | Error telling you to use an elevated PowerShell; nothing registered |
| 6.2 | `ddns-agent install` (elevated) | Binary at `%PROGRAMFILES%\ddns-agent\ddns-agent.exe`; service registered; start hint printed |
| 6.3 | `Get-Service ddns-agent \| Select Status, StartType` | `Stopped`, `Automatic` (install doesn't start the service) |
| 6.4 | `Start-Service ddns-agent` | Status `Running` |
| 6.5 | `Get-Content "$env:PROGRAMDATA\ddns-agent\logs\updater.log*" -Tail 20` | Log file exists and contains `good` |
| 6.6 | `Stop-Service ddns-agent` | Stops within a few seconds; log shows `shutting down` |
| 6.7 | Reboot | Service starts automatically |
| 6.8 | `ddns-agent install` again (elevated, service running) | Old registration stopped and removed, binary replaced, service re-registered; no file-in-use error |
| 6.9 | `ddns-agent uninstall` (elevated) | Service removed; prompts to remove the binary dir and config dir |
| 6.10 | Reinstall, then `ddns-agent uninstall --yes` | Binary dir and config dir removed without prompting |
| 6.11 | Uninstall when not installed | Prints `not found — nothing to uninstall`; exits 0 |
| 6.12 | Remove `DDNS_USERNAME`; `Start-Service ddns-agent` | Service stops on its own; the newest `updater.log.*` ends with `service stopped: missing required config key: DDNS_USERNAME`; Event Viewer (Windows Logs → System) shows service-specific error 1 |

## 7. Live config reload (service mode)

| # | Setup | Steps | Expected | Platforms |
| --- | --- | --- | --- | --- |
| 7.1 | Service running | Change to a bad password; wait one cycle | Logs `badauth`; service stays running | All |
| 7.2 | Service running with a bad password | Restore the correct password; wait one cycle | Logs `good`; no restart needed | All |
| 7.3 | Service running | Change `UPDATE_INTERVAL` to `60`; wait | The sleep after the next cycle is ~60s | All |

**Linux (B):** systemd copies the config into the service's credentials
directory when the service starts. Run `sudo systemctl restart ddns-agent` after
each edit in 7.1–7.3, before you wait. Without the restart the service keeps
the old values. This is expected.

## 8. Platform edge cases

| # | Platform | Test | Expected |
| --- | --- | --- | --- |
| 8.1 | A | `sudo ddns-agent run` | Uses `/etc/ddns-agent/config` (daemon path), not the user path |
| 8.2 | A | Install, then move or delete the installed binary | Service fails to launch; running `install` again fixes it |
| 8.3 | B | `ddns-agent run` as non-root, with a root-only config | Clear error (permission denied or not found), not a panic |
| 8.4 | C D | `ddns-agent run` in a normal terminal | Runs in the foreground and logs to the console |
| 8.5 | C D | Leave the service running across 2+ days | A new dated `updater.log.YYYY-MM-DD` file is created each day |

## Sign-off

Record the results in the release PR or the release notes. For example:

```text
v1.1.0-rc.1  A ✅  B ✅  B2 ✅  C ✅  D ✅   (8.5 skipped)
```
