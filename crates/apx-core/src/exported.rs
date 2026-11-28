//! Finds what a subsystem has exported to the host.
//!
//! `distrobox-export` leaves two kinds of traces: desktop files named
//! `<container>-<app>.desktop` in `~/.local/share/applications` and wrapper
//! scripts in `~/.local/bin` whose first lines name the container.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExportedProgram {
    #[serde(rename = "Exec")]
    pub exec: String,
    #[serde(rename = "Name")]
    pub name: String,
    /// Only desktop entries have icons and generic names.
    #[serde(rename = "Icon", skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(rename = "GenericName", skip_serializing_if = "Option::is_none")]
    pub generic_name: Option<String>,
}

const BINARY_HEADER: &str = "#!/bin/sh\n# distrobox_binary\n# name: ";
const HEADER_READ_LIMIT: u64 = 512;

/// Desktop entries win over binaries when both use the same display name.
pub fn find_exported(home: &Path, internal_name: &str, display_name: &str) -> BTreeMap<String, ExportedProgram> {
    let mut exported = find_binaries(&home.join(".local/bin"), internal_name);
    exported.extend(find_desktop_entries(&home.join(".local/share/applications"), internal_name, display_name));
    exported
}

fn find_binaries(bin_dir: &Path, internal_name: &str) -> BTreeMap<String, ExportedProgram> {
    let mut found = BTreeMap::new();
    collect_binaries(bin_dir, internal_name, &mut found);
    found
}

fn collect_binaries(dir: &Path, internal_name: &str, found: &mut BTreeMap<String, ExportedProgram>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_dir() {
            collect_binaries(&path, internal_name, found);
        } else if wrapper_belongs_to(&path, internal_name) {
            let name = entry.file_name().to_string_lossy().into_owned();
            found.insert(
                name.clone(),
                ExportedProgram { exec: name.clone(), name, icon: None, generic_name: None },
            );
        }
    }
}

/// Compares the whole container name, not just a prefix: `apx-foo` must not
/// claim wrappers that belong to `apx-foobar`.
fn wrapper_belongs_to(path: &Path, internal_name: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut head = Vec::new();
    if file.take(HEADER_READ_LIMIT).read_to_end(&mut head).is_err() {
        return false;
    }
    let head = String::from_utf8_lossy(&head);
    head.strip_prefix(BINARY_HEADER)
        .and_then(|rest| rest.lines().next())
        .is_some_and(|name| name.trim_end() == internal_name)
}

fn find_desktop_entries(
    applications_dir: &Path,
    internal_name: &str,
    display_name: &str,
) -> BTreeMap<String, ExportedProgram> {
    let mut found = BTreeMap::new();
    let Ok(entries) = fs::read_dir(applications_dir) else {
        return found;
    };

    let prefix = format!("{internal_name}-");
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if !file_name.starts_with(&prefix) || !file_name.ends_with(".desktop") {
            continue;
        }
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Some(program) = parse_desktop_entry(&contents, internal_name, display_name) {
            found.insert(program.name.clone(), program);
        }
    }
    found
}

/// Reads only the `[Desktop Entry]` group (actions such as "New Window" have
/// their own `Name=` lines that must not overwrite the application's).
fn parse_desktop_entry(contents: &str, internal_name: &str, display_name: &str) -> Option<ExportedProgram> {
    let (mut name, mut exec, mut icon, mut generic_name) = (String::new(), String::new(), String::new(), String::new());
    let mut in_main_group = false;

    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main_group = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_group {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name = value.replace(&format!(" on {display_name}"), "");
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec = value.to_string();
        } else if let Some(value) = line.strip_prefix("Icon=") {
            icon = value.to_string();
        } else if let Some(value) = line.strip_prefix("GenericName=") {
            generic_name = value.to_string();
        }
    }

    if name.is_empty() || exec.is_empty() || !exec_targets_container(&exec, internal_name) {
        return None;
    }
    Some(ExportedProgram { exec, name, icon: Some(icon), generic_name: Some(generic_name) })
}

/// `apx-foo-*.desktop` also matches files of a subsystem called `apx-foo-bar`;
/// the launcher line names the real container, so check it.
fn exec_targets_container(exec: &str, internal_name: &str) -> bool {
    exec.split(|c: char| c.is_whitespace() || c == '=' || c == '"' || c == '\'')
        .any(|token| token == internal_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(label: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("apx-exported-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".local/bin")).unwrap();
        fs::create_dir_all(home.join(".local/share/applications")).unwrap();
        home
    }

    #[test]
    fn wrapper_for_a_longer_container_name_is_not_claimed() {
        let home = temp_home("prefix");
        let bin = home.join(".local/bin");
        fs::write(bin.join("tool"), "#!/bin/sh\n# distrobox_binary\n# name: apx-foo\nexec x\n").unwrap();
        fs::write(bin.join("other"), "#!/bin/sh\n# distrobox_binary\n# name: apx-foobar\nexec x\n").unwrap();

        let found = find_exported(&home, "apx-foo", "foo");
        assert_eq!(found.keys().collect::<Vec<_>>(), ["tool"]);
        assert_eq!(found["tool"].icon, None);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn unreadable_or_foreign_files_do_not_abort_the_scan() {
        let home = temp_home("broken");
        let bin = home.join(".local/bin");
        std::os::unix::fs::symlink("/nonexistent/target", bin.join("dangling")).unwrap();
        fs::write(bin.join("plain"), "not a wrapper").unwrap();
        fs::write(bin.join("mine"), "#!/bin/sh\n# distrobox_binary\n# name: apx-foo\n").unwrap();

        assert!(find_exported(&home, "apx-foo", "foo").contains_key("mine"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn desktop_entry_actions_do_not_overwrite_the_application_name() {
        let desktop = "[Desktop Entry]\nName=Firefox on foo\nGenericName=Web Browser\nIcon=firefox\n\
            Exec=/usr/bin/distrobox-enter -n apx-foo -- firefox %u\n\n[Desktop Action new-window]\nName=New Window\nExec=other\n";
        let program = parse_desktop_entry(desktop, "apx-foo", "foo").unwrap();
        assert_eq!(program.name, "Firefox");
        assert_eq!(program.icon.as_deref(), Some("firefox"));
        assert_eq!(program.generic_name.as_deref(), Some("Web Browser"));
    }

    #[test]
    fn desktop_file_of_a_sibling_subsystem_is_ignored() {
        let desktop = "[Desktop Entry]\nName=Gimp on foo-bar\nExec=/usr/bin/distrobox-enter -n apx-foo-bar -- gimp\n";
        assert!(parse_desktop_entry(desktop, "apx-foo", "foo").is_none());
    }

    #[test]
    fn desktop_entries_take_priority_over_binaries() {
        let home = temp_home("priority");
        fs::write(
            home.join(".local/bin/Gimp"),
            "#!/bin/sh\n# distrobox_binary\n# name: apx-foo\n",
        )
        .unwrap();
        fs::write(
            home.join(".local/share/applications/apx-foo-gimp.desktop"),
            "[Desktop Entry]\nName=Gimp on foo\nExec=distrobox-enter -n apx-foo -- gimp\n",
        )
        .unwrap();
        let found = find_exported(&home, "apx-foo", "foo");
        assert_eq!(found["Gimp"].icon.as_deref(), Some(""));
        let _ = fs::remove_dir_all(&home);
    }
}
