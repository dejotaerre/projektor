use crate::{library::Item, progress::Progress};
use adw::prelude::*;
use gtk::glib;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, BufReader, Write},
    process::{ChildStdin, Command, Stdio},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

fn send(pipe: &Rc<RefCell<Option<ChildStdin>>>, command: Value) {
    if let Some(stdin) = pipe.borrow_mut().as_mut() {
        let _ = writeln!(stdin, "{command}");
        let _ = stdin.flush();
    }
}
fn time_label(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}
fn session() -> Value {
    let path = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("projektor/cast-session.json");
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
pub fn show_active(
    parent: &impl IsA<gtk::Widget>,
    progress: Rc<RefCell<Progress>>,
    changed: Rc<dyn Fn()>,
) {
    let value = session();
    if value["active"] == true
        && let Ok(item) = serde_json::from_value::<Item>(value["item"].clone())
    {
        show(parent, &item, progress, changed);
        return;
    }
    let dialog = adw::AlertDialog::builder()
        .heading(crate::i18n::text("Sin transmisión activa"))
        .body(crate::i18n::text(
            "Elegí una película o episodio y pulsá su icono de transmisión.",
        ))
        .build();
    dialog.add_response("close", &crate::i18n::text("Cerrar"));
    dialog.present(Some(parent));
}
fn service_client() -> Result<std::path::PathBuf, String> {
    let home = glib::home_dir();
    let directory = home.join(".local/lib/projektor");
    let units = home.join(".config/systemd/user");
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&units).map_err(|e| e.to_string())?;
    let catalog = format!(
        "{}\n{}\n{}",
        include_str!("../resources/metadata.py"),
        include_str!("../resources/automation.py"),
        include_str!("../resources/local_catalog.py")
    );
    for (name, data) in [
        ("cast.py", include_str!("../resources/cast.py")),
        (
            "cast_service.py",
            include_str!("../resources/cast_service.py"),
        ),
        ("catalog.py", catalog.as_str()),
    ] {
        let path = directory.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(data) {
            std::fs::write(path, data).map_err(|e| e.to_string())?;
        }
    }
    let unit = "[Unit]\nDescription=Projektor Chromecast service\n[Service]\nExecStart=/usr/bin/python3 -u %h/.local/lib/projektor/cast_service.py\nRestart=on-failure\nRestartSec=2\nTimeoutStopSec=20\nKillMode=control-group\n";
    let path = units.join("projektor-cast.service");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(unit) {
        std::fs::write(path, unit).map_err(|e| e.to_string())?;
        let result = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status()
            .map_err(|e| e.to_string())?;
        if !result.success() {
            return Err("No se pudo registrar el servicio".into());
        }
    }
    Ok(directory.join("cast_service.py"))
}
pub fn button() -> gtk::Button {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="#f3f1ed" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M3 8V4h18v15h-7M3 12a7 7 0 0 1 7 7M3 16a3 3 0 0 1 3 3"/><circle fill="#f3f1ed" cx="3" cy="20" r="1"/></svg>"##;
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(svg)).unwrap();
    let image = gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
    let button = gtk::Button::new();
    button.set_child(Some(&image));
    button.set_tooltip_text(Some(&crate::i18n::text("Transmitir a un dispositivo")));
    button
}

pub fn show(
    parent: &impl IsA<gtk::Widget>,
    item: &Item,
    progress: Rc<RefCell<Progress>>,
    changed: Rc<dyn Fn()>,
) {
    show_dialog(parent, item, progress, changed, None);
}

pub fn show_player(
    parent: &impl IsA<gtk::Widget>,
    item: &Item,
    progress: Rc<RefCell<Progress>>,
    player: Rc<crate::mpv::Player>,
) {
    show_dialog(parent, item, progress, Rc::new(|| {}), Some(player));
}

fn selected_index(tracks: &[Value], kind: &str, selection: &(i64, String)) -> Option<i64> {
    tracks
        .iter()
        .find(|track| {
            track["kind"] == kind
                && if selection.1.is_empty() {
                    selection.0 >= 0
                        && track.get("external").is_none()
                        && track["index"].as_i64() == Some(selection.0)
                } else {
                    track["external"].as_str() == Some(selection.1.as_str())
                }
        })
        .and_then(|track| track["index"].as_i64())
}

fn show_dialog(
    parent: &impl IsA<gtk::Widget>,
    item: &Item,
    progress: Rc<RefCell<Progress>>,
    changed: Rc<dyn Fn()>,
    player: Option<Rc<crate::mpv::Player>>,
) {
    let active = session();
    let active_item = serde_json::from_value::<Item>(active["item"].clone()).ok();
    let item = if active["active"] == true {
        active_item.as_ref().unwrap_or(item)
    } else {
        item
    };
    let Some(path) = item.local_path() else {
        return;
    };
    let reattach = active["active"] == true;
    let player = player.filter(|_| !reattach);
    let selected_audio = player.as_ref().map(|p| p.cast_track("audio"));
    let selected_subtitle = player.as_ref().map(|p| p.cast_track("sub"));

    let dialog = adw::Dialog::builder()
        .title(crate::i18n::text("Transmitir a un dispositivo"))
        .content_width(420)
        .content_height(320)
        .build();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.append(&adw::HeaderBar::new());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.set_margin_top(18);
    body.set_margin_bottom(24);
    let title = gtk::Label::new(Some(&crate::i18n::text(&item.name)));
    title.add_css_class("dim-label");
    title.set_wrap(true);
    body.append(&title);
    let device = crate::i18n::dropdown(&["Buscando dispositivos…"]);
    body.append(&device);
    let device_hosts = Rc::new(RefCell::new(Vec::<String>::new()));
    let setup = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let host = gtk::Entry::builder()
        .text("")
        .placeholder_text("IP del Chromecast")
        .build();
    host.set_visible(false);
    setup.append(&host);
    device.connect_selected_notify(glib::clone!(
        #[weak]
        host,
        #[strong]
        device_hosts,
        move |device| {
            if let Some(address) = device_hosts.borrow().get(device.selected() as usize) {
                host.set_text(&crate::i18n::text(address));
            }
        }
    ));
    let audio = crate::i18n::dropdown(&["Leyendo pistas de audio…"]);
    let subtitles = crate::i18n::dropdown(&["Sin subtítulos"]);
    setup.append(&gtk::Label::new(Some(&crate::i18n::text("Audio"))));
    setup.append(&audio);
    setup.append(&gtk::Label::new(Some(&crate::i18n::text(
        "Subtítulos de texto",
    ))));
    setup.append(&subtitles);
    let resume =
        gtk::CheckButton::with_label(&crate::i18n::text("Continuar desde el punto guardado"));
    let point = player
        .as_ref()
        .map(|p| p.state().position)
        .unwrap_or_else(|| progress.borrow().resume_at(&path, 0.0).unwrap_or(0.0));
    resume.set_sensitive(point > 0.0);
    resume.set_active(point > 0.0);
    if point > 0.0 {
        resume.set_label(Some(&crate::i18n::text(&format!(
            "Continuar desde {}",
            time_label(point)
        ))));
    }
    setup.append(&resume);
    let autoplay = gtk::CheckButton::with_label(&crate::i18n::text(
        "Reproducir el siguiente título automáticamente",
    ));
    autoplay.set_active(true);
    setup.append(&autoplay);
    let options = gtk::Expander::new(Some(&crate::i18n::text("Opciones de reproducción")));
    options.set_child(Some(&setup));
    options.connect_expanded_notify(glib::clone!(
        #[weak]
        dialog,
        move |options| dialog.set_content_height(if options.is_expanded() { 560 } else { 320 })
    ));
    body.append(&options);
    let start = gtk::Button::with_label(&crate::i18n::text("Transmitir"));
    start.add_css_class("suggested-action");
    start.set_sensitive(false);
    body.append(&start);
    let status = gtk::Label::new(Some(&crate::i18n::text("Leyendo el archivo…")));
    status.set_wrap(true);
    body.append(&status);
    let clock = gtk::Label::new(Some(&crate::i18n::text("00:00:00")));
    clock.set_visible(false);
    body.append(&clock);
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    controls.set_halign(gtk::Align::Center);
    let back = gtk::Button::with_label(&crate::i18n::text("−30 s"));
    let pause = gtk::Button::with_label(&crate::i18n::text("Pausar"));
    let forward = gtk::Button::with_label(&crate::i18n::text("+30 s"));
    let stop = gtk::Button::with_label(&crate::i18n::text("Detener"));
    let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
    next.set_tooltip_text(Some(&crate::i18n::text("Siguiente título")));
    for button in [&back, &pause, &forward, &next, &stop] {
        controls.append(button);
    }
    controls.set_visible(false);
    controls.set_sensitive(false);
    body.append(&controls);
    let countdown_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let countdown_label = gtk::Label::new(None);
    countdown_label.set_wrap(true);
    let countdown_title = gtk::Label::new(None);
    countdown_title.set_wrap(true);
    countdown_title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    countdown_title.set_max_width_chars(28);
    countdown_title.add_css_class("next-title-name");
    let countdown_image = gtk::Picture::builder()
        .can_shrink(true)
        .content_fit(gtk::ContentFit::Contain)
        .build();
    let countdown_frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&countdown_image)
        .build();
    countdown_frame.set_size_request(320, 180);
    countdown_frame.add_css_class("next-title-art");
    countdown_frame.set_visible(false);
    countdown_box.append(&countdown_frame);
    countdown_box.append(&countdown_title);
    let cancel_next = gtk::Button::with_label(&crate::i18n::text("Cancelar"));
    countdown_box.append(&countdown_label);
    countdown_box.append(&cancel_next);
    countdown_box.set_visible(false);
    body.append(&countdown_box);

    let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 5.0);
    volume.set_value(50.0);
    volume.set_draw_value(true);
    volume.set_sensitive(false);
    volume.set_visible(false);
    volume.set_tooltip_text(Some(&crate::i18n::text("Volumen del TV")));
    body.append(&volume);
    let note = gtk::Label::new(Some(&crate::i18n::text(
        "Podés cerrar la ventana: la transmisión continúa en segundo plano.",
    )));
    note.set_wrap(true);
    note.add_css_class("dim-label");
    body.append(&note);
    outer.append(
        &gtk::ScrolledWindow::builder()
            .child(&body)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build(),
    );
    dialog.set_child(Some(&outer));

    let audio_ids = Rc::new(RefCell::new(Vec::<i64>::new()));
    let subtitle_ids = Rc::new(RefCell::new(vec![-1i64]));
    let (tx, rx) = mpsc::channel();
    let probe_path = path.clone();
    std::thread::spawn(move || {
        let result = Command::new("/usr/bin/python3")
            .arg("-c")
            .arg(include_str!("../resources/cast.py"))
            .args(["probe", &probe_path])
            .output()
            .map_err(|e| e.to_string())
            .and_then(|o| {
                if !o.status.success() {
                    return Err("No se pudieron leer las pistas del archivo.".into());
                }
                let mut value =
                    serde_json::from_slice::<Value>(&o.stdout).map_err(|e| e.to_string())?;
                let output = Command::new("/usr/bin/python3")
                    .arg("-c")
                    .arg(include_str!("../resources/cast.py"))
                    .arg("discover")
                    .output()
                    .map_err(|e| e.to_string())?;
                let discovered: Value = serde_json::from_slice(&output.stdout)
                    .map_err(|_| "No se pudieron buscar dispositivos.".to_string())?;
                value["devices"] = discovered["devices"].clone();
                Ok(value)
            });
        let _ = tx.send(result);
    });
    glib::timeout_add_local(
        Duration::from_millis(100),
        glib::clone!(
            #[weak]
            audio,
            #[weak]
            subtitles,
            #[weak]
            status,
            #[weak]
            start,
            #[strong]
            audio_ids,
            #[strong]
            subtitle_ids,
            #[weak]
            device,
            #[weak]
            options,
            #[weak]
            host,
            #[strong]
            device_hosts,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let Ok(result) = rx.try_recv() else {
                    return glib::ControlFlow::Continue;
                };
                match result {
                    Err(error) => status.set_text(&crate::i18n::text(&error)),
                    Ok(value) => {
                        let tracks = value["tracks"].as_array().cloned().unwrap_or_default();
                        let mut sounds = Vec::new();
                        if selected_audio.is_some() {
                            sounds.push("Sin audio".to_string());
                            audio_ids.borrow_mut().push(-1);
                        }
                        let mut subs = vec!["Sin subtítulos".to_string()];
                        let mut preferred = 0;
                        let chosen_audio = selected_audio
                            .as_ref()
                            .and_then(|selection| selected_index(&tracks, "audio", selection));
                        let chosen_subtitle = selected_subtitle
                            .as_ref()
                            .and_then(|selection| selected_index(&tracks, "subtitle", selection));
                        for track in tracks {
                            let id = track["index"].as_i64().unwrap_or(-1);
                            let raw_label = track["label"].as_str().unwrap_or("");
                            let label = crate::mpv::track_language(
                                raw_label.split(" · ").next().unwrap_or(""),
                                raw_label,
                            );
                            if track["kind"] == "audio" {
                                if label == "Español" {
                                    preferred = sounds.len() as u32;
                                }
                                sounds.push(label);
                                audio_ids.borrow_mut().push(id);
                            } else {
                                subs.push(label);
                                subtitle_ids.borrow_mut().push(id);
                            }
                        }
                        if sounds.is_empty() {
                            sounds.push("Sin audio".into());
                            audio_ids.borrow_mut().push(-1);
                        }
                        crate::mpv::number_duplicate_languages(&mut sounds);
                        crate::mpv::number_duplicate_languages(&mut subs);
                        audio.set_model(Some(&crate::i18n::strings(
                            &sounds.iter().map(String::as_str).collect::<Vec<_>>(),
                        )));
                        audio.set_selected(if selected_audio.is_some() {
                            chosen_audio
                                .and_then(|id| audio_ids.borrow().iter().position(|v| *v == id))
                                .unwrap_or(0) as u32
                        } else {
                            preferred
                        });
                        subtitles.set_model(Some(&crate::i18n::strings(
                            &subs.iter().map(String::as_str).collect::<Vec<_>>(),
                        )));
                        subtitles.set_selected(
                            chosen_subtitle
                                .and_then(|id| subtitle_ids.borrow().iter().position(|v| *v == id))
                                .unwrap_or(0) as u32,
                        );
                        let devices = value["devices"].as_array().cloned().unwrap_or_default();
                        let names: Vec<_> =
                            devices.iter().filter_map(|d| d["name"].as_str()).collect();
                        *device_hosts.borrow_mut() = devices
                            .iter()
                            .filter_map(|d| d["host"].as_str().map(str::to_owned))
                            .collect();
                        device.set_model(Some(&crate::i18n::strings(&names)));
                        device.set_selected(0);
                        if let Some(address) = device_hosts.borrow().first() {
                            host.set_text(&crate::i18n::text(address));
                        }
                        status.set_text(&crate::i18n::text(if names.is_empty() { "No se encontraron dispositivos. Comprobá que el TV esté encendido y en la misma red." } else { "Elegí dónde reproducir." } ));
                        if selected_subtitle
                            .as_ref()
                            .is_some_and(|selection| selection.0 >= 0 || !selection.1.is_empty())
                            && chosen_subtitle.is_none()
                        {
                            status.set_text(&crate::i18n::text("La pista de subtítulos actual no es compatible con la transmisión. Elegí otra pista de texto."));
                            options.set_expanded(true);
                        }
                        start.set_sensitive(!names.is_empty());
                    }
                }
                glib::ControlFlow::Break
            }
        ),
    );
    let pipe = Rc::new(RefCell::new(None::<ChildStdin>));
    let position = Rc::new(Cell::new(0.0));
    let paused = Rc::new(Cell::new(false));
    let updating_volume = Rc::new(Cell::new(false));
    start.connect_clicked(glib::clone!(
        #[weak] device, #[weak] setup, #[weak] host, #[weak] audio, #[weak] subtitles, #[weak] resume,
        #[weak] start, #[weak] status, #[weak] clock, #[weak] controls, #[weak] volume, #[weak] pause, #[weak] autoplay, #[weak] title, #[weak] next, #[weak] countdown_box, #[weak] countdown_label, #[weak] countdown_title, #[weak] countdown_image, #[weak] countdown_frame,
        #[strong] path, #[strong] item, #[strong] progress, #[strong] changed, #[strong] player,
        #[strong] audio_ids, #[strong] subtitle_ids, #[strong] pipe, #[strong] position, #[strong] paused, #[strong] updating_volume,
        move |_| {
            let device_name = device.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string().to_string()).unwrap_or_else(|| "TV".into());
            let script = match service_client() { Ok(path) => path, Err(error) => { status.set_text(&crate::i18n::text(&error )); return; } };
            let child = Command::new("/usr/bin/python3").arg("-u").arg(script).arg("client")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let mut child = match child { Ok(child) => child, Err(error) => { status.set_text(&crate::i18n::text(&error.to_string() )); return; } };
            *pipe.borrow_mut() = child.stdin.take();
            send(&pipe, json!({"attach":reattach,"autoplay":autoplay.is_active(),"device_name":device_name,"host":host.text().as_str(),"path":path,"title":item.name,
                "start":if resume.is_active() {player.as_ref().map(|p| p.state().position).unwrap_or(point)} else {0.0},
                "audio":audio_ids.borrow().get(audio.selected() as usize).copied().unwrap_or(-1),
                "subtitle":subtitle_ids.borrow().get(subtitles.selected() as usize).copied().unwrap_or(-1)}));
            device.set_sensitive(false);setup.set_sensitive(false);start.set_sensitive(false);start.set_visible(false);clock.set_visible(true);controls.set_visible(true);volume.set_visible(true);status.set_text(&crate::i18n::text("Conectando con el TV…" ));
            progress.borrow_mut().register_item(&item);
            let output = child.stdout.take().unwrap();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let mut last_art = String::new();
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Ok(value) = serde_json::from_str::<Value>(&line) {
                        let key = value["countdown"]["item"]["Path"].as_str().unwrap_or("").to_owned();
                        let artwork = if key != last_art {
                            last_art = key;
                            Some(serde_json::from_value::<Item>(value["countdown"]["item"].clone()).ok().and_then(|item| crate::library::next_title_art(&item)))
                        } else { None };
                        let _ = tx.send((value, artwork));
                    }
                }
                let _ = child.wait();
            });
            let last_flush = Rc::new(Cell::new(std::time::Instant::now()));
            let failed = Rc::new(Cell::new(false));
            let handed_off = Rc::new(Cell::new(false));
            glib::timeout_add_local(Duration::from_millis(150), glib::clone!(
                #[strong] device, #[strong] setup, #[strong] start, #[strong] status, #[strong] clock, #[strong] controls, #[strong] volume, #[strong] pause,
                #[strong] pipe, #[strong] progress, #[strong] changed,
                #[strong] position, #[strong] paused, #[strong] updating_volume, #[strong] last_flush, #[strong] failed, #[strong] title, #[strong] next, #[strong] countdown_box, #[strong] countdown_label, #[strong] countdown_title, #[strong] countdown_image, #[strong] countdown_frame,
                #[strong] player, #[strong] handed_off, #[strong] path,
                move || {
                    loop {
                        match rx.try_recv() {
                            Ok((value, artwork)) => {
                                if let Some(artwork) = artwork {
                                    countdown_image.set_paintable(artwork.as_ref().map(|image| image.texture()).as_ref());
                                    countdown_frame.set_visible(artwork.is_some());
                                }
                                let counting = value["countdown"]["seconds"].as_u64();
                                countdown_box.set_visible(counting.is_some());
                                if let Some(seconds) = counting {
                                    countdown_title.set_text(value["countdown"]["title"].as_str().unwrap_or(""));
                                    countdown_label.set_text(&crate::i18n::text("Se reproducirá en {seconds}…").replace("{seconds}", &seconds.to_string()));
                                }
                                match value["event"].as_str().unwrap_or("") {
                                "message" => { next.set_sensitive(value["up_next"].as_array().is_some_and(|items| !items.is_empty())); status.set_text(&crate::i18n::text("Preparando reproducción…" )); controls.set_sensitive(true); }
                                "error" => { failed.set(true); status.set_text(&crate::i18n::text(value["message"].as_str().unwrap_or("Error de transmisión") )); },
                                "status" => {
                                    if !handed_off.get() && (value["state"] == "PLAYING" || value["state"] == "PAUSED") {
                                        if let Some(player) = &player
                                            && player.state().path == path
                                        {
                                            player.command(&["set", "pause", "yes"]);
                                        }
                                        handed_off.set(true);
                                    }
                                    next.set_sensitive(value["up_next"].as_array().is_some_and(|items| !items.is_empty()));
                                    title.set_text(&crate::i18n::text(value["title"].as_str().unwrap_or("") ));
                                    let current = value["position"].as_f64().unwrap_or(0.0);
                                    let duration = value["duration"].as_f64().unwrap_or(0.0);
                                    position.set(current); paused.set(value["state"] == "PAUSED");
                                    let device_name = value["device_name"].as_str().unwrap_or("TV");
                                    status.set_text(&crate::i18n::text(&format!("{} · {device_name}", if paused.get() {"En pausa"} else {"Reproduciendo"}) ));
                                    pause.set_label(&crate::i18n::text(if paused.get() {"Reanudar"} else {"Pausar"}));
                                    clock.set_text(&crate::i18n::text(&format!("{} / {}", time_label(current), time_label(duration)) ));
                                    controls.set_sensitive(true); volume.set_sensitive(true);
                                    updating_volume.set(true);volume.set_value(value["volume"].as_f64().unwrap_or(0.5)*100.0);updating_volume.set(false);
                                    if last_flush.get().elapsed() >= Duration::from_secs(5) {
                                        progress.borrow_mut().import_cast();progress.borrow_mut().flush();changed();last_flush.set(std::time::Instant::now());
                                    }
                                }
                                "ended" if value["path"].as_str().is_some_and(|p| !p.is_empty()) => { pipe.borrow_mut().take(); },
                                _ => {}
                            }},
                            Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                            Err(_) => {
                                countdown_box.set_visible(false);
                                pipe.borrow_mut().take();progress.borrow_mut().flush();changed();
                                device.set_sensitive(true);setup.set_sensitive(true);start.set_sensitive(true);start.set_visible(true);controls.set_visible(false);volume.set_visible(false);clock.set_visible(false);controls.set_sensitive(false);volume.set_sensitive(false);
                                if !failed.get() {
                                    status.set_text(&crate::i18n::text("Transmisión finalizada." ));
                                }
                                return glib::ControlFlow::Break;
                            }
                        }
                    }
                }));
        }));
    cancel_next.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        move |_| send(&pipe, json!({"command":"cancel-next"}))
    ));
    next.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        move |_| send(&pipe, json!({"command":"next"}))
    ));
    pause.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        #[strong]
        paused,
        move |_| {
            send(
                &pipe,
                json!({"command":if paused.get() {"play"} else {"pause"}}),
            );
        }
    ));
    back.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        #[strong]
        position,
        move |_| send(
            &pipe,
            json!({"command":"seek","position":position.get()-30.0})
        )
    ));
    forward.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        #[strong]
        position,
        move |_| send(
            &pipe,
            json!({"command":"seek","position":position.get()+30.0})
        )
    ));
    stop.connect_clicked(glib::clone!(
        #[strong]
        pipe,
        move |_| send(&pipe, json!({"command":"stop"}))
    ));
    volume.connect_value_changed(glib::clone!(
        #[strong]
        pipe,
        #[strong]
        updating_volume,
        move |scale| {
            if !updating_volume.get() {
                send(
                    &pipe,
                    json!({"command":"volume","value":scale.value()/100.0}),
                );
            }
        }
    ));
    dialog.connect_closed(glib::clone!(
        #[strong]
        pipe,
        move |_| {
            pipe.borrow_mut().take();
        }
    ));
    dialog.present(Some(parent));
    if reattach {
        start.emit_clicked();
    }
    if let Ok(mode) = std::env::var("PROJEKTOR_CAST_SESSION_TEST") {
        let phase = Rc::new(Cell::new(if reattach { 1 } else { 0 }));
        glib::timeout_add_local(
            Duration::from_millis(500),
            glib::clone!(
                #[weak]
                start,
                #[weak]
                pause,
                #[strong]
                position,
                #[strong]
                paused,
                #[strong]
                phase,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if phase.get() == 0 && start.is_sensitive() {
                        start.emit_clicked();
                        phase.set(1);
                    }
                    if phase.get() == 1 && position.get() >= 4.0 {
                        if mode == "detach" {
                            eprintln!("CAST_SESSION_TEST: ventana cerrada durante reproducción");
                            gtk::gio::Application::default().unwrap().quit();
                            return glib::ControlFlow::Break;
                        }
                        pause.emit_clicked();
                        phase.set(2);
                    } else if phase.get() == 2 && paused.get() {
                        pause.emit_clicked();
                        phase.set(3);
                    } else if phase.get() == 3 && !paused.get() {
                        eprintln!("CAST_SESSION_TEST: reconexión, pausa y reanudación verificadas");
                        gtk::gio::Application::default().unwrap().quit();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    if std::env::var_os("PROJEKTOR_CAST_UI_TEST").is_some() {
        let phase = Rc::new(Cell::new(0));
        let ticks = Rc::new(Cell::new(0));
        glib::timeout_add_local(
            Duration::from_millis(500),
            glib::clone!(
                #[strong]
                phase,
                #[strong]
                ticks,
                #[strong]
                position,
                #[strong]
                paused,
                #[strong]
                progress,
                #[strong]
                path,
                #[weak]
                start,
                #[weak]
                pause,
                #[weak]
                stop,
                #[weak]
                status,
                #[weak]
                dialog,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    ticks.set(ticks.get() + 1);
                    assert!(ticks.get() < 240, "Prueba Cast agotada: {}", status.text());
                    match phase.get() {
                        0 if start.is_sensitive() => {
                            start.emit_clicked();
                            phase.set(1);
                        }
                        1 if position.get() >= 5.0 => {
                            pause.emit_clicked();
                            phase.set(2);
                        }
                        2 if paused.get() => {
                            pause.emit_clicked();
                            phase.set(3);
                        }
                        3 if !paused.get() && position.get() >= 9.0 => {
                            stop.emit_clicked();
                            phase.set(4);
                        }
                        4 if start.is_sensitive() => {
                            assert!(progress.borrow().resume_at(&path, 0.0).is_some());
                            eprintln!(
                                "CAST_UI_TEST PASS: iniciar, pausar, reanudar, detener y guardar progreso desde GTK"
                            );
                            dialog
                                .root()
                                .and_downcast::<gtk::Window>()
                                .unwrap()
                                .application()
                                .unwrap()
                                .quit();
                            return glib::ControlFlow::Break;
                        }
                        _ => {}
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cast_selection_uses_stream_index_or_external_path() {
        let tracks = vec![
            json!({"kind":"audio","index":2}),
            json!({"kind":"subtitle","index":4}),
            json!({"kind":"subtitle","index":7,"external":"/media/movie.es.srt"}),
        ];
        assert_eq!(
            selected_index(&tracks, "audio", &(2, String::new())),
            Some(2)
        );
        assert_eq!(
            selected_index(&tracks, "subtitle", &(4, String::new())),
            Some(4)
        );
        assert_eq!(
            selected_index(&tracks, "subtitle", &(1, "/media/movie.es.srt".into())),
            Some(7)
        );
        assert_eq!(
            selected_index(&tracks, "subtitle", &(-1, String::new())),
            None
        );
        assert_eq!(
            selected_index(&tracks, "subtitle", &(5, String::new())),
            None
        );
    }
}
