use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Carousel {
    pub key: String,
    pub title: String,
    pub enabled: bool,
}
fn row(key: &str, title: &str) -> Carousel {
    Carousel {
        key: key.into(),
        title: title.into(),
        enabled: true,
    }
}
pub fn defaults(items: &[crate::library::Item]) -> Vec<Carousel> {
    let mut rows = vec![
        row("watching", "Seguir viendo"),
        row("latest", "Últimas novedades"),
        row("sagas", "Sagas"),
        row("series", "Series"),
        row("musicvideos", "Videos musicales"),
    ];
    let mut genres: BTreeSet<String> = items
        .iter()
        .filter(|i| matches!(i.kind.as_str(), "Movie" | "Series"))
        .flat_map(crate::library::genre_names)
        .map(str::to_owned)
        .collect();
    for genre in [
        "Acción",
        "Comedia y humor",
        "Aventura",
        "Ciencia ficción",
        "Terror",
        "Drama",
        "Suspense",
        "Animación",
    ] {
        if genres.remove(genre) {
            rows.push(row(&format!("genre:{genre}"), genre));
        }
    }
    for genre in genres {
        rows.push(row(&format!("genre:{genre}"), &genre));
    }
    rows.push(row("next", "A continuación"));
    rows
}
fn path() -> std::path::PathBuf {
    glib::user_config_dir().join("projektor/home-carousels.json")
}
fn load() -> Result<Option<Vec<Carousel>>, String> {
    match std::fs::read(path()) {
        Ok(bytes) => {
            let rows: Vec<Carousel> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            validate(&rows)?;
            Ok(Some(rows))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
fn validate(rows: &[Carousel]) -> Result<(), String> {
    let mut keys = BTreeSet::new();
    if rows.len() > 100
        || rows.iter().any(|r| {
            r.title.trim().is_empty()
                || r.title.len() > 200
                || !keys.insert(&r.key)
                || !(matches!(
                    r.key.as_str(),
                    "watching"
                        | "latest"
                        | "sagas"
                        | "series"
                        | "musicvideos"
                        | "next"
                        | "favorites"
                ) || r
                    .key
                    .strip_prefix("genre:")
                    .is_some_and(|g| !g.is_empty() && g.len() <= 160))
        })
    {
        return Err(crate::i18n::text("Configuración de carruseles no válida."));
    }
    Ok(())
}
pub fn configured(items: &[crate::library::Item]) -> Vec<Carousel> {
    load().ok().flatten().unwrap_or_else(|| defaults(items))
}
fn save(rows: &[Carousel]) -> Result<(), String> {
    validate(rows)?;
    let target = path();
    std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("projektor");
    std::fs::create_dir_all(root.join("changes")).map_err(|e| e.to_string())?;
    let stamp = glib::DateTime::now_local()
        .map_err(|e| e.to_string())?
        .format("%Y%m%d_%H%M%S_%f")
        .map_err(|e| e.to_string())?;
    let backup = root.join("backups").join(format!("{stamp}_HOME_CAROUSELS"));
    std::fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
    if target.exists() {
        std::fs::copy(&target, backup.join("home-carousels.json")).map_err(|e| e.to_string())?;
    }
    glib::file_set_contents(
        &target,
        &serde_json::to_vec_pretty(rows).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        root.join("changes")
            .join(format!("{stamp}_HOME_CAROUSELS.md")),
        "Guardado orden y visibilidad de carruseles de Inicio. Respaldo previo en BACKUPS.\n",
    )
    .map_err(|e| e.to_string())?;
    crate::catalog::changed();
    Ok(())
}
fn render(list: &gtk::Box, rows: &Rc<RefCell<Vec<Carousel>>>) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let snapshot = rows.borrow().clone();
    for (index, value) in snapshot.iter().enumerate() {
        let line = adw::ActionRow::builder()
            .title(crate::i18n::text(&value.title))
            .build();
        let enabled = gtk::Switch::builder()
            .active(value.enabled)
            .valign(gtk::Align::Center)
            .build();
        enabled.set_tooltip_text(Some(&crate::i18n::text("Mostrar en Inicio")));
        enabled.connect_active_notify(glib::clone!(
            #[strong]
            rows,
            move |s| rows.borrow_mut()[index].enabled = s.is_active()
        ));
        line.add_prefix(&enabled);
        for (icon, caption, delta) in [
            ("go-up-symbolic", "Subir", -1isize),
            ("go-down-symbolic", "Bajar", 1),
        ] {
            let button = gtk::Button::from_icon_name(icon);
            button.set_tooltip_text(Some(&crate::i18n::text(caption)));
            button.set_valign(gtk::Align::Center);
            button.set_sensitive(if delta < 0 {
                index > 0
            } else {
                index + 1 < snapshot.len()
            });
            button.connect_clicked(glib::clone!(
                #[weak]
                list,
                #[strong]
                rows,
                move |_| {
                    rows.borrow_mut()
                        .swap(index, (index as isize + delta) as usize);
                    render(&list, &rows);
                }
            ));
            line.add_suffix(&button);
        }
        let remove = gtk::Button::from_icon_name("edit-delete-symbolic");
        remove.set_valign(gtk::Align::Center);
        remove.set_tooltip_text(Some(&crate::i18n::text("Quitar carrusel")));
        remove.connect_clicked(glib::clone!(
            #[weak]
            list,
            #[strong]
            rows,
            move |_| {
                rows.borrow_mut().remove(index);
                render(&list, &rows);
            }
        ));
        line.add_suffix(&remove);
        list.append(&line);
    }
}
pub fn page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(crate::i18n::text("Inicio"))
        .icon_name("go-home-symbolic")
        .build();
    let group=adw::PreferencesGroup::builder().title(crate::i18n::text("Carruseles de Inicio")).description(crate::i18n::text("Elegí cuáles mostrar y usá las flechas para ordenarlos. Los carruseles sin contenido se ocultan automáticamente.")).build();
    page.add(&group);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    group.add(&list);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    let rows = Rc::new(RefCell::new(Vec::new()));
    let add_group = adw::PreferencesGroup::builder()
        .title(crate::i18n::text("Agregar carrusel"))
        .build();
    page.add(&add_group);
    let choose = gtk::DropDown::from_strings(&[&crate::i18n::text("Cargando…")]);
    choose.set_sensitive(false);
    add_group.add(&choose);
    let add = gtk::Button::with_label(&crate::i18n::text("Agregar carrusel"));
    add.set_sensitive(false);
    add_group.add(&add);
    let save_button = gtk::Button::with_label(&crate::i18n::text("Guardar carruseles"));
    save_button.add_css_class("suggested-action");
    save_button.set_sensitive(false);
    add_group.add(&save_button);
    add_group.add(&status);
    save_button.connect_clicked(glib::clone!(
        #[strong]
        rows,
        #[weak]
        status,
        move |_| {
            match save(&rows.borrow()) {
                Ok(()) => status.set_text(&crate::i18n::text("Carruseles guardados.")),
                Err(e) => status.set_text(&e),
            }
        }
    ));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::catalog::query(None));
    });
    glib::timeout_add_local(
        std::time::Duration::from_millis(100),
        glib::clone!(
            #[weak]
            list,
            #[weak]
            status,
            #[weak]
            choose,
            #[weak]
            add,
            #[weak]
            save_button,
            #[strong]
            rows,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let result = match rx.try_recv() {
                    Ok(r) => r,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        return glib::ControlFlow::Continue;
                    }
                    Err(_) => return glib::ControlFlow::Break,
                };
                match result {
                    Ok(catalog) => {
                        let mut options = defaults(&catalog.items);
                        options.push(row("favorites", "Favoritos"));
                        match load() {
                            Ok(saved) => {
                                *rows.borrow_mut() =
                                    saved.unwrap_or_else(|| defaults(&catalog.items))
                            }
                            Err(e) => {
                                status.set_text(&e);
                                return glib::ControlFlow::Break;
                            }
                        }
                        render(&list, &rows);
                        let labels: Vec<String> = options
                            .iter()
                            .map(|r| crate::i18n::text(&r.title))
                            .collect();
                        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                        choose.set_model(Some(&gtk::StringList::new(&refs)));
                        choose.set_selected(0);
                        choose.set_sensitive(true);
                        add.set_sensitive(true);
                        save_button.set_sensitive(true);
                        add.connect_clicked(glib::clone!(
                            #[weak]
                            choose,
                            #[weak]
                            list,
                            #[weak]
                            status,
                            #[strong]
                            rows,
                            move |_| {
                                if let Some(value) = options.get(choose.selected() as usize) {
                                    {
                                        let mut saved = rows.borrow_mut();
                                        if let Some(existing) =
                                            saved.iter_mut().find(|r| r.key == value.key)
                                        {
                                            existing.enabled = true;
                                        } else {
                                            saved.push(value.clone());
                                        }
                                    }
                                    render(&list, &rows);
                                    status.set_text("");
                                }
                            }
                        ));
                    }
                    Err(e) => status.set_text(&e),
                }
                glib::ControlFlow::Break
            }
        ),
    );
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_visibility_removal_and_genres_survive_roundtrip() {
        let mut movie = crate::library::Item::default();
        movie.kind = "Movie".into();
        movie.genres = vec!["Action".into(), "Comedy".into(), "Action".into()];
        let mut rows = defaults(&[movie]);
        assert_eq!(rows.iter().filter(|r| r.key == "genre:Acción").count(), 1);
        rows.swap(0, 1);
        rows[0].enabled = false;
        rows.retain(|r| r.key != "series");
        rows.push(row("favorites", "Favoritos"));
        validate(&rows).unwrap();
        let restored: Vec<Carousel> =
            serde_json::from_slice(&serde_json::to_vec(&rows).unwrap()).unwrap();
        assert_eq!(rows, restored);
        assert_eq!(restored[0].key, "latest");
        assert!(!restored[0].enabled);
        validate(&[]).unwrap();
        rows.push(row("favorites", "Favoritos"));
        assert!(validate(&rows).is_err());
    }
}
