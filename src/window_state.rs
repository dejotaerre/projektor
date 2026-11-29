use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct WindowState {
    width: i32,
    height: i32,
    maximized: bool,
}

fn path() -> std::path::PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/state"))
        .join("projektor/window.json")
}

fn save(window: &adw::ApplicationWindow) {
    // GTK conserva el tamaño normal incluso al maximizar o entrar en pantalla completa.
    let (width, height) = window.default_size();
    if width <= 0 || height <= 0 {
        return;
    }
    let state = WindowState {
        width,
        height,
        maximized: window.is_maximized(),
    };
    let target = path();
    let temp = target.with_extension("json.tmp");
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        std::fs::create_dir_all(target.parent().unwrap())?;
        std::fs::write(&temp, serde_json::to_vec(&state)?)?;
        std::fs::rename(&temp, &target)?;
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("No se pudo guardar el estado de la ventana: {error}");
        let _ = std::fs::remove_file(temp);
    }
}

pub fn install(window: &adw::ApplicationWindow, app: &adw::Application) {
    // Las vistas de prueba no deben cambiar las preferencias de la ventana real.
    if std::env::var_os("PROJEKTOR_SELF_TEST").is_some()
        || std::env::var_os("PROJEKTOR_LAYOUT_PREVIEW").is_some()
    {
        return;
    }
    if let Ok(bytes) = std::fs::read(path())
        && let Ok(state) = serde_json::from_slice::<WindowState>(&bytes)
        && state.width > 0
        && state.height > 0
    {
        window.set_default_size(state.width, state.height);
        if state.maximized {
            window.maximize();
        }
    }
    window.connect_close_request(|window| {
        save(window);
        glib::Propagation::Proceed
    });
    app.connect_shutdown(glib::clone!(
        #[weak]
        window,
        move |_| save(&window)
    ));
}
