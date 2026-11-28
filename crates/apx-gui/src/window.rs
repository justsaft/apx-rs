//! The main window: owns the cached lists, wires sidebar and editor together
//! and is the single place that mutates them.

use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use apx_core::{Apx, Imported, PkgManager, Stack, Subsystem};
use gtk::{gio, glib};

use crate::create_pkgmanager::CreatePkgManagerWindow;
use crate::create_stack::CreateStackWindow;
use crate::create_subsystem::CreateSubsystemWindow;
use crate::editor::Editor;
use crate::i18n::{self, tr, tr_with};
use crate::model::{Key, Kind};
use crate::sidebar::Sidebar;
use crate::tab_pkgmanager::TabPkgManager;
use crate::tab_stack::TabStack;
use crate::tab_subsystem::TabSubsystem;
use crate::util::{notify, run_blocking};

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/window-main.ui")]
    pub struct ApxWindow {
        #[template_child]
        pub toasts: TemplateChild<adw::ToastOverlay>,
        #[template_child]
        pub paned_main: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub content: TemplateChild<adw::Bin>,
        #[template_child]
        pub tab_bar: TemplateChild<adw::TabBar>,
        #[template_child]
        pub title: TemplateChild<adw::WindowTitle>,
        pub apx: OnceCell<Arc<Apx>>,
        pub sidebar: OnceCell<Sidebar>,
        pub editor: OnceCell<Editor>,
        pub subsystems: RefCell<Vec<Subsystem>>,
        pub stacks: RefCell<Vec<Stack>>,
        pub pkg_managers: RefCell<Vec<PkgManager>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ApxWindow {
        const NAME: &'static str = "ApxGUIWindow";
        type Type = super::ApxWindow;
        type ParentType = adw::ApplicationWindow;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for ApxWindow {}
    impl WidgetImpl for ApxWindow {}
    impl WindowImpl for ApxWindow {}
    impl ApplicationWindowImpl for ApxWindow {}
    impl AdwApplicationWindowImpl for ApxWindow {}
}

glib::wrapper! {
    pub struct ApxWindow(ObjectSubclass<imp::ApxWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
                    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl ApxWindow {
    pub fn new(application: &adw::Application, apx: Arc<Apx>) -> Self {
        let window: Self = glib::Object::builder().property("application", application).build();
        let imp = window.imp();
        let _ = imp.apx.set(apx);

        let editor = Editor::new();
        imp.content.set_child(Some(&editor));
        imp.tab_bar.set_view(Some(&editor.tab_view()));
        let weak = window.downgrade();
        editor.connect_title_changed(move |title| {
            if let Some(window) = weak.upgrade() {
                window.imp().title.set_title(title);
            }
        });
        let _ = imp.editor.set(editor);

        let sidebar = Sidebar::new();
        imp.paned_main.set_sidebar(Some(&sidebar));
        let weak = window.downgrade();
        sidebar.connect_open(move |key| {
            if let Some(window) = weak.upgrade() {
                window.open(&key);
            }
        });
        let _ = imp.sidebar.set(sidebar);

        window.install_shortcuts_overlay();
        window.reload_all();
        window
    }

    fn editor(&self) -> &Editor {
        self.imp().editor.get().expect("editor is created in new()")
    }

    fn sidebar(&self) -> &Sidebar {
        self.imp().sidebar.get().expect("sidebar is created in new()")
    }

    pub fn apx(&self) -> Arc<Apx> {
        self.imp().apx.get().expect("apx is set in new()").clone()
    }

    pub fn toast(&self, message: &str) {
        let toast = adw::Toast::new(message);
        toast.set_timeout(2);
        self.imp().toasts.add_toast(toast);
    }

    pub fn stacks(&self) -> Vec<Stack> {
        self.imp().stacks.borrow().clone()
    }

    pub fn pkg_managers(&self) -> Vec<PkgManager> {
        self.imp().pkg_managers.borrow().clone()
    }

    pub fn subsystems(&self) -> Vec<Subsystem> {
        self.imp().subsystems.borrow().clone()
    }

    // Loading

    /// Stacks and package managers are plain files and load at once; subsystems
    /// need the container engine, so they arrive when it has answered.
    pub fn reload_all(&self) {
        let imp = self.imp();
        let apx = self.apx();

        let stacks = apx.list_stacks();
        self.sidebar().set_stacks(&stacks);
        imp.stacks.replace(stacks);

        let pkg_managers = apx.list_pkg_managers();
        self.sidebar().set_pkg_managers(&pkg_managers);
        imp.pkg_managers.replace(pkg_managers);

        let weak = self.downgrade();
        run_blocking(move || apx.list_subsystems(false), move |result| {
            let Some(window) = weak.upgrade() else { return };
            match result {
                Ok(subsystems) => {
                    window.sidebar().set_subsystems(&subsystems);
                    window.imp().subsystems.replace(subsystems);
                }
                Err(error) => window.toast(&error.to_string()),
            }
        });
    }

    pub fn refresh_subsystem(&self, name: &str) {
        let apx = self.apx();
        let name = name.to_string();
        let weak = self.downgrade();
        run_blocking(move || apx.load_subsystem(&name), move |result| {
            if let (Some(window), Ok(subsystem)) = (weak.upgrade(), result) {
                window.replace_subsystem(subsystem);
            }
        });
    }

    fn replace_subsystem(&self, subsystem: Subsystem) {
        {
            let mut list = self.imp().subsystems.borrow_mut();
            match list.iter_mut().find(|existing| existing.name == subsystem.name) {
                Some(existing) => *existing = subsystem.clone(),
                None => list.push(subsystem.clone()),
            }
        }
        self.sidebar().set_subsystem_running(&subsystem.name, subsystem.is_running());
        if let Some(tab) = self.editor().child(&Key::new(Kind::Subsystem, &subsystem.name)).and_then(|child| child.downcast::<TabSubsystem>().ok()) {
            tab.update_page(subsystem);
        }
    }

    /// A container started or stopped (from the event stream).
    pub fn set_container_state(&self, container: &str, running: bool) {
        let known = self.imp().subsystems.borrow().iter().find(|subsystem| subsystem.internal_name == container).cloned();
        if let Some(mut subsystem) = known {
            subsystem.status = if running { "Up" } else { "Exited" }.to_string();
            self.replace_subsystem(subsystem);
            // A start also changes what is exported, so read the whole picture again.
            self.refresh_subsystem(&self.name_of_container(container));
        }
    }

    fn name_of_container(&self, container: &str) -> String {
        self.imp()
            .subsystems
            .borrow()
            .iter()
            .find(|subsystem| subsystem.internal_name == container)
            .map(|subsystem| subsystem.name.clone())
            .unwrap_or_default()
    }

    // Opening and mutating

    pub fn open(&self, key: &Key) {
        let editor = self.editor();
        if editor.is_open(key) {
            editor.select(key);
            return;
        }
        match key.kind {
            Kind::Subsystem => {
                let found = self.subsystems().into_iter().find(|subsystem| subsystem.name == key.name);
                if let Some(subsystem) = found {
                    editor.add_tab(key.clone(), &TabSubsystem::new(self, subsystem));
                }
            }
            Kind::Stack => {
                if let Some(stack) = self.stacks().into_iter().find(|stack| stack.name == key.name) {
                    editor.add_tab(key.clone(), &TabStack::new(self, stack));
                }
            }
            Kind::PkgManager => {
                if let Some(manager) = self.pkg_managers().into_iter().find(|manager| manager.name == key.name) {
                    editor.add_tab(key.clone(), &TabPkgManager::new(self, manager));
                }
            }
        }
    }

    pub fn remove_entity(&self, key: &Key) {
        let imp = self.imp();
        self.editor().close(key);
        self.sidebar().remove(key);
        match key.kind {
            Kind::Subsystem => imp.subsystems.borrow_mut().retain(|item| item.name != key.name),
            Kind::Stack => imp.stacks.borrow_mut().retain(|item| item.name != key.name),
            Kind::PkgManager => imp.pkg_managers.borrow_mut().retain(|item| item.name != key.name),
        }
    }

    pub fn append_subsystem(&self, subsystem: Subsystem) {
        self.remove_entity(&Key::new(Kind::Subsystem, &subsystem.name));
        self.sidebar().add_subsystem(&subsystem);
        self.imp().subsystems.borrow_mut().push(subsystem);
    }

    /// Adds a stack, replacing a stack of the same name (an import can overwrite).
    pub fn append_stack(&self, stack: Stack) {
        self.remove_entity(&Key::new(Kind::Stack, &stack.name));
        self.sidebar().add_stack(&stack);
        self.imp().stacks.borrow_mut().push(stack);
    }

    pub fn append_pkg_manager(&self, pkg_manager: PkgManager) {
        self.remove_entity(&Key::new(Kind::PkgManager, &pkg_manager.name));
        self.sidebar().add_pkg_manager(&pkg_manager);
        self.imp().pkg_managers.borrow_mut().push(pkg_manager);
    }

    pub fn replace_stack(&self, stack: Stack) {
        let mut list = self.imp().stacks.borrow_mut();
        if let Some(existing) = list.iter_mut().find(|existing| existing.name == stack.name) {
            *existing = stack;
        }
    }

    pub fn replace_pkg_manager(&self, pkg_manager: PkgManager) {
        let mut list = self.imp().pkg_managers.borrow_mut();
        if let Some(existing) = list.iter_mut().find(|existing| existing.name == pkg_manager.name) {
            *existing = pkg_manager;
        }
    }

    // Dialogs

    pub fn new_subsystem(&self) {
        if self.imp().stacks.borrow().is_empty() {
            notify(self, &tr("No stacks available"), &tr("A stack is needed to create a subsystem. Create a stack first."));
            return;
        }
        CreateSubsystemWindow::new(self).present();
    }

    pub fn new_stack(&self) {
        if self.imp().pkg_managers.borrow().is_empty() {
            notify(self, &tr("No package managers available"), &tr("A package manager is needed to create a stack. Create a package manager first."));
            return;
        }
        CreateStackWindow::new(self).present();
    }

    pub fn new_pkgmanager(&self) {
        CreatePkgManagerWindow::new(self).present();
    }

    pub fn import_file(&self) {
        let filter = gtk::FileFilter::new();
        filter.add_pattern("*.yml");
        filter.add_pattern("*.yaml");
        filter.set_name(Some(&tr("YAML Files")));
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);

        let dialog = gtk::FileDialog::builder().title(tr("Import a YAML File")).filters(&filters).build();
        let weak = self.downgrade();
        dialog.open(Some(self), gio::Cancellable::NONE, move |result| {
            // Dismissing the dialog is an error result and not worth a message.
            let Some(path) = result.ok().and_then(|file| file.path()) else { return };
            if let Some(window) = weak.upgrade() {
                window.import_path(path);
            }
        });
    }

    /// Copies the stacks and package managers of the Flatpak build of Apx GUI.
    pub fn import_flatpak(&self) {
        let apx = self.apx();
        let weak = self.downgrade();
        run_blocking(
            move || {
                let data_dir = apx_core::config::flatpak_data_dir()?;
                Ok::<_, apx_core::Error>((apx.import_stacks_from(&data_dir), apx.import_pkg_managers_from(&data_dir)))
            },
            move |result| {
                let Some(window) = weak.upgrade() else { return };
                match result {
                    Ok((stacks, pkg_managers)) => {
                        let count = stacks.imported.len() + pkg_managers.imported.len();
                        window.toast(&if count == 0 {
                            tr("Nothing new to import from the Flatpak version.")
                        } else {
                            tr_with("Imported {} items from the Flatpak version.", &[&count.to_string()])
                        });
                        window.reload_all();
                        let names: Vec<String> = window.imp().subsystems.borrow().iter().map(|subsystem| subsystem.name.clone()).collect();
                        for name in names {
                            window.refresh_subsystem(&name);
                        }
                    }
                    Err(error) => notify(&window, &tr("File import failed."), &error.to_string()),
                }
            },
        );
    }

    fn import_path(&self, path: PathBuf) {
        let apx = self.apx();
        let weak = self.downgrade();
        run_blocking(move || apx.import_definition(&path), move |result| {
            let Some(window) = weak.upgrade() else { return };
            match result {
                Ok(Imported::Stack(stack)) => {
                    let name = stack.name.clone();
                    window.append_stack(stack);
                    window.toast(&tr_with("Stack {} created successfully", &[&name]));
                }
                Ok(Imported::PkgManager(pkg_manager)) => {
                    let name = pkg_manager.name.clone();
                    window.append_pkg_manager(pkg_manager);
                    window.toast(&tr_with("Package manager {} created successfully", &[&name]));
                }
                Err(error) => {
                    eprintln!("apx: {error}");
                    window.toast(&tr("File import failed."));
                }
            }
        });
    }

    fn install_shortcuts_overlay(&self) {
        let action = gio::SimpleAction::new("show-help-overlay", None);
        let weak = self.downgrade();
        action.connect_activate(move |_, _| {
            let Some(window) = weak.upgrade() else { return };
            let builder = gtk::Builder::new();
            builder.set_translation_domain(Some(i18n::DOMAIN));
            if builder.add_from_string(include_str!("../ui/help-overlay.ui")).is_err() {
                return;
            }
            if let Some(overlay) = builder.object::<gtk::ShortcutsWindow>("help_overlay") {
                overlay.set_transient_for(Some(&window));
                overlay.present();
            }
        });
        self.add_action(&action);
    }
}
