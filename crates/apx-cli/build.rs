//! Embeds the translation catalogs into the binary.
//!
//! Every `locales/<lang>/LC_MESSAGES/org.vanillaos.apx.po` becomes a sorted
//! static table, so `apx` stays a single file with no runtime catalog lookup.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let locales_dir = Path::new("locales");
    println!("cargo:rerun-if-changed=locales");

    let mut languages: Vec<String> = fs::read_dir(locales_dir)
        .expect("locales directory")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    languages.sort();

    let mut generated = String::from("pub static CATALOGS: &[(&str, &[(&str, &str)])] = &[\n");
    for language in &languages {
        let po_file = locales_dir.join(language).join("LC_MESSAGES").join("org.vanillaos.apx.po");
        let Ok(source) = fs::read_to_string(&po_file) else { continue };

        let mut entries = parse_po(&source);
        entries.sort();
        generated.push_str(&format!("    ({language:?}, &[\n"));
        for (key, value) in entries {
            generated.push_str(&format!("        ({key:?}, {value:?}),\n"));
        }
        generated.push_str("    ]),\n");
    }
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("catalogs.rs"), generated).expect("write catalogs.rs");
}

/// Minimal gettext reader: msgid/msgstr pairs with continuation lines.
/// Untranslated and fuzzy entries are skipped so the English fallback shows.
fn parse_po(source: &str) -> Vec<(String, String)> {
    #[derive(PartialEq)]
    enum Reading {
        Nothing,
        Id,
        Str,
    }

    let mut entries = Vec::new();
    let (mut id, mut text) = (String::new(), String::new());
    let mut reading = Reading::Nothing;
    let mut fuzzy = false;
    let mut next_fuzzy = false;

    let mut finish = |id: &mut String, text: &mut String, fuzzy: &mut bool| {
        if !id.is_empty() && !text.is_empty() && !*fuzzy {
            entries.push((std::mem::take(id), std::mem::take(text)));
        }
        id.clear();
        text.clear();
        *fuzzy = false;
    };

    for line in source.lines().map(str::trim) {
        if line.starts_with("#,") {
            next_fuzzy = line.contains("fuzzy");
        } else if line.starts_with('#') {
            continue;
        } else if let Some(rest) = line.strip_prefix("msgid ") {
            finish(&mut id, &mut text, &mut fuzzy);
            fuzzy = std::mem::take(&mut next_fuzzy);
            id = unquote(rest);
            reading = Reading::Id;
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            text = unquote(rest);
            reading = Reading::Str;
        } else if line.starts_with('"') {
            match reading {
                Reading::Id => id.push_str(&unquote(line)),
                Reading::Str => text.push_str(&unquote(line)),
                Reading::Nothing => {}
            }
        }
    }
    finish(&mut id, &mut text, &mut fuzzy);
    entries
}

fn unquote(quoted: &str) -> String {
    let inner = quoted.trim().trim_start_matches('"').trim_end_matches('"');
    let mut result = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some('"') => result.push('"'),
            Some('\\') => result.push('\\'),
            Some(other) => {
                result.push('\\');
                result.push(other);
            }
            None => result.push('\\'),
        }
    }
    result
}
