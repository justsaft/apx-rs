//! How a failed command ends: an optional message for stderr and an exit code.

use apx_core::Error;

use crate::i18n::{t, tf};

#[derive(Debug)]
pub struct Failure {
    pub message: Option<String>,
    pub code: i32,
}

pub type Outcome = Result<(), Failure>;

impl Failure {
    pub fn message(text: impl Into<String>) -> Failure {
        Failure { message: Some(text.into()), code: 1 }
    }

    /// Exit with `code` without printing anything (the child already said what it had to).
    pub fn silent(code: i32) -> Failure {
        Failure { message: None, code }
    }

    pub fn with_code(self, code: i32) -> Failure {
        Failure { code, ..self }
    }

    /// Wraps the failure's message in a sentence such as "An error occurred while ...: %s".
    /// Failures that carry no message of their own (a child's exit code) stay as they are.
    pub fn in_context(self, context_key: &str) -> Failure {
        match self.message {
            Some(inner) => Failure { message: Some(tf(context_key, &[&inner])), code: self.code },
            None => self,
        }
    }
}

pub fn describe(error: &Error) -> String {
    match error {
        Error::DistroboxNotInstalled => tf("apx.errors.coreMissing", &[&"distrobox"]),
        Error::ContainerEngineNotFound => tf("apx.errors.coreMissing", &[&"podman, docker"]),
        Error::StackNotFound(name) => tf("apx.errors.stackNotFound", &[name]),
        Error::PkgManagerNotFound(name) => tf("apx.errors.pkgManagerNotFound", &[name]),
        Error::SubsystemNotFound(name) => tf("apx.errors.subsystemNotFound", &[name]),
        Error::StackMissing { stack, .. } => tf("apx.errors.stackMissing", &[stack]),
        Error::InvalidName { name, .. } => tf("apx.errors.invalidName", &[name]),
        Error::CannotRemoveBuiltIn(kind) => tf("apx.errors.cannotRemoveBuiltIn", &[kind]),
        Error::CannotModifyBuiltIn("stack") => t("stacks.update.error.builtIn"),
        Error::CannotModifyBuiltIn(_) => t("pkgmanagers.update.error.builtIn"),
        other => other.to_string(),
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        match &error {
            // Commands attached to the terminal have already printed their own
            // diagnostics; pass the exit code on like a shell would.
            Error::Command { status, stderr } if stderr.trim().is_empty() => Failure::silent(status.unwrap_or(1)),
            Error::Command { status, .. } => {
                Failure { message: Some(describe(&error)), code: status.unwrap_or(1) }
            }
            Error::CannotModifyBuiltIn(_) => Failure::message(describe(&error)).with_code(126),
            _ => Failure::message(describe(&error)),
        }
    }
}

impl From<String> for Failure {
    fn from(text: String) -> Failure {
        Failure::message(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attached_child_failures_pass_the_exit_code_through_quietly() {
        let failure = Failure::from(Error::Command { status: Some(7), stderr: String::new() });
        assert_eq!(failure.code, 7);
        assert!(failure.message.is_none());
    }

    #[test]
    fn captured_child_failures_show_their_stderr() {
        let failure = Failure::from(Error::Command { status: Some(2), stderr: "boom\n".into() });
        assert_eq!(failure.message.as_deref(), Some("boom"));
        assert_eq!(failure.code, 2);
    }

    #[test]
    fn built_in_modification_uses_exit_code_126() {
        assert_eq!(Failure::from(Error::CannotModifyBuiltIn("stack")).code, 126);
    }

    #[test]
    fn context_wraps_messages_only() {
        let wrapped = Failure::message("nope").in_context("runtimeCommand.error.enteringContainer");
        assert_eq!(wrapped.message.as_deref(), Some("An error occurred while entering the container: nope"));
        assert!(Failure::silent(3).in_context("runtimeCommand.error.enteringContainer").message.is_none());
    }
}
