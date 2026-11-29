use adw::prelude::*;
use gtk::{gio, glib};
use serde::Deserialize;
use std::{
    io::Write,
    process::{Command, Stdio},
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};
static REVISION: AtomicU64 = AtomicU64::new(0);
static VIEW_REVISION: AtomicU64 = AtomicU64::new(0);
fn background_enabled() -> bool {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".config"));
    !config.join("projektor/background-disabled").exists()
}
fn configure_background(mode: &str) -> Result<(), String> {
    let mut child = Command::new("/usr/bin/python3")
        .arg("-c")
        .arg(include_str!("../resources/background.py"))
        .env(
            "PROJEKTOR_EXECUTABLE",
            std::env::current_exe().map_err(|e| e.to_string())?,
        )
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            format!(
                "{}\n{}\n{}",
                include_str!("../resources/metadata.py"),
                include_str!("../resources/automation.py"),
                include_str!("../resources/local_catalog.py")
            )
            .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().into())
    }
}
pub fn start_automatic() {
    if std::env::var_os("PROJEKTOR_AUTOMATION_DISABLED").is_some()
        || std::env::var_os("PROJEKTOR_SELF_TEST").is_some()
    {
        return;
    }
    std::thread::spawn(|| {
        if let Err(error) = configure_background("startup") {
            eprintln!("Detección automática: {error}");
        }
        let directory = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| glib::home_dir().join(".local/share"))
            .join("projektor");
        let mut previous = None;
        loop {
            let signature = ["library.sqlite", "library.sqlite-wal"].map(|name| {
                std::fs::metadata(directory.join(name))
                    .ok()
                    .map(|m| (m.modified().ok(), m.len()))
            });
            if previous.as_ref() != Some(&signature) {
                REVISION.fetch_add(1, Ordering::Relaxed);
                previous = Some(signature);
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}
pub fn run(args: &[String]) -> Result<serde_json::Value, String> {
    run_input(args, None)
}
pub fn view_revision() -> u64 {
    VIEW_REVISION.load(Ordering::Relaxed)
}
pub fn changed() {
    VIEW_REVISION.fetch_add(1, Ordering::Relaxed);
    REVISION.fetch_add(1, Ordering::Relaxed);
}
pub fn run_input(args: &[String], input: Option<String>) -> Result<serde_json::Value, String> {
    let mut child = Command::new("/usr/bin/python3")
        .arg("-c")
        .arg(format!(
            "{}\n{}\n{}",
            include_str!("../resources/metadata.py"),
            include_str!("../resources/automation.py"),
            include_str!("../resources/local_catalog.py")
        ))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(input) = input {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .map_err(|e| e.to_string())?;
    } else {
        drop(child.stdin.take());
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}
pub fn query(parent: Option<&str>) -> Result<crate::library::Catalog, String> {
    let mut args = vec!["query".into()];
    if let Some(parent) = parent {
        args.push(parent.into());
    }
    serde_json::from_value(run(&args)?).map_err(|e| e.to_string())
}
#[derive(Deserialize)]
struct Folder {
    id: i64,
    path: String,
    kind: String,
    #[serde(default)]
    category: String,
    status: String,
    count: u64,
}
pub fn page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(crate::i18n::text("Bibliotecas"))
        .icon_name("folder-videos-symbolic")
        .build();
    let actions = adw::PreferencesGroup::builder().title(crate::i18n::text("Carpetas locales y NAS" )).description(crate::i18n::text("El escaneo en segundo plano busca nuevos videos cada 30 segundos y espera a que la copia deje de cambiar. Continúa al cerrar la ventana mientras tu sesión esté abierta. Las carpetas desconectadas se conservan. Los subtítulos nuevos no reemplazan los existentes." )).build();
    page.add(&crate::metadata::settings_group());
    page.add(&crate::metadata::ratings_settings_group());
    page.add(&crate::metadata::subtitle_settings_group());
    page.add(&actions);
    let kind = adw::ComboRow::builder()
        .title(crate::i18n::text("Tipo de la nueva carpeta"))
        .model(&crate::i18n::strings(&[
            "Películas",
            "Series",
            "Música",
            "Videos musicales",
        ]))
        .build();
    actions.add(&kind);
    let add = gtk::Button::with_label(&crate::i18n::text("Añadir carpeta…"));
    let scan = gtk::Button::with_label(&crate::i18n::text("Escanear bibliotecas"));
    scan.add_css_class("suggested-action");
    for button in [&add, &scan] {
        button.set_margin_top(12);
        button.set_size_request(-1, 42);
    }
    actions.add(&add);
    actions.add(&scan);
    let status = gtk::Label::new(Some(&crate::i18n::text("Cargando carpetas…")));
    status.set_wrap(true);
    status.set_margin_top(12);
    status.set_margin_bottom(20);
    actions.add(&status);
    let background = adw::SwitchRow::builder()
        .title(crate::i18n::text("Escanear en segundo plano"))
        .subtitle(crate::i18n::text(
            "Iniciar al entrar en tu sesión, aunque la ventana esté cerrada.",
        ))
        .active(background_enabled())
        .build();
    actions.add(&background);
    let updating_background = Rc::new(std::cell::Cell::new(false));
    background.connect_active_notify(glib::clone!(
        #[weak] status,
        #[strong] updating_background,
        move |row| {
            if updating_background.get() { return; }
            let enabled = row.is_active();
            row.set_sensitive(false);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(configure_background(if enabled { "enable" } else { "disable" }));
            });
            let row = row.clone();
            glib::timeout_add_local(Duration::from_millis(100), glib::clone!(
                #[weak] status, #[strong] updating_background,
                #[upgrade_or] glib::ControlFlow::Break,
                move || {
                    let Ok(result) = rx.try_recv() else { return glib::ControlFlow::Continue; };
                    row.set_sensitive(true);
                    if result.is_err() {
                        updating_background.set(true);
                        row.set_active(!enabled);
                        updating_background.set(false);
                    }
                    status.set_text(&crate::i18n::text(match result {
                        Ok(()) if enabled => "Escaneo en segundo plano activado.",
                        Ok(()) => "Escaneo en segundo plano desactivado.",
                        Err(_) => "No se pudo cambiar el servicio de escaneo. Revisá el servicio de usuario de systemd.",
                    }));
                    glib::ControlFlow::Break
                }
            ));
        }
    ));

    let folders = adw::PreferencesGroup::builder()
        .title(crate::i18n::text("Carpetas incluidas"))
        .build();
    let rows = gtk::ListBox::new();
    rows.set_selection_mode(gtk::SelectionMode::None);
    rows.add_css_class("boxed-list");
    folders.add(&rows);
    page.add(&folders);
    struct Operation {
        run: Box<dyn Fn(Vec<String>)>,
    }
    let operation: Rc<Operation> = Rc::new_cyclic(|weak: &std::rc::Weak<Operation>| {
        let weak = weak.clone();
        Operation {
            run: Box::new(glib::clone!(
                #[weak]
                add,
                #[weak]
                scan,
                #[weak]
                status,
                #[weak]
                rows,
                move |args: Vec<String>| {
                    add.set_sensitive(false);
                    scan.set_sensitive(false);
                    rows.set_sensitive(false);
                    status.set_text(&crate::i18n::text(
                        if args.first().is_some_and(|s| s == "scan") {
                            "Escaneando… Podés seguir usando el reproductor."
                        } else {
                            "Leyendo la biblioteca local…"
                        },
                    ));
                    let changed = args.first().is_some_and(|s| s != "folders");
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        let result = run(&args);
                        if changed && result.is_ok() {
                            REVISION.fetch_add(1, Ordering::Relaxed);
                        }
                        let _ = tx.send(result);
                    });
                    let weak = weak.clone();
                    glib::timeout_add_local(
                        Duration::from_millis(100),
                        glib::clone!(
                            #[weak]
                            add,
                            #[weak]
                            scan,
                            #[weak]
                            status,
                            #[weak]
                            rows,
                            #[upgrade_or]
                            glib::ControlFlow::Break,
                            move || {
                                let Ok(result) = rx.try_recv() else {
                                    return glib::ControlFlow::Continue;
                                };
                                add.set_sensitive(true);
                                scan.set_sensitive(true);
                                rows.set_sensitive(true);
                                match result {
                                    Ok(value) => {
                                        status.set_text(&crate::i18n::text(value["message"].as_str().unwrap_or("Biblioteca SQLite local. Añadí carpetas y ejecutá el escaneo.") ));
                                        while let Some(child) = rows.first_child() {
                                            rows.remove(&child);
                                        }
                                        if let Ok(entries) = serde_json::from_value::<Vec<Folder>>(
                                            value["folders"].clone(),
                                        ) {
                                            for folder in entries {
                                                let row = adw::ActionRow::builder()
                                                    .title(crate::i18n::text(&folder.path))
                                                    .subtitle(crate::i18n::text(&format!(
                                                        "{} · {} archivos · {}",
                                                        if folder.category == "music" {
                                                            "Música"
                                                        } else if folder.category == "musicvideos" {
                                                            "Videos musicales"
                                                        } else if folder.kind == "movies" {
                                                            "Películas"
                                                        } else {
                                                            "Series"
                                                        },
                                                        folder.count,
                                                        folder.status
                                                    )))
                                                    .build();
                                                row.set_title_lines(2);
                                                let remove = gtk::Button::with_label(
                                                    &crate::i18n::text("Quitar"),
                                                );
                                                remove.set_valign(gtk::Align::Center);
                                                remove.set_tooltip_text(Some(&crate::i18n::text(
                                                    "Retirar del catálogo sin borrar archivos",
                                                )));
                                                let weak = weak.clone();
                                                remove.connect_clicked(move |_| {
                                                    if let Some(run) = weak.upgrade() {
                                                        (run.run)(vec![
                                                            "remove".into(),
                                                            folder.id.to_string(),
                                                        ]);
                                                    }
                                                });
                                                row.add_suffix(&remove);
                                                rows.append(&row);
                                            }
                                        }
                                    }
                                    Err(error) => status.set_text(&crate::i18n::text(&format!(
                                        "No se pudo completar la operación: {error}"
                                    ))),
                                }
                                glib::ControlFlow::Break
                            }
                        ),
                    );
                }
            )),
        }
    });
    scan.connect_clicked(glib::clone!(
        #[strong]
        operation,
        move |_| (operation.run)(vec!["scan".into()])
    ));
    add.connect_clicked(glib::clone!(
        #[strong]
        operation,
        #[weak]
        page,
        #[weak]
        kind,
        move |_| {
            let parent = page.root().and_downcast::<gtk::Window>();
            let category = match kind.selected() {
                1 => "series",
                2 => "music",
                3 => "musicvideos",
                _ => "movies",
            }
            .to_string();
            gtk::FileDialog::builder()
                .title(crate::i18n::text("Añadir carpeta multimedia"))
                .modal(true)
                .build()
                .select_folder(
                    parent.as_ref(),
                    None::<&gio::Cancellable>,
                    glib::clone!(
                        #[strong]
                        operation,
                        move |result| {
                            if let Ok(folder) = result
                                && let Some(path) = folder.path()
                            {
                                (operation.run)(vec![
                                    "add".into(),
                                    path.to_string_lossy().into_owned(),
                                    category,
                                ]);
                            }
                        }
                    ),
                );
        }
    ));
    (operation.run)(vec!["folders".into()]);
    if let Ok(folder) = std::env::var("PROJEKTOR_FOLDER_UI_TEST") {
        let phase = Rc::new(std::cell::Cell::new(0));
        let ticks = Rc::new(std::cell::Cell::new(0));
        glib::timeout_add_local(
            Duration::from_millis(500),
            glib::clone!(
                #[strong]
                operation,
                #[strong]
                phase,
                #[strong]
                ticks,
                #[weak]
                page,
                #[weak]
                status,
                #[weak]
                add,
                #[weak]
                scan,
                #[weak]
                rows,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    ticks.set(ticks.get() + 1);
                    assert!(
                        ticks.get() < 80,
                        "La prueba de carpetas no terminó: {}",
                        status.text()
                    );
                    if !add.is_sensitive() {
                        return glib::ControlFlow::Continue;
                    }
                    match phase.get() {
                        0 => {
                            (operation.run)(vec!["add".into(), folder.clone(), "movies".into()]);
                            phase.set(1);
                        }
                        1 => {
                            assert!(status.text().starts_with("Carpeta añadida"));
                            assert!(rows.first_child().is_some());
                            scan.emit_clicked();
                            phase.set(2);
                        }
                        2 => {
                            assert!(status.text().contains("videos escaneados"));
                            assert!(!query(None).unwrap().items.is_empty());
                            let mut pending = vec![rows.clone().upcast::<gtk::Widget>()];
                            let mut clicked = false;
                            while let Some(widget) = pending.pop() {
                                if let Some(button) = widget.downcast_ref::<gtk::Button>()
                                    && button.label().as_deref() == Some("Quitar")
                                {
                                    button.emit_clicked();
                                    clicked = true;
                                    break;
                                }
                                let mut child = widget.first_child();
                                while let Some(w) = child {
                                    child = w.next_sibling();
                                    pending.push(w);
                                }
                            }
                            assert!(clicked);
                            phase.set(3);
                        }
                        _ => {
                            assert!(status.text().contains("retirada"));
                            assert!(query(None).unwrap().items.is_empty());
                            assert!(std::path::Path::new(&folder).is_dir());
                            eprintln!(
                                "FOLDER_UI_TEST PASS: añadir, escanear y quitar desde la interfaz sin borrar carpeta"
                            );
                            page.root()
                                .and_downcast::<gtk::Window>()
                                .unwrap()
                                .application()
                                .unwrap()
                                .quit();
                            return glib::ControlFlow::Break;
                        }
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    page
}
