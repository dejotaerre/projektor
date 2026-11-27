use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
static ACTIVE: AtomicU8 = AtomicU8::new(0);
thread_local! {
    static SOURCES: std::cell::RefCell<BTreeMap<String, String>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}
type Catalog = BTreeMap<String, BTreeMap<String, String>>;
fn language_for(locale: &str) -> &'static str {
    let locale = locale.to_lowercase().replace('-', "_");
    if locale.starts_with("es_") || locale == "es" {
        "es"
    } else if locale.starts_with("pt_br") {
        "pt_BR"
    } else {
        "en"
    }
}
fn selected_language(choice: u32, locale: &str) -> &'static str {
    match choice {
        1 => "es",
        2 => "en",
        3 => "pt_BR",
        _ => language_for(locale),
    }
}
pub fn configured_language(choice: u32) -> &'static str {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|s| !s.is_empty()))
        .unwrap_or_default();
    selected_language(choice, &locale)
}
pub fn language() -> &'static str {
    match ACTIVE.load(Ordering::Relaxed) {
        1 => return "es",
        2 => return "en",
        3 => return "pt_BR",
        _ => {}
    }
    static LANGUAGE: OnceLock<&'static str> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        if let Ok(locale) = std::env::var("PROJEKTOR_LANGUAGE") {
            return language_for(&locale);
        }
        let path = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| gtk::glib::home_dir().join(".config"))
            .join("projektor/settings.json");
        let choice = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|value| value["interface_language"].as_u64())
            .unwrap_or(0) as u32;
        configured_language(choice)
    })
}
pub fn apply_language(choice: u32) {
    let next = configured_language(choice);
    if language() == next {
        return;
    }
    let sources = SOURCES.with(|values| values.borrow().clone());
    ACTIVE.store(
        match next {
            "es" => 1,
            "pt_BR" => 3,
            _ => 2,
        },
        Ordering::Relaxed,
    );
    fn update(widget: &gtk::Widget, sources: &BTreeMap<String, String>) {
        use adw::prelude::*;
        for name in [
            "label",
            "title",
            "subtitle",
            "description",
            "tooltip-text",
            "placeholder-text",
            "heading",
            "body",
        ] {
            if let Some(spec) = widget.find_property(name)
                && spec.value_type() == String::static_type()
                && spec.flags().contains(gtk::glib::ParamFlags::READWRITE)
                && let Some(value) = widget.property::<Option<String>>(name)
            {
                if let Some(source) = sources.get(&value) {
                    widget.set_property(name, text(source));
                } else if name == "label"
                    && widget
                        .downcast_ref::<gtk::Label>()
                        .is_some_and(|label| label.uses_markup())
                {
                    // Conserva el marcado de las fichas y traduce sus encabezados.
                    let fragment = |value: &str| {
                        let trimmed = value.trim();
                        let base = trimmed.trim_end_matches(':');
                        if let Some(source) = sources.get(base) {
                            let leading = value.len() - value.trim_start().len();
                            let trailing = value.trim_end().len();
                            format!(
                                "{}{}{}{}",
                                &value[..leading],
                                text(source),
                                if trimmed.ends_with(':') { ":" } else { "" },
                                &value[trailing..]
                            )
                        } else {
                            value.to_string()
                        }
                    };
                    let mut output = String::new();
                    for (index, part) in value.split('>').enumerate() {
                        if index > 0 {
                            output.push('>');
                        }
                        if let Some((visible, tail)) = part.split_once('<') {
                            output.push_str(&fragment(visible));
                            output.push('<');
                            output.push_str(tail);
                        } else {
                            output.push_str(&fragment(part));
                        }
                    }
                    widget.set_property(name, output);
                }
            }
        }
        let model = if let Some(row) = widget.downcast_ref::<adw::ComboRow>() {
            row.model()
        } else if let Some(dropdown) = widget.downcast_ref::<gtk::DropDown>() {
            dropdown.model()
        } else {
            None
        };
        if let Some(model) = model.and_downcast::<gtk::StringList>() {
            for index in 0..model.n_items() {
                if let Some(value) = model.string(index)
                    && let Some(source) = sources.get(value.as_str())
                {
                    let translated = text(source);
                    if translated != value {
                        model.splice(index, 1, &[&translated]);
                    }
                }
            }
        }
        widget.queue_draw();
        let mut child = widget.first_child();
        while let Some(current) = child {
            child = current.next_sibling();
            update(&current, sources);
        }
    }
    for window in gtk::Window::list_toplevels() {
        update(&window, &sources);
    }
}
fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../resources/translations.json"))
            .expect("Catálogo de idiomas inválido")
    })
}
pub fn text(source: &str) -> String {
    let result = render(source);
    if !source.is_empty() {
        SOURCES.with(|sources| {
            sources
                .borrow_mut()
                .insert(result.clone(), source.to_string());
        });
    }
    result
}
fn render(source: &str) -> String {
    if language() == "es" {
        return catalog()
            .get(source)
            .and_then(|entry| entry.get("es"))
            .cloned()
            .unwrap_or_else(|| source.to_string());
    }
    if let Some(entry) = catalog().get(source) {
        return entry
            .get(language())
            .or_else(|| entry.get("en"))
            .cloned()
            .unwrap_or_else(|| source.into());
    }
    if let Some(base) = source.strip_suffix(':')
        && catalog().contains_key(base)
    {
        return format!("{}:", text(base));
    }
    if source.contains(" · ") {
        return source
            .split(" · ")
            .map(text)
            .collect::<Vec<_>>()
            .join(" · ");
    }
    if !source.trim().is_empty() && source.trim() != source {
        let leading = source.len() - source.trim_start().len();
        let trailing = source.trim_end().len();
        return format!(
            "{}{}{}",
            &source[..leading],
            text(source.trim()),
            &source[trailing..]
        );
    }
    // Traduce mensajes con valores variables sin traducir nombres de archivos o películas.
    for (template, entry) in catalog().iter().filter(|(key, _)| key.contains("{}")) {
        let parts: Vec<_> = template.split("{}").collect();
        if parts[0].is_empty() && parts.last() == Some(&"") {
            continue;
        }
        let Some(mut rest) = source.strip_prefix(parts[0]) else {
            continue;
        };
        let mut values = Vec::new();
        let mut matched = true;
        for (i, part) in parts.iter().enumerate().skip(1) {
            if i == parts.len() - 1 {
                if let Some(value) = rest.strip_suffix(part) {
                    values.push(value);
                    rest = "";
                } else {
                    matched = false;
                    break;
                }
            } else if let Some(position) = rest.find(part) {
                values.push(&rest[..position]);
                rest = &rest[position + part.len()..];
            } else {
                matched = false;
                break;
            }
        }
        if matched && rest.is_empty() {
            let translated = entry.get(language()).or_else(|| entry.get("en")).unwrap();
            let mut output = String::new();
            for (i, part) in translated.split("{}").enumerate() {
                if i > 0 {
                    output.push_str(&text(values[i - 1]));
                }
                output.push_str(part);
            }
            return output;
        }
    }
    source.to_string()
}
pub fn strings(values: &[&str]) -> gtk::StringList {
    let values: Vec<_> = values.iter().map(|s| text(s)).collect();
    gtk::StringList::new(&values.iter().map(String::as_str).collect::<Vec<_>>())
}
pub fn dropdown(values: &[&str]) -> gtk::DropDown {
    gtk::DropDown::new(Some(strings(values)), None::<gtk::Expression>)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_interface_language_overrides_system_locale() {
        assert_eq!(selected_language(0, "es_UY.UTF-8"), "es");
        assert_eq!(selected_language(2, "es_UY.UTF-8"), "en");
        assert_eq!(selected_language(3, "en_US.UTF-8"), "pt_BR");
        assert_eq!(selected_language(1, "pt_BR.UTF-8"), "es");
        assert_eq!(selected_language(0, "fr_FR.UTF-8"), "en");
    }
    #[test]
    fn locale_selection() {
        assert_eq!(language_for("es_UY.UTF-8"), "es");
        assert_eq!(language_for("es-ES"), "es");
        assert_eq!(language_for("pt_BR.UTF-8"), "pt_BR");
        for locale in ["pt_PT.UTF-8", "en_US", "de_DE", "C", ""] {
            assert_eq!(language_for(locale), "en");
        }
    }
    #[test]
    fn translated_labels_and_variable_messages() {
        let (home, remaining) = match language() {
            "es" => ("Inicio", "Faltan 1 h 02 min"),
            "pt_BR" => ("Início", "Faltam 1 h 02 min"),
            _ => ("Home", "1 h 02 min remaining"),
        };
        assert_eq!(text("Inicio"), home);
        assert_eq!(text("Faltan 1 h 02 min"), remaining);
        assert_eq!(text("An arbitrary movie title"), "An arbitrary movie title");
    }
    #[test]
    fn osd_and_details_translate_composed_values() {
        let (track, born, muted, folders) = match language() {
            "es" => (
                "Audio: 1 · Sin idioma · AAC · Por defecto",
                "Nacimiento: 1964",
                "Volumen 45% · Silenciado",
                "Películas · 10 archivos · 10 videos encontrados",
            ),
            "pt_BR" => (
                "Áudio: 1 · Idioma desconhecido · AAC · Padrão",
                "Nascimento: 1964",
                "Volume 45% · Sem som",
                "Filmes · 10 arquivos · 10 vídeos encontrados",
            ),
            _ => (
                "Audio: 1 · Unknown language · AAC · Default",
                "Born: 1964",
                "Volume 45% · Muted",
                "Movies · 10 files · 10 videos found",
            ),
        };
        assert_eq!(text("Audio: 1 · Sin idioma · AAC · Por defecto"), track);
        assert_eq!(text("Nacimiento: 1964"), born);
        assert_eq!(text("Volumen 45% · Silenciado"), muted);
        assert_eq!(
            text("Películas · 10 archivos · 10 videos encontrados"),
            folders
        );
    }
    #[test]
    fn catalog_has_english_fallback_and_matching_placeholders() {
        for (source, entries) in catalog() {
            for lang in ["en", "pt_BR"] {
                assert!(!entries[lang].is_empty(), "{source}");
                assert_eq!(
                    source.matches("{}").count(),
                    entries[lang].matches("{}").count(),
                    "{source}"
                );
            }
        }
    }
}
