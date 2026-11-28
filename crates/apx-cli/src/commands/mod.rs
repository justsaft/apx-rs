//! One module per command group; every handler takes the core handle and the parsed flags.

pub mod pkgmanagers;
pub mod runtime;
pub mod stacks;
pub mod subsystems;

use std::path::Path;

use apx_core::{Apx, Error, Migration};

use crate::args::Parsed;
use crate::failure::{Failure, Outcome};
use crate::i18n::{t, tf};
use crate::term;

/// The name given as `--name` or as the first positional.
pub fn name_argument(parsed: &Parsed) -> Option<String> {
    parsed
        .value("name")
        .map(str::to_string)
        .or_else(|| parsed.positionals.first().cloned())
        .filter(|name| !name.is_empty())
}

pub fn require(value: Option<String>, missing_key: &str) -> Result<String, Failure> {
    value.ok_or_else(|| Failure::message(t(missing_key)))
}

pub fn confirm_or_abort(message: &str, force: bool) -> Result<bool, Failure> {
    if force || term::confirm(message, false) {
        return Ok(true);
    }
    term::info(&t("apx.info.aborting"));
    Ok(false)
}

/// Without a container engine there cannot be any subsystems, so the
/// "is it in use?" checks should not block stack or package manager edits.
pub fn tolerate_missing_engine<T: Default>(result: Result<T, Error>) -> Result<T, Failure> {
    match result {
        Err(Error::DistroboxNotInstalled | Error::ContainerEngineNotFound) => Ok(T::default()),
        other => other.map_err(Failure::from),
    }
}

pub fn ok() -> Outcome {
    Ok(())
}

pub fn print_json<T: serde::Serialize>(items: &[T]) -> Outcome {
    let text = serde_json::to_string_pretty(items).map_err(|error| Failure::message(error.to_string()))?;
    println!("{text}");
    Ok(())
}

pub fn handle(apx: &Apx, group: &str, command: &str, parsed: &Parsed) -> Outcome {
    match group {
        "stacks" => stacks::run(apx, command, parsed),
        "pkgmanagers" => pkgmanagers::run(apx, command, parsed),
        "subsystems" => subsystems::run(apx, command, parsed),
        _ => Err(Failure::message(crate::i18n::tf("apx.errors.unknownCommand", &[&group]))),
    }
}

/// Tells what a Flatpak import copied and what it left alone.
pub fn report_migration(kind_key: &str, source: &Path, migration: &Migration) -> Outcome {
    if migration.imported.is_empty() && migration.skipped.is_empty() {
        term::info(&tf("apx.migrate.nothing", &[&source.display()]));
        return ok();
    }
    if !migration.imported.is_empty() {
        term::info(&tf("apx.migrate.imported", &[&t(kind_key), &migration.imported.join(", ")]));
    }
    if !migration.skipped.is_empty() {
        term::warning(&tf("apx.migrate.skipped", &[&migration.skipped.join(", ")]));
    }
    ok()
}
