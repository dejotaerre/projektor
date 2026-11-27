fn main() {
    let mpv = pkg_config::probe_library("mpv").expect("Se necesita libmpv");
    pkg_config::probe_library("egl").expect("Se necesita EGL");
    let mut builder = bindgen::Builder::default()
        .header_contents(
            "projektor-mpv.h",
            "#include <mpv/client.h>\n#include <mpv/render_gl.h>",
        )
        .allowlist_function("mpv_.*")
        .allowlist_type("mpv_.*")
        .allowlist_var("MPV_.*")
        .layout_tests(false)
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()));
    for path in mpv.include_paths {
        builder = builder.clang_arg(format!("-I{}", path.display()));
    }
    builder
        .generate()
        .expect("No se pudo leer la API de libmpv")
        .write_to_file(std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("mpv.rs"))
        .expect("No se pudieron guardar los bindings");
}
