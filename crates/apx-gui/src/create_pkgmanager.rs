//! "New Package Manager" dialog.

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{validate_name, PkgManager, PmAction};
use gtk::glib;

use crate::i18n::{tr, tr_with};
use crate::util::{is_filled, mark, run_blocking};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/create-pkgmanager.ui")]
    pub struct CreatePkgManagerWindow {
        #[template_child]
        pub btn_cancel: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_close: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_create: TemplateChild<gtk::Button>,
        #[template_child]
        pub row_name: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_autoremove: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_clean: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_install: TemplateChild<adw::EntryRow>,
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
        pub stack_main: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub sw_sudo: TemplateChild<gtk::Switch>,
        #[template_child]
        pub status_error: TemplateChild<adw::StatusPage>,
        pub window: glib::WeakRef<ApxWindow>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CreatePkgManagerWindow {
        const NAME: &'static str = "CreatePkgManagerWindow";
        type Type = super::CreatePkgManagerWindow;
        type ParentType = adw::Window;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for CreatePkgManagerWindow {}
    impl WidgetImpl for CreatePkgManagerWindow {}
    impl WindowImpl for CreatePkgManagerWindow {}
    impl AdwWindowImpl for CreatePkgManagerWindow {}
}

glib::wrapper! {
    pub struct CreatePkgManagerWindow(ObjectSubclass<imp::CreatePkgManagerWindow>)
        @extends adw::Window, gtk::Window, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl CreatePkgManagerWindow {
    pub fn new(window: &ApxWindow) -> Self {
        let dialog: Self = glib::Object::new();
        dialog.set_transient_for(Some(window));
        dialog.imp().window.set(Some(window));
        dialog.build();
        dialog
    }

    fn command_rows(&self) -> [(PmAction, &adw::EntryRow); 10] {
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

    fn build(&self) {
        let imp = self.imp();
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

        let rows = std::iter::once(&*imp.row_name).chain(self.command_rows().into_iter().map(|(_, row)| row));
        for row in rows {
            let dialog = self.downgrade();
            row.connect_changed(move |_| {
                if let Some(dialog) = dialog.upgrade() {
                    dialog.check_validity();
                }
            });
        }
    }

    fn check_validity(&self) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };

        let name = imp.row_name.text().to_string();
        let taken = window.pkg_managers().iter().any(|manager| manager.name == name);
        let name_ok = name.is_empty() || (validate_name("package manager", &name).is_ok() && !taken);
        mark(&*imp.row_name, name_ok);

        let mut commands_ok = true;
        for (_, row) in self.command_rows() {
            let filled = is_filled(&row.text());
            // Only flag rows the user has already touched.
            mark(row, filled || row.text().is_empty());
            commands_ok &= filled;
        }
        imp.btn_create.set_sensitive(!name.is_empty() && name_ok && commands_ok);
    }

    fn create(&self) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };
        imp.stack_main.set_visible_child_name("creating");

        let mut pkg_manager = PkgManager::new(imp.row_name.text().to_string());
        pkg_manager.need_sudo = imp.sw_sudo.is_active();
        for (action, row) in self.command_rows() {
            *pkg_manager.command_mut(action) = row.text().trim().to_string();
        }

        let apx = window.apx();
        let dialog = self.downgrade();
        run_blocking(
            move || apx.save_pkg_manager(&mut pkg_manager).map(|_| pkg_manager),
            move |result| {
                let Some(dialog) = dialog.upgrade() else { return };
                match result {
                    Ok(pkg_manager) => {
                        let name = pkg_manager.name.clone();
                        window.append_pkg_manager(pkg_manager);
                        dialog.close();
                        window.toast(&tr_with("Package manager {} created successfully", &[&name]));
                    }
                    Err(error) => {
                        let message = format!("{}\n{error}", tr("An error occurred while creating the package manager"));
                        dialog.imp().status_error.set_description(Some(&message));
                        dialog.imp().stack_main.set_visible_child_name("error");
                    }
                }
            },
        );
    }
}
