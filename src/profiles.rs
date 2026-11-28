use crate::mpv::Player;
use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, rc::Rc};

type Options = BTreeMap<String, String>;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    pub kind: String,
    pub options: Options,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct TitleProfiles {
    video: Option<String>,
    audio: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    profiles: Vec<Profile>,
    titles: BTreeMap<String, TitleProfiles>,
    presets_initialized: bool,
}
fn starter_profiles() -> Vec<Profile> {
    [
        ("Cine", "video", vec![("deband", "yes"), ("scale", "lanczos")]),
        ("Mejorar diálogos", "audio", vec![("af", "lavfi=[equalizer=f=2000:t=o:w=2:g=4,acompressor=threshold=0.125:ratio=2:attack=20:release=250:makeup=1.5,alimiter=limit=0.95:level=false]")]),
        ("Modo nocturno", "audio", vec![("af", "lavfi=[acompressor=threshold=0.05:ratio=6:attack=5:release=250:makeup=2,alimiter=limit=0.8:level=false]")]),
    ].into_iter().map(|(name, kind, options)| Profile {
        name: tr(name), kind: kind.into(),
        options: options.into_iter().map(|(k,v)| (k.into(),v.into())).collect(),
    }).collect()
}

impl Store {
    fn add_starters(&mut self) -> bool {
        if self.presets_initialized {
            return false;
        }
        for profile in starter_profiles() {
            if !self
                .profiles
                .iter()
                .any(|p| p.kind == profile.kind && p.name == profile.name)
            {
                self.profiles.push(profile);
            }
        }
        self.presets_initialized = true;
        true
    }

    fn remember(&mut self, path: &str, kind: &str, name: Option<String>) -> bool {
        let is_new = !self.titles.contains_key(path);
        let entry = self.titles.entry(path.into()).or_default();
        let choice = if kind == "video" {
            &mut entry.video
        } else {
            &mut entry.audio
        };
        if *choice == name {
            return is_new;
        }
        *choice = name;
        true
    }
    fn update_references(&mut self, kind: &str, old: &str, new: Option<&str>) {
        for entry in self.titles.values_mut() {
            let choice = if kind == "video" {
                &mut entry.video
            } else {
                &mut entry.audio
            };
            if choice.as_deref() == Some(old) {
                *choice = new.map(str::to_string);
            }
        }
    }
    fn restore(&self, player: &Player, path: &str) -> Result<(), String> {
        let choices = self.titles.get(path).cloned().unwrap_or_default();
        let mut errors = Vec::new();
        // Siempre restaura ambos tipos: un título nuevo nunca hereda el anterior.
        for (kind, name) in [("video", choices.video), ("audio", choices.audio)] {
            if let Err(error) = player.apply_av_profile(kind, None) {
                errors.push(error);
                continue;
            }
            if let Some(name) = name {
                if let Some(profile) = self
                    .profiles
                    .iter()
                    .find(|p| p.kind == kind && p.name == name)
                {
                    if let Err(error) = player.apply_av_profile(kind, Some(profile)) {
                        errors.push(error);
                    }
                } else {
                    errors.push(format!("{}: {name}", tr("Perfil guardado no disponible")));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(" · "))
        }
    }
}
pub fn restore_for_title(player: &Player, path: &str) -> Result<(), String> {
    match load() {
        Ok(store) => store.restore(player, path),
        Err(error) => {
            let _ = Store::default().restore(player, path);
            Err(error)
        }
    }
}
pub fn select(player: &Player, kind: &str, name: Option<&str>) -> Result<(), String> {
    let store = load()?;
    let profile = match name {
        Some(name) => Some(
            store
                .profiles
                .iter()
                .find(|p| p.kind == kind && p.name == name)
                .ok_or_else(|| tr("Perfil guardado no disponible"))?,
        ),
        None => None,
    };
    apply_and_remember(player, kind, profile)
}
fn remember_for_title(path: &str, kind: &str, name: Option<&str>) -> Result<(), String> {
    let mut store = load()?;
    if let Some(name) = name {
        let profile = store
            .profiles
            .iter()
            .find(|p| p.kind == kind && p.name == name)
            .ok_or_else(|| tr("Perfil guardado no disponible"))?;
        validate(profile)?;
    }
    if store.remember(path, kind, name.map(str::to_owned)) {
        save(&store)?;
    }
    Ok(())
}

pub fn title_selectors(path: &str) -> gtk::Box {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    populate_title_selectors(&body, path);
    body
}

fn populate_title_selectors(body: &gtk::Box, path: &str) {
    while let Some(child) = body.first_child() {
        body.remove(&child);
    }
    let store = match load() {
        Ok(store) => store,
        Err(error) => {
            body.append(&message(&error));
            return;
        }
    };
    let choices = store.titles.get(path).cloned().unwrap_or_default();
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.add_css_class("metadata");
    status.set_visible(false);
    for (kind, title, selected) in [
        ("video", "Perfil de video", choices.video),
        ("audio", "Perfil de audio", choices.audio),
    ] {
        let names: Vec<String> = store
            .profiles
            .iter()
            .filter(|p| p.kind == kind)
            .map(|p| p.name.clone())
            .collect();
        let labels: Vec<String> = std::iter::once(tr("Sin perfil"))
            .chain(names.iter().cloned())
            .collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let selector = gtk::DropDown::from_strings(&refs);
        selector.set_hexpand(true);
        selector.set_selected(
            selected
                .as_ref()
                .and_then(|name| names.iter().position(|n| n == name))
                .map_or(0, |index| index as u32 + 1),
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let heading = gtk::Label::new(Some(&tr(title)));
        heading.set_xalign(0.0);
        heading.set_width_chars(15);
        heading.add_css_class("detail-fact-heading");
        row.append(&heading);
        row.append(&selector);
        let edit = gtk::Button::from_icon_name("document-edit-symbolic");
        edit.set_tooltip_text(Some(&tr("Editar perfil")));
        edit.set_sensitive(selector.selected() > 0);
        row.append(&edit);
        let path = path.to_owned();
        edit.connect_clicked(glib::clone!(
            #[weak]
            selector,
            #[weak]
            body,
            #[weak]
            status,
            #[strong]
            names,
            #[strong]
            path,
            move |button| {
                let profile = load().and_then(|store| {
                    let name = selector
                        .selected()
                        .checked_sub(1)
                        .and_then(|i| names.get(i as usize));
                    store
                        .profiles
                        .into_iter()
                        .find(|p| p.kind == kind && Some(&p.name) == name)
                        .ok_or_else(|| tr("Perfil guardado no disponible"))
                });
                match profile {
                    Ok(profile) => editor(
                        button,
                        profile,
                        Rc::new(glib::clone!(
                            #[weak]
                            body,
                            #[strong]
                            path,
                            move || populate_title_selectors(&body, &path)
                        )),
                    ),
                    Err(error) => {
                        status.set_text(&error);
                        status.set_visible(true);
                    }
                }
            }
        ));
        selector.connect_selected_notify(glib::clone!(
            #[weak]
            edit,
            move |d| edit.set_sensitive(d.selected() > 0)
        ));
        body.append(&row);
        let path = path.to_owned();
        selector.connect_selected_notify(glib::clone!(
            #[weak]
            status,
            move |dropdown| {
                let name = dropdown
                    .selected()
                    .checked_sub(1)
                    .and_then(|index| names.get(index as usize))
                    .map(String::as_str);
                match remember_for_title(&path, kind, name) {
                    Ok(()) => status.set_text(&tr("Selección guardada para este título")),
                    Err(error) => status.set_text(&error),
                }
                status.set_visible(true);
            }
        ));
    }
    body.append(&status);
}

fn apply_and_remember(
    player: &Player,
    kind: &str,
    profile: Option<&Profile>,
) -> Result<(), String> {
    let state = player.state();
    let target = player.profile_target();
    if !state.idle && (!state.loaded || state.path != target) {
        return Err(tr("Esperá a que termine de abrirse el título."));
    }
    player.apply_av_profile(kind, profile)?;
    if state.loaded && !state.idle && !target.is_empty() && state.path == target {
        let mut store = load()?;
        let changed = store.remember(&target, kind, profile.map(|p| p.name.clone()));
        if changed {
            save(&store).map_err(|e| {
                format!(
                    "{}: {e}",
                    tr("Perfil aplicado, pero no se pudo recordar la elección")
                )
            })?;
        }
    }
    Ok(())
}
fn tr(s: &str) -> String {
    crate::i18n::text(s)
}
fn path() -> PathBuf {
    glib::user_config_dir().join("projektor/av-profiles.json")
}
fn load() -> Result<Store, String> {
    let mut store: Store = match std::fs::read(path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Store::default(),
        Err(e) => return Err(e.to_string()),
    };
    if store.add_starters() {
        save(&store)?;
    }
    Ok(store)
}
fn save(store: &Store) -> Result<(), String> {
    let path = path();
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    {
        let root = std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| glib::home_dir().join(".local/state"))
            .join("projektor");
        std::fs::create_dir_all(root.join("changes")).map_err(|e| e.to_string())?;
        let stamp = glib::DateTime::now_local()
            .map_err(|e| e.to_string())?
            .format("%Y%m%d_%H%M%S_%f")
            .map_err(|e| e.to_string())?;
        let backup = root
            .join("backups")
            .join(format!("{stamp}_PROJEKTOR_AV_PROFILES"));
        std::fs::create_dir_all(&backup).map_err(|e| e.to_string())?;
        if path.exists() {
            std::fs::copy(&path, backup.join("av-profiles.json")).map_err(|e| e.to_string())?;
        }
        std::fs::write(root.join("changes").join(format!("{stamp}_PROJEKTOR_AV_PROFILES.md")),"Perfiles de audio y video guardados; copia anterior en BACKUPS. No se modificó mpv.conf ni medios.\n").map_err(|e|e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    glib::file_set_contents(&path, &bytes).map_err(|e| e.to_string())
}
fn kind_of(key: &str) -> Option<&'static str> {
    match key {
        "brightness"
        | "contrast"
        | "saturation"
        | "gamma"
        | "hue"
        | "deband"
        | "deband-iterations"
        | "deband-threshold"
        | "deband-range"
        | "deband-grain"
        | "scale"
        | "dscale"
        | "cscale"
        | "sigmoid-upscaling"
        | "correct-downscaling"
        | "linear-downscaling"
        | "tone-mapping"
        | "target-peak"
        | "target-trc"
        | "target-prim"
        | "video-zoom"
        | "video-pan-x"
        | "video-pan-y"
        | "deinterlace" => Some("video"),
        "af"
        | "audio-channels"
        | "audio-normalize-downmix"
        | "audio-pitch-correction"
        | "replaygain"
        | "replaygain-preamp"
        | "replaygain-clip"
        | "replaygain-fallback" => Some("audio"),
        _ => None,
    }
}
pub fn validate(profile: &Profile) -> Result<(), String> {
    if profile.name.trim().is_empty()
        || profile.name.len() > 160
        || profile.name.chars().any(char::is_control)
        || profile.options.is_empty()
    {
        return Err(tr("Ingresá un nombre y al menos un ajuste."));
    }
    for (key, value) in &profile.options {
        if kind_of(key) != Some(profile.kind.as_str())
            || value.len() > 4096
            || value.contains(['\0', '\n', '\r'])
        {
            return Err(format!("{}: {key}", tr("Ajuste no compatible")));
        }
    }
    crate::mpv::validate_profile_options(&profile.options)
}
fn value(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.starts_with(['\'', '"']) {
        let quote = raw.chars().next().unwrap();
        if let Some(end) = raw[1..].find(quote) {
            let end = end + 1;
            if raw[end + 1..].trim().is_empty() || raw[end + 1..].trim().starts_with('#') {
                return Ok(raw[1..end].into());
            }
        }
        return Err(tr("Sintaxis de mpv.conf no compatible"));
    }
    if raw.starts_with('%') || raw.ends_with('\\') {
        return Err(tr("Sintaxis de mpv.conf no compatible"));
    }
    Ok(raw.split('#').next().unwrap_or_default().trim().into())
}
pub fn parse(text: &str) -> Result<(Vec<Profile>, Vec<String>), String> {
    if text.len() > 1_000_000 {
        return Err(tr("El archivo de perfiles es demasiado grande."));
    }
    let mut sections: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut current = "mpv.conf".to_string();
    let mut warnings = vec![];
    for (line, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        if raw.starts_with('[') {
            let end = raw.find(']').ok_or_else(|| {
                format!("{}: {}", tr("Sintaxis de mpv.conf no compatible"), line + 1)
            })?;
            if !raw[end + 1..].trim().is_empty() && !raw[end + 1..].trim().starts_with('#') {
                return Err(tr("Sintaxis de mpv.conf no compatible"));
            }
            current = raw[1..end].trim().into();
            if current.is_empty() {
                return Err(tr("Ingresá un nombre y al menos un ajuste."));
            }
            continue;
        }
        let (key, raw_value) = raw.split_once('=').unwrap_or((raw, "yes"));
        let mut key = key.trim().trim_start_matches("--").to_string();
        let mut val = value(raw_value).map_err(|e| format!("{e}: {}", line + 1))?;
        if !raw.contains('=') && key.starts_with("no-") {
            key = key[3..].into();
            val = "no".into();
        }
        if key == "profile-desc" || key == "profile-restore" {
            continue;
        }
        if kind_of(&key).is_some() || key == "profile" {
            sections
                .entry(current.clone())
                .or_default()
                .push((key, val));
        } else {
            warnings.push(format!("{}: {} [{current}] {key}", tr("Omitido"), line + 1));
        }
    }
    fn resolve(
        name: &str,
        sections: &BTreeMap<String, Vec<(String, String)>>,
        chain: &mut Vec<String>,
    ) -> Result<Options, String> {
        if chain.iter().any(|s| s == name) || chain.len() > 32 {
            return Err(tr("Herencia circular de perfiles."));
        }
        let entries = sections
            .get(name)
            .ok_or_else(|| format!("{}: {name}", tr("Perfil referenciado no disponible")))?;
        chain.push(name.into());
        let mut result = Options::new();
        for (key, val) in entries {
            if key == "profile" {
                for parent in val.split(',') {
                    result.extend(resolve(parent.trim(), sections, chain)?);
                }
            } else {
                result.insert(key.clone(), val.clone());
            }
        }
        chain.pop();
        Ok(result)
    }
    let mut profiles = vec![];
    for name in sections.keys() {
        let all = resolve(name, &sections, &mut vec![])?;
        for kind in ["video", "audio"] {
            let options: Options = all
                .iter()
                .filter(|(k, _)| kind_of(k) == Some(kind))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !options.is_empty() {
                profiles.push(Profile {
                    name: name.clone(),
                    kind: kind.into(),
                    options,
                });
            }
        }
    }
    Ok((profiles, warnings))
}
fn message(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(&tr(text)));
    l.set_wrap(true);
    l.set_xalign(0.0);
    l
}
fn editor(parent: &impl IsA<gtk::Widget>, profile: Profile, done: Rc<dyn Fn()>) {
    let dialog = adw::Dialog::builder()
        .title(tr("Editar perfil"))
        .content_width(600)
        .content_height(650)
        .build();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let header = adw::HeaderBar::new();
    outer.append(&header);
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .description(tr(
            "Los cambios se aplican a todos los títulos que usan este perfil.",
        ))
        .build();
    page.add(&group);
    outer.append(&page);
    let name = adw::EntryRow::builder()
        .title(tr("Nombre del perfil"))
        .text(&profile.name)
        .build();
    group.add(&name);
    let mut numeric = vec![];
    let fields = if profile.kind == "video" {
        vec![
            ("brightness", "Brillo", -100.0, 100.0),
            ("contrast", "Contraste", -100.0, 100.0),
            ("saturation", "Saturación", -100.0, 100.0),
            ("gamma", "Gamma", -100.0, 100.0),
            ("hue", "Tono", -100.0, 100.0),
        ]
    } else {
        vec![(
            "replaygain-preamp",
            "Preamplificación ReplayGain (dB)",
            -20.0,
            20.0,
        )]
    };
    for (key, title, min, max) in fields {
        let row = adw::SpinRow::with_range(min, max, 1.0);
        row.set_title(&tr(title));
        row.set_value(
            profile
                .options
                .get(key)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
        );
        group.add(&row);
        numeric.push((key, row));
    }
    let mut choices = Vec::new();
    let specs = if profile.kind == "video" {
        vec![
            ("deband", "Reducir bandas de color", vec!["", "yes", "no"]),
            (
                "scale",
                "Escalado de imagen",
                vec!["", "bilinear", "bicubic", "lanczos", "ewa_lanczossharp"],
            ),
            (
                "tone-mapping",
                "Mapeo de tonos HDR",
                vec!["", "auto", "clip", "mobius", "reinhard", "hable"],
            ),
        ]
    } else {
        vec![
            (
                "audio-channels",
                "Canales de salida",
                vec!["", "auto-safe", "auto", "stereo", "5.1", "7.1"],
            ),
            (
                "audio-normalize-downmix",
                "Normalizar mezcla a estéreo",
                vec!["", "yes", "no"],
            ),
            ("replaygain", "ReplayGain", vec!["", "no", "track", "album"]),
        ]
    };
    for (key, title, values) in specs {
        let mut values: Vec<String> = values.into_iter().map(str::to_string).collect();
        if let Some(value) = profile.options.get(key)
            && !values.contains(value)
        {
            values.push(value.clone());
        }
        let labels: Vec<String> = values
            .iter()
            .map(|v| {
                tr(match v.as_str() {
                    "" => "No cambiar",
                    "yes" => "Sí",
                    "no" => "No",
                    _ => v,
                })
            })
            .collect();
        let refs: Vec<_> = labels.iter().map(String::as_str).collect();
        let row = adw::ComboRow::builder()
            .title(tr(title))
            .model(&gtk::StringList::new(&refs))
            .build();
        row.set_selected(
            profile
                .options
                .get(key)
                .and_then(|v| values.iter().position(|s| s == v))
                .unwrap_or(0) as u32,
        );
        group.add(&row);
        choices.push((key, row, values));
    }
    let advanced=adw::PreferencesGroup::builder().title(tr("Opciones de mpv")).description(tr("Un ajuste por línea: opción=valor. Los controles de arriba tienen prioridad. Dejá vacío lo que no quieras modificar.")).build();
    page.add(&advanced);
    let text = gtk::TextView::builder()
        .monospace(true)
        .height_request(150)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    text.buffer().set_text(
        &profile
            .options
            .iter()
            .filter(|(k, _)| {
                !numeric.iter().any(|(n, _)| n == k) && !choices.iter().any(|(n, _, _)| n == k)
            })
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    advanced.add(&text);
    let hint = if profile.kind == "video" {
        "dscale=mitchell\ntarget-peak=150"
    } else {
        "af=lavfi=[loudnorm]"
    };
    advanced.add(&message(hint));
    let status = message("");
    status.set_visible(false);
    status.set_margin_start(20);
    status.set_margin_end(20);
    outer.insert_child_after(&status, Some(&header));
    let save_button = gtk::Button::with_label(&tr("Guardar perfil"));
    save_button.add_css_class("suggested-action");
    header.pack_end(&save_button);
    save_button.connect_clicked(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            let buffer = text.buffer();
            let raw = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
            let result =
                (|| {
                    let (parsed, warnings) = parse(&raw)?;
                    if !warnings.is_empty() {
                        return Err(warnings.join("\n"));
                    }
                    if parsed.iter().any(|p| p.kind != profile.kind) || parsed.len() > 1 {
                        return Err(tr("El perfil debe contener ajustes de un solo tipo."));
                    }
                    let mut options = parsed
                        .first()
                        .map(|p| p.options.clone())
                        .unwrap_or_default();
                    for (key, row) in &numeric {
                        if profile.name.is_empty()
                            || profile.options.contains_key(*key)
                            || row.value() != 0.0
                        {
                            options.insert((*key).into(), row.value().to_string());
                        }
                    }
                    for (key, row, values) in &choices {
                        options.remove(*key);
                        if let Some(value) = values
                            .get(row.selected() as usize)
                            .filter(|v| !v.is_empty())
                        {
                            options.insert((*key).into(), value.clone());
                        }
                    }
                    let next = Profile {
                        name: name.text().trim().into(),
                        kind: profile.kind.clone(),
                        options,
                    };
                    validate(&next)?;
                    let mut store = load()?;
                    if store.profiles.iter().any(|p| {
                        p.kind == next.kind && p.name == next.name && p.name != profile.name
                    }) {
                        return Err(tr("Ya existe un perfil con ese nombre."));
                    }
                    store
                        .profiles
                        .retain(|p| !(p.kind == profile.kind && p.name == profile.name));
                    store.update_references(&profile.kind, &profile.name, Some(&next.name));
                    store.profiles.push(next);
                    save(&store)
                })();
            match result {
                Ok(()) => {
                    done();
                    dialog.close();
                }
                Err(e) => {
                    status.set_text(&e);
                    status.set_visible(true);
                }
            }
        }
    ));
    dialog.set_child(Some(&outer));
    dialog.present(Some(parent));
}
fn import(parent: &impl IsA<gtk::Widget>, done: Rc<dyn Fn()>) {
    let parent = parent.clone().upcast::<gtk::Widget>();
    let window = parent.root().and_downcast::<gtk::Window>();
    gtk::FileDialog::builder().title(tr("Importar mpv.conf")).build().open(window.as_ref(),None::<&gtk::gio::Cancellable>,move |result| {
        let Ok(file)=result else{return;};
        let result=(|| {let path=file.path().ok_or_else(||tr("Seleccioná un archivo local."))?;if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>1_000_000{return Err(tr("El archivo de perfiles es demasiado grande."));}parse(&std::fs::read_to_string(path).map_err(|e|e.to_string())?)})();
        let dialog=adw::Dialog::builder().title(tr("Importar perfiles")).content_width(600).content_height(500).build();
        let outer=gtk::Box::new(gtk::Orientation::Vertical,12);outer.append(&adw::HeaderBar::new());
        let body=gtk::Box::new(gtk::Orientation::Vertical,12);body.set_margin_start(20);body.set_margin_end(20);body.set_margin_bottom(20);
        let scroll=gtk::ScrolledWindow::builder().vexpand(true).child(&body).build();outer.append(&scroll);
        match result {
            Err(e)=>body.append(&message(&e)),
            Ok((profiles,mut warnings))=>{
                let mut valid=vec![];
                for p in profiles {match validate(&p){Ok(())=>valid.push(p),Err(e)=>warnings.push(format!("{}: {e}",p.name))}}
                for p in &valid {body.append(&message(&format!("{} · {}",p.name,tr(if p.kind=="video"{"Vídeo"}else{"Audio"}))));}
                body.append(&message("Se importará una copia. El archivo original no se modifica. Los nombres repetidos reciben un sufijo."));
                if !warnings.is_empty(){body.append(&message(&warnings.join("\n")));}
                let status=message("");body.append(&status);
                let save_button=gtk::Button::with_label(&tr("Importar perfiles"));save_button.set_sensitive(!valid.is_empty());body.append(&save_button);
                save_button.connect_clicked(glib::clone!(#[weak] dialog, move |_| {
                    let result=(||{let mut store=load()?;for p in &valid {let mut p=p.clone();let base=p.name.clone();let mut n=2;while store.profiles.iter().any(|s|s.kind==p.kind&&s.name==p.name){p.name=format!("{base} ({n})");n+=1;}store.profiles.push(p);}save(&store)})();
                    match result{Ok(())=>{done();dialog.close();},Err(e)=>status.set_text(&e)}
                }));
            }
        }
        dialog.set_child(Some(&outer));dialog.present(Some(&parent));
    });
}
pub fn page(player: &Rc<Player>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder()
        .title(tr("Perfiles"))
        .icon_name("preferences-other-symbolic")
        .build();
    let group=adw::PreferencesGroup::builder().title(tr("Perfiles de video y audio")).description(tr("Durante la reproducción, la elección se guarda para esta película o episodio. Al abrir otro título se restauran sus propios perfiles. Sin perfil también se recuerda. Se aplica en la PC y al transmitir; los ajustes no compatibles con Chromecast se informan al iniciar.")).build();
    page.add(&group);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 18);
    group.add(&list);
    let refresh: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        list,
        #[strong]
        player,
        move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let store = match load() {
                Ok(v) => v,
                Err(e) => {
                    list.append(&message(&e));
                    return;
                }
            };
            for kind in ["video", "audio"] {
                let profiles: Vec<_> = store
                    .profiles
                    .iter()
                    .filter(|p| p.kind == kind)
                    .cloned()
                    .collect();
                let names: Vec<String> = std::iter::once(tr("Sin perfil"))
                    .chain(profiles.iter().map(|p| p.name.clone()))
                    .collect();
                let refs: Vec<_> = names.iter().map(String::as_str).collect();
                let selector = gtk::DropDown::from_strings(&refs);
                let active = player.profile_name(kind);
                selector.set_selected(
                    profiles
                        .iter()
                        .position(|p| p.name == active)
                        .map_or(0, |n| n as u32 + 1),
                );
                let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
                card.add_css_class("card");
                let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
                content.set_margin_top(16);
                content.set_margin_bottom(16);
                content.set_margin_start(16);
                content.set_margin_end(16);
                let heading = message(if kind == "video" {
                    "Perfil de video"
                } else {
                    "Perfil de audio"
                });
                heading.add_css_class("heading");
                content.append(&heading);
                let controls = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                selector.set_hexpand(true);
                controls.append(&selector);
                content.append(&controls);
                card.append(&content);
                list.append(&card);
                let status = message(&format!(
                    "{}: {}",
                    tr("Perfil activo"),
                    if active.is_empty() {
                        tr("Sin perfil")
                    } else {
                        active
                    }
                ));
                status.add_css_class("dim-label");
                content.append(&status);
                let apply = gtk::Button::with_label(&tr("Aplicar perfil"));
                apply.add_css_class("suggested-action");
                controls.append(&apply);
                apply.connect_clicked(glib::clone!(
                    #[strong]
                    player,
                    move |_| {
                        let selected = selector.selected() as usize;
                        let profile = selected.checked_sub(1).and_then(|n| profiles.get(n));
                        match select(&player, kind, profile.map(|p| p.name.as_str())) {
                            Ok(()) => status.set_text(&format!(
                                "{}: {}",
                                tr("Perfil activo"),
                                profile
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| tr("Sin perfil"))
                            )),
                            Err(e) => status.set_text(&e),
                        }
                    }
                ));
            }
        }
    ));
    refresh();
    let manage = adw::PreferencesGroup::builder()
        .title(tr("Administrar perfiles"))
        .build();
    page.add(&manage);
    let management = gtk::Box::new(gtk::Orientation::Vertical, 16);
    manage.add(&management);
    let create = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    create.set_homogeneous(true);
    management.append(&create);
    for kind in ["video", "audio"] {
        let button = gtk::Button::with_label(&tr(if kind == "video" {
            "Crear perfil de video"
        } else {
            "Crear perfil de audio"
        }));
        create.append(&button);
        button.connect_clicked(glib::clone!(
            #[strong]
            refresh,
            move |button| editor(
                button,
                Profile {
                    name: String::new(),
                    kind: kind.into(),
                    options: Options::new()
                },
                refresh.clone()
            )
        ));
    }
    let import_button = gtk::Button::with_label(&tr("Importar mpv.conf"));
    import_button.set_halign(gtk::Align::Start);
    management.append(&import_button);
    import_button.connect_clicked(glib::clone!(
        #[strong]
        refresh,
        move |b| import(b, refresh.clone())
    ));
    let saved_list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    management.append(&saved_list);
    let last = Rc::new(std::cell::RefCell::new(String::new()));
    glib::timeout_add_local(
        std::time::Duration::from_millis(500),
        glib::clone!(
            #[weak]
            saved_list,
            #[strong]
            player,
            #[strong]
            refresh,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let data = std::fs::read_to_string(path()).unwrap_or_default();
                if *last.borrow() == data {
                    return glib::ControlFlow::Continue;
                }
                *last.borrow_mut() = data;
                while let Some(child) = saved_list.first_child() {
                    saved_list.remove(&child);
                }
                if let Ok(store) = load() {
                    for p in store.profiles {
                        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                        row.add_css_class("card");
                        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                        inner.set_margin_top(12);
                        inner.set_margin_bottom(12);
                        inner.set_margin_start(16);
                        inner.set_margin_end(16);
                        inner.set_hexpand(true);
                        row.append(&inner);
                        let text = message(&format!(
                            "{} · {}",
                            p.name,
                            tr(if p.kind == "video" { "Vídeo" } else { "Audio" })
                        ));
                        text.set_hexpand(true);
                        inner.append(&text);
                        let edit = gtk::Button::from_icon_name("document-edit-symbolic");
                        edit.set_tooltip_text(Some(&tr("Editar")));
                        edit.set_valign(gtk::Align::Center);
                        inner.append(&edit);
                        edit.connect_clicked(glib::clone!(
                            #[strong]
                            p,
                            #[strong]
                            refresh,
                            move |b| editor(b, p.clone(), refresh.clone())
                        ));
                        let delete = gtk::Button::from_icon_name("user-trash-symbolic");
                        delete.set_tooltip_text(Some(&tr("Eliminar")));
                        delete.set_valign(gtk::Align::Center);
                        inner.append(&delete);
                        delete.connect_clicked(glib::clone!(
                            #[strong]
                            player,
                            #[strong]
                            refresh,
                            move |_| {
                                let result = (|| {
                                    let mut store = load()?;
                                    if player.profile_name(&p.kind) == p.name {
                                        player.apply_av_profile(&p.kind, None)?;
                                    }
                                    store
                                        .profiles
                                        .retain(|s| s.kind != p.kind || s.name != p.name);
                                    store.update_references(&p.kind, &p.name, None);
                                    save(&store)
                                })();
                                if let Err(e) = result {
                                    text.set_text(&e);
                                } else {
                                    refresh();
                                }
                            }
                        ));
                        saved_list.append(&row);
                    }
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    page
}
pub fn present(parent: &impl IsA<gtk::Widget>, player: &Rc<Player>) {
    if let Ok(kind) = std::env::var("PROJEKTOR_PROFILE_EDITOR_PREVIEW") {
        editor(
            parent,
            Profile {
                name: "Cinema".into(),
                kind,
                options: Options::new(),
            },
            Rc::new(|| {}),
        );
        return;
    }

    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Perfiles de video y audio"))
        .content_width(760)
        .content_height(820)
        .build();
    dialog.add(&page(player));
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starters_preserve_edits_and_deletions_and_validate() {
        let mut store = Store::default();
        let mut custom = starter_profiles()[0].clone();
        custom.options.insert("contrast".into(), "7".into());
        store.profiles.push(custom.clone());
        assert!(store.add_starters());
        assert_eq!(store.profiles.len(), 3);
        assert_eq!(store.profiles[0], custom);
        for p in &store.profiles {
            validate(p).unwrap();
        }
        store.profiles.pop();
        let mut reopened: Store =
            serde_json::from_slice(&serde_json::to_vec(&store).unwrap()).unwrap();
        assert!(!reopened.add_starters());
        assert_eq!(reopened.profiles.len(), 2);
    }
    #[test]
    fn import_splits_inherits_and_reports_unsupported() {
        let (profiles,warnings)=parse("brightness=2\n[base]\ncontrast=12\nscale=\"lanczos\" # comment\n[cinema]\nprofile=base\ncontrast=20\naf=lavfi=[loudnorm]\nno-deband\nscript=/tmp/untrusted.lua\nprofile-cond=true\n").unwrap();
        let video = profiles
            .iter()
            .find(|p| p.name == "cinema" && p.kind == "video")
            .unwrap();
        assert_eq!(video.options["contrast"], "20");
        assert_eq!(video.options["scale"], "lanczos");
        assert_eq!(video.options["deband"], "no");
        assert_eq!(warnings.len(), 2);
        assert_eq!(profiles.len(), 4);
        assert!(!video.options.contains_key("brightness"));
    }
    #[test]
    fn import_rejects_cycles_missing_parents_and_ambiguous_syntax() {
        assert!(parse("[a]\nprofile=b\n[b]\nprofile=a").is_err());
        assert!(parse("[a]\nprofile=missing").is_err());
        assert!(parse("brightness=\"4").is_err());
        assert!(parse("[invalid").is_err());
    }
    #[test]
    fn definitions_roundtrip_and_validate_with_installed_mpv() {
        let (profiles,_) = parse("[cinema]\nbrightness=5\nscale=lanczos\n[audio]\naudio-normalize-downmix=yes\nreplaygain=track\naf=lavfi=[loudnorm]").unwrap();
        for profile in &profiles {
            validate(profile).unwrap();
        }
        let bytes = serde_json::to_vec(&profiles).unwrap();
        assert_eq!(
            serde_json::from_slice::<Vec<Profile>>(&bytes).unwrap(),
            profiles
        );
        let mut invalid = profiles[0].clone();
        invalid
            .options
            .insert("brightness".into(), "nonsense".into());
        assert!(validate(&invalid).is_err());
    }
}

#[cfg(test)]
mod title_memory_tests {
    use super::*;
    fn store() -> Store {
        Store {
            profiles: vec![
                Profile {
                    name: "Cine".into(),
                    kind: "video".into(),
                    options: [("brightness".into(), "12".into())].into(),
                },
                Profile {
                    name: "Voces".into(),
                    kind: "audio".into(),
                    options: [("replaygain-preamp".into(), "4".into())].into(),
                },
            ],
            titles: BTreeMap::new(),
            presets_initialized: false,
        }
    }
    #[test]
    fn existing_profile_files_load_and_choices_survive_restart() {
        let old: Store = serde_json::from_str(r#"{"profiles":[]}"#).unwrap();
        assert!(old.titles.is_empty());
        let mut saved = store();
        assert!(saved.remember("movie.mkv", "video", Some("Cine".into())));
        assert!(saved.remember("movie.mkv", "audio", Some("Voces".into())));
        assert!(saved.remember("episode1.mkv", "video", None));
        assert!(saved.remember("episode1.mkv", "audio", Some("Voces".into())));
        assert!(!saved.remember("movie.mkv", "audio", Some("Voces".into())));
        let reloaded: Store = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        let player = Player::new().unwrap();
        reloaded.restore(&player, "movie.mkv").unwrap();
        assert_eq!(player.profile_name("video"), "Cine");
        assert_eq!(player.profile_name("audio"), "Voces");
        reloaded.restore(&player, "episode1.mkv").unwrap();
        assert_eq!(player.profile_name("video"), "");
        assert_eq!(player.profile_name("audio"), "Voces");
        reloaded.restore(&player, "episode2.mkv").unwrap();
        assert_eq!(player.profile_name("video"), "");
        assert_eq!(player.profile_name("audio"), "");
        reloaded.restore(&player, "movie.mkv").unwrap();
        assert_eq!(player.profile_name("video"), "Cine");
        player.shutdown();
    }
    #[test]
    fn no_profile_rename_delete_and_missing_profile_are_isolated() {
        let mut saved = store();
        saved.remember("movie", "video", Some("Cine".into()));
        saved.remember("movie", "audio", Some("Voces".into()));
        saved.update_references("video", "Cine", Some("Cinema"));
        assert_eq!(saved.titles["movie"].video.as_deref(), Some("Cinema"));
        assert_eq!(saved.titles["movie"].audio.as_deref(), Some("Voces"));
        let player = Player::new().unwrap();
        assert!(saved.restore(&player, "movie").is_err());
        assert_eq!(player.profile_name("video"), "");
        assert_eq!(player.profile_name("audio"), "Voces");
        saved.update_references("video", "Cinema", None);
        saved.remember("movie", "audio", None);
        saved.restore(&player, "movie").unwrap();
        assert_eq!(player.profile_name("video"), "");
        assert_eq!(player.profile_name("audio"), "");
        player.shutdown();
    }
}
