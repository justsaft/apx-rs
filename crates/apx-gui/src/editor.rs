//! Right pane: a tab view holding one page per opened subsystem, stack or package manager.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::model::Key;

type TitleHandler = Rc<dyn Fn(&str)>;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "../ui/editor.ui")]
    pub struct Editor {
        #[template_child]
        pub tabs_editor: TemplateChild<adw::TabView>,
        #[template_child]
        pub stack_editor: TemplateChild<adw::ViewStack>,
        pub open_tabs: RefCell<Vec<(Key, adw::TabPage)>>,
        pub on_title: RefCell<Option<TitleHandler>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Editor {
        const NAME: &'static str = "Editor";
        type Type = super::Editor;
        type ParentType = adw::Bin;

        fn class_init(class: &mut Self::Class) {
            class.bind_template();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for Editor {
        fn constructed(&self) {
            self.parent_constructed();
            let editor = self.obj();

            let weak = editor.downgrade();
            self.tabs_editor.connect_page_detached(move |tabs, page, _| {
                let Some(editor) = weak.upgrade() else { return };
                editor.imp().open_tabs.borrow_mut().retain(|(_, open)| open != page);
                if tabs.n_pages() == 0 {
                    editor.imp().stack_editor.set_visible_child_name("no_tabs");
                    editor.announce_title("");
                }
            });

            let weak = editor.downgrade();
            self.tabs_editor.connect_page_attached(move |_, _, _| {
                if let Some(editor) = weak.upgrade() {
                    editor.imp().stack_editor.set_visible_child_name("editor");
                }
            });

            let weak = editor.downgrade();
            self.tabs_editor.connect_selected_page_notify(move |tabs| {
                if let (Some(editor), Some(page)) = (weak.upgrade(), tabs.selected_page()) {
                    editor.announce_title(&page.title());
                }
            });
        }
    }

    impl WidgetImpl for Editor {}
    impl BinImpl for Editor {}
}

glib::wrapper! {
    pub struct Editor(ObjectSubclass<imp::Editor>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Editor {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn tab_view(&self) -> adw::TabView {
        self.imp().tabs_editor.get()
    }

    /// Called with the selected tab's title (empty when no tab is open).
    pub fn connect_title_changed(&self, handler: impl Fn(&str) + 'static) {
        self.imp().on_title.replace(Some(Rc::new(handler)));
    }

    fn announce_title(&self, title: &str) {
        let handler = self.imp().on_title.borrow().clone();
        if let Some(handler) = handler {
            handler(title);
        }
    }

    fn page_for(&self, key: &Key) -> Option<adw::TabPage> {
        self.imp().open_tabs.borrow().iter().find(|(open, _)| open == key).map(|(_, page)| page.clone())
    }

    pub fn is_open(&self, key: &Key) -> bool {
        self.page_for(key).is_some()
    }

    pub fn select(&self, key: &Key) {
        if let Some(page) = self.page_for(key) {
            self.imp().tabs_editor.set_selected_page(&page);
        }
    }

    /// The widget shown in the tab for `key`, if it is open.
    pub fn child(&self, key: &Key) -> Option<gtk::Widget> {
        self.page_for(key).map(|page| page.child())
    }

    pub fn add_tab(&self, key: Key, child: &impl IsA<gtk::Widget>) {
        let page = self.imp().tabs_editor.append(child);
        page.set_title(&key.name);
        page.set_icon(Some(&gio::ThemedIcon::with_default_fallbacks(key.kind.icon())));
        self.imp().open_tabs.borrow_mut().push((key.clone(), page));
        self.select(&key);
    }

    pub fn close(&self, key: &Key) {
        if let Some(page) = self.page_for(key) {
            self.imp().tabs_editor.close_page(&page);
        }
    }
}
