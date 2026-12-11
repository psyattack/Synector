<p align="center">
  <img src="assets/logo.svg" alt="Synector Logo" width="120" height="120">
</p>

<h1 align="center">Synector</h1>

<p align="center">Open-source Windows supervisor and automation, built in pure Rust.</p>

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

<p align="center"><img src="docs/screenshots/rules-app.png" width="50%" alt="Synector rules list"><img src="docs/screenshots/analytics-app.png" width="50%" alt="Synector analytics"><br><img src="docs/screenshots/builder-app.png" width="50%" alt="Synector rule builder"><img src="docs/screenshots/settings-app.png" width="50%" alt="Synector settings"></p>

## Contents

- [Overview](#overview)
- [What it does](#what-it-does)
- [Installation](#installation)
- [First rule](#first-rule)
- [Development](#development)
- [Configuration](#configuration)
- [Rule authoring from the CLI](#rule-authoring-from-the-cli)
- [Documentation](#documentation)
- [License](#license)
- [Support and contributing](#support-and-contributing)

## Overview

Synector is an open-source supervisor for Windows. It watches for a trigger, checks the
conditions, runs an ordered chain of actions in the tray, and cleans up what it started. Close the
window and the rules keep running.

The application is one native executable with two tiers: a **tray daemon** that owns rules, triggers,
timers and system state, and a hardware-accelerated **GUI** (eframe/egui) that edits the draft and
shows what the daemon is doing. No browser engine, no web runtime, no telemetry.

Releases also include **`Synector-cli.exe`**, a separate console executable that validates, applies,
exports and shares the same JSON rules. It is optional: the GUI can build rules without touching JSON.

## What it does

A rule has four parts:

- **Watch** — what starts it: a hotkey, an application starting or exiting, a schedule, a file or
  folder change, a webhook, window focus, user idle, or CPU/RAM pressure.
- **Check** — optional conditions that must be true before the chain runs: the app is running, the
  window is focused, the PC is on AC power, the time is inside a window, the user is idle, a variable
  matches.
- **Act** — what it does: start, stop or tune a process; move a window; change audio or power; post a
  notification; send a webhook; run a PowerShell, Batch or Lua script; call another rule; wait; take
  an If/Else branch; show an **overlay HUD**; replay a **macro**.
- **Own** — what happens when it ends: keep a helper or overlay until the triggering app exits, close
  it with the run, or leave it detached; cooldowns, quotas and a global pause stop runaway chains.

Overlay HUDs and macro replay are actions in a chain, not separate products. They are optional
capabilities for the rules that need them.

A rule can have several triggers; any of them starts the same guarded chain. A rule with no trigger
runs only on demand: from **TEST RUN**, `--run-rule`, or another rule.

Other parts of the same window:

- **Rule Builder** — ordered actions, waits, conditions, branching and rule-to-rule control.
- **Analytics** — per-rule counters, success rate, activity, CPU/RAM load and the live log stream.
- **Share and Manage** — package rules and presets, import `SYN1:` codes, pause trigger-driven runs,
  enable, disable or delete selected entries.
- **Global search** — rules, settings, triggers, actions, presets and logs in one field.
- **About** — version and update status, the data and configuration folder, documentation, source,
  releases and the issue tracker in one dialog.

## Installation

Requires Windows 10 or 11, x64.

- **Setup** — `Synector-Setup-<version>-Windows-x64.exe` from [GitHub Releases](https://github.com/psyattack/Synector/releases/latest).
- **Portable** — `Synector-v<version>-Windows-x64.zip`; extract it and run `Synector.exe`.

Both forms include `Synector.exe` and the console CLI `Synector-cli.exe`. The portable copy can run
without the CLI, but updates replace both executables as one build.

Every release publishes `SHA256SUMS.txt`; compare it with `Get-FileHash -Algorithm SHA256` when you
want to verify a manual download. SmartScreen, elevation and update questions are covered in the
[FAQ](docs/FAQ.md#installation-and-updates).

> [!IMPORTANT]
> Synector launches elevated by default; pass `--no-elevate` to opt out. Elevation is needed to see
> and control elevated processes, send input to elevated applications and register the silent logon
> autostart task.

> [!NOTE]
> The daemon registers a Task Scheduler autostart entry on first launch; it can be turned off in
> Settings.

## First rule

1. Open **Synector.exe** and press **NEW RULE**.
2. Pick what starts it — for example, `game.exe` starting, a hotkey, or a daily schedule.
3. Add actions to the chain: wait, set high performance, mute an app, show an overlay.
4. Add conditions only if the rule should be gated; they are optional.
5. Save and close the window. The tray daemon keeps the rule running.

No JSON is required for this path. The same rule can be exported, edited as JSON or applied from the
CLI (see below).

## Development

Requires a recent stable Rust toolchain on Windows; the `eframe`/`egui` 0.38 dependencies need
Rust **1.95 or newer**. The project does not pin an MSRV.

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

- **UI:** egui / eframe, egui_extras, egui-phosphor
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
├── assets/     # Logo and bundled fonts; licenses are in THIRD_PARTY_NOTICES.md
├── docs/       # Documentation set, README screenshots, indexed in docs/README.md
├── site/       # Project site: build script, page template and hand-written pages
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
| `settings.json` | Window geometry, tray visibility, custom tray icon, daemon masking, disk logging, language, palette, accent, Windows colour-scheme sync and update preferences |
| `rules.json` | Rule definitions; runtime counters are written zeroed |
| `library.json` | Overlay and macro presets |
| `runtime.json` | Per-rule execution counters, last-run timestamps and custom quota-window anchors |
| `logs\` | Daily diagnostic logs, one file per day, 7-day retention and an 8 MiB cap per file |
| `bin\` | Masked daemon copy (`WindowsServiceHost.exe`) while process masking is enabled; created on demand and absent otherwise |

Writes are atomic and versioned. While the daemon is running it is the only writer, so back up or
edit these files with Synector stopped. The write path, quarantine behavior and read caches are in
[docs/ARCHITECTURE.md#configuration-storage](docs/ARCHITECTURE.md#configuration-storage).

Network use is limited to the local webhook server, outbound webhooks you define in rules, and the
GitHub update check. There is no telemetry.

## Rule authoring from the CLI

Rules are plain JSON and can be validated, applied, exported, shared and reset without opening the
GUI:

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

`Synector-cli.exe` is a regular console program, so PowerShell waits for it and captures its output
and `$LASTEXITCODE` without `cmd /c`. It contains the rule-authoring implementation; the GUI/daemon
application does not accept these commands. The CLI works without the GUI or daemon (it edits
`rules.json` directly) and uses a running daemon over IPC when one answers.

See [docs/RULE_AUTHORING.md](docs/RULE_AUTHORING.md) for the full command reference, quota semantics,
JSON report shapes, share codes and exchange-file formats, and [docs/EXAMPLES.md](docs/EXAMPLES.md)
for complete recipes you can validate and apply.

## Documentation

The full map — which document owns what and who it is for — lives in [docs/README.md](docs/README.md).
Entry points: [FAQ](docs/FAQ.md) for troubleshooting, [RULE_AUTHORING](docs/RULE_AUTHORING.md) for the
CLI and JSON format, [SCRIPTING](docs/SCRIPTING.md) for Lua, [EXAMPLES](docs/EXAMPLES.md) for
ready-to-apply recipes, [ARCHITECTURE](docs/ARCHITECTURE.md) for internals,
[CONTRIBUTING](CONTRIBUTING.md) for the build and review process, and
[RELEASING](docs/RELEASING.md) for how versions are cut. The published site is generated from these
Markdown files and `site/`.

## License

This project is licensed under the [MIT License](LICENSE). Third-party components:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Support and contributing

- **Bugs and feature requests:** open an issue on
  [GitHub Issues](https://github.com/psyattack/Synector/issues/new/choose). Include the Synector
  version, `winver`, whether the app was elevated, reproduction steps and relevant log lines with
  secrets removed.
- **Questions and troubleshooting:** see [docs/FAQ.md](docs/FAQ.md).
- **Contributing:** the build, style and review process is in [CONTRIBUTING.md](CONTRIBUTING.md);
  community standards are in [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- **Security:** report privately as described in [SECURITY.md](SECURITY.md). Do not open a public
  issue for a vulnerability.
