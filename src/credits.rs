use crate::{i18n, mpv::Player};
use gtk::{glib, prelude::*};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc};

pub struct Credits {
    path: PathBuf,
    marks: HashMap<String, f64>,
}
impl Credits {
    fn load() -> Self {
        let path = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| glib::home_dir().join(".local/state"))
            .join("projektor/credits.json");
        let marks = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, marks }
    }
    pub fn reached(&self, path: &str, position: f64) -> bool {
        self.marks
            .get(path)
            .is_some_and(|mark| mark.is_finite() && *mark > 0.0 && position >= *mark)
    }
    fn save(&mut self, path: &str, value: Option<f64>) -> Result<(), String> {
        let mut marks = self.marks.clone();
        if let Some(value) = value {
            marks.insert(path.to_owned(), value);
        } else {
            marks.remove(path);
        }
        std::fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(
            &temp,
            serde_json::to_vec_pretty(&marks).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(temp, &self.path).map_err(|e| e.to_string())?;
        self.marks = marks;
        Ok(())
    }
}

pub fn install(row: &gtk::Box, player: &Rc<Player>) -> Rc<RefCell<Credits>> {
    let marks = Rc::new(RefCell::new(Credits::load()));
    let button = gtk::MenuButton::builder()
        .icon_name("alarm-symbolic")
        .build();
    button.set_tooltip_text(Some(&i18n::text("Inicio de los créditos")));
    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    for side in [0, 1, 2, 3] {
        match side {
            0 => content.set_margin_top(12),
            1 => content.set_margin_bottom(12),
            2 => content.set_margin_start(12),
            _ => content.set_margin_end(12),
        }
    }
    let status = gtk::Label::new(None);
    let mark = gtk::Button::with_label(&i18n::text("Los créditos comienzan aquí"));
    let remove = gtk::Button::with_label(&i18n::text("Quitar marca de créditos"));
    content.append(&status);
    content.append(&mark);
    content.append(&remove);
    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));
    row.append(&button);
    popover.connect_show(glib::clone!(
        #[strong]
        player,
        #[strong]
        marks,
        #[weak]
        status,
        #[weak]
        mark,
        #[weak]
        remove,
        move |_| {
            let state = player.state();
            let value = marks.borrow().marks.get(&state.path).copied();
            status.set_text(
                &value
                    .map(|v| {
                        format!(
                            "{} · {:02}:{:02}:{:02}",
                            i18n::text("Inicio de los créditos"),
                            v as u64 / 3600,
                            v as u64 / 60 % 60,
                            v as u64 % 60
                        )
                    })
                    .unwrap_or_else(|| i18n::text("Sin marca de créditos")),
            );
            mark.set_sensitive(
                !state.path.is_empty() && state.position > 0.0 && state.position < state.duration,
            );
            remove.set_sensitive(value.is_some());
        }
    ));
    for (action, clear) in [(mark, false), (remove, true)] {
        action.connect_clicked(glib::clone!(
            #[strong]
            player,
            #[strong]
            marks,
            #[weak]
            status,
            #[weak]
            popover,
            move |_| {
                let state = player.state();
                if state.path.is_empty() {
                    return;
                }
                if !clear
                    && (!state.position.is_finite()
                        || state.position <= 0.0
                        || state.position >= state.duration)
                {
                    return;
                }
                match marks
                    .borrow_mut()
                    .save(&state.path, if clear { None } else { Some(state.position) })
                {
                    Ok(()) => popover.popdown(),
                    Err(error) => {
                        status.set_text(&format!("{}: {error}", i18n::text("No se pudo guardar")))
                    }
                }
            }
        ));
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_persist_and_can_be_removed() {
        let path =
            std::env::temp_dir().join(format!("projektor-credits-{}.json", std::process::id()));
        let mut credits = Credits {
            path: path.clone(),
            marks: HashMap::new(),
        };
        credits.save("movie", Some(120.0)).unwrap();
        credits.marks = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(!credits.reached("movie", 119.9));
        assert!(credits.reached("movie", 120.0));
        assert!(!credits.reached("other", 150.0));
        credits.save("movie", None).unwrap();
        assert!(!credits.reached("movie", 150.0));
        std::fs::remove_file(path).unwrap();
    }
}
