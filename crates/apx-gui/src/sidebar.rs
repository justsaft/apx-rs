//! Left pane: three lists (subsystems, stacks, package managers) behind a view switcher.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{PkgManager, Stack, Subsystem};
use gtk::glib;

use crate::entries::{EntryPkgManager, EntryStack, EntrySubsystem};
use crate::model::{Key, Kind};

type OpenHandler = Rc<dyn Fn(Key)>;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/sidebar.ui")]
    pub struct Sidebar {
        #[template_child]
        pub list_subsystems: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub list_stacks: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub list_pkgmanagers: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub stack_sidebar: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub btn_new: TemplateChild<adw::SplitButton>,
        pub on_open: RefCell<Option<OpenHandler>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sidebar {
        const NAME: &'static str = "Sidebar";
        type Type = super::Sidebar;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Sidebar {
        fn constructed(&self) {
            self.parent_constructed();
            let sidebar = self.obj();

            // Activation (not selection) so that clicking a row again reopens a closed tab.
            let open = |sidebar: &super::Sidebar, list: &gtk::ListBox, kind: Kind| {
                let weak = sidebar.downgrade();
                list.connect_row_activated(move |_, row| {
                    let Some(sidebar) = weak.upgrade() else { return };
                    let name = match kind {
                        Kind::Subsystem => row.downcast_ref::<EntrySubsystem>().map(EntrySubsystem::name),
                        Kind::Stack => row.downcast_ref::<EntryStack>().map(EntryStack::name),
                        Kind::PkgManager => row.downcast_ref::<EntryPkgManager>().map(EntryPkgManager::name),
                    };
                    let handler = sidebar.imp().on_open.borrow().clone();
                    if let (Some(name), Some(handler)) = (name, handler) {
                        handler(Key { kind, name });
                    }
                });
            };
            open(&sidebar, &self.list_subsystems, Kind::Subsystem);
            open(&sidebar, &self.list_stacks, Kind::Stack);
            open(&sidebar, &self.list_pkgmanagers, Kind::PkgManager);

            let weak = sidebar.downgrade();
            self.btn_new.connect_clicked(move |_| {
                let Some(sidebar) = weak.upgrade() else { return };
                let action = match sidebar.imp().stack_sidebar.visible_child_name().as_deref() {
                    Some("stacks") => "app.new_stack",
                    Some("pkgmanagers") => "app.new_pkgmanager",
                    _ => "app.new_subsystem",
                };
                let _ = sidebar.activate_action(action, None);
            });
        }
    }

    impl WidgetImpl for Sidebar {}
    impl BinImpl for Sidebar {}
}

glib::wrapper! {
    pub struct Sidebar(ObjectSubclass<imp::Sidebar>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn clear(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

fn find_row(list: &gtk::ListBox, name_of: impl Fn(&gtk::ListBoxRow) -> Option<String>, name: &str) -> Option<gtk::ListBoxRow> {
    (0..).map_while(|index| list.row_at_index(index)).find(|row| name_of(row).as_deref() == Some(name))
}

impl Sidebar {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn connect_open(&self, handler: impl Fn(Key) + 'static) {
        self.imp().on_open.replace(Some(Rc::new(handler)));
    }

    pub fn set_subsystems(&self, subsystems: &[Subsystem]) {
        clear(&self.imp().list_subsystems);
        for subsystem in subsystems {
            self.add_subsystem(subsystem);
        }
    }

    pub fn set_stacks(&self, stacks: &[Stack]) {
        clear(&self.imp().list_stacks);
        for stack in stacks {
            self.add_stack(stack);
        }
    }

    pub fn set_pkg_managers(&self, pkg_managers: &[PkgManager]) {
        clear(&self.imp().list_pkgmanagers);
        for pkg_manager in pkg_managers {
            self.add_pkg_manager(pkg_manager);
        }
    }

    pub fn add_subsystem(&self, subsystem: &Subsystem) {
        let entry = EntrySubsystem::new(&subsystem.name, &subsystem.stack_name, subsystem.is_running());
        self.imp().list_subsystems.append(&entry);
    }

    pub fn add_stack(&self, stack: &Stack) {
        self.imp().list_stacks.append(&EntryStack::new(&stack.name));
    }

    pub fn add_pkg_manager(&self, pkg_manager: &PkgManager) {
        self.imp().list_pkgmanagers.append(&EntryPkgManager::new(&pkg_manager.name));
    }

    pub fn remove(&self, key: &Key) {
        let imp = self.imp();
        let (list, row) = match key.kind {
            Kind::Subsystem => (
                &imp.list_subsystems,
                find_row(&imp.list_subsystems, |row| row.downcast_ref::<EntrySubsystem>().map(EntrySubsystem::name), &key.name),
            ),
            Kind::Stack => (
                &imp.list_stacks,
                find_row(&imp.list_stacks, |row| row.downcast_ref::<EntryStack>().map(EntryStack::name), &key.name),
            ),
            Kind::PkgManager => (
                &imp.list_pkgmanagers,
                find_row(&imp.list_pkgmanagers, |row| row.downcast_ref::<EntryPkgManager>().map(EntryPkgManager::name), &key.name),
            ),
        };
        if let Some(row) = row {
            list.remove(&row);
        }
    }

    pub fn set_subsystem_running(&self, name: &str, running: bool) {
        let list = &self.imp().list_subsystems;
        let row = find_row(list, |row| row.downcast_ref::<EntrySubsystem>().map(EntrySubsystem::name), name);
        if let Some(entry) = row.and_then(|row| row.downcast::<EntrySubsystem>().ok()) {
            entry.set_running(running);
        }
    }
}
