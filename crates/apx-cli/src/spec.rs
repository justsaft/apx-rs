//! The command tree as data: names, flags and the localisation keys of their
//! help texts. The parser and the help renderer both read it, so they cannot
//! drift apart.

use crate::i18n::{t, tf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagKind {
    /// `--flag`
    Switch,
    /// `--flag`, `--flag=false`, `--flag false` (the GUI passes explicit booleans)
    OptionalBool,
    /// `--flag VALUE`; the payload is the placeholder shown in help.
    Value(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct FlagSpec {
    pub short: Option<char>,
    pub long: &'static str,
    pub kind: FlagKind,
    pub help_key: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ArgSpec {
    pub name: &'static str,
    pub help_key: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub about_key: &'static str,
    pub flags: &'static [FlagSpec],
    pub arg: Option<ArgSpec>,
    pub subcommands: &'static [Command],
}

const fn switch(short: char, long: &'static str, help_key: &'static str) -> FlagSpec {
    FlagSpec { short: Some(short), long, kind: FlagKind::Switch, help_key }
}

const fn optional_bool(short: char, long: &'static str, help_key: &'static str) -> FlagSpec {
    FlagSpec { short: Some(short), long, kind: FlagKind::OptionalBool, help_key }
}

const fn value(short: char, long: &'static str, placeholder: &'static str, help_key: &'static str) -> FlagSpec {
    FlagSpec { short: Some(short), long, kind: FlagKind::Value(placeholder), help_key }
}

const fn arg(name: &'static str, help_key: &'static str) -> Option<ArgSpec> {
    Some(ArgSpec { name, help_key })
}

const fn leaf(name: &'static str, about_key: &'static str, flags: &'static [FlagSpec], arg: Option<ArgSpec>) -> Command {
    Command { name, aliases: &[], about_key, flags, arg, subcommands: &[] }
}

const fn group(name: &'static str, about_key: &'static str, subcommands: &'static [Command]) -> Command {
    Command { name, aliases: &[], about_key, flags: &[], arg: None, subcommands }
}

const JSON_STACKS: FlagSpec = switch('j', "json", "apx.cmd.stacks.list.options.json");
const JSON_PKGMANAGERS: FlagSpec = switch('j', "json", "apx.cmd.pkgmanagers.list.options.json");
const JSON_SUBSYSTEMS: FlagSpec = switch('j', "json", "apx.cmd.subsystem.list.options.json");

// Stacks

const STACKS_NEW_FLAGS: &[FlagSpec] = &[
    switch('y', "no-prompt", "apx.cmd.stacks.new.options.noPrompt"),
    value('n', "name", "NAME", "apx.cmd.stacks.new.options.name"),
    value('b', "base", "IMAGE", "apx.cmd.stacks.new.options.base"),
    value('p', "packages", "PACKAGES", "apx.cmd.stacks.new.options.packages"),
    value('k', "pkg-manager", "NAME", "apx.cmd.stacks.new.options.pkgManager"),
];

const STACKS_UPDATE_FLAGS: &[FlagSpec] = &[
    switch('y', "no-prompt", "apx.cmd.stacks.update.options.noPrompt"),
    value('n', "name", "NAME", "apx.cmd.stacks.update.options.name"),
    value('b', "base", "IMAGE", "apx.cmd.stacks.update.options.base"),
    value('p', "packages", "PACKAGES", "apx.cmd.stacks.update.options.packages"),
    value('k', "pkg-manager", "NAME", "apx.cmd.stacks.update.options.pkgManager"),
];

const STACKS_REMOVE_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.stacks.rm.options.name"),
    switch('f', "force", "apx.cmd.stacks.rm.options.force"),
];

const STACKS_EXPORT_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.stacks.export.options.name"),
    value('o', "output", "PATH", "apx.cmd.stacks.export.options.output"),
];

const STACKS_IMPORT_FLAGS: &[FlagSpec] = &[
    value('i', "input", "PATH", "apx.cmd.stacks.import.options.input"),
    switch('f', "flatpak", "apx.cmd.import.options.flatpak"),
];

pub const STACKS: Command = group(
    "stacks",
    "apx.cmd.stacks",
    &[
        leaf("list", "apx.cmd.stacks.list", &[JSON_STACKS], None),
        leaf("show", "apx.cmd.stacks.show", &[], arg("stack", "apx.arg.stack")),
        leaf("new", "apx.cmd.stacks.new", STACKS_NEW_FLAGS, None),
        leaf("update", "apx.cmd.stacks.update", STACKS_UPDATE_FLAGS, arg("stack", "apx.arg.stack")),
        leaf("rm", "apx.cmd.stacks.rm", STACKS_REMOVE_FLAGS, arg("stack", "apx.arg.stack")),
        leaf("export", "apx.cmd.stacks.export", STACKS_EXPORT_FLAGS, arg("stack", "apx.arg.stack")),
        leaf("import", "apx.cmd.stacks.import", STACKS_IMPORT_FLAGS, arg("path", "apx.cmd.stacks.import.options.input")),
    ],
);

// Package managers

const PKGMANAGER_DEFINITION_FLAGS: &[FlagSpec] = &[
    switch('y', "no-prompt", "apx.cmd.pkgmanagers.new.options.noPrompt"),
    value('n', "name", "NAME", "apx.cmd.pkgmanagers.new.options.name"),
    optional_bool('S', "need-sudo", "apx.cmd.pkgmanagers.new.options.needSudo"),
    value('a', "autoremove", "COMMAND", "apx.cmd.pkgmanagers.new.options.autoremove"),
    value('c', "clean", "COMMAND", "apx.cmd.pkgmanagers.new.options.clean"),
    value('i', "install", "COMMAND", "apx.cmd.pkgmanagers.new.options.install"),
    value('l', "list", "COMMAND", "apx.cmd.pkgmanagers.new.options.list"),
    value('p', "purge", "COMMAND", "apx.cmd.pkgmanagers.new.options.purge"),
    value('r', "remove", "COMMAND", "apx.cmd.pkgmanagers.new.options.remove"),
    value('s', "search", "COMMAND", "apx.cmd.pkgmanagers.new.options.search"),
    value('w', "show", "COMMAND", "apx.cmd.pkgmanagers.new.options.show"),
    value('u', "update", "COMMAND", "apx.cmd.pkgmanagers.new.options.update"),
    value('U', "upgrade", "COMMAND", "apx.cmd.pkgmanagers.new.options.upgrade"),
];

const PKGMANAGERS_REMOVE_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.pkgmanagers.rm.options.name"),
    switch('f', "force", "apx.cmd.pkgmanagers.rm.options.force"),
];

const PKGMANAGERS_EXPORT_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.pkgmanagers.export.options.name"),
    value('o', "output", "PATH", "apx.cmd.pkgmanagers.export.options.output"),
];

const PKGMANAGERS_IMPORT_FLAGS: &[FlagSpec] = &[
    value('i', "input", "PATH", "apx.cmd.pkgmanagers.import.options.input"),
    switch('f', "flatpak", "apx.cmd.import.options.flatpak"),
];

pub const PKGMANAGERS: Command = group(
    "pkgmanagers",
    "apx.cmd.pkgmanagers",
    &[
        leaf("list", "apx.cmd.pkgmanagers.list", &[JSON_PKGMANAGERS], None),
        leaf("show", "apx.cmd.pkgmanagers.show", &[], arg("pkgmanager", "apx.arg.pkgmanager")),
        leaf("new", "apx.cmd.pkgmanagers.new", PKGMANAGER_DEFINITION_FLAGS, None),
        leaf("rm", "apx.cmd.pkgmanagers.rm", PKGMANAGERS_REMOVE_FLAGS, arg("pkgmanager", "apx.arg.pkgmanager")),
        leaf("export", "apx.cmd.pkgmanagers.export", PKGMANAGERS_EXPORT_FLAGS, arg("pkgmanager", "apx.arg.pkgmanager")),
        leaf(
            "import",
            "apx.cmd.pkgmanagers.import",
            PKGMANAGERS_IMPORT_FLAGS,
            arg("path", "apx.cmd.pkgmanagers.import.options.input"),
        ),
        leaf("update", "apx.cmd.pkgmanagers.update", PKGMANAGER_DEFINITION_FLAGS, arg("pkgmanager", "apx.arg.pkgmanager")),
    ],
);

// Subsystems

const SUBSYSTEMS_NEW_FLAGS: &[FlagSpec] = &[
    value('s', "stack", "STACK", "apx.cmd.subsystem.new.options.stack"),
    value('n', "name", "NAME", "apx.cmd.subsystem.new.options.name"),
    value('H', "home", "PATH", "apx.cmd.subsystem.new.options.home"),
    switch('i', "init", "apx.cmd.subsystem.new.options.init"),
];

const SUBSYSTEMS_REMOVE_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.subsystem.rm.options.name"),
    switch('f', "force", "apx.cmd.subsystem.rm.options.force"),
];

const SUBSYSTEMS_RESET_FLAGS: &[FlagSpec] = &[
    value('n', "name", "NAME", "apx.cmd.subsystem.reset.options.name"),
    switch('f', "force", "apx.cmd.subsystem.reset.options.force"),
];

pub const SUBSYSTEMS: Command = group(
    "subsystems",
    "apx.cmd.subsystems",
    &[
        leaf("list", "apx.cmd.subsystems.list", &[JSON_SUBSYSTEMS], None),
        leaf("new", "apx.cmd.subsystems.new", SUBSYSTEMS_NEW_FLAGS, None),
        leaf("rm", "apx.cmd.subsystems.rm", SUBSYSTEMS_REMOVE_FLAGS, arg("subsystem", "apx.arg.subsystem")),
        leaf("reset", "apx.cmd.subsystems.reset", SUBSYSTEMS_RESET_FLAGS, arg("subsystem", "apx.arg.subsystem")),
    ],
);

// Commands available on every subsystem: `apx <subsystem> <command>`

const INSTALL_FLAGS: &[FlagSpec] = &[switch('n', "no-export", "apx.cmd.subsystem.install.options.noExport")];

const EXPORT_FLAGS: &[FlagSpec] = &[
    value('a', "app", "NAME", "apx.cmd.subsystem.export.options.app"),
    value('b', "bin", "NAME", "apx.cmd.subsystem.export.options.bin"),
    value('o', "bin-output", "PATH", "apx.cmd.subsystem.export.options.binOutput"),
];

const UNEXPORT_FLAGS: &[FlagSpec] = &[
    value('a', "app", "NAME", "apx.cmd.subsystem.unexport.options.app"),
    value('b', "bin", "NAME", "apx.cmd.subsystem.unexport.options.bin"),
    value('o', "bin-output", "PATH", "apx.cmd.subsystem.unexport.options.binOutput"),
];

pub const SUBSYSTEM_COMMANDS: &[Command] = &[
    leaf("enter", "apx.cmd.subsystem.enter", &[], None),
    leaf("run", "apx.cmd.subsystem.run", &[], arg("command", "apx.arg.command")),
    leaf("install", "apx.cmd.subsystem.install", INSTALL_FLAGS, arg("packages", "apx.arg.packages")),
    leaf("remove", "apx.cmd.subsystem.remove", &[], arg("packages", "apx.arg.packages")),
    leaf("update", "apx.cmd.subsystem.update", &[], None),
    leaf("upgrade", "apx.cmd.subsystem.upgrade", &[], None),
    leaf("list", "apx.cmd.subsystem.list", &[], None),
    leaf("search", "apx.cmd.subsystem.search", &[], arg("query", "apx.arg.query")),
    leaf("show", "apx.cmd.subsystem.show", &[], arg("package", "apx.arg.package")),
    leaf("export", "apx.cmd.subsystem.export", EXPORT_FLAGS, arg("applications", "apx.arg.applications")),
    leaf("unexport", "apx.cmd.subsystem.unexport", UNEXPORT_FLAGS, arg("applications", "apx.arg.applications")),
    leaf("start", "apx.cmd.subsystem.start", &[], None),
    leaf("stop", "apx.cmd.subsystem.stop", &[], None),
    leaf("autoremove", "apx.cmd.subsystem.autoremove", &[], None),
    leaf("clean", "apx.cmd.subsystem.clean", &[], None),
    leaf("purge", "apx.cmd.subsystem.purge", &[], arg("packages", "apx.arg.packages")),
];

pub const SUBSYSTEM: Command = group("SUBSYSTEM", "runtimeCommand.description", SUBSYSTEM_COMMANDS);

pub const MAN: Command = leaf("man", "apx.man.description", &[], None);

const ROOT_FLAGS: &[FlagSpec] = &[
    switch('h', "help", "apx.msg.help"),
    switch('v', "version", "apx.msg.version"),
];

pub const ROOT: Command = Command {
    name: "apx",
    aliases: &[],
    about_key: "apx.root.description",
    flags: ROOT_FLAGS,
    arg: None,
    subcommands: &[STACKS, SUBSYSTEMS, PKGMANAGERS, MAN],
};

/// Flags every command accepts; only shown in help.
const HELP_FLAG: FlagSpec = switch('h', "help", "apx.msg.help");

impl Command {
    pub fn find(&self, name: &str) -> Option<&'static Command> {
        self.subcommands.iter().find(|command| command.name == name || command.aliases.contains(&name))
    }
}

fn flag_label(flag: &FlagSpec) -> String {
    let short = flag.short.map(|letter| format!("-{letter}, ")).unwrap_or_else(|| "    ".to_string());
    match flag.kind {
        FlagKind::Value(placeholder) => format!("{short}--{} {placeholder}", flag.long),
        FlagKind::Switch | FlagKind::OptionalBool => format!("{short}--{}", flag.long),
    }
}

fn indent_columns(rows: &[(String, String)]) -> String {
    let width = rows.iter().map(|(left, _)| left.chars().count()).max().unwrap_or(0);
    rows.iter()
        .map(|(left, right)| {
            let padding = " ".repeat(width - left.chars().count());
            format!("  {left}{padding}   {right}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Help page for `command`, invoked as `path` (for example `apx stacks new`).
/// `extra_commands` lists dynamic entries (the user's subsystems) for the root page.
pub fn render_help(path: &str, command: &Command, extra_commands: &[(String, String)]) -> String {
    let mut sections: Vec<String> = Vec::new();
    sections.push(t(command.about_key));

    let mut usage = path.to_string();
    if !command.subcommands.is_empty() {
        usage.push_str(" [command]");
    }
    if !command.flags.is_empty() || command.subcommands.is_empty() {
        usage.push_str(" [flags]");
    }
    if let Some(argument) = command.arg {
        usage.push_str(&format!(" [{}…]", argument.name));
    }
    sections.push(format!("{}:\n  {usage}", t("apx.msg.usage")));

    if !command.aliases.is_empty() {
        sections.push(format!("{}:\n  {}", t("apx.msg.aliases"), command.aliases.join(", ")));
    }

    if !command.subcommands.is_empty() {
        let rows: Vec<(String, String)> =
            command.subcommands.iter().map(|sub| (sub.name.to_string(), t(sub.about_key))).collect();
        sections.push(format!("{}:\n{}", t("apx.msg.availableCommands"), indent_columns(&rows)));
    }

    if !extra_commands.is_empty() {
        sections.push(format!("{}:\n{}", t("apx.msg.subsystems"), indent_columns(extra_commands)));
    }

    if let Some(argument) = command.arg {
        let rows = [(argument.name.to_string(), t(argument.help_key))];
        sections.push(format!("{}:\n{}", t("apx.msg.arguments"), indent_columns(&rows)));
    }

    let mut flag_rows: Vec<(String, String)> =
        command.flags.iter().map(|flag| (flag_label(flag), t(flag.help_key))).collect();
    if !command.flags.iter().any(|flag| flag.long == "help") {
        flag_rows.push((flag_label(&HELP_FLAG), t(HELP_FLAG.help_key)));
    }
    sections.push(format!("{}:\n{}", t("apx.msg.flags"), indent_columns(&flag_rows)));

    if !command.subcommands.is_empty() {
        sections.push(tf("apx.msg.moreInfo", &[&format!("\"{path} [command] --help\"")]));
    }
    sections.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_command(command: &'static Command, found: &mut Vec<&'static Command>) {
        found.push(command);
        for sub in command.subcommands {
            every_command(sub, found);
        }
    }

    #[test]
    fn every_help_key_has_a_translation() {
        let mut commands = Vec::new();
        every_command(&ROOT, &mut commands);
        every_command(&SUBSYSTEM, &mut commands);
        for command in commands {
            assert_ne!(t(command.about_key), command.about_key, "missing text for {}", command.about_key);
            for flag in command.flags {
                assert_ne!(t(flag.help_key), flag.help_key, "missing text for {}", flag.help_key);
            }
            if let Some(argument) = command.arg {
                assert_ne!(t(argument.help_key), argument.help_key, "missing text for {}", argument.help_key);
            }
        }
    }

    #[test]
    fn flag_letters_are_unique_within_a_command() {
        let mut commands = Vec::new();
        every_command(&ROOT, &mut commands);
        every_command(&SUBSYSTEM, &mut commands);
        for command in commands {
            let mut letters: Vec<char> = command.flags.iter().filter_map(|flag| flag.short).collect();
            letters.sort();
            let before = letters.len();
            letters.dedup();
            assert_eq!(before, letters.len(), "duplicate short flag in {}", command.name);
        }
    }

    #[test]
    fn help_lists_commands_flags_and_usage() {
        let page = render_help("apx stacks new", STACKS.find("new").unwrap(), &[]);
        assert!(page.contains("Usage:\n  apx stacks new [flags]"));
        assert!(page.contains("-b, --base IMAGE"));
        assert!(page.contains("-h, --help"));

        let root = render_help("apx", &ROOT, &[("dev".into(), "Development subsystem".into())]);
        assert!(root.contains("stacks"));
        assert!(root.contains("Subsystems:\n  dev"));
    }

    #[test]
    fn root_commands_are_reserved_words() {
        for command in ROOT.subcommands {
            assert!(apx_core::RESERVED_NAMES.contains(&command.name), "{} is not reserved", command.name);
        }
    }
}
