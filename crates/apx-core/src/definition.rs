//! Shared storage logic for stacks and package managers.
//!
//! Both are small YAML files that live in two places: a read-only system
//! directory shipped with the OS (`/usr/share/apx/...`) and a writable
//! per-user directory. User files shadow system files of the same name.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::error::{Error, Result};

pub trait Definition: Serialize + DeserializeOwned {
    const KIND: &'static str;

    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    fn is_built_in(&self) -> bool;
    fn set_built_in(&mut self, built_in: bool);
    fn validate(&self) -> Result<()>;
    fn not_found(name: &str) -> Error;
}

#[derive(Debug, Clone)]
pub struct Location {
    pub user_dir: PathBuf,
    pub system_dir: PathBuf,
}

/// Picks `<name>.yaml` if it exists, otherwise `<name>.yml` (the extension new files get).
pub fn yaml_file(dir: &Path, name: &str) -> PathBuf {
    let yaml = dir.join(format!("{name}.yaml"));
    if yaml.exists() {
        yaml
    } else {
        dir.join(format!("{name}.yml"))
    }
}

/// Names become file names and container labels, so anything that could
/// escape a directory or break a label is refused when creating new entries.
pub fn validate_name(kind: &'static str, name: &str) -> Result<()> {
    let starts_alphanumeric = name.chars().next().is_some_and(char::is_alphanumeric);
    let only_safe_characters =
        name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.' | '+'));
    let well_formed = name == name.trim() && name.chars().count() <= 128;

    if starts_alphanumeric && only_safe_characters && well_formed {
        Ok(())
    } else {
        Err(Error::InvalidName { kind, name: name.to_string() })
    }
}

/// Minimal check applied when *reading* by name: just keep lookups inside the directory.
fn validate_file_stem(kind: &'static str, name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
        return Err(Error::InvalidName { kind, name: name.to_string() });
    }
    Ok(())
}

pub fn load_from_path<T: Definition>(path: &Path) -> Result<T> {
    let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default().to_string();
    let contents = fs::read_to_string(path).map_err(|_| T::not_found(&stem))?;
    let mut definition: T = serde_yaml_ng::from_str(&contents)
        .map_err(|error| Error::Yaml(format!("{}: {error}", path.display())))?;
    if definition.name().is_empty() {
        definition.set_name(stem);
    }
    definition.validate()?;
    Ok(definition)
}

pub fn load<T: Definition>(location: &Location, name: &str) -> Result<T> {
    validate_file_stem(T::KIND, name)?;

    let user_file = yaml_file(&location.user_dir, name);
    let user_result = load_from_path::<T>(&user_file);
    if let Ok(mut definition) = user_result {
        definition.set_built_in(false);
        return Ok(definition);
    }

    match load_from_path::<T>(&yaml_file(&location.system_dir, name)) {
        Ok(mut definition) => {
            definition.set_built_in(true);
            Ok(definition)
        }
        // A broken user file is more useful to report than a missing system one.
        Err(_) if user_file.exists() => Err(user_result.err().expect("user load failed above")),
        Err(error) => Err(error),
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            if !matches!(extension, "yaml" | "yml") {
                return None;
            }
            Some(path.file_stem()?.to_str()?.to_string())
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// User entries first, then system entries that are not shadowed by a user entry.
pub fn list<T: Definition>(location: &Location) -> Vec<T> {
    let user_names = names_in(&location.user_dir);
    let system_names = names_in(&location.system_dir);

    let mut ordered = user_names.clone();
    ordered.extend(system_names.into_iter().filter(|name| !user_names.contains(name)));

    ordered.iter().filter_map(|name| load::<T>(location, name).ok()).collect()
}

fn write_yaml<T: Definition>(dir: &Path, definition: &T) -> Result<PathBuf> {
    fs::create_dir_all(dir)
        .map_err(|error| Error::io(format!("cannot create {}", dir.display()), error))?;

    let path = yaml_file(dir, definition.name());
    let yaml = serde_yaml_ng::to_string(definition).map_err(|error| Error::Yaml(error.to_string()))?;
    fs::write(&path, yaml).map_err(|error| Error::io(format!("cannot write {}", path.display()), error))?;
    Ok(path)
}

/// What copying definitions out of another apx data directory did.
#[derive(Debug, Default, PartialEq)]
pub struct Migration {
    pub imported: Vec<String>,
    /// Unreadable files, built-in copies and names that already exist here.
    pub skipped: Vec<String>,
}

/// Copies every definition in `source_dir` that is not yet known at `location`
/// into the user directory. Existing definitions are never overwritten.
pub fn import_all<T: Definition>(source_dir: &Path, location: &Location) -> Migration {
    let mut migration = Migration::default();
    for name in names_in(source_dir) {
        let importable = load_from_path::<T>(&yaml_file(source_dir, &name))
            .ok()
            .filter(|definition| !definition.is_built_in() && load::<T>(location, definition.name()).is_err());
        let saved = importable.is_some_and(|mut definition| save(location, &mut definition).is_ok());
        if saved {
            migration.imported.push(name);
        } else {
            migration.skipped.push(name);
        }
    }
    migration
}

pub fn save<T: Definition>(location: &Location, definition: &mut T) -> Result<PathBuf> {
    validate_name(T::KIND, definition.name())?;
    definition.set_built_in(false);
    write_yaml(&location.user_dir, definition)
}

pub fn remove<T: Definition>(location: &Location, definition: &T) -> Result<()> {
    if definition.is_built_in() {
        return Err(Error::CannotRemoveBuiltIn(T::KIND));
    }
    validate_file_stem(T::KIND, definition.name())?;

    let path = yaml_file(&location.user_dir, definition.name());
    fs::remove_file(&path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => T::not_found(definition.name()),
        _ => Error::io(format!("cannot remove {}", path.display()), error),
    })
}

/// Writes a copy that is safe to import elsewhere (never flagged built-in).
pub fn export<T: Definition + Clone>(definition: &T, dir: &Path) -> Result<PathBuf> {
    validate_file_stem(T::KIND, definition.name())?;
    let mut copy = definition.clone();
    copy.set_built_in(false);
    write_yaml(dir, &copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stack::Stack;
    use std::fs;

    struct Dirs {
        _root: std::path::PathBuf,
        location: Location,
    }

    fn temp_location(label: &str) -> Dirs {
        let root = std::env::temp_dir().join(format!("apx-core-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let location = Location { user_dir: root.join("user"), system_dir: root.join("system") };
        fs::create_dir_all(&location.system_dir).unwrap();
        Dirs { _root: root, location }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self._root);
        }
    }

    fn write_system(dirs: &Dirs, file: &str, contents: &str) {
        fs::write(dirs.location.system_dir.join(file), contents).unwrap();
    }

    #[test]
    fn rejects_names_that_could_escape_the_directory() {
        assert!(validate_name("stack", "../evil").is_err());
        assert!(validate_name("stack", ".hidden").is_err());
        assert!(validate_name("stack", "a/b").is_err());
        assert!(validate_name("stack", "").is_err());
        assert!(validate_name("stack", " padded").is_err());
        assert!(validate_name("stack", "ubuntu-24.04").is_ok());
        assert!(validate_name("stack", "My Stack_2").is_ok());
    }

    #[test]
    fn built_in_comes_from_location_not_file_contents() {
        let dirs = temp_location("builtin");
        write_system(&dirs, "alpine.yml", "name: alpine\nbase: alpine:latest\npkgmanager: apk\nbuiltin: false\n");
        let stack: Stack = load(&dirs.location, "alpine").unwrap();
        assert!(stack.built_in);
    }

    #[test]
    fn user_file_shadows_system_file_and_lists_once() {
        let dirs = temp_location("shadow");
        write_system(&dirs, "ubuntu.yml", "name: ubuntu\nbase: ubuntu:latest\npkgmanager: apt\n");
        let mut mine = Stack::new("ubuntu", "ubuntu:noble", vec![], "apt");
        save(&dirs.location, &mut mine).unwrap();

        let stacks: Vec<Stack> = list(&dirs.location);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].base, "ubuntu:noble");
        assert!(!stacks[0].built_in);
    }

    #[test]
    fn user_entries_are_listed_before_system_entries() {
        let dirs = temp_location("order");
        write_system(&dirs, "alpine.yml", "name: alpine\nbase: alpine\npkgmanager: apk\n");
        let mut mine = Stack::new("zzz", "fedora", vec![], "dnf");
        save(&dirs.location, &mut mine).unwrap();

        let names: Vec<String> = list::<Stack>(&dirs.location).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["zzz", "alpine"]);
    }

    #[test]
    fn built_in_entries_cannot_be_removed() {
        let dirs = temp_location("remove");
        write_system(&dirs, "alpine.yml", "name: alpine\nbase: alpine\npkgmanager: apk\n");
        let stack: Stack = load(&dirs.location, "alpine").unwrap();
        assert!(matches!(remove(&dirs.location, &stack), Err(Error::CannotRemoveBuiltIn("stack"))));
    }

    #[test]
    fn yaml_nulls_numbers_and_missing_fields_are_tolerated() {
        let dirs = temp_location("lenient");
        write_system(&dirs, "odd.yml", "name: odd\nbase: 22.04\npackages:\npkgmanager: apt\n");
        let stack: Stack = load(&dirs.location, "odd").unwrap();
        assert_eq!(stack.base, "22.04");
        assert!(stack.packages.is_empty());
    }

    #[test]
    fn stack_without_package_manager_defaults_to_apt() {
        let dirs = temp_location("default-pm");
        write_system(&dirs, "none.yml", "name: none\nbase: ubuntu:24.04\n");
        write_system(&dirs, "empty.yml", "name: empty\nbase: ubuntu:24.04\npkgmanager:\n");
        assert_eq!(load::<Stack>(&dirs.location, "none").unwrap().pkg_manager, "apt");
        assert_eq!(load::<Stack>(&dirs.location, "empty").unwrap().pkg_manager, "apt");
    }

    #[test]
    fn import_all_copies_new_definitions_and_leaves_existing_ones() {
        let dirs = temp_location("migrate");
        let source = dirs._root.join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("ai.yml"), "name: ai\nbase: ubuntu:24.04\npackages: [git]\n").unwrap();
        fs::write(source.join("alpine.yml"), "name: alpine\nbase: other\npkgmanager: apk\n").unwrap();
        fs::write(source.join("builtin.yml"), "name: builtin\nbase: x\npkgmanager: apt\nbuiltin: true\n").unwrap();
        fs::write(source.join("broken.yml"), "name: broken\n").unwrap();
        write_system(&dirs, "alpine.yml", "name: alpine\nbase: alpine\npkgmanager: apk\n");

        let migration = import_all::<Stack>(&source, &dirs.location);
        assert_eq!(migration.imported, ["ai"]);
        assert_eq!(migration.skipped, ["alpine", "broken", "builtin"]);

        let imported: Stack = load(&dirs.location, "ai").unwrap();
        assert_eq!((imported.pkg_manager.as_str(), imported.built_in), ("apt", false));
        assert_eq!(load::<Stack>(&dirs.location, "alpine").unwrap().base, "alpine");
        assert_eq!(import_all::<Stack>(&source, &dirs.location).imported, Vec::<String>::new());
    }

    #[test]
    fn stack_without_base_is_invalid() {
        let dirs = temp_location("invalid");
        write_system(&dirs, "broken.yml", "name: broken\npkgmanager: apt\n");
        assert!(load::<Stack>(&dirs.location, "broken").is_err());
    }

    #[test]
    fn missing_name_falls_back_to_file_name() {
        let dirs = temp_location("noname");
        write_system(&dirs, "nameless.yml", "base: alpine\npkgmanager: apk\n");
        let stack: Stack = load(&dirs.location, "nameless").unwrap();
        assert_eq!(stack.name, "nameless");
    }

    #[test]
    fn exported_copy_is_never_built_in() {
        let dirs = temp_location("export");
        write_system(&dirs, "alpine.yml", "name: alpine\nbase: alpine\npkgmanager: apk\nbuiltin: true\n");
        let stack: Stack = load(&dirs.location, "alpine").unwrap();
        assert!(stack.built_in);

        let out = dirs.location.user_dir.join("out");
        let path = export(&stack, &out).unwrap();
        let reloaded: Stack = load_from_path(&path).unwrap();
        assert!(!reloaded.built_in);
    }

    #[test]
    fn yaml_extension_wins_when_both_exist() {
        let dirs = temp_location("ext");
        fs::create_dir_all(&dirs.location.user_dir).unwrap();
        fs::write(dirs.location.user_dir.join("a.yaml"), "x").unwrap();
        assert_eq!(yaml_file(&dirs.location.user_dir, "a"), dirs.location.user_dir.join("a.yaml"));
        assert_eq!(yaml_file(&dirs.location.user_dir, "b"), dirs.location.user_dir.join("b.yml"));
    }
}
