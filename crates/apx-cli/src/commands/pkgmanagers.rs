use apx_core::{validate_name, Apx, PkgManager, PmAction};

use super::{confirm_or_abort, name_argument, ok, print_json, report_migration, require};
use crate::args::Parsed;
use crate::failure::{describe, Failure, Outcome};
use crate::i18n::{t, tf};
use crate::term;

pub fn run(apx: &Apx, command: &str, parsed: &Parsed) -> Outcome {
    match command {
        "list" => list(apx, parsed),
        "show" => show(apx, parsed),
        "new" => new(apx, parsed),
        "update" => update(apx, parsed),
        "rm" => remove(apx, parsed),
        "export" => export(apx, parsed),
        "import" => import(apx, parsed),
        other => Err(Failure::message(tf("apx.errors.unknownCommand", &[&other]))),
    }
}

/// The flag that carries the command for `action` (same names as in the original).
fn flag_name(action: PmAction) -> &'static str {
    match action {
        PmAction::AutoRemove => "autoremove",
        other => other.label(),
    }
}

fn list(apx: &Apx, parsed: &Parsed) -> Outcome {
    let managers = apx.list_pkg_managers();
    if parsed.flag("json") {
        let json: Vec<_> = managers.iter().map(PkgManager::json).collect();
        return print_json(&json);
    }
    if managers.is_empty() {
        term::info(&t("pkgmanagers.list.info.noPkgManagers"));
        return ok();
    }
    term::info(&tf("pkgmanagers.list.info.foundPkgManagers", &[&managers.len()]));
    let rows: Vec<Vec<String>> =
        managers.iter().map(|manager| vec![manager.name.clone(), term::yes_no(manager.built_in)]).collect();
    term::table(&[t("pkgmanagers.labels.name"), t("pkgmanagers.labels.builtIn")], &rows);
    ok()
}

fn show(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(parsed.positionals.first().cloned(), "pkgmanagers.update.error.noName")?;
    let manager = apx.load_pkg_manager(&name)?;
    if manager.uses_deprecated_model() {
        term::warning(&tf("apx.warn.deprecatedModel", &[&manager.name]));
    }
    let mut rows = vec![
        vec![t("pkgmanagers.labels.name"), manager.name.clone()],
        vec!["NeedSudo".into(), manager.need_sudo.to_string()],
    ];
    for action in [
        PmAction::AutoRemove,
        PmAction::Clean,
        PmAction::Install,
        PmAction::List,
        PmAction::Purge,
        PmAction::Remove,
        PmAction::Search,
        PmAction::Show,
        PmAction::Update,
        PmAction::Upgrade,
    ] {
        let label = action.label();
        let capitalised = format!("{}{}", label[..1].to_uppercase(), &label[1..]);
        rows.push(vec![capitalised, manager.command(action).to_string()]);
    }
    term::table(&["Property".into(), "Value".into()], &rows);
    ok()
}

fn new(apx: &Apx, parsed: &Parsed) -> Outcome {
    let no_prompt = parsed.flag("no-prompt");

    let name = match parsed.value("name").filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None if no_prompt => return Err(Failure::message(t("pkgmanagers.new.error.noName"))),
        None => {
            let typed = term::prompt_text(&t("pkgmanagers.new.info.askName"), "").unwrap_or_default();
            let name: String = typed.split_whitespace().collect();
            if name.is_empty() {
                return Err(Failure::message(t("pkgmanagers.new.error.emptyName")));
            }
            name
        }
    };
    validate_name("package manager", &name)?;

    let mut manager = PkgManager::new(name.clone());
    manager.need_sudo = match parsed.switch("need-sudo") {
        Some(explicit) => explicit,
        None if no_prompt => false,
        None => term::confirm(&t("pkgmanagers.new.info.askSudo"), false),
    };

    for action in PmAction::PROMPT_ORDER {
        let label = action.label();
        if let Some(given) = parsed.value(flag_name(action)).filter(|text| !text.trim().is_empty()) {
            *manager.command_mut(action) = given.trim().to_string();
            continue;
        }
        let falls_back_to_remove = matches!(action, PmAction::Purge | PmAction::AutoRemove);
        if no_prompt {
            if falls_back_to_remove && !manager.cmd_remove.is_empty() {
                *manager.command_mut(action) = manager.cmd_remove.clone();
                continue;
            }
            return Err(Failure::message(tf("pkgmanagers.new.error.noCommand", &[&label])));
        }
        let answer = if falls_back_to_remove {
            let remove = manager.cmd_remove.clone();
            let answer =
                term::prompt_text(&tf("pkgmanagers.new.info.askCommandWithDefault", &[&label, &remove]), &remove)
                    .unwrap_or_default();
            if answer.trim().is_empty() { remove } else { answer }
        } else {
            term::prompt_text(&tf("pkgmanagers.new.info.askCommand", &[&label]), "").unwrap_or_default()
        };
        if answer.trim().is_empty() {
            return Err(Failure::message(tf("pkgmanagers.new.error.emptyCommand", &[&label])));
        }
        *manager.command_mut(action) = answer.trim().to_string();
    }

    if apx.pkg_manager_exists(&name) {
        if no_prompt {
            return Err(Failure::message(tf("pkgmanagers.new.error.alreadyExists", &[&name])));
        }
        if !term::confirm(&tf("pkgmanagers.new.info.askOverwrite", &[&name]), false) {
            term::info(&t("apx.info.aborting"));
            return ok();
        }
    }

    apx.save_pkg_manager(&mut manager)?;
    term::info(&tf("pkgmanagers.new.success", &[&name]));
    ok()
}

fn update(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "pkgmanagers.update.error.noName")?;
    let mut manager = apx.load_pkg_manager(&name)?;
    if manager.built_in {
        return Err(Failure::message(t("pkgmanagers.update.error.builtIn")).with_code(126));
    }
    let no_prompt = parsed.flag("no-prompt");

    // Unlike the original, anything not given keeps its current value (also `-y`
    // and the sudo setting), so a single flag changes a single command.
    if let Some(explicit) = parsed.switch("need-sudo") {
        manager.need_sudo = explicit;
    }
    for action in PmAction::PROMPT_ORDER {
        let current = manager.command(action).to_string();
        let new_value = match parsed.value(flag_name(action)).filter(|text| !text.trim().is_empty()) {
            Some(given) => given.trim().to_string(),
            None if no_prompt => current,
            None => {
                let answer = term::prompt_text(
                    &tf("pkgmanagers.update.info.askNewCommand", &[&action.label(), &current]),
                    &current,
                )
                .unwrap_or_default();
                if answer.trim().is_empty() { current } else { answer.trim().to_string() }
            }
        };
        *manager.command_mut(action) = new_value;
    }

    apx.save_pkg_manager(&mut manager)?;
    term::info(&tf("pkgmanagers.update.info.success", &[&name]));
    ok()
}

fn remove(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "pkgmanagers.rm.error.noName")?;
    let manager = apx.load_pkg_manager(&name)?;

    let stacks = apx.list_stacks_for_pkg_manager(&manager.name);
    if !stacks.is_empty() {
        term::error(&tf("pkgmanagers.rm.error.inUse", &[&stacks.len()]));
        let headers = [
            t("pkgmanagers.labels.name"),
            "Base".into(),
            "Packages".into(),
            "PkgManager".into(),
            t("pkgmanagers.labels.builtIn"),
        ];
        let rows: Vec<Vec<String>> = stacks
            .iter()
            .map(|stack| {
                vec![
                    stack.name.clone(),
                    stack.base.clone(),
                    stack.packages.join(", "),
                    stack.pkg_manager.clone(),
                    term::yes_no(stack.built_in),
                ]
            })
            .collect();
        term::table(&headers, &rows);
        return Err(Failure::silent(1));
    }

    if !confirm_or_abort(&tf("pkgmanagers.rm.info.askConfirmation", &[&name]), parsed.flag("force"))? {
        return ok();
    }
    apx.remove_pkg_manager(&manager)?;
    term::info(&tf("pkgmanagers.rm.info.success", &[&name]));
    ok()
}

fn export(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "pkgmanagers.export.error.noName")?;
    let output = require(parsed.value("output").map(str::to_string), "pkgmanagers.export.error.noOutput")?;
    let manager = apx.load_pkg_manager(&name)?;
    apx.export_pkg_manager(&manager, std::path::Path::new(&output))?;
    term::info(&tf("pkgmanagers.export.info.success", &[&manager.name, &output]));
    ok()
}

fn import(apx: &Apx, parsed: &Parsed) -> Outcome {
    if parsed.flag("flatpak") {
        let data_dir = apx_core::config::flatpak_data_dir()?;
        return report_migration("apx.migrate.pkgmanagers", &data_dir, &apx.import_pkg_managers_from(&data_dir));
    }
    let input = parsed.value("input").map(str::to_string).or_else(|| parsed.positionals.first().cloned());
    let input = require(input, "pkgmanagers.import.error.noInput")?;
    match apx.import_pkg_manager(std::path::Path::new(&input)) {
        Ok(_) => {
            term::info(&tf("pkgmanagers.import.info.success", &[&input]));
            ok()
        }
        Err(error) => {
            term::error(&describe(&error));
            Err(Failure::message(tf("pkgmanagers.import.error.cannotLoad", &[&input])))
        }
    }
}
