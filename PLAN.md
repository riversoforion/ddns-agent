# Plan: Rewrite opendns-updater as a Native Rust Binary

## Context

The current project wraps a shell script inside an Apple-native container (macOS 26+ only) to isolate DNS — the fear being that a host using OpenDNS for filtering couldn't resolve `updates.opendns.com`. A native Rust binary eliminates the container entirely by using its own DNS stack (hardcoded to 1.1.1.1 / 8.8.8.8), drops the macOS 26+ requirement, and extends support to Windows and Linux natively. The functional core is trivial (~150 lines of shell to translate). The complexity budget is the service registration layer on each platform.

**Feasibility: High. Effort: Low (1–2 days of implementation, 1 day CI).**

---

## Architecture: Single Binary, Conditional Compilation

One binary with `#[cfg(target_os)]` blocks for platform-specific code. The update loop, config parser, and HTTP client are fully platform-agnostic.

### CLI surface

```shell
opendns-updater run           # Foreground loop (also the service entry)
opendns-updater install       # Register as service
opendns-updater uninstall     # Remove service registration
```

On Windows, a hidden `--service` flag is passed by SCM — not user-visible.

---

## Key Crates

| Concern | Crate | Notes |
| --- | --- | --- |
| HTTP client | `reqwest` 0.12 (blocking + rustls-tls features) | Blocking avoids tokio; uses system DNS resolver |
| Windows Service | `windows-service` 0.7 | `define_windows_service!` macro replaces normal main() on Windows |
| systemd notify | `sd-notify` 0.4 | Call `notify(false, &[NotifyState::Ready])` after config validation |
| Config parsing | `dotenvy` 0.15 | Parses KEY=value env-file; strips comments |
| Logging | `tracing` + `tracing-subscriber` (+ `tracing-appender` on Windows) | Timestamps on all log lines; file output on Windows |
| CLI | `clap` 4 | Derive API |
| Signal handling | `signal-hook` 0.3 | `flag::register(SIGTERM, stop_flag)` on Unix |

**No async runtime.** The binary is a blocking loop with `sleep`. Tokio adds binary size and complicates the Windows entrypoint for no benefit.

---

## Platform Details

### macOS — LaunchAgent / LaunchDaemon

| | LaunchAgent | LaunchDaemon |
| --- | --- | --- |
| Runs as | Logged-in user | root |
| Plist location | `~/Library/LaunchAgents/` | `/Library/LaunchDaemons/` |
| Config path | `~/Library/Application Support/opendns-updater/config` | `/etc/opendns-updater/config` |
| Logs | `~/Library/Logs/opendns-updater/` | `/var/log/opendns-updater/` |

- Plist `Program` key points directly at the binary — no `launch.sh` wrapper
- `install` subcommand writes plist + calls `launchctl bootstrap gui/$(id -u) <plist>`
- `--mode agent|daemon` flag on `install` selects which mode

### Windows — Windows Service

- `install` calls `ServiceManager::create_service` (no `sc.exe` required)
- Binary registers itself with `--service` flag in the SCM path field
- Config: `%PROGRAMDATA%\opendns-updater\config`
- Logs: `%PROGRAMDATA%\opendns-updater\logs\` (tracing-appender, daily rotation)
- SCM stop event → sets `AtomicBool` stop flag

### Linux — systemd

```ini
[Unit]
Description=OpenDNS / Umbrella Dynamic Network Updater
After=network-online.target
Wants=network-online.target

[Service]
Type=notify
ExecStart=/usr/local/bin/opendns-updater run
Restart=on-failure
RestartSec=10
DynamicUser=yes

[Install]
WantedBy=multi-user.target
```

- `install` writes unit to `/etc/systemd/system/`, runs `systemctl daemon-reload && systemctl enable`
- Config: `/etc/opendns-updater/config`
- After config validation: `sd_notify::notify(false, &[NotifyState::Ready])`

### Linux — sysvinit (low-priority)

Not embedded in binary. Document `start-stop-daemon --background` invocation in README. The binary already runs correctly as a foreground process.

---

## Signal-Aware Sleep

Replace `std::thread::sleep(300s)` with a loop of 1-second sleeps checking an `Arc<AtomicBool>`:

```rust
for _ in 0..interval_secs {
    if stop_flag.load(Ordering::Relaxed) { return Ok(()); }
    std::thread::sleep(Duration::from_secs(1));
}
```

This gives sub-second shutdown response without threading.

---

## File Layout

```plain
opendns-updater/
├── Cargo.toml
├── src/
│   ├── main.rs          # CLI dispatch; Windows service entrypoint
│   ├── config.rs        # Config loading + platform path resolution
│   ├── updater.rs       # HTTP loop, response parser, signal-aware sleep
│   ├── service/
│   │   ├── mod.rs       # Platform dispatch for install/uninstall
│   │   ├── macos.rs     # Plist generation, launchctl
│   │   ├── linux.rs     # Unit file, sd_notify
│   │   └── windows.rs   # SCM create/delete, service_main
│   └── logging.rs       # Logging setup (stdout/stderr on Unix, file on Windows)
└── assets/
    ├── com.opendns.updater.plist.template
    ├── opendns-updater.service.template
    └── config.example   # Reuse existing
```

Existing shell scripts (`install.sh`, `stop.sh`, `uninstall.sh`, `launch.sh`, `Containerfile`) are retired. The `src/config.example` and plist template carry forward as assets.

---

## GitHub Actions Matrix

Targets: `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`

- macOS targets: build natively on `macos-latest`
- Windows: build natively on `windows-latest`
- aarch64 Linux: install `gcc-aarch64-linux-gnu` cross-linker on `ubuntu-latest`
- All use `rustls-tls` — static TLS, no OpenSSL runtime dep on Linux

---

## Critical Source Files

- [src/updater.sh](src/updater.sh) — complete business logic to translate (loop, response parsing, error handling)
- [src/com.opendns.updater.plist](src/com.opendns.updater.plist) — launchd plist template the install subcommand must generate
- [src/config.example](src/config.example) — canonical config format (all four keys)
- [install.sh](install.sh) — enumerate every directory, file, and permission to replicate on macOS

---

## Git Workflow

- Branch: `feat/rust-rewrite`
- Commit in logical chunks as each area is completed
- Open a PR to `main` when the implementation is complete

### Commit sequence

1. `chore: scaffold Cargo.toml and empty module files`
2. `feat: add config loading and platform path resolution`
3. `feat: implement update loop and response parser`
4. `feat: add macOS LaunchAgent/Daemon install and uninstall`
5. `feat: add Linux systemd install and uninstall`
6. `feat: add Windows Service install and uninstall`
7. `feat: add GitHub Actions release matrix`
8. `chore: retire shell scripts and container files`

---

## Verification

1. `cargo build --release` on macOS — binary runs `opendns-updater run` with a real config
2. `opendns-updater install --mode agent` — plist written, `launchctl print` shows service loaded
3. On Windows VM: `opendns-updater install` → service appears in `services.msc`, starts/stops cleanly
4. On Linux: unit file installed, `systemctl status opendns-updater` shows `active (running)`
5. GitHub Actions matrix build completes without errors on all 5 targets
6. PR opened against `main` on GitHub

---

## Phase 2: Alpha Testing

Download the release binary for each platform and work through these test cases before merging to `main`.

### Platforms

- **(A)** macOS / aarch64
- **(B)** Linux / amd64
- **(C)** Windows / amd64
- **(D)** Windows / aarch64

### 0. Setup — Config File

Create a config file at the platform default path before running any service tests:

| Platform | Path |
| -------- | ---- |
| macOS (LaunchAgent) | `~/Library/Application Support/opendns-updater/config` |
| macOS (LaunchDaemon) | `/etc/opendns-updater/config` |
| Linux | `/etc/opendns-updater/config` |
| Windows | `%PROGRAMDATA%\opendns-updater\config` |

Minimum valid config:

```environment
OPENDNS_USERNAME=you@example.com
OPENDNS_PASSWORD=yourpassword
OPENDNS_NETWORK=YourNetworkLabel
UPDATE_INTERVAL=300
```

`OPENDNS_NETWORK` is the label from the Umbrella dashboard under **Settings → Networks** — not a domain name.

### 1. Version Flag

| # | Steps | Expected | Platforms |
| --- | ------- | ---------- | ----------- |
| 1.1 | `opendns-updater -V` | Prints version, commit, build timestamp; no `-dev` suffix on release builds | A B C D |
| 1.2 | `opendns-updater --version` | Same as 1.1 | A B C D |
| 1.3 | `opendns-updater --help` | Lists `-V, --version`; lists `run`, `install`, `uninstall` subcommands | A B C D |

### 2. Config Validation

| # | Setup | Steps | Expected | Platforms |
| --- | ------- | ------- | ---------- | ----------- |
| 2.1 | No config file | `opendns-updater run` | Error to stderr; shows expected config path | A B C D |
| 2.2 | Config missing OPENDNS_USERNAME | `opendns-updater run` | Error: missing required field | A B C D |
| 2.3 | Config missing OPENDNS_PASSWORD | `opendns-updater run` | Error: missing required field | A B C D |
| 2.4 | Config missing OPENDNS_NETWORK | `opendns-updater run` | Error: missing required field | A B C D |
| 2.5 | `UPDATE_INTERVAL=30` | `opendns-updater run` | Error: interval below 60s minimum | A B C D |
| 2.6 | `UPDATE_INTERVAL=abc` | `opendns-updater run` | Error: invalid interval | A B C D |

### 3. Foreground Run

| # | Setup | Steps | Expected | Platforms |
| --- | ------- | ------- | ---------- | ----------- |
| 3.1 | Valid config | `opendns-updater run` | Starts loop; logs first update attempt to stderr | A B C D |
| 3.2 | Valid config, correct credentials | Let run one cycle | Logs `good` response | A B C D |
| 3.3 | Wrong password | `opendns-updater run` | Logs `badauth` warning; continues loop | A B C D |
| 3.4 | Invalid network label | `opendns-updater run` | Logs `nohost` warning; continues loop | A B C D |
| 3.5 | `UPDATE_INTERVAL=60` | Let run 2 cycles | Each cycle ~60s apart | A B C D |
| 3.6 | Valid config | Ctrl-C / SIGINT while sleeping | Exits cleanly within ~1s | A B |
| 3.7 | Valid config | `kill -TERM <pid>` | Exits cleanly within ~1s | A B |
| 3.8 | Running with bad credentials | Fix credentials; wait one cycle | New credentials picked up without restart | A B C D |
| 3.9 | `RUST_LOG=debug` set | `opendns-updater run` | Debug-level entries visible | A B |

### 4. Service Installation — macOS (A only)

**Agent mode (no sudo)**

| # | Steps | Expected |
| --- | ------- | ---------- |
| 4.1 | `opendns-updater install` | Plist at `~/Library/LaunchAgents/com.opendns.updater.plist`; service started; hints printed |
| 4.2 | Check plist permissions | `ls -l` → `rw-r--r--` (0644) |
| 4.3 | Verify running | `launchctl list \| grep opendns` → entry with PID |
| 4.4 | Check logs | `tail -f ~/Library/Logs/opendns-updater/updater.log` → update output visible |
| 4.5 | Re-install | `opendns-updater install` again → old service unloaded and reloaded; no error |
| 4.6 | Uninstall | `opendns-updater uninstall` → service stopped, plist removed |
| 4.7 | Uninstall when not installed | Completes without error |

**Daemon mode (requires sudo)**

| # | Steps | Expected |
| --- | ------- | ---------- |
| 4.8 | `opendns-updater install --mode daemon` (no sudo) | Error: must run as root |
| 4.9 | `sudo opendns-updater install --mode daemon` | Plist at `/Library/LaunchDaemons/com.opendns.updater.plist`; service started |
| 4.10 | Check config path | Reads from `/etc/opendns-updater/config` |
| 4.11 | Check log path | Logs at `/var/log/opendns-updater/` |
| 4.12 | `sudo opendns-updater uninstall --mode daemon` | Service stopped, plist removed |
| 4.13 | `opendns-updater install --mode daemon` (no sudo) | Error: must run as root |

### 5. Service Installation — Linux (B only)

| # | Steps | Expected |
| --- | ------- | ---------- |
| 5.1 | `opendns-updater install` (no sudo) | Error: must run as root |
| 5.2 | `sudo opendns-updater install` | Unit at `/etc/systemd/system/opendns-updater.service`; enabled and started; hints printed |
| 5.3 | Verify running | `systemctl status opendns-updater` → active (running) |
| 5.4 | Check logs | `journalctl -u opendns-updater -f` → update output visible |
| 5.5 | Re-install | `sudo opendns-updater install` again → no error |
| 5.6 | Uninstall | `sudo opendns-updater uninstall` → stopped, disabled, unit removed |
| 5.7 | Uninstall when not installed | Completes without error |
| 5.8 | Confirm DynamicUser | `systemctl cat opendns-updater` → `DynamicUser=yes`; not running as root |

### 6. Service Installation — Windows (C and D)

Run PowerShell or CMD as Administrator.

| # | Steps | Expected |
| --- | ------- | ---------- |
| 6.1 | `opendns-updater install` (non-admin) | Error: insufficient privileges |
| 6.2 | `opendns-updater install` (admin) | Service registered; `Get-Service opendns-updater` → Running |
| 6.3 | Verify service config | `sc qc opendns-updater` → AUTO_START; path includes `--service`; LocalSystem |
| 6.4 | Check logs | `%PROGRAMDATA%\opendns-updater\logs\updater.log` exists and has update entries |
| 6.5 | Stop via SCM | `Stop-Service opendns-updater` → stops cleanly |
| 6.6 | Start via SCM | `Start-Service opendns-updater` → resumes loop |
| 6.7 | Survive reboot | Reboot → auto-starts; verify with `Get-Service` |
| 6.8 | Re-install | `opendns-updater install` again → note behavior |
| 6.9 | Uninstall (admin) | `opendns-updater uninstall` → service removed |
| 6.10 | Uninstall when not installed | Completes without error |

### 7. Live Config Reload (Service Mode)

| # | Setup | Steps | Expected | Platforms |
| --- | ------- | ------- | ---------- | ----------- |
| 7.1 | Service running | Edit config to bad credentials; wait one cycle | Logs `badauth`; service stays running | A B C D |
| 7.2 | Service running, bad credentials | Restore good credentials; wait one cycle | Logs `good`; no restart needed | A B C D |
| 7.3 | Service running | Change `UPDATE_INTERVAL` to `60`; wait | Next sleep is ~60s | A B C D |

### 8. Platform-Specific Edge Cases

| # | Platform | Test | Expected |
|---|----------|------|----------|
| 8.1 | A | `sudo opendns-updater run` | Uses `/etc/opendns-updater/config` (daemon path), not user path |
| 8.2 | A | Install, then move binary | Service uses original path from plist; re-install required |
| 8.3 | B | `opendns-updater run` as non-root | Uses `/etc/opendns-updater/config`; clear error if missing |
| 8.4 | C D | Run binary directly (no `--service` flag) | `opendns-updater run` works normally in foreground |
| 8.5 | C D | Log rotation | Run 2+ days; new `updater.log` created each day |

---

## Phase 3: Project Rename (`opendns-updater` → `ddns-agent`)

Complete after alpha testing passes. Ignore historical commits — this is a clean rename.

### Decision required first

**macOS plist bundle ID** — convention for GitHub-hosted projects is `io.github.<username>.<project>`.
Suggested: **`io.github.macdaddyaz.ddns-agent`**. Confirm before starting.

### Changes by file

| File | What changes |
| ------ | ------------- |
| `Cargo.toml` | `[package] name` and `[[bin]] name` → `ddns-agent` |
| `src/main.rs` | `#[command(name = ...)]` and `about` text |
| `src/config.rs` | Env var names (`OPENDNS_*` → `DDNS_*`); all path strings (`opendns-updater` → `ddns-agent`); test assertions |
| `src/updater.rs` | Error message strings referencing `OPENDNS_USERNAME` / `OPENDNS_PASSWORD` |
| `src/logging.rs` | Windows log path (`opendns-updater` → `ddns-agent`) |
| `src/service/macos.rs` | `LABEL` const; `include_str!` path; log path strings |
| `src/service/linux.rs` | `UNIT_NAME`; `include_str!` path; fallback string in `render_unit()` |
| `src/service/windows.rs` | `SERVICE_NAME`; `SERVICE_DISPLAY_NAME` |
| `assets/com.opendns.updater.plist.template` | Rename file; update bundle ID string inside |
| `assets/opendns-updater.service.template` | Rename file; update `Description=` line |
| `assets/config.example` | Header comment; path references; env var names (`OPENDNS_*` → `DDNS_*`) |
| `.github/workflows/release.yml` | All `binary:` values; `STAGING` prefix |
| `README.md` | Title; all binary invocations; config paths; env var names; log paths |

### After code changes

1. `cargo build && cargo test` — verify no breakage
2. `just clippy-all` — verify no warnings
3. Delete old pre-rewrite files: `src/Info.plist`, `src/com.opendns.updater.plist`, `src/config.example`, `src/updater.sh`, `src/launch.sh`, `src/Containerfile`, `install.sh`, `stop.sh`, `uninstall.sh`, `PLAN.md`
4. Rename GitHub repo: Settings → General → Repository name → `ddns-agent`
5. Rename local directory: `mv ~/Development/src/opendns-updater ~/Development/src/ddns-agent`

### Note

`DEFAULT_API_URL` value (`https://updates.opendns.com/nic/update`) is unchanged — that's the upstream endpoint, not a project name. Renaming `OPENDNS_*` env vars is a **breaking change** for existing config files; acceptable at this stage since the project is pre-release.
