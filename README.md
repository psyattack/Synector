<p align="center">
  <img src="assets/logo.svg" alt="Synector Logo" width="120" height="120">
</p>

<h1 align="center">Synector</h1>

<p align="center">Lightweight, native Windows automation suite and process supervisor built in 100% pure Rust.</p>

<p align="center">
  <a href="https://github.com/psyattack/Synector/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/psyattack/Synector"></a>
  <a href="https://github.com/psyattack/Synector/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/psyattack/Synector/total"></a>
  <a href="https://github.com/psyattack/Synector/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/psyattack/Synector/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Licence: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <a href="https://github.com/psyattack/Synector/releases/latest"><img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6"></a>
</p>

<p align="center">
  <strong>English</strong>
  ·
  <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <a href="https://psyattack.github.io/Synector/">Website</a>
  ·
  <a href="https://github.com/psyattack/Synector/releases/latest">Download</a>
  ·
  <a href="https://github.com/psyattack/Synector/issues/new">Issues</a>
</p>

> [!WARNING]
> Synector interacts directly with Windows system processes and administrative APIs. The developers are not liable for any errors, including those caused by the user, as also stated in the license.

https://github.com/user-attachments/assets/841aed68-96a6-44d4-8f72-aa428c25e190

## Contents

- [Overview](#overview)
- [Features](#features)
- [Installation](#installation)
- [Development](#development)
- [Configuration](#configuration)
- [Rule authoring from the CLI](#rule-authoring-from-the-cli)
- [Documentation](#documentation)
- [License](#license)
- [Support & Contributing](#support--contributing)

## Overview

Synector ships as a single Windows executable with two tiers. A silent tray **daemon** owns the rule
engine, triggers, runtime counters and system monitoring around the clock. A hardware-accelerated
**GUI** (eframe/egui) is a controlling client: it edits draft rules, displays daemon state and closes
without stopping automation.

Synector talks to Windows directly: Win32 APIs, Win32 named pipes and an embedded Lua runtime, with
no browser engine, bundled web runtime or telemetry. Detection is event-driven wherever Windows
exposes an event source — process lifecycle, macro recording, webhooks, power and device broadcasts
— and uses small, adaptive polling loops for everything Windows only reports on request.

## Features

* **Dual-tier, pure Rust** — the tray daemon owns rules, triggers and monitoring; close the GUI and automation keeps running with near-zero CPU.
* **Hybrid event detection** — kernel-level process tracing when elevated, adaptive snapshot polling otherwise. Global hotkeys, window focus, file watcher, HTTP webhook, sleep/resume, display on/off, device connect/disconnect, session lock/unlock, AC/battery power, user idle/active and network state.
* **Several triggers per rule** — a rule carries any number of trigger entries (hotkey, process, schedule, webhook, window, file, system event or resource threshold); any of them starts the same pipeline, with one cooldown, quota and enable switch, and a rule with none runs only on demand.
* **Visual rule pipelines** — drag-and-drop actions with undo/redo, wait steps with timeout policies, mid-pipeline checks, If/Else branching, rule-to-rule calls and stops, toggles, per-rule cooldowns and lifetime or periodic execution quotas.
* **Process and overlay lifetimes** — keep a helper tool, HUD or recorder until the triggering app exits, close it with the rule run, or leave it detached; the daemon owns the exact PID and overlay show, so cleanup never hits an unrelated process.
* **Overlay Studio (HUD)** — WYSIWYG GPU-accelerated overlays: crosshairs, telemetry badges, graphs, timers, media widgets, interactive controls, multi-monitor placement and anti-capture protection.
* **Macro Studio** — keyboard and mouse recording, scan-code playback that games accept, humanized motion, camera turns, Run/Stop/Toggle operations and reusable presets.
* **Bulk rule management** — a **Manage** dialog with a global pause for trigger-driven runs and checkbox selection for deleting rules, macro presets and overlays in one confirmed action.
* **Scripting and CLI automation** — embedded Lua with the `syn` API, PowerShell and Batch actions; JSON rule authoring via `--rules-apply`/`--rules-sync` with schema, template and reference discovery ([CLI reference](docs/RULE_AUTHORING.md)); `SYN1:` share codes, a **Share** dialog that exports hand-picked rules or library entries to a file or the clipboard (code, package JSON or raw rules JSON) and imports any of them, desktop shortcuts and `--run-rule`. A rule's custom icon is stored inside the rule, so it survives an exported file and a copied config directory; a share export can include it on request.
* **System and device control** — working-set trimming, CPU priority and affinity, firewall toggles, window actions, master/per-app volume, channel balance, audio format and default playback/recording device switching.
* **Observability** — an analytics dialog with rule-counter, session, load and success-rate KPIs, a live CPU/RAM chart with the daemon's own usage, executions by source, 24-hour activity, top rules, rules that need attention and the in-app log stream, plus daily rotating log files.
* **Global search** — one header field searches rules, settings, the activity log, overlay and macro presets and the rule-builder catalogs; results are grouped and open the matching surface with the query already in place.

## Installation

Requires Windows 10 / 11 (x64).

- **Setup** — `Synector-Setup-<version>-Windows-x64.exe` from [**GitHub Releases**](https://github.com/psyattack/Synector/releases/latest).
  It installs `Synector.exe` together with the console CLI `Synector-cli.exe`.
- **Portable** — `Synector-v<version>-Windows-x64.zip`: extract anywhere and run `Synector.exe`. The
  archive also contains `Synector-cli.exe`, the rule-authoring CLI; extract it too when you plan to
  script rules. The application runs without it, and the two executables are always updated as one
  build.

Every release also publishes `SHA256SUMS.txt`; compare it with `Get-FileHash -Algorithm SHA256` when
you verify a download manually. SmartScreen prompts, elevation and update questions are covered in
[docs/FAQ.md](docs/FAQ.md#installation-and-updates).

> [!IMPORTANT]
> **Administrator privileges**: Synector launches elevated by default (override with `--no-elevate`).
> Elevation is required to see and control elevated processes, simulate input into elevated
> applications and register the silent logon autostart task.

> [!NOTE]
> The daemon registers a Task Scheduler autostart entry on first launch (configurable in Settings).

## Development

Requires a recent stable Rust toolchain on Windows; the `eframe`/`egui` 0.37 dependencies currently
need Rust **1.95 or newer**. The project does not pin an MSRV.

Contribution workflow, code style and documentation rules live in [CONTRIBUTING.md](CONTRIBUTING.md).

```powershell
# Clone the repository
git clone https://github.com/psyattack/Synector.git
cd Synector

# Compile and run all unit tests
cargo check --workspace --all-targets
cargo test --workspace

# Lint gate used by CI (warnings are errors)
cargo clippy --workspace --all-targets -- -D warnings

# Run in development mode (spawns the daemon and opens the GUI)
cargo run

# Run only the background daemon (tray mode)
cargo run -- --daemon

# Open the GUI (starts the daemon if it is not running)
cargo run -- --gui

# Print daemon status over the named pipe
cargo run -- --status

# Run the rule-authoring CLI in development
cargo run -p synector-cli -- --rules-list

# Build the optimized release binaries (application and CLI)
cargo build --release --workspace
```

CI (`.github/workflows/ci.yml`) runs `cargo check`, `cargo test` and
`cargo clippy --workspace --all-targets -- -D warnings` on `windows-latest`.

### Stack

- **UI:** egui / eframe, egui_extras, egui-pop-phosphor (egui 0.37 fork of egui-phosphor)
- **Runtime:** Tokio
- **Engine:** mlua (vendored Lua 5.4.9), windows-rs
- **Data:** Serde / Serde JSON, schemars
- **Networking:** reqwest + rustls
- **Compression and hashing:** brotli, flate2, zip, sha2

### Project structure

```
Synector/
├── src/        # application entry: runtime dispatch (main.rs), src/app/
├── crates/     # workspace libraries: core, platform, daemon, ui, cli (the console CLI)
├── assets/     # Logo, screenshots and bundled fonts
├── docs/       # Documentation set, indexed in docs/README.md
├── installer/  # Inno Setup script (built in CI)
└── .github/    # CI, release workflow, issue and PR templates
```

Module ownership lives in [CONTRIBUTING.md](CONTRIBUTING.md) ("Where changes belong") and subsystem
behavior in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Configuration

All user files live in **`%LOCALAPPDATA%\Synector\`**. Set `SYNECTOR_CONFIG_DIR` to relocate the whole
directory for portable or isolated runs.

| File / folder | Contents |
|---|---|
| `settings.json` | Window geometry, tray visibility, daemon masking, disk logging, language, palette, accent, Windows colour-scheme sync and update preferences |
| `rules.json` | Rule definitions (runtime counters are written zeroed) |
| `library.json` | Overlay and macro presets |
| `runtime.json` | Per-rule execution counters, last-run timestamps and custom quota-window anchors |
| `logs\` | Daily diagnostic logs, one file per day, 7-day retention and an 8 MiB cap per file |
| `bin\` | Masked daemon copy (`WindowsServiceHost.exe`) while process masking is enabled; created on demand and absent otherwise |

Writes are atomic and versioned, and while the daemon is reachable it is the only writer — back up or
edit these files with Synector stopped. The write path, versioning, the quarantine of a section that
fails to parse and the read caches are documented in
[docs/ARCHITECTURE.md#configuration-storage](docs/ARCHITECTURE.md#configuration-storage).

## Rule authoring from the CLI

Rules are plain JSON and can be validated, applied, replaced, exported, shared and reset without
opening the GUI:

```powershell
Synector-cli.exe --rules-schema > schema.json
Synector-cli.exe --rules-template schedule:play_sound > rule.json
Synector-cli.exe --rules-validate rule.json
Synector-cli.exe --rules-apply rule.json
Synector-cli.exe --rules-sync rule.json --dry-run --json
Synector-cli.exe --rules-share my_rule
Synector-cli.exe --share-export rules.syn.json
Synector-cli.exe --library-export library.syn.json --presets hud,macro
Synector-cli.exe --rules-import-share rules.syn.json --enable-imported
```

`Synector-cli.exe` is the release's console-subsystem executable: a regular console program, so
PowerShell waits for it and captures its output and `$LASTEXITCODE` without `cmd /c`. It contains
the rule-authoring implementation; `Synector.exe` is the GUI/daemon application and does not accept
these commands.

The CLI is shipped in the same release as the application and is updated with it. It works while the
application or daemon is not running (it edits `rules.json` directly); a running daemon receives the
change over IPC instead, and rules execute only while Synector runs.

See [docs/RULE_AUTHORING.md](docs/RULE_AUTHORING.md) for the full command reference, quota semantics,
JSON report shapes, share codes and exchange-file formats, and [docs/EXAMPLES.md](docs/EXAMPLES.md) for
complete recipes you can validate and apply.

## Documentation

The full map — which document owns what and who it is for — lives in [docs/README.md](docs/README.md).
Entry points: [FAQ](docs/FAQ.md) for troubleshooting, [RULE_AUTHORING](docs/RULE_AUTHORING.md) for the
CLI and the JSON format, [SCRIPTING](docs/SCRIPTING.md) for Lua, [EXAMPLES](docs/EXAMPLES.md) for
ready-to-apply recipes, [ARCHITECTURE](docs/ARCHITECTURE.md) for internals,
[CONTRIBUTING](CONTRIBUTING.md) for the build and review process, and
[RELEASING](docs/RELEASING.md) for how versions are cut.

## License

This project is licensed under the [MIT License](LICENSE). Third-party components:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Support & Contributing

- **Bugs and feature requests:** open an issue on
  [**GitHub Issues**](https://github.com/psyattack/Synector/issues/new/choose). Include the Synector
  version, `winver`, whether the app was elevated, reproduction steps and relevant log lines with
  secrets removed.
- **Questions and troubleshooting:** see [docs/FAQ.md](docs/FAQ.md).
- **Contributing:** the build, style and review process is in [CONTRIBUTING.md](CONTRIBUTING.md);
  community standards are in [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- **Security:** report privately as described in [SECURITY.md](SECURITY.md). Do not open a public
  issue for a vulnerability.
