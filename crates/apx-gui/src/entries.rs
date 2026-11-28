//! Sidebar rows: one subclass per kind of entry, built from the original templates.

use std::cell::RefCell;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;

use crate::i18n::tr_with;

const ICON_RUNNING: &str = "media-playback-start-symbolic";
const ICON_STOPPED: &str = "media-playback-stop-symbolic";

macro_rules! entry_row {
    ($module:ident, $wrapper:ident, $gtype_name:literal, $ui:literal $(, $field:ident : $field_type:ty)*) => {
        mod $module {
            use super::*;

            #[derive(Debug, Default, gtk::CompositeTemplate)]
            #[template(file = $ui)]
            pub struct Imp {
                pub name: RefCell<String>,
                $(#[template_child] pub $field: TemplateChild<$field_type>,)*
            }

            #[glib::object_subclass]
            impl ObjectSubclass for Imp {
                const NAME: &'static str = $gtype_name;
                type Type = super::$wrapper;
                type ParentType = adw::ActionRow;

                fn class_init(class: &mut Self::Class) {
                    class.bind_template();
                }

                fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
                    object.init_template();
                }
            }

            impl ObjectImpl for Imp {}
            impl WidgetImpl for Imp {}
            impl ListBoxRowImpl for Imp {}
            impl PreferencesRowImpl for Imp {}
            impl ActionRowImpl for Imp {}
        }

        glib::wrapper! {
            pub struct $wrapper(ObjectSubclass<$module::Imp>)
                @extends adw::ActionRow, adw::PreferencesRow, gtk::ListBoxRow, gtk::Widget,
                @implements gtk::Accessible, gtk::Actionable, gtk::Buildable, gtk::ConstraintTarget;
        }

        impl $wrapper {
            pub fn name(&self) -> String {
                self.imp().name.borrow().clone()
            }

            fn set_name(&self, name: &str) {
                self.imp().name.replace(name.to_string());
                self.set_title(name);
                // Only activatable rows emit `row-activated`, which opens the tab.
                self.set_activatable(true);
            }
        }
    };
}


entry_row!(stack_row, EntryStack, "EntryStack", "../ui/entry-stack.ui");
entry_row!(pkgmanager_row, EntryPkgManager, "EntryPkgManager", "../ui/entry-pkgmanager.ui");
entry_row!(subsystem_row, EntrySubsystem, "EntrySubsystem", "../ui/entry-subsystem.ui", status: gtk::Image);

impl EntryStack {
    pub fn new(name: &str) -> Self {
        let row: Self = glib::Object::new();
        row.set_name(name);
        row
    }
}

impl EntryPkgManager {
    pub fn new(name: &str) -> Self {
        let row: Self = glib::Object::new();
        row.set_name(name);
        row
    }
}

impl EntrySubsystem {
    pub fn new(name: &str, stack_name: &str, running: bool) -> Self {
        let row: Self = glib::Object::new();
        row.set_name(name);
        row.set_subtitle(&tr_with("Based on the {} stack.", &[stack_name]));
        row.set_running(running);
        row
    }

    pub fn set_running(&self, running: bool) {
        self.imp().status.set_icon_name(Some(if running { ICON_RUNNING } else { ICON_STOPPED }));
    }
}

