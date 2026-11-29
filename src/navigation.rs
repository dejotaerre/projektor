use crate::{library::Item, mpv::Player, progress::Progress};
use adw::prelude::*;
use gtk::glib;
use serde::Deserialize;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

#[derive(Clone, Default, Deserialize)]
struct Season {
    number: u32,
    item: Item,
}
#[derive(Clone, Default, Deserialize)]
struct Navigation {
    previous: Option<Item>,
    next: Option<Item>,
    #[serde(default)]
    seasons: Vec<Season>,
    season: Option<u32>,
    #[serde(default)]
    kind: String,
}
type Start = Rc<dyn Fn(String, f64, String)>;

pub fn install(
    container: &gtk::Box,
    views: &gtk::Stack,
    player: &Rc<Player>,
    progress: Rc<RefCell<Progress>>,
    start: Start,
) -> (gtk::Button, gtk::Button) {
    let previous = gtk::Button::from_icon_name("media-skip-backward-symbolic");
    let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
    previous.set_tooltip_text(Some(&crate::i18n::text("Título anterior")));
    next.set_tooltip_text(Some(&crate::i18n::text("Título siguiente")));
    let seasons = gtk::DropDown::from_strings(&[]);
    seasons.set_tooltip_text(Some(&crate::i18n::text("Temporada")));
    seasons.set_visible(false);
    previous.set_sensitive(false);
    next.set_sensitive(false);
    container.append(&previous);
    container.append(&next);
    container.append(&seasons);
    let data = Rc::new(RefCell::new(Navigation::default()));
    let updating = Rc::new(Cell::new(false));
    let current = Rc::new(RefCell::new(None::<Item>));
    let history = Rc::new(RefCell::new(Vec::<Item>::new()));
    let jump: Rc<dyn Fn(Item)> = Rc::new(glib::clone!(
        #[strong]
        player,
        #[strong]
        progress,
        move |item: Item| {
            if let Some(path) = item.local_path() {
                progress.borrow_mut().checkpoint(&player.state());
                progress.borrow_mut().register_item(&item);
                start(path, 0.0, item.title());
            }
        }
    ));
    for (button, backwards) in [(&previous, true), (&next, false)] {
        button.connect_clicked(glib::clone!(
            #[strong]
            data,
            #[strong]
            history,
            #[strong]
            current,
            #[strong]
            jump,
            move |_| {
                let model = data.borrow();
                let target = if backwards && model.kind == "recommended" {
                    history.borrow_mut().pop()
                } else if backwards {
                    model.previous.clone()
                } else {
                    model.next.clone()
                };
                if let Some(item) = target {
                    if !backwards
                        && model.kind == "recommended"
                        && let Some(old) = current.borrow().clone()
                    {
                        history.borrow_mut().push(old);
                    }
                    jump(item);
                }
            }
        ));
    }
    seasons.connect_selected_notify(glib::clone!(
        #[strong]
        updating,
        #[strong]
        data,
        #[strong]
        jump,
        move |dropdown| {
            if updating.get() {
                return;
            }
            let model = data.borrow();
            if let Some(season) = model.seasons.get(dropdown.selected() as usize)
                && Some(season.number) != model.season
            {
                jump(season.item.clone());
            }
        }
    ));
    type Response = (String, u64, Result<(Navigation, Option<Item>), String>);
    let (send, receive) = mpsc::channel::<Response>();
    let mut requested = (String::new(), 0);
    glib::timeout_add_local(
        Duration::from_millis(200),
        glib::clone!(
            #[weak]
            container,
            #[weak]
            views,
            #[weak]
            previous,
            #[weak]
            next,
            #[weak]
            seasons,
            #[strong]
            player,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let state = player.state();
                while let Ok((path, generation, result)) = receive.try_recv() {
                    if state.path != path || state.load_generation != generation {
                        continue;
                    }
                    match result {
                        Ok((model, item)) => {
                            let model: Navigation = model;
                            if model.kind != "recommended" {
                                history.borrow_mut().clear();
                            }
                            previous.set_sensitive(
                                model.previous.is_some()
                                    || (model.kind == "recommended"
                                        && !history.borrow().is_empty()),
                            );
                            next.set_sensitive(model.next.is_some());
                            next.set_tooltip_text(Some(&crate::i18n::text(
                                if model.kind == "recommended" {
                                    "Reproducir una recomendada"
                                } else {
                                    "Título siguiente"
                                },
                            )));
                            updating.set(true);
                            let labels: Vec<_> = model
                                .seasons
                                .iter()
                                .map(|s| {
                                    if s.number == 0 {
                                        crate::i18n::text("Especiales")
                                    } else {
                                        format!("{} {}", crate::i18n::text("Temporada"), s.number)
                                    }
                                })
                                .collect();
                            seasons.set_model(Some(&gtk::StringList::new(
                                &labels.iter().map(String::as_str).collect::<Vec<_>>(),
                            )));
                            seasons.set_selected(
                                model
                                    .seasons
                                    .iter()
                                    .position(|s| Some(s.number) == model.season)
                                    .map_or(gtk::INVALID_LIST_POSITION, |n| n as u32),
                            );
                            seasons.set_visible(!model.seasons.is_empty());
                            *data.borrow_mut() = model;
                            *current.borrow_mut() = item;
                            updating.set(false);
                        }
                        Err(error) => {
                            container.set_tooltip_text(Some(&error));
                        }
                    }
                }
                let key = (state.path.clone(), state.load_generation);
                if views.visible_child_name().as_deref() == Some("player")
                    && !state.path.is_empty()
                    && key != requested
                {
                    requested = key.clone();
                    previous.set_sensitive(false);
                    next.set_sensitive(false);
                    seasons.set_visible(false);
                    let send = send.clone();
                    std::thread::spawn(move || {
                        let result =
                            crate::catalog::run(&["playback-navigation".into(), key.0.clone()])
                                .and_then(|value| {
                                    let model = serde_json::from_value::<Navigation>(value.clone())
                                        .map_err(|e| e.to_string())?;
                                    let item = serde_json::from_value::<Option<Item>>(
                                        value["current"].clone(),
                                    )
                                    .map_err(|e| e.to_string())?;
                                    Ok((model, item))
                                });
                        let _ = send.send((key.0, key.1, result));
                    });
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    (previous, next)
}
