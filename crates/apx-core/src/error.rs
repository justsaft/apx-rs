use std::fmt;
use std::io;

pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong inside apx-core.
///
/// Messages are intentionally plain English: the CLI wraps them in localized
/// context ("An error occurred while ...") where the original apx did so.
#[derive(Debug)]
pub enum Error {
    DistroboxNotInstalled,
    ContainerEngineNotFound,
    StackNotFound(String),
    PkgManagerNotFound(String),
    SubsystemNotFound(String),
    StackMissing { subsystem: String, stack: String },
    InvalidDefinition { kind: &'static str, reason: String },
    InvalidName { kind: &'static str, name: String },
    CannotRemoveBuiltIn(&'static str),
    CannotModifyBuiltIn(&'static str),
    Command { status: Option<i32>, stderr: String },
    Io { context: String, source: io::Error },
    Yaml(String),
    Json(String),
}

impl Error {
    pub fn io(context: impl Into<String>, source: io::Error) -> Self {
        Error::Io { context: context.into(), source }
    }

    /// Exit status of a failed child process, if this error came from one.
    pub fn child_exit_code(&self) -> Option<i32> {
        match self {
            Error::Command { status, .. } => *status,
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::DistroboxNotInstalled => write!(f, "distrobox is not installed"),
            Error::ContainerEngineNotFound => {
                write!(f, "container engine (docker or podman) not found")
            }
            Error::StackNotFound(_) => write!(f, "stack not found"),
            Error::PkgManagerNotFound(_) => write!(f, "package manager not found"),
            Error::SubsystemNotFound(_) => write!(f, "container not found"),
            Error::StackMissing { subsystem, stack } => {
                write!(f, "subsystem '{subsystem}' refers to stack '{stack}', which does not exist")
            }
            Error::InvalidDefinition { kind, reason } => write!(f, "invalid {kind} file: {reason}"),
            Error::InvalidName { kind, name } => write!(f, "invalid {kind} name '{name}'"),
            Error::CannotRemoveBuiltIn(kind) => write!(f, "cannot remove built-in {kind}"),
            Error::CannotModifyBuiltIn(kind) => write!(f, "cannot modify built-in {kind}"),
            Error::Command { status, stderr } => {
                let stderr = stderr.trim();
                match (stderr.is_empty(), status) {
                    (false, _) => write!(f, "{stderr}"),
                    (true, Some(code)) => write!(f, "exit status {code}"),
                    (true, None) => write!(f, "terminated by signal"),
                }
            }
            Error::Io { context, source } => write!(f, "{context}: {source}"),
            Error::Yaml(message) | Error::Json(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
