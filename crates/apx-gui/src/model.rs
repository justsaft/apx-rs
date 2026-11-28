//! What the sidebar lists and the editor opens.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Subsystem,
    Stack,
    PkgManager,
}

/// Identifies an open tab or a sidebar row. Names are only unique within a kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub kind: Kind,
    pub name: String,
}

impl Key {
    pub fn new(kind: Kind, name: &str) -> Key {
        Key { kind, name: name.to_string() }
    }
}

impl Kind {
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Subsystem => "utilities-terminal-symbolic",
            Kind::Stack => "application-x-addon-symbolic",
            Kind::PkgManager => "insert-object-symbolic",
        }
    }
}
