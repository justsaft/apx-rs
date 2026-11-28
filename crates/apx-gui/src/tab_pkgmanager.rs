//! Editor page for one package manager: sudo switch, ten command rows, delete.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{PkgManager, PmAction};
use gtk::glib;

use crate::i18n::{tr, tr_with};
use crate::model::{Key, Kind};
use crate::util::{confirm, is_filled, mark, notify, run_blocking};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/tab-pkgmanager.ui")]
    pub struct TabPkgManager {
        #[template_child]
        pub row_sudo: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub row_builtin: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub row_autoremove: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_install: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_clean: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_list: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_purge: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_remove: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_search: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_show: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_update: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_upgrade: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub btn_delete: TemplateChild<gtk::Button>,
        #[template_child]
        pub sw_sudo: TemplateChild<gtk::Switch>,
        #[template_child]
        pub infobar: TemplateChild<gtk::InfoBar>,
        #[template_child]
        pub group_actions: TemplateChild<adw::PreferencesGroup>,
        pub pkg_manager: RefCell<PkgManager>,
        pub window: glib::WeakRef<ApxWindow>,
        pub reverting_sudo: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TabPkgManager {
        const NAME: &'static str = "TabPkgManager";
        type Type = super::TabPkgManager;
        type ParentType = gtk::Box;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for TabPkgManager {}
    impl WidgetImpl for TabPkgManager {}
    impl BoxImpl for TabPkgManager {}
}

glib::wrapper! {
    pub struct TabPkgManager(ObjectSubclass<imp::TabPkgManager>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl TabPkgManager {
    pub fn new(window: &ApxWindow, pkg_manager: PkgManager) -> Self {
        let tab: Self = glib::Object::new();
        tab.imp().window.set(Some(window));
        tab.build(pkg_manager);
        tab
    }

    pub fn key(&self) -> Key {
        Key::new(Kind::PkgManager, &self.imp().pkg_manager.borrow().name)
    }

    fn rows(&self) -> [(PmAction, &adw::EntryRow); 10] {
        let imp = self.imp();
        [
            (PmAction::AutoRemove, &*imp.row_autoremove),
            (PmAction::Clean, &*imp.row_clean),
            (PmAction::Install, &*imp.row_install),
            (PmAction::List, &*imp.row_list),
            (PmAction::Purge, &*imp.row_purge),
            (PmAction::Remove, &*imp.row_remove),
            (PmAction::Search, &*imp.row_search),
            (PmAction::Show, &*imp.row_show),
            (PmAction::Update, &*imp.row_update),
            (PmAction::Upgrade, &*imp.row_upgrade),
        ]
    }

    fn build(&self, pkg_manager: PkgManager) {
        let imp = self.imp();
        imp.sw_sudo.set_active(pkg_manager.need_sudo);
        imp.row_builtin.set_subtitle(&if pkg_manager.built_in { tr("Yes") } else { tr("No") });
        for (action, row) in self.rows() {
            row.set_text(pkg_manager.command(action));
        }

        if pkg_manager.built_in {
            imp.infobar.set_revealed(true);
            imp.group_actions.set_visible(false);
            imp.row_sudo.set_sensitive(false);
            for (_, row) in self.rows() {
                row.set_sensitive(false);
            }
        }
        imp.pkg_manager.replace(pkg_manager);

        let tab = self.downgrade();
        imp.btn_delete.connect_clicked(move |_| {
            if let Some(tab) = tab.upgrade() {
                tab.ask_delete();
            }
        });

        // `notify::active` also covers clicks on the row, unlike the original's `activate`.
        let tab = self.downgrade();
        imp.sw_sudo.connect_active_notify(move |switch| {
            let Some(tab) = tab.upgrade() else { return };
            if tab.imp().reverting_sudo.get() || switch.is_active() == tab.imp().pkg_manager.borrow().need_sudo {
                return;
            }
            let wanted = switch.is_active();
            tab.save_edit(move |pkg_manager| pkg_manager.need_sudo = wanted);
        });

        for (action, row) in self.rows() {
            let tab = self.downgrade();
            row.connect_apply(move |row| {
                let Some(tab) = tab.upgrade() else { return };
                let text = row.text().trim().to_string();
                if !mark(row, is_filled(&text)) {
                    return;
                }
                tab.save_edit(move |pkg_manager| *pkg_manager.command_mut(action) = text);
            });
        }
    }

    /// Applies `change` to a copy, writes it, and only then adopts it (or reverts the widgets).
    fn save_edit(&self, change: impl FnOnce(&mut PkgManager) + 'static) {
        let Some(window) = self.imp().window.upgrade() else { return };
        let mut edited = self.imp().pkg_manager.borrow().clone();
        change(&mut edited);

        let apx = window.apx();
        let tab = self.downgrade();
        run_blocking(
            move || apx.save_pkg_manager(&mut edited).map(|_| edited),
            move |result| {
                let Some(tab) = tab.upgrade() else { return };
                let name = tab.imp().pkg_manager.borrow().name.clone();
                match result {
                    Ok(saved) => {
                        tab.imp().pkg_manager.replace(saved.clone());
                        window.replace_pkg_manager(saved);
                        window.toast(&tr_with("{} package manager updated", &[&name]));
                    }
                    Err(error) => {
                        eprintln!("apx: {error}");
                        window.toast(&tr_with("Error updating {} package manager", &[&name]));
                        tab.restore_widgets();
                    }
                }
            },
        );
    }

    fn restore_widgets(&self) {
        let imp = self.imp();
        let current = imp.pkg_manager.borrow().clone();
        for (action, row) in self.rows() {
            row.set_text(current.command(action));
            row.remove_css_class("error");
        }
        imp.reverting_sudo.set(true);
        imp.sw_sudo.set_active(current.need_sudo);
        imp.reverting_sudo.set(false);
    }

    fn ask_delete(&self) {
        let Some(window) = self.imp().window.upgrade() else { return };
        let name = self.imp().pkg_manager.borrow().name.clone();

        let users = window.stacks().iter().filter(|stack| stack.pkg_manager == name).count();
        if users > 0 {
            notify(
                &window,
                &tr_with("Cannot delete the {} package manager", &[&name]),
                &tr_with("It is used by {} stacks. Change or delete those stacks first.", &[&users.to_string()]),
            );
            return;
        }

        let tab = self.downgrade();
        let parent = window.clone();
        confirm(
            &window,
            &tr_with("Are you sure you want to delete the {} package manager?", &[&name]),
            &tr("This action will delete the package manager and all its data. This action cannot be undone."),
            &tr("Delete"),
            move || {
                let Some(tab) = tab.upgrade() else { return };
                parent.toast(&tr_with("Deleting {} package manager...", &[&name]));
                let pkg_manager = tab.imp().pkg_manager.borrow().clone();
                let apx = parent.apx();
                let (window, name) = (parent.clone(), name.clone());
                run_blocking(
                    move || apx.remove_pkg_manager(&pkg_manager),
                    move |result| match result {
                        Ok(()) => {
                            window.toast(&tr_with("{} package manager deleted", &[&name]));
                            window.remove_entity(&Key::new(Kind::PkgManager, &name));
                        }
                        Err(error) => notify(&window, &tr_with("Error deleting {} package manager", &[&name]), &error.to_string()),
                    },
                );
            },
        );
    }
}
