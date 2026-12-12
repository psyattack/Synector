# Synector Architecture

Synector is a Windows-only automation suite and process supervisor written in Rust. A tray daemon
owns rules, triggers, runtime state and system monitoring; the egui desktop GUI is a controlling
client that renders daemon state and edits drafts.

The repository layout is in the Project structure section of [README.md](../README.md), and the
module map is in [CONTRIBUTING.md](../CONTRIBUTING.md) ("Where changes belong"). This document
explains how the pieces behave and why.

Related documents: [documentation map](README.md) · [rule authoring](RULE_AUTHORING.md) ·
[rule examples](EXAMPLES.md) · [FAQ and troubleshooting](FAQ.md).

## Two tiers

<div class="docs-tier-map">
  <div class="docs-tier-card">
    <span class="docs-tier-label">GUI</span>
    <h3>Interactive desktop (eframe / egui)</h3>
    <ul>
      <li>Hardware accelerated, high-DPI, dark and light palettes</li>
      <li>English and Russian locales (<code>crates/core/src/i18n</code>)</li>
      <li>Rule Builder, Macro Studio, Overlay Studio, Inspector</li>
      <li>Global search, analytics, settings and About dialogs</li>
    </ul>
  </div>
  <div class="docs-tier-link">
    <span>Windows named pipe</span>
    <code>\\.\pipe\Synector_Daemon</code>
  </div>
  <div class="docs-tier-card">
    <span class="docs-tier-label">Daemon</span>
    <h3>System tray (Tokio / Win32)</h3>
    <ul>
      <li>Rule engine with quotas, cooldowns and active executions</li>
      <li>Process detection, hotkeys, file watching, webhooks</li>
      <li>System events, audio/display/process/window actions</li>
      <li>Embedded Lua runtime and overlay supervision</li>
      <li>Tray icon, notifications and background self-update</li>
    </ul>
  </div>
</div>

Both tiers are the same executable, selected by command-line flags. They share the domain types in
`synector_core::models` and the protocol in `synector_core::ipc::protocol`, so a rule is identical on
both sides. The daemon is the only owner of runtime state; the GUI keeps a draft copy for editing and
reconciliation.

The workspace mirrors that split. `synector-core` holds everything both tiers share and depends on
nothing above it: the rule model and its schema, the configuration sections, the IPC protocol,
localization, logging, structural validation, share codes, the command-line vocabulary and the
per-action wall-clock ceilings. `synector-platform` holds everything that talks to Windows on behalf
of both tiers — input simulation, audio endpoints, process control and inspection, telemetry,
monitors, clipboard, icons, autostart, the single-instance guard, the bounded
subprocess runner and update discovery. `synector-daemon` and `synector-ui` sit on top and depend on
each other never; the `Synector` package in `src/` holds the application binary, which only dispatches.
`synector-cli` (`crates/cli`) is the separate console front end for rule authoring: it depends on
`synector-core` only, links neither the daemon nor the UI, and the application does not link it. The
dependency graph is `core ← platform ← {daemon, ui} ← Synector` plus `core ← cli ← Synector-cli`, so a
GUI file cannot reach the engine by accident, a daemon file cannot reach the rendering tree, and the
application cannot call the CLI by accident.

## Runtime modes

| Invocation | Behavior |
|---|---|
| no flags | Start `--daemon` in the background if absent, then open the GUI |
| `--gui` | Open the GUI; the daemon is started first if it is not running |
| `--daemon` | Background service only (tray mode; headless if the tray cannot be created) |
| `--status` | Print daemon status over IPC and exit |
| `--overlay-window <id>` | Standalone borderless overlay window for one overlay (`--calibration`, `--duration`, `--override-text`, `--overlay-data`) |
| `--run-rule <rule id>` | Invoke a rule directly: `TestRunRule` over IPC when the daemon runs, otherwise an in-process run through the engine's shared step loop; a missing or empty id is a usage error that exits with code 2 |
| `--help` | Print the application usage and exit |

Rule authoring is not an application invocation: it lives in the separate console executable
`Synector-cli.exe` (`crates/cli`), with its own parser and `--help`; the application treats every
rule-authoring spelling as an unknown argument. See
[RULE_AUTHORING.md#commands](RULE_AUTHORING.md#commands).

After the overlay fast path, the remaining arguments are validated as runtime flags. An unknown flag,
or a value flag with a missing or empty value, prints `error:` plus the usage block and exits with
code 2 instead of starting the GUI behind an elevation prompt. The rule-authoring CLI keeps its own
strict parser in its own executable.

The application binary is a Windows GUI-subsystem executable. Rule authoring ships as a second,
console-subsystem executable, `Synector-cli.exe`: it is a regular console program over
`synector-core` (models, configuration, IPC, sharing), so a shell waits for it and captures its
standard streams and exit status without `cmd /c`. It links neither the GUI nor the daemon; without a
daemon it writes `rules.json` directly, and a running daemon receives the change over IPC. The two
executables are always shipped and updated as one build.

When no daemon answers, `--run-rule` runs the rule through the engine's shared step loop, so
`PrevOutput`, `StepN.Output`, `AbortPipeline` and `stop_on_error` behave exactly as in a daemon run.
It applies the same gates as the GUI Run button: quota and preconditions are enforced, cooldown and
`is_enabled` are not, so a disabled rule can be tested. Nothing is persisted, rule-to-rule control
has no dispatcher, and the context carries `ProcessId` 0 with `ProcessName` set to the rule's target
or `Manual Run`.

Synector runs elevated by default (`--no-elevate` opts out). Elevation enables kernel ETW process
tracing, UIPI-safe input simulation into elevated applications, and silent highest-privilege logon
autostart through Task Scheduler. The process decides by its token's **integrity level**, not by the
UAC elevation flag: Windows 11 with Administrator protection can hand a "highest available" scheduled
task a full token at Medium integrity, which reports as elevated yet holds no administrator rights.
The autostart task therefore asks for the **least-privilege** run level while that mode is on
(`autorun::desired_task_run_level`, switch `TypeOfAdminApprovalMode`) and for the highest level on a
classic UAC system, and an unelevated start relaunches itself through `runas` with the one-shot
`--elevation-retry` marker; a launch carrying that marker never elevates again. A task left at the
old level by an earlier version is repaired by the first start that holds administrator rights, and
one that cannot be repaired yet logs a warning. The GUI forwards `--no-elevate` to the daemon it
spawns.

`src/app/` (entered from `src/main.rs`) dispatches in a fixed order: standalone overlay windows →
runtime argument validation → `--help` → pending-update evaluation → update-file cleanup →
`--status`/`--run-rule` → self-elevation → daemon or GUI. Overlay windows are separate processes and
stay on the fast path: they never touch update files or single-instance mutexes. The rule-authoring
CLI is a different executable and never enters this dispatch.

Daemon liveness is the named-pipe ping (`IpcClient::is_daemon_running()`), not a single-instance
mutex probe: a mutex only shows that some process holds the name, while the pipe shows that the
daemon answers. A daemon whose tray cannot be created runs headless but still shuts down in order:
On App Close rules stop the engine, running overlays are closed so their fade-out plays, and only
then are runtime counters and overlay positions flushed.

## GUI design system

Every colour and geometry value comes from one token layer, `crates/ui/src/theme.rs` (facade over
`crates/ui/src/theme/`): `tokens` owns the dark and light palettes and the resolved value a view reads,
`metrics` the geometry, density and stroke table, `style` the egui `Visuals`, `motion` the platform
motion permission, `paint` the shared painting helpers and `fonts` the bundled type stacks.

The palette is the only user-facing axis: a view asks for a role (`t.sunken`), a helper
(`t.hairline()`) or a metric (`t.metrics().card_radius`) instead of branching on it. One geometry
table renders in both palettes, lifting tinted translucent surfaces off a quiet page wash so every
role stays readable in the dark and the light one. A user accent re-tints `Palette::accent` and
derives a readable `accent_ink`; it applies at once instead of fading, because a fade would chase
the colour picker's drag. The accent row offers standard swatches plus one custom swatch painted
with the accent on screen: clicking it opens the shared inline picker, and selecting a standard
swatch replaces the accent and closes the picker. The first standard swatch is the palette's own
accent, selected while no override is stored, and choosing it after a custom colour clears the
override — the row therefore needs no separate custom or reset button.

Windows decides the interface language once, and the palette continuously if asked to: the first
launch adopts the Windows UI language and persists it, and the *Follow Windows* tile in the theme row
re-reads the Windows light/dark setting at most once a second without a restart. A missing or
unreadable value keeps the configured theme, and automatic switching raises no toast and writes
nothing to disk.

Motion has two owners: the metrics set the durations and `theme::motion` asks Windows whether
client-area animations are enabled (`SPI_GETCLIENTAREAANIMATION`). When the system says no, every
duration collapses to zero and no transition schedules a repaint. Components animate user-triggered
state only, never decoration. A palette change cross-fades the colour roles, and the window backdrop
is painted once behind every panel.

A convention test, `views_never_pick_a_literal_frame_radius`, walks `crates/ui/src/views/**` and fails if
a `Frame` carries a literal corner radius instead of a metrics helper.

## Window shell, dialogs and global search

The main window has no navigation tabs: the rules list is the only page, and the header owns the one
rules search field, centered between the wordmark and the window caption buttons together with the
three dialog glyphs beside it, so the whole middle block sits on the window center. Every other search
field reuses the same outlined chrome, with widths and heights per call site. The analytics, settings
and About surfaces are dialogs opened from three glyph buttons right of the field; the rules-list
toolbar opens the share and manage dialogs. The share dialog keeps its export/import page switch and
the rules/library scope in the modal header's leading cluster, so its body is content only. The manage
dialog keeps just its title in the header and owns its controls in the footer: the global rules pause,
the switch action for the selected rules and the bulk deletion. Every dialog joins
`GuiState::is_modal_open()` on open, surrenders the search focus and uses the shared `Modal`
open/close transition: the card keeps its final layout and animates as one layer (a whole-pixel
lift plus a whole-layer fade covering the surface, the shadow and every widget; the layer is never
scaled, because scaling resamples one-pixel hairlines), opening with a cubic-out settle and
closing with an in-out fade, so contents never reflow or pop out at the end of a close.
Every dialog title wears the window wordmark's display face, and each library dialog leads its
title with the glyph of its kind (actions, triggers, conditions or overlay elements).
Each open gets a fresh layer generation, so scroll offsets, widget state and open popups never
survive a reopen; the animation id stays stable.

There is no status bar: the content runs to the window bottom, and the update state lives in the
header. A fourth glyph appears only while a release is waiting or downloading — an accent dot marks
the former, the percentage and a thin progress bar the latter — and both states open the
release-notes dialog, which owns the install and the GitHub links.

The About dialog renders the known update state without touching the network when it opens. The
version line carries one clickable span: it names a known release and hands over to the release-notes
dialog, or reads **Check for updates** and starts the manual check (showing **Checking for updates…**
while it runs). That check needs no daemon and ignores the automatic-check preference, so the dialog
keeps working offline and a user who disabled automatic checks can still check. A release the check
finds is named on the version line and advertised to the daemon, so the header indicator follows from
the same state. The dialog's resources block ends with the local **Data & Configuration** row, which
opens the data directory in File Explorer and is the block's only non-link row.

Typing a query opens the global search overlay instead of a plain dropdown: a scrim `Area` covers
everything below the header while a results panel groups matches by the surface that can consume
them — rules, settings, the activity log, actions, triggers, conditions, overlay presets and macro
presets. Applying a group keeps the query in the header for rules and transfers it into the target's
own search field for every other surface. The overlay is not a `Modal`, so the header stays visible
and editable; Escape closes the results first, then clears the query.

Confirmations and failures are one toast stack at the bottom centre. `crates/ui/src/state/toasts.rs` owns
the bounded list and the timing, `crates/ui/src/views/toast.rs` lays it out and paints it: a new message
appears below the older ones and the newest three stay, each with its own three-second countdown,
while a repeated message restarts its toast instead of stacking a duplicate. The stack hangs off the
window bottom, so the newest toast keeps its slot when an older one leaves; at rest the cards overlap
slightly, and hovering the stack spreads them to full spacing with a short transition and pauses every
countdown. A click anywhere on a card dismisses it through the same exit as the auto-hide. The card is monochrome glass
in both palettes on purpose and takes only its corner radius from the popup metric, its
elevation from the metrics' shadow and its reveal duration from the metrics' toast motion; with
client-area animations disabled the toast appears and leaves instantly, and the hover spread is
immediate.

The analytics dashboard reads daemon-owned data. `crates/daemon/src/analytics.rs` keeps a rolling 24-hour
window bucketed by local wall-clock hour, per-source and per-rule counts, and the last two minutes of
CPU/RAM samples; the one-second flush loop also samples the daemon's own CPU share, working set and
disk throughput (`DaemonUsage`) outside the engine lock. Network and GPU are deliberately absent
because Windows exposes no cheap per-process counter for either. The GUI polls one narrow
`GetAnalytics` request only while its dialog is open, and the charts in
`crates/ui/src/components/charts.rs` paint from token roles, so there is no plotting dependency.

## Data flow

1. The GUI reads state over IPC and holds an editable draft with undo/redo history.
2. Mutations are queued to one IPC worker thread and sent as `IpcRequest` values; the daemon
   validates them, applies them to its in-memory `AppConfig` aggregate and persists only the
   affected config section. The draft is discarded only after the daemon confirms the mutation; a
   rejected or failed mutation keeps it open and reports the error. Every other GUI round-trip goes
   through the same worker, so the render loop never blocks on the named pipe. A step test is the
   one exception: it executes an action inline on the daemon and may run for minutes, so it gets its
   own thread instead of serializing the state poll behind it. While it runs its Play button becomes
   Stop, and `StopTestStep` aborts it exactly like `StopRuleExecution` aborts a Test Run.
3. The daemon executes rules and streams status, telemetry and execution snapshots back, so the GUI
   reflects engine state without owning it. A sustained daemon outage is logged and shown as an
   offline toast, and the window stays open with unsaved drafts intact.
4. Overlay windows are separate GPU-accelerated processes supervised by the daemon; the GUI only
   edits their definitions.

IPC round-trips are bounded: a client call gets 5 s (750 ms for the liveness ping), a busy pipe is
retried, and a timed-out call cancels and joins its blocked worker so handles cannot accumulate.
During GUI exit the round-trips share a 1.5 s budget with window geometry persisted first. Only
`Unavailable` (the pipe does not exist) proves the daemon offline; `Busy` and `Timeout` do not, so a
slow daemon never triggers an offline fallback. Frames are capped at 16 MiB in both directions, and
the daemon replaces an oversized response with a small `Error` response.

## Configuration storage

The configuration is split into four independent, versioned JSON files in
`%LOCALAPPDATA%\Synector\` (relocatable through `SYNECTOR_CONFIG_DIR`). The sections and their
contents are listed in [README.md#configuration](../README.md#configuration); this section covers
how they are written. `AppConfig` exists only in memory: it is assembled from the sections on load
and exchanged over IPC, never written as one document.

Every write goes through a temporary file that is flushed and renamed over the target, so a crash
mid-write cannot truncate user data. Every section carries a schema version: an older file is
upgraded in memory and stamped with `CONFIG_VERSION` on its next save, while a file written by a
newer build is read as-is and never overwritten — the refusal is logged and returned as a save
error. A section that fails to parse is moved aside as `<name>.corrupt-<timestamp>` before defaults
take over; if it cannot be moved aside, writes to that section are refused until it is repaired by
hand. First-run materialization creates only the missing section files, so an existing
`runtime.json` keeps its counters, and the first run also adopts the Windows UI language before
`settings.json` is written.

Rule-level strictness is separate from section parsing. `rules.json` entries are checked with
`validate_rule_keys` before deserialization, so a rule carrying an unknown key is logged with its id
and keys and skipped while the rest of the file loads; each rule then runs through the same
per-rule validator as the GUI Save and CLI apply paths, so a rule with invalid values is skipped on
its own. `--rules-apply` and share import reject such input instead of skipping it. There is no
migration shim: a rule that still carries a removed field must be updated.

The daemon is the only writer while it is reachable. The GUI sends section-scoped requests
(`SaveSettings`, `SaveRule`, `ReorderRules`, `ResetRule`, `SaveOverlay`, ...), so the two processes
cannot race on a read-modify-write of the same file. The rule, overlay-library and runtime-counter
fallbacks run only after a failed liveness probe, and a reachable daemon that rejects a request is
reported instead of being bypassed. `--rules-sync` is a single `SyncRules` request that replaces the
rule set, persists once and reloads hotkeys once. An offline share import commits `library.json`
before `rules.json`, so imported rules never reference a missing preset or overlay.

Hot sections are read through a process-local cache (`settings.json`, `library.json`) validated
against the file's size and modification time, so an externally written file is picked up
immediately. Runtime counters, overlay drag positions and main-window geometry are written
coalesced, so a fast-firing rule, a dragged HUD or a resized window does not turn every event into a
disk write. Under `cfg(test)` the config directory is an isolated per-process temporary directory.

## Event sources and polling

Windows does not expose every event as a push notification. The watcher subscribes to kernel ETW
process lifecycle events when elevated; if tracing cannot start or the realtime trace thread exits,
it degrades to adaptive Toolhelp32 snapshot polling. The ETW callback only queues `(pid, event)`;
names are resolved on the daemon thread, so protected/PPL processes produce the same events as
polling. Both paths feed the same trigger surface, so a rule never depends on which one is active.

- **Push/event sources:** kernel ETW process records, Win32 named-pipe IPC, the local webhook server
  (`127.0.0.1:48123`), low-level keyboard/mouse hooks during macro recording, Raw Input camera
  deltas, `WM_POWERBROADCAST` for sleep/resume and display state, and `WM_DEVICECHANGE` for
  plug-and-play devices. The webhook server only listens while at least one enabled rule uses the
  `webhook` trigger.
- **Polling sources:** Toolhelp32 snapshots when ETW is unavailable, foreground-window detection,
  the file watcher, resource thresholds, session lock, AC/battery power, user idle/active, network
  state and system telemetry. Polling loops back off when no rule uses the corresponding trigger;
  the system trigger's idle event uses a fixed five-minute threshold, while the `event` condition
  keeps a rule-authored `idle_duration_sec`.
- **Global hotkeys:** `hotkeys.rs` polls `GetAsyncKeyState` for the registered combinations and
  blocks with no periodic wake-up when there are none. That is what allows mouse-button
  combinations and hold/repeat modes to share one code path.

### System notification window

`system_events.rs` starts a dedicated hidden top-level window that registers
`RegisterPowerSettingNotification` for console display state and `RegisterDeviceNotificationW` for
all device interface classes. Notifications are pushed to a bounded queue and wake the daemon loop
through a Tokio `Notify`, so a sleep trigger can start its pipeline before Windows suspends the
machine. The module also exposes the state used by preconditions: sleeping/awake, display on/off and
whether a tracked device is connected. Device conditions stay false until Windows has delivered at
least one plug-and-play notification, which avoids firing a "device disconnected" rule at startup.

## Rule engine

A rule carries a list of trigger entries, preconditions, one ordered action pipeline, and cooldown and
quota limits. Any entry starts the same pipeline — the entries are alternatives — and an empty list is
an on-demand rule. `crates/daemon/src/engine.rs` is the `DaemonEngine` facade: it schedules triggered runs,
evaluates conditions, enforces quotas and cooldowns, tracks active executions and reports analytics.
The implementation is split by owner under `crates/daemon/src/engine/`: `scheduler` owns admission and tick
throttling, `quota` the counter semantics, `executions` active pipelines and owned
processes/overlays, `pipeline` the step loop and the single launch machinery, `triggers` the
process/window/schedule/resource/system intake, `projector` the read-only `DaemonState` snapshot
the IPC layer serializes, `state` the log buffer and section persistence, `ipc` the request
dispatcher, `offline` the `--run-rule` fallback, `update` the updater display state, `rule_call` the
rule-control dispatcher and `activity` the rule-activity registry.

`DaemonEngine::trigger(rule, fired, origin, context_name, pid, extra_ctx)` is the only pipeline entry
point: every caller states the `ExecutionOrigin` explicitly and passes the index of the trigger entry
that fired (`None` for an on-demand run, a rule call or a test). The fired entry selects the run's
analytics source and the scheduler clock the run stamps; it never changes quota or cooldown, which
stay rule-wide. Condition evaluation and process/window/device matching live in
`crates/daemon/src/conditions.rs`, which the action handlers call directly. `Rule::visit_actions` is the one
read-only action-tree traversal used by the engine, sharing, validation and the GUI.

- **Cooldown:** minimum time between two triggered runs, seeded from `last_executed_at` so a restart
  does not clear a running cooldown. A run the user starts directly bypasses it. The clock is
  rule-wide: every trigger entry shares one cooldown window.
- **Per-entry clocks:** schedule admission (interval clock, the once-per-day/month guard, the
  one-shot consumption, the retry throttle) and `single_instance` process tracking are keyed by the
  rule id plus the entry's position, and the entry's state is dropped when the saved trigger list
  changes — a clock never migrates to an entry that replaced it.
- **Lifetime quota:** `max_executions` without `quota_period`. When it is reached the rule is paused
  and can be re-enabled with `--rules-reset` or the GUI reset action.
- **Periodic quota:** `quota_period` keeps the rule enabled and skips executions until the counter
  rolls over; the reset points are documented in
  [RULE_AUTHORING.md#quotas](RULE_AUTHORING.md#quotas).
- **Runtime counters:** `execution_count`, `last_executed_at` and the quota window anchor live in
  `runtime.json`, are zeroed in `rules.json`, and are preserved across ordinary rule updates; a
  changed `quota_period` or a newly enabled limit starts a fresh counter.
- **Global pause:** `IpcRequest::SetRulesPaused` flips a runtime-only `DaemonEngine::rules_paused`
  mirrored as `DaemonState::rules_paused`. While it is set, `trigger` skips the trigger-driven
  origins (schedule, system event, webhook, hotkey, process) with a log line; manual/test runs and
  the rule calls they issue still execute. It is not persisted, so a daemon restart resumes
  trigger-driven execution.

Pipelines support waits, inline checks and branching: `Action::Wait` delays by timer or by a system
condition with a timeout and an abort-or-continue policy; `Action::Check` halts the remaining steps
cleanly when its criteria are unmet; `Action::IfElse` runs the Then, Else If or Else list. Toggle
actions include the firewall toggle, window `ToggleMinimizeRestore` and `ToggleShowHide`.

`Trigger::GlobalHotkey` supports plain toggle mode, `hold_mode: true` and `repeat_while_held: true`,
and every iteration goes through the normal quota check. Infinite macros
(`Action::Macro { infinite: true }`) are rejected by the CLI validator unless the rule has at least one trigger and
every trigger is a global hotkey, because another entry offers no manual cancellation path. Schedule entries
are admitted by the scheduler rather than by scanning every rule on each tick, and a one-shot
schedule is consumed only when its run actually starts. Daily, Monthly and OneShot schedules accept
`exact_time`: the default keeps the catch-up behaviour (a rule started or woken after its moment runs
on the next tick), while the exact mode only runs inside a two-second window after the target and
otherwise skips the occurrence — a missed OneShot is disabled and logged, a Daily waits for its next
day and a Monthly for its next month, and nothing is stamped or counted for the skipped run.

Action handlers are asynchronous, one module per family under `crates/daemon/src/actions/`, dispatched
by an exhaustive match so a new `Action` variant cannot silently no-op. Helper subprocesses run
through the one bounded runner in `crates/platform/src/command.rs` on a blocking thread that caps
captured output at 64 KiB per stream. PowerShell/Batch scripts and the Lua `syn.run_cmd` bridge run
through the runner's tracked variant: each execution owns a Windows Job Object, so stopping the
execution terminates every descendant whatever its name or executable. A script action has no
wall-clock deadline of its own (`run_command_unbounded_tracked`): it ends when the script exits or
when the execution is stopped, because only the author knows how long a backup takes. Every pipeline
injects its execution's `CommandCancellation`, and the run's `ExecGuard` cancels it on drop, so a rule
stop, a HoldStop, a `StopTestStep` and the abort a new user run performs all kill a running script's
tree. A process that leaves the tree by design (UAC elevation through AppInfo, Task Scheduler) is
outside the job, a failed job assignment falls back to `taskkill /T`, and the job is not kill-on-close,
so a script that starts a background program and exits leaves that program running. The budgets are
600 s for archive helpers and 120 s for an elevation prompt. Outbound `http_webhook` actions use the
process-wide `reqwest` client and send configured headers as request headers, never through a shell;
a non-2xx response fails the step.

### Rule-to-rule control

`Action::RuleControl` runs inside the calling pipeline's task and cannot reach the engine, which
lives behind the daemon's mutex. The daemon installs a dispatcher (`crates/daemon/src/engine/rule_call.rs`):
the action submits a `call` or `stop` request and awaits the reply, and a waiting call is resolved
outside the engine lock so a long pipeline never freezes the daemon. Every execution records the
call chain that created it, which is how direct self-calls and cycles are rejected before the target
starts and how nesting stops at eight rules. A `wait: true` call is signalled by the called
pipeline's execution guard, so a normal finish, an abort and a `stop` all release the caller. `stop`
aborts the target's active executions and releases their resources without touching `is_enabled`,
which separates it from the user-facing Stop button that also disables the rule. Executions are
identified by one process-wide monotonic id.

### Rule activity conditions

`RuleCondition::RuleRunning`, `WaitCondition::RuleStarted` and `WaitCondition::RuleStopped` observe
another rule instead of the machine. The engine publishes every pipeline start and finish into
`crates/daemon/src/engine/activity.rs`, a process-wide map guarded by a short lock: a start is recorded
where the pipeline task is created, and the finish sits in the same execution guard that reports the
completion event, so a normal finish, an abort, a user stop and a `rule_control stop` all decrement
the counter through one path. Readers take that lock directly and never touch the engine mutex, so a
condition cannot freeze the daemon or deadlock against the pipeline it observes.

`active` counts the pipelines of the rule running right now and `owned` the live processes and
overlay shows a run still owns; a rule whose pipeline ended but still owns a resource reports
running. Waits poll the snapshot every 100 ms, and `RuleStarted` remembers the rule's `starts`
counter when the wait begins, so a start that already finished between two polls still satisfies it.

## Resource lifetimes (owned processes and overlays)

`start_process` and `overlay` actions carry a `ResourceLifetime`: `detach` (the default) leaves the
process or overlay alone, `until_run_end` releases it when the run that created it ends, and
`until_trigger_process_exit` keeps it alive until the triggering process exits. Only a process-start
run with a live pid can use the host lifetime (the validator therefore requires every trigger entry
to be a process-start trigger); a rule call or test run without a primary process downgrades it to
`until_run_end` rather than leaking the resource.

The engine captures the spawned PID and the generation of the overlay show it put on screen. Teardown
kills that exact PID tree and hides the overlay only while the recorded generation is still the
active show, so a later show by another run is never hidden by an earlier cleanup. Every overlay show
is recorded for rule-stop cleanup, including a detached one; only a non-detached resource counts as
a live resource. `until_run_end` teardown runs on every pipeline ending, a user run first releases
the rule's previous non-detached resources, and a stop, abort or removal releases all of them. The
process loop prunes resources that disappeared on their own and updates the activity counter, so a
stale companion cannot keep a rule looking running.

Process trigger entries choose the lifecycle event that fires their pipeline with `event`: `started`
(the default) or `exited`. Every entry runs the same ordered pipeline through the ordinary trigger
path, so preconditions, cooldown, quota and analytics apply to either one. `single_instance` is
tracked per entry: it fires that entry's start pipeline only for the first matching instance and its
exit pipeline only when the last tracked instance has exited, deferring host-lifetime cleanup until
then. A rule call or a test run without a primary process has no host to wait for, so its
host-lifetime resources are released with the run.

## Input simulation and Macro Studio

Keyboard and mouse events go through Win32 `SendInput`. Games and DirectInput consumers read
low-level scan codes and ignore virtual keys, so every simulated key carries a hardware scan code
from `MapVirtualKeyW(vk, MAPVK_VK_TO_VSC)` with `KEYEVENTF_SCANCODE`, and extended keys also set
`KEYEVENTF_EXTENDEDKEY`. Polled game engines sample input once per frame, so presses stay down for at
least 30–35 ms. Volume and media keys use the same path.

Macro Studio records low-level keyboard and mouse hooks (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) while a
recording is active, groups events into a timeline and replays them with humanized jitter. The hook,
the polling fallback and the GUI capture path report the same physical transition, so a lock-free
per-key gate admits it once; a recorded tap is stretched to a 35 ms minimum hold, and stopping closes
every still-held key and mouse button. Relative mouse movement (`MouseCoordMode::Relative`) is
captured through Raw Input and replayed as short delta pulses. Named presets are saved and deleted
through the daemon; the modal writes `library.json` directly only after a failed liveness probe.

## Overlay Studio

Overlays are borderless, GPU-accelerated windows rendered by a dedicated process
(`--overlay-window <id>`), positioned by the daemon's supervisor across monitors with DPI and
orientation awareness, and assigned to a kill-on-close Job Object so they cannot outlive the daemon.
Optional `WDA_EXCLUDEFROMCAPTURE` keeps them out of screen capture. `SetText` and
`syn.overlay_set_text` publish a label through an atomically replaced file that the overlay polls, so
text updates repaint without restarting the process. Positions reported while the overlay is dragged
are coalesced and sent to the daemon by a worker, so the window procedure never blocks on IPC.

The studio itself is a WYSIWYG editor: multi-monitor artboard, snap-to-grid, pan/zoom, element
catalog, undo/redo, and interactive controls (buttons, toggles, sliders) bound to actions, volume,
opacity and live telemetry. The canvas is a non-interactive preview — it paints the real element
widgets but never forwards live pointer input, so an editor click cannot execute an element's
`on_click` rule. Every inspector property edit is one undo step, and elements are clamped to the card
only when the card or element geometry changes. Calibration is started from the studio and makes the
overlay draggable; saving a preset always creates a new id, and built-in presets are never replaced.

Timers run in the overlay process: a stopwatch adds and a countdown subtracts the real frame delta,
so a paused or minimized process catches up instead of drifting; clock and uptime are display-only. A
countdown reaching zero runs its `on_finish` action once per completed run, and a reset re-arms it.
Element click actions that need the daemon are queued to a worker instead of running on the render
thread. A `WindowRelative` overlay caches its target window handle, re-resolves it when it stops
being trackable, and converts the target's physical rectangle with the target monitor's DPI.

Media widgets show the current title and artist, an equalizer and transport controls. A progress bar
and a seek control are not rendered: playback position needs a Windows media-session (GSMTC)
integration that does not exist yet, and an always-zero bar with a dead seek knob would be fake UI.

## Sharing and backup

`crates/core/src/sharing/` turns rules into `SYN1:` text codes: the JSON payload is Brotli-compressed with a
versioned custom dictionary, prefixed with an 8-byte SHA-256 checksum and Base64URL-encoded. A code
bundles the macro presets and overlays its rules reference, so the recipient gets a working rule set:
presets and overlays whose id exists locally with different content are re-identified, a
content-equal entry is reused, duplicate rules are skipped, colliding rule ids get a fresh id, and
bundled overlay button and toggle targets are re-pointed at the final imported rule ids. A target
that neither the code nor the local rules provide is reported as a warning.

Runtime counters never travel, and overlay image and button icon paths are sender-local, so they are
dropped with a notice. A rule's custom icon is inline data (`custom_icon`, a base64 PNG capped at
64×64 pixels and 12 KB), so a config copy and an exported rules file keep it; a share export drops
it by default and carries it only when the caller sets `ShareExportOptions::include_icons`
(`--with-icons` or the **Include rule icons** switch), because one icon multiplies the code size.
`auto_process_icon` rewrites that inline icon from the triggered process and skips the write when
the encoded pixels are unchanged. A truncated or altered code fails the checksum instead of decoding
to garbage, and the comparison accumulates every differing byte. Decoding is bounded (4 MiB of code,
8 MiB of decompressed payload, 500 rules, 500 overlays and 500 presets), so a hostile code cannot
exhaust memory. Export compresses on a worker thread and copies the code to the clipboard or writes
it to a chosen file; import is one daemon-owned `ImportShare` request that applies rules plus
library entries and creates the rules disabled by default.

`crates/core/src/sharing/files.rs` is the one file layer behind the CLI and the share dialog: it renders the
payload as raw rules JSON (the `--rules-export` shape), as package JSON or as a `SYN1:` code, builds
library-only packages from selected presets, and detects an import by content instead of by
extension. Raw rules are wrapped into a rules-only package and take the same import path as a code,
so the daemon still validates and merges them; a package written by a newer payload version is
refused. The GUI dialog (`crates/ui/src/views/share_modal.rs`) picks the rules or the library entries
individually, scrolls its own page, and stages the parsed import with its counts and warnings before
the user confirms; it shares the regular modal open/close transition.

## Installation forms and updates

Synector ships in two forms. The portable zip is `Synector.exe`, the console CLI
`Synector-cli.exe`, `LICENSE` and `THIRD_PARTY_NOTICES.md`; the installer (`installer/setup.iss`,
built only in CI) installs the same executables into `Program Files`, adds Start Menu and `App Paths`
integration and registers an uninstaller. The CLI is optional to extract: a portable copy that took
only `Synector.exe` runs the application and simply has no command-line rule authoring, because the
application itself does not accept the CLI spellings.

The daemon owns update work: it checks GitHub releases at startup and then every six hours while
automatic update checks are enabled, streams the download and verifies it against the SHA-256 digest
published by the GitHub API. The loop re-reads the preference on every pass, so turning automatic
checks off stops the requests and turning them on resumes them without a daemon restart; the release
already announced in a session is remembered, so a repeated check does not repeat the notification or
restart an automatic installation. The GUI also offers a manual check on the About version line; that
click bypasses the automatic-check preference, runs the platform request, and advertises a release it
finds back to the daemon, so the two tiers agree on the offered version; the daemon starts the silent
installation at once when automatic installation is enabled, instead of waiting for its next cycle.
An asset without a published digest is refused and the download deleted, so an update is never
applied unverified. Every release also publishes
`SHA256SUMS.txt` for manual verification. A portable copy replaces its own executable in place: the
daemon renames the running image to `<exe>.old` and moves the staged build into its place, then
starts the new build with `--wait-for-pid <pid>` and exits. The handshake keeps the fresh process
quiet until the previous one has released the single-instance guard and the named pipe, and it needs
no helper executable or script — the swap and the relaunch are two operations of the running daemon.
The application and the CLI are one build: when the copy has `Synector-cli.exe`, the updater swaps the
CLI first and the application second, keeps both previous images as `<name>.old`, and restores both
when the application swap or launch fails, or when the new build later rolls back. A copy without the
CLI is updated without creating it, and the next start-up retires both old images once the new build
confirms itself.
A failed rename reports the reason and leaves the installation untouched; a failed relaunch restores
the previous executable. An installed copy downloads the release's setup and starts it silently with
`/VERYSILENT /UpdateMode=gui|daemon`, letting the installer replace files, refresh the uninstaller
metadata and restart Synector. The restart keeps the daemon-only or GUI state that was active before.
Progress and status surface through the tray menu and overlay notifications, and optional
auto-install is a setting.

Before either path launches what it downloaded, the package is hashed again from a handle that
denies writes and deletes, and the handle is held until the launch has happened: the digest checked
at download time is re-checked against the exact bytes Windows is about to map.

Replacing the files proves only that the update was written. The updater therefore leaves a marker
(`update.pending.json` in the configuration directory) naming the installed version and the install
mode; the daemon clears it after twenty seconds of uptime, and a start that finds a marker from an
earlier attempt treats the update as failed. A portable copy restores `<exe>.old` (moving the failed
image to `<exe>.failed`, which the next start-up deletes) and restarts the previous build; an
installed copy cannot replace its own files, so it reports the failure through the interface and
keeps running. The marker is removed before a rollback, so a broken build cannot loop. The GUI shows
the outcome once, from a one-shot notice the failing start leaves behind.

The installer closes running instances before replacing files. A normal close comes before the
forced one, so the daemon can flush its runtime counters. On uninstall the installer removes the
autostart task and the application files while keeping the user configuration directory.

## Rules: organization and editing

Rules carry custom colored tags, multi-select tag filters (a rule must carry every selected tag),
and multi-mode sorting (manual/default, name ascending or descending, trigger type, action count,
status). In default sort order with no tag filter and no active search, cards are reordered by drag
handle and the new order is persisted through IPC; filtered, searched or sorted modes disable
reordering with an explanatory tooltip.

Inside the editor, trigger entries, pre-conditions and pipeline steps share one card voice: the type
glyph and its name, both in the accent the same entry's catalog card uses, with no per-kind index
label. Each of those lists reorders by its drag handle with the same drop indicator as the action
pipeline, including the conditions and steps of an If/Else branch. Trigger entries are alternatives
and render as a plain stack with no connector between cards; pre-conditions keep their AND/OR
operator row.

The four editor sections are disclosures: clicking a heading collapses the body below, and the
station rail in the editor footer glides to a section (expanding it first, and collapsing to an
instant jump when Windows animations are off) while the active station follows the section at the
top of the scroll. Each rule's collapsed set is remembered for the session; the active station is
working state. Neither reaches a rule or the configuration.

The GUI keeps an undo/redo draft per edited rule and per overlay definition (up to 50 snapshots)
through one bounded-history implementation (`crates/ui/src/state/undo.rs`). An edit gesture is one undo
step — a drag or a slider commits the pre-gesture state once instead of one snapshot per frame. The
expanded Script Modal is the exception: it is a text surface and keeps its own bounded history of the
script text, owning Ctrl+Z / Ctrl+Y while it is open, so one undo in the dialog does not revert
unrelated rule fields. Opening a rule renders its stored values and writes no defaults into the draft
outside real widget interaction. Save runs the same structural validator as the CLI before it sends
anything; the errors are listed in the inspector and the editor stays open, and the daemon validates
again when it applies the mutation.

## Logging and localization

Every user-visible string lives in the `Strings` catalog (`crates/core/src/i18n/strings.rs`, `crates/core/src/i18n/en.rs`,
`crates/core/src/i18n/ru.rs`). The About dialog is fully catalog-backed and is the only in-app
documentation entry: its version line names a known newer release, and its resources block links to
the published documentation, GitHub, releases and the issue tracker and opens the data and
configuration folder, while the long-form manual stays in `docs/` and on the project site. Do not
grow the dialog into a second in-app manual; a second copy drifts from the owning documents.

Diagnostics go through `crate::logging` into daily files under `%LOCALAPPDATA%\Synector\logs\`; the
level comes from `SYNECTOR_LOG` (`off|error|warn|info|debug|trace`, default `info`), and `off` is the
only switch that stops file logging. Records are buffered and written in batches (8 KiB or one
second), while `ERROR` and `WARN` records flush at once so a failure or a panic reaches the file
before an abrupt exit; a graceful daemon or GUI shutdown drains the buffer. Log identifiers and
outcomes only — never script bodies, webhook payloads, rule JSON or other user secrets; action errors
that may embed script output go through the engine's `SensitiveLog` event. Every batch write and
compaction is serialized across processes with a named mutex, so the daemon, the GUI and a CLI command
cannot interleave a write, and the mutex is taken once per batch instead of once per record.
