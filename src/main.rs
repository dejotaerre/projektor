mod autoplay;
mod backdrop;
mod cast;
mod catalog;
mod credits;
mod home_layout;
mod i18n;
mod image_decode;
mod library;
mod metadata;
mod mpv;
mod navigation;
mod profiles;
mod progress;
mod settings;
mod shortcuts;
mod statistics;
mod subtitle_editor;
mod subtitles;
mod timeline;
mod vintage;
mod window_state;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Osd {
    revealer: gtk::Revealer,
    icon: gtk::Image,
    text: gtk::Label,
    bar: gtk::ProgressBar,
    timeout: Rc<RefCell<Option<glib::SourceId>>>,
}
impl Osd {
    fn new(overlay: &gtk::Overlay) -> Self {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
        panel.add_css_class("player-osd");
        let icon = gtk::Image::new();
        icon.set_pixel_size(48);
        let text = gtk::Label::new(None);
        text.set_wrap(true);
        text.set_max_width_chars(32);
        text.set_justify(gtk::Justification::Center);
        let bar = gtk::ProgressBar::new();
        panel.append(&icon);
        panel.append(&text);
        panel.append(&bar);
        let revealer = gtk::Revealer::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(150)
            .child(&panel)
            .can_target(false)
            .build();
        overlay.add_overlay(&revealer);
        Self {
            revealer,
            icon,
            text,
            bar,
            timeout: Rc::new(RefCell::new(None)),
        }
    }
    fn hide(&self) {
        if let Some(source) = self.timeout.borrow_mut().take() {
            source.remove();
        }
        self.revealer.set_reveal_child(false);
    }
    fn show(&self, icon: &str, text: &str, fraction: Option<f64>) {
        self.hide();
        self.icon.set_icon_name(Some(icon));
        self.text.set_text(&crate::i18n::text(text));
        self.bar.set_visible(fraction.is_some());
        self.bar
            .set_fraction(fraction.unwrap_or(0.0).clamp(0.0, 1.0));
        self.revealer.set_reveal_child(true);
        let osd = self.clone();
        *self.timeout.borrow_mut() = Some(glib::timeout_add_local_once(
            Duration::from_millis(1800),
            move || {
                osd.timeout.borrow_mut().take();
                osd.revealer.set_reveal_child(false);
            },
        ));
    }
}

fn clock(seconds: f64) -> String {
    let t = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
}
fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--prepare-thumbnails") {
        return match std::env::args()
            .nth(2)
            .ok_or("Falta el archivo de rutas".to_string())
            .and_then(|path| library::prepare_thumbnails(&path))
        {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                glib::ExitCode::FAILURE
            }
        };
    }
    // Recupera temporales huérfanos tras una interrupción brusca de la sesión anterior.
    std::thread::spawn(|| {
        let _ = std::process::Command::new("/usr/bin/python3")
            .arg("-c")
            .arg(include_str!("../resources/cast.py"))
            .arg("cleanup")
            .status();
    });
    let log_dir = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("projektor");
    let _ = std::fs::create_dir_all(&log_dir);
    if std::env::var_os("PROJEKTOR_SELF_TEST").is_none()
        && let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("projektor.log"))
    {
        use std::os::fd::AsRawFd;
        unsafe {
            libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO);
        }
    }
    eprintln!(
        "INICIO Projektor pid={} {:?}",
        std::process::id(),
        std::time::SystemTime::now()
    );
    if let Err(error) = adw::init() {
        eprintln!("No se pudo iniciar GTK: {error}");
        return glib::ExitCode::FAILURE;
    }
    // libmpv exige el formato numérico C; no se altera el idioma ni la configuración del sistema.
    unsafe {
        libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
    }
    eprintln!("Idioma de interfaz: {}", i18n::language());
    let app = adw::Application::builder()
        .application_id("site.dejotaerre.Projektor")
        .build();
    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(glib::clone!(
        #[weak]
        app,
        move |_, _| app.quit()
    ));
    app.add_action(&quit);
    app.connect_activate(build);
    app.run_with_args::<&str>(&[])
}
fn build(app: &adw::Application) {
    if let Some(window) = app.active_window() {
        window.present();
        return;
    }
    catalog::start_automatic();
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("../resources/style.css"));
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let main = adw::ApplicationWindow::builder()
        .application(app)
        .title(crate::i18n::text("Projektor"))
        .default_width(if std::env::var_os("PROJEKTOR_SELF_TEST").is_some() {
            620
        } else {
            1280
        })
        .default_height(if std::env::var_os("PROJEKTOR_SELF_TEST").is_some() {
            460
        } else {
            850
        })
        .build();
    window_state::install(&main, app);
    let main_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let main_header = adw::HeaderBar::new();
    main_header.set_title_widget(Some(&adw::WindowTitle::new("Projektor", "")));
    main_box.append(&main_header);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.add_css_class("status");
    status.set_margin_bottom(6);
    if let Ok(size) = std::env::var("PROJEKTOR_LAYOUT_PREVIEW")
        && let Some((w, h)) = size.split_once('x')
        && let (Ok(w), Ok(h)) = (w.parse::<i32>(), h.parse::<i32>())
    {
        main.set_default_size(w, h);
    }
    let views = gtk::Stack::new();
    views.set_vexpand(true);
    views.add_named(&main_box, Some("library"));
    main.set_content(Some(&views));
    let player = match mpv::Player::new() {
        Ok(p) => Rc::new(p),
        Err(e) => {
            eprintln!("No se pudo iniciar libmpv: {e}");
            status.set_text(&crate::i18n::text(&e));
            main_box.append(&status);
            main.present();
            return;
        }
    };
    let progress = Rc::new(RefCell::new(progress::Progress::load()));
    let preferences = Rc::new(RefCell::new(
        if std::env::var_os("PROJEKTOR_SELF_TEST").is_some()
            && std::env::var_os("PROJEKTOR_TRACK_MEMORY_TEST").is_none()
        {
            settings::Settings::default()
        } else {
            settings::Settings::load()
        },
    ));
    let theme_css = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &theme_css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    preferences.borrow().apply(&player, &theme_css);
    player.command(&["set", "volume", &preferences.borrow().volume.to_string()]);
    let configure = gtk::Button::from_icon_name("emblem-system-symbolic");
    configure.set_tooltip_text(Some(&crate::i18n::text("Configuración")));
    main_header.pack_end(&configure);
    let metadata_title = Rc::new(RefCell::new(String::new()));
    let open_settings: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        main,
        #[strong]
        preferences,
        #[strong]
        player,
        #[strong]
        theme_css,
        #[strong]
        metadata_title,
        move || {
            let path = player.state().path;
            let current = if path.is_empty() {
                None
            } else {
                Some((path, metadata_title.borrow().clone()))
            };
            settings::present(&main, &preferences, &player, &theme_css, current);
        }
    ));
    configure.connect_clicked(glib::clone!(
        #[strong]
        open_settings,
        move |_| open_settings()
    ));
    let video = main.clone();
    let video_box = gtk::Overlay::new();
    let header = adw::HeaderBar::new();
    let title = adw::WindowTitle::new("Reproductor", "");
    let fullscreen_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let minimize_window = gtk::Button::from_icon_name("window-minimize-symbolic");
    minimize_window.set_tooltip_text(Some(&crate::i18n::text("Minimizar")));
    let close_window = gtk::Button::from_icon_name("window-close-symbolic");
    close_window.set_tooltip_text(Some(&crate::i18n::text("Cerrar")));
    fullscreen_controls.append(&minimize_window);
    fullscreen_controls.append(&close_window);
    fullscreen_controls.set_visible(main.is_fullscreen());
    header.pack_end(&fullscreen_controls);
    minimize_window.connect_clicked(glib::clone!(
        #[weak]
        main,
        move |_| main.minimize()
    ));
    close_window.connect_clicked(glib::clone!(
        #[weak]
        main,
        move |_| main.close()
    ));
    main.connect_fullscreened_notify(glib::clone!(
        #[weak]
        fullscreen_controls,
        #[weak]
        header,
        move |window| {
            fullscreen_controls.set_visible(window.is_fullscreen());
            header.set_show_start_title_buttons(!window.is_fullscreen());
            header.set_show_end_title_buttons(!window.is_fullscreen());
        }
    ));
    header.set_title_widget(Some(&title));
    let leave = gtk::Button::with_label(&crate::i18n::text("← Volver a la biblioteca"));
    leave.set_tooltip_text(Some(&crate::i18n::text(
        "Detener el video y volver (Escape)",
    )));
    header.pack_start(&leave);
    let fullscreen = gtk::Button::from_icon_name("view-fullscreen-symbolic");
    fullscreen.set_tooltip_text(Some(&crate::i18n::text("Pantalla completa (F / F11)")));
    header.pack_end(&fullscreen);
    let player_settings = gtk::Button::from_icon_name("emblem-system-symbolic");
    player_settings.set_tooltip_text(Some(&crate::i18n::text("Configuración")));
    header.pack_end(&player_settings);
    let profile_button = gtk::Button::from_icon_name("preferences-other-symbolic");
    profile_button.set_tooltip_text(Some(&crate::i18n::text("Perfiles de video y audio")));
    header.pack_end(&profile_button);
    profile_button.connect_clicked(glib::clone!(
        #[strong]
        player,
        move |button| profiles::present(button, &player)
    ));

    let player_cast = cast::button();
    header.pack_end(&player_cast);
    player_cast.connect_clicked(glib::clone!(
        #[weak]
        main,
        #[strong]
        player,
        #[strong]
        progress,
        #[strong]
        metadata_title,
        move |_| {
            let state = player.state();
            if state.path.is_empty() || state.idle {
                return;
            }
            progress.borrow_mut().checkpoint(&state);
            let mut item = progress
                .borrow()
                .remembered_items()
                .into_iter()
                .find(|item| item.local_path().as_deref() == Some(state.path.as_str()))
                .unwrap_or_else(|| library::Item {
                    path: state.path.clone(),
                    kind: "Movie".into(),
                    ..Default::default()
                });
            item.name = metadata_title.borrow().clone();
            if item.name.is_empty() {
                item.name = state.title;
            }
            cast::show_player(&main, &item, progress.clone(), player.clone());
        }
    ));

    player_settings.connect_clicked(glib::clone!(
        #[strong]
        open_settings,
        move |_| open_settings()
    ));
    header.set_valign(gtk::Align::Start);
    header.add_css_class("player-header");
    video_box.add_overlay(&header);
    let area = gtk::GLArea::builder()
        .hexpand(true)
        .vexpand(true)
        .auto_render(false)
        .build();
    area.set_required_version(3, 2);
    area.set_allowed_apis(gdk::GLAPI::GL | gdk::GLAPI::GLES);
    area.add_css_class("cinema");
    let vintage_frame = vintage::install(&video_box, &area);
    let controls = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(0)
        .margin_start(8)
        .margin_end(8)
        .margin_top(0)
        .margin_bottom(4)
        .build();
    let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
    seek.set_draw_value(false);
    seek.set_sensitive(false);
    seek.update_property(&[gtk::accessible::Property::Label(&crate::i18n::text(
        "Posición de reproducción",
    ))]);
    controls.append(&seek);
    timeline::install(&seek, &video_box, &player);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let back = gtk::Button::from_icon_name("media-seek-backward-symbolic");
    let pause = gtk::Button::from_icon_name("media-playback-start-symbolic");
    let forward = gtk::Button::from_icon_name("media-seek-forward-symbolic");
    for (button, svg) in [
        (&back, include_str!("../resources/seek-back-10.svg")),
        (&forward, include_str!("../resources/seek-forward-10.svg")),
    ] {
        if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(svg.as_bytes()))
        {
            let image = gtk::Image::from_paintable(Some(&gdk::Texture::for_pixbuf(&pixbuf)));
            image.set_pixel_size(24);
            button.set_child(Some(&image));
        }
    }
    let navigation = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&navigation);
    row.append(&back);
    row.append(&pause);
    row.append(&forward);
    back.set_tooltip_text(Some(&i18n::text("Retroceder 10 segundos (← / J)")));
    forward.set_tooltip_text(Some(&i18n::text("Avanzar 10 segundos (→ / L)")));
    pause.set_tooltip_text(Some(&i18n::text("Pausar o reanudar (Espacio / K)")));
    let help = gtk::Button::with_label("?");
    help.set_tooltip_text(Some(&i18n::text("Atajos del reproductor (F1 / ?)")));

    row.append(&help);
    let time = gtk::Label::new(Some(&crate::i18n::text("00:00:00 / 00:00:00")));
    let playback_status = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    playback_status.set_hexpand(true);
    playback_status.set_halign(gtk::Align::Center);
    playback_status.append(&time);
    row.append(&playback_status);
    let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    volume.set_value(preferences.borrow().volume);
    volume.set_width_request(100);
    volume.set_draw_value(false);
    volume.set_tooltip_text(Some(&crate::i18n::text("Volumen (↑ / ↓) · Silenciar (M)")));
    let volume_label = gtk::Image::from_icon_name("audio-volume-high-symbolic");
    let audio = crate::i18n::dropdown(&[]);
    audio.set_hexpand(false);
    audio.set_tooltip_text(Some(&crate::i18n::text("Pista de audio (A / Shift+A)")));
    let subtitles = crate::i18n::dropdown(&[]);
    subtitles.set_hexpand(false);
    subtitles.set_tooltip_text(Some(&crate::i18n::text(
        "Subtítulos: S cambia pista · Ctrl+↑ sube · Ctrl+↓ baja · R/T también",
    )));
    row.append(&gtk::Label::new(Some(&crate::i18n::text("Audio"))));
    row.append(&audio);
    row.append(&gtk::Label::new(Some(&crate::i18n::text("Subtítulos"))));
    row.append(&subtitles);

    let diagnostic = gtk::Label::new(Some(&crate::i18n::text("Esperando video")));
    diagnostic.add_css_class("caption");
    diagnostic.add_css_class("status");
    diagnostic.set_ellipsize(gtk::pango::EllipsizeMode::End);
    diagnostic.set_max_width_chars(45);
    playback_status.append(&diagnostic);
    row.append(&volume_label);
    row.append(&volume);
    let row_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&row)
        .build();
    controls.append(&row_scroll);
    controls.set_valign(gtk::Align::End);
    controls.add_css_class("player-controls");
    video_box.add_overlay(&controls);
    // En ventana, el video termina antes de los controles para proteger los subtítulos.
    video_box.add_tick_callback(glib::clone!(
        #[weak]
        area,
        #[weak]
        controls,
        #[weak]
        main,
        #[weak]
        vintage_frame,
        #[strong]
        progress,
        #[strong]
        preferences,
        #[strong]
        player,
        #[upgrade_or]
        glib::ControlFlow::Break,
        move |widget, _| {
            let (enabled, scanlines) = {
                let prefs = preferences.borrow();
                let path = player.state().path;
                prefs.vintage_for(&path, progress.borrow().item_for_path(&path))
            };
            let bottom = if main.is_fullscreen() {
                0
            } else {
                controls.height() + controls.margin_bottom() + 4
            };
            vintage::layout(
                &area,
                &vintage_frame,
                widget.width(),
                widget.height(),
                main.is_fullscreen() && enabled,
                bottom,
                scanlines,
            );
            glib::ControlFlow::Continue
        }
    ));
    let statistics = statistics::install(&video_box, &views, &player);
    let help_panel = shortcuts::install(&video_box);
    help_panel.connect_visible_notify(glib::clone!(
        #[weak]
        statistics,
        move |panel| {
            if panel.is_visible() {
                statistics.set_visible(false);
            }
        }
    ));
    help.connect_clicked(glib::clone!(
        #[weak]
        help_panel,
        move |_| {
            help_panel.set_visible(!help_panel.is_visible());
        }
    ));
    views.connect_visible_child_notify(glib::clone!(
        #[weak]
        help_panel,
        move |_| help_panel.set_visible(false)
    ));

    views.connect_visible_child_notify(glib::clone!(
        #[weak]
        main,
        move |views| {
            if views.visible_child_name().as_deref() == Some("player") {
                main.add_css_class("playback-active");
            } else {
                main.remove_css_class("playback-active");
            }
        }
    ));

    let osd = Osd::new(&video_box);
    views.connect_visible_child_notify(glib::clone!(
        #[strong]
        osd,
        move |_| osd.hide()
    ));
    let last_activity = Rc::new(Cell::new(Instant::now()));
    let wake_controls: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        last_activity,
        #[weak]
        header,
        #[weak]
        controls,
        #[weak]
        video_box,
        move || {
            last_activity.set(Instant::now());
            header.set_visible(true);
            controls.set_visible(true);
            video_box.set_cursor_from_name(None);
        }
    ));
    main.connect_fullscreened_notify(glib::clone!(
        #[strong]
        wake_controls,
        move |_| wake_controls()
    ));
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pointer_position = Rc::new(Cell::new(None::<(f64, f64)>));
    motion.connect_motion(glib::clone!(
        #[strong]
        wake_controls,
        #[strong]
        pointer_position,
        move |_, x, y| {
            let previous = pointer_position.replace(Some((x, y)));
            if previous.is_none_or(|(px, py)| (x - px).abs() > 0.5 || (y - py).abs() > 0.5) {
                wake_controls();
            }
        }
    ));
    video_box.add_controller(motion.clone());
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(glib::clone!(
        #[strong]
        wake_controls,
        move |_, _, _, _| wake_controls()
    ));
    video_box.add_controller(click);
    glib::timeout_add_local(
        Duration::from_millis(200),
        glib::clone!(
            #[weak]
            video_box,
            #[weak]
            header,
            #[weak]
            controls,
            #[strong]
            last_activity,
            #[weak]
            help_panel,
            #[weak]
            main,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if !help_panel.is_visible()
                    && main.is_fullscreen()
                    && video_box.is_mapped()
                    && last_activity.get().elapsed() >= Duration::from_secs(3)
                {
                    header.set_visible(false);
                    controls.set_visible(false);
                    video_box.set_cursor_from_name(Some("none"));
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    views.add_named(&video_box, Some("player"));
    views.set_visible_child_name("library");
    let playback_epoch = Rc::new(Cell::new(0_u64));
    let return_to_library: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        playback_epoch,
        #[strong]
        player,
        #[strong]
        progress,
        #[weak]
        views,
        move || {
            playback_epoch.set(playback_epoch.get().wrapping_add(1));
            progress.borrow_mut().checkpoint(&player.state());
            player.command(&["stop"]);
            views.set_visible_child_name("library");
        }
    ));
    leave.connect_clicked(glib::clone!(
        #[strong]
        return_to_library,
        move |_| return_to_library()
    ));
    let back_action = gio::SimpleAction::new("back-to-library", None);
    back_action.connect_activate(glib::clone!(
        #[strong]
        return_to_library,
        move |_, _| return_to_library()
    ));
    app.add_action(&back_action);
    let render = Rc::new(RefCell::new(None::<mpv::Renderer>));
    let pending = Rc::new(RefCell::new(None::<(String, f64)>));
    let test_mode = std::env::var_os("PROJEKTOR_SELF_TEST").is_some();
    area.connect_realize(glib::clone!(
        #[strong]
        player,
        #[strong]
        render,
        #[strong]
        status,
        #[strong]
        pending,
        move |area| {
            area.make_current();
            if let Some(e) = area.error() {
                eprintln!("Error OpenGL: {e}");
                status.set_text(&crate::i18n::text(&format!("Error OpenGL: {e}")));
                return;
            }
            match unsafe { mpv::Renderer::new(&player) } {
                Ok(r) => {
                    *render.borrow_mut() = Some(r);
                    if let Some((path, start)) = pending.borrow_mut().take()
                        && let Err(error) = player.load_at(&path, start)
                    {
                        status.set_text(&error);
                    }
                }
                Err(e) => {
                    eprintln!("Error libmpv render: {e}");
                    status.set_text(&crate::i18n::text(&format!(
                        "No se pudo iniciar el video: {e}"
                    )));
                }
            }
        }
    ));
    area.connect_render(glib::clone!(
        #[strong]
        render,
        move |area, _| {
            if let Some(r) = render.borrow_mut().as_mut()
                && let Err(e) = unsafe {
                    r.render(
                        area.width() * area.scale_factor(),
                        area.height() * area.scale_factor(),
                        test_mode,
                    )
                }
            {
                eprintln!("Render: {e}");
            }
            glib::Propagation::Stop
        }
    ));
    area.connect_unrealize(glib::clone!(
        #[strong]
        render,
        move |area| {
            area.make_current();
            render.borrow_mut().take();
        }
    ));
    glib::timeout_add_local(
        Duration::from_millis(8),
        glib::clone!(
            #[weak]
            area,
            #[strong]
            render,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if area.is_mapped() && render.borrow().as_ref().is_some_and(|r| r.needs_redraw()) {
                    area.queue_render();
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    let start_media: Rc<dyn Fn(String, f64, String)> = Rc::new(glib::clone!(
        #[weak]
        main,
        #[strong]
        playback_epoch,
        #[strong]
        player,
        #[weak]
        views,
        #[strong]
        render,
        #[strong]
        pending,
        #[strong]
        status,
        #[strong]
        wake_controls,
        #[strong]
        metadata_title,
        #[weak]
        title,
        #[strong]
        preferences,
        #[strong]
        theme_css,
        #[strong]
        progress,
        move |path: String, start: f64, name: String| {
            playback_epoch.set(playback_epoch.get().wrapping_add(1));
            progress.borrow_mut().checkpoint(&player.state());
            progress.borrow_mut().begin(&path, start);
            if let Some(item) = progress.borrow().item_for_path(&path)
                && let Err(error) = preferences.borrow_mut().adopt_vintage_series(item)
            {
                eprintln!("No se pudo guardar el marco de la serie: {error}");
            }
            preferences
                .borrow()
                .for_title(&path)
                .apply(&player, &theme_css);
            title.set_title(&crate::i18n::text(if name.is_empty() {
                "Reproductor"
            } else {
                &name
            }));
            *metadata_title.borrow_mut() = name;
            wake_controls();
            eprintln!("ABRIR archivo={path} inicio={start}");
            status.set_text(&crate::i18n::text("Abriendo video…"));
            if render.borrow().is_some() {
                if let Err(error) = player.load_at(&path, start) {
                    status.set_text(&error);
                }
            } else {
                *pending.borrow_mut() = Some((path, start));
            }
            // Respetar el modo elegido al pasar al siguiente título durante la reproducción.
            if views.visible_child_name().as_deref() != Some("player") {
                main.fullscreen();
            }
            views.set_visible_child_name("player");
        }
    ));
    let (previous_title, next_title) = navigation::install(
        &navigation,
        &views,
        &player,
        progress.clone(),
        start_media.clone(),
    );
    vintage::install_controls(
        &vintage_frame,
        &player,
        &volume,
        &previous_title,
        &next_title,
    );
    autoplay::install(
        (&video_box, &row),
        &views,
        &player,
        progress.clone(),
        playback_epoch,
        start_media.clone(),
        return_to_library.clone(),
    );
    subtitle_editor::install(&row, &player);
    let open_media: Rc<dyn Fn(String, f64, String)> = Rc::new(glib::clone!(
        #[strong]
        start_media,
        #[strong]
        progress,
        #[strong]
        player,
        move |path: String, remote: f64, name: String| {
            progress.borrow_mut().checkpoint(&player.state());
            if remote < 0.0 {
                start_media(path, 0.0, name);
                return;
            }
            let position = progress.borrow().resume_at(&path, remote);
            let seconds = if test_mode && std::env::var_os("PROJEKTOR_PROGRESS_TEST").is_none() {
                remote
            } else {
                position.unwrap_or(0.0)
            };
            start_media(path, seconds, name);
        }
    ));
    glib::timeout_add_local(
        Duration::from_secs(10),
        glib::clone!(
            #[weak]
            main,
            #[strong]
            player,
            #[strong]
            progress,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if !main.is_visible() {
                    return glib::ControlFlow::Break;
                }
                progress.borrow_mut().checkpoint(&player.state());
                glib::ControlFlow::Continue
            }
        ),
    );
    let load: Rc<dyn Fn(String)> = Rc::new(glib::clone!(
        #[strong]
        open_media,
        move |path| open_media(path, 0.0, String::new())
    ));
    if !test_mode {
        main_box.append(&library::build(
            open_media,
            progress.clone(),
            preferences.clone(),
        ));
    }
    main_box.append(&status);
    pause.connect_clicked(glib::clone!(
        #[strong]
        player,
        #[strong]
        osd,
        move |_| {
            let state = player.state();
            let resume = state.paused || state.eof;
            osd.show(
                if resume {
                    "media-playback-start-symbolic"
                } else {
                    "media-playback-pause-symbolic"
                },
                if resume { "Reproduciendo" } else { "Pausa" },
                None,
            );
            if state.eof {
                player.command(&["seek", "0", "absolute+exact"]);
                player.command(&["set", "pause", "no"]);
            } else {
                player.command(&["cycle", "pause"]);
            }
        }
    ));
    let video_click = gtk::GestureClick::new();
    video_click.set_button(1);
    let pending_click = Rc::new(RefCell::new(None::<glib::SourceId>));
    video_click.connect_pressed(glib::clone!(
        #[strong]
        pending_click,
        #[weak]
        pause,
        #[weak]
        fullscreen,
        #[weak]
        views,
        move |gesture, count, _, _| {
            if let Some(source) = pending_click.borrow_mut().take() {
                source.remove();
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if count == 2 {
                fullscreen.emit_clicked();
            } else if count == 1 {
                let delay = gtk::Settings::default()
                    .map_or(400, |s| s.gtk_double_click_time())
                    .max(1) as u64
                    + 30;
                let source = glib::timeout_add_local_once(
                    Duration::from_millis(delay),
                    glib::clone!(
                        #[strong]
                        pending_click,
                        #[weak]
                        pause,
                        #[weak]
                        views,
                        move || {
                            pending_click.borrow_mut().take();
                            if views.visible_child_name().as_deref() == Some("player") {
                                pause.emit_clicked();
                            }
                        }
                    ),
                );
                *pending_click.borrow_mut() = Some(source);
            }
        }
    ));
    views.connect_visible_child_notify(glib::clone!(
        #[strong]
        pending_click,
        move |_| {
            if let Some(source) = pending_click.borrow_mut().take() {
                source.remove();
            }
        }
    ));
    area.add_controller(video_click.clone());
    let jump: Rc<dyn Fn(i32)> = Rc::new(glib::clone!(
        #[strong]
        player,
        #[strong]
        osd,
        move |delta: i32| {
            player.command(&["seek", &delta.to_string(), "relative+exact"]);
            osd.show(
                if delta < 0 {
                    "media-seek-backward-symbolic"
                } else {
                    "media-seek-forward-symbolic"
                },
                &format!("{delta:+} s"),
                None,
            );
        }
    ));
    back.connect_clicked(glib::clone!(
        #[strong]
        jump,
        move |_| jump(-10)
    ));
    forward.connect_clicked(glib::clone!(
        #[strong]
        jump,
        move |_| jump(10)
    ));
    seek.connect_change_value(glib::clone!(
        #[strong]
        player,
        #[strong]
        osd,
        move |_, _, value| {
            player.command(&["seek", &value.to_string(), "absolute+exact"]);
            osd.show("media-seek-forward-symbolic", &clock(value), None);
            glib::Propagation::Proceed
        }
    ));
    volume.connect_value_changed(glib::clone!(
        #[strong]
        player,
        #[strong]
        osd,
        move |s| {
            player.command(&["set", "volume", &s.value().to_string()]);
            osd.show(
                "audio-volume-high-symbolic",
                &format!(
                    "Volumen {:.0}%{}",
                    s.value(),
                    if player.state().muted {
                        " · Silenciado"
                    } else {
                        ""
                    }
                ),
                Some(s.value() / 100.0),
            );
        }
    ));
    let syncing = Rc::new(Cell::new(false));
    for (widget, property) in [(&audio, "aid"), (&subtitles, "sid")] {
        widget.connect_selected_notify(glib::clone!(
            #[strong]
            player,
            #[strong]
            syncing,
            #[strong]
            osd,
            #[strong]
            preferences,
            move |w| {
                if !syncing.get() {
                    let state = player.state();
                    if !state.loaded || state.path.is_empty() {
                        return;
                    }
                    let tracks = if property == "aid" {
                        &state.audio
                    } else {
                        &state.subtitles
                    };
                    let index = w.selected() as usize;
                    let id = if index == 0 {
                        "no"
                    } else {
                        tracks.get(index - 1).map_or("no", |t| t.id.as_str())
                    };
                    player.command(&["set", property, id]);
                    let memory_result = preferences.borrow_mut().remember_track(
                        &state.path,
                        property,
                        tracks.get(index.wrapping_sub(1)),
                    );
                    let name = tracks
                        .get(index.wrapping_sub(1))
                        .map_or("Desactivado", |t| t.detail.as_str());
                    osd.show(
                        if property == "aid" {
                            "audio-speakers-symbolic"
                        } else {
                            "media-view-subtitles-symbolic"
                        },
                        &format!(
                            "{}: {name}",
                            if property == "aid" {
                                "Audio"
                            } else {
                                "Subtítulos"
                            }
                        ),
                        None,
                    );
                    if let Err(error) = memory_result {
                        eprintln!("No se pudo recordar la pista: {error}");
                        osd.show(
                            "dialog-warning-symbolic",
                            "Pista cambiada; no se pudo guardar la preferencia",
                            None,
                        );
                    }
                }
            }
        ));
    }
    fullscreen.connect_clicked(glib::clone!(
        #[weak]
        video,
        move |_| {
            if video.is_fullscreen() {
                video.unfullscreen();
            } else {
                video.fullscreen();
            }
        }
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        statistics,
        #[weak]
        help_panel,
        #[weak]
        previous_title,
        #[weak]
        next_title,
        #[weak]
        video,
        #[weak]
        pause,
        #[weak]
        volume,
        #[weak]
        audio,
        #[weak]
        subtitles,
        #[weak]
        views,
        #[strong]
        player,
        #[strong]
        osd,
        #[strong]
        preferences,
        #[strong]
        jump,
        #[strong]
        return_to_library,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            if video.visible_dialog().is_some() {
                return glib::Propagation::Proceed;
            }
            let playing = views.visible_child_name().as_deref() == Some("player");
            if help_panel.is_visible() {
                if matches!(key, gdk::Key::Escape | gdk::Key::F1 | gdk::Key::question) {
                    help_panel.set_visible(false);
                }
                return glib::Propagation::Stop;
            }

            if playing && shortcuts::statistics_key(key, modifiers) {
                statistics.set_visible(!statistics.is_visible());
                if statistics.is_visible() {
                    player.command(&["__projektor_statistics"]);
                }
                return glib::Propagation::Stop;
            }
            let elevation_arrow = shortcuts::elevation_arrow(key, modifiers);
            if elevation_arrow.is_none()
                && modifiers.intersects(
                    gdk::ModifierType::CONTROL_MASK
                        | gdk::ModifierType::ALT_MASK
                        | gdk::ModifierType::SUPER_MASK,
                )
            {
                return glib::Propagation::Proceed;
            }
            let key = elevation_arrow.unwrap_or(key);
            if key == gdk::Key::F11 || (playing && matches!(key, gdk::Key::f | gdk::Key::F)) {
                if video.is_fullscreen() {
                    video.unfullscreen();
                } else {
                    video.fullscreen();
                }
                return glib::Propagation::Stop;
            }
            if !playing {
                return glib::Propagation::Proceed;
            }
            if matches!(key, gdk::Key::F1 | gdk::Key::question) {
                help_panel.set_visible(true);
                video.set_cursor_from_name(None);
                return glib::Propagation::Stop;
            }
            if let Some(percent) = shortcuts::keypad_percent(key) {
                let duration = player.state().duration;
                if duration.is_finite() && duration > 0.0 {
                    let target = duration * f64::from(percent) / 100.0;
                    player.command(&["seek", &target.to_string(), "absolute+exact"]);
                    osd.show(
                        "media-seek-forward-symbolic",
                        &format!("{percent}% · {}", clock(target)),
                        None,
                    );
                }
                return glib::Propagation::Stop;
            }
            match key {
                gdk::Key::F12 => match player.capture_frame() {
                    Ok(path) => osd.show(
                        "camera-photo-symbolic",
                        &format!("{} {}", crate::i18n::text("Captura:"), path.display()),
                        None,
                    ),
                    Err(error) => osd.show("dialog-error-symbolic", &error, None),
                },
                gdk::Key::n | gdk::Key::N | gdk::Key::p | gdk::Key::P => {
                    let button = if matches!(key, gdk::Key::n | gdk::Key::N) {
                        &next_title
                    } else {
                        &previous_title
                    };
                    if button.is_sensitive() {
                        button.emit_clicked();
                    }
                }
                gdk::Key::a | gdk::Key::A | gdk::Key::s | gdk::Key::S => {
                    let is_audio = matches!(key, gdk::Key::a | gdk::Key::A);
                    let widget = if is_audio { &audio } else { &subtitles };
                    let count = widget.model().map_or(0, |m| m.n_items());
                    let icon = if is_audio {
                        "audio-speakers-symbolic"
                    } else {
                        "media-view-subtitles-symbolic"
                    };
                    if count <= 1 {
                        osd.show(
                            icon,
                            if is_audio {
                                "Sin pistas de audio"
                            } else {
                                "Sin pistas de subtítulos"
                            },
                            None,
                        );
                    } else {
                        let first = u32::from(is_audio);
                        let current = widget.selected();
                        let reverse = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                        let next = if reverse {
                            if current <= first || current >= count {
                                count - 1
                            } else {
                                current - 1
                            }
                        } else if current >= count - 1 {
                            first
                        } else {
                            current + 1
                        };
                        widget.set_selected(next);
                        if current == next {
                            let label = widget
                                .selected_item()
                                .and_downcast::<gtk::StringObject>()
                                .map(|s| s.string())
                                .unwrap_or_default();
                            osd.show(icon, &format!("Audio: {label}"), None);
                        }
                    }
                }
                gdk::Key::z | gdk::Key::Z | gdk::Key::x | gdk::Key::X => {
                    let state = player.state();
                    if state.loaded && !state.idle && !state.path.is_empty() {
                        let step = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                            1.0
                        } else {
                            0.1
                        };
                        let delta = if matches!(key, gdk::Key::z | gdk::Key::Z) {
                            -step
                        } else {
                            step
                        };
                        match preferences
                            .borrow_mut()
                            .adjust_subtitle_delay(&state.path, delta)
                        {
                            Ok(delay) => {
                                player.command(&["set", "sub-delay", &delay.to_string()]);
                                osd.show(
                                    "media-view-subtitles-symbolic",
                                    &format!("Retardo de subtítulos: {delay:+.1} s"),
                                    None,
                                );
                            }
                            Err(error) => osd.show("dialog-error-symbolic", &error, None),
                        }
                    }
                }
                gdk::Key::r | gdk::Key::R | gdk::Key::t | gdk::Key::T => {
                    let state = player.state();
                    if state.loaded && !state.idle && !state.path.is_empty() {
                        let current = 100.0 - player.subtitle_position();
                        let step = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                            5.0
                        } else {
                            1.0
                        };
                        let delta = if matches!(key, gdk::Key::r | gdk::Key::R) {
                            step
                        } else {
                            -step
                        };
                        let elevation = (current + delta).clamp(0.0, 50.0);
                        match preferences
                            .borrow_mut()
                            .remember_subtitle_elevation(&state.path, elevation)
                        {
                            Ok(()) => {
                                player.command(&[
                                    "set",
                                    "sub-pos",
                                    &(100.0 - elevation).to_string(),
                                ]);
                                osd.show(
                                    "media-view-subtitles-symbolic",
                                    &format!("Elevación de subtítulos: {elevation:.0}"),
                                    Some(elevation / 50.0),
                                );
                            }
                            Err(error) => osd.show("dialog-error-symbolic", &error, None),
                        }
                    }
                }
                gdk::Key::v | gdk::Key::V => {
                    let state = player.state();
                    if state.loaded && !state.idle && !state.path.is_empty() {
                        let result = preferences.borrow_mut().cycle_aspect(
                            &state.path,
                            modifiers.contains(gdk::ModifierType::SHIFT_MASK),
                        );
                        match result {
                            Ok(()) => {
                                let selected = preferences.borrow().for_title(&state.path);
                                player.command(&[
                                    "set",
                                    "video-aspect-override",
                                    selected.aspect_value(),
                                ]);
                                osd.show(
                                    "video-display-symbolic",
                                    &format!(
                                        "Relación de aspecto: {}",
                                        crate::i18n::text(selected.aspect_label())
                                    ),
                                    None,
                                );
                            }
                            Err(error) => osd.show("dialog-error-symbolic", &error, None),
                        }
                    }
                }
                gdk::Key::Escape => return_to_library(),
                gdk::Key::space | gdk::Key::k | gdk::Key::K => pause.emit_clicked(),
                gdk::Key::m | gdk::Key::M => {
                    let muted = !player.state().muted;
                    player.command(&["cycle", "mute"]);
                    osd.show(
                        if muted {
                            "audio-volume-muted-symbolic"
                        } else {
                            "audio-volume-high-symbolic"
                        },
                        if muted {
                            "Silenciado"
                        } else {
                            "Sonido activado"
                        },
                        Some(volume.value() / 100.0),
                    );
                }
                gdk::Key::j | gdk::Key::J => jump(-10),
                gdk::Key::l | gdk::Key::L => jump(10),
                gdk::Key::Left | gdk::Key::Right => {
                    let seconds = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
                        30
                    } else {
                        10
                    };
                    let delta = if key == gdk::Key::Left {
                        -seconds
                    } else {
                        seconds
                    };
                    jump(delta);
                }
                gdk::Key::Up => volume.set_value((volume.value() + 5.0).min(100.0)),
                gdk::Key::Down => volume.set_value((volume.value() - 5.0).max(0.0)),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    video.add_controller(keys.clone());
    main.connect_close_request(glib::clone!(
        #[weak]
        app,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_| {
            eprintln!("CIERRE solicitado en ventana principal");
            app.quit();
            glib::Propagation::Proceed
        }
    ));
    let last_tracks = Rc::new(RefCell::new(String::new()));
    let restored_generation = Rc::new(Cell::new(0_u64));
    glib::timeout_add_local(
        Duration::from_millis(200),
        glib::clone!(
            #[weak]
            main,
            #[strong]
            player,
            #[weak]
            status,
            #[weak]
            title,
            #[weak]
            seek,
            #[weak]
            pause,
            #[weak]
            time,
            #[weak]
            audio,
            #[weak]
            subtitles,
            #[weak]
            diagnostic,
            #[strong]
            syncing,
            #[strong]
            last_tracks,
            #[strong]
            restored_generation,
            #[strong]
            preferences,
            #[strong]
            osd,
            #[weak]
            volume_label,
            #[strong]
            metadata_title,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                if !main.is_visible() {
                    return glib::ControlFlow::Break;
                }
                let s = player.state();
                if s.loaded && restored_generation.get() != s.load_generation {
                    restored_generation.set(s.load_generation);
                    if let Some(memory) = preferences.borrow().remembered_tracks.get(&s.path) {
                        for (property, choice, tracks) in [
                            ("aid", &memory.audio, &s.audio),
                            ("sid", &memory.subtitles, &s.subtitles),
                        ] {
                            if let Some(id) = choice.as_ref().and_then(|c| c.resolve(tracks)) {
                                player.command(&["set", property, id]);
                            }
                        }
                    }
                }
                if osd.revealer.reveals_child() && osd.text.text().starts_with(['+', '-']) {
                    let delta = osd
                        .text
                        .text()
                        .split('·')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    osd.text.set_text(&crate::i18n::text(&format!(
                        "{delta} · {}",
                        clock(s.position)
                    )));
                }
                volume_label.set_icon_name(Some(if s.muted {
                    "audio-volume-muted-symbolic"
                } else {
                    "audio-volume-high-symbolic"
                }));
                volume_label.set_tooltip_text(Some(&crate::i18n::text(if s.muted {
                    "Silenciado (M)"
                } else {
                    "Volumen"
                })));
                let name = metadata_title.borrow();
                title.set_title(&crate::i18n::text(if !name.is_empty() {
                    &name
                } else if s.title.is_empty() {
                    "Reproductor"
                } else {
                    &s.title
                }));
                status.set_text(&crate::i18n::text(if !s.error.is_empty() {
                    &s.error
                } else if s.idle {
                    "Seleccioná un título o abrí un archivo"
                } else {
                    &s.title
                }));
                seek.set_sensitive(s.duration > 0.0);
                seek.set_range(0.0, s.duration.max(1.0));
                seek.set_value(s.position);
                pause.set_sensitive(!s.idle);
                pause.set_icon_name(if s.paused || s.eof || s.idle {
                    "media-playback-start-symbolic"
                } else {
                    "media-playback-pause-symbolic"
                });
                pause.update_property(&[gtk::accessible::Property::Label(&crate::i18n::text(
                    if s.paused || s.eof || s.idle {
                        "Reproducir"
                    } else {
                        "Pausar"
                    },
                ))]);
                time.set_text(&crate::i18n::text(&format!(
                    "{} / {}",
                    clock(s.position),
                    clock(s.duration)
                )));
                diagnostic.set_text(&crate::i18n::text(&if !s.error.is_empty() {
                    s.error.clone()
                } else if s.idle {
                    "Esperando video".into()
                } else {
                    format!(
                        "{} · Fotogramas perdidos: {}",
                        if s.hwdec.is_empty() || s.hwdec == "no" {
                            "Decodificación por CPU".into()
                        } else {
                            format!("Decodificación GPU: {}", s.hwdec)
                        },
                        s.dropped
                    )
                }));
                syncing.set(true);
                let signature = format!("{:?}{:?}", s.audio, s.subtitles);
                if *last_tracks.borrow() != signature {
                    let a = crate::i18n::strings(&["Sin audio"]);
                    let sub = crate::i18n::strings(&["Desactivados"]);
                    for track in &s.audio {
                        a.append(&crate::i18n::text(&track.detail));
                    }
                    for track in &s.subtitles {
                        sub.append(&crate::i18n::text(&track.detail));
                    }
                    audio.set_model(Some(&a));
                    subtitles.set_model(Some(&sub));
                    *last_tracks.borrow_mut() = signature;
                }
                audio.set_selected(
                    s.audio
                        .iter()
                        .position(|t| t.id == s.aid)
                        .map_or(0, |i| i as u32 + 1),
                );
                subtitles.set_selected(
                    s.subtitles
                        .iter()
                        .position(|t| t.id == s.sid)
                        .map_or(0, |i| i as u32 + 1),
                );
                syncing.set(false);
                glib::ControlFlow::Continue
            }
        ),
    );
    app.connect_shutdown(glib::clone!(
        #[strong]
        area,
        #[strong]
        render,
        #[strong]
        player,
        #[strong]
        progress,
        move |_| {
            progress.borrow_mut().checkpoint(&player.state());
            if area.is_realized() {
                area.make_current();
            }
            render.borrow_mut().take();
            eprintln!("SHUTDOWN: cerrando motor");
            player.shutdown();
            eprintln!("SHUTDOWN: completado");
        }
    ));
    if std::env::var_os("PROJEKTOR_LIBRARY_TEST").is_some() {
        glib::timeout_add_local(
            Duration::from_millis(250),
            glib::clone!(
                #[strong]
                player,
                #[strong]
                metadata_title,
                #[strong]
                title,
                move || {
                    let state = player.state();
                    if state.path.contains("12 Monkeys") && state.position > 0.3 {
                        assert!(!metadata_title.borrow().is_empty());
                        assert_eq!(title.title().as_str(), metadata_title.borrow().as_str());
                        eprintln!("METADATA_TITLE_OK: {}", title.title());
                        eprintln!(
                            "REAL_VIDEO_OK: posición={} decodificador={}",
                            state.position, state.hwdec
                        );
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    main.present();
    if std::env::var("PROJEKTOR_LAYOUT_PREVIEW").as_deref() == Ok("maximized") {
        glib::timeout_add_local_once(
            Duration::from_secs(3),
            glib::clone!(
                #[weak]
                main,
                move || main.maximize()
            ),
        );
    }
    if std::env::var_os("PROJEKTOR_SHORTCUTS_PREVIEW").is_some() {
        views.set_visible_child_name("player");
        help_panel.set_visible(true);
    }
    if std::env::var_os("PROJEKTOR_PROFILES_PREVIEW").is_some() {
        profiles::present(&main, &player);
    }
    if std::env::var_os("PROJEKTOR_SETTINGS_PREVIEW").is_some() {
        open_settings();
    }
    if std::env::var_os("PROJEKTOR_OSD_LANGUAGE_TEST").is_some() {
        for (choice, expected) in [
            (2, "Audio: 1 · Unknown language · AAC · Default"),
            (3, "Áudio: 1 · Idioma desconhecido · AAC · Padrão"),
            (1, "Audio: 1 · Sin idioma · AAC · Por defecto"),
        ] {
            crate::i18n::apply_language(choice);
            osd.show(
                "audio-speakers-symbolic",
                "Audio: 1 · Sin idioma · AAC · Por defecto",
                None,
            );
            assert_eq!(osd.text.text(), expected);
            assert!(osd.revealer.reveals_child());
        }
        osd.hide();
        eprintln!("OSD_LANGUAGE_PASS: etiqueta real del OSD en los tres idiomas");
        glib::timeout_add_local_once(
            Duration::from_secs(1),
            glib::clone!(
                #[weak]
                app,
                move || app.quit()
            ),
        );
    }
    if let Ok(path) = std::env::var("PROJEKTOR_CAPTURE") {
        glib::timeout_add_local_once(
            Duration::from_secs(8),
            glib::clone!(
                #[weak]
                main,
                move || {
                    let target: gtk::Widget = main
                        .visible_dialog()
                        .map(|dialog| dialog.upcast())
                        .unwrap_or_else(|| main.clone().upcast());
                    let paintable = gtk::WidgetPaintable::new(Some(&target));
                    target.queue_draw();
                    glib::timeout_add_local_once(Duration::from_millis(300), move || {
                        eprintln!(
                            "CAPTURA tamaño={}x{} mapped={}",
                            main.width(),
                            main.height(),
                            main.is_mapped()
                        );
                        let snapshot = gtk::Snapshot::new();
                        paintable.snapshot(
                            &snapshot,
                            target.width() as f64,
                            target.height() as f64,
                        );
                        if let Some(node) = snapshot.to_node()
                            && let Some(renderer) = main.renderer()
                        {
                            let texture = renderer.render_texture(&node, None);
                            if let Err(e) = texture.save_to_png(&path) {
                                eprintln!("CAPTURA error: {e}");
                            } else {
                                eprintln!("CAPTURA guardada: {path}");
                            }
                        }
                    });
                }
            ),
        );
    }
    if let Some(path) = std::env::args().nth(1) {
        load(path);
    }
    if let Ok(mode) = std::env::var("PROJEKTOR_AV_MEMORY_TEST") {
        let first = std::env::args().nth(1).unwrap();
        let second = std::env::var("PROJEKTOR_AV_MEMORY_SECOND").unwrap();
        let stage = Cell::new(0);
        glib::timeout_add_local(
            Duration::from_millis(500),
            glib::clone!(
                #[strong]
                player,
                #[strong]
                start_media,
                #[weak]
                app,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let state = player.state();
                    let expected = if stage.get() == 0 { &first } else { &second };
                    if !state.loaded || state.path != *expected || state.position < 1.0 {
                        return glib::ControlFlow::Continue;
                    }
                    if stage.get() == 0 {
                        if mode == "seed" {
                            profiles::select(&player, "video", Some("Cine")).unwrap();
                            profiles::select(&player, "audio", Some("Voces")).unwrap();
                        }
                        assert_eq!(player.profile_name("video"), "Cine");
                        assert_eq!(player.profile_name("audio"), "Voces");
                        eprintln!("AV_MEMORY_TEST {mode}: title A Cine/Voces");
                        stage.set(1);
                        start_media(second.clone(), 0.0, String::new());
                    } else {
                        assert_eq!(player.profile_name("video"), "");
                        assert_eq!(player.profile_name("audio"), "");
                        if mode == "seed" {
                            profiles::select(&player, "video", None).unwrap();
                            profiles::select(&player, "audio", None).unwrap();
                        }
                        eprintln!("AV_MEMORY_TEST {mode}: title B no profiles; PASS");
                        app.quit();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    if std::env::var_os("PROJEKTOR_AV_PLAYBACK_TEST").is_some() {
        let stage = std::cell::Cell::new(0);
        let last_position = std::cell::Cell::new(0.0);
        glib::timeout_add_local(
            Duration::from_millis(500),
            glib::clone!(
                #[strong]
                player,
                #[weak]
                app,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let state = player.state();
                    if !state.loaded || state.position - last_position.get() < 1.0 {
                        return glib::ControlFlow::Continue;
                    }
                    assert!(!state.paused);
                    match stage.get() {
                        0 => {
                            for (kind, key, value) in [
                                ("video", "brightness", "20"),
                                ("audio", "af", "lavfi=[loudnorm]"),
                            ] {
                                let p = profiles::Profile {
                                    name: "QA".into(),
                                    kind: kind.into(),
                                    options: [(key.into(), value.into())].into(),
                                };
                                player.apply_av_profile(kind, Some(&p)).unwrap();
                            }
                            eprintln!("AV_PLAYBACK_TEST applied at {}", state.position);
                        }
                        1 => {
                            player.apply_av_profile("video", None).unwrap();
                            player.apply_av_profile("audio", None).unwrap();
                            eprintln!("AV_PLAYBACK_TEST restored at {}", state.position);
                        }
                        _ => {
                            eprintln!("AV_PLAYBACK_TEST PASS at {}", state.position);
                            app.quit();
                            return glib::ControlFlow::Break;
                        }
                    }
                    last_position.set(state.position);
                    stage.set(stage.get() + 1);
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    if let Ok(mode) = std::env::var("PROJEKTOR_PROGRESS_TEST") {
        if mode == "seed" {
            glib::timeout_add_local_once(
                Duration::from_secs(2),
                glib::clone!(
                    #[strong]
                    player,
                    move || {
                        player.command(&["seek", "12", "absolute+exact"]);
                        player.command(&["set", "pause", "yes"]);
                    }
                ),
            );
        }
        glib::timeout_add_local_once(
            Duration::from_secs(if mode == "preview" { 12 } else { 4 }),
            glib::clone!(
                #[strong]
                player,
                #[weak]
                main,
                move || {
                    let s = player.state();
                    match mode.as_str() {
                        "seed" => assert!((s.position - 12.0).abs() < 0.5),
                        "resume" | "preview" => assert!(s.position >= 12.0 && s.position < 19.0),
                        _ => panic!("Modo de prueba desconocido"),
                    }
                    eprintln!("PROGRESS_TEST PASS: {mode} posición={}", s.position);
                    main.close();
                }
            ),
        );
    } else if test_mode {
        self_test(
            &player,
            &render,
            &load,
            &video,
            &main,
            TestControls {
                pause,
                seek,
                audio,
                subtitles,
                keys,
                volume,
                area,
                hud: controls,
                osd,
                video_click,
                header,
                motion,
                leave,
                views,
            },
        );
    }
}

#[derive(Clone)]
struct TestControls {
    pause: gtk::Button,
    seek: gtk::Scale,
    audio: gtk::DropDown,
    subtitles: gtk::DropDown,
    keys: gtk::EventControllerKey,
    volume: gtk::Scale,
    area: gtk::GLArea,
    hud: gtk::Box,
    osd: Osd,
    video_click: gtk::GestureClick,
    header: adw::HeaderBar,
    motion: gtk::EventControllerMotion,
    leave: gtk::Button,
    views: gtk::Stack,
}

fn self_test(
    player: &Rc<mpv::Player>,
    render: &Rc<RefCell<Option<mpv::Renderer>>>,
    load: &Rc<dyn Fn(String)>,
    video: &adw::ApplicationWindow,
    main: &adw::ApplicationWindow,
    controls: TestControls,
) {
    // La prueba emite movimientos propios; el mouse del escritorio no altera sus tiempos.
    controls
        .motion
        .set_propagation_phase(gtk::PropagationPhase::None);
    let app = main.application().unwrap();
    let step = Rc::new(Cell::new(0));
    let paused_at = Rc::new(Cell::new(0.0));
    glib::timeout_add_local(
        Duration::from_secs(2),
        glib::clone!(
            #[weak]
            app,
            #[strong]
            player,
            #[strong]
            render,
            #[strong]
            load,
            #[strong]
            step,
            #[strong]
            controls,
            #[strong]
            paused_at,
            #[weak]
            video,
            #[weak]
            main,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let s = player.state();
                let n = step.get();
                if std::env::var_os("PROJEKTOR_TRACK_REOPEN_TEST").is_some() {
                    assert_eq!(s.aid, "2");
                    assert_eq!(s.sid, "no");
                    assert!(s.position > 0.2);
                    assert_eq!(controls.audio.selected(), 2);
                    assert_eq!(controls.subtitles.selected(), 0);
                    eprintln!(
                        "TRACK_REOPEN_TEST PASS: audio y subtítulos desactivados restaurados en proceso nuevo"
                    );
                    main.close();
                    return glib::ControlFlow::Break;
                }
                let passed = match n {
                    0 => {
                        s.position > 0.2
                            && render
                                .borrow()
                                .as_ref()
                                .is_some_and(|r| r.frames > 5 && r.sampled_color)
                            && main.is_visible()
                            && app.windows().len() == 1
                            && controls.views.visible_child_name().as_deref() == Some("player")
                            && s.audio.len() == 2
                            && s.subtitles.len() == 2
                    }
                    1 => {
                        paused_at.set(s.position);
                        s.paused
                    }
                    2 => (s.position - paused_at.get()).abs() < 0.1,
                    3 => s.aid == "2" && s.sid == "2" && s.paused,
                    4 => (s.position - 10.0).abs() < 0.5 && s.paused,
                    5 => s.position > 10.5 && !s.paused,
                    6 => {
                        s.path.ends_with("prueba-b.mkv")
                            && s.aid == "1"
                            && s.sid == "1"
                            && s.playlist_count == 1
                            && s.position < 5.0
                    }
                    7 => {
                        s.idle
                            && main.is_visible()
                            && app.windows().len() == 1
                            && controls.views.visible_child_name().as_deref() == Some("library")
                    }
                    8 => {
                        !s.idle
                            && controls.views.visible_child_name().as_deref() == Some("player")
                            && s.position > 0.2
                    }
                    9 => !s.error.is_empty(),
                    10 => s.error.is_empty() && !s.idle && s.position > 0.2,
                    11 => s.eof,
                    12 => !s.eof && !s.paused && s.position > 0.2 && s.position < 4.0,
                    13 => {
                        !controls.header.shows_end_title_buttons()
                            && video.is_fullscreen()
                            && controls.area.width() == video.width()
                            && controls.area.height() == video.height()
                    }
                    14 => !video.is_fullscreen(),
                    15 => s.paused && (s.position - 15.0).abs() < 0.5,
                    16 => s.paused && (s.position - 25.0).abs() < 0.5,
                    17 => s.paused && (s.position - 15.0).abs() < 0.5,
                    18 => s.paused && s.position < 0.5,
                    19 => s.position > 29.0 || s.eof,
                    20 => !controls.hud.is_visible() && !controls.header.is_visible(),
                    21 => {
                        !controls.hud.is_visible()
                            && controls.volume.value() == 65.0
                            && !controls.osd.revealer.reveals_child()
                    }
                    22 => controls.volume.value() == 60.0,
                    23 => !s.paused && s.position > 0.2,
                    24 => s.paused,
                    25 => s.paused && video.is_fullscreen(),
                    26 => s.paused && !video.is_fullscreen(),
                    27 => !s.paused,
                    28 => s.muted,
                    29 => !s.muted && s.paused,
                    30 => s.paused && (s.position - paused_at.get() - 10.0).abs() < 0.5,
                    31 => s.paused && (s.position - paused_at.get()).abs() < 0.5,
                    32 => {
                        s.aid == "1"
                            && controls.audio.selected() == 1
                            && controls
                                .osd
                                .text
                                .text()
                                .starts_with(&crate::i18n::text("Audio: 1"))
                    }
                    33 => {
                        s.aid == "2"
                            && controls.audio.selected() == 2
                            && controls
                                .osd
                                .text
                                .text()
                                .starts_with(&crate::i18n::text("Audio: 2"))
                    }
                    34 | 36 => {
                        s.sid == "no"
                            && controls.subtitles.selected() == 0
                            && controls
                                .osd
                                .text
                                .text()
                                .contains(&crate::i18n::text("Desactivado"))
                    }
                    35 => {
                        s.sid == "1"
                            && controls.subtitles.selected() == 1
                            && controls
                                .osd
                                .text
                                .text()
                                .starts_with(&crate::i18n::text("Subtítulos: 1"))
                    }
                    37 => {
                        s.sid == "2"
                            && controls.subtitles.selected() == 2
                            && controls
                                .osd
                                .text
                                .text()
                                .starts_with(&crate::i18n::text("Subtítulos: 2"))
                            && !controls.hud.is_visible()
                    }

                    38 => s.aid == "2" && s.sid == "no",
                    39 => s.aid == "2" && s.sid == "no" && s.position > 0.2,
                    _ => true,
                };
                eprintln!(
                    "SELF_TEST paso={n} resultado={} posicion={:.2} hwdec={} frames={} estado={s:?}",
                    if passed { "OK" } else { "FALLO" },
                    s.position,
                    s.hwdec,
                    render.borrow().as_ref().map_or(0, |r| r.frames)
                );
                if !passed {
                    eprintln!("SELF_TEST FAIL");
                    app.quit();
                    return glib::ControlFlow::Break;
                }
                let key = |key: gdk::Key, modifiers: gdk::ModifierType| {
                    controls
                        .keys
                        .emit_by_name::<bool>("key-pressed", &[&key, &0_u32, &modifiers]);
                };
                let plain = gdk::ModifierType::empty();
                match n {
                    0 => controls.pause.emit_clicked(),
                    2 => {
                        controls.audio.set_selected(2);
                        controls.subtitles.set_selected(2);
                    }
                    // El cambio de audio reinicia el decodificador; se confirma antes de probar la búsqueda.
                    3 => {
                        controls.seek.emit_by_name::<bool>(
                            "change-value",
                            &[&gtk::ScrollType::Jump, &10.0_f64],
                        );
                    }
                    4 => controls.pause.emit_clicked(),
                    5 => load(std::env::var("PROJEKTOR_TEST_SECOND").unwrap()),
                    6 => controls.leave.emit_clicked(),
                    7 => load(std::env::var("PROJEKTOR_TEST_SECOND").unwrap()),
                    8 => load("/archivo-inexistente-projektor.mkv".into()),
                    9 => load(std::env::var("PROJEKTOR_TEST_SECOND").unwrap()),
                    10 => {
                        controls.seek.emit_by_name::<bool>(
                            "change-value",
                            &[&gtk::ScrollType::Jump, &29.0_f64],
                        );
                    }
                    11 => controls.pause.emit_clicked(),
                    12 => key(gdk::Key::f, plain),
                    13 => key(gdk::Key::F11, plain),
                    14 => {
                        controls.pause.emit_clicked();
                        player.command(&["seek", "15", "absolute+exact"]);
                    }
                    15 => key(gdk::Key::Right, plain),
                    16 => key(gdk::Key::Left, plain),
                    17 => key(gdk::Key::Left, gdk::ModifierType::SHIFT_MASK),
                    18 => {
                        key(gdk::Key::Right, gdk::ModifierType::SHIFT_MASK);
                        controls
                            .motion
                            .emit_by_name::<()>("motion", &[&100.0_f64, &100.0_f64]);
                    }
                    19 => controls
                        .motion
                        .emit_by_name::<()>("motion", &[&100.0_f64, &100.0_f64]),
                    20 => {
                        key(gdk::Key::Up, plain);
                        assert!(controls.osd.revealer.reveals_child());
                        assert!(controls.osd.text.text().contains("65%"));
                        assert!(!controls.hud.is_visible());
                        if let Ok(path) = std::env::var("PROJEKTOR_OSD_CAPTURE") {
                            glib::timeout_add_local_once(
                                Duration::from_millis(300),
                                glib::clone!(
                                    #[weak]
                                    main,
                                    move || {
                                        let paintable = gtk::WidgetPaintable::new(Some(&main));
                                        let snapshot = gtk::Snapshot::new();
                                        paintable.snapshot(
                                            &snapshot,
                                            main.width() as f64,
                                            main.height() as f64,
                                        );
                                        if let Some(node) = snapshot.to_node() {
                                            main.renderer()
                                                .unwrap()
                                                .render_texture(&node, None)
                                                .save_to_png(&path)
                                                .unwrap();
                                        }
                                    }
                                ),
                            );
                        }
                    }
                    21 => key(gdk::Key::Down, plain),
                    22 => load(std::env::var("PROJEKTOR_TEST_SECOND").unwrap()),
                    23 => {
                        controls.audio.set_selected(2);
                        controls.subtitles.set_selected(2);
                        controls
                            .video_click
                            .emit_by_name::<()>("pressed", &[&1_i32, &100.0_f64, &100.0_f64]);
                    }
                    26 => controls
                        .video_click
                        .emit_by_name::<()>("pressed", &[&1_i32, &100.0_f64, &100.0_f64]),
                    24 | 25 => {
                        controls
                            .video_click
                            .emit_by_name::<()>("pressed", &[&1_i32, &100.0_f64, &100.0_f64]);
                        controls
                            .video_click
                            .emit_by_name::<()>("pressed", &[&2_i32, &100.0_f64, &100.0_f64]);
                    }
                    27 => key(gdk::Key::m, plain),
                    28 => {
                        key(gdk::Key::M, plain);
                        key(gdk::Key::k, plain);
                    }
                    29 => {
                        paused_at.set(s.position);
                        key(gdk::Key::l, plain);
                    }
                    30 => key(gdk::Key::j, plain),
                    31 => {
                        key(gdk::Key::a, plain);
                        assert!(controls.osd.revealer.reveals_child());
                    }
                    32 => key(gdk::Key::A, gdk::ModifierType::SHIFT_MASK),
                    33 | 34 => key(gdk::Key::s, plain),
                    35 | 36 => key(gdk::Key::S, gdk::ModifierType::SHIFT_MASK),
                    37 => controls.subtitles.set_selected(0),
                    38 => load(std::env::var("PROJEKTOR_TEST_SECOND").unwrap()),
                    39 => {
                        eprintln!("SELF_TEST PASS");
                        main.close();
                        return glib::ControlFlow::Break;
                    }
                    _ => (),
                }
                step.set(n + 1);
                glib::ControlFlow::Continue
            }
        ),
    );
}
