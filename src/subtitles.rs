use crate::library::Item;
use adw::prelude::*;
use gtk::glib;
use serde_json::Value;
use std::{cell::Cell, rc::Rc, sync::mpsc, time::Duration};

fn background(args: Vec<String>, done: impl FnOnce(Result<Value, String>) + 'static) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(crate::catalog::run(&args));
    });
    let mut done = Some(done);
    glib::timeout_add_local(Duration::from_millis(100), move || match rx.try_recv() {
        Ok(result) => {
            done.take().unwrap()(result);
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => {
            done.take().unwrap()(Err("La operación se interrumpió.".into()));
            glib::ControlFlow::Break
        }
    });
}
fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&crate::i18n::text(text)));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}
fn value_text(value: &Value) -> String {
    if value.is_null() {
        String::new()
    } else {
        value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string())
    }
}
fn clear(body: &gtk::Box) {
    while let Some(child) = body.first_child() {
        body.remove(&child);
    }
}
fn inventory(body: &gtk::Box, value: &Value) {
    clear(body);
    if let Some(rows) = value["current"].as_array() {
        for row in rows {
            let text = format!(
                "{} · {} · {}",
                row["name"].as_str().unwrap_or(""),
                row["format"].as_str().unwrap_or(""),
                crate::i18n::text(if row["external"] == true {
                    "Externo"
                } else {
                    "Integrado"
                })
            );
            body.append(&label(&text));
        }
        if rows.is_empty() {
            body.append(&label("No hay subtítulos disponibles para este título."));
        }
    }
}

fn search_title(item: &Item) -> String {
    if item.kind == "Episode" {
        if let (Some(season), Some(episode)) = (item.parent_index_number, item.index_number)
            && !item.series_name.trim().is_empty()
        {
            return format!("{} T{season:02}E{episode:02}", item.series_name.trim());
        }
        return item.title();
    }
    if item.english_title.is_empty() {
        item.name.clone()
    } else {
        item.english_title.clone()
    }
}

fn search_query(item: &Item) -> String {
    std::path::Path::new(&item.path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| search_title(item))
}

pub fn show(parent: &impl IsA<gtk::Widget>, item: &Item, changed: Rc<dyn Fn()>) {
    let dialog = adw::Dialog::builder()
        .title(crate::i18n::text("Administrar subtítulos"))
        .content_width(760)
        .content_height(680)
        .build();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&adw::HeaderBar::new());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(20);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.append(&label(&search_title(item)));
    let heading = label("Mis subtítulos");
    heading.add_css_class("title-3");
    body.append(&heading);
    let current = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.append(&current);
    body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let heading = label("Buscar otros subtítulos");
    heading.add_css_class("title-3");
    body.append(&heading);
    let query = gtk::Entry::builder()
        .hexpand(true)
        .text(search_query(item))
        .build();
    query.set_placeholder_text(Some(&crate::i18n::text("Título o nombre de la versión")));
    body.append(&query);
    body.append(&label("Idioma"));
    let language = crate::i18n::dropdown(&["Español", "Inglés", "Portugués (Brasil)", "Portugués"]);
    language.set_selected(match crate::i18n::language() {
        "en" => 1,
        "pt_BR" => 2,
        _ => 0,
    });
    body.append(&language);
    let search = gtk::Button::with_label(&crate::i18n::text("Buscar"));
    search.add_css_class("suggested-action");
    body.append(&search);
    body.append(&label("Elegí una versión compatible con tu archivo. La búsqueda manual no garantiza sincronización. Cada descarga consume el cupo del proveedor."));
    let status = label("Cargando subtítulos…");
    body.append(&status);
    let results = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.append(&results);
    let more = gtk::Button::with_label(&crate::i18n::text("Más resultados"));
    more.set_visible(false);
    body.append(&more);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&body)
        .build();
    outer.append(&scroll);
    dialog.set_child(Some(&outer));
    let dirty = Rc::new(Cell::new(false));
    dialog.connect_closed(glib::clone!(
        #[strong]
        dirty,
        move |_| {
            if dirty.get() {
                crate::catalog::changed();
                changed();
            }
        }
    ));
    background(
        vec!["subtitles-list".into(), item.id.clone()],
        glib::clone!(
            #[weak]
            current,
            #[weak]
            status,
            move |result| match result {
                Ok(value) => {
                    inventory(&current, &value);
                    if status.text() == crate::i18n::text("Cargando subtítulos…") {
                        status.set_text("");
                    }
                }
                Err(error) => status.set_text(&crate::i18n::text(&error)),
            }
        ),
    );
    let page = Rc::new(Cell::new(1u64));
    query.connect_changed(glib::clone!(
        #[weak]
        more,
        #[strong]
        page,
        move |_| {
            page.set(1);
            more.set_visible(false);
        }
    ));
    language.connect_selected_notify(glib::clone!(
        #[weak]
        more,
        #[strong]
        page,
        move |_| {
            page.set(1);
            more.set_visible(false);
        }
    ));
    query.connect_activate(glib::clone!(
        #[weak]
        search,
        move |_| {
            if search.is_sensitive() {
                search.emit_clicked();
            }
        }
    ));

    let perform: Rc<dyn Fn(bool)> = Rc::new(glib::clone!(
        #[weak]
        body,
        #[weak]
        dialog,
        #[weak]
        current,
        #[weak]
        query,
        #[weak]
        language,
        #[weak]
        search,
        #[weak]
        more,
        #[weak]
        status,
        #[weak]
        results,
        #[strong]
        page,
        #[strong]
        dirty,
        #[strong]
        item,
        move |next| {
            if !next {
                page.set(1);
                clear(&results);
            }
            let lang = ["es", "en", "pt-br", "pt"][language.selected().min(3) as usize].to_string();
            search.set_sensitive(false);
            more.set_sensitive(false);
            query.set_sensitive(false);
            language.set_sensitive(false);
            status.set_text(&crate::i18n::text("Buscando subtítulos…"));
            background(
                vec![
                    "subtitles-search".into(),
                    item.id.clone(),
                    lang.clone(),
                    query.text().into(),
                    page.get().to_string(),
                ],
                glib::clone!(
                    #[weak]
                    body,
                    #[weak]
                    dialog,
                    #[weak]
                    current,
                    #[weak]
                    query,
                    #[weak]
                    language,
                    #[weak]
                    search,
                    #[weak]
                    more,
                    #[weak]
                    status,
                    #[weak]
                    results,
                    #[strong]
                    page,
                    #[strong]
                    dirty,
                    #[strong]
                    item,
                    move |result| {
                        search.set_sensitive(true);
                        more.set_sensitive(true);
                        query.set_sensitive(true);
                        language.set_sensitive(true);
                        match result {
                            Err(error) => {
                                status.set_text(&crate::i18n::text(&error));
                                more.set_visible(false);
                            }
                            Ok(value) => {
                                let rows = value["results"].as_array().cloned().unwrap_or_default();
                                status.set_text(&crate::i18n::text(if rows.is_empty() {
                                    "No se encontraron subtítulos."
                                } else {
                                    "Compará la versión y elegí Descargar."
                                }));
                                more.set_visible(
                                    page.get() < value["total_pages"].as_u64().unwrap_or(1),
                                );
                                page.set(page.get() + 1);
                                for row in rows {
                                    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
                                    card.add_css_class("card");
                                    let title = label(row["name"].as_str().unwrap_or(""));
                                    title.add_css_class("heading");
                                    card.append(&title);
                                    let mut facts = vec![
                                        value_text(&row["title"]),
                                        value_text(&row["year"]),
                                        lang.clone(),
                                        format!(
                                            "{}: {}",
                                            crate::i18n::text("Descargas"),
                                            value_text(&row["downloads"])
                                        ),
                                    ];
                                    let fps = value_text(&row["fps"]);
                                    if fps.parse::<f64>().unwrap_or(0.0) > 0.0 {
                                        facts.push(format!("FPS {fps}"));
                                    }
                                    let facts = label(
                                        &facts
                                            .into_iter()
                                            .filter(|s| !s.is_empty())
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                    );
                                    facts.set_margin_start(8);
                                    facts.set_margin_end(8);
                                    title.set_margin_start(8);
                                    title.set_margin_end(8);
                                    title.set_margin_top(8);
                                    card.append(&facts);
                                    if row["hearing_impaired"] == true {
                                        card.append(&label("Incluye descripciones de sonidos"));
                                    }
                                    if row["machine_translated"] == true {
                                        card.append(&label("Traducción automática"));
                                    }
                                    let download =
                                        gtk::Button::with_label(&crate::i18n::text("Descargar"));
                                    download.set_margin_start(8);
                                    download.set_margin_end(8);
                                    download.set_margin_bottom(8);
                                    card.append(&download);
                                    results.append(&card);
                                    download.connect_clicked(glib::clone!(
                                        #[weak]
                                        dialog,
                                        #[weak]
                                        current,
                                        #[weak]
                                        status,
                                        #[weak]
                                        body,
                                        #[strong]
                                        dirty,
                                        #[strong]
                                        item,
                                        #[strong]
                                        lang,
                                        move |_| {
                                            body.set_sensitive(false);
                                            dialog.set_can_close(false);
                                            status.set_text(&crate::i18n::text(
                                                "Descargando subtítulo…",
                                            ));
                                            background(
                                                vec![
                                                    "subtitles-download".into(),
                                                    item.id.clone(),
                                                    lang.clone(),
                                                    row["file_id"].to_string(),
                                                ],
                                                glib::clone!(
                                                    #[weak]
                                                    dialog,
                                                    #[weak]
                                                    current,
                                                    #[weak]
                                                    status,
                                                    #[weak]
                                                    body,
                                                    #[strong]
                                                    dirty,
                                                    move |result| {
                                                        body.set_sensitive(true);
                                                        dialog.set_can_close(true);
                                                        match result {
                                                            Ok(value) => {
                                                                dirty.set(true);
                                                                inventory(&current, &value);
                                                                status.set_text(
                                                                    &crate::i18n::text(
                                                                        value["message"]
                                                                            .as_str()
                                                                            .unwrap_or(""),
                                                                    ),
                                                                );
                                                                if let Some(remaining) =
                                                                    value["remaining_downloads"]
                                                                        .as_u64()
                                                                {
                                                                    status.set_text(&format!(
                                                                        "{}\n{}: {}",
                                                                        status.text(),
                                                                        crate::i18n::text(
                                                                            "Descargas restantes"
                                                                        ),
                                                                        remaining
                                                                    ));
                                                                }
                                                            }
                                                            Err(error) => status.set_text(
                                                                &crate::i18n::text(&error),
                                                            ),
                                                        }
                                                    }
                                                ),
                                            );
                                        }
                                    ));
                                }
                            }
                        }
                    }
                ),
            );
        }
    ));
    search.connect_clicked(glib::clone!(
        #[strong]
        perform,
        move |_| perform(false)
    ));
    more.connect_clicked(glib::clone!(
        #[strong]
        perform,
        move |_| perform(true)
    ));
    dialog.present(Some(parent));
    if std::env::var_os("PROJEKTOR_SUBTITLES_SEARCH_PREVIEW").is_some() {
        search.emit_clicked();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_search_uses_series_and_padded_numbers() {
        let mut item = Item {
            kind: "Episode".into(),
            series_name: "Colony".into(),
            name: "Episodio 4".into(),
            english_title: "Episode 4".into(),
            parent_index_number: Some(1),
            index_number: Some(4),
            ..Default::default()
        };
        assert_eq!(search_title(&item), "Colony T01E04");
        item.series_name = "Stargate SG-1".into();
        item.parent_index_number = Some(10);
        item.index_number = Some(20);
        assert_eq!(search_title(&item), "Stargate SG-1 T10E20");
        item.parent_index_number = Some(0);
        item.index_number = Some(1);
        assert_eq!(search_title(&item), "Stargate SG-1 T00E01");
    }

    #[test]
    fn search_preserves_full_release_filename_without_directories() {
        for (kind, filename) in [
            ("Episode", "Colony.S01E04.1080p.WEB-DL.DD5.1.H264-GROUP.mkv"),
            ("Movie", "The Fifth Element (1997) 1080p BluRay HEVC.mkv"),
        ] {
            let item = Item {
                kind: kind.into(),
                path: format!("/media/videos/{filename}"),
                name: "Título traducido".into(),
                ..Default::default()
            };
            assert_eq!(search_query(&item), filename);
        }
        let item = Item {
            kind: "Episode".into(),
            series_name: "Colony".into(),
            parent_index_number: Some(1),
            index_number: Some(4),
            ..Default::default()
        };
        assert_eq!(search_query(&item), "Colony T01E04");
    }

    #[test]
    fn movie_search_keeps_its_title() {
        let item = Item {
            kind: "Movie".into(),
            name: "Regreso al futuro".into(),
            english_title: "Back to the Future".into(),
            ..Default::default()
        };
        assert_eq!(search_title(&item), "Back to the Future");
    }
}
