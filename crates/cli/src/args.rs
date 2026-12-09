//! Argument vocabulary and invocation parsing for the rule-authoring CLI.
//!
//! One command flag selects exactly one command, modifier flags refine it, and two commands in one
//! invocation are a usage error. `command_spellings` exposes the canonical spellings so the CLI
//! parser and the process-wide argv table in `app::args` cannot drift apart.

use synector_core::arg_spellings as flags;

pub const USAGE: &str = r#"Synector - rule authoring from the command line

  --rules-validate <file|->   Parse and validate a JSON rule file; no changes are made
  --rules-apply <file|->      Create or update rules from a JSON rule file (upsert by id)
  --rules-list [--json]       List configured rules and their triggers
  --rules-export [<file>]     Print all rules as JSON, optionally to a file
  --rules-share [<id>]        Print a compact SYN1: share code for one rule or all rules
  --share-export [<file>]     Export all rules and their presets as a share package
  --library-export [<file>]   Export the library (all presets, or --presets ids) as a package
  --rules-import-share <code|file|->  Import automations from a share code or exchange file
  --rules-delete <id>         Delete one rule by id
  --rules-sync <file|->       Make the configured rules match the file exactly (upsert and delete missing)
  --rules-enable <id>         Enable one rule
  --rules-disable <id>        Disable one rule
  --rules-reset <id>          Reset a rule's execution counter and re-enable it
  --rules-example             Print an example rule file
  --rules-schema              Print the draft-07 JSON Schema for one rule object
  --rules-reference           Print a human-readable reference of every trigger, action and condition
  --rules-template <t[:a]>    Print a ready-to-edit rule skeleton for a trigger and action
  --json                      Machine-readable output for validate/apply/sync/list/export/
                              share/share-export/library-export/import-share/delete/enable/
                              disable/reset
  --dry-run                   With --rules-apply or --rules-sync: report changes without writing
  --enable-imported           With --rules-import-share: enable the imported rules (default: disabled)
  --presets <id,id,...>       With --library-export: export only these overlay/macro preset ids
  --code                      With --share-export or --library-export: write a SYN1: code
  --with-icons                With --rules-share or --share-export: include each rule's icon
                              (share exports drop icons by default because they inflate the code)
  --help                      Print this help

A rule file is one rule object, an array of rules, or {"rules": [...]}. Every rule
needs an "id" (the upsert key) and a "name". Rules are applied to the running daemon
over IPC; without a daemon the same upsert is written to rules.json and takes effect
on the next daemon start. Runtime counters (execution_count, last_executed_at) live in
runtime.json and are preserved when an existing rule is updated.

--share-export and --library-export write a share package as pretty JSON, or as a
SYN1: code with --code. A code is the compact form that also carries the macro presets
and overlays the rules reference. --rules-import-share accepts a code, a package JSON
or a raw rules JSON file and detects the format from the content; imported automations
are disabled by default, and --enable-imported activates them immediately. Input comes
from the argument itself, from a file, or from stdin with "-".

Use --rules-schema for machine-readable discovery (AI agents, IDE, validators) and
--rules-reference for a compact human-readable catalogue.
"#;

/// Flags that modify a command instead of selecting one.
const MODIFIER_FLAGS: &[&str] = &[
    flags::JSON,
    flags::DRY_RUN,
    flags::ENABLE_IMPORTED,
    flags::CODE,
    flags::WITH_ICONS,
];

/// Modifier flags that take a value.
#[cfg(test)]
const VALUE_MODIFIER_FLAGS: &[&str] = &[flags::PRESETS];

/// One rule-authoring command. The command is resolved before anything runs, so the priority that
/// used to be implicit in the ordered `if` chain is gone: two command flags in one invocation are
/// a usage error instead of a silent preference ([U13-002]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Help,
    Example,
    Schema,
    Reference,
    Template,
    Validate,
    Apply,
    Sync,
    Delete,
    Enable,
    Disable,
    Reset,
    List,
    Export,
    Share,
    ShareExport,
    LibraryExport,
    ImportShare,
}

/// How a command consumes the argument after its flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandArgument {
    /// A plain switch: the next argument is not part of the command.
    None,
    /// The value is required. `-` means stdin for the commands that read input.
    Required,
    /// The value is optional; without it the command uses its default selector.
    Optional,
}

impl Command {
    fn from_flag(flag: &str) -> Option<Self> {
        Some(match flag {
            flags::HELP | flags::HELP_SHORT => Self::Help,
            flags::RULES_EXAMPLE => Self::Example,
            flags::RULES_SCHEMA => Self::Schema,
            flags::RULES_REFERENCE => Self::Reference,
            flags::RULES_TEMPLATE => Self::Template,
            flags::RULES_VALIDATE => Self::Validate,
            flags::RULES_APPLY => Self::Apply,
            flags::RULES_SYNC => Self::Sync,
            flags::RULES_DELETE => Self::Delete,
            flags::RULES_ENABLE => Self::Enable,
            flags::RULES_DISABLE => Self::Disable,
            flags::RULES_RESET => Self::Reset,
            flags::RULES_LIST => Self::List,
            flags::RULES_EXPORT => Self::Export,
            flags::RULES_SHARE => Self::Share,
            flags::SHARE_EXPORT => Self::ShareExport,
            flags::LIBRARY_EXPORT => Self::LibraryExport,
            flags::RULES_IMPORT_SHARE => Self::ImportShare,
            _ => return None,
        })
    }

    fn argument(self) -> CommandArgument {
        match self {
            Self::Help | Self::Example | Self::Schema | Self::Reference | Self::List => {
                CommandArgument::None
            }
            Self::Template | Self::Export | Self::Share | Self::ShareExport | Self::LibraryExport => {
                CommandArgument::Optional
            }
            Self::Validate
            | Self::Apply
            | Self::Sync
            | Self::Delete
            | Self::Enable
            | Self::Disable
            | Self::Reset
            | Self::ImportShare => CommandArgument::Required,
        }
    }

    /// What the value after the flag is, for usage errors ([U13-014]).
    fn value_label(self) -> &'static str {
        match self {
            Self::Template => "a trigger[:action] spec",
            Self::Validate | Self::Apply | Self::Sync => "a file path or -",
            Self::Delete | Self::Enable | Self::Disable | Self::Reset => "a rule id",
            Self::Export | Self::ShareExport | Self::LibraryExport => "an output file path",
            Self::Share => "a rule id or name",
            Self::ImportShare => "a share code, file path or -",
            Self::Help | Self::Example | Self::Schema | Self::Reference | Self::List => {
                "no argument"
            }
        }
    }
}

pub(super) fn is_known_flag(arg: &str) -> bool {
    Command::from_flag(arg).is_some() || MODIFIER_FLAGS.contains(&arg)
}

/// A validated invocation: exactly one command, its optional value and any value modifier.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Invocation {
    pub(super) command: Command,
    pub(super) value: Option<String>,
    /// The `--presets` list, when the invocation carries one.
    pub(super) presets: Option<String>,
    /// `--with-icons`: carry rule icons in the share code or package.
    pub(super) include_icons: bool,
}

/// True when argv contains a `--rules*` spelling that matches no command while no known flag is
/// present. `main` used to fall through to self-elevation and a GUI start for these ([U13-001]).
pub(super) fn has_unresolved_rule_command(args: &[String]) -> bool {
    !args.iter().any(|arg| is_known_flag(arg))
        && args.iter().any(|arg| arg.starts_with("--rules"))
}

/// Records which command was requested. Only the flag and its path/id argument are logged, never
/// rule JSON, script bodies or other content read from the file.
pub(super) fn log_invocation(args: &[String]) -> String {
    let Some(flag) = args.iter().find(|arg| Command::from_flag(arg).is_some()) else {
        return "unknown command".to_string();
    };
    let Some(command) = Command::from_flag(flag) else {
        return "unknown command".to_string();
    };
    let label = if command == Command::ImportShare {
        // Never log the code itself: it contains the user's automation definitions.
        flag.clone()
    } else {
        match command_argument_value(args, flag, command) {
            Some(value) if !value.is_empty() => format!("{flag} {value}"),
            _ => flag.clone(),
        }
    };
    synector_core::logging::info("CLI", &format!("Invoked {label}"));
    label
}

/// Resolves exactly one command and validates every other argument. Conflicting or repeated
/// commands, a missing value and arguments that are neither that command's value nor a known flag
/// are usage errors ([U13-001], [U13-002]).
pub(super) fn parse_invocation(args: &[String]) -> Result<Invocation, String> {
    let mut selected: Option<(Command, &str)> = None;
    for arg in args {
        let Some(command) = Command::from_flag(arg) else {
            continue;
        };
        match selected {
            Some((existing, existing_flag)) if existing == command => {
                return Err(format!(
                    "{existing_flag} and {arg} select the same command; give it once"
                ));
            }
            Some((_, existing_flag)) => {
                return Err(format!("conflicting commands: {existing_flag} and {arg}"));
            }
            None => selected = Some((command, arg.as_str())),
        }
    }
    let Some((command, flag)) = selected else {
        return Err("no command given".to_string());
    };
    let flag_position = args
        .iter()
        .position(|arg| arg == flag)
        .expect("the selected command flag is present");

    let value = match command.argument() {
        CommandArgument::None => None,
        CommandArgument::Required => Some(required_value(args, flag_position, flag, command)?),
        CommandArgument::Optional => command_argument_value(args, flag, command),
    };
    let value_position = value
        .as_ref()
        .filter(|_| command.argument() != CommandArgument::None)
        .map(|_| flag_position + 1);

    // Everything else must be a modifier. A typo like `--dry-runn` used to be ignored, so the
    // command ran for real; rejecting it is the point of [U13-001].
    let mut presets = None;
    let mut presets_value_position = None;
    for (position, argument) in args.iter().enumerate() {
        if position == flag_position
            || Some(position) == value_position
            || Some(position) == presets_value_position
        {
            continue;
        }
        if MODIFIER_FLAGS.contains(&argument.as_str()) {
            continue;
        }
        if argument == flags::PRESETS {
            if presets.is_some() {
                return Err(format!("{} is given more than once", flags::PRESETS));
            }
            let Some(list) = args.get(position + 1) else {
                return Err(format!(
                    "{} requires a comma-separated list of preset ids",
                    flags::PRESETS
                ));
            };
            if list.starts_with('-') || list.trim().is_empty() {
                return Err(format!(
                    "{} requires a comma-separated list of preset ids",
                    flags::PRESETS
                ));
            }
            presets = Some(list.clone());
            presets_value_position = Some(position + 1);
            continue;
        }
        return Err(format!("unexpected argument \"{argument}\""));
    }

    if presets.is_some() && command != Command::LibraryExport {
        return Err(format!(
            "{} is only valid with {}",
            flags::PRESETS,
            flags::LIBRARY_EXPORT
        ));
    }
    if has_flag(args, flags::CODE)
        && !matches!(command, Command::ShareExport | Command::LibraryExport)
    {
        return Err(format!(
            "{} is only valid with {} or {}",
            flags::CODE,
            flags::SHARE_EXPORT,
            flags::LIBRARY_EXPORT
        ));
    }
    if has_flag(args, flags::WITH_ICONS)
        && !matches!(command, Command::Share | Command::ShareExport)
    {
        return Err(format!(
            "{} is only valid with {} or {}",
            flags::WITH_ICONS,
            flags::RULES_SHARE,
            flags::SHARE_EXPORT
        ));
    }

    Ok(Invocation {
        command,
        value,
        presets,
        include_icons: has_flag(args, flags::WITH_ICONS),
    })
}

/// The value attached to `flag`, if the next argument can be a value. `-` is stdin.
fn command_argument_value(args: &[String], flag: &str, command: Command) -> Option<String> {
    if command.argument() == CommandArgument::None {
        return None;
    }
    let position = args.iter().position(|arg| arg == flag)?;
    args.get(position + 1)
        .filter(|value| value.as_str() == "-" || !value.starts_with('-'))
        .cloned()
}

fn required_value(
    args: &[String],
    flag_position: usize,
    flag: &str,
    command: Command,
) -> Result<String, String> {
    let label = command.value_label();
    match args.get(flag_position + 1) {
        Some(value) if value == "-" || !value.starts_with('-') => Ok(value.clone()),
        Some(value) => Err(format!("{flag} requires {label}, not \"{value}\"")),
        None => Err(format!("{flag} requires {label}")),
    }
}

pub(super) fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

/// Test-only: the command spellings and modifier flags this parser accepts.
///
/// `app::args` gates that the process-wide vocabulary table and this parser agree. The canonical
/// long spellings are listed once here; `-h` is accepted as an alias of `--help` but is not
/// advertised in `USAGE`, so it stays out of the returned list and is asserted directly instead.
#[cfg(test)]
pub(crate) fn command_spellings() -> Vec<&'static str> {
    let commands: &[(&'static str, Command)] = &[
        ("--help", Command::Help),
        ("--rules-example", Command::Example),
        ("--rules-schema", Command::Schema),
        ("--rules-reference", Command::Reference),
        ("--rules-template", Command::Template),
        ("--rules-validate", Command::Validate),
        ("--rules-apply", Command::Apply),
        ("--rules-sync", Command::Sync),
        ("--rules-delete", Command::Delete),
        ("--rules-enable", Command::Enable),
        ("--rules-disable", Command::Disable),
        ("--rules-reset", Command::Reset),
        ("--rules-list", Command::List),
        ("--rules-export", Command::Export),
        ("--rules-share", Command::Share),
        ("--share-export", Command::ShareExport),
        ("--library-export", Command::LibraryExport),
        ("--rules-import-share", Command::ImportShare),
    ];
    for (spelling, command) in commands {
        assert_eq!(
            Command::from_flag(spelling),
            Some(*command),
            "{spelling} must select {command:?}"
        );
    }
    assert_eq!(Command::from_flag("-h"), Some(Command::Help));
    commands
        .iter()
        .map(|(spelling, _)| *spelling)
        .chain(MODIFIER_FLAGS.iter().copied())
        .chain(VALUE_MODIFIER_FLAGS.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::resolve_invocation;

    fn cli_args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn test_unknown_argument_is_rejected_with_usage_exit_code() {
        // U13-001: `--dry-runn` next to a real command used to be ignored and the apply ran.
        let unknown = cli_args(&["--rules-apply", "rules.json", "--dry-runn"]);
        let message = parse_invocation(&unknown).expect_err("unknown flag");
        assert!(
            message.contains("unexpected argument \"--dry-runn\""),
            "{message}"
        );
        assert_eq!(resolve_invocation(&unknown, false).expect_err("usage exit code"), 2);

        // A misspelled command with no known flag must be claimed by the CLI and fail closed
        // instead of falling through to elevation and a GUI start.
        let misspelled = cli_args(&["--rules-appply", "rules.json"]);
        assert!(has_unresolved_rule_command(&misspelled));
        assert_eq!(
            parse_invocation(&misspelled).expect_err("no command"),
            "no command given"
        );
        assert!(resolve_invocation(&misspelled, false).is_err());

        assert!(!has_unresolved_rule_command(&cli_args(&[
            "--rules-apply",
            "rules.json"
        ])));
        assert!(!has_unresolved_rule_command(&cli_args(&["--json"])));
        assert!(!has_unresolved_rule_command(&cli_args(&[])));
    }

    #[test]
    fn test_with_icons_is_a_share_modifier() {
        let invocation =
            parse_invocation(&cli_args(&["--rules-share", "--with-icons"])).expect("valid");
        assert!(invocation.include_icons);
        let plain = parse_invocation(&cli_args(&["--rules-share"])).expect("valid");
        assert!(!plain.include_icons);

        let message = parse_invocation(&cli_args(&[
            "--rules-apply",
            "rules.json",
            "--with-icons",
        ]))
        .expect_err("--with-icons does not apply to apply");
        assert!(message.contains("--with-icons"), "{message}");
        assert!(message.contains("--rules-share"), "{message}");
    }

    #[test]
    fn test_conflicting_and_repeated_commands_are_rejected() {
        // U13-002: the ordered if-chain silently preferred the first command it matched.
        let conflicting = cli_args(&["--rules-validate", "a.json", "--rules-apply", "b.json"]);
        let message = parse_invocation(&conflicting).expect_err("conflict");
        assert!(message.contains("conflicting commands"), "{message}");
        assert!(message.contains("--rules-validate"), "{message}");
        assert!(message.contains("--rules-apply"), "{message}");

        let repeated = cli_args(&["--rules-apply", "a.json", "--rules-apply", "b.json"]);
        let message = parse_invocation(&repeated).expect_err("repeated command");
        assert!(message.contains("select the same command"), "{message}");

        assert!(parse_invocation(&cli_args(&["--help", "--rules-list"])).is_err());

        let invocation =
            parse_invocation(&cli_args(&["--rules-apply", "rules.json", "--json", "--dry-run"]))
                .expect("valid invocation");
        assert_eq!(invocation.command, Command::Apply);
        assert_eq!(invocation.value.as_deref(), Some("rules.json"));
    }

    #[test]
    fn test_command_values_are_validated_per_command() {
        // U13-014: the error names the value the flag actually takes.
        let message = parse_invocation(&cli_args(&["--rules-delete"])).expect_err("missing id");
        assert!(
            message.contains("--rules-delete requires a rule id"),
            "{message}"
        );

        let message =
            parse_invocation(&cli_args(&["--rules-delete", "--json"])).expect_err("flag as id");
        assert!(
            message.contains("--rules-delete requires a rule id"),
            "{message}"
        );
        assert!(message.contains("--json"), "{message}");

        let message = parse_invocation(&cli_args(&["--rules-import-share", "--json"]))
            .expect_err("missing share argument");
        assert!(message.contains("a share code, file path or -"), "{message}");

        let invocation =
            parse_invocation(&cli_args(&["--rules-export", "rules.json"])).expect("export path");
        assert_eq!(invocation.value.as_deref(), Some("rules.json"));
        let invocation = parse_invocation(&cli_args(&["--rules-export"])).expect("export stdout");
        assert_eq!(invocation.value, None);
        let invocation =
            parse_invocation(&cli_args(&["--rules-list", "--json"])).expect("list has no value");
        assert_eq!(invocation.command, Command::List);
        assert_eq!(invocation.value, None);
    }

    #[test]
    fn test_presets_and_code_modifiers_are_validated() {
        let invocation = parse_invocation(&cli_args(&[
            "--library-export",
            "library.json",
            "--presets",
            "a,b",
        ]))
        .expect("library export with a selection");
        assert_eq!(invocation.command, Command::LibraryExport);
        assert_eq!(invocation.value.as_deref(), Some("library.json"));
        assert_eq!(invocation.presets.as_deref(), Some("a,b"));

        // The value modifier may stand before the command flag.
        let invocation = parse_invocation(&cli_args(&["--presets", "a", "--library-export"]))
            .expect("modifier before the command");
        assert_eq!(invocation.presets.as_deref(), Some("a"));
        assert_eq!(invocation.value, None);

        let message =
            parse_invocation(&cli_args(&["--share-export", "share.json", "--presets", "a"]))
                .expect_err("presets only apply to the library export");
        assert!(message.contains("--library-export"), "{message}");

        let message = parse_invocation(&cli_args(&["--library-export", "--presets"]))
            .expect_err("a presets value is required");
        assert!(message.contains("comma-separated list"), "{message}");

        let message = parse_invocation(&cli_args(&[
            "--library-export",
            "--presets",
            "a",
            "--presets",
            "b",
        ]))
        .expect_err("presets are given once");
        assert!(message.contains("more than once"), "{message}");

        let invocation =
            parse_invocation(&cli_args(&["--share-export", "--code"])).expect("a code export");
        assert_eq!(invocation.command, Command::ShareExport);

        let message = parse_invocation(&cli_args(&["--rules-export", "--code"]))
            .expect_err("code only applies to the new exports");
        assert!(message.contains("--share-export"), "{message}");
    }

    /// The complete user-visible help text. It is a frozen contract ([U13-001][U13-014]): scripts,
    /// docs and users read it, so changing it must be a deliberate edit of this golden too.
    const GOLDEN_USAGE: &str = r#"Synector - rule authoring from the command line

  --rules-validate <file|->   Parse and validate a JSON rule file; no changes are made
  --rules-apply <file|->      Create or update rules from a JSON rule file (upsert by id)
  --rules-list [--json]       List configured rules and their triggers
  --rules-export [<file>]     Print all rules as JSON, optionally to a file
  --rules-share [<id>]        Print a compact SYN1: share code for one rule or all rules
  --share-export [<file>]     Export all rules and their presets as a share package
  --library-export [<file>]   Export the library (all presets, or --presets ids) as a package
  --rules-import-share <code|file|->  Import automations from a share code or exchange file
  --rules-delete <id>         Delete one rule by id
  --rules-sync <file|->       Make the configured rules match the file exactly (upsert and delete missing)
  --rules-enable <id>         Enable one rule
  --rules-disable <id>        Disable one rule
  --rules-reset <id>          Reset a rule's execution counter and re-enable it
  --rules-example             Print an example rule file
  --rules-schema              Print the draft-07 JSON Schema for one rule object
  --rules-reference           Print a human-readable reference of every trigger, action and condition
  --rules-template <t[:a]>    Print a ready-to-edit rule skeleton for a trigger and action
  --json                      Machine-readable output for validate/apply/sync/list/export/
                              share/share-export/library-export/import-share/delete/enable/
                              disable/reset
  --dry-run                   With --rules-apply or --rules-sync: report changes without writing
  --enable-imported           With --rules-import-share: enable the imported rules (default: disabled)
  --presets <id,id,...>       With --library-export: export only these overlay/macro preset ids
  --code                      With --share-export or --library-export: write a SYN1: code
  --with-icons                With --rules-share or --share-export: include each rule's icon
                              (share exports drop icons by default because they inflate the code)
  --help                      Print this help

A rule file is one rule object, an array of rules, or {"rules": [...]}. Every rule
needs an "id" (the upsert key) and a "name". Rules are applied to the running daemon
over IPC; without a daemon the same upsert is written to rules.json and takes effect
on the next daemon start. Runtime counters (execution_count, last_executed_at) live in
runtime.json and are preserved when an existing rule is updated.

--share-export and --library-export write a share package as pretty JSON, or as a
SYN1: code with --code. A code is the compact form that also carries the macro presets
and overlays the rules reference. --rules-import-share accepts a code, a package JSON
or a raw rules JSON file and detects the format from the content; imported automations
are disabled by default, and --enable-imported activates them immediately. Input comes
from the argument itself, from a file, or from stdin with "-".

Use --rules-schema for machine-readable discovery (AI agents, IDE, validators) and
--rules-reference for a compact human-readable catalogue.
"#;

    #[test]
    fn test_usage_text_is_frozen() {
        assert_eq!(USAGE, GOLDEN_USAGE);
    }

    #[test]
    fn test_missing_value_is_a_usage_exit() {
        // The messages are pinned by `test_command_values_are_validated_per_command`; exit code 2
        // is the contract scripts see, and it must be returned before any command runs.
        assert_eq!(
            resolve_invocation(&cli_args(&["--rules-delete"]), false),
            Err(2)
        );
        assert_eq!(
            resolve_invocation(&cli_args(&["--rules-apply", "--json"]), false),
            Err(2)
        );
    }

    /// Every command spelling the parser accepts, with the value its arity requires (`None` for a
    /// switch). `-h` is the accepted short alias that `USAGE` deliberately does not advertise.
    #[test]
    fn test_accepted_command_spellings_parse_with_their_arity() {
        let cases: &[(&str, Command, Option<&str>)] = &[
            ("--help", Command::Help, None),
            ("-h", Command::Help, None),
            ("--rules-example", Command::Example, None),
            ("--rules-schema", Command::Schema, None),
            ("--rules-reference", Command::Reference, None),
            ("--rules-list", Command::List, None),
            (
                "--rules-template",
                Command::Template,
                Some("hotkey:start_process"),
            ),
            ("--rules-validate", Command::Validate, Some("rules.json")),
            ("--rules-apply", Command::Apply, Some("rules.json")),
            ("--rules-sync", Command::Sync, Some("rules.json")),
            ("--rules-export", Command::Export, Some("rules.json")),
            ("--rules-share", Command::Share, Some("rule_id")),
            ("--share-export", Command::ShareExport, Some("share.json")),
            ("--library-export", Command::LibraryExport, Some("library.json")),
            ("--rules-import-share", Command::ImportShare, Some("SYN1:abc")),
            ("--rules-delete", Command::Delete, Some("rule_id")),
            ("--rules-enable", Command::Enable, Some("rule_id")),
            ("--rules-disable", Command::Disable, Some("rule_id")),
            ("--rules-reset", Command::Reset, Some("rule_id")),
        ];
        for (flag, command, value) in cases {
            let mut argv = cli_args(&[*flag]);
            if let Some(value) = value {
                argv.push((*value).to_string());
            }
            let invocation =
                parse_invocation(&argv).unwrap_or_else(|err| panic!("{flag} must parse: {err}"));
            assert_eq!(invocation.command, *command, "{flag}");
            assert_eq!(invocation.value.as_deref(), *value, "{flag}");
        }
    }

    /// Every declared spelling is advertised in the frozen usage text. `-h` is the accepted alias
    /// that `USAGE` deliberately does not advertise.
    #[test]
    fn test_declared_spellings_are_documented() {
        for spelling in command_spellings() {
            assert!(USAGE.contains(spelling), "{spelling} must appear in USAGE");
        }
        assert!(is_known_flag("--json"), "--json is a switch modifier");
        assert!(is_known_flag("-h"), "-h is the help alias");
    }
}
