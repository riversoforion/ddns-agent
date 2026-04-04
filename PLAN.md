# Plan: Rewrite opendns-updater as a Native Rust Binary

## Context

The current project wraps a shell script inside an Apple-native container (macOS 26+ only) to isolate DNS — the fear being that a host using OpenDNS for filtering couldn't resolve `updates.opendns.com`. A native Rust binary eliminates the container entirely by using its own DNS stack (hardcoded to 1.1.1.1 / 8.8.8.8), drops the macOS 26+ requirement, and extends support to Windows and Linux natively. The functional core is trivial (~150 lines of shell to translate). The complexity budget is the service registration layer on each platform.

**Feasibility: High. Effort: Low (1–2 days of implementation, 1 day CI).**

---

## Architecture: Single Binary, Conditional Compilation

One binary with `#[cfg(target_os)]` blocks for platform-specific code. The update loop, config parser, and HTTP client are fully platform-agnostic.

### CLI surface
```
opendns-updater run           # Foreground loop (also the service entry)
opendns-updater install       # Register as service
opendns-updater uninstall     # Remove service registration
```

On Windows, a hidden `--service` flag is passed by SCM — not user-visible.

---

## Key Crates

| Concern | Crate | Notes |
|---|---|---|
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
|---|---|---|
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

```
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
