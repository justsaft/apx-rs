use serde::{Deserialize, Serialize};

use crate::definition::Definition;
use crate::error::{Error, Result};
use crate::lenient;
use crate::shell::split_command;

/// The actions a package manager definition provides a command for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PmAction {
    AutoRemove,
    Clean,
    Install,
    List,
    Purge,
    Remove,
    Search,
    Show,
    Update,
    Upgrade,
}

impl PmAction {
    /// Order in which `apx pkgmanagers new` asks for the commands.
    pub const PROMPT_ORDER: [PmAction; 10] = [
        PmAction::Install,
        PmAction::Update,
        PmAction::Remove,
        PmAction::Purge,
        PmAction::AutoRemove,
        PmAction::Clean,
        PmAction::List,
        PmAction::Search,
        PmAction::Show,
        PmAction::Upgrade,
    ];

    /// Name used in prompts and error messages (same spelling as the original).
    pub fn label(self) -> &'static str {
        match self {
            PmAction::AutoRemove => "autoRemove",
            PmAction::Clean => "clean",
            PmAction::Install => "install",
            PmAction::List => "list",
            PmAction::Purge => "purge",
            PmAction::Remove => "remove",
            PmAction::Search => "search",
            PmAction::Show => "show",
            PmAction::Update => "update",
            PmAction::Upgrade => "upgrade",
        }
    }
}

/// How to drive one package manager (apt, dnf, pacman, ...) inside a container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct PkgManager {
    /// 2: every command is the complete command line. 0/1 (deprecated): the
    /// manager's name is the program and each command only its sub-command.
    #[serde(deserialize_with = "lenient::small_int")]
    pub model: u8,
    #[serde(deserialize_with = "lenient::string")]
    pub name: String,
    #[serde(rename = "needsudo", deserialize_with = "lenient::boolean")]
    pub need_sudo: bool,
    #[serde(rename = "cmdautoremove", deserialize_with = "lenient::string")]
    pub cmd_auto_remove: String,
    #[serde(rename = "cmdclean", deserialize_with = "lenient::string")]
    pub cmd_clean: String,
    #[serde(rename = "cmdinstall", deserialize_with = "lenient::string")]
    pub cmd_install: String,
    #[serde(rename = "cmdlist", deserialize_with = "lenient::string")]
    pub cmd_list: String,
    #[serde(rename = "cmdpurge", deserialize_with = "lenient::string")]
    pub cmd_purge: String,
    #[serde(rename = "cmdremove", deserialize_with = "lenient::string")]
    pub cmd_remove: String,
    #[serde(rename = "cmdsearch", deserialize_with = "lenient::string")]
    pub cmd_search: String,
    #[serde(rename = "cmdshow", deserialize_with = "lenient::string")]
    pub cmd_show: String,
    #[serde(rename = "cmdupdate", deserialize_with = "lenient::string")]
    pub cmd_update: String,
    #[serde(rename = "cmdupgrade", deserialize_with = "lenient::string")]
    pub cmd_upgrade: String,
    #[serde(rename = "builtin", deserialize_with = "lenient::boolean")]
    pub built_in: bool,
}


impl PkgManager {
    pub fn new(name: impl Into<String>) -> PkgManager {
        PkgManager { model: 2, name: name.into(), ..PkgManager::default() }
    }

    pub fn command(&self, action: PmAction) -> &str {
        match action {
            PmAction::AutoRemove => &self.cmd_auto_remove,
            PmAction::Clean => &self.cmd_clean,
            PmAction::Install => &self.cmd_install,
            PmAction::List => &self.cmd_list,
            PmAction::Purge => &self.cmd_purge,
            PmAction::Remove => &self.cmd_remove,
            PmAction::Search => &self.cmd_search,
            PmAction::Show => &self.cmd_show,
            PmAction::Update => &self.cmd_update,
            PmAction::Upgrade => &self.cmd_upgrade,
        }
    }

    pub fn command_mut(&mut self, action: PmAction) -> &mut String {
        match action {
            PmAction::AutoRemove => &mut self.cmd_auto_remove,
            PmAction::Clean => &mut self.cmd_clean,
            PmAction::Install => &mut self.cmd_install,
            PmAction::List => &mut self.cmd_list,
            PmAction::Purge => &mut self.cmd_purge,
            PmAction::Remove => &mut self.cmd_remove,
            PmAction::Search => &mut self.cmd_search,
            PmAction::Show => &mut self.cmd_show,
            PmAction::Update => &mut self.cmd_update,
            PmAction::Upgrade => &mut self.cmd_upgrade,
        }
    }

    pub fn uses_deprecated_model(&self) -> bool {
        self.model < 2
    }

    /// The full command line to run inside the container for `action`.
    pub fn build_command(&self, action: PmAction, args: &[String]) -> Vec<String> {
        let mut command = Vec::new();
        if self.need_sudo {
            command.push("sudo".to_string());
        }

        let configured = self.command(action);
        if self.uses_deprecated_model() {
            command.push(self.name.clone());
            command.push(configured.to_string());
        } else {
            command.extend(split_command(configured));
        }
        command.extend_from_slice(args);
        command
    }
}

impl Definition for PkgManager {
    const KIND: &'static str = "package manager";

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
        Ok(())
    }

    fn not_found(name: &str) -> Error {
        Error::PkgManagerNotFound(name.to_string())
    }
}

/// JSON shape used by `apx pkgmanagers list --json`.
#[derive(Serialize)]
pub struct PkgManagerJson<'a> {
    #[serde(rename = "Model")]
    pub model: u8,
    #[serde(rename = "Name")]
    pub name: &'a str,
    #[serde(rename = "NeedSudo")]
    pub need_sudo: bool,
    #[serde(rename = "CmdAutoRemove")]
    pub cmd_auto_remove: &'a str,
    #[serde(rename = "CmdClean")]
    pub cmd_clean: &'a str,
    #[serde(rename = "CmdInstall")]
    pub cmd_install: &'a str,
    #[serde(rename = "CmdList")]
    pub cmd_list: &'a str,
    #[serde(rename = "CmdPurge")]
    pub cmd_purge: &'a str,
    #[serde(rename = "CmdRemove")]
    pub cmd_remove: &'a str,
    #[serde(rename = "CmdSearch")]
    pub cmd_search: &'a str,
    #[serde(rename = "CmdShow")]
    pub cmd_show: &'a str,
    #[serde(rename = "CmdUpdate")]
    pub cmd_update: &'a str,
    #[serde(rename = "CmdUpgrade")]
    pub cmd_upgrade: &'a str,
    #[serde(rename = "BuiltIn")]
    pub built_in: bool,
}

impl PkgManager {
    pub fn json(&self) -> PkgManagerJson<'_> {
        PkgManagerJson {
            model: self.model,
            name: &self.name,
            need_sudo: self.need_sudo,
            cmd_auto_remove: &self.cmd_auto_remove,
            cmd_clean: &self.cmd_clean,
            cmd_install: &self.cmd_install,
            cmd_list: &self.cmd_list,
            cmd_purge: &self.cmd_purge,
            cmd_remove: &self.cmd_remove,
            cmd_search: &self.cmd_search,
            cmd_show: &self.cmd_show,
            cmd_update: &self.cmd_update,
            cmd_upgrade: &self.cmd_upgrade,
            built_in: self.built_in,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apt() -> PkgManager {
        PkgManager {
            need_sudo: true,
            cmd_install: "apt install".into(),
            cmd_update: "apt update".into(),
            ..PkgManager::new("apt")
        }
    }

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn model_two_uses_the_whole_configured_command() {
        assert_eq!(
            apt().build_command(PmAction::Install, &args(&["vim", "git"])),
            ["sudo", "apt", "install", "vim", "git"]
        );
    }

    #[test]
    fn without_sudo_no_prefix_is_added() {
        let mut pm = apt();
        pm.need_sudo = false;
        assert_eq!(pm.build_command(PmAction::Update, &[]), ["apt", "update"]);
    }

    #[test]
    fn deprecated_model_prepends_the_manager_name() {
        let mut pm = PkgManager { model: 1, cmd_install: "install".into(), ..PkgManager::new("apt") };
        pm.need_sudo = true;
        assert!(pm.uses_deprecated_model());
        assert_eq!(pm.build_command(PmAction::Install, &args(&["vim"])), ["sudo", "apt", "install", "vim"]);
    }

    #[test]
    fn missing_model_counts_as_deprecated() {
        let pm: PkgManager = serde_yaml_ng::from_str("name: old\ncmdinstall: install\n").unwrap();
        assert_eq!(pm.model, 0);
        assert!(pm.uses_deprecated_model());
    }

    #[test]
    fn yaml_round_trip_keeps_original_keys() {
        let yaml = serde_yaml_ng::to_string(&apt()).unwrap();
        assert!(yaml.starts_with("model: 2\nname: apt\nneedsudo: true\ncmdautoremove: ''\n"), "{yaml}");
        let back: PkgManager = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(back, apt());
    }

    #[test]
    fn yes_is_a_boolean_like_in_yaml_v2() {
        let pm: PkgManager = serde_yaml_ng::from_str("name: x\nneedsudo: yes\nmodel: 2\n").unwrap();
        assert!(pm.need_sudo);
    }
}
