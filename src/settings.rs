use crate::mpv;
use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum TrackChoice {
    Disabled,
    Selected { id: String, label: String },
}
impl TrackChoice {
    pub fn resolve<'a>(&self, tracks: &'a [mpv::Track]) -> Option<&'a str> {
        match self {
            Self::Disabled => Some("no"),
            Self::Selected { id, label } => tracks
                .iter()
                .find(|t| &t.id == id && &t.label == label)
                .map(|t| t.id.as_str()),
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TrackChoices {
    pub audio: Option<TrackChoice>,
    pub subtitles: Option<TrackChoice>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub subtitle_font: String,
    pub subtitle_editor: String,
    pub subtitle_border: f64,
    pub subtitle_shadow: f64,
    pub titles: HashMap<String, Box<Settings>>,
    pub remembered_tracks: HashMap<String, TrackChoices>,
    pub volume: f64,
    pub audio_language: u32,
    pub subtitle_language: u32,
    pub subtitle_scale: f64,
    pub subtitle_position: f64,
    pub aspect_ratio: u32,
    pub subtitle_color: u32,
    pub theme: u32,
    pub title_language: u32,
    pub interface_language: u32,
    pub featured_interval: u32,
    pub autoplay_seconds: u32,
    pub help_transparency: u32,
    pub stats_transparency: u32,
    pub settings_transparency: u32,
    pub audio_delay: f64,
    pub subtitle_delay: f64,
    pub vintage_tv: bool,
    pub vintage_scanlines: u32,
    pub hardware: bool,
    pub override_ass: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            subtitle_font: "sans-serif".into(),
            subtitle_editor: "gaupol".into(),
            subtitle_border: 1.65,
            subtitle_shadow: 0.0,
            titles: HashMap::new(),
            remembered_tracks: HashMap::new(),
            volume: 60.0,
            audio_language: 0,
            subtitle_language: 1,
            subtitle_scale: 1.0,
            subtitle_position: 100.0,
            aspect_ratio: 0,
            subtitle_color: 0,
            theme: 0,
            title_language: 0,
            interface_language: 0,
            featured_interval: 20,
            autoplay_seconds: 10,
            help_transparency: 45,
            stats_transparency: 45,
            settings_transparency: 35,
            audio_delay: 0.0,
            subtitle_delay: 0.0,
            vintage_tv: false,
            vintage_scanlines: 0,
            hardware: true,
            override_ass: false,
        }
    }
}
impl Settings {
    fn valid(&self) -> bool {
        !self.subtitle_editor.trim().is_empty()
            && self.subtitle_editor.len() <= 4096
            && glib::shell_parse_argv(&self.subtitle_editor).is_ok()
            && !self.subtitle_font.is_empty()
            && self.subtitle_font.len() <= 256
            && !self.subtitle_font.chars().any(char::is_control)
            && (0.0..=6.0).contains(&self.subtitle_border)
            && (0.0..=6.0).contains(&self.subtitle_shadow)
            && self
                .titles
                .values()
                .all(|v| v.titles.is_empty() && v.valid())
            && (0.0..=100.0).contains(&self.volume)
            && self.audio_language < 3
            && self.subtitle_language < 3
            && (0.5..=2.5).contains(&self.subtitle_scale)
            && (50.0..=100.0).contains(&self.subtitle_position)
            && self.aspect_ratio < 5
            && self.subtitle_color < 3
            && self.theme < 9
            && self.title_language < 3
            && self.interface_language < 4
            && (5..=300).contains(&self.featured_interval)
            && (1..=120).contains(&self.autoplay_seconds)
            && self.help_transparency <= 100
            && self.stats_transparency <= 100
            && self.settings_transparency <= 100
            && (-10.0..=10.0).contains(&self.audio_delay)
            && (-10.0..=10.0).contains(&self.subtitle_delay)
    }
    pub fn for_title(&self, path: &str) -> Self {
        let mut result = self
            .titles
            .get(path)
            .map_or_else(|| self.clone(), |v| *v.clone());
        result.subtitle_editor = self.subtitle_editor.clone();
        result.theme = self.theme;
        result.title_language = self.title_language;
        result.interface_language = self.interface_language;
        result.featured_interval = self.featured_interval;
        result.autoplay_seconds = self.autoplay_seconds;
        result.help_transparency = self.help_transparency;
        result.stats_transparency = self.stats_transparency;
        result.settings_transparency = self.settings_transparency;
        result.volume = self.volume;
        result.hardware = self.hardware;
        result.titles.clear();
        result.remembered_tracks.clear();
        result
    }
    pub fn position_for_aspect(&self, path: &str, aspect: f64) -> f64 {
        let title = self.for_title(path);
        if !self.titles.contains_key(path) && (2.30..=2.40).contains(&aspect) {
            92.0
        } else {
            title.subtitle_position
        }
    }
    fn with_subtitle_elevation(&self, path: &str, elevation: f64) -> Result<Self, String> {
        if path.is_empty() || !elevation.is_finite() || !(0.0..=50.0).contains(&elevation) {
            return Err("Hay valores fuera de rango".into());
        }
        let mut next = self.clone();
        let mut title = self.for_title(path);
        title.subtitle_position = 100.0 - elevation;
        next.titles.insert(path.to_owned(), Box::new(title));
        Ok(next)
    }
    pub fn vintage_for(&self, path: &str, item: Option<&crate::library::Item>) -> (bool, u32) {
        let scoped = item.and_then(|i| self.titles.get(&i.vintage_scope()));
        scoped
            .or_else(|| self.titles.get(path))
            .map_or((false, 0), |s| (s.vintage_tv, s.vintage_scanlines))
    }
    pub fn adopt_vintage_series(&mut self, item: &crate::library::Item) -> Result<(), String> {
        let scope = item.vintage_scope();
        if item.kind != "Episode" || self.titles.contains_key(&scope) {
            return Ok(());
        }
        let Some(path) = item.local_path() else {
            return Ok(());
        };
        let Some(old) = self.titles.get(&path) else {
            return Ok(());
        };
        // Migra solo el aspecto del televisor; no comparte audio, subtítulos ni progreso.
        let title = Settings {
            vintage_tv: old.vintage_tv,
            vintage_scanlines: old.vintage_scanlines,
            ..Settings::default()
        };
        let mut next = self.clone();
        next.titles.insert(scope, Box::new(title));
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn remember_vintage_tv(&mut self, path: &str, enabled: bool) -> Result<(), String> {
        let mut next = self.clone();
        let mut title = self.for_title(path);
        title.vintage_tv = enabled;
        next.titles.insert(path.to_owned(), Box::new(title));
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn remember_vintage_scanlines(&mut self, path: &str, level: u32) -> Result<(), String> {
        let mut next = self.clone();
        let mut title = self.for_title(path);
        title.vintage_scanlines = level.min(2);
        next.titles.insert(path.to_owned(), Box::new(title));
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn remember_subtitle_elevation(
        &mut self,
        path: &str,
        elevation: f64,
    ) -> Result<(), String> {
        let next = self.with_subtitle_elevation(path, elevation)?;
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn adjust_subtitle_delay(&mut self, path: &str, delta: f64) -> Result<f64, String> {
        let mut next = self.clone();
        let mut title = self.for_title(path);
        title.subtitle_delay = (title.subtitle_delay + delta).clamp(-10.0, 10.0);
        let delay = title.subtitle_delay;
        next.titles.insert(path.to_owned(), Box::new(title));
        next.save()?;
        *self = next;
        Ok(delay)
    }
    pub fn aspect_value(&self) -> &'static str {
        ["no", "4:3", "16:9", "1.85:1", "2.35:1"][self.aspect_ratio.min(4) as usize]
    }
    pub fn aspect_label(&self) -> &'static str {
        ["Original", "4:3", "16:9", "1,85:1", "2,35:1"][self.aspect_ratio.min(4) as usize]
    }
    fn with_next_aspect(&self, path: &str, backwards: bool) -> Result<Self, String> {
        if path.is_empty() {
            return Err("Hay valores fuera de rango".into());
        }
        let mut next = self.clone();
        let mut title = self.for_title(path);
        title.aspect_ratio = (title.aspect_ratio + if backwards { 4 } else { 1 }) % 5;
        next.titles.insert(path.into(), Box::new(title));
        Ok(next)
    }
    pub fn cycle_aspect(&mut self, path: &str, backwards: bool) -> Result<(), String> {
        let next = self.with_next_aspect(path, backwards)?;
        next.save()?;
        *self = next;
        Ok(())
    }
    pub fn remember_track(
        &mut self,
        path: &str,
        property: &str,
        track: Option<&mpv::Track>,
    ) -> Result<(), String> {
        let choice = track.map_or(TrackChoice::Disabled, |t| TrackChoice::Selected {
            id: t.id.clone(),
            label: t.label.clone(),
        });
        let previous = self.remembered_tracks.get(path).cloned();
        let entry = self.remembered_tracks.entry(path.to_string()).or_default();
        let target = if property == "aid" {
            &mut entry.audio
        } else {
            &mut entry.subtitles
        };
        if target.as_ref() == Some(&choice) {
            return Ok(());
        }
        *target = Some(choice);
        if std::env::var_os("PROJEKTOR_SELF_TEST").is_some()
            && std::env::var_os("PROJEKTOR_TRACK_MEMORY_TEST").is_none()
        {
            return Ok(());
        }
        if let Err(error) = self.save() {
            if let Some(previous) = previous {
                self.remembered_tracks.insert(path.into(), previous);
            } else {
                self.remembered_tracks.remove(path);
            }
            return Err(error);
        }
        Ok(())
    }
    pub fn path() -> PathBuf {
        glib::user_config_dir().join("projektor/settings.json")
    }
    pub fn load() -> Self {
        match std::fs::read(Self::path()) {
            Ok(bytes) => match serde_json::from_slice::<Self>(&bytes) {
                Ok(value) if value.valid() => value,
                _ => {
                    eprintln!(
                        "Configuración inválida; se usan valores iniciales sin sobrescribir el archivo"
                    );
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }
    fn save(&self) -> Result<(), String> {
        if !self.valid() {
            return Err("Hay valores fuera de rango".into());
        }
        let path = Self::path();
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| glib::home_dir().join(".local/state"))
            .join("projektor");
        if path.exists() {
            let stamp = glib::DateTime::now_local()
                .unwrap()
                .format("%Y%m%d_%H%M%S_%f")
                .unwrap();
            let backup = state
                .join("backups")
                .join(format!("{stamp}_PROJEKTOR_PREFERENCIAS"));
            std::fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
            std::fs::copy(&path, backup.join("settings.json")).map_err(|e| e.to_string())?;
        }
        let temporary = path.with_extension("json.tmp");
        std::fs::write(
            &temporary,
            serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(temporary, &path).map_err(|e| e.to_string())?;
        let stamp = glib::DateTime::now_local()
            .unwrap()
            .format("%Y%m%d_%H%M%S_%f")
            .unwrap();
        let journal = state.join("changes");
        let _ = std::fs::create_dir_all(&journal);
        if let Err(error) = std::fs::write(
            journal.join(format!("{stamp}_PROJEKTOR_PREFERENCIAS.md")),
            format!(
                "# Preferencias de Projektor\n\nGuardadas desde la configuración de la aplicación en {}. Copia previa en BACKUPS si el archivo existía.\n",
                path.display()
            ),
        ) {
            eprintln!("No se pudo registrar el guardado: {error}");
        }
        Ok(())
    }
    pub fn apply(&self, player: &mpv::Player, css: &gtk::CssProvider) {
        let languages = ["", "es-419,es-MX,spa,es", "eng,en"];
        for (name, value) in [
            ("alang", languages[self.audio_language as usize].to_string()),
            (
                "slang",
                languages[self.subtitle_language as usize].to_string(),
            ),
            ("sub-font", self.subtitle_font.clone()),
            ("sub-outline-size", self.subtitle_border.to_string()),
            ("sub-outline-color", "#FF000000".into()),
            ("sub-shadow-offset", self.subtitle_shadow.to_string()),
            ("sub-back-color", "#80000000".into()),
            ("sub-scale", self.subtitle_scale.to_string()),
            ("sub-pos", self.subtitle_position.to_string()),
            ("video-aspect-override", self.aspect_value().to_string()),
            (
                "sub-color",
                ["#FFFFFFFF", "#FFFFFF00", "#FFFFE8C0"][self.subtitle_color as usize].to_string(),
            ),
            (
                "sub-ass-override",
                if self.override_ass { "force" } else { "scale" }.into(),
            ),
            ("audio-delay", self.audio_delay.to_string()),
            ("sub-delay", self.subtitle_delay.to_string()),
            (
                "hwdec",
                if self.hardware { "auto-safe" } else { "no" }.into(),
            ),
        ] {
            player.command(&["set", name, &value]);
        }
        let accent = [
            "#e50914", "#3584e4", "#c88800", "#2190a4", "#3a944a", "#ed5b00", "#d56199", "#9141ac",
            "#6f8396",
        ][self.theme as usize];
        let help_alpha = 1.0 - f64::from(self.help_transparency) / 100.0;
        let stats_alpha = 1.0 - f64::from(self.stats_transparency) / 100.0;
        let dialog_style = playback_dialog_css(self.settings_transparency as f64);
        css.load_from_string(&format!("{dialog_style} @define-color accent_bg_color {accent}; @define-color accent_color {accent}; .nav-tab:checked, .suggested-action, .suggested-action:hover, progressbar progress, scale trough highlight, .player-osd progressbar progress {{ background: {accent}; }} .player-osd image, .brand, .eyebrow {{ color: {accent}; }} .poster-card:hover {{ border-color: {accent}; }} .player-help {{ background: rgba(14,16,20,{help_alpha}); }} .playback-statistics {{ background: rgba(20,22,26,{stats_alpha}); }}"));
    }
}
// Todos los diálogos internos comparten el estilo solo mientras se muestra el reproductor.
fn playback_dialog_css(transparency: f64) -> String {
    let alpha = 1.0 - transparency / 100.0;
    format!(
        ".playback-active sheet {{ background: rgba(14,16,20,{alpha}); color: #f5f5f5; }}
         .playback-active sheet headerbar, .playback-active sheet toolbarview > .top-bar,
         .playback-active sheet preferencespage, .playback-active sheet textview,
         .playback-active sheet textview text {{ background: transparent; }}
         .playback-active sheet list.boxed-list {{ background: rgba(35,39,48,0.35); }}
         .playback-active dimming {{ background: transparent; }}"
    )
}

fn spin(
    group: &adw::PreferencesGroup,
    title: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(min, max, step);
    row.set_title(&crate::i18n::text(title));
    row.set_value(value);
    row.set_digits(if step < 1.0 { 2 } else { 0 });
    group.add(&row);
    row
}
fn combo(
    group: &adw::PreferencesGroup,
    title: &str,
    choices: &[&str],
    value: u32,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(crate::i18n::text(title))
        .model(&crate::i18n::strings(choices))
        .selected(value)
        .build();
    group.add(&row);
    row
}
fn expand_preferences_content(widget: &gtk::Widget) {
    // PreferencesPage limita su contenido con un Clamp interno; se conserva su adaptación a pantallas pequeñas.
    if let Some(clamp) = widget.downcast_ref::<adw::Clamp>() {
        clamp.set_maximum_size(960);
        clamp.set_tightening_threshold(960);
        return;
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        expand_preferences_content(&current);
        child = current.next_sibling();
    }
}

fn group(page: &adw::PreferencesPage, title: &str, description: &str) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::text(title))
        .description(crate::i18n::text(description))
        .build();
    page.add(&group);
    group
}
pub fn present(
    window: &adw::ApplicationWindow,
    saved: &Rc<RefCell<Settings>>,
    player: &Rc<mpv::Player>,
    css: &gtk::CssProvider,
    current: Option<(String, String)>,
) {
    if std::env::var_os("PROJEKTOR_TITLE_TEST").is_some() {
        present_scope(
            window,
            saved,
            player,
            css,
            Some(("/prueba/pelicula.mkv".into(), "Película de prueba".into())),
            true,
        );
    } else {
        present_scope(window, saved, player, css, current, false);
    }
}
fn present_scope(
    window: &adw::ApplicationWindow,
    saved: &Rc<RefCell<Settings>>,
    player: &Rc<mpv::Player>,
    css: &gtk::CssProvider,
    current: Option<(String, String)>,
    local: bool,
) {
    let value = if local {
        saved.borrow().for_title(&current.as_ref().unwrap().0)
    } else {
        saved.borrow().clone()
    };
    let dialog = adw::PreferencesDialog::builder()
        .title(crate::i18n::text("Configuración"))
        .content_width(1040)
        .content_height(900)
        .build();
    let general = adw::PreferencesPage::builder()
        .title(crate::i18n::text("General"))
        .icon_name("preferences-system-symbolic")
        .build();
    let advanced = adw::PreferencesPage::builder()
        .title(crate::i18n::text("Avanzadas"))
        .icon_name("applications-engineering-symbolic")
        .build();
    dialog.add(&general);
    let home_page = crate::home_layout::page();
    dialog.add(&home_page);
    let libraries = crate::catalog::page();
    dialog.add(&libraries);
    let subtitle_page = adw::PreferencesPage::builder()
        .title(crate::i18n::text("Subtítulos"))
        .icon_name("media-view-subtitles-symbolic")
        .build();
    dialog.add(&subtitle_page);
    dialog.add(&advanced);
    let profiles_page = crate::profiles::page(player);
    dialog.add(&profiles_page);
    for page in [
        &general,
        &home_page,
        &libraries,
        &subtitle_page,
        &advanced,
        &profiles_page,
    ] {
        expand_preferences_content(page.upcast_ref());
    }
    let scope = group(
        &general,
        if local {
            "Solo este título"
        } else {
            "Preferencias generales"
        },
        &current.as_ref().map_or(
            "Abrí una película para guardar opciones específicas de ese título.".to_string(),
            |(_, name)| {
                format!(
                    "Título actual: {name}. Cambiar de ámbito descarta el formulario sin guardar."
                )
            },
        ),
    );
    if current.is_some() {
        let toggle = gtk::Button::with_label(&crate::i18n::text(if local {
            "Editar preferencias generales"
        } else {
            "Editar solo este título"
        }));
        scope.add(&toggle);
        toggle.connect_clicked(glib::clone!(
            #[weak]
            dialog,
            #[weak]
            window,
            #[strong]
            saved,
            #[strong]
            player,
            #[strong]
            css,
            #[strong]
            current,
            move |_| {
                dialog.close();
                present_scope(&window, &saved, &player, &css, current.clone(), !local);
            }
        ));
    }
    if local {
        dialog.set_title(&crate::i18n::text(&format!(
            "Configuración · {}",
            current.as_ref().unwrap().1
        )));
        let inherit =
            gtk::Button::with_label(&crate::i18n::text("Volver a usar los valores generales"));
        scope.add(&inherit);
        let inherit_status = gtk::Label::new(None);
        inherit_status.set_wrap(true);
        scope.add(&inherit_status);
        inherit.connect_clicked(glib::clone!(
            #[weak]
            dialog,
            #[weak]
            window,
            #[strong]
            saved,
            #[strong]
            player,
            #[strong]
            css,
            #[strong]
            current,
            #[weak]
            inherit_status,
            move |_| {
                let mut next = saved.borrow().clone();
                next.titles.remove(&current.as_ref().unwrap().0);
                match next.save() {
                    Ok(()) => {
                        next.for_title(&current.as_ref().unwrap().0)
                            .apply(&player, &css);
                        *saved.borrow_mut() = next;
                        dialog.close();
                        present_scope(&window, &saved, &player, &css, current.clone(), true);
                    }
                    Err(e) => inherit_status.set_text(&crate::i18n::text(&format!(
                        "No se pudo quitar la excepción: {e}"
                    ))),
                }
            }
        ));
    }
    let appearance = group(
        &general,
        "Apariencia",
        "Personalizá la apariencia de Projektor.",
    );
    let theme = combo(
        &appearance,
        "Tema",
        &[
            "Rojo",
            "Azul",
            "Ámbar",
            "Verde azulado",
            "Verde",
            "Naranja",
            "Rosa",
            "Violeta",
            "Gris",
        ],
        value.theme,
    );
    theme.set_visible(false);
    let accent_row = adw::ActionRow::builder()
        .title(crate::i18n::text("Color de resaltado"))
        .build();
    let swatches = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    swatches.set_valign(gtk::Align::Center);
    let mut first: Option<gtk::ToggleButton> = None;
    for (index, name, color) in [
        (1, "Azul", "#3584e4"),
        (3, "Verde azulado", "#2190a4"),
        (4, "Verde", "#3a944a"),
        (2, "Ámbar", "#c88800"),
        (5, "Naranja", "#ed5b00"),
        (0, "Rojo", "#e50914"),
        (6, "Rosa", "#d56199"),
        (7, "Violeta", "#9141ac"),
        (8, "Gris", "#6f8396"),
    ] {
        let button = gtk::ToggleButton::new();
        button.add_css_class("accent-swatch");
        button.set_tooltip_text(Some(&crate::i18n::text(name)));
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!("button.accent-swatch {{ background: {color}; min-width: 24px; min-height: 24px; padding: 0; border-radius: 50%; border: 3px solid transparent; background-clip: padding-box; box-shadow: none; }} button.accent-swatch:checked {{ outline: 2px solid {color}; outline-offset: 1px; }}"));
        #[allow(deprecated)]
        button
            .style_context()
            .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        if let Some(first) = &first {
            button.set_group(Some(first));
        } else {
            first = Some(button.clone());
        }
        button.set_active(value.theme == index);
        button.connect_toggled(glib::clone!(
            #[weak]
            theme,
            move |b| {
                if b.is_active() {
                    theme.set_selected(index);
                }
            }
        ));
        theme.connect_selected_notify(glib::clone!(
            #[weak]
            button,
            move |model| {
                button.set_active(model.selected() == index);
            }
        ));
        swatches.append(&button);
    }
    accent_row.add_suffix(&swatches);
    appearance.add(&accent_row);
    let help_transparency = spin(
        &appearance,
        "Transparencia del fondo de la ayuda (%)",
        f64::from(value.help_transparency),
        0.0,
        100.0,
        5.0,
    );
    help_transparency.set_subtitle(&crate::i18n::text(
        "0 %: opaco. 100 %: transparente. Vista previa inmediata; guardá para conservar el cambio.",
    ));
    help_transparency.set_sensitive(!local);
    let stats_transparency = spin(
        &appearance,
        "Transparencia del fondo de estadísticas (Ctrl + I) (%)",
        f64::from(value.stats_transparency),
        0.0,
        100.0,
        5.0,
    );
    stats_transparency.set_subtitle(&crate::i18n::text(
        "Independiente de la ayuda. Vista previa inmediata; guardá para conservar el cambio.",
    ));
    stats_transparency.set_sensitive(!local);
    let settings_transparency = spin(
        &appearance,
        "Transparencia de los diálogos sobre el video (%)",
        f64::from(value.settings_transparency),
        0.0,
        100.0,
        5.0,
    );
    settings_transparency.set_subtitle(&crate::i18n::text(
        "Configuración, perfiles y otros diálogos del reproductor. Vista previa inmediata; guardá para conservar el cambio. En la biblioteca permanecen opacos.",
    ));
    settings_transparency.set_sensitive(!local);
    let preview_css = gtk::CssProvider::new();
    let display = gtk::prelude::WidgetExt::display(window);
    gtk::style_context_add_provider_for_display(
        &display,
        &preview_css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
    );
    let update_preview: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        help_transparency,
        #[weak]
        stats_transparency,
        #[weak]
        settings_transparency,
        #[strong]
        preview_css,
        move || {
            let help_alpha = 1.0 - help_transparency.value() / 100.0;
            let stats_alpha = 1.0 - stats_transparency.value() / 100.0;
            let dialog_style = playback_dialog_css(settings_transparency.value());
            preview_css.load_from_string(&format!(
                "{dialog_style} .player-help {{ background: rgba(14,16,20,{help_alpha}); }} .playback-statistics {{ background: rgba(20,22,26,{stats_alpha}); }} .transparency-demo {{ background: linear-gradient(120deg, #385b75, #a17858, #486d5b); border-radius: 10px; padding: 14px; }}"
            ));
        }
    ));
    for row in [
        &help_transparency,
        &stats_transparency,
        &settings_transparency,
    ] {
        row.connect_value_notify(glib::clone!(
            #[strong]
            update_preview,
            move |_| update_preview()
        ));
    }
    update_preview();
    // Al cerrar, se retira solo la previsualización; queda el CSS de las preferencias guardadas.
    dialog.connect_closed(move |_| {
        gtk::style_context_remove_provider_for_display(&display, &preview_css);
    });
    let previews = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    for (class, title, sample) in [
        ("player-help", "Atajos del reproductor", "Espacio / K"),
        (
            "playback-statistics",
            "Estadísticas de reproducción",
            "1920 × 1080 · 24 FPS",
        ),
    ] {
        let backdrop = gtk::Box::new(gtk::Orientation::Vertical, 0);
        backdrop.add_css_class("transparency-demo");
        backdrop.set_hexpand(true);
        let sample_panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        sample_panel.add_css_class(class);
        let title = gtk::Label::new(Some(&crate::i18n::text(title)));
        title.add_css_class("heading");
        title.set_wrap(true);
        sample_panel.append(&title);
        sample_panel.append(&gtk::Label::new(Some(&crate::i18n::text(sample))));
        if class == "playback-statistics" {
            let bar = gtk::ProgressBar::new();
            bar.set_fraction(0.65);
            sample_panel.append(&bar);
        }
        backdrop.append(&sample_panel);
        previews.append(&backdrop);
    }
    appearance.add(&previews);

    let interface_language = combo(
        &appearance,
        "Idioma de la interfaz",
        &[
            "Automático (según el sistema)",
            "Español",
            "English",
            "Português (Brasil)",
        ],
        value.interface_language,
    );
    interface_language.set_subtitle(&crate::i18n::text("Cambia menús, botones y mensajes al guardar. Las nuevas descargas de metadatos también usan este idioma."));
    let title_language = combo(
        &appearance,
        "Idioma de los títulos",
        &["Inglés", "Idioma de los metadatos", "Idioma original"],
        value.title_language,
    );
    title_language.set_subtitle(&crate::i18n::text(
        "Solo cambia los nombres de películas y series; no cambia el idioma de la interfaz.",
    ));
    title_language.set_sensitive(!local);
    let featured_interval = spin(
        &appearance,
        "Cambiar el destacado cada (segundos)",
        f64::from(value.featured_interval),
        5.0,
        300.0,
        5.0,
    );
    featured_interval.set_subtitle(&crate::i18n::text(
        "De 5 segundos a 5 minutos. Se pausa mientras el mouse o el foco están sobre el destacado.",
    ));

    let autoplay_group = group(
        &general,
        "Reproducción automática",
        "Cuenta regresiva antes del siguiente título, en la PC y en Chromecast.",
    );
    let autoplay_seconds = spin(
        &autoplay_group,
        "Cuenta regresiva (segundos)",
        f64::from(value.autoplay_seconds),
        1.0,
        120.0,
        1.0,
    );
    autoplay_seconds.set_sensitive(!local);

    let audio = group(
        &general,
        "Audio",
        "Volumen inicial e idioma preferido para los próximos videos. El volumen de la película actual se conserva.",
    );
    let volume = spin(&audio, "Volumen al iniciar", value.volume, 0.0, 100.0, 5.0);
    let alang = combo(
        &audio,
        "Idioma preferido",
        &["Predeterminado del archivo", "Español", "Inglés"],
        value.audio_language,
    );
    appearance.set_sensitive(!local);
    volume.set_sensitive(!local);
    let editor_group = group(
        &subtitle_page,
        "Editor externo",
        "Programa para editar el archivo de subtítulos seleccionado. Se recarga automáticamente al guardar.",
    );
    let subtitle_editor = adw::EntryRow::builder()
        .title(crate::i18n::text("Comando del editor de subtítulos"))
        .text(&value.subtitle_editor)
        .build();
    editor_group.add(&subtitle_editor);
    editor_group.set_sensitive(!local);
    let preview_group = group(
        &subtitle_page,
        "Vista previa",
        "Vista aproximada antes de guardar. El aspecto final puede variar; los subtítulos en imagen conservan su apariencia.",
    );
    preview_group.set_title(&crate::i18n::text(&if local {
        format!("Vista previa · {}", current.as_ref().unwrap().1)
    } else {
        "Vista previa · Preferencias generales".into()
    }));
    let preview = gtk::DrawingArea::builder()
        .content_height(140)
        .hexpand(true)
        .build();
    preview_group.add(&preview);
    let subtitles = group(
        &subtitle_page,
        "Subtítulos",
        "Tamaño y posición se aplican al guardar. El color afecta a subtítulos de texto; los subtítulos en imagen conservan su apariencia.",
    );
    let mut families: Vec<String> = window
        .pango_context()
        .list_families()
        .iter()
        .map(|f| f.name().to_string())
        .collect();
    families.push("sans-serif".into());
    families.push(value.subtitle_font.clone());
    families.sort();
    families.dedup();
    let font_index = families
        .iter()
        .position(|f| f == &value.subtitle_font)
        .unwrap() as u32;
    let font_choices: Vec<&str> = families.iter().map(String::as_str).collect();
    let font = combo(&subtitles, "Tipo de letra", &font_choices, font_index);
    let border = spin(
        &subtitles,
        "Borde negro",
        value.subtitle_border,
        0.0,
        6.0,
        0.25,
    );
    let shadow = spin(&subtitles, "Sombra", value.subtitle_shadow, 0.0, 6.0, 0.25);
    let slang = combo(
        &subtitles,
        "Idioma preferido",
        &["Predeterminado del archivo", "Español", "Inglés"],
        value.subtitle_language,
    );
    let scale = spin(
        &subtitles,
        "Tamaño (1 = original)",
        value.subtitle_scale,
        0.5,
        2.5,
        0.1,
    );
    let position = spin(
        &subtitles,
        "Elevación (0 = abajo)",
        100.0 - value.subtitle_position,
        0.0,
        50.0,
        1.0,
    );
    position.set_subtitle(&crate::i18n::text("Aumentá el valor para subir los subtítulos. En Chromecast se aplica al iniciar la transmisión."));
    let color = combo(
        &subtitles,
        "Color del texto",
        &["Blanco", "Amarillo", "Marfil"],
        value.subtitle_color,
    );
    let draft = Rc::new(RefCell::new(value.clone()));
    let update_preview: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        draft,
        #[weak]
        preview,
        #[weak]
        font,
        #[weak]
        border,
        #[weak]
        shadow,
        #[weak]
        scale,
        #[weak]
        color,
        #[weak]
        position,
        move || {
            let mut d = draft.borrow_mut();
            d.subtitle_font = font
                .selected_item()
                .and_downcast::<gtk::StringObject>()
                .unwrap()
                .string()
                .to_string();
            d.subtitle_border = border.value();
            d.subtitle_shadow = shadow.value();
            d.subtitle_scale = scale.value();
            d.subtitle_color = color.selected();
            d.subtitle_position = 100.0 - position.value();
            preview.queue_draw();
        }
    ));
    for row in [&font, &color] {
        row.connect_selected_notify(glib::clone!(
            #[strong]
            update_preview,
            move |_| update_preview()
        ));
    }
    for row in [&border, &shadow, &scale, &position] {
        row.connect_value_notify(glib::clone!(
            #[strong]
            update_preview,
            move |_| update_preview()
        ));
    }
    preview.set_draw_func(glib::clone!(
        #[strong]
        draft,
        move |_, cr, width, height| {
            let d = draft.borrow();
            let gradient = gtk::cairo::LinearGradient::new(0.0, 0.0, width as f64, height as f64);
            gradient.add_color_stop_rgb(0.0, 0.06, 0.09, 0.14);
            gradient.add_color_stop_rgb(1.0, 0.35, 0.40, 0.45);
            let _ = cr.set_source(&gradient);
            let _ = cr.paint();
            cr.select_font_face(
                &d.subtitle_font,
                gtk::cairo::FontSlant::Normal,
                gtk::cairo::FontWeight::Normal,
            );
            let translated = crate::i18n::text("Así se verán tus subtítulos");
            let text = translated.as_str();
            cr.set_font_size(22.0 * d.subtitle_scale);
            if let Ok(ext) = cr.text_extents(text) {
                let fit = ((width as f64 - 24.0) / ext.width()).min(1.0);
                cr.set_font_size(22.0 * d.subtitle_scale * fit);
            }
            if let Ok(ext) = cr.text_extents(text) {
                let x = (width as f64 - ext.width()) / 2.0 - ext.x_bearing();
                let y = (height as f64 - 20.0) * d.subtitle_position / 100.0;
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.65);
                cr.move_to(x + d.subtitle_shadow, y + d.subtitle_shadow);
                cr.text_path(text);
                let _ = cr.fill();
                cr.move_to(x, y);
                cr.text_path(text);
                if d.subtitle_border > 0.0 {
                    cr.set_source_rgb(0.0, 0.0, 0.0);
                    cr.set_line_width(d.subtitle_border * 2.0);
                    cr.set_line_join(gtk::cairo::LineJoin::Round);
                    let _ = cr.stroke_preserve();
                }
                let (r, g, b) = [(1.0, 1.0, 1.0), (1.0, 1.0, 0.0), (1.0, 0.91, 0.75)]
                    [d.subtitle_color as usize];
                cr.set_source_rgb(r, g, b);
                let _ = cr.fill();
            }
        }
    ));
    let timing = group(
        &advanced,
        "Sincronización",
        if local {
            "Valores positivos retrasan la pista respecto del video. Se guardan solo para este título."
        } else {
            "Valores positivos retrasan la pista respecto del video. Se aplican a los títulos sin configuración propia."
        },
    );
    let audio_delay = spin(
        &timing,
        "Retardo de audio (segundos)",
        value.audio_delay,
        -10.0,
        10.0,
        0.05,
    );
    let subtitle_delay = spin(
        &timing,
        "Retardo de subtítulos (segundos)",
        value.subtitle_delay,
        -10.0,
        10.0,
        0.1,
    );
    let engine = group(
        &advanced,
        "Reproducción",
        "La aceleración automática utiliza la GPU cuando el formato lo permite.",
    );
    let hardware = adw::SwitchRow::builder()
        .title(crate::i18n::text("Aceleración por hardware"))
        .active(value.hardware)
        .build();
    engine.add(&hardware);
    hardware.set_sensitive(!local);
    let styles = group(
        &advanced,
        "Estilos de subtítulos",
        "ASS/SSA puede incluir estilos propios. Activá esta opción para imponer tus preferencias de texto y posición.",
    );
    let override_ass = adw::SwitchRow::builder()
        .title(crate::i18n::text("Reemplazar estilos ASS/SSA"))
        .active(value.override_ass)
        .build();
    styles.add(&override_ass);
    let actions = group(
        &general,
        "Guardar preferencias",
        "Cerrar sin guardar descarta los cambios. Restaurar solo modifica este formulario hasta que guardes.",
    );
    let save = gtk::Button::with_label(&crate::i18n::text("Guardar y aplicar"));
    save.add_css_class("suggested-action");
    let reset = gtk::Button::with_label(&crate::i18n::text("Restaurar valores iniciales"));
    actions.add(&save);
    actions.add(&reset);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    actions.add(&status);
    reset.connect_clicked(glib::clone!(
        #[weak]
        font,
        #[weak]
        border,
        #[weak]
        shadow,
        #[weak]
        volume,
        #[weak]
        alang,
        #[weak]
        slang,
        #[weak]
        scale,
        #[weak]
        position,
        #[weak]
        color,
        #[weak]
        theme,
        #[weak]
        title_language,
        #[weak]
        interface_language,
        #[weak]
        featured_interval,
        #[weak]
        autoplay_seconds,
        #[weak]
        help_transparency,
        #[weak]
        stats_transparency,
        #[weak]
        settings_transparency,
        #[weak]
        subtitle_editor,
        #[weak]
        audio_delay,
        #[weak]
        subtitle_delay,
        #[weak]
        hardware,
        #[weak]
        override_ass,
        move |_| {
            let d = Settings::default();
            let model = font.model().unwrap();
            let index = (0..model.n_items()).find(|i| {
                model
                    .item(*i)
                    .and_downcast::<gtk::StringObject>()
                    .is_some_and(|s| s.string() == d.subtitle_font)
            });
            if let Some(index) = index {
                font.set_selected(index);
            }
            border.set_value(d.subtitle_border);
            shadow.set_value(d.subtitle_shadow);
            volume.set_value(d.volume);
            alang.set_selected(d.audio_language);
            slang.set_selected(d.subtitle_language);
            scale.set_value(d.subtitle_scale);
            position.set_value(100.0 - d.subtitle_position);
            color.set_selected(d.subtitle_color);
            theme.set_selected(d.theme);
            title_language.set_selected(d.title_language);
            interface_language.set_selected(d.interface_language);
            featured_interval.set_value(f64::from(d.featured_interval));
            autoplay_seconds.set_value(f64::from(d.autoplay_seconds));
            help_transparency.set_value(f64::from(d.help_transparency));
            stats_transparency.set_value(f64::from(d.stats_transparency));
            settings_transparency.set_value(f64::from(d.settings_transparency));
            subtitle_editor.set_text(&d.subtitle_editor);
            audio_delay.set_value(d.audio_delay);
            subtitle_delay.set_value(d.subtitle_delay);
            hardware.set_active(d.hardware);
            override_ass.set_active(d.override_ass);
        }
    ));
    save.connect_clicked(glib::clone!(
        #[strong]
        saved,
        #[strong]
        player,
        #[strong]
        css,
        #[strong]
        current,
        #[weak]
        font,
        #[weak]
        border,
        #[weak]
        shadow,
        #[weak]
        volume,
        #[weak]
        alang,
        #[weak]
        slang,
        #[weak]
        scale,
        #[weak]
        position,
        #[weak]
        color,
        #[weak]
        theme,
        #[weak]
        title_language,
        #[weak]
        interface_language,
        #[weak]
        featured_interval,
        #[weak]
        autoplay_seconds,
        #[weak]
        help_transparency,
        #[weak]
        stats_transparency,
        #[weak]
        settings_transparency,
        #[weak]
        subtitle_editor,
        #[weak]
        audio_delay,
        #[weak]
        subtitle_delay,
        #[weak]
        hardware,
        #[weak]
        override_ass,
        #[weak]
        status,
        move |_| {
            let form = Settings {
                subtitle_editor: subtitle_editor.text().trim().to_owned(),
                subtitle_font: font
                    .selected_item()
                    .and_downcast::<gtk::StringObject>()
                    .unwrap()
                    .string()
                    .to_string(),
                subtitle_border: border.value(),
                subtitle_shadow: shadow.value(),
                titles: HashMap::new(),
                remembered_tracks: HashMap::new(),
                volume: volume.value(),
                audio_language: alang.selected(),
                subtitle_language: slang.selected(),
                subtitle_scale: scale.value(),
                subtitle_position: 100.0 - position.value(),
                aspect_ratio: if local {
                    saved
                        .borrow()
                        .for_title(&current.as_ref().unwrap().0)
                        .aspect_ratio
                } else {
                    saved.borrow().aspect_ratio
                },
                subtitle_color: color.selected(),
                theme: theme.selected(),
                title_language: title_language.selected(),
                interface_language: interface_language.selected(),
                featured_interval: featured_interval.value() as u32,
                autoplay_seconds: autoplay_seconds.value() as u32,
                help_transparency: help_transparency.value() as u32,
                stats_transparency: stats_transparency.value() as u32,
                settings_transparency: settings_transparency.value() as u32,
                audio_delay: audio_delay.value(),
                subtitle_delay: subtitle_delay.value(),
                vintage_tv: if local {
                    saved
                        .borrow()
                        .for_title(&current.as_ref().unwrap().0)
                        .vintage_tv
                } else {
                    false
                },
                vintage_scanlines: if local {
                    saved
                        .borrow()
                        .for_title(&current.as_ref().unwrap().0)
                        .vintage_scanlines
                } else {
                    0
                },
                hardware: hardware.is_active(),
                override_ass: override_ass.is_active(),
            };
            let mut next = saved.borrow().clone();
            if local {
                next.titles
                    .insert(current.as_ref().unwrap().0.clone(), Box::new(form));
            } else {
                let titles = next.titles;
                let remembered_tracks = next.remembered_tracks;
                next = form;
                next.titles = titles;
                next.remembered_tracks = remembered_tracks;
            }
            match next.save() {
                Ok(()) => {
                    next.for_title(&player.state().path).apply(&player, &css);
                    *saved.borrow_mut() = next;
                    crate::catalog::changed();
                    crate::i18n::apply_language(saved.borrow().interface_language);
                    status.set_text(&crate::i18n::text("Preferencias guardadas y aplicadas."));
                }
                Err(error) => status.set_text(&crate::i18n::text(&format!(
                    "No se pudieron guardar las preferencias: {error}"
                ))),
            }
        }
    ));
    let subtitle_actions = group(
        &subtitle_page,
        "Guardar",
        if local {
            "Estos cambios se guardan solo para el título actual."
        } else {
            "Estos cambios se guardan como preferencias generales."
        },
    );
    let subtitle_save = gtk::Button::with_label(&crate::i18n::text("Guardar y aplicar"));
    subtitle_save.add_css_class("suggested-action");
    subtitle_save.connect_clicked(glib::clone!(
        #[weak]
        save,
        move |_| save.emit_clicked()
    ));
    subtitle_actions.add(&subtitle_save);
    let subtitle_status = gtk::Label::new(None);
    subtitle_status.set_wrap(true);
    status
        .bind_property("label", &subtitle_status, "label")
        .sync_create()
        .build();
    subtitle_actions.add(&subtitle_status);
    let advanced_actions = group(
        &advanced,
        "Guardar preferencias",
        "Se guardan juntas las opciones de General y Avanzadas.",
    );
    let advanced_save = gtk::Button::with_label(&crate::i18n::text("Guardar y aplicar"));
    advanced_save.add_css_class("suggested-action");
    advanced_save.connect_clicked(glib::clone!(
        #[weak]
        save,
        move |_| save.emit_clicked()
    ));
    advanced_actions.add(&advanced_save);
    let advanced_status = gtk::Label::new(None);
    advanced_status.set_wrap(true);
    status
        .bind_property("label", &advanced_status, "label")
        .sync_create()
        .build();
    advanced_actions.add(&advanced_status);
    dialog.present(Some(window));
    if std::env::var_os("PROJEKTOR_HOME_SETTINGS_PREVIEW").is_some() {
        dialog.set_visible_page(&home_page);
    }
    if std::env::var_os("PROJEKTOR_LIBRARY_SETTINGS_PREVIEW").is_some() {
        dialog.set_visible_page(&libraries);
    }
    if std::env::var_os("PROJEKTOR_SUBTITLE_PREVIEW").is_some() {
        dialog.set_visible_page(&subtitle_page);
    }
    if std::env::var_os("PROJEKTOR_SETTINGS_ADVANCED").is_some() {
        dialog.set_visible_page(&advanced);
    }
    if std::env::var_os("PROJEKTOR_TITLE_TEST").is_some() {
        let original = Settings::load();
        border.set_value(3.0);
        shadow.set_value(2.0);
        scale.set_value(1.3);
        assert_eq!(Settings::load(), original);
        save.emit_clicked();
        let loaded = Settings::load();
        assert_eq!(loaded.subtitle_border, original.subtitle_border);
        assert_eq!(
            loaded.for_title("/prueba/pelicula.mkv").subtitle_border,
            3.0
        );
        assert_eq!(
            loaded.for_title("/prueba/pelicula.mkv").subtitle_shadow,
            2.0
        );
        assert_eq!(
            loaded.for_title("/otra.mkv").subtitle_border,
            original.subtitle_border
        );
        assert_eq!(draft.borrow().subtitle_border, 3.0);
        assert_eq!(draft.borrow().subtitle_shadow, 2.0);
        eprintln!(
            "TITLE_TEST PASS: borrador, vista previa, perfil persistido y aislamiento entre títulos"
        );
        glib::timeout_add_local_once(
            std::time::Duration::from_secs(11),
            glib::clone!(
                #[weak]
                window,
                move || window.application().unwrap().quit()
            ),
        );
    }
    if let Ok(choice) = std::env::var("PROJEKTOR_INTERFACE_LANGUAGE_TEST") {
        let choice: u32 = choice.parse().unwrap();
        interface_language.set_selected(choice);
        save.emit_clicked();
        assert_eq!(Settings::load().interface_language, choice);
        eprintln!(
            "INTERFACE_LANGUAGE_TEST saved={choice} active={}",
            crate::i18n::language()
        );
        assert_eq!(
            crate::i18n::language(),
            crate::i18n::configured_language(choice)
        );
        assert_eq!(
            save.label().as_deref(),
            Some(crate::i18n::text("Guardar y aplicar").as_str())
        );
        assert_eq!(
            interface_language.title(),
            crate::i18n::text("Idioma de la interfaz")
        );
        assert_eq!(general.title(), crate::i18n::text("General"));
        assert_eq!(interface_language.selected(), choice);
        assert_eq!(title_language.selected(), saved.borrow().title_language);
        assert_eq!(theme.selected(), saved.borrow().theme);
        eprintln!(
            "LIVE_LANGUAGE_PASS: ventana abierta, botón, pestaña, selector y preferencias conservados"
        );

        glib::timeout_add_local_once(
            std::time::Duration::from_secs(2),
            glib::clone!(
                #[weak]
                window,
                move || window.application().unwrap().quit()
            ),
        );
    }
    if std::env::var_os("PROJEKTOR_SETTINGS_TEST").is_some() {
        theme.set_selected(8);
        scale.set_value(1.4);
        alang.set_selected(2);
        title_language.set_selected(2);
        featured_interval.set_value(45.0);
        save.emit_clicked();
        assert_eq!(Settings::load().theme, 8);
        assert_eq!(Settings::load().subtitle_scale, 1.4);
        assert_eq!(Settings::load().audio_language, 2);
        assert_eq!(Settings::load().title_language, 2);
        assert_eq!(Settings::load().featured_interval, 45);
        reset.emit_clicked();
        assert_eq!(theme.selected(), 0);
        assert_eq!(title_language.selected(), 0);
        assert_eq!(Settings::load().theme, 8);
        save.emit_clicked();
        assert_eq!(Settings::load(), Settings::default());
        eprintln!(
            "SETTINGS_TEST PASS: guardado, recarga, restauración sin guardar y restauración confirmada"
        );
        glib::timeout_add_local_once(
            std::time::Duration::from_secs(11),
            glib::clone!(
                #[weak]
                window,
                move || window.application().unwrap().quit()
            ),
        );
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn vintage_series_survives_season_changes_without_affecting_other_titles() {
        use crate::library::Item;
        let first = Item {
            kind: "Episode".into(),
            path: "/show/s1e1.mkv".into(),
            series_id: "show-a".into(),
            parent_index_number: Some(1),
            ..Item::default()
        };
        let second = Item {
            path: "/other-folder/s2e1.mkv".into(),
            parent_index_number: Some(2),
            ..first.clone()
        };
        let other = Item {
            series_id: "show-b".into(),
            ..second.clone()
        };
        let mut settings = Settings::default();
        settings.titles.insert(
            first.vintage_scope(),
            Box::new(Settings {
                vintage_tv: true,
                vintage_scanlines: 2,
                ..Settings::default()
            }),
        );
        let restored: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.vintage_for(&first.path, Some(&first)), (true, 2));
        assert_eq!(restored.vintage_for(&second.path, Some(&second)), (true, 2));
        assert_eq!(restored.vintage_for(&other.path, Some(&other)), (false, 0));
        assert_eq!(restored.vintage_for("/movie.mkv", None), (false, 0));
        assert!(!restored.for_title(&second.path).vintage_tv);
    }

    #[test]
    fn vintage_frame_defaults_off_and_remembers_title_override() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.vintage_tv);
        let mut settings = old.clone();
        let local = Settings {
            vintage_tv: true,
            ..old
        };
        settings.titles.insert("episode".into(), Box::new(local));
        let restored: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(restored.for_title("episode").vintage_tv);
        assert!(!restored.for_title("another").vintage_tv);
        assert!(restored.valid());
    }

    #[test]
    fn settings_transparency_is_global_and_validated() {
        let old: super::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.settings_transparency, 35);
        let mut settings = super::Settings {
            settings_transparency: 60,
            ..Default::default()
        };
        settings
            .titles
            .insert("movie".into(), Box::new(super::Settings::default()));
        assert_eq!(settings.for_title("movie").settings_transparency, 60);
        let restored: super::Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.settings_transparency, 60);
        for value in [0, 35, 100] {
            settings.settings_transparency = value;
            assert!(settings.valid());
        }
        settings.settings_transparency = 101;
        assert!(!settings.valid());
    }

    #[test]
    fn statistics_transparency_is_independent_and_persistent() {
        let old: super::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.stats_transparency, 45);
        let mut settings = super::Settings {
            stats_transparency: 75,
            help_transparency: 20,
            ..Default::default()
        };
        settings
            .titles
            .insert("movie".into(), Box::new(super::Settings::default()));
        assert_eq!(settings.for_title("movie").stats_transparency, 75);
        let restored: super::Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.stats_transparency, 75);
        assert_eq!(restored.help_transparency, 20);
        for value in [0, 45, 100] {
            settings.stats_transparency = value;
            assert!(settings.valid());
        }
        settings.stats_transparency = 101;
        assert!(!settings.valid());
    }

    #[test]
    fn help_transparency_defaults_persists_and_is_global() {
        let old: super::Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.help_transparency, 45);
        let mut settings = super::Settings {
            help_transparency: 70,
            ..Default::default()
        };
        settings
            .titles
            .insert("movie".into(), Box::new(super::Settings::default()));
        assert_eq!(settings.for_title("movie").help_transparency, 70);
        let restored: super::Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.help_transparency, 70);
        for value in [0, 45, 100] {
            settings.help_transparency = value;
            assert!(settings.valid());
        }
        settings.help_transparency = 101;
        assert!(!settings.valid());
    }

    use super::*;
    #[test]
    fn title_profiles_inherit_global_interface_and_do_not_leak() {
        let mut general = Settings::default();
        let profile = Settings {
            subtitle_font: "DejaVu Serif".into(),
            subtitle_border: 3.0,
            subtitle_shadow: 2.0,
            audio_delay: 0.3,
            ..general.clone()
        };
        general.titles.insert("movie-a".into(), Box::new(profile));
        general.theme = 2;
        general.subtitle_scale = 1.2;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&general).unwrap()).unwrap();
        assert!(restored.valid());
        assert_eq!(restored.for_title("movie-a").subtitle_border, 3.0);
        assert_eq!(restored.for_title("movie-a").theme, 2);
        assert_eq!(restored.for_title("movie-b").subtitle_scale, 1.2);
        general.titles.remove("movie-a");
        assert_eq!(general.for_title("movie-a").subtitle_scale, 1.2);
    }
    #[test]
    fn remembered_tracks_validate_identity_and_survive_serialization() {
        let mut s = Settings::default();
        let track = mpv::Track {
            external_filename: String::new(),
            detail: String::new(),
            id: "2".into(),
            label: "2 · spa".into(),
        };
        let choice = TrackChoice::Selected {
            id: track.id.clone(),
            label: track.label.clone(),
        };
        assert_eq!(choice.resolve(std::slice::from_ref(&track)), Some("2"));
        assert_eq!(
            choice.resolve(&[mpv::Track {
                external_filename: String::new(),
                detail: String::new(),
                id: "2".into(),
                label: "2 · eng".into()
            }]),
            None
        );
        assert_eq!(choice.resolve(&[]), None);
        assert_eq!(TrackChoice::Disabled.resolve(&[]), Some("no"));
        s.remembered_tracks.insert(
            "movie".into(),
            TrackChoices {
                audio: Some(choice),
                subtitles: Some(TrackChoice::Disabled),
            },
        );
        let decoded: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(decoded.remembered_tracks, s.remembered_tracks);
        assert!(!decoded.remembered_tracks.contains_key("other"));
    }
    #[test]
    fn settings_roundtrip_and_bounds() {
        let settings = Settings {
            theme: 2,
            subtitle_scale: 1.4,
            audio_language: 2,
            ..Settings::default()
        };
        let decoded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(settings, decoded);
        assert!(decoded.valid());
        assert_eq!(
            serde_json::from_str::<Settings>("{}").unwrap(),
            Settings::default()
        );
        assert!(
            !Settings {
                theme: 9,
                ..Settings::default()
            }
            .valid()
        );
        assert!(
            !Settings {
                subtitle_scale: f64::NAN,
                ..Settings::default()
            }
            .valid()
        );
    }
}

#[cfg(test)]
mod elevation_tests {
    use super::*;
    #[test]
    fn elevation_is_per_title_preserves_preferences_and_roundtrips() {
        let mut original = Settings::default();
        original.subtitle_position = 90.0;
        let mut title = original.for_title("movie");
        title.subtitle_font = "Arial".into();
        title.audio_delay = 1.0;
        original.titles.insert("movie".into(), Box::new(title));
        let next = original.with_subtitle_elevation("movie", 25.0).unwrap();
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&next).unwrap()).unwrap();
        assert_eq!(restored.for_title("movie").subtitle_position, 75.0);
        assert_eq!(restored.for_title("movie").subtitle_font, "Arial");
        assert_eq!(restored.for_title("movie").audio_delay, 1.0);
        assert_eq!(restored.for_title("other").subtitle_position, 90.0);
        assert_eq!(original.for_title("movie").subtitle_position, 90.0);
        assert!(original.with_subtitle_elevation("movie", f64::NAN).is_err());
        assert!(original.with_subtitle_elevation("movie", 51.0).is_err());
    }
}

#[cfg(test)]
mod aspect_tests {
    use super::*;
    #[test]
    fn aspect_cycles_and_is_remembered_only_for_this_title() {
        let original = Settings::default();
        let mut next = original.clone();
        for expected in [1, 2, 3, 4, 0] {
            next = next.with_next_aspect("movie", false).unwrap();
            assert_eq!(next.for_title("movie").aspect_ratio, expected);
            assert_eq!(next.for_title("other").aspect_value(), "no");
        }
        next = next.with_next_aspect("movie", true).unwrap();
        let restored: Settings =
            serde_json::from_str(&serde_json::to_string(&next).unwrap()).unwrap();
        assert_eq!(restored.for_title("movie").aspect_value(), "2.35:1");
        assert!(restored.valid());
        assert!(next.with_next_aspect("", false).is_err());
        for ratio in ["no", "4:3", "16:9", "1.85:1", "2.35:1"] {
            crate::mpv::validate_profile_options(&std::collections::BTreeMap::from([(
                "video-aspect-override".into(),
                ratio.into(),
            )]))
            .unwrap();
        }
    }
}

#[cfg(test)]
mod widescreen_position_tests {
    use super::*;
    #[test]
    fn widescreen_default_respects_title_preferences() {
        let settings = Settings::default();
        assert_eq!(settings.position_for_aspect("movie", 2.35), 92.0);
        assert_eq!(settings.position_for_aspect("movie", 2.39), 92.0);
        assert_eq!(settings.position_for_aspect("movie", 16.0 / 9.0), 100.0);
        let settings = settings.with_subtitle_elevation("movie", 3.0).unwrap();
        assert_eq!(settings.position_for_aspect("movie", 2.35), 97.0);
    }
}

#[cfg(test)]
mod autoplay_tests {
    use super::*;
    #[test]
    fn delay_defaults_and_roundtrips() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.autoplay_seconds, 10);
        settings.autoplay_seconds = 25;
        let restored: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(restored.autoplay_seconds, 25);
        assert!(restored.valid());
        settings.autoplay_seconds = 0;
        assert!(!settings.valid());
        settings.autoplay_seconds = 121;
        assert!(!settings.valid());
    }
}
