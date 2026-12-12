//! Console entry point for the rule-authoring CLI.
//!
//! A regular console-subsystem executable: the shell waits for it and captures its standard
//! streams and exit status, so PowerShell needs no `cmd /c`. It links the CLI crate only; the
//! GUI/daemon application is a separate executable.

fn main() {
    let report = synector_core::logging::init();
    synector_core::logging::install_panic_hook();
    if let Some(error) = &report.error {
        eprintln!("[Synector] File logging is unavailable for this run: {error}");
    }

    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let handled = synector_cli::run(&arguments);
    synector_core::logging::flush();
    if !handled {
        eprintln!("error: no rule-authoring command given");
        eprintln!("{}", synector_cli::USAGE);
        std::process::exit(2);
    }
}
