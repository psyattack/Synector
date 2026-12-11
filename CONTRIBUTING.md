# Contributing to Synector

Thanks for taking the time to improve Synector. This document covers the build, the code
conventions and the documentation rules that keep the project consistent.

## Before you start

- **Platform:** Windows 10 or 11, x64. Synector has no non-Windows fallback and does not need one.
- **Toolchain:** a recent stable Rust toolchain. The project does not pin an MSRV; the current
  `eframe`/`egui` 0.38 dependencies need Rust 1.95 or newer.
- **Installer work:** Inno Setup is only needed if you change `installer/setup.iss`. CI compiles
  it; local builds of the application do not require it.

## Build and test

```powershell
git clone https://github.com/psyattack/Synector.git
cd Synector

cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt                      # optional local formatting; CI does not check it
```

`cargo clippy -- -D warnings` is the CI gate: warnings are errors. Unit tests live next to the code
in `#[cfg(test)] mod tests`; there is no `tests/` directory. Run a single module with
`cargo test <substring>` (for example `cargo test models::tests`).

Run modes:

```powershell
cargo run                    # spawn the daemon if absent, then open the GUI
cargo run -- --gui           # GUI only (starts the daemon if it is not running)
cargo run -- --daemon        # daemon/tray only
cargo run -- --status        # print daemon status over IPC and exit
```

## Where changes belong

The workspace ships two executables over five library crates: the application binary and the console
CLI. Dependencies point down only: `core ← platform ← {daemon, ui} ← Synector` and
`core ← cli ← Synector-cli`. `daemon` and `ui` never depend on each other, the application does not
link the CLI crate, and a crate must not reach into a layer above it.

| Crate | Owns |
|---|---|
| `src/` (the `Synector` package) | Application entry and runtime dispatch: `main.rs`, `src/app/`, `build.rs` (icon, VERSIONINFO, manifest). |
| `synector-core` (`crates/core`) | Rule model and schema, persisted configuration, IPC protocol, localization, logging, structural validation, share codes, the command-line vocabulary and the action wall-clock ceilings. |
| `synector-platform` (`crates/platform`) | Everything that talks to Windows for both tiers: input simulation, audio endpoints, process control and inspection, telemetry, monitors, overlay live text, clipboard, icons, autostart, the single-instance guard, process masking, the bounded subprocess runner and update discovery/staging. |
| `synector-daemon` (`crates/daemon`) | Rule engine, triggers, runtime state, IPC server, tray, Lua runtime and update application. |
| `synector-ui` (`crates/ui`) | eframe/egui rendering tree: rule builder, studios, overlay windows, theme and GUI state. |
| `synector-cli` (`crates/cli`) | Console CLI executable and rule-authoring implementation: argument parsing, commands, schema/template discovery, offline/daemon write paths, share import/export, and its own Windows resources. |

| Area | Files |
|---|---|
| Domain types, serde tags, JSON schema | `crates/core/src/models/` (facade `crates/core/src/models.rs`) |
| Structural rule validation and warnings shared by CLI/config/engine/GUI | `crates/core/src/validation.rs` |
| Scheduling, quotas, cooldowns, active executions | `crates/daemon/src/engine/` (facade `crates/daemon/src/engine.rs`; modules `scheduler`, `quota`, `executions`, `pipeline`, `projector`, `triggers`, `state`, `ipc`, `offline`, `update`, `rule_call`, `activity`) |
| Daemon start-up, background loops and shutdown order | `crates/daemon/src/runtime/` (facade `crates/daemon/src/runtime.rs`; `crates/daemon/src/lib.rs` keeps the module list and `run_daemon`) |
| Rule-to-rule calls and stops | `crates/daemon/src/engine/rule_call.rs` |
| Rule-activity snapshot behind wait/check conditions | `crates/daemon/src/engine/activity.rs` |
| Condition evaluation and process/window/device matching | `crates/daemon/src/conditions.rs` |
| Action execution handlers | `crates/daemon/src/actions/` (facade `crates/daemon/src/actions.rs`; one module per family) |
| Bounded subprocess runner and `CommandOutcome` (action handlers, Lua bridge, updater tools) | `crates/platform/src/command.rs` |
| Windows command-line quoting, PowerShell literals and the no-window spawn flag | `crates/platform/src/win_args.rs` |
| COM apartment guard (MTA/STA, fallible/infallible) | `crates/platform/src/win_com.rs` |
| Action timeout budgets and `max_execution_duration` | `crates/core/src/models/budget.rs`; the action-side import paths stay in `crates/daemon/src/actions/support/command.rs` |
| Read-only action-tree traversal | `crates/core/src/models/rule.rs` (`Rule::visit_actions`) |
| Process detection | `crates/daemon/src/watcher.rs` |
| File and directory watching | `crates/daemon/src/file_watcher.rs` |
| Hotkeys | `crates/daemon/src/hotkeys.rs` |
| System events and state | `crates/daemon/src/system_events.rs` |
| System telemetry, media and key visualizer | `crates/platform/src/telemetry/` (facade `crates/platform/src/telemetry.rs`) |
| Tray icon, menu and notifications | `crates/daemon/src/tray/` (facade `crates/daemon/src/tray.rs`) |
| Overlay process lifecycle and placement | `crates/daemon/src/overlay_manager/` (facade `crates/daemon/src/overlay_manager.rs`), `crates/ui/src/overlay_window.rs`; placement math in `crates/core/src/models/overlay/geometry.rs` |
| Webhook trigger server | `crates/daemon/src/webhook_server.rs` |
| Lua runtime and the `syn` API | `crates/daemon/src/lua_runner.rs` |
| Discord Rich Presence | `crates/daemon/src/discord_rpc.rs` |
| Named-pipe server | `crates/daemon/src/ipc_server.rs` |
| GUI state, drafts, undo, IPC calls | `crates/ui/src/state/` (facade `crates/ui/src/state.rs`) |
| Preset library writes shared by the overlay and macro studios | `crates/ui/src/state/library_write.rs` |
| Views and inspectors | `crates/ui/src/views/`; the inspector, rules view, overlay studio and macro studio are module trees: `crates/ui/src/views/inspector/` (facade `crates/ui/src/views/inspector.rs`), `crates/ui/src/views/rules_view/` (facade `crates/ui/src/views/rules_view.rs`), `crates/ui/src/views/overlay_modal/` (facade `crates/ui/src/views/overlay_modal.rs`), `crates/ui/src/views/macro_modal/` (facade `crates/ui/src/views/macro_modal.rs`) |
| Window header, global search and header dialogs | `crates/ui/src/views/header_bar.rs` (the one rules search and the analytics/settings/about glyphs), `crates/ui/src/views/global_search.rs` (grouped results overlay and the query handoff), `crates/ui/src/views/analytics_modal.rs`, `crates/ui/src/views/settings_modal.rs`, `crates/ui/src/views/about_modal.rs` |
| Analytics collector and chart primitives | `crates/daemon/src/analytics.rs` (rolling window, outcomes, live CPU/RAM), `crates/core/src/models/analytics.rs` (wire snapshot), `crates/ui/src/components/charts.rs` (line, donut, bars, sparkline) |
| Shared widgets and renderers | `crates/ui/src/components/`; the rule-card and condition glyph tables shared by the rules list and the inspector live in `crates/ui/src/views/rule_summary.rs` |
| Catalog modal shell (entry definition, chrome, filtering, lifecycle) | `crates/ui/src/components/catalog_modal.rs`; per-kind tables and commit adapters stay in `crates/ui/src/views/catalogs/` |
| Shared GUI primitives (positional `{}` fill, drag-and-drop math/painters, modal header, selectable card rows, HSVA colour editor, tag pills, charts) | `crates/ui/src/components/text.rs`, `crates/ui/src/components/dnd.rs`, `crates/ui/src/components/modal.rs`, `crates/ui/src/components/selection.rs`, `crates/ui/src/components/color_picker.rs`, `crates/ui/src/components/chips.rs`, `crates/ui/src/components/charts.rs` |
| Studio preset picker shared by the overlay and macro studios | `crates/ui/src/views/presets.rs` (each studio keeps its own modal shell, data source and load/delete/save effects) |
| Design tokens and palettes | `crates/ui/src/theme/` (facade `crates/ui/src/theme.rs`; `tokens`, `metrics`, `style`, `motion`, `paint`, `fonts`); the `AppTheme` type, its defaults and the Windows palette lookup live in `crates/core/src/config/sections/settings.rs` |
| Localization | `crates/core/src/i18n.rs` (catalogs, `Language`, Windows UI-language detection), `crates/core/src/i18n/strings.rs`, `crates/core/src/i18n/en.rs`, `crates/core/src/i18n/ru.rs` |
| About dialog and outbound documentation links | `crates/ui/src/views/about_modal.rs` |
| CLI rule authoring | `crates/cli/src/lib.rs` (facade); command parsing in `args`, command bodies in `commands`, discovery/templates in `discovery`, exchange formats in `share`/`rules_io`, and the offline→daemon adapter in `target` |
| Console CLI entry point | `crates/cli/src/main.rs` (console-subsystem `Synector-cli.exe`) |
| Process entry, runtime dispatch and argv vocabulary | `src/app/` (facade `src/app.rs`); cross-process flag spellings in `crates/core/src/arg_spellings.rs` |
| IPC protocol | `crates/core/src/ipc/protocol.rs` |
| IPC framing shared by client and server | `crates/core/src/ipc/framing.rs` |
| Overlay wire encoding | `crates/core/src/ipc/overlay_wire.rs` |
| Configuration persistence | `crates/core/src/config/` (facade `crates/core/src/config.rs`) |
| Share codes | `crates/core/src/sharing/` (facade `crates/core/src/sharing.rs`; stages `format`, `payload`, `encode`, `decode`, `import`, `assets`, `files` — the last one is the exchange-file layer shared by the CLI and the GUI) |
| Clipboard access | `crates/platform/src/clipboard.rs` (`copy_text_to_clipboard`, `read_text`) |
| Desktop shortcut generation | `crates/ui/src/shortcut.rs` (`.lnk` for direct rule launch; a same-named foreign shortcut is never overwritten) |
| Rule icon capture and codec | `crates/platform/src/rule_icon.rs` (file/process capture, inline PNG decoding, the derived shortcut `.ico`) |
| Autostart registration | `crates/platform/src/autorun.rs` |
| Updates and self-replacement | `crates/platform/src/updater/` (facade `crates/platform/src/updater.rs`) |
| Logging | `crates/core/src/logging.rs` |
| Single-instance guards | `crates/platform/src/single_instance.rs` |
| Project site | `site/build.mjs` renders `docs/*.md` and `site/public/` into `site/dist/`, `site/templates/docs-page.html` is the documentation shell, `site/README.md` explains the build; `.github/workflows/pages.yml` publishes the artifact |

Adding or changing a trigger, action or condition touches `crates/core/src/models/`, the engine
(`crates/daemon/src/engine/`) and the action handlers (`crates/daemon/src/actions/`), the catalog/inspector GUI
views, and both i18n catalogs. `crates/core/src/models/` is the single source of truth: the JSON schema printed
by `--rules-schema` is generated from it, so the CLI format cannot drift from the real types.

## Code conventions

- Windows-only code: use `windows-rs`; no portability layer or non-Windows fallback.
- No legacy shims: remove obsolete variants, fields and paths instead of keeping compatibility
  wrappers.
- LF line endings are enforced by `.gitattributes`; keep them.
- Log identifiers and outcomes only. Never log script bodies, webhook payloads, rule JSON or other
  user secrets. Action errors that may embed script output go through the engine's `SensitiveLog`
  event.
- Input simulation must keep hardware scan codes (`MapVirtualKeyW` + `KEYEVENTF_SCANCODE`, plus
  `KEYEVENTF_EXTENDEDKEY` for extended keys) and hold times of at least 30–35 ms so DirectInput
  games register presses.
- Macro recording uses `WH_KEYBOARD_LL`/`WH_MOUSE_LL` only while recording.

## Tests

Add a unit test next to the code you change. Cover the behavior, not the implementation detail.
For rule-model changes, test serialization/deserialization and the quota/counter semantics as well
as the happy path. For GUI-only changes, at minimum verify `cargo check` and describe the manual
steps in the pull request.

## Documentation and localization

User-visible GUI strings belong to `Strings` in `crates/core/src/i18n/strings.rs`, with values in `crates/core/src/i18n/en.rs`
and `crates/core/src/i18n/ru.rs`; views must not embed literals. The same `{...}` placeholders must appear in the
English and Russian value of a field — `test_catalog_placeholder_parity` fails the test suite when
they differ. The About dialog follows the same rule: its labels and descriptions come from `Strings`,
and the long-form documentation is not compiled into the binary.

Documentation has one owner per topic, listed in [docs/README.md](docs/README.md): update the owning
file and link to it instead of copying its content. When dependencies change, update
`THIRD_PARTY_NOTICES.md`.
When a change affects the CLI, quota behavior, a subsystem or a question users ask about, update
`docs/RULE_AUTHORING.md`, `docs/ARCHITECTURE.md` or `docs/FAQ.md` respectively, and keep `README.md`
and `README.ru.md` in sync.

## Commits and pull requests

Use Conventional Commits with a short scope, matching the existing history:

```
feat(ui): add unit-aware duration inputs
fix(engine): preserve counters when only the quota limit changes
docs(readme): document SHA-256 checksums
chore(release): bump version to 2.9.0
```

Keep a pull request focused on one concern. Fill in `.github/PULL_REQUEST_TEMPLATE.md`, list the
commands you ran, and add screenshots for UI changes. Describe user-facing changes in the pull
request: maintainers cut the release and turn that description into the `CHANGELOG.md` entry, as
described in [docs/RELEASING.md](docs/RELEASING.md).

By submitting a contribution you agree that it is licensed under the [MIT License](LICENSE).

## Reporting bugs and security issues

- Reproducible bugs and feature requests: [GitHub Issues](https://github.com/psyattack/Synector/issues/new/choose).
- Questions and troubleshooting: [docs/FAQ.md](docs/FAQ.md).
- Vulnerabilities: follow [SECURITY.md](SECURITY.md) and report privately; do not open a public
  issue.
- Community behavior: see [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
