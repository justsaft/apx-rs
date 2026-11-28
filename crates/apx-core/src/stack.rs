use serde::{Deserialize, Serialize};

use crate::definition::Definition;
use crate::error::{Error, Result};
use crate::lenient;

/// Package manager of stacks that do not name one.
pub const DEFAULT_PKG_MANAGER: &str = "apt";

fn default_pkg_manager() -> String {
    DEFAULT_PKG_MANAGER.to_string()
}

/// Missing, `null` and empty `pkgmanager` values all mean the default.
fn pkg_manager_or_default<'de, D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<String, D::Error> {
    let name = lenient::string(deserializer)?;
    Ok(if name.trim().is_empty() { default_pkg_manager() } else { name })
}

/// A recipe for a subsystem: base image, preinstalled packages, package manager.
///
/// YAML keys are the lowercase field names the original apx wrote, so files are
/// interchangeable between both implementations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    #[serde(deserialize_with = "lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "lenient::string")]
    pub base: String,
    #[serde(deserialize_with = "lenient::strings")]
    pub packages: Vec<String>,
    #[serde(rename = "pkgmanager", default = "default_pkg_manager", deserialize_with = "pkg_manager_or_default")]
    pub pkg_manager: String,
    #[serde(rename = "builtin", deserialize_with = "lenient::boolean")]
    pub built_in: bool,
}

impl Default for Stack {
    fn default() -> Stack {
        Stack {
            name: String::new(),
            base: String::new(),
            packages: Vec::new(),
            pkg_manager: default_pkg_manager(),
            built_in: false,
        }
    }
}

impl Stack {
    pub fn new(
        name: impl Into<String>,
        base: impl Into<String>,
        packages: Vec<String>,
        pkg_manager: impl Into<String>,
    ) -> Stack {
        Stack {
            name: name.into(),
            base: base.into(),
            packages,
            pkg_manager: pkg_manager.into(),
            built_in: false,
        }
    }
}

impl Definition for Stack {
    const KIND: &'static str = "stack";

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }

    fn is_built_in(&self) -> bool {
        self.built_in
    }

    fn set_built_in(&mut self, built_in: bool) {
        self.built_in = built_in;
    }

    fn validate(&self) -> Result<()> {
        if self.base.is_empty() || self.pkg_manager.is_empty() {
            return Err(Error::InvalidDefinition {
                kind: Self::KIND,
                reason: "base and pkgmanager are required".into(),
            });
        }
        Ok(())
    }

    fn not_found(name: &str) -> Error {
        Error::StackNotFound(name.to_string())
    }
}

/// JSON shape used by `apx stacks list --json` (Go-style capitalised keys,
/// which `apx-gui` and other tooling already parse).
#[derive(Serialize)]
pub struct StackJson<'a> {
    #[serde(rename = "Name")]
    pub name: &'a str,
    #[serde(rename = "Base")]
    pub base: &'a str,
    #[serde(rename = "Packages")]
    pub packages: &'a [String],
    #[serde(rename = "PkgManager")]
    pub pkg_manager: &'a str,
    #[serde(rename = "BuiltIn")]
    pub built_in: bool,
}

impl Stack {
    pub fn json(&self) -> StackJson<'_> {
        StackJson {
            name: &self.name,
            base: &self.base,
            packages: &self.packages,
            pkg_manager: &self.pkg_manager,
            built_in: self.built_in,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_keys_match_the_original_format() {
        let stack = Stack::new("noble", "ubuntu:noble", vec!["vim".into()], "apt");
        let yaml = serde_yaml_ng::to_string(&stack).unwrap();
        assert_eq!(yaml, "name: noble\nbase: ubuntu:noble\npackages:\n- vim\npkgmanager: apt\nbuiltin: false\n");
    }

    #[test]
    fn json_keys_are_capitalised_and_packages_never_null() {
        let stack = Stack::new("s", "b", vec![], "apt");
        let json = serde_json::to_string(&stack.json()).unwrap();
        assert_eq!(json, r#"{"Name":"s","Base":"b","Packages":[],"PkgManager":"apt","BuiltIn":false}"#);
    }

    #[test]
    fn reads_yaml_written_by_yaml_v2() {
        let original = "name: arch\nbase: ghcr.io/archlinux/archlinux:multilib-devel\npackages: []\npkgmanager: pacman\nbuiltin: true\n";
        let stack: Stack = serde_yaml_ng::from_str(original).unwrap();
        assert_eq!(stack.pkg_manager, "pacman");
        assert!(stack.built_in);
    }
}
