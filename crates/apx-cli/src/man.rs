//! `apx man`: the manual page, generated from the command tree.

use crate::i18n::t;
use crate::spec::{Command, FlagKind, ROOT, SUBSYSTEM};

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('-', "\\-")
}

fn flag_synopsis(flag: &crate::spec::FlagSpec) -> String {
    let short = flag.short.map(|letter| format!("\\fB\\-{letter}\\fR, ")).unwrap_or_default();
    let value = match flag.kind {
        FlagKind::Value(placeholder) => format!(" \\fI{placeholder}\\fR"),
        _ => String::new(),
    };
    format!("{short}\\fB\\-\\-{}\\fR{value}", escape(flag.long).replace("\\-", "-"))
}

fn describe_command(output: &mut String, path: &str, command: &Command) {
    output.push_str(&format!(".SS {}\n{}\n", escape(path), escape(&t(command.about_key))));
    for flag in command.flags {
        output.push_str(&format!(".TP\n{}\n{}\n", flag_synopsis(flag), escape(&t(flag.help_key))));
    }
    for sub in command.subcommands {
        describe_command(output, &format!("{path} {}", sub.name), sub);
    }
}

pub fn render(version: &str) -> String {
    let mut page = String::new();
    page.push_str(&format!(".TH APX 1 \"\" \"apx {}\" \"User Commands\"\n", escape(version)));
    page.push_str(".SH NAME\napx \\- ");
    page.push_str(&escape(&t("apx.man.description")));
    page.push_str("\n.SH SYNOPSIS\n.B apx\n[\\fIcommand\\fR] [\\fIflags\\fR]\n.br\n.B apx\n\\fISUBSYSTEM\\fR \\fIcommand\\fR [\\fIarguments\\fR]\n");
    page.push_str(&format!(".SH DESCRIPTION\n{}\n{}\n", escape(&t("apx.root.description")), escape(&t("apx.root.subsystemsNote"))));
    page.push_str(".SH COMMANDS\n");
    for command in ROOT.subcommands.iter().filter(|command| command.name != "man") {
        describe_command(&mut page, &format!("apx {}", command.name), command);
    }
    page.push_str(".SH SUBSYSTEM COMMANDS\n");
    for command in SUBSYSTEM.subcommands {
        describe_command(&mut page, &format!("apx SUBSYSTEM {}", command.name), command);
    }
    page.push_str(".SH SEE ALSO\ndistrobox(1), podman(1)\n");
    page
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_has_the_standard_sections() {
        let page = super::render("1.0");
        for section in [".TH APX", ".SH NAME", ".SH SYNOPSIS", ".SH COMMANDS", ".SH SUBSYSTEM COMMANDS"] {
            assert!(page.contains(section), "{section}");
        }
        assert!(page.contains("apx stacks new"));
        assert!(page.contains("apx SUBSYSTEM install"));
    }
}
