use gtk::subclass::prelude::*;
use gtk::{gdk, glib, prelude::*};

mod screen_imp {
    use super::*;
    #[derive(Default)]
    pub struct Screen {
        pub scanlines: std::cell::Cell<u32>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Screen {
        const NAME: &'static str = "ProjektorVintageScreen";
        type Type = super::Screen;
        type ParentType = gtk::Box;
    }
    impl ObjectImpl for Screen {}
    impl WidgetImpl for Screen {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            if obj.has_css_class("vintage-rounded") {
                let width = obj.width() as f32;
                let height = obj.height() as f32;
                // Recorte real del video; las esquinas dejan ver el marco inferior.
                let bounds = gtk::graphene::Rect::new(0.0, 0.0, width, height);
                snapshot.push_rounded_clip(&gtk::gsk::RoundedRect::from_rect(
                    bounds,
                    width.min(height) * 0.065,
                ));
                self.parent_snapshot(snapshot);
                let level = self.scanlines.get();
                if level > 0 {
                    // Patrón estático de barrido: no altera los fotogramas ni introduce parpadeo.
                    let step = (height / 240.0).max(2.0);
                    let tile = gtk::graphene::Rect::new(0.0, 0.0, width, step);
                    snapshot.push_repeat(&bounds, Some(&tile));
                    snapshot.append_color(
                        &gdk::RGBA::new(0.0, 0.0, 0.0, if level == 1 { 0.16 } else { 0.30 }),
                        &gtk::graphene::Rect::new(0.0, 0.0, width, step * 0.38),
                    );
                    snapshot.pop();
                }
                snapshot.pop();
            } else {
                self.parent_snapshot(snapshot);
            }
        }
    }
    impl BoxImpl for Screen {}
}

glib::wrapper! {
    pub struct Screen(ObjectSubclass<screen_imp::Screen>)
        @extends gtk::Widget, gtk::Box,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

mod bezel_imp {
    use super::*;
    use std::cell::OnceCell;
    #[derive(Default)]
    pub struct Bezel {
        pub texture: OnceCell<gdk::Texture>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Bezel {
        const NAME: &'static str = "ProjektorVintageBezel";
        type Type = super::Bezel;
        type Interfaces = (gdk::Paintable,);
    }
    impl ObjectImpl for Bezel {}
    impl gdk::subclass::prelude::PaintableImpl for Bezel {
        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::STATIC_SIZE | gdk::PaintableFlags::STATIC_CONTENTS
        }
        fn intrinsic_width(&self) -> i32 {
            1672
        }
        fn intrinsic_height(&self) -> i32 {
            941
        }
        fn intrinsic_aspect_ratio(&self) -> f64 {
            1672.0 / 941.0
        }
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                return;
            };
            let Some(texture) = self.texture.get() else {
                return;
            };
            // Excluye el borde claro del bitmap y hace transparentes las esquinas exteriores.
            let inset = (width / 1672.0) as f32 * 2.0;
            let bounds = gtk::graphene::Rect::new(
                inset,
                inset,
                width as f32 - 2.0 * inset,
                height as f32 - 2.0 * inset,
            );
            snapshot.push_rounded_clip(&gtk::gsk::RoundedRect::from_rect(
                bounds,
                (width / 1672.0 * 28.0) as f32,
            ));
            snapshot.append_texture(
                texture,
                &gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32),
            );
            snapshot.pop();
        }
    }
}
glib::wrapper! {
    pub struct Bezel(ObjectSubclass<bezel_imp::Bezel>) @implements gdk::Paintable;
}

pub fn install(parent: &gtk::Overlay, area: &gtk::GLArea) -> gtk::Picture {
    let surface = gtk::Overlay::new();
    surface.set_hexpand(true);
    surface.set_vexpand(true);
    surface.set_child(Some(&gtk::DrawingArea::new()));
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
        "../resources/vintage-tv.png"
    )))
    .expect("Recurso del marco vintage inválido");
    let bezel: Bezel = glib::Object::new();
    bezel
        .imp()
        .texture
        .set(texture)
        .expect("Textura del marco ya asignada");
    let frame = gtk::Picture::for_paintable(&bezel);
    frame.set_content_fit(gtk::ContentFit::Contain);
    frame.set_can_shrink(true);
    frame.set_can_target(false);
    frame.set_visible(false);
    surface.add_overlay(&frame);
    surface.set_measure_overlay(&frame, false);
    let screen: Screen = glib::Object::new();
    screen.set_hexpand(true);
    screen.set_vexpand(true);
    screen.append(area);
    surface.add_overlay(&screen);
    surface.set_measure_overlay(&screen, false);
    parent.set_child(Some(&surface));
    frame
}

// El marco conserva sus proporciones incluso en monitores ultrapanorámicos.
fn margins(width: i32, height: i32) -> [i32; 4] {
    let scale = (f64::from(width) / 1672.0).min(f64::from(height) / 941.0);
    let w = scale * 1672.0;
    let h = scale * 941.0;
    let x = (f64::from(width) - w) / 2.0;
    let y = (f64::from(height) - h) / 2.0;
    // Abertura interior del marco, con recorte redondeado independiente.
    let inset = (w * 0.635 - h * 0.805 * 4.0 / 3.0).max(0.0) / 2.0;
    [
        (x + w * 0.105 + inset).round() as i32,
        (x + w * 0.260 + inset).round() as i32,
        (y + h * 0.080).round() as i32,
        (y + h * 0.115).round() as i32,
    ]
}

pub fn layout(
    area: &gtk::GLArea,
    frame: &gtk::Picture,
    width: i32,
    height: i32,
    enabled: bool,
    normal_bottom: i32,
    scanlines: u32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    if frame.is_visible() != enabled {
        frame.set_visible(enabled);
    }
    let [left, right, top, bottom] = if enabled {
        margins(width, height)
    } else {
        [0, 0, 0, normal_bottom]
    };
    let Some(screen) = area.parent() else {
        return;
    };
    if let Some(screen) = screen.downcast_ref::<Screen>() {
        let level = if enabled { scanlines.min(2) } else { 0 };
        if screen.imp().scanlines.replace(level) != level {
            screen.queue_draw();
        }
    }
    if screen.has_css_class("vintage-rounded") != enabled {
        if enabled {
            screen.add_css_class("vintage-rounded");
        } else {
            screen.remove_css_class("vintage-rounded");
        }
        screen.queue_draw();
    }
    // Evita recalcular la disposición cuando no cambian tamaño ni preferencias.
    if screen.margin_start() != left {
        screen.set_margin_start(left);
    }
    if screen.margin_end() != right {
        screen.set_margin_end(right);
    }
    if screen.margin_top() != top {
        screen.set_margin_top(top);
    }
    if screen.margin_bottom() != bottom {
        screen.set_margin_bottom(bottom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_stays_inside_frame_at_different_monitor_sizes() {
        for (width, height) in [(1920, 1080), (2560, 1440), (3440, 1440), (1280, 1024)] {
            let [left, right, top, bottom] = margins(width, height);
            assert!(left > 0 && right > 0 && top > 0 && bottom > 0);
            assert!(left + right < width && top + bottom < height);
            let aspect = f64::from(width - left - right) / f64::from(height - top - bottom);
            assert!((1.32..1.34).contains(&aspect));
        }
    }
}

// Se consulta fuera del hilo gráfico y se respeta la proporción de visualización.
pub fn file_aspect(path: &str) -> f64 {
    let Ok(output) = std::process::Command::new("timeout")
        .args([
            "10s",
            "ffprobe",
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,display_aspect_ratio,sample_aspect_ratio",
            "-of",
            "json",
            path,
        ])
        .output()
    else {
        return 0.0;
    };
    if !output.status.success() {
        return 0.0;
    }
    let Ok(data) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return 0.0;
    };
    let video = &data["streams"][0];
    fn ratio(text: &str) -> Option<f64> {
        let (a, b) = text.split_once(':')?;
        let value = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
        (value.is_finite() && value > 0.0).then_some(value)
    }
    if let Some(value) = video["display_aspect_ratio"].as_str().and_then(ratio) {
        return value;
    }
    let w = video["width"].as_f64().unwrap_or(0.0);
    let h = video["height"].as_f64().unwrap_or(0.0);
    let par = video["sample_aspect_ratio"]
        .as_str()
        .and_then(ratio)
        .unwrap_or(1.0);
    if h > 0.0 { w / h * par } else { 0.0 }
}

pub fn near_four_three(aspect: f64) -> bool {
    (1.20..=1.50).contains(&aspect)
}

#[cfg(test)]
mod aspect_tests {
    #[test]
    fn accepts_classic_formats_not_widescreen_or_unknown() {
        for ratio in [1.25, 4.0 / 3.0, 1.37, 1.43] {
            assert!(super::near_four_three(ratio));
        }
        for ratio in [0.0, 1.0, 16.0 / 9.0, 2.35, f64::NAN] {
            assert!(!super::near_four_three(ratio));
        }
    }
}

mod dial_imp {
    use super::*;
    use std::cell::{Cell, OnceCell};
    #[derive(Default)]
    pub struct Dial {
        pub texture: OnceCell<gdk::Texture>,
        pub center_y: Cell<f32>,
        pub angle: Cell<f32>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Dial {
        const NAME: &'static str = "ProjektorVintageDial";
        type Type = super::Dial;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for Dial {}
    impl WidgetImpl for Dial {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let side = obj.width().min(obj.height()) as f32;
            let scale = side / 140.0;
            let bounds = gtk::graphene::Rect::new(0.0, 0.0, side, side);
            snapshot.push_rounded_clip(&gtk::gsk::RoundedRect::from_rect(bounds, side / 2.0));
            snapshot.save();
            snapshot.translate(&gtk::graphene::Point::new(side / 2.0, side / 2.0));
            snapshot.rotate(self.angle.get());
            snapshot.translate(&gtk::graphene::Point::new(
                -1490.0 * scale,
                -self.center_y.get() * scale,
            ));
            if let Some(texture) = self.texture.get() {
                snapshot.append_texture(
                    texture,
                    &gtk::graphene::Rect::new(0.0, 0.0, 1672.0 * scale, 941.0 * scale),
                );
            }
            snapshot.restore();
            snapshot.pop();
        }
    }
}
glib::wrapper! {
    pub struct Dial(ObjectSubclass<dial_imp::Dial>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

// Solo se mueve el disco central; la escala y la carcasa permanecen inmóviles.
fn dial(center_y: f32, texture: &gdk::Texture) -> Dial {
    let dial: Dial = glib::Object::new();
    dial.imp().texture.set(texture.clone()).unwrap();
    dial.imp().center_y.set(center_y);
    dial.set_halign(gtk::Align::Start);
    dial.set_valign(gtk::Align::Start);
    dial.set_cursor_from_name(Some("pointer"));
    dial
}

pub fn install_controls(
    frame: &gtk::Picture,
    player: &std::rc::Rc<crate::mpv::Player>,
    volume: &gtk::Scale,
    previous: &gtk::Button,
    next: &gtk::Button,
) {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    let Some(surface) = frame.parent().and_downcast::<gtk::Overlay>() else {
        return;
    };
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
        "../resources/vintage-tv.png"
    )))
    .unwrap();
    let channel = dial(225.0, &texture);
    let sound = dial(420.0, &texture);
    let lamp = gtk::DrawingArea::new();
    lamp.set_halign(gtk::Align::Start);
    lamp.set_valign(gtk::Align::Start);
    lamp.set_cursor_from_name(Some("pointer"));
    for widget in [
        channel.upcast_ref::<gtk::Widget>(),
        sound.upcast_ref(),
        lamp.upcast_ref(),
    ] {
        widget.set_visible(false);
        surface.add_overlay(widget);
        surface.set_measure_overlay(widget, false);
    }
    let direction = Rc::new(Cell::new(1.0f32));
    for (button, sign) in [(previous, -1.0), (next, 1.0)] {
        button.connect_clicked(glib::clone!(
            #[strong]
            direction,
            move |_| direction.set(sign)
        ));
    }
    let last_jump = Rc::new(Cell::new(None::<std::time::Instant>));
    let jump: Rc<dyn Fn(bool)> = Rc::new(glib::clone!(
        #[weak]
        previous,
        #[weak]
        next,
        #[strong]
        last_jump,
        move |forward| {
            if last_jump
                .get()
                .is_some_and(|t| t.elapsed().as_millis() < 700)
            {
                return;
            }
            let button = if forward { &next } else { &previous };
            if button.is_sensitive() {
                last_jump.set(Some(std::time::Instant::now()));
                button.emit_clicked();
            }
        }
    ));
    let scroll = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    scroll.connect_scroll(glib::clone!(
        #[strong]
        jump,
        move |_, _, dy| {
            if dy != 0.0 {
                jump(dy > 0.0);
            }
            glib::Propagation::Stop
        }
    ));
    channel.add_controller(scroll);
    let scroll = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    scroll.connect_scroll(glib::clone!(
        #[weak]
        volume,
        #[upgrade_or]
        glib::Propagation::Stop,
        move |_, _, dy| {
            volume.set_value((volume.value() - dy * 5.0).clamp(0.0, 100.0));
            glib::Propagation::Stop
        }
    ));
    sound.add_controller(scroll);
    {
        let (widget, property) = (lamp.upcast_ref::<gtk::Widget>(), "pause");
        let click = gtk::GestureClick::new();
        click.set_button(1);
        click.connect_pressed(glib::clone!(
            #[strong]
            player,
            move |gesture, _, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                player.command(&["cycle", property]);
            }
        ));
        widget.add_controller(click);
    }
    for (dial, is_channel) in [(&channel, true), (&sound, false)] {
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.connect_pressed(glib::clone!(
            #[weak]
            volume,
            #[strong]
            jump,
            move |gesture, _, _, _| {
                let button = gesture.current_button();
                if button != 1 && button != 3 {
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if is_channel {
                    jump(button == 3);
                } else {
                    let delta = if button == 3 { 5.0 } else { -5.0 };
                    volume.set_value((volume.value() + delta).clamp(0.0, 100.0));
                }
            }
        ));
        dial.add_controller(click);
        dial.set_cursor_from_name(Some("pointer"));
    }
    let dim = Rc::new(Cell::new(0.0f64));
    lamp.set_draw_func(glib::clone!(
        #[strong]
        dim,
        move |_, cr, w, h| {
            cr.set_source_rgba(0.04, 0.02, 0.0, dim.get());
            cr.arc(
                f64::from(w) / 2.0,
                f64::from(h) / 2.0,
                f64::from(w.min(h)) / 2.0,
                0.0,
                std::f64::consts::TAU,
            );
            let _ = cr.fill();
        }
    ));
    let last_path = Rc::new(RefCell::new(String::new()));
    let target = Rc::new(Cell::new(0.0f32));
    let last_time = Rc::new(Cell::new(0i64));
    surface.add_tick_callback(glib::clone!(
        #[weak]
        frame,
        #[weak]
        channel,
        #[weak]
        sound,
        #[weak]
        lamp,
        #[weak]
        volume,
        #[weak]
        previous,
        #[weak]
        next,
        #[strong]
        player,
        #[strong]
        direction,
        #[strong]
        last_path,
        #[strong]
        target,
        #[strong]
        last_time,
        #[strong]
        dim,
        #[upgrade_or]
        glib::ControlFlow::Break,
        move |surface, clock| {
            let visible = frame.is_visible();
            for widget in [
                channel.upcast_ref::<gtk::Widget>(),
                sound.upcast_ref(),
                lamp.upcast_ref(),
            ] {
                if widget.is_visible() != visible {
                    widget.set_visible(visible);
                }
            }
            if !visible {
                last_time.set(0);
                return glib::ControlFlow::Continue;
            }
            let scale =
                (f64::from(surface.width()) / 1672.0).min(f64::from(surface.height()) / 941.0);
            let x = (f64::from(surface.width()) - 1672.0 * scale) / 2.0;
            let y = (f64::from(surface.height()) - 941.0 * scale) / 2.0;
            for (widget, cx, cy, size) in [
                (channel.upcast_ref::<gtk::Widget>(), 1490.0, 225.0, 140.0),
                (sound.upcast_ref(), 1490.0, 420.0, 140.0),
                (lamp.upcast_ref(), 1590.0, 78.0, 22.0),
            ] {
                let left = (x + (cx - size / 2.0) * scale).round() as i32;
                let top = (y + (cy - size / 2.0) * scale).round() as i32;
                let side = (size * scale).round() as i32;
                if widget.margin_start() != left {
                    widget.set_margin_start(left);
                }
                if widget.margin_top() != top {
                    widget.set_margin_top(top);
                }
                if widget.width_request() != side {
                    widget.set_size_request(side, side);
                }
            }
            let state = player.state();
            if *last_path.borrow() != state.path {
                if !last_path.borrow().is_empty() {
                    target.set(target.get() + direction.replace(1.0) * 30.0);
                }
                *last_path.borrow_mut() = state.path;
            }
            let now = clock.frame_time();
            let dt = if last_time.get() == 0 {
                1.0 / 60.0
            } else {
                ((now - last_time.get()) as f64 / 1_000_000.0).min(0.1)
            };
            last_time.set(now);
            let factor = (1.0 - (-dt * 14.0).exp()) as f32;
            for (dial, desired) in [
                (&channel, target.get()),
                (&sound, -155.0 + volume.value() as f32 * 2.7),
            ] {
                let old = dial.imp().angle.get();
                // Giro firme por pasos, sin arrastre ni interpolación elástica.
                let value = desired;
                if (value - old).abs() > 0.001 {
                    dial.imp().angle.set(value);
                    dial.queue_draw();
                }
            }
            let desired = if state.paused { 0.78 } else { 0.0 };
            let value = dim.get() + (desired - dim.get()) * f64::from(factor);
            if (value - dim.get()).abs() > 0.001 {
                dim.set(value);
                lamp.queue_draw();
            }
            let text = format!(
                "{}: {}\n{}: {}\n{}",
                crate::i18n::text("Anterior"),
                previous.tooltip_text().unwrap_or_default(),
                crate::i18n::text("Siguiente"),
                next.tooltip_text().unwrap_or_default(),
                crate::i18n::text("Clic izquierdo: anterior · Clic derecho: siguiente")
            );
            if channel.tooltip_text().as_deref() != Some(text.as_str()) {
                channel.set_tooltip_text(Some(&text));
            }
            let text = format!(
                "{}: {:.0}% · {}",
                crate::i18n::text("Volumen"),
                volume.value(),
                crate::i18n::text("Clic izquierdo: bajar · Clic derecho: subir · M: silenciar")
            );
            if sound.tooltip_text().as_deref() != Some(text.as_str()) {
                sound.set_tooltip_text(Some(&text));
            }
            let text = crate::i18n::text(if state.paused { "Reproducir" } else { "Pausar" });
            if lamp.tooltip_text().as_deref() != Some(text.as_str()) {
                lamp.set_tooltip_text(Some(&text));
            }
            glib::ControlFlow::Continue
        }
    ));
}
