//! Command-line parsing driven by the command tree in `spec.rs`.
//!
//! Handles `--flag value`, `--flag=value`, `-f value`, `-fvalue`, bundled
//! boolean shorts (`-yn name`), `--` and `-h/--help`.

use std::collections::HashMap;

use crate::i18n::tf;
use crate::spec::{Command, FlagKind, FlagSpec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Unknown flags are an error.
    Strict,
    /// Unknown flags and every positional are forwarded, in order, to a
    /// package manager (`apx dev install --no-install-recommends vim`).
    Forward,
    /// Everything from the first positional on is a command to run (`apx dev run ls -la`).
    Command,
}

#[derive(Debug, Default)]
pub struct Parsed {
    values: HashMap<&'static str, String>,
    switches: HashMap<&'static str, bool>,
    pub positionals: Vec<String>,
    /// Unrecognised flags and positionals in their original order (Forward mode).
    pub forwarded: Vec<String>,
    pub help: bool,
}

impl Parsed {
    pub fn value(&self, long: &str) -> Option<&str> {
        self.values.get(long).map(String::as_str)
    }

    /// `Some(true/false)` when the switch was given, `None` otherwise.
    pub fn switch(&self, long: &str) -> Option<bool> {
        self.switches.get(long).copied()
    }

    pub fn flag(&self, long: &str) -> bool {
        self.switch(long).unwrap_or(false)
    }
}

fn parse_bool_word(word: &str) -> Option<bool> {
    match word.to_ascii_lowercase().as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn find_long<'a>(flags: &'a [FlagSpec], name: &str) -> Option<&'a FlagSpec> {
    flags.iter().find(|flag| flag.long == name)
}

fn find_short(flags: &[FlagSpec], short: char) -> Option<&FlagSpec> {
    flags.iter().find(|flag| flag.short == Some(short))
}

pub fn parse(command: &Command, args: &[String], mode: Mode) -> Result<Parsed, String> {
    let flags = command.flags;
    let mut parsed = Parsed::default();
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        index += 1;

        if arg == "--" {
            let rest = &args[index..];
            parsed.positionals.extend_from_slice(rest);
            parsed.forwarded.extend_from_slice(rest);
            break;
        }

        let is_flag = arg.starts_with('-') && arg.len() > 1;
        if !is_flag {
            parsed.positionals.push(arg.clone());
            parsed.forwarded.push(arg.clone());
            if mode == Mode::Command {
                let rest = &args[index..];
                parsed.positionals.extend_from_slice(rest);
                parsed.forwarded.extend_from_slice(rest);
                break;
            }
            continue;
        }

        if arg == "-h" || arg == "--help" {
            parsed.help = true;
            continue;
        }

        if let Some(long_form) = arg.strip_prefix("--") {
            let (name, inline_value) = match long_form.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (long_form, None),
            };
            match find_long(flags, name) {
                Some(spec) => apply(&mut parsed, spec, inline_value, args, &mut index, arg)?,
                None => unknown(&mut parsed, arg, mode)?,
            }
            continue;
        }

        parse_short_bundle(&mut parsed, flags, arg, args, &mut index, mode)?;
    }
    Ok(parsed)
}

fn unknown(parsed: &mut Parsed, arg: &str, mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Forward => {
            parsed.forwarded.push(arg.to_string());
            Ok(())
        }
        _ => Err(tf("apx.errors.unknownFlag", &[&arg])),
    }
}

fn parse_short_bundle(
    parsed: &mut Parsed,
    flags: &[FlagSpec],
    arg: &str,
    args: &[String],
    index: &mut usize,
    mode: Mode,
) -> Result<(), String> {
    let letters: Vec<char> = arg.chars().skip(1).collect();
    let all_known = letters.iter().all(|letter| find_short(flags, *letter).is_some());

    // `-la` for a forwarded command must not be torn apart: only treat it as a
    // bundle when every letter is one of ours (or the first one takes a value).
    let first_takes_value =
        find_short(flags, letters[0]).is_some_and(|spec| matches!(spec.kind, FlagKind::Value(_)));
    if !all_known && !first_takes_value {
        return unknown(parsed, arg, mode);
    }

    for (position, letter) in letters.iter().enumerate() {
        let Some(spec) = find_short(flags, *letter) else {
            return unknown(parsed, arg, mode);
        };
        match spec.kind {
            FlagKind::Switch | FlagKind::OptionalBool => {
                let following = args.get(*index).and_then(|word| parse_bool_word(word));
                let explicit = if spec.kind == FlagKind::OptionalBool && position == letters.len() - 1 {
                    following.inspect(|_| *index += 1)
                } else {
                    None
                };
                parsed.switches.insert(spec.long, explicit.unwrap_or(true));
            }
            FlagKind::Value(_) => {
                let attached: String = letters[position + 1..].iter().collect();
                let value = if attached.is_empty() {
                    take_value(args, index, arg)?
                } else {
                    attached.strip_prefix('=').unwrap_or(&attached).to_string()
                };
                parsed.values.insert(spec.long, value);
                break;
            }
        }
    }
    Ok(())
}

fn apply(
    parsed: &mut Parsed,
    spec: &FlagSpec,
    inline_value: Option<String>,
    args: &[String],
    index: &mut usize,
    shown_name: &str,
) -> Result<(), String> {
    match spec.kind {
        FlagKind::Switch => {
            let value = match inline_value {
                Some(text) => parse_bool_word(&text).ok_or_else(|| tf("apx.errors.invalidInput", &[]))?,
                None => true,
            };
            parsed.switches.insert(spec.long, value);
        }
        FlagKind::OptionalBool => {
            let value = match inline_value {
                Some(text) => parse_bool_word(&text).ok_or_else(|| tf("apx.errors.invalidInput", &[]))?,
                None => match args.get(*index).and_then(|word| parse_bool_word(word)) {
                    Some(explicit) => {
                        *index += 1;
                        explicit
                    }
                    None => true,
                },
            };
            parsed.switches.insert(spec.long, value);
        }
        FlagKind::Value(_) => {
            let value = match inline_value {
                Some(text) => text,
                None => take_value(args, index, shown_name)?,
            };
            parsed.values.insert(spec.long, value);
        }
    }
    Ok(())
}

fn take_value(args: &[String], index: &mut usize, shown_name: &str) -> Result<String, String> {
    match args.get(*index) {
        Some(value) => {
            *index += 1;
            Ok(value.clone())
        }
        None => Err(tf("apx.errors.missingValue", &[&shown_name])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{ArgSpec, Command, FlagKind, FlagSpec};

    const FLAGS: &[FlagSpec] = &[
        FlagSpec { short: Some('y'), long: "no-prompt", kind: FlagKind::Switch, help_key: "" },
        FlagSpec { short: Some('n'), long: "name", kind: FlagKind::Value("string"), help_key: "" },
        FlagSpec { short: Some('S'), long: "need-sudo", kind: FlagKind::OptionalBool, help_key: "" },
    ];
    const COMMAND: Command = Command {
        name: "test",
        aliases: &[],
        about_key: "",
        flags: FLAGS,
        arg: None::<ArgSpec>,
        subcommands: &[],
    };

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn long_short_and_inline_forms() {
        let parsed = parse(&COMMAND, &words("--name a -y"), Mode::Strict).unwrap();
        assert_eq!(parsed.value("name"), Some("a"));
        assert!(parsed.flag("no-prompt"));

        let parsed = parse(&COMMAND, &words("--name=b -nc"), Mode::Strict).unwrap();
        assert_eq!(parsed.value("name"), Some("c"));
    }

    #[test]
    fn bundled_switches_and_trailing_value() {
        let parsed = parse(&COMMAND, &words("-yn thing"), Mode::Strict).unwrap();
        assert!(parsed.flag("no-prompt"));
        assert_eq!(parsed.value("name"), Some("thing"));
    }

    #[test]
    fn optional_bool_accepts_gui_style_values() {
        assert_eq!(parse(&COMMAND, &words("--need-sudo"), Mode::Strict).unwrap().switch("need-sudo"), Some(true));
        assert_eq!(parse(&COMMAND, &words("--need-sudo false"), Mode::Strict).unwrap().switch("need-sudo"), Some(false));
        assert_eq!(parse(&COMMAND, &words("--need-sudo=False"), Mode::Strict).unwrap().switch("need-sudo"), Some(false));
        assert_eq!(parse(&COMMAND, &words("-S True"), Mode::Strict).unwrap().switch("need-sudo"), Some(true));
        assert_eq!(parse(&COMMAND, &words(""), Mode::Strict).unwrap().switch("need-sudo"), None);
    }

    #[test]
    fn strict_mode_rejects_unknown_flags_and_missing_values() {
        assert!(parse(&COMMAND, &words("--nope"), Mode::Strict).is_err());
        assert!(parse(&COMMAND, &words("--name"), Mode::Strict).is_err());
        assert!(parse(&COMMAND, &words("-q"), Mode::Strict).is_err());
    }

    #[test]
    fn forward_mode_keeps_unknown_flags_in_order() {
        let parsed = parse(&COMMAND, &words("--no-install-recommends vim -y git"), Mode::Forward).unwrap();
        assert_eq!(parsed.forwarded, ["--no-install-recommends", "vim", "git"]);
        assert_eq!(parsed.positionals, ["vim", "git"]);
        assert!(parsed.flag("no-prompt"));
    }

    #[test]
    fn forward_mode_does_not_split_unknown_bundles() {
        let parsed = parse(&COMMAND, &words("-la"), Mode::Forward).unwrap();
        assert_eq!(parsed.forwarded, ["-la"]);
    }

    #[test]
    fn command_mode_stops_at_the_first_word() {
        let parsed = parse(&COMMAND, &words("ls -la --name x"), Mode::Command).unwrap();
        assert_eq!(parsed.positionals, ["ls", "-la", "--name", "x"]);
        assert!(!parsed.help);
    }

    #[test]
    fn help_is_recognised_before_the_command_only() {
        assert!(parse(&COMMAND, &words("--help"), Mode::Command).unwrap().help);
        assert!(!parse(&COMMAND, &words("cat --help"), Mode::Command).unwrap().help);
    }

    #[test]
    fn double_dash_ends_option_parsing() {
        let parsed = parse(&COMMAND, &words("-y -- --name"), Mode::Strict).unwrap();
        assert_eq!(parsed.positionals, ["--name"]);
    }
}
