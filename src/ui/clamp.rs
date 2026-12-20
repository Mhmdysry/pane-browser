//! Height-for-width container for native pages. A width request in GTK is a
//! minimum and would push the sidebar or clip content in a narrow split.
use gtk4::{glib, prelude::*, subclass::prelude::*};

mod imp {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    pub struct Clamp {
        pub limit: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Clamp {
        const NAME: &'static str = "PaneWidthClamp";
        type Type = super::Clamp;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Clamp {
        fn dispose(&self) {
            if let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Clamp {
        fn request_mode(&self) -> gtk4::SizeRequestMode {
            gtk4::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self
                .obj()
                .first_child()
                .filter(|child| child.should_layout())
            else {
                return (0, 0, -1, -1);
            };
            let min = child.measure(gtk4::Orientation::Horizontal, -1).0;
            let limit = self.limit.get().max(min);
            if orientation == gtk4::Orientation::Horizontal {
                (min, limit, -1, -1)
            } else {
                let width = if for_size < 0 {
                    limit
                } else {
                    for_size.clamp(min, limit)
                };
                child.measure(orientation, width)
            }
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(child) = self
                .obj()
                .first_child()
                .filter(|child| child.should_layout())
            {
                let min = child.measure(gtk4::Orientation::Horizontal, -1).0;
                let content = width.min(self.limit.get().max(min));
                child.size_allocate(
                    &gtk4::Allocation::new((width - content) / 2, 0, content, height),
                    baseline,
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct Clamp(ObjectSubclass<imp::Clamp>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

pub fn centered(child: &impl IsA<gtk4::Widget>, width: i32) -> Clamp {
    let container: Clamp = glib::Object::new();
    container.imp().limit.set(width);
    container.set_hexpand(true);
    child.set_parent(&container);
    container
}
