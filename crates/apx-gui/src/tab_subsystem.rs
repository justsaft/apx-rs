//! Editor page for one subsystem: details, exported programs, actions and a console.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{PmAction, Subsystem};
use gtk::glib;

use vte::TerminalExt;

use crate::console;
use crate::i18n::{tr, tr_with};
use crate::model::{Key, Kind};
use crate::util::{apx_cli_path, confirm, notify, run_blocking};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/tab-subsystem.ui")]
    pub struct TabSubsystem {
        #[template_child]
        pub row_status: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub img_status: TemplateChild<gtk::Image>,
        #[template_child]
        pub row_stack: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub row_pkgmanager: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub row_programs: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub row_start_stop: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub btn_start_stop: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_autoremove: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_clean: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_toggle_console: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_restart_console: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_reset: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_delete: TemplateChild<gtk::Button>,
        #[template_child]
        pub box_console: TemplateChild<gtk::Box>,
        pub subsystem: RefCell<Subsystem>,
        pub window: glib::WeakRef<ApxWindow>,
        pub console: RefCell<Option<vte::Terminal>>,
        pub console_running: Cell<bool>,
        pub program_rows: RefCell<Vec<adw::ActionRow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TabSubsystem {
        const NAME: &'static str = "TabSubsystem";
        type Type = super::TabSubsystem;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for TabSubsystem {}
    impl WidgetImpl for TabSubsystem {}
    impl BoxImpl for TabSubsystem {}
}

glib::wrapper! {
    pub struct TabSubsystem(ObjectSubclass<imp::TabSubsystem>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl TabSubsystem {
    pub fn new(window: &ApxWindow, subsystem: Subsystem) -> Self {
        let tab: Self = glib::Object::new();
        tab.imp().window.set(Some(window));
        tab.imp().subsystem.replace(subsystem);
        tab.build();
        tab
    }

    pub fn key(&self) -> Key {
        Key::new(Kind::Subsystem, &self.imp().subsystem.borrow().name)
    }

    fn window(&self) -> Option<ApxWindow> {
        self.imp().window.upgrade()
    }

    fn name(&self) -> String {
        self.imp().subsystem.borrow().name.clone()
    }

    fn running(&self) -> bool {
        self.imp().subsystem.borrow().is_running()
    }

    fn build(&self) {
        let imp = self.imp();

        let terminal = console::new_terminal();
        let weak = self.downgrade();
        terminal.connect_child_exited(move |_, _| {
            if let Some(tab) = weak.upgrade() {
                tab.imp().console_running.set(false);
            }
        });
        imp.box_console.prepend(&terminal);
        imp.console.replace(Some(terminal));

        let connect = |button: &gtk::Button, action: fn(&TabSubsystem)| {
            let weak = self.downgrade();
            button.connect_clicked(move |_| {
                if let Some(tab) = weak.upgrade() {
                    action(&tab);
                }
            });
        };
        connect(&imp.btn_start_stop, Self::on_start_stop);
        connect(&imp.btn_autoremove, |tab| tab.run_package_action(PmAction::AutoRemove));
        connect(&imp.btn_clean, |tab| tab.run_package_action(PmAction::Clean));
        connect(&imp.btn_toggle_console, Self::on_toggle_console);
        connect(&imp.btn_restart_console, Self::start_console);
        connect(&imp.btn_reset, Self::on_reset);
        connect(&imp.btn_delete, Self::on_delete);

        self.rebuild();
    }

    /// Called with fresh data after an event or an action changed the subsystem.
    pub fn update_page(&self, subsystem: Subsystem) {
        let imp = self.imp();
        imp.subsystem.replace(subsystem);
        if !self.running() {
            imp.box_console.set_visible(false);
            imp.btn_restart_console.set_visible(false);
            imp.console_running.set(false);
            if let Some(terminal) = imp.console.borrow().as_ref() {
                terminal.reset(true, true);
            }
        }
        self.rebuild();
    }

    fn rebuild(&self) {
        let imp = self.imp();
        let subsystem = imp.subsystem.borrow().clone();

        imp.row_status.set_subtitle(&glib::markup_escape_text(&subsystem.status));
        let running = subsystem.is_running();
        imp.img_status.set_icon_name(Some(if running { "media-playback-start-symbolic" } else { "media-playback-stop-symbolic" }));
        imp.img_status.remove_css_class(if running { "dim-label" } else { "success" });
        imp.img_status.add_css_class(if running { "success" } else { "dim-label" });
        imp.row_stack.set_subtitle(&glib::markup_escape_text(&subsystem.stack_name));
        let pkg_manager = subsystem.stack.as_ref().map_or("-", |stack| stack.pkg_manager.as_str());
        imp.row_pkgmanager.set_subtitle(&glib::markup_escape_text(pkg_manager));
        imp.row_programs.set_title(&tr_with("({}) Exported Programs", &[&subsystem.exported_programs.len().to_string()]));

        for row in imp.program_rows.take() {
            imp.row_programs.remove(&row);
        }
        for (name, program) in &subsystem.exported_programs {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(name))
                .subtitle(glib::markup_escape_text(program.generic_name.as_deref().unwrap_or_default()))
                .build();
            match program.icon.as_deref() {
                Some(path) if path.starts_with('/') => row.add_prefix(&gtk::Image::from_file(path)),
                Some(icon) => row.add_prefix(&gtk::Image::from_icon_name(icon)),
                None => row.add_prefix(&gtk::Image::from_icon_name("application-x-executable-symbolic")),
            }
            imp.row_programs.add_row(&row);
            imp.program_rows.borrow_mut().push(row);
        }

        if subsystem.is_running() {
            imp.row_start_stop.set_title(&tr("Stop subsystem"));
            imp.btn_start_stop.set_icon_name("media-playback-stop-symbolic");
        } else {
            imp.row_start_stop.set_title(&tr("Start subsystem"));
            imp.btn_start_stop.set_icon_name("media-playback-start-symbolic");
        }
    }

    // Console

    fn start_console(&self) {
        let imp = self.imp();
        if let Some(terminal) = imp.console.borrow().as_ref() {
            terminal.reset(true, true);
            let command = vec![apx_cli_path().to_string_lossy().into_owned(), self.name(), "enter".to_string()];
            console::run(terminal, &command);
            imp.console_running.set(true);
        }
    }

    fn on_toggle_console(&self) {
        let imp = self.imp();
        let show = !imp.box_console.is_visible();
        imp.box_console.set_visible(show);
        imp.btn_restart_console.set_visible(show);
        if show && !imp.console_running.get() {
            self.start_console();
        }
    }

    // Actions

    fn on_start_stop(&self) {
        let Some(window) = self.window() else { return };
        let name = self.name();

        if self.running() {
            let tab = self.downgrade();
            confirm(
                &window,
                &tr_with("Are you sure you want to stop the {} subsystem?", &[&name]),
                &tr("This action will stop all running applications. Any unsaved progress will be lost."),
                &tr("Stop"),
                move || {
                    if let Some(tab) = tab.upgrade() {
                        tab.change_power_state(false);
                    }
                },
            );
        } else {
            self.change_power_state(true);
        }
    }

    fn change_power_state(&self, start: bool) {
        let Some(window) = self.window() else { return };
        let name = self.name();
        window.toast(&if start {
            tr_with("Starting {} subsystem...", &[&name])
        } else {
            tr_with("Stopping {} subsystem...", &[&name])
        });

        let subsystem = self.imp().subsystem.borrow().clone();
        let apx = window.apx();
        run_blocking(
            move || if start { apx.start_subsystem(&subsystem) } else { apx.stop_subsystem(&subsystem) },
            move |result| {
                if let Err(error) = result {
                    notify(&window, &tr_with("Error changing the state of the {} subsystem", &[&name]), &error.to_string());
                }
                window.refresh_subsystem(&name);
            },
        );
    }

    fn run_package_action(&self, action: PmAction) {
        let Some(window) = self.window() else { return };
        let (running_toast, success_toast, error_heading) = match action {
            PmAction::AutoRemove => (
                tr("Running autoremove..."),
                tr("Autoremove successful."),
                tr("Error encountered while running autoremove."),
            ),
            _ => (
                tr("Running clean operation..."),
                tr("Package cache clean successful."),
                tr("Error encountered while cleaning package cache."),
            ),
        };
        window.toast(&running_toast);

        let subsystem = self.imp().subsystem.borrow().clone();
        let apx = window.apx();
        run_blocking(
            move || apx.run_pkg_manager(&subsystem, action, &[], true),
            move |result| match result {
                Ok(_) => window.toast(&success_toast),
                Err(error) => notify(&window, &error_heading, &error.to_string()),
            },
        );
    }

    fn on_reset(&self) {
        let Some(window) = self.window() else { return };
        let name = self.name();
        let tab = self.downgrade();
        confirm(
            &window,
            &tr_with("Are you sure you want to reset the {} subsystem?", &[&name]),
            &tr("This action will reset the subsystem to its initial state. All the changes will be lost."),
            &tr("Reset"),
            move || {
                let Some(tab) = tab.upgrade() else { return };
                let Some(window) = tab.window() else { return };
                window.toast(&tr_with("Resetting {} subsystem...", &[&name]));
                let subsystem = tab.imp().subsystem.borrow().clone();
                let apx = window.apx();
                let name = name.clone();
                run_blocking(
                    move || apx.reset_subsystem(&subsystem),
                    move |result| {
                        match result {
                            Ok(()) => window.toast(&tr_with("{} subsystem reset", &[&name])),
                            Err(error) => notify(&window, &tr_with("Error resetting the {} subsystem", &[&name]), &error.to_string()),
                        }
                        window.refresh_subsystem(&name);
                    },
                );
            },
        );
    }

    fn on_delete(&self) {
        let Some(window) = self.window() else { return };
        let name = self.name();
        let tab = self.downgrade();
        confirm(
            &window,
            &tr_with("Are you sure you want to delete the {} subsystem?", &[&name]),
            &tr("This action will delete the subsystem and all its data. This action cannot be undone."),
            &tr("Delete"),
            move || {
                let Some(tab) = tab.upgrade() else { return };
                let Some(window) = tab.window() else { return };
                window.toast(&tr_with("Deleting {} subsystem...", &[&name]));
                let subsystem = tab.imp().subsystem.borrow().clone();
                let apx = window.apx();
                let name = name.clone();
                run_blocking(
                    move || apx.remove_subsystem(&subsystem),
                    move |result| match result {
                        Ok(()) => {
                            window.toast(&tr_with("{} subsystem deleted", &[&name]));
                            window.remove_entity(&Key::new(Kind::Subsystem, &name));
                        }
                        Err(error) => notify(&window, &tr_with("Error deleting the {} subsystem", &[&name]), &error.to_string()),
                    },
                );
            },
        );
    }
}
