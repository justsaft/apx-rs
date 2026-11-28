//! Message lookup.
//!
//! Catalogs are generated at build time from the original apx `.po` files, so
//! translations contributed on Weblate keep working. Lookup order: active
//! locale, English, the built-in extras below, finally the key itself.

use std::env;
use std::fmt::Display;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

type Catalog = &'static [(&'static str, &'static str)];

/// Strings the original never translated (or never had). English only.
const EXTRAS: &[(&str, &str)] = &[
    ("apx.cmd.import.options.flatpak", "Import everything from the Flatpak version of Apx GUI instead of a file."),
    ("apx.migrate.imported", "Imported %s: %s"),
    ("apx.migrate.skipped", "Skipped (already present, built-in or invalid): %s"),
    ("apx.migrate.nothing", "Nothing to import from %s"),
    ("apx.migrate.stacks", "stacks"),
    ("apx.migrate.pkgmanagers", "package managers"),
    ("apx.root.description", "Apx is a wrapper around multiple package managers to install packages and run commands inside a managed container."),
    ("apx.root.subsystemsNote", "Run 'apx SUBSYSTEM COMMAND' to use the package manager and environment of a subsystem."),
    ("apx.msg.subsystems", "Subsystems"),
    ("apx.msg.versionLine", "apx %s"),
    ("apx.arg.subsystem", "The subsystem name."),
    ("apx.msg.arguments", "Arguments"),
    ("apx.errors.unknownFlag", "Unknown flag: %s"),
    ("apx.errors.unexpectedArgument", "Unexpected argument: %s"),
    ("apx.errors.missingValue", "Flag %s needs a value."),
    ("apx.errors.invalidName", "Invalid name '%s': use letters, digits, spaces, '-', '_', '.' or '+', starting with a letter or digit."),
    ("apx.errors.coreMissing", "One or more core components are not available: %s"),
    ("apx.errors.stackNotFound", "The stack '%s' does not exist."),
    ("apx.errors.pkgManagerNotFound", "The package manager '%s' does not exist."),
    ("apx.errors.subsystemNotFound", "The subsystem '%s' does not exist."),
    ("apx.errors.cannotRemoveBuiltIn", "Built-in %s cannot be removed."),
    ("apx.errors.stackMissing", "The stack '%s' of this subsystem no longer exists."),
    ("apx.info.exportedNone", "Nothing was exported."),
    ("apx.warn.deprecatedModel", "Package manager '%s' uses the deprecated model 1; please update it to model 2."),
    ("apx.warn.unknownPkgManager", "The package manager '%s' does not exist yet."),
    ("apx.man.description", "Apx wraps multiple package managers to install packages and run commands inside managed containers (subsystems)."),
    ("subsystems.new.error.invalidName", "The name '%s' is not valid for a subsystem."),
];

fn catalog_for(language: &str) -> Option<Catalog> {
    CATALOGS.iter().find(|(name, _)| *name == language).map(|(_, entries)| *entries)
}

fn lookup(catalog: Catalog, key: &str) -> Option<&'static str> {
    catalog.binary_search_by(|(candidate, _)| (*candidate).cmp(key)).ok().map(|index| catalog[index].1)
}

/// Turns `de_DE.UTF-8@euro` into `["de_DE", "de"]`, mapping Chinese
/// region codes to the script-based directory names apx uses.
fn locale_candidates(raw: &str) -> Vec<String> {
    let base = raw.split(['.', '@']).next().unwrap_or_default();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return Vec::new();
    }
    let mapped = match base {
        "zh_CN" | "zh_SG" => "zh_Hans",
        "zh_TW" | "zh_HK" | "zh_MO" => "zh_Hant",
        other => other,
    };
    let mut candidates = vec![mapped.to_string()];
    if let Some((language, _)) = mapped.split_once('_') {
        candidates.push(language.to_string());
    }
    candidates
}

fn requested_locales() -> Vec<String> {
    let mut raw: Vec<String> = Vec::new();
    if let Ok(list) = env::var("LANGUAGE") {
        raw.extend(list.split(':').map(String::from));
    }
    for variable in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = env::var(variable) {
            raw.push(value);
        }
    }
    raw.iter().flat_map(|locale| locale_candidates(locale)).collect()
}

fn active_catalog() -> Option<Catalog> {
    static ACTIVE: OnceLock<Option<Catalog>> = OnceLock::new();
    *ACTIVE.get_or_init(|| requested_locales().iter().find_map(|language| catalog_for(language)))
}

pub fn t(key: &str) -> String {
    active_catalog()
        .and_then(|catalog| lookup(catalog, key))
        .or_else(|| catalog_for("en").and_then(|catalog| lookup(catalog, key)))
        .or_else(|| EXTRAS.iter().find(|(candidate, _)| *candidate == key).map(|(_, text)| *text))
        .unwrap_or(key)
        .to_string()
}

/// Looks up `key` and fills `%s` / `%d` placeholders in order.
pub fn tf(key: &str, args: &[&dyn Display]) -> String {
    printf(&t(key), args)
}

pub fn printf(template: &str, args: &[&dyn Display]) -> String {
    let mut result = String::new();
    let mut remaining = args.iter();
    let mut chars = template.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '%' {
            result.push(c);
            continue;
        }
        match chars.peek() {
            Some('%') => {
                chars.next();
                result.push('%');
            }
            Some('s' | 'd' | 'v') => {
                chars.next();
                match remaining.next() {
                    Some(value) => result.push_str(&value.to_string()),
                    None => result.push_str("%!"),
                }
            }
            _ => result.push('%'),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_names_are_normalised() {
        assert_eq!(locale_candidates("de_DE.UTF-8"), ["de_DE", "de"]);
        assert_eq!(locale_candidates("pt_BR"), ["pt_BR", "pt"]);
        assert_eq!(locale_candidates("zh_CN.UTF-8"), ["zh_Hans", "zh"]);
        assert_eq!(locale_candidates("fr@euro"), ["fr"]);
        assert!(locale_candidates("C").is_empty());
        assert!(locale_candidates("C.UTF-8").is_empty());
    }

    #[test]
    fn english_catalog_is_embedded_and_sorted_for_binary_search() {
        let english = catalog_for("en").expect("en catalog");
        assert!(english.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        assert_eq!(lookup(english, "apx.info.aborting"), Some("Aborting as requested."));
    }

    #[test]
    fn german_catalog_translates_and_missing_keys_fall_back() {
        let german = catalog_for("de").expect("de catalog");
        assert_eq!(lookup(german, "apx.terminal.true"), Some("ja"));
        assert_eq!(lookup(german, "apx.errors.unknownFlag"), None);
        assert_eq!(t("apx.errors.unknownFlag"), "Unknown flag: %s");
        assert_eq!(t("no.such.key"), "no.such.key");
    }

    #[test]
    fn printf_fills_placeholders_in_order() {
        assert_eq!(printf("Found %d stacks: %s", &[&3, &"x"]), "Found 3 stacks: x");
        assert_eq!(printf("100%% sure", &[]), "100% sure");
        assert_eq!(printf("%s and %s", &[&"a"]), "a and %!");
    }
}
