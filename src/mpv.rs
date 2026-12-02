use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[allow(
    non_camel_case_types,
    non_upper_case_globals,
    non_snake_case,
    dead_code,
    unused_imports
)]
mod ffi {
    include!(concat!(env!("OUT_DIR"), "/mpv.rs"));
}
use ffi::*;

#[derive(Clone, Debug)]
pub struct Track {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub external_filename: String,
}
#[derive(Clone, Default, Debug)]
pub struct State {
    pub path: String,
    pub load_generation: u64,
    pub loaded: bool,
    pub title: String,
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    pub muted: bool,
    pub idle: bool,
    pub eof: bool,
    pub hwdec: String,
    pub audio: Vec<Track>,
    pub subtitles: Vec<Track>,
    pub aid: String,
    pub sid: String,
    pub error: String,
    pub playlist_count: usize,
    pub dropped: String,
    pub statistics: Vec<(String, String)>,
}
struct Handle(*mut mpv_handle, AtomicBool);
impl Handle {
    fn close(&self) {
        if !self.1.swap(true, Ordering::AcqRel) {
            unsafe {
                mpv_terminate_destroy(self.0);
            }
        }
    }
}
// libmpv permite compartir el cliente entre hilos; las operaciones normales se ejecutan en el trabajador.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        self.close();
    }
}

type ProfileState =
    std::collections::HashMap<String, (String, std::collections::BTreeMap<String, String>)>;

pub struct Player {
    profile_state: std::cell::RefCell<ProfileState>,
    profile_target: std::cell::RefCell<String>,
    core: Arc<Handle>,
    sender: mpsc::Sender<Vec<String>>,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: std::cell::RefCell<Option<thread::JoinHandle<()>>>,
}
fn error(code: i32) -> String {
    unsafe {
        CStr::from_ptr(mpv_error_string(code))
            .to_string_lossy()
            .into_owned()
    }
}
fn check(code: i32) -> Result<(), String> {
    if code < 0 { Err(error(code)) } else { Ok(()) }
}
fn get(core: &Handle, name: &str) -> String {
    let name = CString::new(name).unwrap();
    unsafe {
        let value = mpv_get_property_string(core.0, name.as_ptr());
        if value.is_null() {
            return String::new();
        }
        let result = CStr::from_ptr(value).to_string_lossy().into_owned();
        mpv_free(value.cast());
        result
    }
}
fn profile_get(core: &Handle, key: &str) -> Result<String, String> {
    let key = CString::new(format!("options/{key}")).map_err(|e| e.to_string())?;
    unsafe {
        let value = mpv_get_property_string(core.0, key.as_ptr());
        if value.is_null() {
            return Err(format!(
                "{}: {}",
                crate::i18n::text("Ajuste no compatible"),
                key.to_string_lossy()
            ));
        }
        let result = CStr::from_ptr(value).to_string_lossy().into_owned();
        mpv_free(value.cast());
        Ok(result)
    }
}
fn profile_set(core: &Handle, key: &str, value: &str) -> Result<(), String> {
    let name = CString::new(format!("options/{key}")).map_err(|e| e.to_string())?;
    let value = CString::new(value).map_err(|e| e.to_string())?;
    check(unsafe { mpv_set_property_string(core.0, name.as_ptr(), value.as_ptr()) })
        .map_err(|e| format!("{key}: {e}"))
}
pub fn validate_profile_options(
    options: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let raw = unsafe { mpv_create() };
    if raw.is_null() {
        return Err("libmpv unavailable".into());
    }
    let core = Handle(raw, AtomicBool::new(false));
    for (key, value) in [
        ("config", "no"),
        ("vo", "null"),
        ("ao", "null"),
        ("load-scripts", "no"),
        ("terminal", "no"),
    ] {
        let key = CString::new(key).unwrap();
        let value = CString::new(value).unwrap();
        check(unsafe { mpv_set_option_string(raw, key.as_ptr(), value.as_ptr()) })?;
    }
    check(unsafe { mpv_initialize(raw) })?;
    for (key, value) in options {
        profile_set(&core, key, value)?;
    }
    Ok(())
}
pub fn track_language(language: &str, title: &str) -> String {
    fn known(value: &str) -> Option<&'static str> {
        match value {
            "es" | "spa" | "spanish" | "español" => Some("Español"),
            "en" | "eng" | "english" | "inglés" => Some("Inglés"),
            "pt" | "por" | "portuguese" | "português" => Some("Portugués"),
            "fr" | "fra" | "fre" | "french" => Some("Francés"),
            "de" | "deu" | "ger" | "german" => Some("Alemán"),
            "it" | "ita" | "italian" => Some("Italiano"),
            "ja" | "jpn" | "japanese" => Some("Japonés"),
            _ => None,
        }
    }
    let language = language.trim().to_lowercase();
    if let Some(name) = known(&language) {
        return name.into();
    }
    // Los nombres de subtítulos externos suelen incluir el idioma, por ejemplo .spa.srt.
    for token in title.to_lowercase().split(|c: char| !c.is_alphabetic()) {
        if let Some(name) = known(token) {
            return name.into();
        }
    }
    if language.is_empty() || language == "und" || language == "sin idioma" {
        "Por defecto".into()
    } else {
        language
    }
}
pub fn number_duplicate_languages(labels: &mut [String]) {
    let mut totals = std::collections::HashMap::new();
    for label in labels.iter() {
        *totals.entry(label.clone()).or_insert(0usize) += 1;
    }
    let mut seen = std::collections::HashMap::new();
    for label in labels {
        if totals[label] > 1 {
            let number = seen.entry(label.clone()).or_insert(0usize);
            *number += 1;
            *label = format!("{label} {number}");
        }
    }
}
fn tracks(core: &Handle, kind: &str) -> Vec<Track> {
    let count = get(core, "track-list/count").parse::<usize>().unwrap_or(0);
    let mut tracks: Vec<Track> = (0..count)
        .filter_map(|i| {
            let prefix = format!("track-list/{i}");
            if get(core, &format!("{prefix}/type")) != kind {
                return None;
            }
            let id = get(core, &format!("{prefix}/id"));
            let language = get(core, &format!("{prefix}/lang"));
            let title = get(core, &format!("{prefix}/title"));
            let detail = track_language(&language, &title);
            Some(Track {
                external_filename: get(core, &format!("{prefix}/external-filename")),
                detail,
                label: format!(
                    "{id} · {}{}",
                    if language.is_empty() {
                        "Sin idioma"
                    } else {
                        &language
                    },
                    if title.is_empty() {
                        String::new()
                    } else {
                        format!(" · {title}")
                    }
                ),
                id,
            })
        })
        .collect();
    let mut labels: Vec<_> = tracks.iter().map(|track| track.detail.clone()).collect();
    number_duplicate_languages(&mut labels);
    for (track, label) in tracks.iter_mut().zip(labels) {
        track.detail = label;
    }
    tracks
}
pub fn inspect(path: &str, audio_language: u32, subtitle_language: u32) -> Result<State, String> {
    let raw = unsafe { mpv_create() };
    if raw.is_null() {
        return Err("No se pudo inspeccionar el archivo".into());
    }
    let core = Handle(raw, AtomicBool::new(false));
    let languages = ["", "es-419,es-MX,spa,es", "eng,en"];
    for (name, value) in [
        ("config", "no"),
        ("terminal", "no"),
        ("vo", "null"),
        ("ao", "null"),
        ("pause", "yes"),
        ("idle", "yes"),
        ("load-scripts", "no"),
        ("sub-auto", "fuzzy"),
        ("alang", languages[audio_language.min(2) as usize]),
        ("slang", languages[subtitle_language.min(2) as usize]),
    ] {
        let (name, value) = (CString::new(name).unwrap(), CString::new(value).unwrap());
        check(unsafe { mpv_set_option_string(raw, name.as_ptr(), value.as_ptr()) })?;
    }
    check(unsafe { mpv_initialize(raw) })?;
    let args = [
        CString::new("loadfile").unwrap(),
        CString::new(path).map_err(|e| e.to_string())?,
    ];
    let mut pointers = vec![args[0].as_ptr(), args[1].as_ptr(), ptr::null()];
    check(unsafe { mpv_command_async(raw, 0, pointers.as_mut_ptr()) })?;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let event = unsafe { &*mpv_wait_event(raw, 0.1) };
        if event.event_id == mpv_event_id_MPV_EVENT_FILE_LOADED {
            return Ok(State {
                path: path.into(),
                loaded: true,
                audio: tracks(&core, "audio"),
                subtitles: tracks(&core, "sub"),
                aid: get(&core, "aid"),
                sid: get(&core, "sid"),
                duration: get(&core, "duration").parse().unwrap_or(0.0),
                ..Default::default()
            });
        }
        if event.event_id == mpv_event_id_MPV_EVENT_END_FILE {
            return Err("No se pudo leer el archivo".into());
        }
    }
    Err("Se agotó el tiempo para leer las pistas".into())
}

impl Player {
    pub fn new() -> Result<Self, String> {
        let raw = unsafe { mpv_create() };
        if raw.is_null() {
            return Err("No se pudo crear libmpv".into());
        }
        let core = Arc::new(Handle(raw, AtomicBool::new(false)));
        for (name, value) in [
            ("config", "no"),
            ("terminal", "no"),
            ("vo", "libmpv"),
            ("hwdec", "auto-safe"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("input-default-bindings", "no"),
            ("osc", "no"),
            ("load-scripts", "no"),
            ("volume", "60"),
            ("slang", "es-419,es-MX,spa,es"),
            ("sub-auto", "fuzzy"),
        ] {
            let (name, value) = (CString::new(name).unwrap(), CString::new(value).unwrap());
            check(unsafe { mpv_set_option_string(raw, name.as_ptr(), value.as_ptr()) })?;
        }
        check(unsafe { mpv_initialize(raw) })?;
        unsafe {
            mpv_request_log_messages(raw, c"warn".as_ptr());
        }
        let (sender, receiver) = mpsc::channel::<Vec<String>>();
        let state = Arc::new(Mutex::new(State {
            idle: true,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_core, thread_state, thread_stop) = (core.clone(), state.clone(), stop.clone());
        let worker = thread::spawn(move || {
            let mut failure = String::new();
            let mut statistics = Vec::new();
            let mut load_generation = 0;
            let mut loaded = false;
            let mut last = Instant::now() - Duration::from_secs(1);
            loop {
                if thread_stop.load(Ordering::Acquire) {
                    break;
                }
                for command in receiver.try_iter() {
                    if command
                        .first()
                        .is_some_and(|c| c == "__projektor_statistics")
                    {
                        statistics = [
                            ("Resolución de video", "video-params/w"),
                            ("Relación de aspecto", "video-params/aspect"),
                            ("FPS del video", "container-fps"),
                            ("Códec de video", "video-codec"),
                            ("Formato de píxel", "video-params/pixelformat"),
                            ("Decodificación por hardware", "hwdec-current"),
                            ("Fotogramas perdidos", "frame-drop-count"),
                            ("Códec de audio", "audio-codec-name"),
                            ("Canales de audio", "audio-params/channels"),
                            ("Frecuencia de audio (Hz)", "audio-params/samplerate"),
                            ("Búfer disponible (s)", "demuxer-cache-duration"),
                        ]
                        .into_iter()
                        .filter_map(|(label, property)| {
                            let mut value = get(&thread_core, property);
                            if property == "video-params/w" && !value.is_empty() {
                                value =
                                    format!("{} × {}", value, get(&thread_core, "video-params/h"));
                            }
                            (!value.is_empty()).then(|| (label.to_owned(), value))
                        })
                        .collect();
                        continue;
                    }

                    if std::env::var_os("PROJEKTOR_SELF_TEST").is_some() {
                        eprintln!("TEST_COMMAND {command:?}");
                    }
                    if command.first().is_some_and(|c| c == "loadfile") {
                        failure.clear();
                        statistics.clear();
                        loaded = false;
                    }
                    let args: Result<Vec<_>, _> =
                        command.iter().map(|s| CString::new(s.as_str())).collect();
                    match args {
                        Ok(args) => {
                            let mut pointers: Vec<_> = args.iter().map(|s| s.as_ptr()).collect();
                            pointers.push(ptr::null());
                            if let Err(e) = check(unsafe {
                                mpv_command_async(thread_core.0, 0, pointers.as_mut_ptr())
                            }) {
                                failure = e;
                            }
                        }
                        Err(_) => failure = "El argumento contiene un carácter nulo".into(),
                    }
                }
                unsafe {
                    let event = &*mpv_wait_event(thread_core.0, 0.025);
                    if event.event_id == mpv_event_id_MPV_EVENT_FILE_LOADED {
                        let path = get(&thread_core, "path");
                        let aspect = get(&thread_core, "video-params/aspect")
                            .parse::<f64>()
                            .unwrap_or(0.0);
                        let position =
                            crate::settings::Settings::load().position_for_aspect(&path, aspect);
                        let _ = profile_set(&thread_core, "sub-pos", &position.to_string());
                        load_generation += 1;
                        loaded = true;
                    }
                    if event.event_id == mpv_event_id_MPV_EVENT_END_FILE {
                        loaded = false;
                    }
                    if event.error < 0 {
                        failure = error(event.error);
                    }
                    if event.event_id == mpv_event_id_MPV_EVENT_END_FILE && !event.data.is_null() {
                        let end = &*event.data.cast::<mpv_event_end_file>();
                        if end.error < 0 {
                            failure =
                                format!("No se pudo reproducir el archivo: {}", error(end.error));
                        }
                    }
                    if event.event_id == mpv_event_id_MPV_EVENT_LOG_MESSAGE && !event.data.is_null()
                    {
                        let log = &*event.data.cast::<mpv_event_log_message>();
                        eprint!("libmpv: {}", CStr::from_ptr(log.text).to_string_lossy());
                    }
                }
                if last.elapsed() >= Duration::from_millis(100) {
                    let value = State {
                        path: get(&thread_core, "path"),
                        load_generation,
                        loaded,
                        title: get(&thread_core, "media-title"),
                        position: get(&thread_core, "time-pos").parse().unwrap_or(0.0),
                        duration: get(&thread_core, "duration").parse().unwrap_or(0.0),
                        paused: get(&thread_core, "pause") == "yes",
                        muted: get(&thread_core, "mute") == "yes",
                        idle: get(&thread_core, "idle-active") == "yes",
                        eof: get(&thread_core, "eof-reached") == "yes",
                        hwdec: get(&thread_core, "hwdec-current"),
                        audio: tracks(&thread_core, "audio"),
                        subtitles: tracks(&thread_core, "sub"),
                        aid: get(&thread_core, "aid"),
                        sid: get(&thread_core, "sid"),
                        error: failure.clone(),
                        playlist_count: get(&thread_core, "playlist-count").parse().unwrap_or(0),
                        dropped: get(&thread_core, "frame-drop-count"),
                        statistics: statistics.clone(),
                    };
                    *thread_state.lock().unwrap() = value;
                    last = Instant::now();
                }
            }
        });
        Ok(Self {
            profile_state: Default::default(),
            profile_target: Default::default(),
            core,
            sender,
            state,
            stop,
            worker: std::cell::RefCell::new(Some(worker)),
        })
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.borrow_mut().take() {
            let _ = worker.join();
        }
        self.core.close();
    }
    pub fn command(&self, args: &[&str]) {
        let _ = self
            .sender
            .send(args.iter().map(|s| s.to_string()).collect());
    }
    pub fn subtitle_position(&self) -> f64 {
        get(&self.core, "sub-pos").parse().unwrap_or(100.0)
    }
    pub fn capture_frame(&self) -> Result<std::path::PathBuf, String> {
        let directory = gtk::glib::user_special_dir(gtk::glib::UserDirectory::Pictures)
            .unwrap_or_else(|| gtk::glib::home_dir().join("Pictures"))
            .join("Projektor");
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path = directory.join(format!("projektor-{stamp}.png"));
        self.command(&["screenshot-to-file", &path.to_string_lossy(), "video"]);
        Ok(path)
    }
    pub fn profile_target(&self) -> String {
        self.profile_target.borrow().clone()
    }
    pub fn profile_name(&self, kind: &str) -> String {
        self.profile_state
            .borrow()
            .get(kind)
            .map(|p| p.0.clone())
            .unwrap_or_default()
    }
    pub fn apply_av_profile(
        &self,
        kind: &str,
        profile: Option<&crate::profiles::Profile>,
    ) -> Result<(), String> {
        if self.core.1.load(Ordering::Acquire) {
            return Err("Player closed".into());
        }
        if let Some(profile) = profile {
            crate::profiles::validate(profile)?;
        }
        let mut states = self.profile_state.borrow_mut();
        let (_, mut baseline) = states.get(kind).cloned().unwrap_or_default();
        let options = profile.map(|p| p.options.clone()).unwrap_or_default();
        let mut before = std::collections::BTreeMap::new();
        for key in baseline.keys().chain(options.keys()) {
            before.insert(key.clone(), profile_get(&self.core, key)?);
        }
        for (key, current) in &before {
            baseline
                .entry(key.clone())
                .or_insert_with(|| current.clone());
        }
        let mut desired = baseline.clone();
        desired.extend(options);
        for (key, value) in desired {
            if let Err(error) = profile_set(&self.core, &key, &value) {
                let mut rollback = Vec::new();
                for (key, value) in &before {
                    if let Err(e) = profile_set(&self.core, key, value) {
                        rollback.push(e);
                    }
                }
                return Err(if rollback.is_empty() {
                    error
                } else {
                    format!("{error}; restore: {}", rollback.join(", "))
                });
            }
        }
        if let Some(profile) = profile {
            states.insert(kind.into(), (profile.name.clone(), baseline));
        } else {
            states.remove(kind);
        }
        Ok(())
    }
    pub fn load_at(&self, path: &str, seconds: f64) -> Result<(), String> {
        *self.profile_target.borrow_mut() = path.into();
        let restored = crate::profiles::restore_for_title(self, path);
        let start = format!("start={},aid=auto,sid=auto", seconds.max(0.0));
        self.command(&["loadfile", path, "replace", "-1", &start]);
        self.command(&["set", "pause", "no"]);
        restored
    }
    pub fn cast_track(&self, kind: &str) -> (i64, String) {
        let property = if kind == "audio" { "aid" } else { "sid" };
        let selected = get(&self.core, property);
        let count = get(&self.core, "track-list/count")
            .parse::<usize>()
            .unwrap_or(0);
        for i in 0..count {
            let prefix = format!("track-list/{i}");
            if get(&self.core, &format!("{prefix}/type")) == kind
                && get(&self.core, &format!("{prefix}/id")) == selected
            {
                return (
                    get(&self.core, &format!("{prefix}/ff-index"))
                        .parse()
                        .unwrap_or(-1),
                    get(&self.core, &format!("{prefix}/external-filename")),
                );
            }
        }
        (-1, String::new())
    }
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.borrow_mut().take() {
            let _ = worker.join();
        }
    }
}

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
}
unsafe extern "C" fn resolve(_: *mut c_void, name: *const c_char) -> *mut c_void {
    unsafe { eglGetProcAddress(name) }
}
unsafe extern "C" fn updated(data: *mut c_void) {
    unsafe {
        (&*data.cast::<AtomicBool>()).store(true, Ordering::Release);
    }
}
pub struct Renderer {
    context: *mut mpv_render_context,
    dirty: Box<AtomicBool>,
    _core: Arc<Handle>,
    pub frames: u64,
    pub sampled_color: bool,
}
impl Renderer {
    // El llamador mantiene actual el mismo contexto GL durante creación, renderizado y destrucción.
    pub unsafe fn new(player: &Player) -> Result<Self, String> {
        gl::load_with(|name| unsafe {
            eglGetProcAddress(CString::new(name).unwrap().as_ptr()).cast_const()
        });
        let mut init = mpv_opengl_init_params {
            get_proc_address: Some(resolve),
            get_proc_address_ctx: ptr::null_mut(),
        };
        let mut params = [
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&mut init as *mut mpv_opengl_init_params).cast(),
            },
            mpv_render_param {
                type_: 0,
                data: ptr::null_mut(),
            },
        ];
        let mut context = ptr::null_mut();
        check(unsafe {
            mpv_render_context_create(&mut context, player.core.0, params.as_mut_ptr())
        })?;
        let mut dirty = Box::new(AtomicBool::new(true));
        unsafe {
            mpv_render_context_set_update_callback(
                context,
                Some(updated),
                (&mut *dirty as *mut AtomicBool).cast(),
            );
        }
        Ok(Self {
            context,
            dirty,
            _core: player.core.clone(),
            frames: 0,
            sampled_color: false,
        })
    }
    pub fn needs_redraw(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
    pub unsafe fn render(&mut self, width: i32, height: i32, sample: bool) -> Result<(), String> {
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        let mut fbo = 0;
        unsafe {
            gl::GetIntegerv(gl::FRAMEBUFFER_BINDING, &mut fbo);
            mpv_render_context_update(self.context);
        }
        let mut framebuffer = mpv_opengl_fbo {
            fbo,
            w: width,
            h: height,
            internal_format: 0,
        };
        let mut flip: i32 = 1;
        let mut block: i32 = 0;
        let mut params = [
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_FBO,
                data: (&mut framebuffer as *mut mpv_opengl_fbo).cast(),
            },
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_FLIP_Y,
                data: (&mut flip as *mut i32).cast(),
            },
            mpv_render_param {
                type_: mpv_render_param_type_MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                data: (&mut block as *mut i32).cast(),
            },
            mpv_render_param {
                type_: 0,
                data: ptr::null_mut(),
            },
        ];
        check(unsafe { mpv_render_context_render(self.context, params.as_mut_ptr()) })?;
        unsafe {
            gl::BindFramebuffer(gl::FRAMEBUFFER, fbo as u32);
        }
        self.frames += 1;
        if sample && !self.sampled_color {
            let mut pixel = [0u8; 4];
            unsafe {
                gl::ReadPixels(
                    width / 3,
                    height / 3,
                    1,
                    1,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    pixel.as_mut_ptr().cast(),
                );
            }
            self.sampled_color = pixel[..3].iter().any(|v| *v > 30);
        }
        Ok(())
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            mpv_render_context_set_update_callback(self.context, None, ptr::null_mut());
            mpv_render_context_free(self.context);
        }
    }
}

#[cfg(test)]
mod av_profile_tests {
    use super::*;
    #[test]
    fn switches_profiles_restores_baseline_and_keeps_audio_separate() {
        let player = Player::new().unwrap();
        let original = profile_get(&player.core, "brightness").unwrap();
        let contrast = profile_get(&player.core, "contrast").unwrap();
        let p = crate::profiles::Profile {
            name: "cinema".into(),
            kind: "video".into(),
            options: [
                ("brightness".into(), "15".into()),
                ("contrast".into(), "10".into()),
            ]
            .into(),
        };
        player.apply_av_profile("video", Some(&p)).unwrap();
        assert_eq!(
            profile_get(&player.core, "brightness")
                .unwrap()
                .parse::<f64>()
                .unwrap(),
            15.0
        );
        let audio = crate::profiles::Profile {
            name: "audio".into(),
            kind: "audio".into(),
            options: [
                ("replaygain-preamp".into(), "3".into()),
                ("af".into(), "lavfi=[loudnorm]".into()),
            ]
            .into(),
        };
        player.apply_av_profile("audio", Some(&audio)).unwrap();
        let next = crate::profiles::Profile {
            name: "second".into(),
            kind: "video".into(),
            options: [("brightness".into(), "5".into())].into(),
        };
        player.apply_av_profile("video", Some(&next)).unwrap();
        assert_eq!(profile_get(&player.core, "contrast").unwrap(), contrast);
        assert_eq!(
            profile_get(&player.core, "replaygain-preamp").unwrap(),
            "3.000000"
        );
        let mut invalid = next.clone();
        invalid
            .options
            .insert("brightness".into(), "not-a-number".into());
        assert!(player.apply_av_profile("video", Some(&invalid)).is_err());
        assert_eq!(
            profile_get(&player.core, "brightness")
                .unwrap()
                .parse::<f64>()
                .unwrap(),
            5.0
        );
        player.apply_av_profile("video", None).unwrap();
        assert_eq!(profile_get(&player.core, "brightness").unwrap(), original);
        player.apply_av_profile("audio", None).unwrap();
        assert_eq!(profile_get(&player.core, "af").unwrap(), "");
        player.shutdown();
    }
}

#[cfg(test)]
mod track_language_tests {
    #[test]
    fn labels_only_show_language() {
        for (language, title, expected) in [
            ("eng", "Surround · AAC · 5.1", "Inglés"),
            ("", "spa.srt", "Español"),
            ("und", "English", "Inglés"),
            ("Sin idioma", "Sin idioma · aac", "Por defecto"),
            ("", "Surround", "Por defecto"),
            ("und", "AAC", "Por defecto"),
            ("Sin idioma", "Sin idioma · mov_text", "Por defecto"),
            ("spa", "Español · Por defecto · Externo", "Español"),
        ] {
            assert_eq!(super::track_language(language, title), expected);
        }
    }
}

#[cfg(test)]
mod numbered_language_tests {
    #[test]
    fn numbers_only_repeated_languages_in_track_order() {
        let mut labels = ["Inglés", "Español", "Inglés", "Francés", "Español"].map(str::to_string);
        super::number_duplicate_languages(&mut labels);
        assert_eq!(
            labels,
            ["Inglés 1", "Español 1", "Inglés 2", "Francés", "Español 2"]
        );
        let mut defaults = ["Por defecto", "Español", "Por defecto"].map(str::to_string);
        super::number_duplicate_languages(&mut defaults);
        assert_eq!(defaults, ["Por defecto 1", "Español", "Por defecto 2"]);
        let mut single = ["Inglés".to_string()];
        super::number_duplicate_languages(&mut single);
        assert_eq!(single, ["Inglés"]);
    }
}
