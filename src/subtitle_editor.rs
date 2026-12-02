use crate::{i18n, mpv::Player, settings::Settings};
use adw::prelude::*;
use gtk::glib;
use std::{
    path::Path,
    process::{Command, Stdio},
    rc::Rc,
    sync::mpsc,
    time::{Duration, SystemTime},
};

#[derive(Clone, Debug, PartialEq)]
struct Stamp(u64, SystemTime);
fn stamp(path: &str) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() > 0).then(|| {
        Stamp(
            meta.len(),
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        )
    })
}
#[derive(Default)]
struct Changes {
    saved: Option<Stamp>,
    pending: Option<Stamp>,
}
impl Changes {
    fn observe(&mut self, current: Option<Stamp>) -> bool {
        let Some(current) = current else {
            self.pending = None;
            return false;
        };
        if self.saved.as_ref() == Some(&current) {
            self.pending = None;
            return false;
        }
        if self.pending.as_ref() == Some(&current) {
            self.saved = Some(current);
            self.pending = None;
            return true;
        }
        self.pending = Some(current);
        false
    }
}
fn editor_command(editor: &str, file: &str) -> Result<Command, String> {
    let args = glib::shell_parse_argv(editor).map_err(|e| e.to_string())?;
    let executable = args
        .first()
        .ok_or_else(|| i18n::text("Configurá un editor de subtítulos."))?;
    let mut command = Command::new(executable);
    command
        .args(&args[1..])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}
fn message(button: &gtk::Button, text: &str) {
    let dialog = adw::AlertDialog::builder()
        .heading(i18n::text("Editar subtítulos"))
        .body(text)
        .build();
    dialog.add_response("close", &i18n::text("Cerrar"));
    dialog.present(Some(button));
}
pub fn install(row: &gtk::Box, player: &Rc<Player>) {
    let button = gtk::Button::from_icon_name("media-view-subtitles-symbolic");
    button.set_tooltip_text(Some(&i18n::text("Editar los subtítulos en uso")));
    row.append(&button);
    button.connect_clicked(glib::clone!(#[strong] player, move |button| {
        let state = player.state();
        let Some(track) = state.subtitles.iter().find(|t| t.id == state.sid) else {
            message(button, &i18n::text("Seleccioná una pista de subtítulos primero.")); return;
        };
        if track.external_filename.is_empty() {
            message(button, &i18n::text("Esta pista está integrada en el video. Para editarla, primero necesitás un archivo de subtítulos externo.")); return;
        }
        if !Path::new(&track.external_filename).is_file() {
            message(button, &i18n::text("El archivo de subtítulos no está disponible.")); return;
        }
        match editor_command(&Settings::load().subtitle_editor, &track.external_filename).and_then(|mut cmd| cmd.spawn().map_err(|e| e.to_string())) {
            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
            Err(error) => message(button, &format!("{}\n{error}", i18n::text("No se pudo abrir el editor. Revisá el comando en Configuración → Subtítulos."))),
        }
    }));
    let (requests, incoming) = mpsc::channel::<(u64, String)>();
    let (changed, results) = mpsc::channel();
    std::thread::spawn(move || {
        let mut target = (0, String::new());
        let mut changes = Changes::default();
        loop {
            match incoming.recv_timeout(Duration::from_millis(500)) {
                Ok(next) => {
                    target = next;
                    changes = Changes {
                        saved: stamp(&target.1),
                        pending: None,
                    };
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if !target.1.is_empty()
                        && changes.observe(stamp(&target.1))
                        && changed.send(target.clone()).is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    let player = player.clone();
    let mut selected = (0, String::new());
    glib::timeout_add_local(
        Duration::from_millis(300),
        glib::clone!(
            #[weak]
            button,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let state = player.state();
                let track = state.subtitles.iter().find(|t| t.id == state.sid);
                let current = (
                    state.load_generation,
                    track
                        .map(|t| t.external_filename.clone())
                        .unwrap_or_default(),
                );
                if current != selected {
                    selected = current.clone();
                    let _ = requests.send(current.clone());
                }
                for edited in results.try_iter() {
                    if edited == current
                        && let Some(track) = track
                    {
                        player.command(&["sub-reload", &track.id]);
                        button.set_tooltip_text(Some(&i18n::text(
                            "Subtítulos recargados. Editar los subtítulos en uso",
                        )));
                    }
                }
                glib::ControlFlow::Continue
            }
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_for_stable_save_and_handles_atomic_replacement() {
        let a = Stamp(10, SystemTime::UNIX_EPOCH);
        let b = Stamp(20, SystemTime::UNIX_EPOCH + Duration::from_secs(1));
        let mut changes = Changes {
            saved: Some(a.clone()),
            pending: None,
        };
        assert!(!changes.observe(Some(a)));
        assert!(!changes.observe(None));
        assert!(!changes.observe(Some(b.clone())));
        assert!(changes.observe(Some(b.clone())));
        assert!(!changes.observe(Some(b)));
    }
    #[test]
    fn passes_filename_as_literal_argument() {
        let command = editor_command("gaupol --new-instance", "/tmp/a $(echo test).srt").unwrap();
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["--new-instance", "/tmp/a $(echo test).srt"]);
        assert!(editor_command("", "/tmp/a.srt").is_err());
    }
}
