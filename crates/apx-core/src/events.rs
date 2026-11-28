//! Parsing of container lifecycle events, used by the GUI to keep its status
//! indicators current without polling.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerState {
    Started,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerEvent {
    pub container: String,
    pub state: ContainerState,
}

/// Understands both podman's (`Name`, `Status`) and docker's
/// (`Actor.Attributes.name`, `status`) event JSON.
pub fn parse_event_line(line: &str) -> Option<ContainerEvent> {
    let event: Value = serde_json::from_str(line.trim()).ok()?;

    let status = ["Status", "status", "Action", "action"]
        .iter()
        .find_map(|key| event.get(*key).and_then(Value::as_str))?;
    let state = match status {
        "start" => ContainerState::Started,
        "die" | "died" => ContainerState::Stopped,
        _ => return None,
    };

    let container = event
        .get("Name")
        .and_then(Value::as_str)
        .or_else(|| event.pointer("/Actor/Attributes/name").and_then(Value::as_str))
        .or_else(|| event.pointer("/Attributes/name").and_then(Value::as_str))?;

    Some(ContainerEvent { container: container.to_string(), state })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn podman_event() {
        let line = r#"{"Name":"apx-dev","Status":"start","Type":"container","Time":"2026-10-27T10:00:00Z"}"#;
        assert_eq!(
            parse_event_line(line),
            Some(ContainerEvent { container: "apx-dev".into(), state: ContainerState::Started })
        );
    }

    #[test]
    fn docker_event() {
        let line = r#"{"status":"die","Type":"container","Action":"die","Actor":{"ID":"1","Attributes":{"name":"apx-dev"}}}"#;
        assert_eq!(
            parse_event_line(line),
            Some(ContainerEvent { container: "apx-dev".into(), state: ContainerState::Stopped })
        );
    }

    #[test]
    fn unrelated_or_malformed_lines_are_ignored() {
        assert_eq!(parse_event_line(r#"{"Name":"x","Status":"attach"}"#), None);
        assert_eq!(parse_event_line("not json"), None);
        assert_eq!(parse_event_line(r#"{"Status":"start"}"#), None);
    }
}
