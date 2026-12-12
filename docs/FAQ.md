# FAQ and troubleshooting

Answers to the questions that come up most often. The JSON rule format is documented in
[RULE_AUTHORING.md](RULE_AUTHORING.md), complete rules are in [EXAMPLES.md](EXAMPLES.md), and
internals are in [ARCHITECTURE.md](ARCHITECTURE.md).

<details>
<summary>Contents</summary>

- [Installation and updates](#installation-and-updates)
  - [Which build should I use: Setup or portable?](#which-build-should-i-use-setup-or-portable)
  - [Windows SmartScreen or antivirus warns about the download](#windows-smartscreen-or-antivirus-warns-about-the-download)
  - [Do I need to run as administrator?](#do-i-need-to-run-as-administrator)
  - [Does Synector start with Windows?](#does-synector-start-with-windows)
  - [How do updates work?](#how-do-updates-work)
  - [Can I downgrade?](#can-i-downgrade)
- [Daemon and GUI](#daemon-and-gui)
  - [Does closing the window stop my rules?](#does-closing-the-window-stop-my-rules)
  - [Where are configuration and logs?](#where-are-configuration-and-logs)
  - [How do I back up or move my setup?](#how-do-i-back-up-or-move-my-setup)
  - [A configuration file is corrupt or I want a clean start](#a-configuration-file-is-corrupt-or-i-want-a-clean-start)
  - [Why are there two Synector processes?](#why-are-there-two-synector-processes)
  - [A save failed — is my edit lost?](#a-save-failed--is-my-edit-lost)
  - [How do I create or change an overlay?](#how-do-i-create-or-change-an-overlay)
  - [How do I record and replay a macro?](#how-do-i-record-and-replay-a-macro)
- [Interface](#interface)
  - [Where do I find a setting?](#where-do-i-find-a-setting)
  - [Where do I find the documentation?](#where-do-i-find-the-documentation)
  - [How do I search?](#how-do-i-search)
  - [What keyboard shortcuts does the editor have?](#what-keyboard-shortcuts-does-the-editor-have)
  - [What does the analytics dialog show?](#what-does-the-analytics-dialog-show)
  - [How do I change the appearance?](#how-do-i-change-the-appearance)
- [Rules and triggers](#rules-and-triggers)
  - [My rule does not fire](#my-rule-does-not-fire)
  - [Can one rule have several triggers?](#can-one-rule-have-several-triggers)
  - [How do I navigate a long rule?](#how-do-i-navigate-a-long-rule)
  - [Why does a manual step test run for a long time?](#why-does-a-manual-step-test-run-for-a-long-time)
  - [What is the difference between a cooldown and a quota?](#what-is-the-difference-between-a-cooldown-and-a-quota)
  - [Why is my infinite macro rejected?](#why-is-my-infinite-macro-rejected)
  - [How do I trigger Synector from another program?](#how-do-i-trigger-synector-from-another-program)
  - [Why does a hotkey not respond?](#why-does-a-hotkey-not-respond)
  - [Are share codes safe?](#are-share-codes-safe)
  - [How do I pause everything or delete several rules at once?](#how-do-i-pause-everything-or-delete-several-rules-at-once)
  - [How do I export or import rules as a file?](#how-do-i-export-or-import-rules-as-a-file)
  - [How do I run rule commands from PowerShell?](#how-do-i-run-rule-commands-from-powershell)
- [Troubleshooting](#troubleshooting)
  - [The daemon does not start or exits immediately](#the-daemon-does-not-start-or-exits-immediately)
  - [An overlay is not visible](#an-overlay-is-not-visible)
  - [A macro does not register in a game](#a-macro-does-not-register-in-a-game)
  - [A kill action fails with "taskkill failed with exit code Some(1)"](#a-kill-action-fails-with-taskkill-failed-with-exit-code-some1)
  - [Audio actions fail](#audio-actions-fail)
  - [High CPU or constant disk writes](#high-cpu-or-constant-disk-writes)
  - [The webhook port is busy](#the-webhook-port-is-busy)
  - [Where do I report a bug or a security issue?](#where-do-i-report-a-bug-or-a-security-issue)

</details>

## Installation and updates

### Which build should I use: Setup or portable?

- **Setup** (`Synector-Setup-<version>-Windows-x64.exe`) installs into `Program Files`, adds a Start
  Menu shortcut, registers `App Paths` and an uninstaller; updates run the new setup silently.
- **Portable** (`Synector-v<version>-Windows-x64.zip`) contains `Synector.exe`, the optional console
  CLI `Synector-cli.exe` for rule authoring, and the license and attribution files. Extract
  everything and run `Synector.exe`; updates replace both executables in place when the CLI is
  present.

Both forms share the same configuration in `%LOCALAPPDATA%\Synector\` and the same daemon.

### Windows SmartScreen or antivirus warns about the download

Synector is distributed through GitHub Releases. Verify the file before running it:

```powershell
Get-FileHash .\Synector-Setup-<version>-Windows-x64.exe -Algorithm SHA256
```

Compare the result with the matching line in `SHA256SUMS.txt` from the same release. If the hashes
match and you downloaded from the official release page, the warning is a reputation prompt rather
than a sign of tampering. Do not disable antivirus protection or add exclusions for files whose hash
you have not verified.

### Do I need to run as administrator?

Synector starts elevated by default; `--no-elevate` opts out. Elevation is needed for:

- kernel-level process tracing (without it, process detection falls back to snapshot polling);
- input simulation into elevated applications;
- memory, priority and affinity tuning of elevated processes;
- silent autostart through Task Scheduler.

Rules that do not touch an elevated target work without elevation.

On Windows 11 with **Administrator protection** enabled, a Task Scheduler entry that runs "with
highest privileges" starts Synector *without* administrator rights: the task hands over the user's
full token at the normal integrity level, and Windows then blocks it from touching elevated windows
and processes. Synector therefore registers its autostart entry with the ordinary run level on such
a system (the highest level on classic UAC) and elevates itself through the Windows elevation prompt,
exactly like a manual start. An autostart entry created by an older version is repaired the first time
Synector starts with administrator rights — start it manually once after updating. If you decline the
prompt, the app keeps running without elevation.

### Does Synector start with Windows?

The daemon registers a Task Scheduler autostart entry on first launch; it can be disabled in
**Settings** and the uninstaller removes it. The first launch also creates the configuration
directory and picks the interface language from Windows: a Russian Windows UI opens Synector in
Russian, every other UI language in English. The choice is stored in `settings.json` and is never
re-detected — change it in **Settings → Appearance**.

### How do updates work?

The daemon checks GitHub Releases at startup and then every six hours while **Settings → General →
Automatic Update Checks** is enabled. Opening **About** does not check by itself: the version line
offers **Check for updates** (or **Checking for updates…** while it runs), and that manual check works
regardless of the automatic-check setting. A newer release is named on the same line and is clickable
there: it opens the release notes. The header shows a download indicator as well: it opens the release
notes, and the percentage replaces its icon while a download runs. The daemon downloads the right asset
and verifies the SHA-256 digest published by the GitHub API; an asset without a published digest is
refused and its download deleted. An installed copy runs the new setup silently, a portable copy
replaces its own executable, and progress shows in the tray. Auto-install is optional and can be
turned off in Settings; turning **Automatic Update Checks** off also clears it. When it is on, a
check that finds a release — from the daemon or from the manual About check — starts the silent
install immediately: the header shows the download percentage, and the window is closed and reopened
by the restart once the new build is in place.

If an update fails, check the log in `%LOCALAPPDATA%\Synector\logs\`, make sure the app is not
running from a read-only or protected folder, and install the latest release manually. The
configuration directory is preserved either way.

A version that installs but never starts is detected on the next launch: a portable copy restores
the previous executable automatically and tells you so, while an installed copy cannot replace its
own files and asks you to download the installer again.

### Can I downgrade?

Install the older release over the current one. Configuration is versioned per section and
downgrading is not a supported migration path, so keep a copy of `%LOCALAPPDATA%\Synector\` and an
export of your rules (`--rules-export rules.json`) before changing versions.

## Daemon and GUI

### Does closing the window stop my rules?

No. The daemon is the tier that owns rules and triggers; the GUI is only a client. Closing the GUI,
or never opening it, leaves automation running. Use the tray menu to pause, open the window or exit
the daemon.

### Where are configuration and logs?

- Configuration: `%LOCALAPPDATA%\Synector\` (`settings.json`, `rules.json`, `library.json`,
  `runtime.json`). Set `SYNECTOR_CONFIG_DIR` to relocate the whole directory.
- Logs: `%LOCALAPPDATA%\Synector\logs\`, one file per day, 7-day retention and an 8 MiB cap per
  file.

The log level comes from `SYNECTOR_LOG` (`off`, `error`, `warn`, `info`, `debug`, `trace`; default
`info`) and is read at start-up; `off` is the only switch that stops file logging. Records are written
in batches, while errors and warnings reach the file immediately.

### How do I back up or move my setup?

Stop Synector first, then copy the whole `%LOCALAPPDATA%\Synector\` directory. For rules alone,
`Synector-cli.exe --rules-export rules.json`, a `SYN1:` share code or the **SHARE** dialog in the rules
list is enough. While the daemon is running it is the only writer, so editing the files underneath it
is not supported.

### A configuration file is corrupt or I want a clean start

A section that fails to parse is renamed to `<name>.corrupt-<timestamp>` before defaults replace it,
so the original is not destroyed. Rules are checked one by one: a rule with an unknown key or invalid
values is skipped and the log names its id and the problem, while the rest of `rules.json` still
loads. To start clean, stop Synector and remove or rename the section files; to recover, restore a
backup over them while the daemon is stopped.

### Why are there two Synector processes?

The tray daemon and the GUI are separate tiers of the same executable, and each overlay window is
another borderless process supervised by the daemon. Seeing several Synector processes is normal when
overlays are open.

### A save failed — is my edit lost?

No. Saving a rule validates the draft first: structural errors are listed in the inspector and
nothing is sent, so an invalid rule never replaces the stored one. A rejected or failed save keeps
the edit open with its draft intact and names the error in a toast. While the daemon is confirmed
unreachable the GUI writes the affected config section directly, so the edit can still be saved
offline.

### How do I create or change an overlay?

Overlays are edited in the Overlay Studio: select an Overlay action in the rule inspector and press
**OPEN →**. The studio arranges elements on a multi-monitor artboard, and **POSITION ON SCREEN**
switches the overlay into calibration, where it can be dragged to the intended display. The canvas is
a preview, not a live overlay, so clicking an element never runs its click action; ToggleSwitch and
ClockTimer state can still be exercised from the inspector. The daemon renders the overlay in a
separate process, so it stays on screen when the GUI is closed.

The action decides what happens at runtime: toggle visibility or flash the overlay, optional override
text (tokens such as `{ProcessName}` are allowed), duration and fade, and a lifetime that keeps the
overlay until the triggering application exits (`until_trigger_process_exit`) or hides it when the
rule run ends (`until_run_end`). Definitions live in `library.json`.

### How do I record and replay a macro?

Record it in Macro Studio: select a Macro action in the inspector and press **OPEN →**, then **F9**
starts and stops recording. **F10** test-runs the sequence, **Esc** stops recording and closes the
studio. The action then decides playback: operation Run, Stop or Toggle, repeat count and an optional
preset stored in `library.json`. Playback uses hardware scan codes with short holds and humanized
timing, so it also registers in DirectInput games.

## Interface

### Where do I find a setting?

Settings is a dialog opened from the gear glyph in the window header: one scrollable column of
untitled blocks — general and appearance settings — with its own search field across the top. The
first block holds autostart and the automatic update options; the second holds the language, the
palette and the accent.
The field keeps only the rows whose title or description matches the query, and a query that names a
block keeps that whole block. Every switch and picker saves as you change it: there is no Save button
and no restart unless a row says otherwise. The installed version and the **Data & Configuration**
shortcut live in **About**, which also runs the automatic update check.

### Where do I find the documentation?

The info glyph in the window header opens **About**: the version line (which names a newer release
when a check finds one), the **Data & Configuration** row that opens the local data directory, and
links to the published documentation, the GitHub repository, releases and the issue tracker. Opening
the dialog also starts the automatic update check when it is enabled. **Documentation** is the
canonical end-user entry point: <https://psyattack.github.io/Synector/docs/index.html>. The repository
copy under `docs/` covers the same topics and is handy while browsing the code.

### How do I search?

The rules list is the only page, and the header holds one search field. The chart, gear and info glyphs
to its right open the analytics, settings and About dialogs. Typing opens a dimmed results panel grouped
by surface — rules, settings, the activity log, actions, triggers, conditions, overlay presets and macro
presets. Choosing the rules group keeps the filtered list and the query in the field; choosing any
other group opens that surface with the query already typed into its own search field. Escape closes
the panel first and clears the field on the next press.

### What keyboard shortcuts does the editor have?

- **Ctrl+Z** — undo the last rule edit; the draft keeps up to 50 snapshots.
- **Ctrl+Y** or **Ctrl+Shift+Z** — redo.
- **F9** — start or stop hardware macro recording while Macro Studio is open.
- **F10** — test-run the recorded macro.
- **Esc** — stop recording, cancel an active drag or close the dialog in front.

The expanded Script Modal owns Ctrl+Z / Ctrl+Y while it is open: undo walks the script text, not the
rule draft.

### What does the analytics dialog show?

It is one scrolling page: the activity log with its level/category and text filters, then the
metrics — the sum of the per-rule execution counters, session executions, what is running now and the
24-hour success rate; a live 60-second CPU/RAM chart with the daemon's own CPU, memory and disk use;
executions grouped by source; a 24-hour activity chart with failures marked; the most active rules;
and enabled rules that need attention. History is kept in the daemon's memory for the last 24 hours
and restarts with it.

### How do I change the appearance?

**Settings → Appearance** holds two independent controls — palette and accent. **Color Theme** offers
**Dark**, **Light** and **Follow Windows** tiles; the last one tracks the Windows light/dark setting
without a restart, and picking a palette tile turns it off and freezes that palette as your choice.
**Accent colour** shows standard swatches and one custom swatch painted with the accent on screen:
click the custom swatch to open the inline picker, or click a standard swatch to switch to it. The
first, blue swatch is the palette's own accent and is selected by default; choosing it after a custom
colour clears the override, so it doubles as the reset. Every swatch applies immediately.

## Rules and triggers

### My rule does not fire

Check, in order:

1. The rule is enabled and has not hit a lifetime quota.
2. One of the rule's trigger entries actually matches (process name and its selected start/exit
   event, window, folder, hotkey, webhook path). A rule with no trigger never fires by itself.
3. Preconditions are satisfied. A false condition prevents the pipeline from starting.
4. `cooldown_seconds` or a periodic quota is not skipping the run. `--rules-list` shows the counter
   and period.
5. The rule is not stuck in an active execution, and `stop_on_error` did not halt it after a failed
   step.
6. The daemon logs in `%LOCALAPPDATA%\Synector\logs\` do not show a permission or target-not-found
   error.

Process detection uses kernel-level tracing when elevated and adaptive snapshot polling otherwise;
both feed the same trigger surface, so a missing tracing session alone does not disable process
rules. A process trigger entry fires the rule's one pipeline on the event selected in the rule
builder — On Process Start (the default) or On Process Exit — and both go through the same
preconditions, cooldown and quota.

### Can one rule have several triggers?

Yes. Add trigger cards with **ADD TRIGGER** and any of them starts the same pipeline, so one rule can
answer a hotkey, a process start and a daily schedule at once. The entries are alternatives: there is
no AND/OR combining, and an "only while ..." requirement belongs to the preconditions — a hotkey that
should not work outside a game is one hotkey entry plus a `window_focused` precondition. Drag a card
by its grip to reorder the entries; the order changes only how the list reads, not when the rule
fires. Cooldown, quota and the enable switch are rule-wide, so every entry shares one limit. A rule
without any trigger runs only when you start it: **TEST RUN**, `--run-rule` or a `rule_control` call.
Its row keeps the enable switch locked on — there is no trigger to pause — and the switch's tooltip
says so.

### How do I navigate a long rule?

The rule editor is split into **RULE DETAILS**, **TRIGGERS**, **PRE-CONDITIONS** and **ACTION
PIPELINE**. Click a section heading to collapse or expand it. The rail in the editor footer is the
shortcut: click a station to scroll to that section (a collapsed section expands first), and the
blue station follows the section you are viewing. Each rule keeps its own collapsed sections for
the session — nothing is written into the rule or the configuration.

### Why does a manual step test run for a long time?

Testing a step executes only that action, but it executes it for real: a script that copies files runs
until it finishes, a wait step waits for its configured time. A script step has no deadline of its
own, so its test keeps only the client's day-long safety net, and the round-trip adds a short slack
on top of the action's ceiling — a long script is never reported as a lost daemon. While it runs, the
step card keeps the executing focus, the rest of the window stays connected, and the Play button
becomes Stop; stopping aborts the action like a Test Run and terminates the whole process tree the
script started. The editor paints no result badge — the outcome is in the daemon log.

### What is the difference between a cooldown and a quota?

- **Cooldown** is a minimum delay between two triggered runs.
- **Lifetime quota** (`max_executions` without `quota_period`) pauses the rule after the limit.
  `--rules-reset` clears the counter and re-enables it.
- **Periodic quota** (`quota_period`) keeps the rule enabled and skips executions until the period
  rolls over.

See [RULE_AUTHORING.md#quotas](RULE_AUTHORING.md#quotas) for reset semantics and JSON fields.

### Why is my infinite macro rejected?

An infinite macro has no natural end. The CLI validator only accepts it when the rule has at least
one trigger and every trigger is a global hotkey, because any other entry offers no manual cancellation path. The Rule Builder
warns and dims the steps after the infinite action.

### How do I trigger Synector from another program?

Use a webhook trigger and send a request to
`http://127.0.0.1:48123/api/v1/trigger/<endpoint_path>` (a rule id also works). The server is
local-only. See [RULE_AUTHORING.md#webhook-trigger](RULE_AUTHORING.md#webhook-trigger) for the
request and response contract, [RULE_AUTHORING.md](RULE_AUTHORING.md) for the JSON format and
[EXAMPLES.md](EXAMPLES.md) for a complete rule.

### Why does a hotkey not respond?

Synector watches the keyboard directly instead of registering a system-wide hotkey, which is what
allows mouse-button combinations and hold/repeat modes. Another application listening for the same
combination will also react, and a target that ignores synthetic input will still not respond. If a
combination does nothing, try another one and check the logs. Hold mode repeats the pipeline while
the key is held; repeat-while-held without hold mode loops until the hotkey is pressed again.

### Are share codes safe?

A share code can contain scripts, webhook actions and other powerful steps, and it can carry rule
icons inline when the export opts in, so only import codes from people you trust. Imported rules are
created disabled by default, and overlay images are never included. See
[ARCHITECTURE.md#sharing-and-backup](ARCHITECTURE.md#sharing-and-backup).

### How do I export or import rules as a file?

Open the rules list and press **SHARE**. The dialog exports hand-picked rules — or, on the library
side, hand-picked overlay and macro presets — as a share package, raw rules JSON or a `SYN1:` code,
to the clipboard or a file, and imports any of them by content. Imported rules are created disabled;
tick *Enable imported rules* to turn them on. The same formats are available from the CLI, and the
format rules, icon handling and exchange-file details live in
[RULE_AUTHORING.md#share-codes](RULE_AUTHORING.md#share-codes).

### How do I pause everything or delete several rules at once?

Open the rules list and press **MANAGE** next to **SHARE**. The switch in the dialog footer pauses
trigger-driven runs — schedules, hotkeys, process and window events, webhooks; while paused, the
switch stays on. The rules keep their own enabled flags, a manual **TEST RUN** still works, and the
pause is runtime-only, so restarting the daemon resumes execution. In the list below, check any
rules, macro presets and overlay presets and press **DELETE**; the action asks for a second,
confirming click. The **SWITCH** button next to it turns every checked rule with a trigger on or off
at once and counts them on its label; manual rules are always on. Deleting a preset that a rule
references leaves that rule pointing at a missing preset, so review the library lists before you
confirm.

### How do I run rule commands from PowerShell?

Use `Synector-cli.exe` from the release. It is a regular console-subsystem executable, so PowerShell
waits for it and captures the output and `$LASTEXITCODE`:

```powershell
Synector-cli.exe --rules-validate rule.json
```

It ships and updates with the application, works without the GUI or daemon, and the full command
reference is in [RULE_AUTHORING.md#console-notes](RULE_AUTHORING.md#console-notes).

## Troubleshooting

### The daemon does not start or exits immediately

Another Synector instance may hold the single-instance mutex; check Task Manager for an existing
daemon or GUI. Look for an update-file cleanup failure or a permission error in the log. Starting
from a folder that requires higher privileges than the process has can also prevent self-update or
overlay processes from starting.

### An overlay is not visible

Open the Overlay Studio and start calibration: the overlay becomes draggable and can be moved to the
intended monitor. Check multi-monitor placement and DPI scaling in the overlay definition. The daemon
must be running for overlays to exist. Anti-capture protection keeps an overlay out of screen
capture; it does not hide it on screen.

### A macro does not register in a game

Synector replays hardware scan codes and holds presses for at least 30–35 ms, which covers most
DirectInput games, but some titles and anti-cheat systems ignore or flag synthetic input. Run
Synector elevated if the game is elevated, because Windows otherwise blocks input into a
higher-privilege process. Camera turns should be recorded in the same coordinate mode the game
expects. Use automation only where the application permits it.

### A kill action fails with "taskkill failed with exit code Some(1)"

The action runs `taskkill`. Exit code 1 means the process was found but Windows refused the request:
either Synector lacks administrator rights over an elevated target (see
[Do I need to run as administrator?](#do-i-need-to-run-as-administrator)), or the target has no
window to close gracefully. Turn on **Force terminate** in the kill action to send `/F`, and make
sure Synector itself runs elevated.

### Audio actions fail

Check that the requested default device exists and is enabled, and that the target process is playing
audio. `default_device` uses the AudioDeviceCmdlets PowerShell module; if it is not installed the
action reports an error instead of doing nothing. `audio_format.device_name` must match an active
endpoint's display name. Per-application volume and channel balance depend on the Windows audio
session for that process; a stopped or suspended app may not expose one. Audio format changes can
temporarily interrupt playback by design.

### High CPU or constant disk writes

Polling is adaptive and backs off when no rule uses a trigger, but many independent polling triggers,
a fast interval schedule or `trace` logging increase load. Runtime counters and overlay positions are
written coalesced, not on every event.

### The webhook port is busy

The local webhook server binds `127.0.0.1:48123`, and the port is fixed. It only runs while at least
one enabled rule uses the webhook trigger, so a busy port cannot affect a daemon whose rules never
use it. While a webhook rule is enabled and another application owns the port, the bind error is
logged and the server retries with a capped backoff, so webhook-triggered rules resume once the port
is freed. Close the conflicting application, or stop the rule source until the port is available.

### Where do I report a bug or a security issue?

- Bugs and feature requests: use **About → Report a bug**, or open
  [GitHub Issues](https://github.com/psyattack/Synector/issues/new/choose) directly. Include the
  Synector version, `winver`, whether the app was elevated, reproduction steps and the relevant log
  lines with secrets removed.
- Security problems: follow [SECURITY.md](../SECURITY.md) and report privately. Do not open a public
  issue.
