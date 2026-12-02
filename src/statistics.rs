use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc};

fn label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_xalign(0.0);
    label.add_css_class(class);
    label
}

fn meter(
    panel: &gtk::Box,
    name: &str,
    scale: &str,
    class: &str,
) -> (gtk::Box, gtk::Label, gtk::ProgressBar) {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 5);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = label("caption");
    title.set_text(&crate::i18n::text(name));
    title.set_hexpand(true);
    let value = label("stats-value");
    row.append(&title);
    row.append(&value);
    group.append(&row);
    let bar = gtk::ProgressBar::new();
    bar.add_css_class(class);
    group.append(&bar);
    let legend = label("stats-muted");
    legend.set_text(&crate::i18n::text(scale));
    group.append(&legend);
    panel.append(&group);
    (group, value, bar)
}

fn fraction(value: f64, maximum: f64) -> f64 {
    if value.is_finite() {
        (value / maximum).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Position {
    x: f64,
    y: f64,
}

fn position_path() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("projektor/statistics-position.json")
}

fn save_position(position: Position) {
    let target = position_path();
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        std::fs::create_dir_all(target.parent().unwrap())?;
        let temporary = target.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_vec(&position)?)?;
        std::fs::rename(temporary, target)?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("No se pudo guardar la posición de estadísticas: {error}");
    }
}

fn drag_panel(panel: &gtk::Box, title: &gtk::Label, overlay: &gtk::Overlay, layer: &gtk::Fixed) {
    let saved = std::fs::read(position_path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Position>(&bytes).ok())
        .filter(|p| p.x.is_finite() && p.y.is_finite());
    let position = Rc::new(Cell::new(saved));
    let dragging = Rc::new(Cell::new(false));
    let origin = Rc::new(Cell::new((0.0, 0.0)));
    let location = Rc::new(Cell::new((20.0, 64.0)));
    title.set_cursor_from_name(Some("grab"));
    title.set_tooltip_text(Some(&crate::i18n::text("Arrastrá para mover el panel")));
    let gesture = gtk::GestureDrag::new();
    gesture.set_button(1);
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    gesture.connect_drag_begin(glib::clone!(
        #[weak]
        panel,
        #[weak]
        title,
        #[weak]
        overlay,
        #[strong]
        location,
        #[strong]
        dragging,
        #[strong]
        origin,
        move |gesture, x, y| {
            if !panel.is_visible()
                || !title.compute_bounds(&overlay).is_some_and(|bounds| {
                    bounds.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))
                })
            {
                gesture.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            dragging.set(true);
            origin.set(location.get());
            title.set_cursor_from_name(Some("grabbing"));
        }
    ));
    gesture.connect_drag_update(glib::clone!(
        #[weak]
        panel,
        #[weak]
        overlay,
        #[weak]
        layer,
        #[strong]
        dragging,
        #[strong]
        origin,
        #[strong]
        location,
        move |_, dx, dy| {
            if !dragging.get() {
                return;
            }
            let (x, y) = origin.get();
            let max_x = (overlay.width() - panel.width() - 8).max(0);
            let max_y = (overlay.height() - panel.height() - 8).max(0);
            let next = (
                (x + dx).clamp(0.0, max_x as f64),
                (y + dy).clamp(0.0, max_y as f64),
            );
            location.set(next);
            layer.move_(&panel, next.0, next.1);
        }
    ));
    gesture.connect_drag_end(glib::clone!(
        #[weak]
        panel,
        #[weak]
        overlay,
        #[weak]
        title,
        #[strong]
        location,
        #[strong]
        position,
        #[strong]
        dragging,
        move |_, _, _| {
            if !dragging.replace(false) {
                return;
            }
            let (x, y) = location.get();
            let max_x = (overlay.width() - panel.width() - 8).max(1);
            let max_y = (overlay.height() - panel.height() - 8).max(1);
            let value = Position {
                x: fraction(x, max_x as f64),
                y: fraction(y, max_y as f64),
            };
            position.set(Some(value));
            title.set_cursor_from_name(Some("grab"));
            save_position(value);
        }
    ));
    // El gesto usa el contenedor inmóvil para evitar realimentación al mover el título.
    overlay.add_controller(gesture);
    // Las coordenadas relativas mantienen el panel visible al cambiar de monitor o tamaño.
    panel.add_tick_callback(glib::clone!(
        #[weak]
        layer,
        #[weak]
        overlay,
        #[strong]
        position,
        #[strong]
        dragging,
        #[strong]
        location,
        #[upgrade_or]
        glib::ControlFlow::Break,
        move |panel, _| {
            if !dragging.get() && panel.width() > 0 && overlay.width() > 0 {
                let max_x = (overlay.width() - panel.width() - 8).max(0);
                let max_y = (overlay.height() - panel.height() - 8).max(0);
                let (x, y) = position.get().map_or((20.min(max_x), 64.min(max_y)), |p| {
                    (
                        (p.x.clamp(0.0, 1.0) * max_x as f64).round() as i32,
                        (p.y.clamp(0.0, 1.0) * max_y as f64).round() as i32,
                    )
                });
                if location.get() != (x as f64, y as f64) {
                    location.set((x as f64, y as f64));
                    layer.move_(panel, x as f64, y as f64);
                }
            }
            glib::ControlFlow::Continue
        }
    ));
}

fn is_mkv(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mkv"))
}

fn show_mkvinfo(button: &gtk::Button, path: String) {
    let dialog = adw::Dialog::builder()
        .title("MKV · mkvinfo")
        .content_width(900)
        .content_height(650)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&adw::HeaderBar::new());
    let text = gtk::TextView::new();
    text.set_editable(false);
    text.set_monospace(true);
    text.set_left_margin(16);
    text.set_right_margin(16);
    text.set_top_margin(12);
    text.set_bottom_margin(12);
    text.buffer()
        .set_text(&crate::i18n::text("Leyendo información MKV…"));
    let scroll = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&text)
        .build();
    content.append(&scroll);
    dialog.set_child(Some(&content));
    dialog.present(Some(button));
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // La salida normal incluye la estructura del contenedor sin recorrer cada fotograma.
        let result = std::process::Command::new("mkvinfo")
            .args(["--output-charset", "UTF-8", "--ui-language", "en_US", &path])
            .output()
            .map(|output| {
                let mut report = String::from_utf8_lossy(&output.stdout).into_owned();
                if !output.status.success() {
                    report.push_str(&String::from_utf8_lossy(&output.stderr));
                }
                report
            })
            .unwrap_or_else(|error| error.to_string());
        let _ = send.send(result);
    });
    glib::timeout_add_local(
        std::time::Duration::from_millis(100),
        glib::clone!(
            #[weak]
            text,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                match receive.try_recv() {
                    Ok(report) => {
                        text.buffer().set_text(&report);
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => glib::ControlFlow::Break,
                }
            }
        ),
    );
}

pub fn install(
    overlay: &gtk::Overlay,
    views: &gtk::Stack,
    player: &Rc<crate::mpv::Player>,
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.set_halign(gtk::Align::Start);
    panel.set_valign(gtk::Align::Start);

    panel.set_width_request(320);
    panel.add_css_class("playback-statistics");
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = label("heading");
    title.set_text(&crate::i18n::text("Estadísticas de reproducción"));
    title.set_hexpand(true);
    heading.append(&title);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_tooltip_text(Some("Ctrl+I"));
    close.add_css_class("flat");
    heading.append(&close);
    panel.append(&heading);

    let summary = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let resolution = label("stats-resolution");
    resolution.set_text("—");
    resolution.set_hexpand(true);
    let fps = label("stats-badge");
    fps.set_text("— FPS");
    summary.append(&resolution);
    summary.append(&fps);
    panel.append(&summary);
    let decoder = label("stats-badge");
    decoder.set_halign(gtk::Align::Start);
    panel.append(&decoder);
    let details = label("stats-muted");
    details.set_wrap(true);
    details.set_max_width_chars(40);
    panel.append(&details);
    panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let (buffer_group, buffer_value, buffer_bar) =
        meter(&panel, "Búfer disponible", "Escala: 0–60 s", "stats-buffer");
    let (dropped_group, dropped_value, dropped_bar) = meter(
        &panel,
        "Fotogramas perdidos",
        "Escala: 0–10 fotogramas",
        "stats-dropped",
    );
    let audio = label("stats-muted");
    audio.set_wrap(true);
    audio.set_max_width_chars(40);
    panel.append(&audio);
    let mkv = gtk::Button::with_label("MKV · mkvinfo");
    mkv.set_visible(false);
    panel.append(&mkv);
    mkv.connect_clicked(glib::clone!(
        #[strong]
        player,
        move |button| {
            let path = player.state().path;
            if is_mkv(&path) {
                show_mkvinfo(button, path);
            }
        }
    ));
    panel.connect_visible_notify(glib::clone!(
        #[weak]
        mkv,
        #[strong]
        player,
        move |_| {
            mkv.set_visible(
                is_mkv(&player.state().path) && glib::find_program_in_path("mkvinfo").is_some(),
            );
        }
    ));
    panel.set_visible(false);
    let layer = gtk::Fixed::new();
    layer.set_can_target(false);
    layer.set_hexpand(true);
    layer.set_vexpand(true);
    layer.put(&panel, 20.0, 64.0);
    overlay.add_overlay(&layer);
    drag_panel(&panel, &title, overlay, &layer);
    // La capa deja pasar eventos al vídeo; interceptar los clics dentro del panel.
    let panel_click = gtk::GestureClick::new();
    panel_click.set_button(1);
    panel_click.set_propagation_phase(gtk::PropagationPhase::Capture);
    panel_click.connect_pressed(glib::clone!(
        #[weak]
        panel,
        #[weak]
        title,
        #[weak]
        close,
        #[weak]
        mkv,
        #[weak]
        overlay,
        move |gesture, _, x, y| {
            let point = gtk::graphene::Point::new(x as f32, y as f32);
            let inside = panel.is_visible()
                && panel
                    .compute_bounds(&overlay)
                    .is_some_and(|b| b.contains_point(&point));
            let header = title
                .compute_bounds(&overlay)
                .is_some_and(|b| b.contains_point(&point));
            if inside && !header {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if close
                    .compute_bounds(&overlay)
                    .is_some_and(|b| b.contains_point(&point))
                {
                    close.emit_clicked();
                } else if mkv.is_visible()
                    && mkv
                        .compute_bounds(&overlay)
                        .is_some_and(|b| b.contains_point(&point))
                {
                    mkv.emit_clicked();
                }
            } else {
                gesture.set_state(gtk::EventSequenceState::Denied);
            }
        }
    ));
    overlay.add_controller(panel_click);

    close.connect_clicked(glib::clone!(
        #[weak]
        panel,
        move |_| panel.set_visible(false)
    ));
    views.connect_visible_child_notify(glib::clone!(
        #[weak]
        panel,
        move |_| panel.set_visible(false)
    ));
    glib::timeout_add_local(
        std::time::Duration::from_secs(1),
        glib::clone!(
            #[weak]
            panel,
            #[strong]
            resolution,
            #[strong]
            fps,
            #[strong]
            decoder,
            #[strong]
            details,
            #[strong]
            buffer_group,
            #[strong]
            buffer_value,
            #[strong]
            buffer_bar,
            #[strong]
            dropped_group,
            #[strong]
            dropped_value,
            #[strong]
            dropped_bar,
            #[strong]
            audio,
            #[strong]
            mkv,
            #[strong]
            player,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if panel.is_visible() && panel.is_mapped() {
                    mkv.set_visible(
                        is_mkv(&player.state().path)
                            && glib::find_program_in_path("mkvinfo").is_some(),
                    );
                    player.command(&["__projektor_statistics"]);
                    let rows = player.state().statistics;
                    let get = |key: &str| {
                        rows.iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, v)| v.as_str())
                            .unwrap_or("")
                    };
                    resolution.set_text(get("Resolución de video"));
                    fps.set_text(
                        &get("FPS del video")
                            .parse::<f64>()
                            .map(|v| format!("{v:.2} FPS"))
                            .unwrap_or_else(|_| "— FPS".into()),
                    );
                    let hw = get("Decodificación por hardware");
                    decoder.set_text(&if hw.is_empty() || hw == "no" {
                        "CPU".into()
                    } else {
                        format!("GPU · {hw}")
                    });
                    let aspect = get("Relación de aspecto")
                        .parse::<f64>()
                        .ok()
                        .map(|v| format!("{v:.2}:1"))
                        .unwrap_or_default();
                    details.set_text(
                        &[get("Códec de video"), get("Formato de píxel"), &aspect]
                            .into_iter()
                            .filter(|v| !v.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                    let buffer = get("Búfer disponible (s)").parse::<f64>().ok();
                    buffer_group.set_visible(buffer.is_some());
                    if let Some(value) = buffer {
                        buffer_value.set_text(&format!("{value:.1} s"));
                        buffer_bar.set_fraction(fraction(value, 60.0));
                    }
                    let dropped = get("Fotogramas perdidos").parse::<f64>().ok();
                    dropped_group.set_visible(dropped.is_some());
                    if let Some(value) = dropped {
                        dropped_value.set_text(&format!("{value:.0}"));
                        dropped_bar.set_fraction(fraction(value, 10.0));
                    }
                    let audio_info = [get("Códec de audio"), get("Canales de audio")]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let rate = get("Frecuencia de audio (Hz)")
                        .parse::<f64>()
                        .ok()
                        .map(|v| format!(" · {:.1} kHz", v / 1000.0))
                        .unwrap_or_default();
                    audio.set_visible(!audio_info.is_empty());
                    audio.set_text(&format!(
                        "{}: {audio_info}{rate}",
                        crate::i18n::text("Audio")
                    ));
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    panel
}

#[cfg(test)]
mod tests {
    #[test]
    fn meters_clamp_without_hiding_actual_values() {
        assert_eq!(super::fraction(30.0, 60.0), 0.5);
        assert_eq!(super::fraction(90.0, 60.0), 1.0);
        assert_eq!(super::fraction(0.0, 10.0), 0.0);
        assert_eq!(super::fraction(-1.0, 10.0), 0.0);
        assert_eq!(super::fraction(f64::NAN, 10.0), 0.0);
    }
}
