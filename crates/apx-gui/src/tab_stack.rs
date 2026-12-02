//! Editor page for one stack: base image, package manager, packages, delete.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::Stack;
use gtk::glib;

use crate::i18n::{tr, tr_with};
use crate::model::{Key, Kind};
use crate::util::{confirm, is_filled, mark, notify, run_blocking, split_packages};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/tab-stack.ui")]
    pub struct TabStack {
        #[template_child]
        pub row_base: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_pkgmanager: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_packages: TemplateChild<adw::ExpanderRow>,
        #[template_child]
        pub row_builtin: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub btn_delete: TemplateChild<gtk::Button>,
        #[template_child]
        pub infobar: TemplateChild<gtk::InfoBar>,
        #[template_child]
        pub group_actions: TemplateChild<adw::PreferencesGroup>,
        pub stack: RefCell<Stack>,
        pub window: glib::WeakRef<ApxWindow>,
        pub package_rows: RefCell<Vec<adw::ActionRow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TabStack {
        const NAME: &'static str = "TabStack";
        type Type = super::TabStack;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for TabStack {}
    impl WidgetImpl for TabStack {}
    impl BoxImpl for TabStack {}
}

glib::wrapper! {
    pub struct TabStack(ObjectSubclass<imp::TabStack>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl TabStack {
    pub fn new(window: &ApxWindow, stack: Stack) -> Self {
        let tab: Self = glib::Object::new();
        tab.imp().window.set(Some(window));
        tab.build(stack);
        tab
    }

    pub fn key(&self) -> Key {
        Key::new(Kind::Stack, &self.imp().stack.borrow().name)
    }

    fn build(&self, stack: Stack) {
        let imp = self.imp();
        imp.row_base.set_text(&stack.base);
        imp.row_pkgmanager.set_text(&stack.pkg_manager);
        imp.row_builtin.set_subtitle(&if stack.built_in { tr("Yes") } else { tr("No") });

        let built_in = stack.built_in;
        imp.stack.replace(stack);

        if built_in {
            imp.infobar.set_revealed(true);
            imp.group_actions.set_visible(false);
            imp.row_base.set_sensitive(false);
            imp.row_pkgmanager.set_sensitive(false);
        } else {
            self.add_new_package_row();

            let tab = self.downgrade();
            imp.btn_delete.connect_clicked(move |_| {
                if let Some(tab) = tab.upgrade() {
                    tab.ask_delete();
                }
            });

            let tab = self.downgrade();
            imp.row_base.connect_apply(move |row| {
                let Some(tab) = tab.upgrade() else { return };
                let base = row.text().trim().to_string();
                if mark(row, is_filled(&base) && !base.contains(char::is_whitespace)) {
                    tab.save_edit(move |stack| stack.base = base);
                }
            });

            let tab = self.downgrade();
            imp.row_pkgmanager.connect_apply(move |row| {
                let Some(tab) = tab.upgrade() else { return };
                let name = row.text().trim().to_string();
                let exists = tab.window().is_some_and(|window| window.pkg_managers().iter().any(|manager| manager.name == name));
                if mark(row, exists) {
                    tab.save_edit(move |stack| stack.pkg_manager = name);
                }
            });
        }

        self.rebuild_packages();
    }

    fn window(&self) -> Option<ApxWindow> {
        self.imp().window.upgrade()
    }

    /// The entry at the top of the expander for adding packages (editable stacks only).
    fn add_new_package_row(&self) {
        let row = adw::EntryRow::builder().title(tr("New Package")).show_apply_button(true).build();
        let tab = self.downgrade();
        row.connect_apply(move |row| {
            let Some(tab) = tab.upgrade() else { return };
            let typed = split_packages(&row.text());
            if !mark(row, !typed.is_empty()) {
                return;
            }
            row.set_text("");
            tab.save_edit(move |stack| {
                for package in typed {
                    if !stack.packages.contains(&package) {
                        stack.packages.push(package);
                    }
                }
            });
        });
        self.imp().row_packages.add_row(&row);
    }

    fn rebuild_packages(&self) {
        let imp = self.imp();
        for row in imp.package_rows.take() {
            imp.row_packages.remove(&row);
        }

        let stack = imp.stack.borrow().clone();
        imp.row_packages.set_title(&tr_with("{} Packages", &[&stack.packages.len().to_string()]));
        for package in &stack.packages {
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(package)).build();
            if stack.built_in {
                row.set_sensitive(false);
            } else {
                let remove = gtk::Button::from_icon_name("edit-delete-symbolic");
                remove.set_valign(gtk::Align::Center);
                remove.add_css_class("flat");
                let (tab, package) = (self.downgrade(), package.clone());
                remove.connect_clicked(move |_| {
                    let Some(tab) = tab.upgrade() else { return };
                    let package = package.clone();
                    tab.save_edit(move |stack| stack.packages.retain(|existing| *existing != package));
                });
                row.add_suffix(&remove);
            }
            imp.row_packages.add_row(&row);
            imp.package_rows.borrow_mut().push(row);
        }
    }

    fn save_edit(&self, change: impl FnOnce(&mut Stack) + 'static) {
        let Some(window) = self.window() else { return };
        let mut edited = self.imp().stack.borrow().clone();
        change(&mut edited);

        let apx = window.apx();
        let tab = self.downgrade();
        run_blocking(
            move || apx.save_stack(&mut edited).map(|_| edited),
            move |result| {
                let Some(tab) = tab.upgrade() else { return };
                let name = tab.imp().stack.borrow().name.clone();
                match result {
                    Ok(saved) => {
                        tab.imp().stack.replace(saved.clone());
                        tab.rebuild_packages();
                        window.replace_stack(saved);
                        window.toast(&tr_with("{} stack updated", &[&name]));
                    }
                    Err(error) => {
                        eprintln!("apx: {error}");
                        window.toast(&tr_with("Error updating {} stack", &[&name]));
                        let current = tab.imp().stack.borrow().clone();
                        tab.imp().row_base.set_text(&current.base);
                        tab.imp().row_pkgmanager.set_text(&current.pkg_manager);
                    }
                }
            },
        );
    }

    fn ask_delete(&self) {
        let Some(window) = self.window() else { return };
        let name = self.imp().stack.borrow().name.clone();

        let users = window.subsystems().iter().filter(|subsystem| subsystem.stack_name == name).count();
        if users > 0 {
            notify(
                &window,
                &tr_with("Cannot delete the {} stack", &[&name]),
                &tr_with("It is used by {} subsystems. Delete those subsystems first.", &[&users.to_string()]),
            );
            return;
        }

        let tab = self.downgrade();
        let parent = window.clone();
        confirm(
            &window,
            &tr_with("Are you sure you want to delete the {} stack?", &[&name]),
            &tr("This action will delete the stack and all its data. This action cannot be undone."),
            &tr("Delete"),
            move || {
                let Some(tab) = tab.upgrade() else { return };
                parent.toast(&tr_with("Deleting {} stack...", &[&name]));
                let stack = tab.imp().stack.borrow().clone();
                let apx = parent.apx();
                let (window, name) = (parent.clone(), name.clone());
                run_blocking(
                    move || apx.remove_stack(&stack),
                    move |result| match result {
                        Ok(()) => {
                            window.toast(&tr_with("{} stack deleted", &[&name]));
                            window.remove_entity(&Key::new(Kind::Stack, &name));
                        }
                        Err(error) => notify(&window, &tr_with("Error deleting {} stack", &[&name]), &error.to_string()),
                    },
                );
            },
        );
    }
}
