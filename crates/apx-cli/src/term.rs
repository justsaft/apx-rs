//! Terminal output in the style of the original apx: coloured level badges
//! for messages, dotted tables, numbered selections and line prompts.
//!
//! Messages and prompts go to stderr so that stdout carries only data
//! (tables, `--json`), which keeps pipes clean.

use std::io::{self, BufRead, IsTerminal, Write};

use crate::i18n::{t, tf};

#[derive(Clone, Copy)]
enum Level {
    Info,
    Warning,
    Error,
}

fn use_color() -> bool {
    io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn log(level: Level, message: &str) {
    let (label, style) = match level {
        Level::Info => ("INFO", "30;46"),
        Level::Warning => ("WARNING", "30;43"),
        Level::Error => ("ERROR", "97;41"),
    };
    if use_color() {
        eprintln!("\x1b[{style}m {label} \x1b[0m {message}");
    } else {
        eprintln!(" {label}  {message}");
    }
}

pub fn info(message: &str) {
    log(Level::Info, message);
}

pub fn warning(message: &str) {
    log(Level::Warning, message);
}

pub fn error(message: &str) {
    log(Level::Error, message);
}

/// Terminal columns a character occupies (CJK and emoji take two).
fn char_width(c: char) -> usize {
    match c as u32 {
        0x0300..=0x036F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

fn display_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

pub fn render_table(headers: &[String], rows: &[Vec<String>]) -> String {
    let headers: Vec<String> = headers.iter().map(|header| header.to_uppercase()).collect();
    let widths: Vec<usize> = (0..headers.len())
        .map(|column| {
            rows.iter()
                .map(|row| display_width(row.get(column).map(String::as_str).unwrap_or("")))
                .chain([display_width(&headers[column])])
                .max()
                .unwrap_or(0)
        })
        .collect();

    let separator = format!(
        "┼{}┼",
        widths.iter().map(|width| "┄".repeat(width + 2)).collect::<Vec<_>>().join("┼")
    );
    let line = |cells: &[String]| {
        let formatted: Vec<String> = widths
            .iter()
            .enumerate()
            .map(|(column, width)| {
                let cell = cells.get(column).map(String::as_str).unwrap_or("");
                format!(" {}{} ", cell, " ".repeat(width - display_width(cell)))
            })
            .collect();
        format!("┊{}┊", formatted.join("┊"))
    };

    let mut lines = vec![separator.clone(), line(&headers), separator.clone()];
    for row in rows {
        lines.push(line(row));
        lines.push(separator.clone());
    }
    lines.join("\n")
}

pub fn table(headers: &[String], rows: &[Vec<String>]) {
    println!("{}", render_table(headers, rows));
}

fn read_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim().to_string())
}

/// Asks for a line of text; an empty answer yields `default`.
pub fn prompt_text(message: &str, default: &str) -> io::Result<String> {
    info(message);
    let answer = read_line()?;
    Ok(if answer.is_empty() { default.to_string() } else { answer })
}

/// Yes/no question; an empty answer yields `default`.
pub fn confirm(message: &str, default: bool) -> bool {
    let hint = if default { "[Y/n]" } else { "[y/N]" };
    info(&format!("{message} {hint}"));
    match read_line().unwrap_or_default().to_lowercase().as_str() {
        "" => default,
        "y" | "yes" => true,
        _ => false,
    }
}

/// Prints a numbered list and returns the chosen index.
pub fn select(prompt_key: &str, options: &[String]) -> Result<usize, String> {
    for (position, option) in options.iter().enumerate() {
        eprintln!("{}. {}", position + 1, option);
    }
    info(&tf(prompt_key, &[&options.len()]));
    let answer = read_line().map_err(|error| error.to_string())?;
    match answer.parse::<usize>() {
        Ok(number) if (1..=options.len()).contains(&number) => Ok(number - 1),
        _ => Err(t("apx.errors.invalidChoice")),
    }
}

pub fn yes_no(value: bool) -> String {
    t(if value { "apx.terminal.true" } else { "apx.terminal.false" })
}

pub fn flush() {
    let _ = io::stdout().flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn table_matches_the_documented_layout() {
        let table = render_table(&strings(&["Name", "Built-in"]), &[strings(&["apk", "yes"]), strings(&["apt", "no"])]);
        let expected = "\
┼┄┄┄┄┄┄┼┄┄┄┄┄┄┄┄┄┄┼
┊ NAME ┊ BUILT-IN ┊
┼┄┄┄┄┄┄┼┄┄┄┄┄┄┄┄┄┄┼
┊ apk  ┊ yes      ┊
┼┄┄┄┄┄┄┼┄┄┄┄┄┄┄┄┄┄┼
┊ apt  ┊ no       ┊
┼┄┄┄┄┄┄┼┄┄┄┄┄┄┄┄┄┄┼";
        assert_eq!(table, expected);
    }

    #[test]
    fn wide_characters_keep_columns_aligned() {
        let table = render_table(&strings(&["Name"]), &[strings(&["日本"])]);
        let widths: Vec<usize> = table.lines().map(display_width).collect();
        assert!(widths.windows(2).all(|pair| pair[0] == pair[1]), "{table}");
    }

    #[test]
    fn empty_table_still_has_header() {
        let table = render_table(&strings(&["A"]), &[]);
        assert_eq!(table.lines().count(), 3);
    }
}
