//! The process-spelling vocabulary: every command-line switch the process accepts, defined once.
//!
//! The vocabulary is spelled here and claimed by surfaces in the application dispatcher
//! (`src/app/args.rs`), which decides which runtime surface accepts a spelling. Nothing else may
//! introduce a literal switch of its own.

/// Opens the GUI (`--gui`).
pub const GUI: &str = "--gui";

/// Runs the background daemon (`--daemon`).
pub const DAEMON: &str = "--daemon";

/// Short daemon spelling (`-d`).
pub const DAEMON_SHORT: &str = "-d";

/// Windows-service spelling of daemon mode (`--service`).
pub const SERVICE: &str = "--service";

/// Short Windows-service spelling (`-s`).
pub const SERVICE_SHORT: &str = "-s";

/// Every spelling that starts the daemon.
pub const DAEMON_MODE: &[&str] = &[DAEMON, DAEMON_SHORT, SERVICE, SERVICE_SHORT];

/// Prints the daemon status over IPC and exits (`--status`).
pub const STATUS: &str = "--status";

/// Opts out of the default self-elevation (`--no-elevate`).
pub const NO_ELEVATE: &str = "--no-elevate";

/// Marks the relaunch this process made to obtain administrator rights (`--elevation-retry`).
///
/// The UAC flag is not proof of administrator rights: Windows 11 Administrator Protection can hand
/// a "highest available" scheduled task a full token at Medium integrity, so the autostart daemon
/// elevates itself through `runas`. The marker keeps a relaunch that still comes back without the
/// High label from elevating again in a loop.
pub const ELEVATION_RETRY: &str = "--elevation-retry";

/// Marks a daemon spawned by the GUI (`--spawned-by-gui`).
pub const SPAWNED_BY_GUI: &str = "--spawned-by-gui";

/// Reports the launching GUI executable to the spawned daemon (`--gui-exe <path>`).
pub const GUI_EXE: &str = "--gui-exe";

/// Makes a freshly started process wait for another one to exit (`--wait-for-pid <pid>`).
///
/// The updater starts the new build while the process it replaced is still finishing; a fresh
/// GUI or daemon must not race the old single-instance guard or the daemon pipe.
pub const WAIT_FOR_PID: &str = "--wait-for-pid";

/// Runs one rule by id and exits (`--run-rule <rule id>`).
pub const RUN_RULE: &str = "--run-rule";

/// Short run-rule spelling (`-r`).
pub const RUN_RULE_SHORT: &str = "-r";

/// Opens one standalone overlay window (`--overlay-window <id>`).
pub const OVERLAY_WINDOW: &str = "--overlay-window";

/// Short overlay-window spelling (`-o`).
pub const OVERLAY_WINDOW_SHORT: &str = "-o";

/// Starts the overlay window in calibration mode (`--calibration`).
pub const CALIBRATION: &str = "--calibration";

/// Override duration for a standalone overlay window (`--duration <ms>`).
pub const DURATION: &str = "--duration";

/// Override text for a standalone overlay window (`--override-text <text>`).
pub const OVERRIDE_TEXT: &str = "--override-text";

/// Overlay definition passed to a standalone overlay window (`--overlay-data <json>`).
pub const OVERLAY_DATA: &str = "--overlay-data";

/// Prints the documentation example set (`--rules-example`).
pub const RULES_EXAMPLE: &str = "--rules-example";

/// Prints the JSON schema (`--rules-schema`).
pub const RULES_SCHEMA: &str = "--rules-schema";

/// Prints the rule-authoring reference (`--rules-reference`).
pub const RULES_REFERENCE: &str = "--rules-reference";

/// Prints a rule template (`--rules-template <spec>`).
pub const RULES_TEMPLATE: &str = "--rules-template";

/// Validates a rule file (`--rules-validate <path>`).
pub const RULES_VALIDATE: &str = "--rules-validate";

/// Applies a rule file (`--rules-apply <path>`).
pub const RULES_APPLY: &str = "--rules-apply";

/// Syncs a rule file with the daemon (`--rules-sync <path>`).
pub const RULES_SYNC: &str = "--rules-sync";

/// Deletes rules by id (`--rules-delete <id>`).
pub const RULES_DELETE: &str = "--rules-delete";

/// Enables rules by id (`--rules-enable <id>`).
pub const RULES_ENABLE: &str = "--rules-enable";

/// Disables rules by id (`--rules-disable <id>`).
pub const RULES_DISABLE: &str = "--rules-disable";

/// Resets rule runtime counters (`--rules-reset <id>`).
pub const RULES_RESET: &str = "--rules-reset";

/// Lists rules (`--rules-list`).
pub const RULES_LIST: &str = "--rules-list";

/// Exports rules to a file (`--rules-export <path>`).
pub const RULES_EXPORT: &str = "--rules-export";

/// Prints a share code for rules (`--rules-share <id>`).
pub const RULES_SHARE: &str = "--rules-share";

/// Imports a share file or code (`--rules-import-share <path>`).
pub const RULES_IMPORT_SHARE: &str = "--rules-import-share";

/// Exports a share file (`--share-export <path>`).
pub const SHARE_EXPORT: &str = "--share-export";

/// Exports library entries (`--library-export <path>`).
pub const LIBRARY_EXPORT: &str = "--library-export";

/// Selects JSON output for the rule-authoring CLI (`--json`).
pub const JSON: &str = "--json";

/// Dry-run switch for the rule-authoring CLI (`--dry-run`).
pub const DRY_RUN: &str = "--dry-run";

/// Enables imported rules (`--enable-imported`).
pub const ENABLE_IMPORTED: &str = "--enable-imported";

/// Selects overlay and macro presets by name (`--presets <names>`).
pub const PRESETS: &str = "--presets";

/// Prints a share code instead of a file (`--code`).
pub const CODE: &str = "--code";

/// Includes rule icons in a share export (`--with-icons`).
pub const WITH_ICONS: &str = "--with-icons";

/// Prints the usage block (`--help`).
pub const HELP: &str = "--help";

/// Short help spelling (`-h`).
pub const HELP_SHORT: &str = "-h";
