use adw::prelude::*;
use gtk::{gdk, glib};

pub fn present(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::PreferencesDialog::builder()
        .title(crate::i18n::text("Atajos del reproductor"))
        .content_width(640)
        .content_height(760)
        .build();
    let page = adw::PreferencesPage::new();
    for (heading, entries) in [
        (
            "Reproducción",
            vec![
                ("Pausar o reanudar", "Espacio / K"),
                ("Capturar fotograma sin bandas de la ventana", "F12"),
                ("Capítulo o película siguiente / anterior", "N / P"),
                ("Retroceder / avanzar 10 segundos", "← / → · J / L"),
                ("Retroceder / avanzar 30 segundos", "Shift + ← / →"),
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
            vec![("Abrir esta ayuda", "F1 / ?"), ("Cerrar esta ayuda", "Esc")],
        ),
    ] {
        let group = adw::PreferencesGroup::builder()
            .title(crate::i18n::text(heading))
            .build();
        for (description, keys) in entries {
            let row = adw::ActionRow::builder()
                .title(crate::i18n::text(description))
                .build();
            let key = gtk::Label::new(Some(&crate::i18n::text(keys)));
            key.add_css_class("monospace");
            key.set_margin_start(18);
            row.add_suffix(&key);
            group.add(&row);
        }
        page.add(&group);
    }
    dialog.add(&page);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        dialog,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                dialog.close();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    dialog.add_controller(keys);
    dialog.present(Some(parent));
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
