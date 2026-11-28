use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result};

const DEFAULT_APX_PATH: &str = "/usr/share/apx";
const DEFAULT_DISTROBOX_PATH: &str = "/usr/share/apx/distrobox/distrobox";
const DEFAULT_STORAGE_DRIVER: &str = "overlay";
const SYSTEM_CONFIG_FILE: &str = "/etc/apx/apx.json";

/// Resolved apx configuration and the directories derived from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub apx_path: PathBuf,
    pub distrobox_path: PathBuf,
    pub storage_driver: String,
    pub stacks_path: PathBuf,
    pub user_stacks_path: PathBuf,
    pub pkgmanagers_path: PathBuf,
    pub user_pkgmanagers_path: PathBuf,
}

/// On-disk shape of `apx.json`. Every key is optional so partial overrides work.
#[derive(Debug, Default, Deserialize)]
struct ConfigFile {
    #[serde(rename = "apxPath")]
    apx_path: Option<String>,
    #[serde(rename = "distroboxPath")]
    distrobox_path: Option<String>,
    #[serde(rename = "storageDriver")]
    storage_driver: Option<String>,
}

impl Config {
    /// Loads defaults, then `/etc/apx/apx.json`, then the per-user file.
    /// `APX_CONFIG` replaces both files, which keeps tests hermetic.
    pub fn load() -> Result<Config> {
        let mut file = ConfigFile::default();

        let sources = match env::var_os("APX_CONFIG") {
            Some(path) => vec![PathBuf::from(path)],
            None => vec![PathBuf::from(SYSTEM_CONFIG_FILE), user_config_file()?],
        };
        for source in sources {
            if let Some(overrides) = read_config_file(&source)? {
                file.apx_path = overrides.apx_path.or(file.apx_path);
                file.distrobox_path = overrides.distrobox_path.or(file.distrobox_path);
                file.storage_driver = overrides.storage_driver.or(file.storage_driver);
            }
        }

        Ok(Config::new(
            file.apx_path.unwrap_or_else(|| DEFAULT_APX_PATH.into()),
            file.distrobox_path.unwrap_or_else(|| DEFAULT_DISTROBOX_PATH.into()),
            file.storage_driver.unwrap_or_else(|| DEFAULT_STORAGE_DRIVER.into()),
            &user_data_dir()?,
        ))
    }

    pub fn new(
        apx_path: impl Into<PathBuf>,
        distrobox_path: impl Into<PathBuf>,
        storage_driver: impl Into<String>,
        user_data_dir: &Path,
    ) -> Config {
        let apx_path = apx_path.into();
        let user_apx_path = user_data_dir.join("apx");
        Config {
            stacks_path: apx_path.join("stacks"),
            pkgmanagers_path: apx_path.join("package-managers"),
            user_stacks_path: user_apx_path.join("stacks"),
            user_pkgmanagers_path: user_apx_path.join("package-managers"),
            apx_path,
            distrobox_path: distrobox_path.into(),
            storage_driver: storage_driver.into(),
        }
    }
}

fn read_config_file(path: &Path) -> Result<Option<ConfigFile>> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io(format!("cannot read {}", path.display()), error)),
    };
    serde_json::from_str(&contents)
        .map(Some)
        .map_err(|error| Error::Json(format!("invalid configuration {}: {error}", path.display())))
}

pub fn home_dir() -> Result<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            Error::io("cannot determine home directory", std::io::Error::other("$HOME is not set"))
        })
}

pub fn user_data_dir() -> Result<PathBuf> {
    match env::var_os("XDG_DATA_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => Ok(home_dir()?.join(".local").join("share")),
    }
}

/// Where the Flatpak build of Apx GUI keeps its data (its `XDG_DATA_HOME`).
pub fn flatpak_data_dir() -> Result<PathBuf> {
    Ok(home_dir()?.join(".var").join("app").join("org.vanillaos.ApxGUI").join("data"))
}

fn user_config_file() -> Result<PathBuf> {
    let config_dir = match env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => home_dir()?.join(".config"),
    };
    Ok(config_dir.join("apx").join("apx.json"))
}

/// Finds an executable on `PATH`.
pub fn find_in_path(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable_file(candidate))
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_all_paths_from_the_two_roots() {
        let config = Config::new("/usr/share/apx", "/x/distrobox", "overlay", Path::new("/home/u/.local/share"));
        assert_eq!(config.stacks_path, Path::new("/usr/share/apx/stacks"));
        assert_eq!(config.pkgmanagers_path, Path::new("/usr/share/apx/package-managers"));
        assert_eq!(config.user_stacks_path, Path::new("/home/u/.local/share/apx/stacks"));
        assert_eq!(config.user_pkgmanagers_path, Path::new("/home/u/.local/share/apx/package-managers"));
    }

    #[test]
    fn partial_config_file_parses() {
        let parsed: ConfigFile = serde_json::from_str(r#"{"storageDriver": "vfs"}"#).unwrap();
        assert_eq!(parsed.storage_driver.as_deref(), Some("vfs"));
        assert!(parsed.apx_path.is_none());
    }
}
