//! Small helpers shared by the widgets: background work, dialogs, paths.

use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::i18n::tr;

/// Runs `work` on a worker thread and hands its result to `done` on the main loop.
pub fn run_blocking<T, W, D>(work: W, done: D)
where
    T: Send + 'static,
    W: FnOnce() -> T + Send + 'static,
    D: FnOnce(T) + 'static,
{
    glib::spawn_future_local(async move {
        if let Ok(result) = gio::spawn_blocking(work).await {
            done(result);
        }
    });
}

/// "Are you sure?" dialog; `on_confirm` runs only when the user picks the confirm button.
pub fn confirm(
    parent: &impl IsA<gtk::Window>,
    heading: &str,
    body: &str,
    confirm_label: &str,
    on_confirm: impl Fn() + 'static,
) {
    let dialog = adw::MessageDialog::new(Some(parent), Some(heading), Some(body));
    dialog.add_response("cancel", &tr("Cancel"));
    dialog.add_response("ok", confirm_label);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    dialog.connect_response(None, move |dialog, response| {
        if response == "ok" {
            on_confirm();
        }
        dialog.close();
    });
    dialog.present();
}

/// Informational dialog with a single "Ok" button.
pub fn notify(parent: &impl IsA<gtk::Window>, heading: &str, body: &str) {
    let dialog = adw::MessageDialog::new(Some(parent), Some(heading), Some(body));
    dialog.add_response("ok", &tr("Ok"));
    dialog.connect_response(None, |dialog, _| dialog.close());
    dialog.present();
}

/// The `apx` command line tool installed next to this program, else the one on `PATH`.
pub fn apx_cli_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|directory| directory.join("apx")))
        .filter(|candidate| candidate.exists())
        .unwrap_or_else(|| PathBuf::from("apx"))
}

/// Names and commands only need to be non-blank.
pub fn is_filled(text: &str) -> bool {
    !text.trim().is_empty()
}

/// Packages typed into one entry, separated by whitespace; repeated names count once.
pub fn split_packages(text: &str) -> Vec<String> {
    let mut packages: Vec<String> = Vec::new();
    for package in text.split_whitespace() {
        if !packages.iter().any(|existing| existing == package) {
            packages.push(package.to_string());
        }
    }
    packages
}

/// Marks a row as invalid (red outline) or valid and returns the verdict.
pub fn mark(row: &impl IsA<gtk::Widget>, valid: bool) -> bool {
    if valid {
        row.remove_css_class("error");
    } else {
        row.add_css_class("error");
    }
    valid
}

#[cfg(test)]
mod tests {
    use super::split_packages;

    #[test]
    fn packages_are_split_on_any_whitespace_without_repeats() {
        assert_eq!(split_packages("  gcc gdb\tg++\ngcc "), ["gcc", "gdb", "g++"]);
        assert!(split_packages("   ").is_empty());
    }
}
