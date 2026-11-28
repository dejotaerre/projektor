use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

mod imp {
    use super::*;
    use std::cell::{Cell, OnceCell};
    #[derive(Default)]
    pub struct TopBackdrop {
        pub texture: OnceCell<gdk::Texture>,
        pub background: OnceCell<gdk::Texture>,
        pub featured: Cell<bool>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for TopBackdrop {
        const NAME: &'static str = "ProjektorTopBackdrop";
        type Type = super::TopBackdrop;
        type Interfaces = (gdk::Paintable,);
    }
    impl ObjectImpl for TopBackdrop {}
    impl gdk::subclass::prelude::PaintableImpl for TopBackdrop {
        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
        }
        fn intrinsic_width(&self) -> i32 {
            self.texture.get().map_or(0, |t| t.width())
        }
        fn intrinsic_height(&self) -> i32 {
            self.texture.get().map_or(0, |t| t.height())
        }
        fn intrinsic_aspect_ratio(&self) -> f64 {
            self.texture
                .get()
                .map_or(0.0, |t| t.width() as f64 / t.height() as f64)
        }
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(texture) = self.texture.get() else {
                return;
            };
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            // Conserva la imagen completa y prolonga el fondo oscuro hacia la izquierda.
            let fit = (width / texture.width() as f64).min(height / texture.height() as f64);
            let cover = (width / texture.width() as f64).max(height / texture.height() as f64);
            let scale = if self.featured.get() {
                (fit * 1.25).min(cover)
            } else {
                fit
            };
            let w = texture.width() as f64 * scale;
            let h = texture.height() as f64 * scale;
            snapshot.push_clip(&gtk::graphene::Rect::new(
                0.0,
                0.0,
                width as f32,
                height as f32,
            ));
            snapshot.append_color(
                &gdk::RGBA::new(0.035, 0.035, 0.043, 1.0),
                &gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32),
            );
            if self.featured.get() {
                // Prolonga los colores de la imagen sin ampliar en exceso el encuadre principal.
                let bw = texture.width() as f64 * cover;
                let bh = texture.height() as f64 * cover;
                snapshot.append_texture(
                    self.background.get().unwrap_or(texture),
                    &gtk::graphene::Rect::new(
                        ((width - bw) / 2.0) as f32,
                        ((height - bh) / 2.0) as f32,
                        bw as f32,
                        bh as f32,
                    ),
                );
                snapshot.push_mask(gtk::gsk::MaskMode::Alpha);
                let x = (width - w) as f32;
                snapshot.append_linear_gradient(
                    &gtk::graphene::Rect::new(x, 0.0, w as f32, h as f32),
                    &gtk::graphene::Point::new(x, 0.0),
                    &gtk::graphene::Point::new(x + (w * 0.22) as f32, 0.0),
                    &[
                        gtk::gsk::ColorStop::new(0.0, gdk::RGBA::new(1.0, 1.0, 1.0, 0.0)),
                        gtk::gsk::ColorStop::new(1.0, gdk::RGBA::WHITE),
                    ],
                );
                snapshot.pop();
                snapshot.append_texture(
                    texture,
                    &gtk::graphene::Rect::new(x, 0.0, w as f32, h as f32),
                );
                snapshot.pop();
                snapshot.pop();
                return;
            }
            snapshot.append_texture(
                texture,
                &gtk::graphene::Rect::new((width - w) as f32, 0.0, w as f32, h as f32),
            );
            let x = (width - w) as f32;
            snapshot.append_linear_gradient(
                &gtk::graphene::Rect::new(x, 0.0, (w * 0.18) as f32, h as f32),
                &gtk::graphene::Point::new(x, 0.0),
                &gtk::graphene::Point::new(x + (w * 0.18) as f32, 0.0),
                &[
                    gtk::gsk::ColorStop::new(0.0, gdk::RGBA::new(0.035, 0.035, 0.043, 1.0)),
                    gtk::gsk::ColorStop::new(1.0, gdk::RGBA::new(0.035, 0.035, 0.043, 0.0)),
                ],
            );
            snapshot.pop();
        }
    }
}
glib::wrapper! {
    pub struct TopBackdrop(ObjectSubclass<imp::TopBackdrop>) @implements gdk::Paintable;
}
impl TopBackdrop {
    pub fn new(texture: gdk::Texture, background: Option<gdk::Texture>, featured: bool) -> Self {
        let object: Self = glib::Object::new();
        object.imp().texture.set(texture).unwrap();
        if let Some(background) = background {
            object.imp().background.set(background).unwrap();
        }
        object.imp().featured.set(featured);
        object
    }
}
