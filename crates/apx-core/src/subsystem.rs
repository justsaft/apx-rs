use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::config::home_dir;
use crate::dbox::{Container, CreateSpec};
use crate::definition::validate_name;
use crate::error::{Error, Result};
use crate::exported::{find_exported, ExportedProgram};
use crate::pkgmanager::PmAction;
use crate::stack::{Stack, StackJson};
use crate::Apx;

/// Words that are CLI commands; a subsystem with one of these names could never be addressed.
pub const RESERVED_NAMES: [&str; 10] = [
    "man",
    "help",
    "version",
    "completion",
    "stacks",
    "stack",
    "subsystems",
    "subsystem",
    "pkgmanagers",
    "pkgmanager",
];

/// An apx-managed container together with the stack it was built from.
#[derive(Debug, Clone, Default)]
pub struct Subsystem {
    pub internal_name: String,
    pub name: String,
    /// `None` when the stack file the container was created from is gone.
    pub stack: Option<Stack>,
    pub stack_name: String,
    pub home: String,
    pub status: String,
    pub exported_programs: BTreeMap<String, ExportedProgram>,
    pub has_init: bool,
    pub is_managed: bool,
    pub is_unshared: bool,
    pub has_nvidia_integration: bool,
    pub hostname: String,
    pub additional_args: Vec<String>,
}

pub fn internal_name_for(name: &str) -> String {
    format!("apx-{}", name.to_lowercase().replace(' ', "-"))
}

impl Subsystem {
    /// A subsystem about to be created (not yet known to the container engine).
    pub fn new(name: &str, stack: Stack) -> Subsystem {
        Subsystem {
            internal_name: internal_name_for(name),
            name: name.to_string(),
            stack_name: stack.name.clone(),
            stack: Some(stack),
            has_nvidia_integration: true,
            ..Subsystem::default()
        }
    }

    /// Anything the engine reports as "Up ..." or "running" counts as running.
    pub fn is_running(&self) -> bool {
        self.status.contains("Up") || self.status.contains("running")
    }

    pub fn require_stack(&self) -> Result<&Stack> {
        self.stack
            .as_ref()
            .ok_or_else(|| Error::StackMissing { subsystem: self.name.clone(), stack: self.stack_name.clone() })
    }

    fn from_container(apx: &Apx, container: &Container, home: &Path) -> Option<Subsystem> {
        let name = unescape_label(container.labels.get("name")?);
        let stack_name = unescape_label(container.labels.get("stack")?);
        if stack_name.is_empty() {
            return None;
        }
        let internal_name = internal_name_for(&name);
        let flag = |label: &str| container.labels.get(label).is_some_and(|value| value == "true");

        Some(Subsystem {
            exported_programs: find_exported(home, &internal_name, &name),
            stack: apx.load_stack(&stack_name).ok(),
            stack_name,
            internal_name,
            name,
            home: container.labels.get("home").map(|home| unescape_label(home)).unwrap_or_default(),
            status: container.status.clone(),
            has_init: flag("hasInit"),
            is_managed: flag("managed"),
            is_unshared: flag("unshared"),
            has_nvidia_integration: flag("nvidia"),
            ..Subsystem::default()
        })
    }
}

/// Label values travel through distrobox's space-separated `--additional-flags`,
/// so spaces are written as `\ ` and have to be turned back when reading.
fn escape_label(value: &str) -> String {
    value.replace(' ', "\\ ")
}

fn unescape_label(value: &str) -> String {
    value.replace("\\ ", " ")
}

pub fn validate_subsystem_name(name: &str) -> Result<()> {
    validate_name("subsystem", name)?;
    if RESERVED_NAMES.contains(&name.to_lowercase().as_str()) {
        return Err(Error::InvalidName { kind: "subsystem", name: name.to_string() });
    }
    Ok(())
}

/// JSON shape used by `apx subsystems list --json`.
#[derive(Serialize)]
pub struct SubsystemJson<'a> {
    #[serde(rename = "InternalName")]
    internal_name: &'a str,
    #[serde(rename = "Name")]
    name: &'a str,
    #[serde(rename = "Stack")]
    stack: Option<StackJson<'a>>,
    #[serde(rename = "Home")]
    home: &'a str,
    #[serde(rename = "Status")]
    status: &'a str,
    #[serde(rename = "ExportedPrograms")]
    exported_programs: &'a BTreeMap<String, ExportedProgram>,
    #[serde(rename = "HasInit")]
    has_init: bool,
    #[serde(rename = "IsManaged")]
    is_managed: bool,
    #[serde(rename = "IsRootfull")]
    is_rootfull: bool,
    #[serde(rename = "IsUnshared")]
    is_unshared: bool,
    #[serde(rename = "HasNvidiaIntegration")]
    has_nvidia_integration: bool,
    #[serde(rename = "Hostname")]
    hostname: &'a str,
    #[serde(rename = "AdditionalArgs")]
    additional_args: &'a [String],
}

impl Subsystem {
    pub fn json(&self) -> SubsystemJson<'_> {
        SubsystemJson {
            internal_name: &self.internal_name,
            name: &self.name,
            stack: self.stack.as_ref().map(Stack::json),
            home: &self.home,
            status: &self.status,
            exported_programs: &self.exported_programs,
            has_init: self.has_init,
            is_managed: self.is_managed,
            is_rootfull: false,
            is_unshared: self.is_unshared,
            has_nvidia_integration: self.has_nvidia_integration,
            hostname: &self.hostname,
            additional_args: &self.additional_args,
        }
    }
}

impl Apx {
    /// All subsystems apx created. Containers of other tools, and ones marked
    /// `managed` (owned by system tooling), are hidden unless asked for.
    pub fn list_subsystems(&self, include_managed: bool) -> Result<Vec<Subsystem>> {
        self.list_subsystems_where(|subsystem| include_managed || !subsystem.is_managed)
    }

    pub fn list_subsystems_for_stack(&self, stack_name: &str) -> Result<Vec<Subsystem>> {
        self.list_subsystems_where(|subsystem| subsystem.stack_name == stack_name)
    }

    fn list_subsystems_where(&self, keep: impl Fn(&Subsystem) -> bool) -> Result<Vec<Subsystem>> {
        let home = home_dir()?;
        let containers = self.dbox()?.list_containers()?;
        Ok(containers
            .iter()
            .filter(|container| container.labels.get("manager").is_some_and(|manager| manager == "apx"))
            .filter_map(|container| Subsystem::from_container(self, container, &home))
            .filter(|subsystem| keep(subsystem))
            .collect())
    }

    pub fn load_subsystem(&self, name: &str) -> Result<Subsystem> {
        let internal_name = internal_name_for(name);
        let container = self.dbox()?.find_container(&internal_name)?;
        let mut subsystem = Subsystem::from_container(self, &container, &home_dir()?).unwrap_or_else(|| Subsystem {
            internal_name: internal_name.clone(),
            name: name.to_string(),
            status: container.status.clone(),
            ..Subsystem::default()
        });
        subsystem.internal_name = internal_name;
        Ok(subsystem)
    }

    pub fn create_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        validate_subsystem_name(&subsystem.name)?;
        let stack = subsystem.require_stack()?;
        validate_name("stack", &stack.name)?;

        let mut labels = BTreeMap::from([
            ("stack".to_string(), escape_label(&stack.name)),
            ("name".to_string(), escape_label(&subsystem.name)),
        ]);
        let mut set_flag = |label: &str, enabled: bool| {
            if enabled {
                labels.insert(label.to_string(), "true".to_string());
            }
        };
        set_flag("managed", subsystem.is_managed);
        set_flag("hasInit", subsystem.has_init);
        set_flag("unshared", subsystem.is_unshared);
        set_flag("nvidia", subsystem.has_nvidia_integration);
        if !subsystem.home.is_empty() {
            labels.insert("home".to_string(), escape_label(&subsystem.home));
        }

        self.dbox()?.create_container(&CreateSpec {
            name: subsystem.internal_name.clone(),
            image: stack.base.clone(),
            additional_packages: stack.packages.clone(),
            home: Some(subsystem.home.clone()),
            labels,
            with_init: subsystem.has_init,
            unshared: subsystem.is_unshared,
            with_nvidia_integration: subsystem.has_nvidia_integration,
            hostname: Some(subsystem.hostname.clone()),
            additional_args: subsystem.additional_args.clone(),
        })
    }

    pub fn remove_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        self.dbox()?.remove_container(&subsystem.internal_name)
    }

    /// Recreates the container from its stack, losing everything installed since.
    pub fn reset_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        subsystem.require_stack()?;
        self.remove_subsystem(subsystem)?;
        self.create_subsystem(subsystem)
    }

    pub fn enter_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        self.dbox()?.enter(&subsystem.internal_name)
    }

    pub fn start_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        self.dbox()?.start(&subsystem.internal_name)
    }

    pub fn stop_subsystem(&self, subsystem: &Subsystem) -> Result<()> {
        self.dbox()?.stop(&subsystem.internal_name)
    }

    /// Runs a command inside the subsystem, attached to the terminal.
    pub fn exec_in_subsystem(&self, subsystem: &Subsystem, command: &[String]) -> Result<()> {
        self.dbox()?.exec(&subsystem.internal_name, command)
    }

    /// Runs one of the stack's package manager actions inside the subsystem.
    /// With `capture`, output is kept and failures carry the error text.
    pub fn run_pkg_manager(
        &self,
        subsystem: &Subsystem,
        action: PmAction,
        args: &[String],
        capture: bool,
    ) -> Result<String> {
        let stack = subsystem.require_stack()?;
        let pkg_manager = self.load_pkg_manager(&stack.pkg_manager)?;
        let command = pkg_manager.build_command(action, args);

        if capture {
            self.dbox()?.exec_capture(&subsystem.internal_name, &command)
        } else {
            self.dbox()?.exec(&subsystem.internal_name, &command)?;
            Ok(String::new())
        }
    }

    pub fn export_desktop_entry(&self, subsystem: &Subsystem, app: &str) -> Result<()> {
        let label = format!("on {}", subsystem.name);
        let args = ["--app", app, "--export-label", &label].map(String::from);
        self.dbox()?.export(&subsystem.internal_name, false, &args)
    }

    pub fn unexport_desktop_entry(&self, subsystem: &Subsystem, app: &str) -> Result<()> {
        let args = ["--app", app].map(String::from);
        self.dbox()?.export(&subsystem.internal_name, true, &args)
    }

    /// Exports each app, carrying on after failures; returns how many succeeded.
    pub fn export_desktop_entries(&self, subsystem: &Subsystem, apps: &[String]) -> usize {
        apps.iter().filter(|app| self.export_desktop_entry(subsystem, app).is_ok()).count()
    }

    pub fn unexport_desktop_entries(&self, subsystem: &Subsystem, apps: &[String]) -> usize {
        apps.iter().filter(|app| self.unexport_desktop_entry(subsystem, app).is_ok()).count()
    }

    fn resolve_binary(&self, subsystem: &Subsystem, binary: &str) -> Result<String> {
        if binary.starts_with('/') {
            return Ok(binary.to_string());
        }
        let command = ["which".to_string(), binary.to_string()];
        let found = self.dbox()?.exec_capture(&subsystem.internal_name, &command)?;
        Ok(found.trim().to_string())
    }

    /// Exports a binary into `export_path` (default `~/.local/bin`). If a file
    /// with that name already exists it is kept and the export is written as
    /// `<name>-<subsystem>` instead.
    pub fn export_binary(&self, subsystem: &Subsystem, binary: &str, export_path: Option<&Path>) -> Result<()> {
        let binary = self.resolve_binary(subsystem, binary)?;
        let binary_name = Path::new(&binary)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| Error::InvalidName { kind: "binary", name: binary.clone() })?;
        let export_dir = match export_path {
            Some(path) => path.to_path_buf(),
            None => home_dir()?.join(".local").join("bin"),
        };
        let dbox = self.dbox()?;

        if !export_dir.join(&binary_name).exists() {
            fs::create_dir_all(&export_dir)
                .map_err(|error| Error::io(format!("cannot create {}", export_dir.display()), error))?;
            return dbox.export(
                &subsystem.internal_name,
                false,
                &["--bin".into(), binary, "--export-path".into(), export_dir.to_string_lossy().into_owned()],
            );
        }

        let staging = private_temp_dir()?;
        let result = (|| {
            dbox.export(
                &subsystem.internal_name,
                false,
                &["--bin".into(), binary.clone(), "--export-path".into(), staging.to_string_lossy().into_owned()],
            )?;
            let target = export_dir.join(format!("{binary_name}-{}", subsystem.internal_name));
            fs::copy(staging.join(&binary_name), &target)
                .map_err(|error| Error::io(format!("cannot write {}", target.display()), error))?;
            set_executable(&target)
        })();
        let _ = fs::remove_dir_all(&staging);
        result
    }

    pub fn unexport_binary(&self, subsystem: &Subsystem, binary: &str) -> Result<()> {
        let binary = self.resolve_binary(subsystem, binary)?;
        self.dbox()?.export(&subsystem.internal_name, true, &["--bin".into(), binary])
    }
}

/// A fresh, owner-only directory under /tmp. /tmp is used (not the cache dir)
/// because containers with a custom home cannot see the host's home.
fn private_temp_dir() -> Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("apx-export-{}-{nanos}", std::process::id()));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|error| Error::io(format!("cannot create {}", dir.display()), error))?;
    Ok(dir)
}

fn set_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|error| Error::io(format!("cannot chmod {}", path.display()), error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_names_are_lowercase_with_dashes() {
        assert_eq!(internal_name_for("Dev Box"), "apx-dev-box");
        assert_eq!(internal_name_for("dev"), "apx-dev");
    }

    #[test]
    fn reserved_and_unsafe_names_are_rejected() {
        assert!(validate_subsystem_name("stacks").is_err());
        assert!(validate_subsystem_name("Man").is_err());
        assert!(validate_subsystem_name("a;rm -rf").is_err());
        assert!(validate_subsystem_name("dev").is_ok());
        assert!(validate_subsystem_name("my dev").is_ok());
    }

    #[test]
    fn label_escaping_round_trips() {
        assert_eq!(escape_label("My Stack"), "My\\ Stack");
        assert_eq!(unescape_label(&escape_label("My Stack")), "My Stack");
    }

    #[test]
    fn running_detection_matches_engine_status_text() {
        let mut subsystem = Subsystem { status: "Up 7 minutes".into(), ..Subsystem::default() };
        assert!(subsystem.is_running());
        subsystem.status = "running".into();
        assert!(subsystem.is_running());
        subsystem.status = "Exited (0) 2 hours ago".into();
        assert!(!subsystem.is_running());
    }
}
