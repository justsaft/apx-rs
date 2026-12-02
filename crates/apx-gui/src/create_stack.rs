//! "New Stack" dialog.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{validate_name, Stack};
use gtk::glib;

use crate::i18n::{tr, tr_with};
use crate::util::{is_filled, mark, run_blocking, split_packages};
use crate::window::ApxWindow;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/create-stack.ui")]
    pub struct CreateStackWindow {
        #[template_child]
        pub btn_cancel: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_close: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_create: TemplateChild<gtk::Button>,
        #[template_child]
        pub btn_add_package: TemplateChild<gtk::Button>,
        #[template_child]
        pub row_name: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_base: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_package: TemplateChild<adw::EntryRow>,
        #[template_child]
        pub row_pkgmanager: TemplateChild<adw::ComboRow>,
        #[template_child]
        pub str_pkgmanager: TemplateChild<gtk::StringList>,
        #[template_child]
        pub group_packages: TemplateChild<adw::PreferencesGroup>,
        #[template_child]
        pub stack_main: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub status_error: TemplateChild<adw::StatusPage>,
        pub window: glib::WeakRef<ApxWindow>,
        pub pkg_manager_names: RefCell<Vec<String>>,
        pub packages: RefCell<Vec<String>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CreateStackWindow {
        const NAME: &'static str = "CreateStackWindow";
        type Type = super::CreateStackWindow;
        type ParentType = adw::Window;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for CreateStackWindow {}
    impl WidgetImpl for CreateStackWindow {}
    impl WindowImpl for CreateStackWindow {}
    impl AdwWindowImpl for CreateStackWindow {}
}

glib::wrapper! {
    pub struct CreateStackWindow(ObjectSubclass<imp::CreateStackWindow>)
        @extends adw::Window, gtk::Window, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl CreateStackWindow {
    pub fn new(window: &ApxWindow) -> Self {
        let dialog: Self = glib::Object::new();
        dialog.set_transient_for(Some(window));
        dialog.imp().window.set(Some(window));
        dialog.build(window);
        dialog
    }

    fn build(&self, window: &ApxWindow) {
        let imp = self.imp();

        let names: Vec<String> = window.pkg_managers().into_iter().map(|manager| manager.name).collect();
        for name in &names {
            imp.str_pkgmanager.append(name);
        }
        let default = names.iter().position(|name| name == apx_core::DEFAULT_PKG_MANAGER).unwrap_or(0);
        imp.row_pkgmanager.set_selected(default as u32);
        imp.pkg_manager_names.replace(names);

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

        for row in [&*imp.row_name, &*imp.row_base] {
            let dialog = self.downgrade();
            row.connect_changed(move |_| {
                if let Some(dialog) = dialog.upgrade() {
                    dialog.check_validity();
                }
            });
        }

        let dialog = self.downgrade();
        imp.row_package.connect_changed(move |row| {
            if let Some(dialog) = dialog.upgrade() {
                let valid = !split_packages(&row.text()).is_empty();
                dialog.imp().btn_add_package.set_sensitive(valid);
            }
        });

        let dialog = self.downgrade();
        imp.btn_add_package.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.add_package();
            }
        });
        imp.row_package.connect_entry_activated(glib::clone!(
            #[weak(rename_to = dialog)]
            self,
            move |_| dialog.add_package()
        ));
    }

    fn check_validity(&self) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };

        let name = imp.row_name.text().to_string();
        let name_free = !window.stacks().iter().any(|stack| stack.name == name);
        let name_ok = name.is_empty() || (validate_name("stack", &name).is_ok() && name_free);
        mark(&*imp.row_name, name_ok);

        let base = imp.row_base.text();
        let base_ok = is_filled(&base) && !base.contains(char::is_whitespace);
        let have_manager = !imp.pkg_manager_names.borrow().is_empty();
        imp.btn_create.set_sensitive(!name.is_empty() && name_ok && base_ok && have_manager);
    }

    /// Adds every package typed into the entry (separated by spaces) as its own row.
    fn add_package(&self) {
        let imp = self.imp();
        if !imp.btn_add_package.is_sensitive() {
            return;
        }
        for package in split_packages(&imp.row_package.text()) {
            if !imp.packages.borrow().contains(&package) {
                self.add_package_row(package);
            }
        }
        imp.row_package.set_text("");
        imp.btn_add_package.set_sensitive(false);
    }

    fn add_package_row(&self, package: String) {
        let imp = self.imp();
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&package)).build();
        let remove = gtk::Button::from_icon_name("edit-delete-symbolic");
        remove.set_valign(gtk::Align::Center);
        let (dialog, row_to_remove, package_name) = (self.downgrade(), row.clone(), package.clone());
        remove.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.imp().group_packages.remove(&row_to_remove);
                dialog.imp().packages.borrow_mut().retain(|existing| *existing != package_name);
            }
        });
        row.add_suffix(&remove);

        imp.group_packages.add(&row);
        imp.packages.borrow_mut().push(package);
    }

    fn create(&self) {
        let imp = self.imp();
        let Some(window) = imp.window.upgrade() else { return };
        imp.stack_main.set_visible_child_name("creating");

        let selected = imp.row_pkgmanager.selected() as usize;
        let pkg_manager = imp.pkg_manager_names.borrow().get(selected).cloned().unwrap_or_default();
        let mut stack = Stack::new(
            imp.row_name.text().to_string(),
            imp.row_base.text().trim().to_string(),
            imp.packages.borrow().clone(),
            pkg_manager,
        );

        let apx = window.apx();
        let dialog = self.downgrade();
        run_blocking(
            move || apx.save_stack(&mut stack).map(|_| stack),
            move |result| {
                let Some(dialog) = dialog.upgrade() else { return };
                match result {
                    Ok(stack) => {
                        let name = stack.name.clone();
                        window.append_stack(stack);
                        dialog.close();
                        window.toast(&tr_with("Stack {} created successfully", &[&name]));
                    }
                    Err(error) => {
                        let message = format!("{}\n{error}", tr("An error occurred while creating the stack"));
                        dialog.imp().status_error.set_description(Some(&message));
                        dialog.imp().stack_main.set_visible_child_name("error");
                    }
                }
            },
        );
    }
}
