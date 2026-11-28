//! End-to-end tests: the real `apx` binary against shell shims standing in for
//! distrobox and podman. The shims record their arguments in `calls.log`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("apx-cli-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["home", "share/stacks", "share/package-managers", "bin"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let sandbox = Sandbox { root };

        fs::write(
            sandbox.root.join("config.json"),
            format!(
                r#"{{"apxPath":"{0}/share","distroboxPath":"{0}/bin/distrobox","storageDriver":"overlay"}}"#,
                sandbox.root.display()
            ),
        )
        .unwrap();
        fs::write(
            sandbox.root.join("share/package-managers/apt.yml"),
            "model: 2\nname: apt\nneedsudo: true\ncmdautoremove: apt autoremove -y\ncmdclean: apt clean\ncmdinstall: apt install -y\ncmdlist: apt list\ncmdpurge: apt purge -y\ncmdremove: apt remove -y\ncmdsearch: apt search\ncmdshow: apt show\ncmdupdate: apt update\ncmdupgrade: apt upgrade -y\nbuiltin: true\n",
        )
        .unwrap();
        fs::write(
            sandbox.root.join("share/stacks/base.yml"),
            "name: base\nbase: ubuntu:24.04\npackages: [curl]\npkgmanager: apt\nbuiltin: true\n",
        )
        .unwrap();

        sandbox.script("bin/distrobox", "echo \"distrobox $*\" >> \"$APX_TEST_LOG\"\ncase \"$*\" in *false*) exit 3;; esac\n");
        sandbox.script(
            "bin/podman",
            "echo \"podman $*\" >> \"$APX_TEST_LOG\"\ncase \"$1\" in ps) cat \"$APX_TEST_ROOT/containers.json\";; esac\n",
        );
        fs::write(sandbox.root.join("containers.json"), "[]").unwrap();
        sandbox
    }

    fn script(&self, relative: &str, body: &str) {
        let path = self.root.join(relative);
        fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn set_containers(&self, json: &str) {
        fs::write(self.root.join("containers.json"), json).unwrap();
    }

    fn apx(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_apx"))
            .args(args)
            .env_clear()
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.root.display()))
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("home/data"))
            .env("APX_CONFIG", self.root.join("config.json"))
            .env("APX_ALLOW_ROOT", "1")
            .env("APX_TEST_LOG", self.calls_log())
            .env("APX_TEST_ROOT", &self.root)
            .env("LANG", "C")
            .output()
            .unwrap()
    }

    fn calls_log(&self) -> PathBuf {
        self.root.join("calls.log")
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.calls_log()).unwrap_or_default()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const DEV_CONTAINER: &str = r#"[{"Id":"abc","Names":["apx-dev"],"Status":"Up 2 hours","Labels":{"manager":"apx","name":"dev","stack":"base","nvidia":"true"}}]"#;

#[test]
fn version_and_help_work_without_any_container_engine() {
    let sandbox = Sandbox::new("help");
    let version = sandbox.apx(&["--version"]);
    assert!(version.status.success());
    assert!(stdout(&version).starts_with("apx "));

    let help = sandbox.apx(&[]);
    assert!(help.status.success());
    let text = stdout(&help);
    assert!(text.contains("stacks") && text.contains("subsystems") && text.contains("pkgmanagers"));

    let group_help = sandbox.apx(&["stacks", "new", "--help"]);
    assert!(stdout(&group_help).contains("--pkg-manager"));
}

#[test]
fn stack_lifecycle() {
    let sandbox = Sandbox::new("stacks");

    let created = sandbox.apx(&["stacks", "new", "-y", "-n", "dev", "-b", "debian:12", "-k", "apt", "-p", "git vim"]);
    assert!(created.status.success(), "{}", stderr(&created));

    let listed = sandbox.apx(&["stacks", "list", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&listed)).unwrap();
    let names: Vec<&str> = json.as_array().unwrap().iter().map(|stack| stack["Name"].as_str().unwrap()).collect();
    assert_eq!(names, ["dev", "base"]);
    assert_eq!(json[0]["Packages"], serde_json::json!(["git", "vim"]));
    assert_eq!(json[0]["BuiltIn"], false);
    assert_eq!(json[1]["BuiltIn"], true);

    let duplicate = sandbox.apx(&["stacks", "new", "-y", "-n", "dev", "-b", "x", "-k", "apt"]);
    assert_eq!(duplicate.status.code(), Some(1));

    // `-y` keeps what is not given instead of failing.
    let updated = sandbox.apx(&["stacks", "update", "-y", "dev", "-b", "debian:13"]);
    assert!(updated.status.success(), "{}", stderr(&updated));
    let shown = stdout(&sandbox.apx(&["stacks", "show", "dev"]));
    assert!(shown.contains("debian:13") && shown.contains("git, vim") && shown.contains("apt"), "{shown}");

    let built_in = sandbox.apx(&["stacks", "update", "-y", "base", "-b", "x"]);
    assert_eq!(built_in.status.code(), Some(126));

    let out_dir = sandbox.root.join("exported");
    let exported = sandbox.apx(&["stacks", "export", "-n", "dev", "-o", out_dir.to_str().unwrap()]);
    assert!(exported.status.success(), "{}", stderr(&exported));
    assert!(Path::new(&out_dir).join("dev.yml").exists());

    let removed = sandbox.apx(&["stacks", "rm", "-f", "dev"]);
    assert!(removed.status.success(), "{}", stderr(&removed));
    let imported = sandbox.apx(&["stacks", "import", "-i", out_dir.join("dev.yml").to_str().unwrap()]);
    assert!(imported.status.success(), "{}", stderr(&imported));
    assert!(stdout(&sandbox.apx(&["stacks", "list"])).contains("dev"));

    let missing = sandbox.apx(&["stacks", "import", "-i", "/nonexistent.yml"]);
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn stacks_and_package_managers_import_from_the_flatpak_data_dir() {
    let sandbox = Sandbox::new("flatpak");
    let data = sandbox.root.join("home/.var/app/org.vanillaos.ApxGUI/data/apx");
    fs::create_dir_all(data.join("stacks")).unwrap();
    fs::create_dir_all(data.join("package-managers")).unwrap();
    fs::write(data.join("stacks/ai.yml"), "name: ai\nbase: ubuntu:24.04\npackages: [git]\n").unwrap();
    fs::write(data.join("stacks/base.yml"), "name: base\nbase: other\npkgmanager: apt\n").unwrap();
    fs::write(data.join("package-managers/mine.yml"), "name: mine\nmodel: 1\ncmdinstall: mine add\n").unwrap();

    let stacks = sandbox.apx(&["stacks", "import", "--flatpak"]);
    assert!(stacks.status.success(), "{}", stderr(&stacks));
    assert!(stderr(&stacks).contains("Imported stacks: ai"), "{}", stderr(&stacks));
    assert!(stderr(&stacks).contains("Skipped"), "{}", stderr(&stacks));

    let managers = sandbox.apx(&["pkgmanagers", "import", "-f"]);
    assert!(managers.status.success(), "{}", stderr(&managers));

    let listed = sandbox.apx(&["stacks", "list", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&listed)).unwrap();
    assert_eq!(json[0]["Name"], "ai");
    assert_eq!(json[0]["PkgManager"], "apt");

    let again = sandbox.apx(&["stacks", "import", "--flatpak"]);
    assert!(!stderr(&again).contains("Imported"), "{}", stderr(&again));
}

#[test]
fn unknown_flags_and_names_are_rejected() {
    let sandbox = Sandbox::new("invalid");
    assert_eq!(sandbox.apx(&["stacks", "list", "--bogus"]).status.code(), Some(1));
    let bad_name = sandbox.apx(&["stacks", "new", "-y", "-n", "../evil", "-b", "x", "-k", "apt"]);
    assert_eq!(bad_name.status.code(), Some(1));
    assert!(!sandbox.root.join("evil.yml").exists());
}

#[test]
fn package_manager_lifecycle() {
    let sandbox = Sandbox::new("pkgmanagers");
    let created = sandbox.apx(&[
        "pkgmanagers", "new", "-y", "-n", "zyp", "--need-sudo", "-i", "zypper install", "-u", "zypper refresh",
        "-r", "zypper remove", "-c", "zypper clean", "-l", "zypper se -i", "-s", "zypper search", "-w", "zypper info",
        "-U", "zypper update",
    ]);
    assert!(created.status.success(), "{}", stderr(&created));

    let json: serde_json::Value = serde_json::from_str(&stdout(&sandbox.apx(&["pkgmanagers", "list", "--json"]))).unwrap();
    let zyp = json.as_array().unwrap().iter().find(|manager| manager["Name"] == "zyp").unwrap();
    assert_eq!(zyp["NeedSudo"], true);
    assert_eq!(zyp["CmdPurge"], "zypper remove", "purge falls back to remove under -y");

    // Changing one command keeps everything else, including the sudo setting.
    let updated = sandbox.apx(&["pkgmanagers", "update", "-y", "zyp", "-c", "zypper clean --all"]);
    assert!(updated.status.success(), "{}", stderr(&updated));
    let json: serde_json::Value = serde_json::from_str(&stdout(&sandbox.apx(&["pkgmanagers", "list", "--json"]))).unwrap();
    let zyp = json.as_array().unwrap().iter().find(|manager| manager["Name"] == "zyp").unwrap();
    assert_eq!(zyp["CmdClean"], "zypper clean --all");
    assert_eq!(zyp["NeedSudo"], true);

    sandbox.apx(&["pkgmanagers", "update", "-y", "zyp", "--need-sudo", "false"]);
    assert!(stdout(&sandbox.apx(&["pkgmanagers", "show", "zyp"])).contains("false"));

    let in_use = sandbox.apx(&["pkgmanagers", "rm", "-f", "apt"]);
    assert_eq!(in_use.status.code(), Some(1), "apt is used by the base stack");
    assert!(sandbox.apx(&["pkgmanagers", "rm", "-f", "zyp"]).status.success());
}

#[test]
fn subsystem_commands_run_inside_the_container() {
    let sandbox = Sandbox::new("runtime");
    sandbox.set_containers(DEV_CONTAINER);

    let listed = stdout(&sandbox.apx(&["subsystems", "list"]));
    assert!(listed.contains("dev") && listed.contains("base") && listed.contains("Up 2 hours"), "{listed}");

    let installed = sandbox.apx(&["dev", "install", "--no-install-recommends", "firefox"]);
    assert!(installed.status.success(), "{}", stderr(&installed));
    let calls = sandbox.calls();
    assert!(calls.contains("distrobox enter apx-dev -- sudo apt install -y --no-install-recommends firefox"), "{calls}");
    assert!(calls.contains("distrobox-export --app firefox --export-label on dev"), "{calls}");

    let no_packages = sandbox.apx(&["dev", "install"]);
    assert_eq!(no_packages.status.code(), Some(1));

    let update = sandbox.apx(&["dev", "update"]);
    assert!(update.status.success());
    assert!(sandbox.calls().contains("enter apx-dev -- sudo apt update"));

    let failing = sandbox.apx(&["dev", "run", "false"]);
    assert_eq!(failing.status.code(), Some(3), "exit codes of commands pass through");
    assert!(stderr(&failing).is_empty(), "{}", stderr(&failing));

    let ran = sandbox.apx(&["dev", "run", "ls", "-la"]);
    assert!(ran.status.success());
    assert!(sandbox.calls().contains("enter apx-dev -- ls -la"));

    let both = sandbox.apx(&["dev", "export", "-a", "x", "-b", "y"]);
    assert_eq!(both.status.code(), Some(1));

    let unknown = sandbox.apx(&["nothere", "update"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("nothere"));
}

#[test]
fn subsystem_creation_passes_stack_and_labels_to_distrobox() {
    let sandbox = Sandbox::new("create");
    let created = sandbox.apx(&["subsystems", "new", "-n", "My Box", "-s", "base", "-i"]);
    assert!(created.status.success(), "{}", stderr(&created));
    let calls = sandbox.calls();
    let create_line = calls.lines().find(|line| line.starts_with("distrobox create")).expect(&calls);
    assert!(create_line.contains("--name apx-my-box"), "{create_line}");
    assert!(create_line.contains("ubuntu:24.04"), "{create_line}");
    assert!(create_line.contains("name=My\\ Box"), "{create_line}");
    assert!(create_line.contains("--init"), "{create_line}");

    let reserved = sandbox.apx(&["subsystems", "new", "-n", "stacks", "-s", "base"]);
    assert_eq!(reserved.status.code(), Some(1));
}

#[test]
fn man_page_is_printed() {
    let sandbox = Sandbox::new("man");
    let page = stdout(&sandbox.apx(&["man"]));
    assert!(page.starts_with(".TH APX"));
}
