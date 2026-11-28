//! apx-gui: GTK4/libadwaita front end for apx.

// The original layouts use GtkInfoBar and AdwMessageDialog/AdwAboutWindow, which newer
// toolkits deprecate but still ship; they stay for faithful layouts on libadwaita 1.4+.
#![allow(deprecated)]

mod console;
mod create_pkgmanager;
mod create_stack;
mod create_subsystem;
mod editor;
mod entries;
mod events;
mod i18n;
mod model;
mod sidebar;
mod tab_pkgmanager;
mod tab_stack;
mod tab_subsystem;
mod util;
mod window;

use std::sync::Arc;

use adw::prelude::*;
use apx_core::Apx;
use gtk::{gio, glib};

use window::ApxWindow;

const APPLICATION_ID: &str = "org.vanillaos.ApxGUI";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> glib::ExitCode {
    i18n::init();

    let application = adw::Application::builder().application_id(APPLICATION_ID).build();
    application.connect_startup(|application| {
        install_icons();
        install_actions(application);
    });
    application.connect_activate(activate);
    application.connect_shutdown(|_| events::stop());
    application.run()
}

/// Registers the bundled action icons and the app icon from `<prefix>/share/icons`
/// next to the binary, which is not a system data directory when run from a build tree.
fn install_icons() {
    let resource_bytes = gtk::glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/apx-gui.gresource")));
    match gtk::gio::Resource::from_data(&resource_bytes) {
        Ok(resource) => gtk::gio::resources_register(&resource),
        Err(error) => eprintln!("apx-gui: cannot load bundled icons: {error}"),
    }
    let Some(display) = gtk::gdk::Display::default() else { return };
    let theme = gtk::IconTheme::for_display(&display);
    theme.add_resource_path("/org/vanillaos/ApxGUI/icons");
    let beside_binary = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(std::path::Path::parent).map(|prefix| prefix.join("share/icons")));
    if let Some(directory) = beside_binary.filter(|directory| directory.exists()) {
        theme.add_search_path(directory);
    }
}

fn activate(application: &adw::Application) {
    if let Some(window) = application.active_window() {
        window.present();
        return;
    }
    let apx = match Apx::new() {
        Ok(apx) => Arc::new(apx),
        Err(error) => {
            eprintln!("apx-gui: {error}");
            application.quit();
            return;
        }
    };
    let window = ApxWindow::new(application, apx);
    events::watch(&window);
    window.present();
}

fn current_window(application: &adw::Application) -> Option<ApxWindow> {
    application.active_window().and_then(|window| window.downcast::<ApxWindow>().ok())
}

fn install_actions(application: &adw::Application) {
    let add = |name: &str, accelerators: &[&str], handler: fn(&adw::Application)| {
        let action = gio::SimpleAction::new(name, None);
        let weak = application.downgrade();
        action.connect_activate(move |_, _| {
            if let Some(application) = weak.upgrade() {
                handler(&application);
            }
        });
        application.add_action(&action);
        if !accelerators.is_empty() {
            application.set_accels_for_action(&format!("app.{name}"), accelerators);
        }
    };

    add("quit", &["<primary>q"], |application| application.quit());
    add("new_subsystem", &["<primary>n"], |application| {
        if let Some(window) = current_window(application) {
            window.new_subsystem();
        }
    });
    add("new_stack", &["<primary>s"], |application| {
        if let Some(window) = current_window(application) {
            window.new_stack();
        }
    });
    add("new_pkgmanager", &["<primary>p"], |application| {
        if let Some(window) = current_window(application) {
            window.new_pkgmanager();
        }
    });
    add("import_file", &["<primary>i"], |application| {
        if let Some(window) = current_window(application) {
            window.import_file();
        }
    });
    add("import_flatpak", &[], |application| {
        if let Some(window) = current_window(application) {
            window.import_flatpak();
        }
    });
    add("about", &[], show_about);
}

#[allow(deprecated)]
fn show_about(application: &adw::Application) {
    let about = adw::AboutWindow::builder()
        .application_name("Apx GUI")
        .application_icon(APPLICATION_ID)
        .developer_name("Mirko Brombin")
        .website("https://github.com/Vanilla-OS/apx-gui")
        .issue_url("https://github.com/Vanilla-OS/apx-gui/issues")
        .version(VERSION)
        .developers(vec!["Mirko Brombin https://github.com/mirkobrombin".to_string()])
        .translator_credits(i18n::tr("translator_credits"))
        .copyright("© 2024 Mirko Brombin and Contributors")
        .license_type(gtk::License::Gpl30Only)
        .build();
    about.set_transient_for(application.active_window().as_ref());
    about.add_credit_section(
        Some(&i18n::tr("Contributors")),
        &[
            "K.B.Dharun Krishna https://github.com/kbdharun",
            "Mateus Melchiades https://github.com/matbme",
        ],
    );
    about.add_acknowledgement_section(Some(&i18n::tr("Tools")), &["Apx https://github.com/Vanilla-OS/apx"]);
    about.present();
}
