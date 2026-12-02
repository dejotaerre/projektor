use adw::prelude::*;
use gtk::{gdk, glib};

pub fn install(overlay: &gtk::Overlay) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 20);
    panel.add_css_class("player-help");
    panel.set_cursor_from_name(Some("default"));
    panel.set_margin_start(32);
    panel.set_margin_end(32);
    panel.set_margin_top(48);
    panel.set_margin_bottom(90);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let title = gtk::Label::new(Some(&crate::i18n::text("Atajos del reproductor")));
    title.add_css_class("title-1");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    header.append(&title);
    header.append(&gtk::Label::new(Some("Esc / F1 / ?")));
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_tooltip_text(Some(&crate::i18n::text("Cerrar esta ayuda")));
    header.append(&close);
    panel.append(&header);
    let groups = gtk::FlowBox::new();
    groups.set_selection_mode(gtk::SelectionMode::None);
    groups.set_min_children_per_line(1);
    groups.set_max_children_per_line(2);
    groups.set_homogeneous(true);
    groups.set_column_spacing(32);
    groups.set_row_spacing(20);
    for (heading, entries) in [
        (
            "Reproducción",
            vec![
                ("Pausar o reanudar", "Espacio / K"),
                ("Capturar fotograma sin bandas de la ventana", "F12"),
                ("Mostrar u ocultar estadísticas", "Ctrl + I"),
                ("Capítulo o película siguiente / anterior", "N / P"),
                ("Retroceder / avanzar 10 segundos", "← / → · J / L"),
                ("Retroceder / avanzar 30 segundos", "Shift + ← / →"),
                ("Ir al 0–90 % del video", "Num 0–9 (Bloq Num)"),
                ("Volver a la biblioteca", "Esc"),
            ],
        ),
        (
            "Pantalla completa",
            vec![
                ("Entrar o salir de pantalla completa", "F / F11"),
                ("Relación de aspecto siguiente / anterior", "V / Shift + V"),
            ],
        ),
        (
            "Audio",
            vec![
                ("Subir / bajar volumen", "↑ / ↓"),
                ("Silenciar o restaurar sonido", "M"),
                ("Pista siguiente / anterior", "A / Shift + A"),
            ],
        ),
        (
            "Subtítulos",
            vec![
                ("Pista siguiente / anterior", "S / Shift + S"),
                ("Adelantar / retrasar subtítulos 0,1 s", "Z / X"),
                ("Adelantar / retrasar subtítulos 1 s", "Shift + Z / X"),
                ("Subir / bajar subtítulos", "Ctrl + ↑ / ↓ · R / T"),
                ("Subir / bajar subtítulos más rápido", "Shift + R / T"),
            ],
        ),
        (
            "Ratón",
            vec![
                ("Pausar o reanudar sobre el video", "Clic"),
                ("Pantalla completa sobre el video", "Doble clic"),
            ],
        ),
        (
            "Ayuda",
            vec![
                ("Abrir esta ayuda", "F1 / ?"),
                ("Cerrar esta ayuda", "Esc / F1 / ?"),
            ],
        ),
    ] {
        let group = gtk::Box::new(gtk::Orientation::Vertical, 10);
        group.set_valign(gtk::Align::Start);
        let heading = gtk::Label::new(Some(&crate::i18n::text(heading)));
        heading.set_xalign(0.0);
        heading.add_css_class("title-3");
        group.append(&heading);
        for (description, keys) in entries {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
            let description = gtk::Label::new(Some(&crate::i18n::text(description)));
            description.set_xalign(0.0);
            description.set_hexpand(true);
            description.set_wrap(true);
            description.set_max_width_chars(38);
            row.append(&description);
            let key = gtk::Label::new(Some(&crate::i18n::text(keys)));
            key.add_css_class("monospace");
            key.add_css_class("help-key");
            key.set_valign(gtk::Align::Center);
            row.append(&key);
            group.append(&row);
        }
        groups.insert(&group, -1);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&groups)
        .build();
    panel.append(&scroll);
    close.connect_clicked(glib::clone!(
        #[weak]
        panel,
        move |_| panel.set_visible(false)
    ));
    panel.set_visible(false);
    overlay.add_overlay(&panel);
    panel
}

pub fn elevation_arrow(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<gdk::Key> {
    if !modifiers.contains(gdk::ModifierType::CONTROL_MASK)
        || modifiers.intersects(gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK)
    {
        return None;
    }
    match key {
        gdk::Key::Up => Some(gdk::Key::r),
        gdk::Key::Down => Some(gdk::Key::t),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn control_arrows_only_adjust_subtitle_height() {
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        assert_eq!(elevation_arrow(gdk::Key::Up, ctrl), Some(gdk::Key::r));
        assert_eq!(elevation_arrow(gdk::Key::Down, ctrl), Some(gdk::Key::t));
        assert_eq!(
            elevation_arrow(gdk::Key::Up, gdk::ModifierType::empty()),
            None
        );
        assert_eq!(elevation_arrow(gdk::Key::Left, ctrl), None);
        assert_eq!(
            elevation_arrow(gdk::Key::Up, ctrl | gdk::ModifierType::ALT_MASK),
            None
        );
    }
}

pub fn statistics_key(key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    matches!(key, gdk::Key::i | gdk::Key::I)
        && modifiers.contains(gdk::ModifierType::CONTROL_MASK)
        && !modifiers.intersects(gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK)
}

#[cfg(test)]
mod statistics_tests {
    use super::*;
    #[test]
    fn statistics_requires_control_and_does_not_capture_other_shortcuts() {
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        assert!(statistics_key(gdk::Key::i, ctrl));
        assert!(statistics_key(
            gdk::Key::I,
            ctrl | gdk::ModifierType::SHIFT_MASK
        ));
        assert!(!statistics_key(gdk::Key::i, gdk::ModifierType::empty()));
        assert!(!statistics_key(
            gdk::Key::i,
            ctrl | gdk::ModifierType::ALT_MASK
        ));
        assert!(!statistics_key(gdk::Key::Up, ctrl));
    }
}

pub fn keypad_percent(key: gdk::Key) -> Option<u8> {
    let digit = match key {
        gdk::Key::KP_0 => 0,
        gdk::Key::KP_1 => 1,
        gdk::Key::KP_2 => 2,
        gdk::Key::KP_3 => 3,
        gdk::Key::KP_4 => 4,
        gdk::Key::KP_5 => 5,
        gdk::Key::KP_6 => 6,
        gdk::Key::KP_7 => 7,
        gdk::Key::KP_8 => 8,
        gdk::Key::KP_9 => 9,
        _ => return None,
    };
    Some(digit * 10)
}

#[cfg(test)]
mod keypad_tests {
    use super::*;

    #[test]
    fn only_numeric_keypad_seeks_by_percentage() {
        for (index, key) in [
            gdk::Key::KP_0,
            gdk::Key::KP_1,
            gdk::Key::KP_2,
            gdk::Key::KP_3,
            gdk::Key::KP_4,
            gdk::Key::KP_5,
            gdk::Key::KP_6,
            gdk::Key::KP_7,
            gdk::Key::KP_8,
            gdk::Key::KP_9,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(keypad_percent(key), Some(index as u8 * 10));
        }
        for digit in '0'..='9' {
            assert_eq!(
                keypad_percent(gdk::Key::from_name(digit.to_string()).unwrap()),
                None
            );
        }
        assert_eq!(keypad_percent(gdk::Key::Home), None);
        assert_eq!(keypad_percent(gdk::Key::KP_Insert), None);
    }
}
