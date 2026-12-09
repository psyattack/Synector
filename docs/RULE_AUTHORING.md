# Rule authoring from the command line

Synector rules are plain JSON files. The CLI validates, applies, exports, shares and maintains them
without opening the GUI. While the daemon is running changes go through IPC and take effect
immediately; when it is not, the same operation is written to
`%LOCALAPPDATA%\Synector\rules.json` (and `runtime.json` where counters change) and applied on the
next daemon start.

Related documents: [documentation map](README.md) · [rule examples](EXAMPLES.md) ·
[Lua scripting](SCRIPTING.md) · [architecture](ARCHITECTURE.md#rule-engine).

## Commands

| Command | Description |
|---|---|
| `--rules-validate <file\|->` | Parse and validate a rule file; no changes are made |
| `--rules-apply <file\|->` | Create or update rules from a file (upsert by `id`) |
| `--rules-sync <file\|->` | Make the configured rules match the file exactly (upsert + delete missing) |
| `--rules-list [--json]` | List rules with state, execution counter and triggers |
| `--rules-export [<file>]` | Export all rules as JSON to stdout or a file |
| `--rules-delete <id>` | Delete one rule |
| `--rules-enable <id>`, `--rules-disable <id>` | Toggle one rule |
| `--rules-reset <id>` | Clear `execution_count`/`last_executed_at`/quota anchor and re-enable |
| `--rules-share [<id>]` | Print a `SYN1:` share code for one rule (id or name) or all rules |
| `--share-export [<file>]` | Export all rules and the library entries they reference as a share package |
| `--library-export [<file>]` | Export the library (all presets, or the `--presets` ids) as a share package |
| `--rules-import-share <code\|file\|->` | Import automations from a code or an exchange file |
| `--rules-example` | Print an example rule file |
| `--rules-schema` | Print the draft-07 JSON Schema for one rule object |
| `--rules-reference` | Print a human-readable catalogue of triggers/actions/conditions |
| `--rules-template <trigger>[:<action>]` | Print a ready-to-edit rule skeleton |
| `--help` | Print the command reference |

Flags:

- `--json` switches most commands (validate/apply/sync/list/export/share/share-export/
  library-export/import-share/delete/enable/disable/reset) to machine-readable output.
- `--dry-run` previews `--rules-apply` and `--rules-sync` without writing anything.
- `--enable-imported` makes `--rules-import-share` enable the imported rules. Without it, imported
  rules are created disabled.
- `--code` makes `--share-export` and `--library-export` write a `SYN1:` code instead of package JSON.
- `--with-icons` makes `--rules-share` and `--share-export` carry each rule's inline icon. Share
  exports drop icons by default: an icon is cosmetic and a 48×48 PNG adds several kilobytes even
  after Brotli, so a code can grow by an order of magnitude. `--rules-export` and the config
  directory keep icons either way.
- `--presets <id,id,...>` limits `--library-export` to the named overlay and macro preset ids; an
  unknown id is an error, and without the flag the whole library is exported.
- A path of `-` reads the rule file or share code from stdin.

### Exchange files

The CLI and the GUI share one file layer (`crates/core/src/sharing/files.rs`). Three shapes are accepted:

- a `SYN1:` code, the compact clipboard form;
- a share package JSON (`version`, `app_version`, `created_at`, `rules`, `overlays`,
  `macro_presets`), which is what `--share-export` and `--library-export` write;
- raw rules JSON (an array, one rule object or `{"rules": [...]}`), the `--rules-export` shape.

Import never trusts an extension: `--rules-import-share` classifies the content. A code is decoded
with the usual checksum, a package is validated like a pasted code, raw rules are wrapped into a
rules-only package with the same share semantics (rules disabled unless `--enable-imported`,
duplicates skipped), and anything else is rejected as an unrecognized format. A package produced by a
newer `version` is refused. `--rules-apply` stays the separate upsert path for rule files.

Arguments are validated against the selected command: an unknown argument such as `--dry-runn`, two
command flags in one invocation or the same flag twice prints the command reference and exits with
code 2. Other process flags, including `--no-elevate`, are not valid together with a rule command,
and a misspelled `--rules-*` command is reported with the usage instead of being ignored.
`--run-rule <id>` is an application runtime command, not a rule-authoring one, and the CLI rejects it
like any other non-authoring argument.

## File format

A rule file is one rule object, an array of rules, or `{"rules": [...]}`. `id` is the upsert key and
must be unique and stable; `name` is required. The array and wrapper forms are file containers only —
`--rules-schema` describes a single rule object.

Runtime state is not part of the file format: the daemon keeps `execution_count`,
`last_executed_at` and the custom quota window anchor in `runtime.json`, writes those fields zeroed
in `rules.json`, and preserves the live values when an existing rule is updated. Counters included
in a rule file are therefore ignored.

`custom_icon` is the optional rule icon, stored inline as
`{"png": "<base64 PNG>", "name": "game.ico"}` so a rule file, an exported rules file and a copied
config directory carry the icon with the rule. `png` must be a PNG of at most 64×64 pixels and
12 KB decoded; `name` is the display name shown by the Rule Builder and is never a path. Share
codes and packages leave the icon out unless the export opts in (`--with-icons`, the **Include rule
icons** switch in the share dialog), because an icon multiplies the code size. There is no path
field: a rule that still carries the removed `custom_icon_path` is rejected like any other removed
key and the icon has to be picked again. With `auto_process_icon` the daemon captures the icon of
the triggered process and rewrites `custom_icon` when the pixels change, so a rule keeps up with
application updates; picking an icon manually turns that toggle off in the Rule Builder.

Keys are checked against the model before deserialization. An unknown key — a typo such as
`max_execution`, or a field removed from the format — is reported with its JSON path:
`--rules-validate`, `--rules-apply` and `--rules-import-share` reject the input, while the daemon
logs the rule id and keys and skips only that rule when it loads `rules.json`. Values are checked on
the same load with the per-rule validator the GUI Save and apply paths use: a rule with invalid
values (an out-of-range custom quota window, a wait outside 0..=86400 s, a malformed schedule) is
likewise skipped alone with its id and errors. There is no migration shim, so such a rule must be
updated.

Minimal example:

```json
{
  "id": "rule_open_notepad",
  "name": "Open Notepad",
  "triggers": [{ "$trigger_type": "hotkey", "key_combination": "CTRL+ALT+N" }],
  "actions": [
    { "$action_type": "start_process", "file_path": "C:\\Windows\\System32\\notepad.exe" }
  ]
}
```

A rule with a schedule trigger, a beep action and a three-run lifetime quota:

```json
{
  "id": "rule_beep_every_3s",
  "name": "Beep every 3 seconds",
  "triggers": [{ "$trigger_type": "schedule", "schedule_type": "interval", "interval_sec": 3 }],
  "actions": [
    { "$action_type": "play_sound", "play_beep": true, "beep_frequency": 1000, "beep_duration_ms": 200 }
  ],
  "max_executions": 3
}
```

`max_executions` without `quota_period` is a lifetime quota: when it is reached the engine disables
the rule automatically; `--rules-reset <id>` clears the counter and enables it again.

Two field details are easy to get wrong. `start_process.arguments` is split with the Windows
command-line rules (`CommandLineToArgvW`), so a path with spaces must stay quoted and an embedded
quote is escaped as `\"` or `\"\"`. Audio actions address endpoints by display name:
`audio_format.device_name` must match an active endpoint, and `default_device` requires the
AudioDeviceCmdlets PowerShell module — a missing module or device is an action error, not a silent
no-op.

## Triggers

`triggers` is an array of trigger entries. Any entry starts the same `actions` pipeline: the entries
are alternatives, never requirements to satisfy together, and there is no operator to combine them.
The rule's `conditions` are what adds an "only while ..." requirement, so "on hotkey, but only while
the game is focused" is one `hotkey` entry plus a `window_focused` condition.

- An omitted or empty `triggers` array is an on-demand rule: it runs from `--run-rule`, the GUI
  **TEST RUN** button or a `rule_control` call, and never by itself.
- The entry that fired decides the run's analytics source and the process tokens it sees
  (`ProcessName`, `ProcessId`): a hotkey entry supplies no process, a `process` entry supplies the
  launched or exited one.
- Cooldown, quota and `is_enabled` stay rule-wide: all entries share one policy, so a chatty entry
  can consume the window a deliberate one would have used.
- Entry order has no meaning and is not evaluated. Each scheduled entry keeps its own clock, so two
  `daily` entries at different times both fire on the same day.
- The manual **TEST RUN** emulates the first entry: an interval entry starts a recurring run, a
  process entry looks up a live process, and so on.

```json
{
  "id": "rule_game_session",
  "name": "Start the session",
  "triggers": [
    { "$trigger_type": "hotkey", "key_combination": "CTRL+ALT+S" },
    { "$trigger_type": "process", "process_name": "game.exe" },
    { "$trigger_type": "schedule", "schedule_type": "daily", "daily_time": "20:00:00" }
  ],
  "actions": [
    { "$action_type": "notification", "title": "Session", "message": "Opening the tools" }
  ]
}
```

Two checks span the whole list instead of one entry: an infinite macro requires **every** entry to be
a `hotkey` (otherwise another entry could start a macro the user cannot stop), and
`lifetime: "until_trigger_process_exit"` requires **every** entry to be a `process` trigger firing on
`started`. Two `webhook` entries of one rule may not resolve to the same endpoint.

## Process trigger events

A `process` trigger fires the rule's one action pipeline on the lifecycle event named by `event`:

- `"started"` (the default) — the target process launches;
- `"exited"` — the target process closes.

Both choices run the same ordered `actions` pipeline with the same pre-conditions, cooldown and
quota. `single_instance: true` fires the start event for the first matching instance and the exit
event for the last one. `start_process` and `overlay` actions take a `lifetime` that says how long
the process or overlay they create may live:

- `"detach"` (the default) — leave it running or on screen after the run. A detached process is not
  owned and is never stopped; a detached overlay still records its show, so stopping the rule hides
  that exact show (a later show by another rule is left alone);
- `"until_run_end"` — terminate the process or hide that overlay show when the run that created it
  ends, however it ends (finish, failure, abort or stop);
- `"until_trigger_process_exit"` — keep it until the process that triggered the rule exits. Only
  valid when every trigger of the rule is a process-start trigger with a live primary process; an
  exit-triggered or trigger-less rule cannot bind to a process that is already gone. A rule call,
  manual run or test run has no primary process, so the engine treats the value as `until_run_end`
  there.

Teardown targets the PID captured at spawn and the generation of the overlay show it started, so it
never touches an unrelated process or a newer overlay. A rule that reacts to the game closing:

```json
{
  "id": "rule_game_closed",
  "name": "Clean up after the game",
  "triggers": [{ "$trigger_type": "process", "process_name": "game.exe", "event": "exited" }],
  "actions": [
    { "$action_type": "notification", "title": "Game", "message": "Session ended" }
  ]
}
```

## Schedule timing

A `schedule` trigger of type `daily`, `monthly` or `one_shot` accepts an optional `exact_time`
boolean. It only applies to those three calendar types: `interval` counts from its last run and the
App start/shutdown events have no scheduled moment, so both ignore it. The scheduler ticks once a
second, so an occurrence is on time within two seconds of its target.

- `"exact_time": false` (the default) keeps the catch-up behaviour: the rule fires on the first tick
  after its time, even when the daemon starts or wakes later. A Daily rule at `09:00` started at
  `13:00` runs once at start-up, and a OneShot whose time is in the past runs on the next tick.
- `"exact_time": true` runs the rule only inside that two-second window. A missed Daily waits for
  its next configured day, a missed Monthly for its next month, and a missed OneShot is disabled and
  logged instead of firing; the skipped occurrence neither runs the pipeline nor consumes quota.

```json
{ "$trigger_type": "schedule", "schedule_type": "daily", "daily_time": "09:00:00", "exact_time": true }
```

## Quotas

A quota that resets on its own sets `quota_period`:

```json
{
  "id": "rule_ten_runs_per_day",
  "name": "Ten runs per day",
  "triggers": [{ "$trigger_type": "hotkey", "key_combination": "CTRL+ALT+D" }],
  "actions": [
    { "$action_type": "notification", "title": "Daily run", "message": "Quota unit consumed" }
  ],
  "max_executions": 10,
  "quota_period": "day"
}
```

| `quota_period` | Reset point |
|---|---|
| `"minute"`, `"hour"`, `"day"`, `"week"`, `"month"` | Calendar-aligned local time: the next minute, the next hour, midnight, Monday 00:00 (ISO week), the 1st at 00:00 |
| `{"custom": {"value": 90, "unit": "minutes"}}` | Fixed window of `value` `unit`s (`minutes`, `hours`, `days`, `weeks`, `months`); `value` must be between 1 and 100000. It starts with the rule's first execution and resets when the window ends. A `months` window is added as calendar months (e.g. first run on the 19th ends on the 19th; month-end days are clamped) |
| omitted | Lifetime quota |

A periodic quota never disables the rule: when the period is spent the engine skips executions until
the counter rolls over. `--rules-reset <id>` clears it immediately, and `--rules-list` shows the
progress plus the period, e.g. `exec 3/10 (daily)`.

Updating a rule preserves its counter unless the quota definition changes in a way that makes the old
counter meaningless:

- changing `quota_period` (adding, removing or replacing it) starts a fresh counting window and
  keeps `last_executed_at`, which schedule triggers use for deduplication;
- enabling `max_executions` where the rule previously had no limit also starts a fresh window;
- changing only the numeric limit (for example `10` → `20`) keeps the current counter and window
  anchor.

## Calling and stopping other rules

`rule_control` lets one rule drive another one. `operation` is required, `rule_id` names the target
and `wait` only matters for `call`:

```json
{
  "id": "rule_session_start",
  "name": "Start the session",
  "triggers": [{ "$trigger_type": "hotkey", "key_combination": "CTRL+ALT+S" }],
  "actions": [
    { "$action_type": "rule_control", "rule_id": "rule_game_mode", "operation": "call", "wait": true },
    { "$action_type": "notification", "title": "Session", "message": "Game mode ready" }
  ]
}
```

```json
{ "$action_type": "rule_control", "rule_id": "rule_game_mode", "operation": "stop" }
```

- `call` starts the target's pipeline as an ordinary execution. It consumes the target's quota and
  honours its cooldown, conditions and `is_enabled`; a target that is disabled, cooling down, out of
  quota or has unmet conditions is skipped with a log entry and the caller keeps going. A skipped
  call is not an error. Calling a rule that is already running starts a second, parallel execution,
  so `stop` first when a restart is what you mean.
- The called pipeline sees `ProcessName` as `Rule Call (from '<caller>')` and gets the `{CallerRule}`
  and `{CallerRuleId}` tokens described in [SCRIPTING.md](SCRIPTING.md#context-and-tokens).
- `wait: true` pauses the caller until the called pipeline ends or is stopped; `wait: false` (the
  default) continues immediately. A skipped, failed or stopped call never blocks the caller forever.
- `stop` aborts every active execution of the target: running pipelines are cancelled, the overlay
  shows that target made are hidden (only while they are still the active show), its owned processes
  are terminated and simulated input is released. The target stays enabled, so its own triggers keep
  working; nothing has to re-enable it. Stopping a rule that is not running is a logged no-op.
- Direct recursion and cycles are rejected before the target starts: a rule cannot call itself, and a
  call to a rule that is already in the call chain is refused. A chain may contain at most eight
  rules.
- A rule called by another rule is not a manual run: it does not release the target's
  `until_trigger_process_exit` resources when its pipeline ends.

Share codes carry only the rules you export. Overlay button and toggle targets inside a bundled
overlay are rewritten to the final imported rule ids, but `rule_control` actions and rule-activity
conditions are not, so export both rules together to keep those references intact.

### Observing rule activity

Wait and check steps can observe a rule instead of a system event:

```json
{ "$condition_type": "rule_running", "rule_id": "rule_game_mode", "must_be_running": false }
```

```json
{
  "$action_type": "wait",
  "mode": "until_condition",
  "condition": { "type": "rule_started", "rule_id": "rule_game_mode" },
  "timeout_sec": 30,
  "timeout_policy": "abort"
}
```

- `rule_running` is an ordinary condition: it works in `conditions`, `if_else` and `check`.
  `rule_started` and `rule_stopped` are wait conditions.
- "Running" means the target has an action pipeline executing right now **or** still owns a live
  process or overlay from a finished run — the same state a `rule_control` stop ends. A rule whose
  companion has already exited is pruned and reports stopped.
- Waits poll every 100 ms. `rule_started` also completes when the target started at any point since
  the wait began, even if it finished before the next poll; `rule_stopped` completes as soon as the
  target has no running pipeline and no live owned resource. `rule_stopped` passes immediately when
  the target has not started, so it waits for the current run to end, not for the next one to begin.
- An empty `rule_id` never satisfies the condition. A `rule_id` that does not match a configured
  rule is simply never running (`rule_stopped` and `rule_running` with `must_be_running: false`
  pass); `--rules-validate` warns about both.
- A pipeline cannot observe its own stop: while it runs, and while a resource it owns is still
  alive, `rule_started` is true and `rule_stopped` stays false. To keep a rule from running twice,
  gate it with `rule_running` on its own id and `must_be_running: false` in its pre-conditions.

## Webhook trigger

Anything that can make a local HTTP request can start a rule: the daemon listens on
`http://127.0.0.1:48123/api/v1/trigger/<endpoint>`; the port is fixed. The listener exists only
while at least one enabled rule has a `webhook` trigger: disabling the last one or deleting it
closes the port again, and enabling a webhook rule starts it within about a second without
restarting the daemon.

- The tail of the path is matched against enabled rules: the rule `id`, or the `endpoint_path` of a
  `webhook` trigger. A leading slash in `endpoint_path` is tolerated, a trailing slash in the request
  is ignored, and the first matching rule in configuration order wins. A rule answers its own id
  even when it carries no webhook entry; the run then has no trigger entry to attribute.
- The request method and body are ignored; only the path matters.
- Matching rule: `200` with `{"status":"triggered","rule":"<rule name>"}`.
- Unknown name or a disabled rule: `404` with
  `{"status":"error","message":"Rule '<target>' not found or disabled"}`.
- Any other path: `400` with
  `{"status":"error","message":"Invalid endpoint. Use /api/v1/trigger/<endpoint_or_rule_id>"}`.

A `200` means a rule was found, not that the pipeline ran: the engine still applies cooldowns and
quotas, so a request can be accepted and then skipped. The server is local-only; while a webhook
rule is enabled and another process owns the port, the bind error is logged and the daemon retries
with a capped backoff (1 s doubling to 30 s), so webhook rules start working once the port is free.

Outbound `http_webhook` actions send the rule's custom `headers` as HTTP headers, not through a
shell; the method and header names/values must be valid or the action fails. A non-2xx response is
an action error.

```powershell
Invoke-RestMethod http://127.0.0.1:48123/api/v1/trigger/backup
```

## Validation and warnings

`--rules-validate` performs structural validation and exits non-zero on errors:

- `id` and `name` must be non-empty, and `id` must be unique within the file;
- `cooldown_seconds` must be finite and non-negative;
- triggers that need a target must have one (process name, hotkey, folder, interval), and every
  entry is validated on its own;
- schedule triggers are validated per type: Daily and Monthly need a zero-padded `daily_time`
  (`HH:MM` or `HH:MM:SS`, 00:00–23:59), Monthly needs `day_of_month` 1..=31, OneShot needs a valid
  `target_datetime` (`YYYY-MM-DD HH:MM[:SS]`), Interval needs `interval_sec > 0`, and
  `days_of_week` is 1..=7;
- a time-range condition needs zero-padded `HH:MM` boundaries; an empty boundary stays open;
- an `until_condition` wait needs a condition, wait condition keys may not be empty, and
  `seconds`/`timeout_sec` must be finite, non-negative and at most 86400;
- a resource trigger or condition needs a non-empty `process_name` plus `cpu_percent` or
  `ram_mb`; every configured limit must hold, so with both set a process has to meet both, and a
  CPU-only limit fires on CPU alone;
- a custom quota window needs `value` between 1 and 100000;
- `lifetime: "until_trigger_process_exit"` needs every trigger to fire on `started`;
- tag colours must be six ASCII hex digits, written as `#RRGGBB` (the leading `#` is optional in a
  rule file);
- at least one action is required: an empty `actions` array is rejected because every runtime path
  skips a rule with nothing to run;
- `custom_icon.png` must be a base64 PNG of at most 64×64 pixels and 12 KB decoded, and its nested
  keys are `png` and `name` only;
- an infinite macro requires every trigger to be a global hotkey;
- two `webhook` entries of one rule may not resolve to the same endpoint (an empty `endpoint_path`
  resolves to the rule id).

Non-blocking warnings cover rules that are valid but likely not what the author intended:
`max_executions: 0`, a `quota_period` without `max_executions`, missing macro presets or overlays,
an empty `start_process` path, a `rule_control` step with an empty target, a missing target or a call
to the rule itself, and a wait or check that observes an empty or unknown rule.

The Rule Builder runs the same validator before it saves: the errors are listed in the inspector and
the editor stays open, so an invalid draft is never sent. It also keeps the Save button disabled
while the draft has no action, so an empty pipeline is refused before the click instead of being
reported after it. The daemon also runs the validator before it applies a change: a rule draft saved
from the Rule Builder (`SaveRule`) and a `SyncRules` replace are rejected with the validation
message, and a rejected write leaves the stored rules untouched. `--rules-sync` also validates the
whole desired set before sending it, so a bad rule or a duplicate id fails without changing the
configuration.

## Discovering the schema

The format is self-describing, so an AI agent or a person without the source can author rules:

- `--rules-schema` prints the draft-07 JSON Schema for one rule object, generated with `schemars`
  from the same `models::Rule` types the daemon deserializes. The schema contains only the current
  fields; the strict key check rejects anything else. Validate generated rules against it with any
  JSON Schema validator before applying.
- `--rules-reference` prints a compact catalogue of every trigger, action, condition, wait condition
  and macro event with field names, types and required markers.
- `--rules-template <trigger>[:<action>]` prints a minimal valid skeleton with the required fields
  already filled in. The action defaults to `notification`; run the command without a value to list
  every available trigger and action.

```powershell
Synector-cli.exe --rules-schema > schema.json
Synector-cli.exe --rules-template schedule:play_sound > rule.json
# edit rule.json, then:
Synector-cli.exe --rules-validate rule.json
Synector-cli.exe --rules-apply rule.json
```

`Synector-cli.exe` is the release's console executable (`crates/cli`): a regular console-subsystem
program, so PowerShell waits for it and captures its output and exit status without `cmd /c`. The
application executable is GUI-subsystem and does not accept these commands; see
[Console notes](#console-notes).

## Config as code

`--rules-apply` only upserts the rules present in the file: rules missing from it stay in the
configuration. `--rules-sync` is the declarative variant and makes the configured rules match the
file exactly, deleting rules that are absent. An empty array (`[]` or `{"rules": []}`) is the exact
"no rules" file and deletes every configured rule, while `--rules-apply` and `--rules-validate`
still reject an empty set. While the daemon is running a sync is applied as a single replace:
surviving rules keep their runtime counters and hotkeys are reloaded once. Use `--dry-run` to
preview the result and `--json` for a machine-readable report:

```powershell
Synector-cli.exe --rules-sync rules.json --dry-run --json
Synector-cli.exe --rules-sync rules.json --json
```

An apply/sync JSON report has the shape
`{"ok": true, "target": "daemon"|"rules", "dry_run": false, "created": [...], "updated": [...],
"deleted": [...], "warnings": [...]}`. Every `--json` failure — validation, read, list/export,
import and IPC errors alike — uses one envelope
`{"ok": false, "error": "...", "errors": [...], "warnings": [...], "target": "daemon"|"rules"|null}`
and exits with a non-zero status. `--rules-list --json` prints the rule array itself; toggle and
reset commands return a small object with `ok` plus the affected rule ids, counts or counters.

## Share codes

`--rules-share [<id>]` prints one compact `SYN1:` code. With no selector it exports every configured
rule; with an id or rule name it exports that rule only. The code bundles the macro presets and
overlays the exported rules reference, resets sender-local runtime counters, drops overlay image and
button icon paths, and by default leaves rule icons out as well — add `--with-icons` to carry them.
Both omissions are reported as warnings. `--json` returns
`{"ok": true, "rules": N, "bytes": N, "code": "SYN1:...", "warnings": [...]}`.

`--share-export [<file>]` writes the same package as pretty JSON (rules plus the library entries
they reference) and `--library-export [<file>]` writes a library-only package, either with the whole
library or with `--presets <id,id,...>`; both accept `--code` to write the compact `SYN1:` text
instead, and `--share-export` accepts `--with-icons`. With a file they print a one-line summary (or
a JSON envelope with `--json`); without one they print the exchange content to stdout.

`--rules-import-share <code|file|->` decodes a code from the argument, a file or stdin, verifies its
SHA-256 checksum and bounded payload, and imports the rules plus the library entries they need. A
literal argument must start with `SYN1:`; any other non-`-` argument is read as a file path, and a
missing path is reported as a read error. Exchange files are detected by content (see
[Exchange files](#exchange-files)): a package JSON or raw rules JSON from a file is imported with the
same semantics as a code. Duplicates are skipped by content, colliding ids are re-identified, and
imported rules are created disabled unless `--enable-imported` is passed. Library entries whose
content already exists locally are reused instead of duplicated, so importing the same code twice
adds nothing; bundled overlay button and toggle targets are re-pointed at the final rule ids, and a
target that neither the code nor the local rules provide is reported as a warning. One code carries
at most 500 rules, 500 overlays and 500 macro presets.

## Ready-to-use recipes

See [EXAMPLES.md](EXAMPLES.md) for complete rules: owned companion processes with lifetimes, hotkey
actions, webhooks with quotas, file watchers and archives, weekday schedules, If/Else branching, rule
chaining with `rule_control`, sleep/resume audio toggles, and launch-wait-tune pipelines.

## Console notes

`Synector-cli.exe` is a Windows console-subsystem executable, so PowerShell waits for it and captures
its output and exit code. It is the only interface for rule authoring: `Synector.exe` is the
GUI/daemon application and treats these spellings as unknown arguments.

The CLI is shipped in the same release as the application and is updated with it. It works without
the GUI or the daemon: the change is written to `rules.json` directly and takes effect on the next
daemon start. While a daemon is running, the same command goes over IPC and applies immediately.

Tools that spawn the process with piped stdio and wait for it — Python `subprocess.run`, Node
`child_process`, most agent runtimes — work directly.

Reading from stdin works the same way as from a file. `cmd` is only needed for the `type` builtin in
this example:

```powershell
cmd /c "type rule.json | Synector-cli.exe --rules-apply -"
```
