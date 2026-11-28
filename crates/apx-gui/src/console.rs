//! VTE terminals: colours that follow the Adwaita style and a spawn helper.

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use vte::{TerminalExt, TerminalExtManual};

const PALETTE: [&str; 16] = [
    "#363636", "#c01c28", "#26a269", "#a2734c", "#12488b", "#a347ba", "#2aa1b3", "#cfcfcf", "#5d5d5d", "#f66151",
    "#33d17a", "#e9ad0c", "#2a7bde", "#c061cb", "#33c7de", "#ffffff",
];

fn color(text: &str) -> gdk::RGBA {
    gdk::RGBA::parse(text).expect("palette entries are valid colours")
}

pub fn apply_palette(terminal: &vte::Terminal) {
    let dark = adw::StyleManager::default().is_dark();
    let (foreground, background) = if dark { (PALETTE[15], PALETTE[0]) } else { (PALETTE[0], PALETTE[15]) };
    let colors: Vec<gdk::RGBA> = PALETTE.iter().map(|entry| color(entry)).collect();
    let palette: Vec<&gdk::RGBA> = colors.iter().collect();
    terminal.set_colors(Some(&color(foreground)), Some(&color(background)), &palette);
}

/// A terminal that re-colours itself when the system switches between light and dark.
pub fn new_terminal() -> vte::Terminal {
    let terminal = vte::Terminal::new();
    terminal.set_hexpand(true);
    terminal.set_vexpand(true);
    terminal.set_cursor_blink_mode(vte::CursorBlinkMode::On);
    terminal.set_mouse_autohide(true);
    apply_palette(&terminal);

    let weak = terminal.downgrade();
    adw::StyleManager::default().connect_dark_notify(move |_| {
        if let Some(terminal) = weak.upgrade() {
            apply_palette(&terminal);
        }
    });
    terminal
}

/// Runs `command` in the terminal with the caller's environment.
pub fn run(terminal: &vte::Terminal, command: &[String]) {
    let argv: Vec<&str> = command.iter().map(String::as_str).collect();
    let environment: Vec<String> = std::env::vars().map(|(key, value)| format!("{key}={value}")).collect();
    let environment: Vec<&str> = environment.iter().map(String::as_str).collect();
    terminal.spawn_async(
        vte::PtyFlags::DEFAULT,
        None,
        &argv,
        &environment,
        glib::SpawnFlags::DEFAULT,
        || {},
        -1,
        None::<&gio::Cancellable>,
        |result| {
            if let Err(error) = result {
                eprintln!("apx-gui: cannot start the console: {error}");
            }
        },
    );
}
