use apx_core::{validate_name, Apx, Stack};

use super::{confirm_or_abort, name_argument, ok, print_json, report_migration, require, tolerate_missing_engine};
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

fn list(apx: &Apx, parsed: &Parsed) -> Outcome {
    let stacks = apx.list_stacks();
    if parsed.flag("json") {
        let json: Vec<_> = stacks.iter().map(Stack::json).collect();
        return print_json(&json);
    }
    if stacks.is_empty() {
        println!("{}", t("stacks.list.info.noStacks"));
        return ok();
    }
    term::info(&tf("stacks.list.info.foundStacks", &[&stacks.len()]));
    let headers = [t("stacks.labels.name"), "Base".into(), t("stacks.labels.builtIn"), "Pkgs".into(), "Pkg manager".into()];
    let rows: Vec<Vec<String>> = stacks
        .iter()
        .map(|stack| {
            vec![
                stack.name.clone(),
                stack.base.clone(),
                term::yes_no(stack.built_in),
                stack.packages.len().to_string(),
                stack.pkg_manager.clone(),
            ]
        })
        .collect();
    term::table(&headers, &rows);
    ok()
}

fn show(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(parsed.positionals.first().cloned(), "stacks.update.error.noName")?;
    let stack = apx.load_stack(&name)?;
    let rows = vec![
        vec![t("stacks.labels.name"), stack.name.clone()],
        vec!["Base".into(), stack.base.clone()],
        vec!["Packages".into(), stack.packages.join(", ")],
        vec!["Package manager".into(), stack.pkg_manager.clone()],
    ];
    term::table(&["Property".into(), "Value".into()], &rows);
    ok()
}

fn ask_packages(first_question_key: &str, ask_key: &str) -> Vec<String> {
    if !term::confirm(&t(first_question_key), false) {
        return Vec::new();
    }
    term::prompt_text(&t(ask_key), "")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect()
}

fn new(apx: &Apx, parsed: &Parsed) -> Outcome {
    let no_prompt = parsed.flag("no-prompt");

    let name = match parsed.value("name").filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None if no_prompt => return Err(Failure::message(t("stacks.new.error.noName"))),
        None => {
            let name = term::prompt_text(&t("stacks.new.info.askName"), "").unwrap_or_default();
            if name.is_empty() {
                return Err(Failure::message(t("stacks.new.error.emptyName")));
            }
            name
        }
    };
    validate_name("stack", &name)?;
    if apx.stack_exists(&name) {
        return Err(Failure::message(tf("stacks.new.error.alreadyExists", &[&name])));
    }

    let base = match parsed.value("base").filter(|base| !base.is_empty()) {
        Some(base) => base.to_string(),
        None if no_prompt => return Err(Failure::message(t("stacks.new.error.noBase"))),
        None => {
            let base = term::prompt_text(&t("stacks.new.info.askBase"), "").unwrap_or_default();
            if base.is_empty() {
                return Err(Failure::message(t("stacks.new.error.emptyBase")));
            }
            base
        }
    };

    let pkg_manager = match parsed.value("pkg-manager").filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None if no_prompt => return Err(Failure::message(t("stacks.new.error.noPkgManager"))),
        None => {
            let names: Vec<String> = apx.list_pkg_managers().into_iter().map(|manager| manager.name).collect();
            if names.is_empty() {
                return Err(Failure::message(t("stacks.new.error.noPkgManagers")));
            }
            let choice = term::select("stacks.new.info.selectPkgManager", &names).map_err(Failure::message)?;
            names[choice].clone()
        }
    };
    if !apx.pkg_manager_exists(&pkg_manager) {
        return Err(Failure::message(t("stacks.new.error.pkgManagerDoesNotExist")));
    }

    let mut packages: Vec<String> =
        parsed.value("packages").unwrap_or_default().split_whitespace().map(String::from).collect();
    if packages.is_empty() && !no_prompt {
        packages = ask_packages("stacks.new.info.noPackages", "stacks.new.info.askPackages");
    }

    let mut stack = Stack::new(name.clone(), base, packages, pkg_manager);
    apx.save_stack(&mut stack)?;
    term::info(&tf("stacks.new.info.success", &[&name]));
    ok()
}

fn update(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "stacks.update.error.noName")?;
    let mut stack = apx.load_stack(&name)?;
    if stack.built_in {
        return Err(Failure::message(t("stacks.update.error.builtIn")).with_code(126));
    }
    let no_prompt = parsed.flag("no-prompt");

    // Unlike the original, `-y` keeps the current value instead of failing.
    stack.base = match parsed.value("base").filter(|base| !base.is_empty()) {
        Some(base) => base.to_string(),
        None if no_prompt => stack.base.clone(),
        None => term::prompt_text(&tf("stacks.update.info.askBase", &[&stack.base]), &stack.base).unwrap_or_default(),
    };

    stack.pkg_manager = match parsed.value("pkg-manager").filter(|name| !name.is_empty()) {
        Some(manager) => manager.to_string(),
        None if no_prompt => stack.pkg_manager.clone(),
        None => term::prompt_text(&tf("stacks.update.info.askPkgManager", &[&stack.pkg_manager]), &stack.pkg_manager)
            .unwrap_or_default(),
    };
    if !apx.pkg_manager_exists(&stack.pkg_manager) {
        return Err(Failure::message(t("stacks.update.error.pkgManagerDoesNotExist")));
    }

    match parsed.value("packages") {
        Some(list) => stack.packages = list.split_whitespace().map(String::from).collect(),
        None if !no_prompt => {
            let question = if stack.packages.is_empty() {
                t("stacks.update.info.noPackages")
            } else {
                format!("{}\n\t - {}", t("stacks.update.info.confirmPackages"), stack.packages.join("\n\t - "))
            };
            if term::confirm(&question, false) {
                stack.packages = term::prompt_text(&t("stacks.update.info.askPackages"), "")
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(String::from)
                    .collect();
            }
        }
        None => {}
    }

    apx.save_stack(&mut stack)?;
    term::info(&tf("stacks.update.info.success", &[&name]));
    ok()
}

fn remove(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "stacks.rm.error.noName")?;
    let stack = apx.load_stack(&name)?;

    let users = tolerate_missing_engine(apx.list_subsystems_for_stack(&name))?;
    if !users.is_empty() {
        term::error(&tf("stacks.rm.error.inUse", &[&users.len()]));
        let headers = [t("subsystems.labels.name"), "Stack".into(), t("subsystems.labels.status"), "Pkgs".into()];
        let rows: Vec<Vec<String>> = users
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
        return Err(Failure::silent(1));
    }

    if !confirm_or_abort(&tf("stacks.rm.info.askConfirmation", &[&name]), parsed.flag("force"))? {
        return ok();
    }
    apx.remove_stack(&stack)?;
    term::info(&tf("stacks.rm.info.success", &[&name]));
    ok()
}

fn export(apx: &Apx, parsed: &Parsed) -> Outcome {
    let name = require(name_argument(parsed), "stacks.export.error.noName")?;
    let output = require(parsed.value("output").map(str::to_string), "stacks.export.error.noOutput")?;
    let stack = apx.load_stack(&name)?;
    apx.export_stack(&stack, std::path::Path::new(&output))?;
    term::info(&tf("stacks.export.info.success", &[&stack.name, &output]));
    ok()
}

fn import(apx: &Apx, parsed: &Parsed) -> Outcome {
    if parsed.flag("flatpak") {
        let data_dir = apx_core::config::flatpak_data_dir()?;
        return report_migration("apx.migrate.stacks", &data_dir, &apx.import_stacks_from(&data_dir));
    }
    let input = parsed.value("input").map(str::to_string).or_else(|| parsed.positionals.first().cloned());
    let input = require(input, "stacks.import.error.noInput")?;
    match apx.import_stack(std::path::Path::new(&input)) {
        Ok(_) => {
            term::info(&tf("stacks.import.info.success", &[&input]));
            ok()
        }
        Err(error) => {
            term::error(&describe(&error));
            Err(Failure::message(tf("stacks.import.error.cannotLoad", &[&input])))
        }
    }
}
