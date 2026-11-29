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
    overlay: &gtk::Overlay,
    views: &gtk::Stack,
    player: &Rc<Player>,
    progress: Rc<RefCell<Progress>>,
    epoch: Rc<Cell<u64>>,
    start: Start,
    leave: Rc<dyn Fn()>,
) {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 14);
    panel.add_css_class("next-episode-panel");
    panel.set_halign(gtk::Align::End);
    panel.set_valign(gtk::Align::Center);
    panel.set_margin_end(28);
    panel.set_margin_start(28);
    let heading = gtk::Label::new(Some(&crate::i18n::text("A continuación")));
    heading.add_css_class("title-3");
    heading.set_xalign(0.0);
    let title = gtk::Label::new(None);
    title.set_wrap(true);
    title.set_max_width_chars(38);
    title.set_xalign(0.0);
    let countdown = gtk::Label::new(None);
    countdown.set_xalign(0.0);
    countdown.add_css_class("title-2");
    let cancel = gtk::Button::with_label(&crate::i18n::text("Cancelar"));
    panel.append(&heading);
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
                if let Some(next) = pending.as_ref() {
                    let valid = next.key == (epoch.get(), state.load_generation)
                        && next.path == state.path
                        && state.eof
                        && state.error.is_empty()
                        && views.visible_child_name().as_deref() == Some("player");
                    if !valid || cancelled.get() {
                        let go_back = valid && cancelled.get();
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
                while let Ok((request_epoch, generation, path, result)) = receive.try_recv() {
                    // Ignora respuestas si el usuario cambió de título o volvió a la biblioteca.
                    if epoch.get() != request_epoch
                        || state.load_generation != generation
                        || state.path != path
                        || !state.eof
                        || views.visible_child_name().as_deref() != Some("player")
                    {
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
                                countdown.set_text(
                                    &crate::i18n::text("Se reproducirá en {seconds}…")
                                        .replace("{seconds}", "5"),
                                );
                                cancelled.set(false);
                                pending = Some(Pending {
                                    key: (request_epoch, generation),
                                    path,
                                    item,
                                    deadline: Instant::now() + Duration::from_secs(5),
                                });
                                panel.set_visible(true);
                                cancel.grab_focus();
                            } else {
                                leave();
                            }
                        }
                        Ok(None) => leave(),
                        Err(error) => {
                            eprintln!("No se pudo buscar el siguiente episodio: {error}");
                            leave();
                        }
                    }
                    return glib::ControlFlow::Continue;
                }
                let key = (epoch.get(), state.load_generation);
                if state.eof
                    && !state.path.is_empty()
                    && state.error.is_empty()
                    && views.visible_child_name().as_deref() == Some("player")
                    && handled != Some(key)
                {
                    handled = Some(key);
                    progress.borrow_mut().checkpoint(&state);
                    let send = send.clone();
                    std::thread::spawn(move || {
                        let result =
                            crate::catalog::run(&["next-episode".into(), state.path.clone()])
                                .and_then(|value| {
                                    serde_json::from_value::<Option<Item>>(value["item"].clone())
                                        .map_err(|e| e.to_string())
                                });
                        let _ = send.send((key.0, key.1, state.path, result));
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
