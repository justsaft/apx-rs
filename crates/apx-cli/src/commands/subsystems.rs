use apx_core::{validate_subsystem_name, Apx, Error, Subsystem};

use super::{confirm_or_abort, name_argument, ok, print_json, require};
use crate::args::Parsed;
use crate::failure::{Failure, Outcome};
use crate::i18n::{t, tf};
use crate::term;

pub fn run(apx: &Apx, command: &str, parsed: &Parsed) -> Outcome {
    match command {
        "list" => list(apx, parsed),
        "new" => new(apx, parsed),
        "rm" => remove(apx, parsed),
        "reset" => reset(apx, parsed),
        other => Err(Failure::message(tf("apx.errors.unknownCommand", &[&other]))),
    }
}

fn list(apx: &Apx, parsed: &Parsed) -> Outcome {
    let subsystems = apx.list_subsystems(false)?;
    if parsed.flag("json") {
        let json: Vec<_> = subsystems.iter().map(Subsystem::json).collect();
        return print_json(&json);
    }
    if subsystems.is_empty() {
        term::info(&t("subsystems.list.info.noSubsystems"));
        return ok();
    }
    term::info(&tf("subsystems.list.info.foundSubsystems", &[&subsystems.len()]));
    let headers = [t("subsystems.labels.name"), "Stack".into(), t("subsystems.labels.status"), "Pkgs".into()];
    let rows: Vec<Vec<String>> = subsystems
        .iter()
        .map(|subsystem| {
            vec![
                subsystem.name.clone(),
                subsystem.stack_name.clone(),
                subsystem.status.clone(),
                subsystem.stack.as_ref().map_or("-".into(), |stack| stack.packages.len().to_string()),
            ]
        })
        .collect();
    term::table(&headers, &rows);
    ok()
}

fn new(apx: &Apx, parsed: &Parsed) -> Outcome {
    let stacks = apx.list_stacks();
    if stacks.is_empty() {
        return Err(Failure::message(t("subsystems.new.error.noStacks")));
    }

    let name = match parsed.value("name").filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None => {
            let name = term::prompt_text(&t("subsystems.new.info.askName"), "").unwrap_or_default();
            if name.is_empty() {
                return Err(Failure::message(t("subsystems.new.error.emptyName")));
            }
            name
        }
    };
    validate_subsystem_name(&name)?;

    let stack_name = match parsed.value("stack").filter(|stack| !stack.is_empty()) {
        Some(stack) => stack.to_string(),
        None => {
            let names: Vec<String> = stacks.iter().map(|stack| stack.name.clone()).collect();
            let choice = term::select("subsystems.new.info.selectStack", &names).map_err(Failure::message)?;
            names[choice].clone()
        }
    };

    match apx.load_subsystem(&name) {
        Ok(existing) => return Err(Failure::message(tf("subsystems.new.error.alreadyExists", &[&existing.name]))),
        Err(Error::SubsystemNotFound(_)) => {}
        Err(other) => return Err(other.into()),
    }

    let stack = apx.load_stack(&stack_name)?;
    let mut subsystem = Subsystem::new(&name, stack);
    subsystem.home = parsed.value("home").unwrap_or_default().to_string();
    subsystem.has_init = parsed.flag("init");

    term::info(&tf("subsystems.new.info.creatingSubsystem", &[&name, &stack_name]));
    apx.create_subsystem(&subsystem)?;
    term::info(&tf("subsystems.new.info.success", &[&name]));
    ok()
}

fn remove(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "subsystems.rm.error.noName")?;
    if !confirm_or_abort(&tf("subsystems.rm.info.askConfirmation", &[&name]), parsed.flag("force"))? {
        return ok();
    }
    let subsystem = apx.load_subsystem(&name)?;
    apx.remove_subsystem(&subsystem)?;
    term::info(&tf("subsystems.rm.info.success", &[&name]));
    ok()
}

fn reset(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "subsystems.reset.error.noName")?;
    if !confirm_or_abort(&tf("subsystems.reset.info.askConfirmation", &[&name]), parsed.flag("force"))? {
        return ok();
    }
    let subsystem = apx.load_subsystem(&name)?;
    apx.reset_subsystem(&subsystem)?;
    term::info(&tf("subsystems.reset.info.success", &[&name]));
    ok()
}
