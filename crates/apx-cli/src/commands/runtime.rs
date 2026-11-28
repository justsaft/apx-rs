//! `apx <subsystem> <command>`: everything that works inside one subsystem.

use std::path::Path;

use apx_core::{Apx, PmAction, Subsystem};

use super::ok;
use crate::args::Parsed;
use crate::failure::{Failure, Outcome};
use crate::i18n::{t, tf};
use crate::term;

pub fn run(apx: &Apx, subsystem: &Subsystem, command: &str, parsed: &Parsed) -> Outcome {
    match command {
        "enter" => apx
            .enter_subsystem(subsystem)
            .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.enteringContainer")),
        "run" => run_command(apx, subsystem, parsed),
        "install" => install(apx, subsystem, parsed),
        "remove" => remove(apx, subsystem, parsed),
        "update" => pkg_manager(apx, subsystem, PmAction::Update, parsed),
        "upgrade" => pkg_manager(apx, subsystem, PmAction::Upgrade, parsed),
        "list" => pkg_manager(apx, subsystem, PmAction::List, parsed),
        "autoremove" => pkg_manager(apx, subsystem, PmAction::AutoRemove, parsed),
        "clean" => pkg_manager(apx, subsystem, PmAction::Clean, parsed),
        "search" => pkg_manager(apx, subsystem, PmAction::Search, parsed),
        "show" => pkg_manager(apx, subsystem, PmAction::Show, parsed),
        "purge" => purge(apx, subsystem, parsed),
        "start" => start(apx, subsystem),
        "stop" => stop(apx, subsystem),
        "export" => export(apx, subsystem, parsed),
        "unexport" => unexport(apx, subsystem, parsed),
        other => Err(Failure::message(tf("apx.errors.unknownCommand", &[&other]))),
    }
}

fn run_command(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    let result = if parsed.positionals.is_empty() {
        apx.enter_subsystem(subsystem)
    } else {
        apx.exec_in_subsystem(subsystem, &parsed.positionals)
    };
    result.map_err(|error| Failure::from(error).in_context("runtimeCommand.error.executingCommand"))
}

fn run_pkg_manager(apx: &Apx, subsystem: &Subsystem, action: PmAction, args: &[String]) -> Outcome {
    apx.run_pkg_manager(subsystem, action, args, false)
        .map(|_| ())
        .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.executingCommand"))
}

fn pkg_manager(apx: &Apx, subsystem: &Subsystem, action: PmAction, parsed: &Parsed) -> Outcome {
    run_pkg_manager(apx, subsystem, action, &parsed.forwarded)
}

fn require_packages(parsed: &Parsed) -> Outcome {
    if parsed.positionals.is_empty() {
        return Err(Failure::message(t("runtimeCommand.error.noPackageSpecified")));
    }
    ok()
}

fn install(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    require_packages(parsed)?;
    run_pkg_manager(apx, subsystem, PmAction::Install, &parsed.forwarded)?;
    if !parsed.flag("no-export") {
        let exported = apx.export_desktop_entries(subsystem, &parsed.positionals);
        if exported > 0 {
            term::info(&tf("runtimeCommand.info.exportedApps", &[&exported]));
        }
    }
    ok()
}

fn remove(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    require_packages(parsed)?;
    let unexported = apx.unexport_desktop_entries(subsystem, &parsed.positionals);
    if unexported > 0 {
        term::info(&tf("runtimeCommand.info.unexportedApps", &[&unexported]));
    }
    run_pkg_manager(apx, subsystem, PmAction::Remove, &parsed.forwarded)
}

fn purge(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    require_packages(parsed)?;
    let unexported = apx.unexport_desktop_entries(subsystem, &parsed.positionals);
    if unexported > 0 {
        term::info(&tf("runtimeCommand.info.unexportedApps", &[&unexported]));
    }
    run_pkg_manager(apx, subsystem, PmAction::Purge, &parsed.forwarded)
}

fn start(apx: &Apx, subsystem: &Subsystem) -> Outcome {
    term::info(&tf("runtimeCommand.info.startingContainer", &[&subsystem.name]));
    apx.start_subsystem(subsystem)
        .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.startingContainer"))?;
    term::info(&t("runtimeCommand.info.startedContainer"));
    ok()
}

fn stop(apx: &Apx, subsystem: &Subsystem) -> Outcome {
    term::info(&tf("runtimeCommand.info.stoppingContainer", &[&subsystem.name]));
    apx.stop_subsystem(subsystem)
        .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.stoppingContainer"))?;
    term::info(&t("runtimeCommand.info.stoppedContainer"));
    ok()
}

/// `--app NAME` plus any positionals are applications; `--bin NAME` is a binary. Not both.
fn targets(parsed: &Parsed) -> Result<(Vec<String>, Option<String>), Failure> {
    let mut apps: Vec<String> = parsed.value("app").map(str::to_string).into_iter().collect();
    apps.extend(parsed.positionals.iter().cloned());
    let bin = parsed.value("bin").map(str::to_string);

    match (apps.is_empty(), bin.is_some()) {
        (true, false) => Err(Failure::message(t("runtimeCommand.error.noAppNameOrBin"))),
        (false, true) => Err(Failure::message(t("runtimeCommand.error.sameAppOrBin"))),
        _ => Ok((apps, bin)),
    }
}

fn export(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    let (apps, bin) = targets(parsed)?;
    if let Some(bin) = bin {
        let output = parsed.value("bin-output").map(Path::new);
        apx.export_binary(subsystem, &bin, output)
            .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.exportingBin"))?;
        term::info(&tf("runtimeCommand.info.exportedBin", &[&bin]));
        return ok();
    }
    each_app(&apps, "runtimeCommand.error.exportingApp", "runtimeCommand.info.exportedApp", |app| {
        apx.export_desktop_entry(subsystem, app)
    })
}

fn unexport(apx: &Apx, subsystem: &Subsystem, parsed: &Parsed) -> Outcome {
    let (apps, bin) = targets(parsed)?;
    if let Some(bin) = bin {
        apx.unexport_binary(subsystem, &bin)
            .map_err(|error| Failure::from(error).in_context("runtimeCommand.error.unexportingBin"))?;
        term::info(&tf("runtimeCommand.info.unexportedBin", &[&bin]));
        return ok();
    }
    each_app(&apps, "runtimeCommand.error.unexportingApp", "runtimeCommand.info.unexportedApp", |app| {
        apx.unexport_desktop_entry(subsystem, app)
    })
}

/// Tries every application, reports each result and fails at the end if any failed.
fn each_app(
    apps: &[String],
    error_key: &str,
    success_key: &str,
    action: impl Fn(&str) -> Result<(), apx_core::Error>,
) -> Outcome {
    let mut failed = false;
    for app in apps {
        match action(app) {
            Ok(()) => term::info(&tf(success_key, &[app])),
            Err(error) => {
                failed = true;
                let failure = Failure::from(error).in_context(error_key);
                term::error(&failure.message.unwrap_or_default());
            }
        }
    }
    if failed {
        Err(Failure::silent(1))
    } else {
        ok()
    }
}
