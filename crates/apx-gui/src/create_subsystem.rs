//! "New Subsystem" dialog. Creation runs `apx subsystems new` in a console so
//! image downloads and container setup are visible while they happen.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{internal_name_for, validate_subsystem_name};
use gtk::glib;
use vte::TerminalExt;

use crate::console;
use crate::i18n::{tr, tr_with};
use crate::util::{apx_cli_path, mark, run_blocking};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/create-subsystem.ui")]
    pub struct CreateSubsystemWindow {
        #[template_child]
        pub btn_cancel: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_close: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_create: TemplateChild<gtk::Button>,
        #[template_child]
        pub row_name: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_stack: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub row_home: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub sw_init: TemplateChild<gtk::Switch>,
        #[template_child]
        pub str_stack: TemplateChild<gtk::StringList>,
        #[template_child]
        pub stack_main: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub status_error: TemplateChild<adw::StatusPage>,
        #[template_child]
        pub console_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub console_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub console_output: TemplateChild<gtk::Box>,
        pub window: glib::WeakRef<ApxWindow>,
        pub stack_names: RefCell<Vec<String>>,
        pub terminal: RefCell<Option<vte::Terminal>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CreateSubsystemWindow {
        const NAME: &'static str = "CreateSubsystemWindow";
        type Type = super::CreateSubsystemWindow;
        type ParentType = adw::Window;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for CreateSubsystemWindow {}
    impl WidgetImpl for CreateSubsystemWindow {}
    impl WindowImpl for CreateSubsystemWindow {}
    impl AdwWindowImpl for CreateSubsystemWindow {}
}

glib::wrapper! {
    pub struct CreateSubsystemWindow(ObjectSubclass<imp::CreateSubsystemWindow>)
        @extends adw::Window, gtk::Window, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl CreateSubsystemWindow {
    pub fn new(window: &ApxWindow) -> Self {
        let dialog: Self = glib::Object::new();
        dialog.set_transient_for(Some(window));
        dialog.imp().window.set(Some(window));
        dialog.build(window);
        dialog
    }

    fn build(&self, window: &ApxWindow) {
        let imp = self.imp();

        let names: Vec<String> = window.stacks().into_iter().map(|stack| stack.name).collect();
        for name in &names {
            imp.str_stack.append(name);
        }
        imp.row_stack.set_selected(0);
        imp.stack_names.replace(names);

        let terminal = console::new_terminal();
        terminal.set_input_enabled(false);
        imp.console_output.append(&terminal);
        let dialog = self.downgrade();
        terminal.connect_child_exited(move |_, status| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.on_creation_finished(status == 0);
            }
        });
        imp.terminal.replace(Some(terminal));

        let close = glib::clone!(#[weak(rename_to = dialog)] self, move |_: &gtk::Button| dialog.close());
        imp.btn_cancel.connect_clicked(close.clone());
        imp.btn_close.connect_clicked(close);

        let dialog = self.downgrade();
        imp.btn_create.connect_clicked(move |button| {
            if let Some(dialog) = dialog.upgrade() {
                button.set_visible(false);
                dialog.create();
            }
        });

        let dialog = self.downgrade();
        imp.console_button.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                let visible = dialog.imp().console_box.is_visible();
                dialog.imp().console_box.set_visible(!visible);
            }
        });

        let dialog = self.downgrade();
        imp.row_name.connect_changed(move |row| {
            let Some(dialog) = dialog.upgrade() else { return };
            let name = row.text();
            if name.contains(' ') {
                // Container names are derived from this; spaces would only cause trouble.
                let position = row.position();
                row.set_text(&name.replace(' ', "_"));
                row.set_position(position);
                return;
            }
            dialog.check_validity();
        });

        let dialog = self.downgrade();
        imp.row_home.connect_changed(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.check_validity();
            }
        });
    }

    fn check_validity(&self) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };

        let name = imp.row_name.text().to_string();
        let taken = window.subsystems().iter().any(|existing| existing.internal_name == internal_name_for(&name));
        let name_ok = name.is_empty() || (validate_subsystem_name(&name).is_ok() && !taken);
        mark(&*imp.row_name, name_ok);

        let home = imp.row_home.text();
        let home_ok = home.is_empty() || home.starts_with('/');
        mark(&*imp.row_home, home_ok);

        let have_stack = !imp.stack_names.borrow().is_empty();
        imp.btn_create.set_sensitive(!name.is_empty() && name_ok && home_ok && have_stack);
    }

    fn create(&self) {
        let imp = self.imp();
        imp.stack_main.set_visible_child_name("creating");

        let selected = imp.row_stack.selected() as usize;
        let stack = imp.stack_names.borrow().get(selected).cloned().unwrap_or_default();
        let mut command = vec![
            apx_cli_path().to_string_lossy().into_owned(),
            "subsystems".to_string(),
            "new".to_string(),
            "--name".to_string(),
            imp.row_name.text().to_string(),
            "--stack".to_string(),
            stack,
        ];
        let home = imp.row_home.text();
        if !home.is_empty() {
            command.extend(["--home".to_string(), home.to_string()]);
        }
        if imp.sw_init.is_active() {
            command.push("--init".to_string());
        }

        if let Some(terminal) = imp.terminal.borrow().as_ref() {
            console::run(terminal, &command);
        }
    }

    fn on_creation_finished(&self, success: bool) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };
        let name = imp.row_name.text().to_string();

        if !success {
            let message = tr("An error occurred while creating the subsystem");
            imp.status_error.set_description(Some(&message));
            imp.stack_main.set_visible_child_name("error");
            return;
        }

        let apx = window.apx();
        let (lookup_name, dialog) = (name.clone(), self.downgrade());
        run_blocking(
            move || apx.load_subsystem(&lookup_name),
            move |result| {
                let Some(dialog) = dialog.upgrade() else { return };
                match result {
                    Ok(subsystem) => {
                        window.append_subsystem(subsystem);
                        dialog.close();
                        window.toast(&tr_with("Subsystem {} created successfully", &[&name]));
                    }
                    Err(error) => {
                        dialog.imp().status_error.set_description(Some(&error.to_string()));
                        dialog.imp().stack_main.set_visible_child_name("error");
                    }
                }
            },
        );
    }
}
