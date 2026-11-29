use crate::library::Item;
use adw::prelude::*;
use gtk::glib;
use serde_json::Value;
use std::{rc::Rc, sync::mpsc, time::Duration};

fn background(
    args: Vec<String>,
    input: Option<String>,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let changed = matches!(args[0].as_str(), "metadata-apply" | "metadata-reset");
        let result = crate::catalog::run_input(&args, input);
        if changed && result.is_ok() {
            crate::catalog::changed();
        }
        let _ = tx.send(result);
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

pub fn settings_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(crate::i18n::text("Metadatos en Internet" ))
        .description(crate::i18n::text("TMDB · Películas y series en el idioma seleccionado, con inglés como alternativa. La clave se guarda al pulsar Guardar clave. Los títulos nuevos se identifican automáticamente si la coincidencia es clara; podés corregirla desde ⋮." ))
        .build();
    group.set_margin_top(12);
    group.set_margin_bottom(28);
    let token = adw::PasswordEntryRow::builder()
        .title(crate::i18n::text("Clave API o token de lectura de TMDB"))
        .build();
    group.add(&token);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_margin_top(12);
    buttons.set_margin_bottom(12);
    let save = gtk::Button::with_label(&crate::i18n::text("Guardar clave"));
    let test = gtk::Button::with_label(&crate::i18n::text("Probar conexión"));
    save.set_size_request(-1, 42);
    test.set_size_request(-1, 42);
    buttons.append(&save);
    buttons.append(&test);
    group.add(&buttons);
    group.add(&gtk::LinkButton::with_label(
        "https://www.themoviedb.org/settings/api",
        &crate::i18n::text("Registrar la clave de Projektor en TMDB"),
    ));
    let status = gtk::Label::new(Some(&crate::i18n::text("Comprobando configuración…")));
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_margin_top(10);
    status.set_margin_bottom(16);
    group.add(&status);
    background(
        vec!["metadata-config".into()],
        None,
        glib::clone!(
            #[weak]
            status,
            move |result| {
                status.set_text(&crate::i18n::text(match result {
                    Ok(ref value) if value["configured"] == true => {
                        "Ya hay una clave guardada. Dejá el campo vacío para conservarla."
                    }
                    Ok(_) => "Todavía no hay una clave guardada.",
                    Err(ref e) => e,
                }));
            }
        ),
    );
    save.connect_clicked(glib::clone!(
        #[weak]
        token,
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Guardando clave…"));
            let input = serde_json::json!({"token": token.text().as_str()}).to_string();
            background(
                vec!["metadata-save-config".into()],
                Some(input),
                glib::clone!(
                    #[weak]
                    token,
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => {
                                token.set_text(&crate::i18n::text(""));
                                status.set_text(&crate::i18n::text(
                                    value["message"].as_str().unwrap_or("Guardado"),
                                ));
                            }
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    test.connect_clicked(glib::clone!(
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Conectando con TMDB…"));
            background(
                vec!["metadata-test".into()],
                None,
                glib::clone!(
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => status.set_text(&crate::i18n::text(
                                value["message"].as_str().unwrap_or("Conectado"),
                            )),
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    let credits = gtk::Label::new(Some(&crate::i18n::text(
        "Metadatos: The Movie Database (TMDB).\nThis product uses the TMDB API but is not endorsed or certified by TMDB.",
    )));
    credits.set_wrap(true);
    credits.set_xalign(0.0);
    credits.set_margin_top(8);
    credits.set_margin_bottom(12);
    credits.add_css_class("dim-label");
    group.add(&credits);
    if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(
        concat!(env!("CARGO_MANIFEST_DIR"), "/resources/tmdb-logo.svg"),
        90,
        16,
        true,
    ) {
        let logo = gtk::Picture::for_paintable(&gtk::gdk::Texture::for_pixbuf(&pixbuf));
        logo.set_halign(gtk::Align::Center);
        logo.set_can_shrink(false);
        group.add(&logo);
    }
    group
}

pub fn subtitle_settings_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(crate::i18n::text("Subtítulos automáticos" ))
        .description(crate::i18n::text("OpenSubtitles · Solo español y coincidencia exacta con el archivo. Se conservan los subtítulos existentes. Las descargas dependen de disponibilidad y cupo." ))
        .build();
    group.set_margin_top(12);
    group.set_margin_bottom(28);
    let token = adw::PasswordEntryRow::builder()
        .title(crate::i18n::text("Clave API de OpenSubtitles"))
        .build();
    group.add(&token);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_margin_top(12);
    buttons.set_margin_bottom(12);
    let save = gtk::Button::with_label(&crate::i18n::text("Guardar clave"));
    let test = gtk::Button::with_label(&crate::i18n::text("Probar conexión"));
    save.set_size_request(-1, 42);
    test.set_size_request(-1, 42);
    buttons.append(&save);
    buttons.append(&test);
    group.add(&buttons);
    group.add(&gtk::LinkButton::with_label(
        "https://www.opensubtitles.com/consumers",
        &crate::i18n::text("Gestionar claves de OpenSubtitles"),
    ));
    let status = gtk::Label::new(Some(&crate::i18n::text("Comprobando configuración…")));
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_margin_top(10);
    status.set_margin_bottom(16);
    group.add(&status);
    background(
        vec!["subtitles-config".into()],
        None,
        glib::clone!(
            #[weak]
            status,
            move |result| {
                status.set_text(&crate::i18n::text(match result {
                    Ok(ref value) if value["configured"] == true => {
                        "Ya hay una clave guardada. Dejá el campo vacío para conservarla."
                    }
                    Ok(_) => "Todavía no hay una clave guardada.",
                    Err(ref e) => e,
                }));
            }
        ),
    );
    save.connect_clicked(glib::clone!(
        #[weak]
        token,
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Guardando clave…"));
            let input = serde_json::json!({"key": token.text().as_str()}).to_string();
            background(
                vec!["subtitles-save".into()],
                Some(input),
                glib::clone!(
                    #[weak]
                    token,
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => {
                                token.set_text(&crate::i18n::text(""));
                                status.set_text(&crate::i18n::text(
                                    value["message"].as_str().unwrap_or("Guardado"),
                                ));
                            }
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    test.connect_clicked(glib::clone!(
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Conectando con OpenSubtitles…"));
            background(
                vec!["subtitles-test".into()],
                None,
                glib::clone!(
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => status.set_text(&crate::i18n::text(
                                value["message"].as_str().unwrap_or("Conectado"),
                            )),
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    subtitle_account_controls(&group);
    group
}

fn subtitle_account_text(value: &Value) -> String {
    let mut text = if value["authenticated"] == true {
        format!(
            "{}: {}",
            crate::i18n::text("Cuenta conectada"),
            value["username"].as_str().unwrap_or("")
        )
    } else {
        crate::i18n::text(
            "Acceso solo con clave API. Iniciá sesión para usar el cupo de tu cuenta.",
        )
    };
    if let Some(remaining) = value["remaining_downloads"].as_u64() {
        text.push_str(&format!(
            "\n{}: {}",
            crate::i18n::text("Descargas restantes"),
            remaining
        ));
    }
    if let Some(allowed) = value["allowed_downloads"].as_u64() {
        text.push_str(&format!(
            " · {}: {}",
            crate::i18n::text("Cupo diario"),
            allowed
        ));
    }
    if let Some(error) = value["quota_error"].as_str() {
        text.push_str(&format!("\n{}", crate::i18n::text(error)));
    }
    text
}

fn subtitle_account_controls(group: &adw::PreferencesGroup) {
    let explanation = wrap(
        "Cuenta opcional de OpenSubtitles.com. La clave API se conserva. La contraseña no se guarda; al vencer la sesión deberás volver a iniciar sesión.",
    );
    explanation.set_margin_top(24);
    explanation.set_margin_bottom(16);
    group.add(&explanation);
    let username = adw::EntryRow::builder()
        .title(crate::i18n::text("Usuario de OpenSubtitles.com"))
        .build();
    let password = adw::PasswordEntryRow::builder()
        .title(crate::i18n::text("Contraseña"))
        .build();
    group.add(&username);
    group.add(&password);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    actions.set_margin_top(16);
    actions.set_margin_bottom(16);
    let status = wrap("Comprobando configuración…");
    for (label, command) in [
        ("Iniciar sesión", "subtitles-login"),
        ("Cerrar sesión", "subtitles-logout"),
        ("Consultar cupo", "subtitles-quota"),
    ] {
        let button = gtk::Button::with_label(&crate::i18n::text(label));
        button.set_size_request(-1, 42);
        actions.append(&button);
        button.connect_clicked(glib::clone!(#[weak] username, #[weak] password, #[weak] actions, #[weak] status, move |_| {
            let input = if command == "subtitles-login" {
                Some(serde_json::json!({"username":username.text().as_str(),"password":password.text().as_str()}).to_string())
            } else { None };
            password.set_text("");
            actions.set_sensitive(false);
            status.set_text(&crate::i18n::text("Conectando con OpenSubtitles…"));
            background(vec![command.into()], input, glib::clone!(#[weak] actions, #[weak] status, move |result| {
                actions.set_sensitive(true);
                match result {
                    Ok(value) => status.set_text(&subtitle_account_text(&value)),
                    Err(error) => status.set_text(&crate::i18n::text(&error)),
                }
            }));
        }));
    }
    group.add(&actions);
    group.add(&status);
    background(
        vec!["subtitles-config".into()],
        None,
        glib::clone!(
            #[weak]
            username,
            #[weak]
            status,
            move |result| {
                if let Ok(value) = result {
                    username.set_text(value["username"].as_str().unwrap_or(""));
                    status.set_text(&subtitle_account_text(&value));
                }
            }
        ),
    );
}

fn wrap(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&crate::i18n::text(text)));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

fn apply(
    dialog: &adw::Dialog,
    content: &gtk::Box,
    status: &gtk::Label,
    args: Vec<String>,
    item: &Item,
    saved: Rc<dyn Fn(Item)>,
) {
    content.set_sensitive(false);
    dialog.set_can_close(false);
    status.set_text(&crate::i18n::text(
        "Guardando metadatos y descargando imágenes…",
    ));
    let id = item.id.clone();
    background(
        args,
        None,
        glib::clone!(
            #[weak]
            dialog,
            #[weak]
            content,
            #[weak]
            status,
            move |result| {
                content.set_sensitive(true);
                dialog.set_can_close(true);
                match result {
                    Ok(value) => {
                        if let Ok(items) =
                            serde_json::from_value::<Vec<Item>>(value["items"].clone())
                            && let Some(item) = items.into_iter().find(|i| i.id == id)
                        {
                            dialog.close();
                            saved(item);
                        } else {
                            status.set_text(&crate::i18n::text(
                                "Guardado. Actualizá la biblioteca para ver los cambios.",
                            ));
                        }
                    }
                    Err(error) => status.set_text(&crate::i18n::text(&error)),
                }
            }
        ),
    );
}

pub fn identify(parent: &impl IsA<gtk::Widget>, item: &Item, saved: Rc<dyn Fn(Item)>) {
    let dialog = adw::Dialog::builder()
        .title(crate::i18n::text("Buscar o corregir identificación"))
        .content_width(760)
        .content_height(680)
        .build();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&adw::HeaderBar::new());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    for side in [0, 1, 2, 3] {
        match side {
            0 => body.set_margin_top(18),
            1 => body.set_margin_bottom(18),
            2 => body.set_margin_start(24),
            _ => body.set_margin_end(24),
        }
    }
    body.append(&wrap(&format!("{} · {}\nElegí el resultado correcto. Se actualizarán título, sinopsis, año, valoración y carátulas.", if item.kind == "Series" {"Serie"} else {"Película"}, item.name)));
    let searchbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let query = gtk::Entry::builder()
        .text(&item.name)
        .placeholder_text(crate::i18n::text("Título u otro nombre"))
        .hexpand(true)
        .build();
    let year = gtk::Entry::builder()
        .placeholder_text(crate::i18n::text("Año opcional"))
        .width_chars(10)
        .max_width_chars(12)
        .build();
    if let Some(value) = item.production_year {
        year.set_text(&crate::i18n::text(&value.to_string()));
    }
    let search = gtk::Button::with_label(&crate::i18n::text("Buscar"));
    search.add_css_class("suggested-action");
    searchbox.append(&query);
    searchbox.append(&year);
    searchbox.append(&search);
    body.append(&searchbox);
    let status = wrap(
        "Podés cambiar el título o quitar el año para ampliar la búsqueda. No se guarda nada hasta elegir un resultado.",
    );
    body.append(&status);
    let results = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.append(&results);
    let reset = gtk::Button::with_label(&crate::i18n::text("Volver a los metadatos locales"));
    reset.set_tooltip_text(Some(&crate::i18n::text(
        "Quita la identificación de Internet y recupera los datos del último escaneo",
    )));
    body.append(&reset);
    body.append(&gtk::LinkButton::with_label(
        "https://www.themoviedb.org",
        &crate::i18n::text("Datos e imágenes de TMDB"),
    ));
    let scroll = gtk::ScrolledWindow::builder()
        .child(&body)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    outer.append(&scroll);
    dialog.set_child(Some(&outer));
    search.connect_clicked(glib::clone!(#[weak] query, #[weak] year, #[weak] results, #[weak] status, #[weak] searchbox, #[weak] reset, #[weak] body, #[weak] dialog, #[strong] item, #[strong] saved, move |_| {
        searchbox.set_sensitive(false); reset.set_sensitive(false);
        while let Some(child) = results.first_child() { results.remove(&child); }
        status.set_text(&crate::i18n::text("Buscando en TMDB…" ));
        background(vec!["metadata-search".into(), item.id.clone(), query.text().into(), year.text().into()], None,
            glib::clone!(#[weak] results, #[weak] status, #[weak] searchbox, #[weak] reset, #[weak] body, #[weak] dialog, #[strong] item, #[strong] saved, move |response| {
                searchbox.set_sensitive(true); reset.set_sensitive(true);
                match response {
                    Err(error) => status.set_text(&crate::i18n::text(&error )),
                    Ok(value) => {
                        let entries = value["results"].as_array().cloned().unwrap_or_default();
                        status.set_text(&crate::i18n::text(if entries.is_empty() { "Sin coincidencias. Probá otro título o quitá el año." } else { "Revisá título, año y sinopsis antes de elegir. Podés abrir la ficha de TMDB para comparar." } ));
                        for entry in entries {
                            let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
                            let poster = gtk::Picture::builder().width_request(90).height_request(135).content_fit(gtk::ContentFit::Contain).valign(gtk::Align::Start).build();
                            row.append(&poster);
                            let info = gtk::Box::new(gtk::Orientation::Vertical, 6);
                            info.set_hexpand(true);
                            let name = entry["name"].as_str().unwrap_or("");
                            let date = entry["year"].as_str().unwrap_or("");
                            let heading = wrap(&format!("{name} ({date})"));
                            heading.add_css_class("heading"); info.append(&heading);
                            info.append(&wrap(entry["original"].as_str().unwrap_or("")));
                            let synopsis = wrap(entry["overview"].as_str().filter(|s| !s.is_empty()).unwrap_or("Sin sinopsis disponible."));
                            synopsis.set_lines(4); synopsis.set_ellipsize(gtk::pango::EllipsizeMode::End);
                            info.append(&synopsis);
                            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                            let choose = gtk::Button::with_label(&crate::i18n::text("Usar esta identificación" ));
                            actions.append(&choose);
                            actions.append(&gtk::LinkButton::with_label(entry["url"].as_str().unwrap_or("https://www.themoviedb.org"), &crate::i18n::text("Ver en TMDB")));
                            info.append(&actions); row.append(&info); results.append(&row);
                            let remote = entry["poster"].as_str().unwrap_or("").to_string();
                            if !remote.is_empty() {
                                background(vec!["metadata-preview".into(), item.id.clone(), remote], None,
                                    glib::clone!(#[weak] poster, move |result| {
                                        if let Ok(value) = result { poster.set_filename(value["path"].as_str()); }
                                        else { poster.set_tooltip_text(Some(&crate::i18n::text("Vista previa no disponible" ))); }
                                    }));
                            }
                            let identifier = entry["id"].to_string();
                            choose.connect_clicked(glib::clone!(#[weak] dialog, #[weak] body, #[weak] status, #[strong] item, #[strong] saved, move |_| {
                                apply(&dialog, &body, &status, vec!["metadata-apply".into(), item.id.clone(), identifier.clone()], &item, saved.clone());
                            }));
                        }
                    }
                }
            }));
    }));
    query.connect_activate(glib::clone!(
        #[weak]
        search,
        move |_| {
            if search.is_sensitive() {
                search.emit_clicked();
            }
        }
    ));
    reset.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        #[weak]
        body,
        #[weak]
        status,
        #[strong]
        item,
        #[strong]
        saved,
        move |_| {
            apply(
                &dialog,
                &body,
                &status,
                vec!["metadata-reset".into(), item.id.clone()],
                &item,
                saved.clone(),
            );
        }
    ));
    dialog.present(Some(parent));
    if std::env::var_os("PROJEKTOR_METADATA_UI_TEST").is_some() {
        search.emit_clicked();
        let ticks = Rc::new(std::cell::Cell::new(0));
        glib::timeout_add_local(
            Duration::from_millis(250),
            glib::clone!(
                #[weak]
                searchbox,
                #[weak]
                status,
                #[strong]
                ticks,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 80, "La búsqueda no respondió");
                    if !searchbox.is_sensitive() {
                        return glib::ControlFlow::Continue;
                    }
                    assert!(
                        status.text().contains("Configurá la clave"),
                        "{}",
                        status.text()
                    );
                    eprintln!(
                        "METADATA_UI_TEST PASS: búsqueda GTK, falta de clave informada y controles recuperados"
                    );
                    glib::ControlFlow::Break
                }
            ),
        );
    }
}

pub fn ratings_settings_group() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(crate::i18n::text("Calificaciones adicionales · OMDb (opcional)" ))
        .description(crate::i18n::text("IMDb y Rotten Tomatoes cuando estén disponibles. Clave independiente y opcional. Los datos se guardan durante 30 días. OMDb: contenido CC BY-NC 4.0." ))
        .build();
    group.set_margin_top(12);
    group.set_margin_bottom(28);
    let token = adw::PasswordEntryRow::builder()
        .title(crate::i18n::text("Clave API de OMDb"))
        .build();
    group.add(&token);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_margin_top(12);
    buttons.set_margin_bottom(12);
    let save = gtk::Button::with_label(&crate::i18n::text("Guardar clave"));
    let test = gtk::Button::with_label(&crate::i18n::text("Probar conexión"));
    save.set_size_request(-1, 42);
    test.set_size_request(-1, 42);
    buttons.append(&save);
    buttons.append(&test);
    group.add(&buttons);
    group.add(&gtk::LinkButton::with_label(
        "https://www.omdbapi.com/apikey.aspx",
        &crate::i18n::text("Obtener una clave gratuita de OMDb"),
    ));
    let status = gtk::Label::new(Some(&crate::i18n::text("Comprobando configuración…")));
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_margin_top(10);
    status.set_margin_bottom(16);
    group.add(&status);
    background(
        vec!["metadata-ratings-config".into()],
        None,
        glib::clone!(
            #[weak]
            status,
            move |result| {
                status.set_text(&crate::i18n::text(match result {
                    Ok(ref value) if value["configured"] == true => {
                        "Ya hay una clave guardada. Dejá el campo vacío para conservarla."
                    }
                    Ok(_) => "Todavía no hay una clave guardada.",
                    Err(ref e) => e,
                }));
            }
        ),
    );
    save.connect_clicked(glib::clone!(
        #[weak]
        token,
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Guardando clave…"));
            let input = serde_json::json!({"token": token.text().as_str()}).to_string();
            background(
                vec!["metadata-ratings-save".into()],
                Some(input),
                glib::clone!(
                    #[weak]
                    token,
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => {
                                token.set_text(&crate::i18n::text(""));
                                status.set_text(&crate::i18n::text(
                                    value["message"].as_str().unwrap_or("Guardado"),
                                ));
                            }
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    test.connect_clicked(glib::clone!(
        #[weak]
        status,
        #[weak]
        buttons,
        move |_| {
            buttons.set_sensitive(false);
            status.set_text(&crate::i18n::text("Conectando con OMDb…"));
            background(
                vec!["metadata-ratings-test".into()],
                None,
                glib::clone!(
                    #[weak]
                    status,
                    #[weak]
                    buttons,
                    move |result| {
                        buttons.set_sensitive(true);
                        match result {
                            Ok(value) => status.set_text(&crate::i18n::text(
                                value["message"].as_str().unwrap_or("Conectado"),
                            )),
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    let refresh = gtk::Button::with_label(&crate::i18n::text("Completar calificaciones"));
    group.add(&refresh);
    refresh.connect_clicked(glib::clone!(
        #[weak]
        refresh,
        #[weak]
        status,
        move |_| {
            refresh.set_sensitive(false);
            status.set_text(&crate::i18n::text("Consultando calificaciones…"));
            background(
                vec!["metadata-ratings-refresh".into()],
                None,
                glib::clone!(
                    #[weak]
                    refresh,
                    #[weak]
                    status,
                    move |result| {
                        refresh.set_sensitive(true);
                        match result {
                            Ok(value) => {
                                crate::catalog::changed();
                                status.set_text(&crate::i18n::text(
                                    value["message"].as_str().unwrap_or("Guardado"),
                                ));
                            }
                            Err(error) => status.set_text(&crate::i18n::text(&error)),
                        }
                    }
                ),
            );
        }
    ));
    group
}
