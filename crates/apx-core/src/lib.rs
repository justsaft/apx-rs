//! apx-core: everything apx does, without any user interface.
//!
//! The CLI and the GUI are thin layers over [`Apx`].

pub mod config;
pub mod dbox;
pub mod definition;
pub mod error;
pub mod events;
pub mod exported;
mod lenient;
pub mod pkgmanager;
pub mod shell;
pub mod stack;
pub mod subsystem;

use std::path::Path;
use std::sync::OnceLock;

pub use config::Config;
pub use dbox::Dbox;
pub use definition::{validate_name, Definition, Location, Migration};
pub use error::{Error, Result};
pub use pkgmanager::{PkgManager, PmAction};
pub use stack::DEFAULT_PKG_MANAGER;
pub use stack::Stack;
pub use subsystem::{internal_name_for, validate_subsystem_name, Subsystem, RESERVED_NAMES};

/// What a YAML file turned out to be when imported without knowing its kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Imported {
    Stack(Stack),
    PkgManager(PkgManager),
}

/// Entry point: configuration plus lazy access to distrobox and the container engine.
///
/// Stacks and package managers only need files, so commands such as
/// `apx stacks list` keep working on machines without a container engine.
pub struct Apx {
    pub config: Config,
    dbox: OnceLock<Dbox>,
}

impl Apx {
    pub fn new() -> Result<Apx> {
        Ok(Apx::from_config(Config::load()?))
    }

    pub fn from_config(config: Config) -> Apx {
        Apx { config, dbox: OnceLock::new() }
    }

    /// Test helper: use a pre-built [`Dbox`] instead of discovering binaries.
    pub fn with_dbox(config: Config, dbox: Dbox) -> Apx {
        let apx = Apx::from_config(config);
        let _ = apx.dbox.set(dbox);
        apx
    }

    pub fn dbox(&self) -> Result<&Dbox> {
        if let Some(dbox) = self.dbox.get() {
            return Ok(dbox);
        }
        let dbox = Dbox::new(&self.config)?;
        Ok(self.dbox.get_or_init(|| dbox))
    }

    fn stack_location(&self) -> Location {
        Location { user_dir: self.config.user_stacks_path.clone(), system_dir: self.config.stacks_path.clone() }
    }

    fn pkgmanager_location(&self) -> Location {
        Location {
            user_dir: self.config.user_pkgmanagers_path.clone(),
            system_dir: self.config.pkgmanagers_path.clone(),
        }
    }

    // Stacks

    pub fn list_stacks(&self) -> Vec<Stack> {
        definition::list(&self.stack_location())
    }

    pub fn list_stacks_for_pkg_manager(&self, pkg_manager: &str) -> Vec<Stack> {
        self.list_stacks().into_iter().filter(|stack| stack.pkg_manager == pkg_manager).collect()
    }

    pub fn load_stack(&self, name: &str) -> Result<Stack> {
        definition::load(&self.stack_location(), name)
    }

    pub fn stack_exists(&self, name: &str) -> bool {
        self.load_stack(name).is_ok()
    }

    pub fn save_stack(&self, stack: &mut Stack) -> Result<()> {
        definition::save(&self.stack_location(), stack).map(|_| ())
    }

    pub fn remove_stack(&self, stack: &Stack) -> Result<()> {
        definition::remove(&self.stack_location(), stack)
    }

    pub fn export_stack(&self, stack: &Stack, dir: &Path) -> Result<()> {
        definition::export(stack, dir).map(|_| ())
    }

    /// Copies a stack file into the user's stacks; imported files are never built-in.
    pub fn import_stack(&self, path: &Path) -> Result<Stack> {
        let mut stack: Stack = definition::load_from_path(path)?;
        self.save_stack(&mut stack)?;
        Ok(stack)
    }

    /// Copies the stacks a regular apx kept under `<data_dir>/apx/stacks` (for the
    /// Flatpak GUI: [`config::flatpak_data_dir`]) into the user's stacks.
    pub fn import_stacks_from(&self, data_dir: &Path) -> Migration {
        definition::import_all::<Stack>(&data_dir.join("apx").join("stacks"), &self.stack_location())
    }

    pub fn import_pkg_managers_from(&self, data_dir: &Path) -> Migration {
        definition::import_all::<PkgManager>(&data_dir.join("apx").join("package-managers"), &self.pkgmanager_location())
    }

    /// Imports a definition file of either kind, deciding by its keys: stacks
    /// have `base`/`pkgmanager`, package managers have `cmd*`/`needsudo`.
    pub fn import_definition(&self, path: &Path) -> Result<Imported> {
        let contents = std::fs::read_to_string(path)
            .map_err(|error| Error::io(format!("cannot read {}", path.display()), error))?;
        let document: serde_yaml_ng::Value =
            serde_yaml_ng::from_str(&contents).map_err(|error| Error::Yaml(format!("{}: {error}", path.display())))?;
        let mapping = document.as_mapping().ok_or_else(|| Error::InvalidDefinition {
            kind: "definition",
            reason: "expected a YAML mapping".to_string(),
        })?;
        let has_key = |keys: &[&str]| keys.iter().any(|key| mapping.contains_key(*key));

        if has_key(&["base", "pkgmanager"]) {
            self.import_stack(path).map(Imported::Stack)
        } else if has_key(&["needsudo", "cmdinstall", "cmdupdate", "cmdremove"]) {
            self.import_pkg_manager(path).map(Imported::PkgManager)
        } else {
            Err(Error::InvalidDefinition {
                kind: "definition",
                reason: "neither a stack nor a package manager".to_string(),
            })
        }
    }

    // Package managers

    pub fn list_pkg_managers(&self) -> Vec<PkgManager> {
        definition::list(&self.pkgmanager_location())
    }

    pub fn load_pkg_manager(&self, name: &str) -> Result<PkgManager> {
        definition::load(&self.pkgmanager_location(), name)
    }

    pub fn pkg_manager_exists(&self, name: &str) -> bool {
        self.load_pkg_manager(name).is_ok()
    }

    pub fn save_pkg_manager(&self, pkg_manager: &mut PkgManager) -> Result<()> {
        definition::save(&self.pkgmanager_location(), pkg_manager).map(|_| ())
    }

    pub fn remove_pkg_manager(&self, pkg_manager: &PkgManager) -> Result<()> {
        definition::remove(&self.pkgmanager_location(), pkg_manager)
    }

    pub fn export_pkg_manager(&self, pkg_manager: &PkgManager, dir: &Path) -> Result<()> {
        definition::export(pkg_manager, dir).map(|_| ())
    }

    /// Files without a `model` key are stored as model 1, which is what they mean.
    pub fn import_pkg_manager(&self, path: &Path) -> Result<PkgManager> {
        let mut pkg_manager: PkgManager = definition::load_from_path(path)?;
        if pkg_manager.model == 0 {
            pkg_manager.model = 1;
        }
        self.save_pkg_manager(&mut pkg_manager)?;
        Ok(pkg_manager)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn apx_in(label: &str) -> (Apx, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("apx-core-import-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let config = Config::new(root.join("system"), "distrobox", "overlay", &root.join("data"));
        (Apx::from_config(config), root)
    }

    #[test]
    fn import_definition_tells_stacks_from_package_managers() {
        let (apx, root) = apx_in("kinds");
        let stack_file = root.join("s.yml");
        fs::write(&stack_file, "name: s\nbase: debian\npackages: [git]\npkgmanager: apt\n").unwrap();
        let manager_file = root.join("m.yml");
        fs::write(&manager_file, "name: m\nneedsudo: true\ncmdinstall: m add\n").unwrap();

        assert!(matches!(apx.import_definition(&stack_file), Ok(Imported::Stack(stack)) if stack.name == "s"));
        let imported = apx.import_definition(&manager_file).unwrap();
        assert!(matches!(imported, Imported::PkgManager(manager) if manager.name == "m" && manager.model == 1));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn import_definition_rejects_unrelated_yaml() {
        let (apx, root) = apx_in("junk");
        let junk = root.join("junk.yml");
        fs::write(&junk, "hello: world\n").unwrap();
        assert!(apx.import_definition(&junk).is_err());
        fs::write(&junk, "- a\n- b\n").unwrap();
        assert!(apx.import_definition(&junk).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
