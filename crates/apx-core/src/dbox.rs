//! Thin wrapper around the `distrobox` script and the container engine.
//!
//! apx never talks to containers itself: it builds command lines for
//! distrobox (create / enter / stop / rm) and the engine (ps / start / events)
//! and runs them. Building and running are separate so the exact argument
//! lists can be unit-tested.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::config::{find_in_path, Config};
use crate::error::{Error, Result};

const NVIDIA_DEVICE: &str = "/dev/nvidia0";
const EXIT_STATUS_CTRL_D: i32 = 130;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Podman,
    Docker,
}

/// A program, its arguments and the environment it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl Invocation {
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args).envs(self.env.iter().map(|(key, value)| (key, value)));
        command
    }

    pub fn display(&self) -> String {
        let mut words = vec![self.program.display().to_string()];
        words.extend(self.args.iter().cloned());
        words.join(" ")
    }
}

/// What happens to the child's stdout/stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Straight to the user's terminal.
    Inherit,
    /// Return stdout; stderr is kept and becomes the error message on failure.
    Capture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub created_at: String,
    pub status: String,
    pub labels: BTreeMap<String, String>,
    pub names: Vec<String>,
}

/// Everything `distrobox create` needs for one subsystem.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateSpec {
    pub name: String,
    pub image: String,
    pub additional_packages: Vec<String>,
    pub home: Option<String>,
    pub labels: BTreeMap<String, String>,
    pub with_init: bool,
    pub unshared: bool,
    pub with_nvidia_integration: bool,
    pub hostname: Option<String>,
    pub additional_args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Dbox {
    distrobox: PathBuf,
    engine: Engine,
    engine_binary: PathBuf,
    storage_driver: String,
}

impl Dbox {
    pub fn new(config: &Config) -> Result<Dbox> {
        let (engine, engine_binary) = detect_engine()?;
        Ok(Dbox::with_binaries(resolve_distrobox(config)?, engine, engine_binary, &config.storage_driver))
    }

    pub fn with_binaries(
        distrobox: PathBuf,
        engine: Engine,
        engine_binary: PathBuf,
        storage_driver: &str,
    ) -> Dbox {
        Dbox { distrobox, engine, engine_binary, storage_driver: storage_driver.to_string() }
    }

    pub fn engine(&self) -> Engine {
        self.engine
    }

    fn environment(&self) -> Vec<(String, String)> {
        let mut env = vec![("DBX_SUDO_PROGRAM".to_string(), "pkexec".to_string())];
        if !self.storage_driver.is_empty() {
            let variable = match self.engine {
                Engine::Podman => "CONTAINER_STORAGE_DRIVER",
                Engine::Docker => "DOCKER_STORAGE_DRIVER",
            };
            env.push((variable.to_string(), self.storage_driver.clone()));
        }
        env
    }

    /// `distrobox <subcommand> [--additional-flags "<flags>"] <args>`
    ///
    /// The flags are passed *after* the subcommand because distrobox ignores
    /// them in front of subcommands such as `enter`.
    fn distrobox_invocation(&self, subcommand: &str, engine_flags: &[String], args: &[String]) -> Invocation {
        let mut all_args = vec![subcommand.to_string()];
        if !engine_flags.is_empty() {
            all_args.push("--additional-flags".to_string());
            all_args.push(engine_flags.join(" "));
        }
        all_args.extend_from_slice(args);
        Invocation { program: self.distrobox.clone(), args: all_args, env: self.environment() }
    }

    fn engine_invocation(&self, subcommand: &str, args: &[&str]) -> Invocation {
        let mut all_args = vec![subcommand.to_string()];
        all_args.extend(args.iter().map(|arg| arg.to_string()));
        Invocation { program: self.engine_binary.clone(), args: all_args, env: self.environment() }
    }

    pub fn run(&self, invocation: &Invocation, output: Output) -> Result<Vec<u8>> {
        if std::env::var("APX_VERBOSE").is_ok_and(|value| value == "1") {
            eprintln!("Running a command:\n\tCommand: {}", invocation.display());
        }

        let mut command = invocation.command();
        command.stdin(Stdio::inherit());

        match output {
            Output::Inherit => {
                let status = command
                    .status()
                    .map_err(|error| Error::io(format!("cannot run {}", invocation.program.display()), error))?;
                if status.success() {
                    Ok(Vec::new())
                } else {
                    Err(Error::Command { status: status.code(), stderr: String::new() })
                }
            }
            Output::Capture => {
                let result = command
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(|error| Error::io(format!("cannot run {}", invocation.program.display()), error))?;
                if result.status.success() {
                    Ok(result.stdout)
                } else {
                    Err(Error::Command {
                        status: result.status.code(),
                        stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
                    })
                }
            }
        }
    }

    /// Ctrl+D inside an interactive session exits with 130; that is not an error.
    fn run_interactive(&self, invocation: &Invocation, output: Output) -> Result<Vec<u8>> {
        match self.run(invocation, output) {
            Err(error) if error.child_exit_code() == Some(EXIT_STATUS_CTRL_D) => Ok(Vec::new()),
            other => other,
        }
    }

    pub fn list_containers(&self) -> Result<Vec<Container>> {
        let invocation = self.engine_invocation("ps", &["-a", "--no-trunc", "--format", "json"]);
        let output = self.run(&invocation, Output::Capture)?;
        let text = String::from_utf8_lossy(&output);
        match self.engine {
            Engine::Podman => parse_podman_containers(&text),
            Engine::Docker => parse_docker_containers(&text),
        }
    }

    pub fn find_container(&self, name: &str) -> Result<Container> {
        self.list_containers()?
            .into_iter()
            .find(|container| container.names.iter().any(|candidate| candidate == name))
            .ok_or_else(|| Error::SubsystemNotFound(name.to_string()))
    }

    pub fn create_invocation(&self, spec: &CreateSpec, nvidia_present: bool) -> Invocation {
        let mut args: Vec<String> = ["--image", &spec.image, "--name", &spec.name, "--no-entry", "--yes", "--pull"]
            .iter()
            .map(|arg| arg.to_string())
            .collect();

        if let Some(home) = spec.home.as_deref().filter(|home| !home.is_empty()) {
            args.extend(["--home".to_string(), home.to_string()]);
        }
        if nvidia_present && spec.with_nvidia_integration {
            args.push("--nvidia".to_string());
        }
        if spec.with_init {
            args.push("--init".to_string());
        }
        if spec.unshared {
            args.push("--unshare-all".to_string());
        }
        if let Some(hostname) = spec.hostname.as_deref().filter(|hostname| !hostname.is_empty()) {
            args.extend(["--hostname".to_string(), hostname.to_string()]);
        }
        if !spec.additional_packages.is_empty() {
            args.push("--additional-packages".to_string());
            args.push(spec.additional_packages.join(" "));
        }
        args.extend(spec.additional_args.iter().cloned());

        let mut engine_flags: Vec<String> =
            spec.labels.iter().map(|(key, value)| format!("--label={key}={value}")).collect();
        engine_flags.push("--label=manager=apx".to_string());

        self.distrobox_invocation("create", &engine_flags, &args)
    }

    pub fn create_container(&self, spec: &CreateSpec) -> Result<()> {
        let nvidia_present = Path::new(NVIDIA_DEVICE).exists();
        self.run(&self.create_invocation(spec, nvidia_present), Output::Inherit).map(|_| ())
    }

    pub fn remove_container(&self, name: &str) -> Result<()> {
        let invocation = self.distrobox_invocation("rm", &[], &["--force".to_string(), name.to_string()]);
        self.run(&invocation, Output::Capture).map(|_| ())
    }

    pub fn enter(&self, name: &str) -> Result<()> {
        let invocation = self.distrobox_invocation("enter", &[], &[name.to_string()]);
        self.run_interactive(&invocation, Output::Inherit).map(|_| ())
    }

    fn exec_invocation(&self, name: &str, command: &[String]) -> Invocation {
        let mut args = vec![name.to_string(), "--".to_string()];
        args.extend_from_slice(command);
        self.distrobox_invocation("enter", &[], &args)
    }

    /// Runs `command` inside the container, attached to the terminal.
    pub fn exec(&self, name: &str, command: &[String]) -> Result<()> {
        self.run_interactive(&self.exec_invocation(name, command), Output::Inherit).map(|_| ())
    }

    /// Runs `command` inside the container and returns its stdout.
    pub fn exec_capture(&self, name: &str, command: &[String]) -> Result<String> {
        let output = self.run_interactive(&self.exec_invocation(name, command), Output::Capture)?;
        Ok(String::from_utf8_lossy(&output).into_owned())
    }

    pub fn start(&self, name: &str) -> Result<()> {
        self.run(&self.engine_invocation("start", &[name]), Output::Capture).map(|_| ())
    }

    pub fn stop(&self, name: &str) -> Result<()> {
        let invocation = self.distrobox_invocation("stop", &[], &[name.to_string(), "--yes".to_string()]);
        self.run(&invocation, Output::Capture).map(|_| ())
    }

    /// Runs `distrobox-export` inside the container.
    pub fn export(&self, name: &str, delete: bool, args: &[String]) -> Result<()> {
        let mut command = vec!["distrobox-export".to_string()];
        if delete {
            command.push("--delete".to_string());
        }
        command.extend_from_slice(args);
        self.exec_capture(name, &command).map(|_| ())
    }

    /// Long-running command that prints one JSON object per container start/stop.
    pub fn events_invocation(&self) -> Invocation {
        let format = match self.engine {
            Engine::Podman => "json",
            Engine::Docker => "{{json .}}",
        };
        self.engine_invocation(
            "events",
            &["--filter", "type=container", "--filter", "event=start", "--filter", "event=die", "--format", format],
        )
    }
}

fn resolve_distrobox(config: &Config) -> Result<PathBuf> {
    if config.distrobox_path.exists() {
        return Ok(config.distrobox_path.clone());
    }
    find_in_path("distrobox").ok_or(Error::DistroboxNotInstalled)
}

fn detect_engine() -> Result<(Engine, PathBuf)> {
    if let Some(podman) = find_in_path("podman") {
        return Ok((Engine::Podman, podman));
    }
    if let Some(docker) = find_in_path("docker") {
        return Ok((Engine::Docker, docker));
    }
    Err(Error::ContainerEngineNotFound)
}

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct PodmanContainer {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "CreatedAt")]
    created_at: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "State")]
    state: String,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
    #[serde(rename = "Names")]
    names: Option<Vec<String>>,
}


pub(crate) fn parse_podman_containers(json: &str) -> Result<Vec<Container>> {
    let trimmed = json.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(Vec::new());
    }
    let containers: Vec<PodmanContainer> =
        serde_json::from_str(trimmed).map_err(|error| Error::Json(format!("cannot read container list: {error}")))?;

    Ok(containers
        .into_iter()
        .map(|container| Container {
            id: container.id,
            created_at: container.created_at,
            status: if container.status.is_empty() { container.state } else { container.status },
            labels: container.labels.unwrap_or_default(),
            names: container.names.unwrap_or_default(),
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct DockerContainer {
    #[serde(rename = "ID")]
    id: String,
    #[serde(rename = "CreatedAt")]
    created_at: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Labels")]
    labels: String,
    #[serde(rename = "Names")]
    names: String,
}


/// Docker prints one JSON object per line and flattens labels into `a=b,c=d`.
pub(crate) fn parse_docker_containers(text: &str) -> Result<Vec<Container>> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let row: DockerContainer = serde_json::from_str(line)
                .map_err(|error| Error::Json(format!("cannot read container list: {error}")))?;
            let labels = row
                .labels
                .split(',')
                .filter_map(|pair| pair.split_once('='))
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect();
            Ok(Container {
                id: row.id,
                created_at: row.created_at,
                status: row.status,
                labels,
                names: row.names.split(',').map(str::to_string).collect(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dbox(engine: Engine) -> Dbox {
        Dbox::with_binaries("/opt/distrobox".into(), engine, "/usr/bin/podman".into(), "overlay")
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn create_command_matches_the_original_argument_layout() {
        let spec = CreateSpec {
            name: "apx-dev".into(),
            image: "ghcr.io/vanilla-os/dev:main".into(),
            additional_packages: strings(&["vim", "git"]),
            home: Some("/data/home".into()),
            labels: BTreeMap::from([("name".into(), "dev".into()), ("stack".into(), "vanilla-dev".into())]),
            with_init: true,
            with_nvidia_integration: true,
            ..CreateSpec::default()
        };

        let invocation = dbox(Engine::Podman).create_invocation(&spec, true);

        assert_eq!(invocation.program, Path::new("/opt/distrobox"));
        assert_eq!(
            invocation.args,
            strings(&[
                "create",
                "--additional-flags",
                "--label=name=dev --label=stack=vanilla-dev --label=manager=apx",
                "--image",
                "ghcr.io/vanilla-os/dev:main",
                "--name",
                "apx-dev",
                "--no-entry",
                "--yes",
                "--pull",
                "--home",
                "/data/home",
                "--nvidia",
                "--init",
                "--additional-packages",
                "vim git",
            ])
        );
    }

    #[test]
    fn nvidia_flag_needs_both_a_gpu_and_the_integration_setting() {
        let mut spec = CreateSpec { name: "n".into(), image: "i".into(), ..CreateSpec::default() };
        spec.with_nvidia_integration = true;
        assert!(!dbox(Engine::Podman).create_invocation(&spec, false).args.contains(&"--nvidia".to_string()));
        spec.with_nvidia_integration = false;
        assert!(!dbox(Engine::Podman).create_invocation(&spec, true).args.contains(&"--nvidia".to_string()));
    }

    #[test]
    fn exec_puts_the_container_before_the_double_dash() {
        let invocation = dbox(Engine::Podman).exec_invocation("apx-dev", &strings(&["sudo", "apt", "update"]));
        assert_eq!(invocation.args, strings(&["enter", "apx-dev", "--", "sudo", "apt", "update"]));
    }

    #[test]
    fn environment_selects_the_storage_driver_variable_for_the_engine() {
        let podman = dbox(Engine::Podman).environment();
        assert!(podman.contains(&("CONTAINER_STORAGE_DRIVER".into(), "overlay".into())));
        assert!(podman.contains(&("DBX_SUDO_PROGRAM".into(), "pkexec".into())));
        let docker = dbox(Engine::Docker).environment();
        assert!(docker.contains(&("DOCKER_STORAGE_DRIVER".into(), "overlay".into())));
    }

    #[test]
    fn podman_json_with_null_labels_and_names_parses() {
        let json = r#"[
            {"Id":"abc","CreatedAt":"now","Status":"Up 3 minutes","Labels":{"manager":"apx","name":"dev"},"Names":["apx-dev"]},
            {"Id":"def","Status":"","State":"exited","Labels":null,"Names":null}
        ]"#;
        let containers = parse_podman_containers(json).unwrap();
        assert_eq!(containers.len(), 2);
        assert_eq!(containers[0].labels["name"], "dev");
        assert_eq!(containers[0].names, ["apx-dev"]);
        assert_eq!(containers[1].status, "exited");
        assert!(containers[1].labels.is_empty());
    }

    #[test]
    fn empty_engine_output_means_no_containers() {
        assert!(parse_podman_containers("").unwrap().is_empty());
        assert!(parse_podman_containers("null").unwrap().is_empty());
        assert!(parse_docker_containers("\n").unwrap().is_empty());
    }

    #[test]
    fn docker_labels_keep_values_that_contain_equals_signs() {
        let row = r#"{"ID":"1","Status":"Up","Labels":"manager=apx,name=dev,opts=a=b","Names":"apx-dev"}"#;
        let containers = parse_docker_containers(row).unwrap();
        assert_eq!(containers[0].labels["opts"], "a=b");
        assert_eq!(containers[0].names, ["apx-dev"]);
    }
}
