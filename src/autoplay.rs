use crate::{library::Item, mpv::Player, progress::Progress};
use gtk::{glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

type Start = Rc<dyn Fn(String, f64, String)>;

struct Pending {
    key: (u64, u64),
    path: String,
    item: Item,
    deadline: Instant,
}

fn seconds_left(deadline: Instant, now: Instant) -> u64 {
    deadline
        .saturating_duration_since(now)
        .as_millis()
        .div_ceil(1000) as u64
}

pub fn install(
    ui: (&gtk::Overlay, &gtk::Box),
    views: &gtk::Stack,
    player: &Rc<Player>,
    progress: Rc<RefCell<Progress>>,
    epoch: Rc<Cell<u64>>,
    start: Start,
    leave: Rc<dyn Fn()>,
) {
    let (overlay, row) = ui;
    let credits = crate::credits::install(row, player);
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 14);
    panel.add_css_class("next-episode-panel");
    panel.set_halign(gtk::Align::End);
    panel.set_valign(gtk::Align::Center);
    panel.set_margin_end(28);
    panel.set_margin_start(28);
    let heading = gtk::Label::new(Some(&crate::i18n::text("A continuación")));
    heading.add_css_class("dim-label");
    heading.set_xalign(0.0);
    let title = gtk::Label::new(None);
    title.set_wrap(true);
    title.set_max_width_chars(28);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    title.add_css_class("next-title-name");
    title.set_xalign(0.0);
    let countdown = gtk::Label::new(None);
    countdown.set_xalign(0.0);
    countdown.add_css_class("title-2");
    let cancel = gtk::Button::with_label(&crate::i18n::text("Cancelar"));
    panel.append(&heading);
    let preview = gtk::Picture::builder()
        .can_shrink(true)
        .content_fit(gtk::ContentFit::Contain)
        .build();
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(320)
        .max_content_width(320)
        .min_content_height(180)
        .max_content_height(180)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .child(&preview)
        .build();
    frame.set_size_request(320, 180);
    frame.add_css_class("next-title-art");
    panel.append(&frame);
    panel.append(&title);
    panel.append(&countdown);
    panel.append(&cancel);
    panel.set_visible(false);
    overlay.add_overlay(&panel);
    let cancelled = Rc::new(Cell::new(false));
    cancel.connect_clicked(glib::clone!(
        #[strong]
        cancelled,
        move |_| cancelled.set(true)
    ));
    let mut pending: Option<Pending> = None;
    let (send, receive) = mpsc::channel();
    let player = player.clone();
    let mut handled = None;
    glib::timeout_add_local(
        Duration::from_millis(200),
        glib::clone!(
            #[weak]
            views,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let state = player.state();
                let reached = state.eof || credits.borrow().reached(&state.path, state.position);
                if cancelled.get()
                    && handled == Some((epoch.get(), state.load_generation))
                    && state.eof
                    && views.visible_child_name().as_deref() == Some("player")
                {
                    pending = None;
                    panel.set_visible(false);
                    leave();
                    return glib::ControlFlow::Continue;
                }
                if let Some(next) = pending.as_ref() {
                    let valid = next.key == (epoch.get(), state.load_generation)
                        && next.path == state.path
                        && reached
                        && state.error.is_empty()
                        && views.visible_child_name().as_deref() == Some("player");
                    if !valid || cancelled.get() {
                        let go_back = valid && cancelled.get() && state.eof;
                        if !valid {
                            handled = None;
                        }
                        pending = None;
                        panel.set_visible(false);
                        if go_back {
                            leave();
                        }
                    } else {
                        let seconds = seconds_left(next.deadline, Instant::now());
                        countdown.set_text(
                            &crate::i18n::text("Se reproducirá en {seconds}…")
                                .replace("{seconds}", &seconds.to_string()),
                        );
                        if seconds == 0 {
                            let next = pending.take().unwrap();
                            panel.set_visible(false);
                            if let Some(path) = next.item.local_path() {
                                progress.borrow_mut().register_item(&next.item);
                                start(path, 0.0, next.item.title());
                            }
                        }
                    }
                    return glib::ControlFlow::Continue;
                }
                while let Ok((request_epoch, generation, path, result, artwork)) =
                    receive.try_recv()
                {
                    // Ignora respuestas si el usuario cambió de título o volvió a la biblioteca.
                    if epoch.get() != request_epoch
                        || state.load_generation != generation
                        || state.path != path
                        || !reached
                        || views.visible_child_name().as_deref() != Some("player")
                    {
                        if handled == Some((request_epoch, generation)) {
                            handled = None;
                        }
                        continue;
                    }
                    match result {
                        Ok(Some(item)) => {
                            let item: Item = item;
                            if item.local_path().is_some() {
                                let name = match (item.parent_index_number, item.index_number) {
                                    (Some(season), Some(episode)) => format!(
                                        "{} · {} {} · {} {}",
                                        item.series_name,
                                        crate::i18n::text("Temporada"),
                                        season,
                                        crate::i18n::text("Episodio"),
                                        episode
                                    ),
                                    _ => item.title(),
                                };
                                title.set_text(&name);
                                let artwork: Option<crate::library::DecodedImage> = artwork;
                                preview.set_paintable(
                                    artwork.as_ref().map(|image| image.texture()).as_ref(),
                                );
                                frame.set_visible(artwork.is_some());
                                let delay = crate::settings::Settings::load().autoplay_seconds;
                                countdown.set_text(
                                    &crate::i18n::text("Se reproducirá en {seconds}…")
                                        .replace("{seconds}", &delay.to_string()),
                                );
                                cancelled.set(false);
                                pending = Some(Pending {
                                    key: (request_epoch, generation),
                                    path,
                                    item,
                                    deadline: Instant::now()
                                        + Duration::from_secs(u64::from(delay)),
                                });
                                panel.set_visible(true);
                                cancel.grab_focus();
                            } else {
                                leave();
                            }
                        }
                        Ok(None) => {
                            cancelled.set(true);
                            if state.eof {
                                leave();
                            }
                        }
                        Err(error) => {
                            cancelled.set(true);
                            eprintln!("No se pudo buscar el siguiente título: {error}");
                            if state.eof {
                                leave();
                            }
                        }
                    }
                    return glib::ControlFlow::Continue;
                }
                let key = (epoch.get(), state.load_generation);
                if reached
                    && !state.path.is_empty()
                    && state.error.is_empty()
                    && views.visible_child_name().as_deref() == Some("player")
                    && handled != Some(key)
                {
                    handled = Some(key);
                    cancelled.set(false);
                    progress.borrow_mut().checkpoint(&state);
                    let send = send.clone();
                    std::thread::spawn(move || {
                        let result =
                            crate::catalog::run(&["next-autoplay".into(), state.path.clone()])
                                .and_then(|value| {
                                    serde_json::from_value::<Option<Item>>(value["item"].clone())
                                        .map_err(|e| e.to_string())
                                });
                        let artwork = result
                            .as_ref()
                            .ok()
                            .and_then(|item| item.as_ref())
                            .and_then(crate::library::next_title_art);
                        let _ = send.send((key.0, key.1, state.path, result, artwork));
                    });
                }
                glib::ControlFlow::Continue
            }
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_waits_five_full_seconds() {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(5);
        assert_eq!(seconds_left(deadline, now), 5);
        assert_eq!(seconds_left(deadline, now + Duration::from_millis(999)), 5);
        assert_eq!(seconds_left(deadline, now + Duration::from_secs(1)), 4);
        assert_eq!(seconds_left(deadline, now + Duration::from_millis(4999)), 1);
        assert_eq!(seconds_left(deadline, now + Duration::from_secs(5)), 0);
    }
}
