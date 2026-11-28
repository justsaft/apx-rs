//! apx: run package managers inside managed distrobox containers (subsystems).

mod args;
mod commands;
mod failure;
mod i18n;
mod man;
mod spec;
mod term;

use std::os::unix::fs::MetadataExt;

use apx_core::{Apx, Error};

use args::{Mode, Parsed};
use failure::{Failure, Outcome};
use i18n::{t, tf};
use spec::{Command, ROOT, SUBSYSTEM};

const VERSION: &str = match option_env!("APX_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match dispatch(&args) {
        Ok(()) => 0,
        Err(failure) => {
            if let Some(message) = failure.message {
                term::error(&message);
            }
            failure.code
        }
    };
    term::flush();
    std::process::exit(code);
}

/// `APX_ALLOW_ROOT=1` lifts the check for throw-away containers and the test suite.
fn running_as_root() -> bool {
    std::env::var_os("APX_ALLOW_ROOT").is_none() && std::fs::metadata("/proc/self").is_ok_and(|meta| meta.uid() == 0)
}

fn is_help_word(word: &str) -> bool {
    matches!(word, "-h" | "--help" | "help")
}

fn dispatch(args: &[String]) -> Outcome {
    let Some(first) = args.first() else {
        return print_root_help();
    };
    if is_help_word(first) {
        return print_root_help();
    }
    if first == "-v" || first == "--version" {
        println!("{}", tf("apx.msg.versionLine", &[&VERSION]));
        return Ok(());
    }
    if first == "man" {
        print!("{}", man::render(VERSION));
        return Ok(());
    }
    if running_as_root() {
        return Err(Failure::message(t("apx.errors.noRoot")));
    }

    let apx = Apx::new()?;
    match ROOT.find(first) {
        Some(group) => dispatch_group(&apx, group, &args[1..]),
        None => dispatch_subsystem(&apx, first, &args[1..]),
    }
}

fn print_root_help() -> Outcome {
    // Listing subsystems needs the container engine; the help page works without it.
    let subsystems: Vec<(String, String)> = Apx::new()
        .ok()
        .and_then(|apx| apx.list_subsystems(false).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|subsystem| {
            let stack = subsystem.stack_name.clone();
            (subsystem.name, stack)
        })
        .collect();
    println!("{}", spec::render_help("apx", &ROOT, &subsystems));
    Ok(())
}

fn check_positionals(command: &Command, parsed: &Parsed, mode: Mode) -> Outcome {
    if mode != Mode::Strict {
        return Ok(());
    }
    let allowed = usize::from(command.arg.is_some());
    match parsed.positionals.get(allowed) {
        Some(extra) => Err(Failure::message(tf("apx.errors.unexpectedArgument", &[extra]))),
        None => Ok(()),
    }
}

fn dispatch_group(apx: &Apx, group: &'static Command, args: &[String]) -> Outcome {
    let path = format!("apx {}", group.name);
    let Some(word) = args.first().filter(|word| !is_help_word(word)) else {
        println!("{}", spec::render_help(&path, group, &[]));
        return Ok(());
    };
    let command = group
        .find(word)
        .ok_or_else(|| Failure::message(tf("apx.errors.unknownCommand", &[word])))?;

    let parsed = args::parse(command, &args[1..], Mode::Strict).map_err(Failure::message)?;
    if parsed.help {
        println!("{}", spec::render_help(&format!("{path} {}", command.name), command, &[]));
        return Ok(());
    }
    check_positionals(command, &parsed, Mode::Strict)?;
    commands::handle(apx, group.name, command.name, &parsed)
}

fn mode_for(command: &str) -> Mode {
    match command {
        "run" => Mode::Command,
        "install" | "remove" | "update" | "upgrade" | "list" | "search" | "show" | "purge" | "autoremove"
        | "clean" => Mode::Forward,
        _ => Mode::Strict,
    }
}

fn dispatch_subsystem(apx: &Apx, name: &str, args: &[String]) -> Outcome {
    let path = format!("apx {name}");
    let Some(word) = args.first().filter(|word| !is_help_word(word)) else {
        println!("{}", spec::render_help(&path, &SUBSYSTEM, &[]));
        return Ok(());
    };
    let command = SUBSYSTEM
        .find(word)
        .ok_or_else(|| Failure::message(tf("apx.errors.unknownCommand", &[word])))?;

    let mode = mode_for(command.name);
    let parsed = args::parse(command, &args[1..], mode).map_err(Failure::message)?;
    if parsed.help {
        println!("{}", spec::render_help(&format!("{path} {}", command.name), command, &[]));
        return Ok(());
    }
    check_positionals(command, &parsed, mode)?;

    let subsystem = apx.load_subsystem(name).map_err(|error| match error {
        Error::SubsystemNotFound(_) => Failure::message(tf("apx.errors.unknownCommand", &[&name])),
        other => other.into(),
    })?;
    commands::runtime::run(apx, &subsystem, command.name, &parsed)
}
