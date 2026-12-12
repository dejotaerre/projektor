use crate::progress::{LibraryAction, Progress};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

type CardRefresh = Rc<dyn Fn() -> bool>;
#[derive(Clone)]
struct Play {
    preferences: Rc<RefCell<crate::settings::Settings>>,
    open: Rc<dyn Fn(Item, f64)>,
    progress: Rc<RefCell<Progress>>,
    cards: Rc<RefCell<Vec<CardRefresh>>>,
    changed: gio::SimpleAction,
}
impl Play {
    fn refresh_cards(&self) {
        self.cards.borrow_mut().retain(|refresh| refresh());
    }
}
type OpenMedia = Rc<dyn Fn(String, f64, String)>;
#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct UserData {
    pub playback_position_ticks: f64,
    pub played_percentage: f64,
    pub played: bool,
}
#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Person {
    pub tmdb_id: Option<u64>,
    pub name: String,
    pub role: Option<String>,
    #[serde(rename = "Type")]
    pub kind: String,
    pub local_poster: String,
}
#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Studio {
    pub name: String,
}
#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default, rename_all = "PascalCase")]
pub struct Item {
    pub media_category: String,
    pub artists: Vec<String>,
    pub album: String,
    pub child_count: u32,
    pub added_at: f64,
    pub people: Vec<Person>,
    pub studios: Vec<Studio>,
    pub taglines: Vec<String>,
    pub tags: Vec<String>,
    pub official_rating: String,
    pub production_locations: Vec<String>,
    pub media_streams: Vec<serde_json::Value>,
    pub provider_ids: HashMap<String, String>,
    pub genres: Vec<String>,
    pub original_title: String,
    pub localized_title: String,
    pub english_title: String,
    pub local_title: String,
    pub metadata_provider: String,
    pub metadata_url: String,
    pub metadata_id: String,
    pub local_poster: String,
    pub local_backdrop: String,
    pub season_posters: HashMap<String, String>,
    pub unavailable: bool,
    pub parent_index_number: Option<u32>,
    pub id: String,
    pub name: String,
    #[serde(rename = "Type")]
    pub kind: String,
    pub path: String,
    pub production_year: Option<u32>,
    pub overview: String,
    pub community_rating: Option<f64>,
    pub tmdb_rating: Option<f64>,
    pub source_ratings: HashMap<String, f64>,
    pub run_time_ticks: Option<f64>,
    pub image_tags: HashMap<String, String>,
    pub backdrop_image_tags: Vec<String>,
    pub user_data: UserData,
    pub series_name: String,
    pub series_id: String,
    pub index_number: Option<u32>,
}
impl Item {
    pub fn vintage_scope(&self) -> String {
        if self.kind == "Episode" && !self.series_id.is_empty() {
            format!("vintage-series:{}", self.series_id)
        } else if self.kind == "Episode" && !self.series_name.is_empty() {
            format!("vintage-series-name:{}", self.series_name)
        } else {
            self.local_path().unwrap_or_else(|| self.path.clone())
        }
    }
    fn matches_search(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        [
            &self.name,
            &self.original_title,
            &self.localized_title,
            &self.english_title,
            &self.local_title,
            &self.album,
            &self.artists.join(" "),
        ]
        .iter()
        .any(|title| title.to_lowercase().contains(&query))
    }
    pub(crate) fn title(&self) -> String {
        if self.kind == "Episode" {
            if let (Some(season), Some(episode)) = (self.parent_index_number, self.index_number)
                && episode > 0
            {
                format!(
                    "{} · {}{season:02} E{episode:02} · {}",
                    self.series_name,
                    crate::i18n::text("Temporada abreviada"),
                    self.name
                )
            } else {
                format!("{} · {}", self.series_name, self.name)
            }
        } else {
            self.name.clone()
        }
    }
    fn playable(&self) -> bool {
        self.kind == "Movie" || self.kind == "Episode" || self.kind == "Audio"
    }
    pub(crate) fn local_path(&self) -> Option<String> {
        if self.path.starts_with('/')
            && !self.path.starts_with("/mnt/toshiba")
            && !self.path.starts_with("/media/nas")
        {
            return Some(self.path.clone());
        }
        for (remote, local) in [
            ("/mnt/toshiba2/", "/media/Nas2/"),
            ("/media/nas2/", "/media/Nas2/"),
            ("/mnt/toshiba/", "/media/Nas/"),
            ("/media/nas/", "/media/Nas/"),
        ] {
            if let Some(tail) = self.path.strip_prefix(remote) {
                return Some(format!("{local}{tail}"));
            }
        }
        None
    }
    fn subtitle(&self) -> String {
        let mut bits = vec![];
        if !self.artists.is_empty() {
            bits.push(self.artists.join(", "));
        }
        if self.kind == "BoxSet" {
            bits.push(format!("{} películas", self.child_count));
        }
        if let Some(year) = self.production_year {
            bits.push(year.to_string());
        }
        if let Some(ticks) = self.run_time_ticks {
            bits.push(format!("{} min", (ticks / 600_000_000.0).round() as u64));
        }
        if let Some(rating) = self.community_rating {
            bits.push(format!("★ {rating:.1}"));
        }
        if !self.official_rating.is_empty() {
            bits.push(self.official_rating.clone());
        }
        bits.join("  ·  ")
    }
}
#[derive(Clone, Default, Deserialize, PartialEq)]
pub struct Catalog {
    pub items: Vec<Item>,
    #[serde(default)]
    pub resume: Vec<Item>,
    #[serde(default)]
    pub next_up: Vec<Item>,
    #[serde(default)]
    pub local: bool,
}
fn query(parent: Option<&str>) -> Result<Catalog, String> {
    crate::catalog::query(parent)
}
#[derive(Clone)]
pub(crate) struct DecodedImage {
    pixels: glib::Bytes,
    width: i32,
    height: i32,
    stride: usize,
    alpha: bool,
}
impl DecodedImage {
    fn from_pixbuf(image: &gtk::gdk_pixbuf::Pixbuf) -> Self {
        Self {
            pixels: image.read_pixel_bytes(),
            width: image.width(),
            height: image.height(),
            stride: image.rowstride() as usize,
            alpha: image.has_alpha(),
        }
    }
    pub(crate) fn texture(&self) -> gdk::Texture {
        gdk::MemoryTexture::new(
            self.width,
            self.height,
            if self.alpha {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &self.pixels,
            self.stride,
        )
        .upcast()
    }
}
// Reutiliza las miniaturas locales; se ejecuta en el trabajador de reproducción automática.
pub(crate) fn next_title_art(item: &Item) -> Option<DecodedImage> {
    let directory = glib::user_cache_dir().join("projektor/images");
    let mut paths = vec![
        PathBuf::from(&item.local_backdrop),
        PathBuf::from(&item.local_poster),
    ];
    if let Some(tag) = item.backdrop_image_tags.first() {
        paths.push(directory.join(format!("{}_Backdrop_{}.jpg", item.id, tag)));
    }
    if let Some(tag) = item.image_tags.get("Primary") {
        paths.push(directory.join(format!("{}_Primary_{}.jpg", item.id, tag)));
    }
    paths
        .iter()
        .filter(|p| !p.as_os_str().is_empty())
        .find_map(|path| {
            load_artwork(path, 360, 540, true).map(|image| DecodedImage::from_pixbuf(&image))
        })
}

#[derive(Clone)]
struct PreparedImage {
    image: DecodedImage,
    background: Option<DecodedImage>,
}
impl PreparedImage {
    fn load(path: &std::path::Path, thumbnail: bool) -> Option<Self> {
        let (width, height) = if thumbnail { (360, 540) } else { (1920, 1080) };
        let image = load_artwork(path, width, height, thumbnail)?;
        // La extensión suave se prepara una vez, fuera del hilo de la interfaz.
        let background = if thumbnail {
            None
        } else {
            image
                .scale_simple(48, 27, gtk::gdk_pixbuf::InterpType::Bilinear)
                .map(|small| DecodedImage::from_pixbuf(&small))
        };
        Some(Self {
            image: DecodedImage::from_pixbuf(&image),
            background,
        })
    }
}
// Guarda el RGB reducido para no volver a abrir ni decodificar la imagen del NAS.
fn load_artwork(
    path: &std::path::Path,
    width: i32,
    height: i32,
    thumbnail: bool,
) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    if let Ok(meta) = std::fs::metadata(path) {
        meta.len().hash(&mut hash);
        meta.modified().ok().hash(&mut hash);
    }
    let cached = glib::user_cache_dir()
        .join("projektor/thumbnails-v1")
        .join(format!("{:016x}.rgb", hash.finish()));
    if thumbnail
        && let Ok(bytes) = std::fs::read(&cached)
        && bytes.len() >= 16
    {
        let values: Vec<i32> = bytes[..16]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes(*b))
            .collect();
        let (w, h, stride, channels) = (values[0], values[1], values[2], values[3]);
        if w > 0
            && w <= 360
            && h > 0
            && h <= 540
            && (channels == 3 || channels == 4)
            && stride >= w * channels
            && stride <= 360 * 4 + 4
            && bytes.len() == 16 + (h as usize - 1) * stride as usize + (w * channels) as usize
        {
            return Some(gtk::gdk_pixbuf::Pixbuf::from_bytes(
                &glib::Bytes::from_owned(bytes[16..].to_vec()),
                gtk::gdk_pixbuf::Colorspace::Rgb,
                channels == 4,
                8,
                w,
                h,
                stride,
            ));
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let decoded = if bytes.starts_with(&[0xff, 0xd8]) {
        crate::image_decode::jpeg(&bytes)
            .or_else(|| gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(bytes)).ok())
    } else {
        gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(bytes)).ok()
    }?;
    let ratio = (width as f64 / decoded.width() as f64)
        .min(height as f64 / decoded.height() as f64)
        .min(1.0);
    let image = decoded.scale_simple(
        (decoded.width() as f64 * ratio).max(1.0) as i32,
        (decoded.height() as f64 * ratio).max(1.0) as i32,
        gtk::gdk_pixbuf::InterpType::Bilinear,
    )?;
    if thumbnail {
        let mut bytes = Vec::new();
        for value in [
            image.width(),
            image.height(),
            image.rowstride(),
            image.n_channels(),
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(image.read_pixel_bytes().as_ref());
        if std::fs::create_dir_all(cached.parent().unwrap()).is_ok() {
            // Los lectores descartan entradas incompletas y regeneran la miniatura.
            let _ = std::fs::write(cached, bytes);
        }
    }
    Some(image)
}
struct ImageJob {
    fallback: Option<PathBuf>,
    thumbnail: bool,
    key: u64,
    path: PathBuf,
}
struct Images {
    jobs: mpsc::Sender<ImageJob>,
    priority: mpsc::Sender<ImageJob>,
    next: Cell<u64>,
    pending: RefCell<HashMap<u64, glib::WeakRef<gtk::Picture>>>,
    directory: PathBuf,
}
impl Images {
    fn new() -> Rc<Self> {
        let directory = glib::user_cache_dir().join("projektor/images");
        let _ = std::fs::create_dir_all(&directory);
        let (tx, rx) = mpsc::channel::<ImageJob>();
        let rx = Arc::new(Mutex::new(rx));
        let (priority_tx, priority_rx) = mpsc::channel::<ImageJob>();
        let priority_rx = Arc::new(Mutex::new(priority_rx));
        let cache = Arc::new(Mutex::new(HashMap::<(PathBuf, bool), PreparedImage>::new()));
        let (finished, results) = mpsc::channel::<(u64, Option<PreparedImage>)>();
        for rx in [
            rx.clone(),
            rx.clone(),
            rx.clone(),
            rx,
            priority_rx.clone(),
            priority_rx,
        ] {
            let (finished, cache) = (finished.clone(), cache.clone());
            thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    let Ok(job) = job else {
                        break;
                    };
                    let cached = cache
                        .lock()
                        .unwrap()
                        .get(&(job.path.clone(), job.thumbnail))
                        .cloned();
                    let prepared = cached
                        .or_else(|| PreparedImage::load(&job.path, job.thumbnail))
                        .or_else(|| {
                            job.fallback
                                .as_deref()
                                .and_then(|path| PreparedImage::load(path, job.thumbnail))
                        });
                    if let Some(image) = &prepared {
                        let mut cache = cache.lock().unwrap();
                        // Limita la memoria de imágenes decodificadas en bibliotecas grandes.
                        let limit = if job.thumbnail { 512 } else { 12 };
                        if cache
                            .keys()
                            .filter(|(_, thumbnail)| *thumbnail == job.thumbnail)
                            .count()
                            >= limit
                            && let Some(key) = cache
                                .keys()
                                .find(|(_, thumbnail)| *thumbnail == job.thumbnail)
                                .cloned()
                        {
                            cache.remove(&key);
                        }
                        cache.insert((job.path, job.thumbnail), image.clone());
                    }
                    let _ = finished.send((job.key, prepared));
                }
            });
        }
        let images = Rc::new(Self {
            jobs: tx,
            priority: priority_tx,
            next: Cell::new(0),
            pending: RefCell::new(HashMap::new()),
            directory,
        });
        let weak = Rc::downgrade(&images);
        glib::timeout_add_local(Duration::from_millis(60), move || {
            let Some(images) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let started = std::time::Instant::now();
            for (key, prepared) in results.try_iter() {
                if let Some(picture) = images
                    .pending
                    .borrow_mut()
                    .remove(&key)
                    .and_then(|w| w.upgrade())
                {
                    picture.remove_css_class("art-loading");
                    let Some(prepared) = prepared else {
                        picture.notify("paintable");
                        continue;
                    };
                    let texture = prepared.image.texture();
                    if picture.has_css_class("resume-art") && texture.width() < texture.height() {
                        picture.set_content_fit(gtk::ContentFit::Contain);
                    }
                    if picture.has_css_class("top-backdrop") {
                        picture.set_paintable(Some(&crate::backdrop::TopBackdrop::new(
                            texture,
                            prepared.background.as_ref().map(DecodedImage::texture),
                            picture.has_css_class("featured-backdrop"),
                        )));
                    } else {
                        picture.set_paintable(Some(&texture));
                    }
                }
                if started.elapsed() >= Duration::from_millis(8) {
                    break;
                }
            }
            glib::ControlFlow::Continue
        });
        images
    }
    fn picture(
        &self,
        item: &Item,
        backdrop: bool,
        width: i32,
        height: i32,
        priority: bool,
    ) -> gtk::Picture {
        let picture = gtk::Picture::builder()
            .can_shrink(true)
            .content_fit(gtk::ContentFit::Cover)
            .width_request(width)
            .height_request(height)
            .build();
        picture.add_css_class("artwork");
        if backdrop {
            picture.add_css_class("top-backdrop");
            picture.set_content_fit(gtk::ContentFit::Fill);
        }
        let local = if backdrop {
            &item.local_backdrop
        } else {
            &item.local_poster
        };
        let fallback = if backdrop {
            item.backdrop_image_tags.first().map(|tag| {
                self.directory
                    .join(format!("{}_Backdrop_{}.jpg", item.id, tag))
            })
        } else {
            item.image_tags.get("Primary").map(|tag| {
                self.directory
                    .join(format!("{}_Primary_{}.jpg", item.id, tag))
            })
        };
        let path = if !local.is_empty() {
            Some(PathBuf::from(local))
        } else {
            fallback
        };
        if let Some(path) = path {
            picture.add_css_class("art-loading");
            let poster_fallback = if backdrop {
                if !item.local_poster.is_empty() {
                    Some(PathBuf::from(&item.local_poster))
                } else {
                    item.image_tags.get("Primary").map(|tag| {
                        self.directory
                            .join(format!("{}_Primary_{}.jpg", item.id, tag))
                    })
                }
            } else {
                None
            };
            let key = self.next.get();
            self.next.set(key + 1);
            self.pending.borrow_mut().insert(key, picture.downgrade());
            let sender = if priority { &self.priority } else { &self.jobs };
            let _ = sender.send(ImageJob {
                key,
                path,
                fallback: poster_fallback,
                thumbnail: !backdrop || width <= 360,
            });
        }
        picture
    }
}
fn label(text: &str, style: &str) -> gtk::Label {
    let translated = crate::i18n::text(text);
    let text = translated.as_str();
    let l = gtk::Label::new(Some(&crate::i18n::text(text)));
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.add_css_class(style);
    l
}
fn detail_fact(heading: &str, value: &str) -> gtk::Label {
    let fact = label("", "detail-fact");
    fact.set_markup(&format!(
        "<span weight=\"bold\" foreground=\"#8ac5ff\">{}:</span>  {}",
        glib::markup_escape_text(&crate::i18n::text(heading)),
        glib::markup_escape_text(&crate::i18n::text(value))
    ));
    fact
}
fn vertical(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}
fn margin(widget: &impl IsA<gtk::Widget>, value: i32) {
    widget.set_margin_start(value);
    widget.set_margin_end(value);
    widget.set_margin_top(value);
    widget.set_margin_bottom(value);
}
fn play_button(item: &Item, play: &Play) -> gtk::Button {
    let start = item.user_data.playback_position_ticks / 10_000_000.0;
    let button = gtk::Button::with_label(&crate::i18n::text("▶  Reproducir"));
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Start);
    let path = item.local_path();
    let item = item.clone();
    button.set_sensitive(path.is_some() && !item.unavailable);
    if path.is_none() || item.unavailable {
        button.set_tooltip_text(Some(&crate::i18n::text(
            "Archivo no disponible: revisá la carpeta o volvé a escanear",
        )));
    }
    button.connect_clicked(glib::clone!(
        #[strong]
        play,
        move |_| {
            if path.is_some() {
                (play.open)(item.clone(), start);
            }
        }
    ));
    button
}
fn hero(
    item: &Item,
    images: &Rc<Images>,
    play: &Play,
    nav: &adw::NavigationView,
    compact: bool,
) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("hero");
    let picture = images.picture(item, true, 400, if compact { 320 } else { 380 }, true);
    picture.set_hexpand(true);
    if !compact {
        picture.add_css_class("featured-backdrop");
    }
    let background = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(if compact { 320 } else { 380 })
        .max_content_height(if compact { 320 } else { 380 })
        .propagate_natural_height(false)
        .child(&picture)
        .build();
    overlay.set_child(Some(&background));

    let shade = vertical(0);
    shade.add_css_class("hero-shade");
    shade.set_can_target(false);
    overlay.add_overlay(&shade);
    let content = vertical(14);
    margin(&content, 32);
    content.set_valign(gtk::Align::End);
    content.set_halign(gtk::Align::Start);
    content.set_width_request(400);
    content.append(&label(
        if compact {
            "TU BIBLIOTECA"
        } else {
            "DESTACADO EN TU BIBLIOTECA"
        },
        "eyebrow",
    ));
    let title = label(&item.title(), "hero-title");
    title.set_max_width_chars(27);
    content.append(&title);
    content.append(&label(&item.subtitle(), "metadata"));
    if !compact {
        let overview = label(&item.overview, "hero-description");
        overview.set_max_width_chars(75);
        overview.set_lines(3);
        overview.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content.append(&overview);
    }
    if item.playable() {
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        buttons.append(&play_button(item, play));
        let cast = crate::cast::button();
        cast.set_tooltip_text(Some(&crate::i18n::text("Transmitir a un dispositivo")));
        cast.set_visible(item.kind != "Audio");
        cast.add_css_class("pill");
        cast.set_sensitive(!item.unavailable && item.local_path().is_some());
        cast.connect_clicked(glib::clone!(
            #[weak]
            overlay,
            #[strong]
            item,
            #[strong]
            play,
            move |_| {
                let changed = Rc::new(glib::clone!(
                    #[strong]
                    play,
                    move || {
                        play.refresh_cards();
                        play.changed.activate(None);
                    }
                ));
                crate::cast::show(&overlay, &item, play.progress.clone(), changed);
            }
        ));
        buttons.append(&cast);
        content.append(&buttons);
    }
    overlay.add_overlay(&content);
    overlay.set_cursor_from_name(Some("pointer"));
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.connect_released(glib::clone!(
        #[weak]
        overlay,
        #[weak]
        nav,
        #[strong]
        item,
        #[strong]
        images,
        #[strong]
        play,
        move |gesture, count, x, y| {
            if count != 1 {
                return;
            }
            // Los botones conservan su acción y no abren además la ficha.
            let mut target = overlay.pick(x, y, gtk::PickFlags::DEFAULT);
            while let Some(widget) = target {
                if widget.is::<gtk::Button>() {
                    return;
                }
                if widget == overlay {
                    break;
                }
                target = widget.parent();
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            detail(&item, &images, &nav, &play);
        }
    ));
    overlay.add_controller(click);
    overlay
}
fn featured_candidates(items: &[Item], seed: u64, kind: &str) -> Vec<Item> {
    use std::hash::{Hash, Hasher};
    let mut movies: Vec<_> = items
        .iter()
        .filter(|i| {
            i.kind == kind
                && i.media_category != "MusicVideo"
                && !i.unavailable
                && (kind != "Movie" || i.local_path().is_some())
        })
        .cloned()
        .collect();
    if movies
        .iter()
        .any(|i| !i.local_backdrop.is_empty() || !i.backdrop_image_tags.is_empty())
    {
        movies.retain(|i| !i.local_backdrop.is_empty() || !i.backdrop_image_tags.is_empty());
    }
    movies.sort_by_cached_key(|i| {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (seed, &i.id).hash(&mut hash);
        hash.finish()
    });
    movies
}

fn featured(
    items: &[Item],
    kind: &str,
    images: &Rc<Images>,
    play: &Play,
    nav: &adw::NavigationView,
) -> gtk::Overlay {
    let frame = gtk::Overlay::new();
    let geometry = gtk::DrawingArea::new();
    geometry.set_height_request(380);
    frame.set_child(Some(&geometry));
    frame.set_overflow(gtk::Overflow::Hidden);
    let stack = gtk::Stack::new();
    stack.set_halign(gtk::Align::Fill);
    stack.set_valign(gtk::Align::Fill);
    frame.add_overlay(&stack);
    frame.set_measure_overlay(&stack, false);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(550);
    // Solo esta superficie determina la altura; las imágenes no participan en la medición.
    stack.set_vhomogeneous(true);
    stack.set_overflow(gtk::Overflow::Hidden);
    if std::env::var_os("PROJEKTOR_FEATURED_TEST").is_some() {
        let mut previous = std::time::Instant::now();
        let mut report = previous;
        let mut longest = Duration::ZERO;
        glib::timeout_add_local(
            Duration::from_millis(16),
            glib::clone!(
                #[weak]
                frame,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let now = std::time::Instant::now();
                    longest = longest.max(now.duration_since(previous));
                    previous = now;
                    if now.duration_since(report) >= Duration::from_secs(1) {
                        eprintln!(
                            "FEATURED_TEST event-loop max_ms={} mapped={}",
                            longest.as_millis(),
                            frame.is_mapped()
                        );
                        longest = Duration::ZERO;
                        report = now;
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    let last_width = Cell::new(0);
    let last_geometry = Cell::new((0, 0));
    frame.add_tick_callback(move |widget, _| {
        let width = widget.width();
        if width > 0 && last_width.replace(width) != width {
            geometry.set_height_request((width * 34 / 100).clamp(380, 640));
        }
        if std::env::var_os("PROJEKTOR_FEATURED_TEST").is_some() {
            let geometry = (width, widget.height());
            if last_geometry.replace(geometry) != geometry {
                eprintln!("FEATURED_TEST geometry {} {}", geometry.0, geometry.1);
            }
        }
        glib::ControlFlow::Continue
    });
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let choices = featured_candidates(items, seed, kind);
    if choices.is_empty() {
        frame.set_visible(false);
        return frame;
    }
    stack.add_named(
        &hero(&choices[0], images, play, nav, false),
        Some(&choices[0].id),
    );
    if choices.len() == 1 {
        return frame;
    }
    let index = Rc::new(Cell::new(0usize));
    let advance: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        stack,
        #[strong]
        images,
        #[strong]
        play,
        #[weak]
        nav,
        move || {
            let next = (index.get() + 1) % choices.len();
            index.set(next);
            let visible = stack.visible_child();
            let mut child = stack.first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                if Some(&widget) != visible.as_ref() {
                    stack.remove(&widget);
                }
            }
            let item = &choices[next];
            stack.add_named(&hero(item, &images, &play, &nav, false), Some(&item.id));
            stack.set_visible_child_name(&item.id);
            if std::env::var_os("PROJEKTOR_FEATURED_TEST").is_some() {
                eprintln!("FEATURED_TEST rotated {}", item.id);
            }
        }
    ));
    let hovered = Rc::new(Cell::new(false));
    let motion = gtk::EventControllerMotion::new();
    motion.connect_enter(glib::clone!(
        #[strong]
        hovered,
        move |_, _, _| hovered.set(true)
    ));
    motion.connect_leave(glib::clone!(
        #[strong]
        hovered,
        move |_| hovered.set(false)
    ));
    stack.add_controller(motion);
    let focus = gtk::EventControllerFocus::new();
    stack.add_controller(focus.clone());
    let last_change = Rc::new(Cell::new(std::time::Instant::now()));
    let first_map = Rc::new(Cell::new(true));
    stack.connect_map(glib::clone!(
        #[strong]
        advance,
        #[strong]
        last_change,
        move |_| {
            last_change.set(std::time::Instant::now());
            if !first_map.replace(false) {
                advance();
            }
        }
    ));
    let preferences = play.preferences.clone();
    let previous_interval = Cell::new(preferences.borrow().featured_interval);
    glib::timeout_add_local(
        Duration::from_secs(1),
        glib::clone!(
            #[weak]
            stack,
            #[strong]
            advance,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let seconds = preferences.borrow().featured_interval;
                let interval_changed = previous_interval.replace(seconds) != seconds;
                if interval_changed || !stack.is_mapped() || hovered.get() || focus.contains_focus()
                {
                    last_change.set(std::time::Instant::now());
                } else if last_change.get().elapsed() >= Duration::from_secs(u64::from(seconds)) {
                    advance();
                    last_change.set(std::time::Instant::now());
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    frame
}

fn watching_progress(item: &Item) -> Option<(f64, String)> {
    let seconds = item.user_data.playback_position_ticks / 10_000_000.0;
    if item.user_data.played || !seconds.is_finite() || seconds < 5.0 {
        return None;
    }
    let duration = item.run_time_ticks.unwrap_or(0.0) / 10_000_000.0;
    if duration.is_finite() && duration > seconds {
        let minutes = ((duration - seconds) / 60.0).ceil() as u64;
        let remaining = if minutes >= 60 {
            format!("Faltan {} h {:02} min", minutes / 60, minutes % 60)
        } else if minutes == 1 {
            "Falta 1 min".into()
        } else {
            format!("Faltan {minutes} min")
        };
        Some(((seconds / duration).clamp(0.0, 1.0), remaining))
    } else if duration <= 0.0 {
        Some((
            (item.user_data.played_percentage / 100.0).clamp(0.0, 1.0),
            "Duración no disponible".into(),
        ))
    } else {
        None
    }
}
fn watching_items(catalog: &Catalog, progress: &Progress) -> Vec<Item> {
    let local_paths: std::collections::HashSet<&str> =
        catalog.items.iter().map(|i| i.path.as_str()).collect();
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for mut item in catalog
        .resume
        .iter()
        .chain(&catalog.items)
        .chain(&catalog.next_up)
        .cloned()
        .chain(progress.remembered_items())
    {
        let key = item.local_path().unwrap_or_else(|| item.id.clone());
        if (catalog.local && !local_paths.contains(item.path.as_str()))
            || !item.playable()
            || !seen.insert(key)
        {
            continue;
        }
        progress.apply_to_item(&mut item);
        if !progress.hidden(&item) && watching_progress(&item).is_some() {
            result.push(item);
        }
    }
    result.sort_by_key(|item| std::cmp::Reverse(progress.last_played(item)));
    result
}
fn menu_option(body: &gtk::Box, icon: &str, text: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("title-menu-item");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    let artwork = match icon {
        "emblem-favorite-symbolic" => {
            Some(r##"<path fill="#eeeeef" d="M12 21 3 12C-3 5 6-2 12 5c6-7 15 0 9 7Z"/>"##)
        }
        "dialog-information-symbolic" => Some(
            r##"<circle cx="12" cy="12" r="9" fill="none" stroke="#eeeeef" stroke-width="2"/><path d="M12 11v6" stroke="#eeeeef" stroke-width="2"/><circle cx="12" cy="7" r="1.3" fill="#eeeeef"/>"##,
        ),
        "media-view-subtitles-symbolic" => Some(
            r##"<rect x="2" y="4" width="20" height="16" rx="2" fill="none" stroke="#eeeeef" stroke-width="2"/><path d="M10 9H6v6h4m8-6h-4v6h4" fill="none" stroke="#eeeeef" stroke-width="2"/>"##,
        ),
        _ => None,
    };
    let image = if let Some(artwork) = artwork {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">{artwork}</svg>"##
        );
        let pixbuf =
            gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(svg.into_bytes())).unwrap();
        gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)))
    } else {
        gtk::Image::from_icon_name(icon)
    };
    image.set_pixel_size(18);
    image.set_size_request(20, 20);
    row.append(&image);
    let display = match text {
        "Buscar o corregir identificación…" => "Identificar",
        "Administrar subtítulos…" => "Administrar subtítulos",
        _ => text,
    };
    let text_label = gtk::Label::new(Some(&crate::i18n::text(display)));
    text_label.set_xalign(0.0);
    text_label.set_hexpand(true);
    row.append(&text_label);
    button.set_tooltip_text(Some(&crate::i18n::text(text)));
    button.set_child(Some(&row));
    body.append(&button);
    button
}
fn title_menu(
    item: &Item,
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
    in_detail: bool,
) -> gtk::Popover {
    let popover = gtk::Popover::new();
    popover.add_css_class("title-menu");
    popover.set_has_arrow(false);
    let options = vertical(0);
    options.set_margin_top(6);
    options.set_margin_bottom(6);
    let error = label("", "metadata");
    error.set_wrap(true);
    error.set_visible(false);
    error.set_margin_start(18);
    error.set_margin_end(18);
    error.connect_label_notify(|label| label.set_visible(!label.text().is_empty()));
    error.set_max_width_chars(36);
    let refresh: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[weak]
        nav,
        #[strong]
        item,
        #[strong]
        images,
        #[strong]
        play,
        move || {
            play.refresh_cards();
            play.changed.activate(None);
            if in_detail {
                nav.pop();
                detail(&item, &images, &nav, &play);
            }
        }
    ));
    if item.playable() {
        for (text, start) in [
            ("Reproducir", false),
            ("Reproducir desde el principio", true),
        ] {
            let button = menu_option(&options, "media-playback-start-symbolic", text);
            button.set_sensitive(!item.unavailable);
            button.connect_clicked(glib::clone!(
                #[weak]
                popover,
                #[strong]
                item,
                #[strong]
                play,
                move |_| {
                    popover.popdown();
                    (play.open)(item.clone(), if start { -1.0 } else { 0.0 });
                }
            ));
        }
        if item.kind != "Audio" {
            let cast = menu_option(
                &options,
                "video-display-symbolic",
                "Transmitir a un dispositivo",
            );
            cast.set_sensitive(!item.unavailable);
            cast.connect_clicked(glib::clone!(
                #[weak]
                popover,
                #[weak]
                nav,
                #[strong]
                item,
                #[strong]
                play,
                move |_| {
                    popover.popdown();
                    crate::cast::show(&nav, &item, play.progress.clone(), Rc::new(|| {}));
                }
            ));
        }
        options.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let favorite = if play.progress.borrow().favorite(item) {
            "Quitar de favoritos"
        } else {
            "Añadir a favoritos"
        };
        for (icon, text, action) in [
            (
                "object-select-symbolic",
                "Marcar como visto",
                LibraryAction::Watched,
            ),
            (
                "view-refresh-symbolic",
                "Marcar como no visto",
                LibraryAction::Unwatched,
            ),
            (
                "emblem-favorite-symbolic",
                favorite,
                LibraryAction::ToggleFavorite,
            ),
            (
                "list-remove-symbolic",
                "Quitar de Seguir viendo",
                LibraryAction::Hide,
            ),
        ] {
            let button = menu_option(&options, icon, text);
            button.connect_clicked(glib::clone!(
                #[weak]
                popover,
                #[weak]
                error,
                #[strong]
                item,
                #[strong]
                play,
                #[strong]
                refresh,
                move |_| {
                    let result = play.progress.borrow_mut().edit(&item, action);
                    match result {
                        Ok(()) => {
                            popover.popdown();
                            glib::idle_add_local_once(glib::clone!(
                                #[strong]
                                refresh,
                                move || refresh()
                            ));
                        }
                        Err(message) => error.set_text(&crate::i18n::text(&message)),
                    }
                }
            ));
        }
        options.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    }
    if matches!(item.kind.as_str(), "Movie" | "Episode") {
        let button = menu_option(
            &options,
            "media-view-subtitles-symbolic",
            "Administrar subtítulos…",
        );
        button.set_sensitive(!item.unavailable);
        button.connect_clicked(glib::clone!(
            #[weak]
            popover,
            #[weak]
            nav,
            #[strong]
            item,
            #[strong]
            refresh,
            move |_| {
                popover.popdown();
                crate::subtitles::show(&nav, &item, refresh.clone());
            }
        ));
    }
    if matches!(item.kind.as_str(), "Movie" | "Series") {
        let button = menu_option(
            &options,
            "edit-find-symbolic",
            "Buscar o corregir identificación…",
        );
        button.connect_clicked(glib::clone!(
            #[weak]
            popover,
            #[weak]
            nav,
            #[strong]
            item,
            #[strong]
            images,
            #[strong]
            play,
            move |_| {
                popover.popdown();
                let saved = Rc::new(glib::clone!(
                    #[weak]
                    nav,
                    #[strong]
                    images,
                    #[strong]
                    play,
                    move |updated: Item| {
                        if in_detail {
                            nav.pop();
                            detail(&updated, &images, &nav, &play);
                        }
                    }
                ));
                crate::metadata::identify(&nav, &item, saved);
            }
        ));
    }
    if let Some(path) = item.local_path() {
        let open = menu_option(
            &options,
            "folder-open-symbolic",
            "Abrir carpeta del archivo",
        );
        open.connect_clicked(glib::clone!(
            #[weak]
            error,
            #[strong]
            path,
            move |_| {
                if let Some(folder) = std::path::Path::new(&path).parent() {
                    let uri = gio::File::for_path(folder).uri();
                    if let Err(message) =
                        gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>)
                    {
                        error.set_text(&message.to_string());
                    }
                }
            }
        ));
        if item.playable() {
            let info = menu_option(
                &options,
                "dialog-information-symbolic",
                "Información multimedia",
            );
            info.connect_clicked(glib::clone!(
                #[weak]
                popover,
                #[weak]
                nav,
                #[strong]
                path,
                move |_| {
                    popover.popdown();
                    let dialog = adw::Dialog::builder()
                        .title(crate::i18n::text("Información multimedia"))
                        .content_width(640)
                        .content_height(500)
                        .build();
                    let body = vertical(12);
                    body.append(&adw::HeaderBar::new());
                    let text = label("Leyendo el archivo…", "");
                    text.set_selectable(true);
                    text.set_wrap(true);
                    let scroll = gtk::ScrolledWindow::builder()
                        .vexpand(true)
                        .child(&text)
                        .build();
                    body.append(&scroll);
                    dialog.set_child(Some(&body));
                    let (tx, rx) = mpsc::channel();
                    let path = path.clone();
                    thread::spawn(move || {
                        let result = crate::mpv::inspect(&path, 0, 0);
                        let _ = tx.send(result);
                    });
                    glib::timeout_add_local(
                        Duration::from_millis(100),
                        glib::clone!(
                            #[weak]
                            text,
                            #[upgrade_or]
                            glib::ControlFlow::Break,
                            move || {
                                match rx.try_recv() {
                                    Ok(Ok(state)) => {
                                        let mut lines = vec![format!(
                                            "{} · {:.0} min",
                                            state.title,
                                            state.duration / 60.0
                                        )];
                                        for track in state.audio.iter().chain(&state.subtitles) {
                                            lines.push(track.detail.clone());
                                        }
                                        text.set_text(&lines.join("\n"));
                                        glib::ControlFlow::Break
                                    }
                                    Ok(Err(error)) => {
                                        text.set_text(&crate::i18n::text(&error));
                                        glib::ControlFlow::Break
                                    }
                                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                                    Err(_) => glib::ControlFlow::Break,
                                }
                            }
                        ),
                    );
                    dialog.present(Some(&nav));
                }
            ));
        }
    }
    if item.metadata_provider == "TMDB"
        && item.metadata_url.starts_with("https://www.themoviedb.org/")
    {
        let source = menu_option(&options, "adw-external-link-symbolic", "Ver en TMDB");
        source.connect_clicked(glib::clone!(
            #[strong]
            item,
            #[weak]
            error,
            move |_| {
                if let Err(message) = gio::AppInfo::launch_default_for_uri(
                    &item.metadata_url,
                    None::<&gio::AppLaunchContext>,
                ) {
                    error.set_text(&message.to_string());
                }
            }
        ));
    }
    options.append(&error);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .max_content_height(660)
        .min_content_width(330)
        .propagate_natural_height(true)
        .child(&options)
        .build();
    popover.set_child(Some(&scroll));
    if in_detail && std::env::var_os("PROJEKTOR_MENU_PREVIEW").is_some() {
        glib::timeout_add_local_once(
            Duration::from_secs(2),
            glib::clone!(
                #[weak]
                popover,
                move || popover.popup()
            ),
        );
    }
    popover
}

fn card_priority(
    item: &Item,
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
    priority: bool,
) -> gtk::Overlay {
    card_layout(item, images, nav, play, priority, false)
}

fn card_layout(
    item: &Item,
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
    priority: bool,
    landscape: bool,
) -> gtk::Overlay {
    let (art_width, art_height) =
        if landscape || (item.media_category == "MusicVideo" && item.kind != "BoxSet") {
            (320, 180)
        } else if matches!(item.kind.as_str(), "Audio" | "MusicAlbum" | "MusicArtist") {
            (180, 180)
        } else {
            (180, 270)
        };
    let card = gtk::Overlay::new();
    card.add_css_class("poster-frame");
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        card,
        move |_, _, y| {
            if (0.0..f64::from(art_height + 4)).contains(&y) {
                card.add_css_class("poster-hover");
            } else {
                card.remove_css_class("poster-hover");
            }
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        card,
        move |_| card.remove_css_class("poster-hover")
    ));
    card.add_controller(motion);
    card.set_halign(gtk::Align::Start);
    card.set_valign(gtk::Align::Start);
    let button = gtk::Button::new();
    button.add_css_class("poster-card");
    button.set_widget_name(&item.id);
    button.set_tooltip_text(Some(&crate::i18n::text(&item.title())));
    let body = vertical(7);
    let artwork = gtk::Overlay::new();
    // El tamaño natural de la imagen no debe determinar el tamaño de la tarjeta.
    let use_backdrop =
        landscape && (!item.local_backdrop.is_empty() || !item.backdrop_image_tags.is_empty());
    let poster = images.picture(
        item,
        use_backdrop,
        art_width,
        art_height,
        priority || item.kind == "Person",
    );
    if landscape {
        poster.add_css_class("resume-art");
        poster.remove_css_class("top-backdrop");
        poster.set_content_fit(if use_backdrop || item.media_category == "MusicVideo" {
            gtk::ContentFit::Cover
        } else {
            gtk::ContentFit::Contain
        });
    } else {
        poster.set_content_fit(gtk::ContentFit::Contain);
    }
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(art_width)
        .max_content_width(art_width)
        .min_content_height(art_height)
        .max_content_height(art_height)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .child(&poster)
        .build();
    artwork.set_child(Some(&frame));
    let missing = vertical(12);
    missing.set_halign(gtk::Align::Center);
    missing.set_valign(gtk::Align::Center);
    missing.set_can_target(false);
    let icon = gtk::Image::from_icon_name("image-missing-symbolic");
    icon.set_pixel_size(40);
    missing.append(&icon);
    missing.append(&label("Sin carátula", "metadata"));
    missing.set_visible(poster.paintable().is_none() && !poster.has_css_class("art-loading"));
    poster.connect_paintable_notify(glib::clone!(
        #[weak]
        missing,
        move |picture| missing
            .set_visible(picture.paintable().is_none() && !picture.has_css_class("art-loading"))
    ));
    artwork.add_overlay(&missing);
    let bar = gtk::ProgressBar::new();
    bar.set_valign(gtk::Align::End);
    bar.add_css_class("watch-progress");
    bar.set_can_target(false);
    artwork.add_overlay(&bar);
    body.append(&artwork);
    let title = label(&item.title(), "card-title");
    title.set_max_width_chars(if art_width == 320 { 34 } else { 19 });
    title.set_lines(2);
    title.set_height_request(36);
    title.set_yalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    body.append(&title);
    if item.kind == "Person" {
        let role = label(&item.overview, "metadata");
        role.set_max_width_chars(19);
        role.set_lines(2);
        role.set_ellipsize(gtk::pango::EllipsizeMode::End);
        body.append(&role);
    }
    let year = label(
        &if item.kind == "BoxSet" {
            format!("{} películas", item.child_count)
        } else {
            item.production_year
                .map_or(String::new(), |y| y.to_string())
        },
        "metadata",
    );
    year.set_height_request(16);
    body.append(&year);
    let remaining = label("", "remaining-time");
    remaining.set_max_width_chars(21);
    remaining.set_wrap(false);
    remaining.set_height_request(18);
    remaining.set_visible(item.playable());
    body.append(&remaining);
    button.set_child(Some(&body));
    card.set_child(Some(&button));
    if item.playable() {
        // Es hermano del botón de la ficha para que el clic no active ambas acciones.
        let direct = play_button(item, play);
        direct.remove_css_class("pill");
        direct.remove_css_class("suggested-action");
        direct.add_css_class("poster-play");
        direct.set_icon_name("media-playback-start-symbolic");
        direct.set_halign(gtk::Align::Center);
        direct.set_valign(gtk::Align::Start);
        direct.set_margin_top((art_height - 48) / 2 + 2);
        direct.set_size_request(48, 48);
        if direct.is_sensitive() {
            direct.set_tooltip_text(Some(&crate::i18n::text(&format!(
                "Reproducir {}",
                item.title()
            ))));
        }
        card.add_overlay(&direct);
    }
    let watched = gtk::Label::new(Some(&crate::i18n::text("✓ Visto")));
    watched.add_css_class("watched-badge");
    watched.set_halign(gtk::Align::Start);
    watched.set_valign(gtk::Align::Start);
    watched.set_margin_start(8);
    watched.set_margin_top(8);
    watched.set_can_target(false);
    card.add_overlay(&watched);
    let refresh: CardRefresh = Rc::new(glib::clone!(
        #[weak]
        card,
        #[weak]
        bar,
        #[weak]
        remaining,
        #[weak]
        watched,
        #[strong]
        item,
        #[strong(rename_to = progress)]
        play.progress,
        #[upgrade_or]
        false,
        move || {
            let mut effective = item.clone();
            progress.borrow().apply_to_item(&mut effective);
            watched.set_visible(effective.playable() && effective.user_data.played);
            let state = watching_progress(&effective);
            bar.set_visible(state.is_some());
            if let Some((fraction, text)) = state {
                bar.set_fraction(fraction);
                remaining.set_text(&crate::i18n::text(&text));
            } else {
                remaining.set_text(&crate::i18n::text(""));
            }
            let _ = &card;
            true
        }
    ));
    refresh();
    play.cards.borrow_mut().push(refresh);
    if item.playable() || item.kind == "Series" {
        let menu = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(8)
            .margin_end(8)
            .tooltip_text(crate::i18n::text(
                &(format!("Opciones de {}", item.title())),
            ))
            .build();
        menu.add_css_class("poster-menu");
        menu.set_sensitive(item.local_path().is_some());
        let popover = title_menu(item, images, nav, play, false);
        menu.set_popover(Some(&popover));
        card.add_overlay(&menu);
    }
    button.connect_clicked(glib::clone!(
        #[strong]
        item,
        #[strong]
        images,
        #[weak]
        nav,
        #[strong]
        play,
        move |_| detail(&item, &images, &nav, &play)
    ));
    if item.kind == "Person"
        && std::env::var("PROJEKTOR_ACTOR_CLICK_TEST").ok().as_deref() == Some(item.name.as_str())
    {
        let expected = item.name.clone();
        glib::timeout_add_local_once(
            Duration::from_secs(2),
            glib::clone!(
                #[weak]
                button,
                #[weak]
                nav,
                move || {
                    assert!(button.can_target() && button.is_sensitive());
                    button.emit_clicked();
                    assert_eq!(nav.visible_page().unwrap().title().as_str(), expected);
                    eprintln!("ACTOR_CLICK_TEST: clic abre ficha del actor");
                }
            ),
        );
    }
    card
}

pub(crate) fn genre_names(item: &Item) -> Vec<&str> {
    let mut names = Vec::new();
    for genre in &item.genres {
        let normalized: &[&str] = match genre.as_str() {
            "Comedy" | "Comedia" | "Comédia" | "Humor" => &["Comedia y humor"],
            "Action & Adventure" => &["Acción", "Aventura"],
            "Sci-Fi & Fantasy" => &["Ciencia ficción", "Fantasía"],
            "Action Comedy" => &["Acción", "Comedia y humor"],
            "Action" | "Ação" => &["Acción"],
            "Adventure" => &["Aventura"],
            "Science Fiction" | "Ficção científica" => &["Ciencia ficción"],
            "Fantasy" => &["Fantasía"],
            "Horror" => &["Terror"],
            "Thriller" => &["Suspense"],
            "Crime" => &["Crimen"],
            "Mystery" | "Mistério" => &["Misterio"],
            "Family" | "Família" => &["Familia"],
            "Documentary" | "Documentário" => &["Documental"],
            "War" => &["Guerra"],
            "History" | "História" => &["Historia"],
            "Music" => &["Música"],
            "Western" | "Faroeste" => &["Western"],
            "Animation" | "Animação" => &["Animación"],
            other => {
                if !names.contains(&other) {
                    names.push(other);
                }
                continue;
            }
        };
        for name in normalized {
            if !names.contains(name) {
                names.push(*name);
            }
        }
    }
    names
}

fn shelf(
    title: &str,
    items: &[Item],
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
) -> gtk::Box {
    shelf_layout(title, items, images, nav, play, false)
}

fn shelf_layout(
    title: &str,
    items: &[Item],
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
    landscape: bool,
) -> gtk::Box {
    let body = vertical(14);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let name = label(title, "section-title");
    name.set_hexpand(true);
    heading.append(&name);
    if items.len() > 24 {
        let all =
            gtk::Button::with_label(&crate::i18n::text(&format!("Ver todos ({})", items.len())));
        all.add_css_class("flat");
        let (items, title) = (items.to_vec(), title.to_owned());
        all.connect_clicked(glib::clone!(
            #[weak]
            nav,
            #[strong]
            images,
            #[strong]
            play,
            move |_| {
                let content = vertical(0);
                content.append(&adw::HeaderBar::new());
                let cards = grid(items.clone(), &images, &nav, &play);
                margin(&cards, 24);
                let scroll = gtk::ScrolledWindow::builder()
                    .vexpand(true)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .child(&cards)
                    .build();
                content.append(&scroll);
                nav.push(&adw::NavigationPage::new(&content, &title));
            }
        ));
        heading.append(&all);
    }
    let previous = gtk::Button::from_icon_name("go-previous-symbolic");
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    previous.set_tooltip_text(Some(&crate::i18n::text(&format!("Anterior · {title}"))));
    next.set_tooltip_text(Some(&crate::i18n::text(&format!("Siguiente · {title}"))));
    previous.add_css_class("carousel-arrow");
    next.add_css_class("carousel-arrow");
    heading.append(&previous);
    heading.append(&next);
    body.append(&heading);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    for item in items.iter().take(24) {
        row.append(&card_layout(item, images, nav, play, false, landscape));
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&row)
        .build();
    let adjustment = scroll.hadjustment();
    let target = adw::CallbackAnimationTarget::new(glib::clone!(
        #[weak]
        adjustment,
        move |value| adjustment.set_value(value)
    ));
    let animation = adw::TimedAnimation::new(&scroll, 0.0, 0.0, 380, target);
    animation.set_easing(adw::Easing::EaseOutCubic);
    for (button, direction) in [(&previous, -1.0), (&next, 1.0)] {
        button.connect_clicked(glib::clone!(
            #[weak]
            adjustment,
            #[strong]
            animation,
            move |_| {
                // Avanza por tarjetas completas y mantiene una tarjeta como referencia.
                let stride = if landscape { 338.0 } else { 198.0 };
                let step = ((adjustment.page_size() / stride).floor() - 1.0).max(1.0) * stride;
                let end = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
                let destination = (if animation.state() == adw::AnimationState::Playing {
                    animation.value_to()
                } else {
                    adjustment.value()
                } + direction * step)
                    .clamp(adjustment.lower(), end);
                animation.pause();
                animation.set_value_from(adjustment.value());
                animation.set_value_to(destination);
                animation.play();
            }
        ));
    }
    let update = glib::clone!(
        #[weak]
        previous,
        #[weak]
        next,
        move |a: &gtk::Adjustment| {
            previous.set_sensitive(a.value() > a.lower() + 1.0);
            next.set_sensitive(a.value() + a.page_size() < a.upper() - 1.0);
        }
    );
    adjustment.connect_changed(update.clone());
    adjustment.connect_value_changed(update.clone());
    update(&adjustment);
    if title == "Acción" && std::env::var_os("PROJEKTOR_SMOOTH_TEST").is_some() {
        let phase = Rc::new(Cell::new(-20));
        glib::timeout_add_local(
            Duration::from_millis(100),
            glib::clone!(
                #[weak]
                adjustment,
                #[weak]
                previous,
                #[weak]
                next,
                #[strong]
                animation,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if adjustment.page_size() <= 0.0 {
                        return glib::ControlFlow::Continue;
                    }
                    let n = phase.get();
                    match n {
                        0 => {
                            adjustment.set_value(0.0);
                            next.emit_clicked();
                        }
                        1 => {
                            assert!(adjustment.value() > 0.0);
                            assert!(adjustment.value() < animation.value_to());
                        }
                        5 => {
                            assert!((adjustment.value() - animation.value_to()).abs() < 1.0);
                            previous.emit_clicked();
                        }
                        10 => {
                            assert!(adjustment.value() < 1.0);
                            assert!(!previous.is_sensitive());
                            adjustment.set_value(adjustment.upper() - adjustment.page_size());
                            assert!(!next.is_sensitive());
                            adjustment.set_value(0.0);
                            eprintln!(
                                "SMOOTH_TEST PASS: punto intermedio, destino, retorno y extremos"
                            );
                            return glib::ControlFlow::Break;
                        }
                        _ => {}
                    }
                    phase.set(n + 1);
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    body.append(&scroll);
    body
}
fn grid(items: Vec<Item>, images: &Rc<Images>, nav: &adw::NavigationView, play: &Play) -> gtk::Box {
    grid_priority(items, images, nav, play, false)
}

fn grid_priority(
    items: Vec<Item>,
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
    priority: bool,
) -> gtk::Box {
    let body = vertical(16);
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(12)
        .row_spacing(20)
        .min_children_per_line(1)
        .max_children_per_line(16)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .homogeneous(false)
        .build();
    body.append(&flow);
    let more = gtk::Button::with_label(&crate::i18n::text("Mostrar más"));
    more.set_halign(gtk::Align::Center);
    body.append(&more);
    let offset = Rc::new(Cell::new(0));
    let append: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        items,
        #[weak]
        flow,
        #[weak]
        more,
        #[strong]
        offset,
        #[strong]
        images,
        #[weak]
        nav,
        #[strong]
        play,
        move || {
            let end = (offset.get() + 60).min(items.len());
            for item in &items[offset.get()..end] {
                let child = gtk::FlowBoxChild::new();
                child.set_halign(gtk::Align::Start);
                child.set_valign(gtk::Align::Start);
                child.set_child(Some(&card_priority(item, &images, &nav, &play, priority)));
                flow.insert(&child, -1);
            }
            offset.set(end);
            more.set_visible(end < items.len());
        }
    ));
    more.connect_clicked(glib::clone!(
        #[strong]
        append,
        move |_| append()
    ));
    append();
    body
}
fn latest_movies(items: &[Item]) -> Vec<Item> {
    let mut result: Vec<_> = items
        .iter()
        .filter(|i| i.kind == "Movie" && i.media_category != "MusicVideo")
        .cloned()
        .collect();
    result.sort_by(|a, b| {
        b.added_at
            .total_cmp(&a.added_at)
            .then_with(|| a.name.cmp(&b.name))
    });
    result.truncate(24);
    result
}

fn stream_description(stream: &serde_json::Value) -> String {
    if let Some(title) = stream["DisplayTitle"].as_str() {
        return title.to_owned();
    }
    [
        stream["Language"].as_str().unwrap_or(""),
        stream["Codec"].as_str().unwrap_or(""),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

fn detail_tracks(item: &Item, play: &Play) -> gtk::Box {
    let body = vertical(8);
    body.set_halign(gtk::Align::Fill);
    body.set_hexpand(true);
    if let Some(video) = item
        .media_streams
        .iter()
        .find(|s| s["Type"] == "Video")
        .map(stream_description)
        .filter(|description| !description.trim().is_empty())
    {
        body.append(&detail_fact("Vídeo", &video));
    }
    let audio = crate::i18n::dropdown(&["Leyendo pistas…"]);
    let subtitles = crate::i18n::dropdown(&["Leyendo pistas…"]);
    for (name, dropdown) in [("Audio", &audio), ("Subtítulos", &subtitles)] {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let name = label(name, "detail-fact-heading");
        name.set_width_chars(10);
        row.append(&name);
        dropdown.set_hexpand(true);
        dropdown.set_sensitive(false);
        row.append(dropdown);
        body.append(&row);
    }
    let status = label("", "metadata");
    body.append(&status);
    let Some(path) = item.local_path() else {
        status.set_text(&crate::i18n::text("Archivo no disponible"));
        return body;
    };
    let elevation_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let elevation_label = label("Elevación de subtítulos", "detail-fact-heading");
    elevation_row.append(&elevation_label);
    let elevation = gtk::SpinButton::with_range(0.0, 50.0, 1.0);
    elevation.set_value(100.0 - play.preferences.borrow().for_title(&path).subtitle_position);
    elevation.set_tooltip_text(Some(&crate::i18n::text("Elevación (0 = abajo)")));
    elevation_row.append(&elevation);
    let save_elevation = gtk::Button::with_label(&crate::i18n::text("Guardar para este título"));
    elevation_row.append(&save_elevation);
    save_elevation.connect_clicked(glib::clone!(
        #[weak] elevation,
        #[weak] status,
        #[strong] path,
        #[strong] play,
        move |_| {
            match play.preferences.borrow_mut().remember_subtitle_elevation(&path, elevation.value()) {
                Ok(()) => status.set_text(&crate::i18n::text("Elevación guardada para este título. Se usará en la PC y al iniciar la transmisión.")),
                Err(error) => status.set_text(&crate::i18n::text(&error)),
            }
        }
    ));
    body.append(&elevation_row);
    if let Err(error) = play.preferences.borrow_mut().adopt_vintage_series(item) {
        status.set_text(&crate::i18n::text(&error));
    }
    let vintage_scope = item.vintage_scope();
    let vintage_settings = play.preferences.borrow().vintage_for(&path, Some(item));
    let vintage_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    vintage_row.append(&label("Marco de TV", "detail-fact-heading"));
    let vintage_choice = gtk::DropDown::new(
        Some(crate::i18n::strings(&["Sin marco", "TV vintage · Años 70"])),
        gtk::Expression::NONE,
    );
    vintage_choice.set_hexpand(true);
    vintage_choice.set_selected(u32::from(vintage_settings.0));
    vintage_row.append(&vintage_choice);
    vintage_row.append(&label("Líneas de TV", "detail-fact-heading"));
    let scanlines = gtk::DropDown::new(
        Some(crate::i18n::strings(&["Desactivado", "Suaves", "Marcadas"])),
        gtk::Expression::NONE,
    );
    scanlines.set_selected(vintage_settings.1.min(2));
    scanlines.set_sensitive(vintage_choice.selected() == 1);
    vintage_row.append(&scanlines);
    vintage_choice.connect_selected_notify(glib::clone!(
        #[weak]
        scanlines,
        move |choice| scanlines.set_sensitive(choice.selected() == 1)
    ));
    scanlines.connect_selected_notify(glib::clone!(
        #[strong]
        play,
        #[strong]
        vintage_scope,
        #[weak]
        status,
        move |choice| {
            match play
                .preferences
                .borrow_mut()
                .remember_vintage_scanlines(&vintage_scope, choice.selected())
            {
                Ok(()) => {
                    status.set_text(&crate::i18n::text("Selección guardada para este título"))
                }
                Err(error) => status.set_text(&crate::i18n::text(&error)),
            }
        }
    ));
    vintage_row.set_visible(false);
    body.append(&vintage_row);
    vintage_choice.connect_selected_notify(glib::clone!(
        #[strong]
        play,
        #[strong]
        vintage_scope,
        #[weak]
        status,
        move |choice| {
            if let Err(error) = play
                .preferences
                .borrow_mut()
                .remember_vintage_tv(&vintage_scope, choice.selected() == 1)
            {
                status.set_text(&crate::i18n::text(&error));
            } else {
                status.set_text(&crate::i18n::text("Selección guardada para este título"));
            }
        }
    ));
    body.append(&crate::profiles::title_selectors(&path));
    let settings = play.preferences.borrow().for_title(&path);
    let (tx, rx) = mpsc::channel();
    let file = path.clone();
    thread::spawn(move || {
        let aspect = crate::vintage::file_aspect(&file);
        let result =
            crate::mpv::inspect(&file, settings.audio_language, settings.subtitle_language);
        let _ = tx.send((aspect, result));
    });
    let preferences = play.preferences.clone();
    glib::timeout_add_local(
        Duration::from_millis(100),
        glib::clone!(
            #[weak]
            vintage_row,
            #[weak]
            audio,
            #[weak]
            subtitles,
            #[weak]
            status,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let Ok((aspect, result)) = rx.try_recv() else {
                    return glib::ControlFlow::Continue;
                };
                vintage_row.set_visible(crate::vintage::near_four_three(aspect));
                match result {
                    Err(error) => status.set_text(&crate::i18n::text(&error)),
                    Ok(state) => {
                        for (dropdown, property, tracks, selected) in [
                            (&audio, "aid", state.audio, state.aid),
                            (&subtitles, "sid", state.subtitles, state.sid),
                        ] {
                            let labels: Vec<_> = std::iter::once("Desactivado")
                                .chain(tracks.iter().map(|t| t.detail.as_str()))
                                .collect();
                            dropdown.set_model(Some(&crate::i18n::strings(&labels)));
                            let memory = preferences
                                .borrow()
                                .remembered_tracks
                                .get(&path)
                                .cloned()
                                .unwrap_or_default();
                            let choice = if property == "aid" {
                                memory.audio
                            } else {
                                memory.subtitles
                            };
                            let id = choice
                                .as_ref()
                                .and_then(|c| c.resolve(&tracks))
                                .unwrap_or(&selected);
                            dropdown.set_selected(
                                tracks
                                    .iter()
                                    .position(|t| t.id == id)
                                    .map_or(0, |i| i as u32 + 1),
                            );
                            dropdown.set_sensitive(true);
                            dropdown.connect_selected_notify(glib::clone!(
                                #[strong]
                                tracks,
                                #[strong]
                                preferences,
                                #[strong]
                                path,
                                #[weak]
                                status,
                                move |d| {
                                    if let Err(error) = preferences.borrow_mut().remember_track(
                                        &path,
                                        property,
                                        tracks.get((d.selected() as usize).wrapping_sub(1)),
                                    ) {
                                        status.set_text(&crate::i18n::text(&error));
                                    } else {
                                        status.set_text(&crate::i18n::text(
                                            "Selección guardada para este título",
                                        ));
                                    }
                                }
                            ));
                            if std::env::var_os("PROJEKTOR_DETAIL_TRACK_TEST").is_some()
                                && !tracks.is_empty()
                            {
                                let previous_selection = dropdown.selected();
                                dropdown.set_selected(0);
                                dropdown.set_selected(1);
                                let saved = crate::settings::Settings::load();
                                let memory = saved.remembered_tracks.get(&path).unwrap();
                                let choice = if property == "aid" {
                                    &memory.audio
                                } else {
                                    &memory.subtitles
                                };
                                assert_eq!(
                                    choice.as_ref().unwrap().resolve(&tracks),
                                    Some(tracks[0].id.as_str())
                                );
                                dropdown.set_selected(previous_selection);
                                eprintln!(
                                    "DETAIL_TRACK_TEST PASS {property}: selección guardada y resuelta con libmpv"
                                );
                            }
                        }
                    }
                }
                glib::ControlFlow::Break
            }
        ),
    );
    body
}

fn detail_actions(item: &Item, play: &Play, management: &gtk::Popover) -> gtk::Box {
    let body = vertical(18);
    body.add_css_class("detail-heading-panel");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = vertical(10);
    title.set_hexpand(true);
    title.append(&label(&item.title(), "detail-title"));
    let duration = if item.playable() {
        item.run_time_ticks.unwrap_or(0.0) / 10_000_000.0
    } else {
        0.0
    };
    let remaining = duration
        - item
            .local_path()
            .and_then(|p| play.progress.borrow().resume_at(&p, 0.0))
            .unwrap_or(0.0);
    let ends = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.add_seconds(remaining.max(0.0)).ok())
        .and_then(|end| end.format("%H:%M").ok())
        .map(|s| format!("  ·  Termina a las {s}"))
        .unwrap_or_default();
    let mut metadata_item = item.clone();
    if !item.playable() {
        metadata_item.run_time_ticks = None;
    }
    metadata_item.community_rating = None;
    metadata_item.official_rating.clear();
    let mut facts = crate::i18n::text(&format!(
        "{}{}",
        metadata_item.subtitle(),
        if duration > 0.0 { ends } else { String::new() }
    ))
    .replace("  ·  ", "  :  ")
    .replace(" · ", "  :  ");
    if !item.official_rating.is_empty() {
        if !facts.is_empty() {
            facts.push_str("  :  ");
        }
        facts.push_str(&item.official_rating);
    }
    let facts_label = label(&facts, "detail-facts");
    facts_label.set_wrap(true);
    title.append(&facts_label);
    let metadata_row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    let tmdb = item.tmdb_rating.or_else(|| {
        (item.metadata_provider == "TMDB")
            .then_some(item.community_rating)
            .flatten()
    });
    if let Some(rating) = tmdb.or(item.community_rating) {
        let badge = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        let star = label("★", "detail-rating");
        star.add_css_class("rating-star");
        badge.append(&star);
        badge.append(&label(&format!("{rating:.1}"), "detail-rating"));
        metadata_row.append(&badge);
    }
    for source in ["IMDb", "Rotten Tomatoes"] {
        if let Some(rating) = item.source_ratings.get(source) {
            if source == "IMDb" {
                let badge = label(&format!("IMDb {rating:.1}"), "detail-rating");
                badge.add_css_class("rating-imdb");
                metadata_row.append(&badge);
            } else {
                let badge = gtk::Box::new(gtk::Orientation::Horizontal, 5);
                badge.set_valign(gtk::Align::Center);
                badge.set_tooltip_text(Some(&format!("Rotten Tomatoes · {rating:.0}%")));
                let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(
                    include_bytes!("../resources/tomato.svg"),
                ))
                .expect("embedded tomato SVG");
                let icon =
                    gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
                icon.set_pixel_size(20);
                badge.append(&icon);
                badge.append(&label(&format!("{rating:.0}%"), "detail-rating"));
                metadata_row.append(&badge);
            }
        }
    }
    title.append(&metadata_row);
    body.append(&title);
    if !item.playable() {
        body.append(&row);
        return body;
    }
    let start = play_button(item, play);
    start.remove_css_class("pill");
    start.set_label("");
    start.set_icon_name("media-playback-start-symbolic");
    start.set_tooltip_text(Some(&crate::i18n::text("Reproducir")));
    row.append(&start);
    let error = label("", "metadata");
    error.set_visible(false);
    error.connect_label_notify(|label| label.set_visible(!label.text().is_empty()));
    let restart = gtk::Button::from_icon_name("view-refresh-symbolic");
    restart.set_tooltip_text(Some(&crate::i18n::text("Reproducir desde el principio")));
    restart.set_sensitive(item.playable() && !item.unavailable);
    restart.connect_clicked(glib::clone!(
        #[strong]
        item,
        #[strong]
        play,
        move |_| {
            (play.open)(item.clone(), -1.0);
        }
    ));
    row.append(&restart);
    let mut current = item.clone();
    play.progress.borrow().apply_to_item(&mut current);
    for (icon, tooltip, active, favorite) in [
        (
            "object-select-symbolic",
            "Visto",
            current.user_data.played,
            false,
        ),
        (
            "emblem-favorite-symbolic",
            "Favorito",
            play.progress.borrow().favorite(item),
            true,
        ),
    ] {
        let toggle = gtk::ToggleButton::new();
        toggle.set_icon_name(icon);
        toggle.set_tooltip_text(Some(&crate::i18n::text(tooltip)));
        toggle.set_active(active);
        toggle.set_sensitive(item.playable());
        toggle.connect_toggled(glib::clone!(
            #[strong]
            item,
            #[strong]
            play,
            #[weak]
            error,
            move |b| {
                let action = if favorite {
                    LibraryAction::ToggleFavorite
                } else if b.is_active() {
                    LibraryAction::Watched
                } else {
                    LibraryAction::Unwatched
                };
                match play.progress.borrow_mut().edit(&item, action) {
                    Ok(()) => {}
                    Err(e) => {
                        error.set_text(&crate::i18n::text(&e));
                        return;
                    }
                }
                play.refresh_cards();
                play.changed.activate(None);
            }
        ));
        row.append(&toggle);
    }
    let cast = crate::cast::button();
    cast.set_sensitive(item.playable() && !item.unavailable);
    cast.set_visible(item.kind != "Audio");
    cast.connect_clicked(glib::clone!(
        #[strong]
        item,
        #[strong]
        play,
        move |b| {
            crate::cast::show(b, &item, play.progress.clone(), Rc::new(|| {}));
        }
    ));
    row.append(&cast);
    let menu = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .tooltip_text(crate::i18n::text("Más opciones"))
        .build();
    menu.set_popover(Some(management));
    row.append(&menu);
    let mut child = row.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget != title.clone().upcast::<gtk::Widget>() {
            widget.set_valign(gtk::Align::Center);
            widget.add_css_class("circular");
            widget.set_size_request(44, 44);
        }
    }
    body.append(&row);
    body.append(&error);
    body
}

fn person_detail(item: &Item, images: &Rc<Images>, nav: &adw::NavigationView, play: &Play) {
    let body = vertical(26);
    margin(&body, 32);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    let portrait = vertical(0);
    portrait.set_valign(gtk::Align::Start);
    portrait.append(&images.picture(item, false, 240, 360, true));
    heading.append(&portrait);
    let text = vertical(16);
    text.set_hexpand(true);
    text.append(&label(&item.name, "hero-title"));
    let facts = label("", "metadata");
    facts.set_wrap(true);
    text.append(&facts);
    let bio_title = label("Biografía", "section-title");
    text.append(&bio_title);
    let bio = label("Cargando biografía…", "detail-description");
    bio.set_wrap(true);
    bio.set_selectable(true);
    bio.set_max_width_chars(90);
    text.append(&bio);
    let warning = label("", "metadata");
    warning.set_wrap(true);
    text.append(&warning);
    heading.append(&text);
    body.append(&heading);
    let is_director = item
        .provider_ids
        .get("PersonRole")
        .is_some_and(|role| role == "Director");
    let movies = vertical(16);
    movies.append(&label("Buscando películas en tu biblioteca…", "metadata"));
    body.append(&movies);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    nav.push(&adw::NavigationPage::new(&scroll, &item.name));
    let args = vec![
        "metadata-person".into(),
        item.name.clone(),
        item.provider_ids.get("Tmdb").cloned().unwrap_or_default(),
        item.local_poster.clone(),
        item.provider_ids
            .get("PersonRole")
            .cloned()
            .unwrap_or_else(|| "Actor".into()),
    ];
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(crate::catalog::run(&args));
    });
    glib::timeout_add_local(
        Duration::from_millis(100),
        glib::clone!(
            #[weak]
            movies,
            #[weak]
            bio,
            #[weak]
            bio_title,
            #[weak]
            facts,
            #[weak]
            warning,
            #[weak]
            portrait,
            #[weak]
            text,
            #[weak]
            nav,
            #[strong]
            images,
            #[strong]
            play,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let value = match rx.try_recv() {
                    Ok(Ok(value)) => value,
                    Ok(Err(error)) => {
                        bio.set_text(&crate::i18n::text(&error));
                        return glib::ControlFlow::Break;
                    }
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(_) => {
                        bio.set_text(&crate::i18n::text("La consulta se interrumpió."));
                        return glib::ControlFlow::Break;
                    }
                };
                let person = &value["person"];
                let biography = person["Biography"].as_str().unwrap_or("");
                bio.set_text(&crate::i18n::text(if biography.is_empty() {
                    "No hay una biografía disponible."
                } else {
                    biography
                }));
                if person["BiographyLanguage"] == "en" && !biography.is_empty() {
                    bio_title.set_text(&crate::i18n::text("Biografía (en inglés)"));
                }
                let mut details = Vec::new();
                for (key, title) in [
                    ("Birthday", "Nacimiento"),
                    ("PlaceOfBirth", "Lugar"),
                    ("Deathday", "Fallecimiento"),
                ] {
                    if let Some(value) = person[key].as_str().filter(|s| !s.is_empty()) {
                        details.push(format!("{title}: {value}"));
                    }
                }
                facts.set_text(&crate::i18n::text(&details.join(" · ")));
                warning.set_text(&crate::i18n::text(value["warning"].as_str().unwrap_or("")));
                if let Some(path) = person["LocalPoster"].as_str().filter(|s| !s.is_empty()) {
                    while let Some(child) = portrait.first_child() {
                        portrait.remove(&child);
                    }
                    portrait.append(&images.picture(
                        &Item {
                            local_poster: path.into(),
                            ..Default::default()
                        },
                        false,
                        240,
                        360,
                        true,
                    ));
                }
                if let Some(id) = person["TmdbId"].as_u64() {
                    let credit = gtk::LinkButton::with_label(
                        &format!("https://www.themoviedb.org/person/{id}"),
                        &crate::i18n::text("Biografía y datos: TMDB"),
                    );
                    credit.set_halign(gtk::Align::Start);
                    text.append(&credit);
                }
                while let Some(child) = movies.first_child() {
                    movies.remove(&child);
                }
                let items: Vec<Item> =
                    serde_json::from_value(value["items"].clone()).unwrap_or_default();
                movies.append(&label(
                    &format!(
                        "{} · {} títulos",
                        if is_director {
                            "Dirigidas · En tu biblioteca"
                        } else {
                            "En tu biblioteca"
                        },
                        items.len()
                    ),
                    "section-title",
                ));
                if items.is_empty() {
                    movies.append(&label(
                        "No hay películas ni series con esta participación en tu biblioteca.",
                        "metadata",
                    ));
                } else {
                    movies.append(&grid_priority(items, &images, &nav, &play, true));
                }
                glib::ControlFlow::Break
            }
        ),
    );
}

fn movies_in_genre(items: Vec<Item>, genre: &str) -> Vec<Item> {
    let mut movies: Vec<_> = items
        .into_iter()
        .filter(|item| {
            item.kind == "Movie"
                && item.media_category != "MusicVideo"
                && genre_names(item).contains(&genre)
        })
        .collect();
    movies.sort_by_key(|item| item.title().to_lowercase());
    movies
}

fn genre_detail(genre: &str, images: &Rc<Images>, nav: &adw::NavigationView, play: &Play) {
    let genre = genre.to_owned();
    let body = vertical(20);
    margin(&body, 32);
    body.append(&label(&genre, "hero-title"));
    let status = label("Buscando películas en tu biblioteca…", "metadata");
    body.append(&status);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    nav.push(&adw::NavigationPage::new(&scroll, &genre));
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(query(None));
    });
    glib::timeout_add_local(
        Duration::from_millis(100),
        glib::clone!(
            #[weak]
            body,
            #[weak]
            status,
            #[weak]
            nav,
            #[strong]
            images,
            #[strong]
            play,
            #[strong]
            genre,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                match rx.try_recv() {
                    Ok(Ok(catalog)) => {
                        let movies = movies_in_genre(catalog.items, &genre);
                        status.set_text(&crate::i18n::text(&format!(
                            "{} películas en tu biblioteca",
                            movies.len()
                        )));
                        if movies.is_empty() {
                            body.append(&label(
                                "No hay películas de este género en tu biblioteca.",
                                "metadata",
                            ));
                        } else {
                            body.append(&grid_priority(movies, &images, &nav, &play, true));
                        }
                    }
                    Ok(Err(error)) => status.set_text(&crate::i18n::text(&error)),
                    Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                    Err(_) => status.set_text(&crate::i18n::text("La consulta se interrumpió.")),
                }
                glib::ControlFlow::Break
            }
        ),
    );
}

fn season_title(number: Option<u32>) -> String {
    match number {
        Some(0) => crate::i18n::text("Especiales"),
        Some(number) => format!("{} {number}", crate::i18n::text("Temporada")),
        None => crate::i18n::text("Sin temporada"),
    }
}

fn season_detail(
    series: &Item,
    artwork: &Item,
    title: &str,
    episodes: &[Item],
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
) {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 32);
    margin(&content, 36);
    content.set_margin_top(110);
    let poster = images.picture(artwork, false, 300, 450, true);
    poster.set_content_fit(gtk::ContentFit::Contain);
    let poster_frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(300)
        .max_content_width(300)
        .min_content_height(450)
        .max_content_height(450)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .valign(gtk::Align::Start)
        .child(&poster)
        .build();
    content.append(&poster_frame);
    let list = vertical(14);
    list.set_hexpand(true);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    header.add_css_class("season-heading");
    let names = vertical(8);
    names.set_hexpand(true);
    names.append(&label(&series.title(), "title-3"));
    names.append(&label(title, "detail-title"));
    names.append(&label(
        &format!("{} {}", episodes.len(), crate::i18n::text("episodios")),
        "metadata",
    ));
    header.append(&names);
    let mut current = episodes.to_vec();
    for episode in &mut current {
        play.progress.borrow().apply_to_item(episode);
    }
    if let Some(next) = current
        .iter()
        .find(|e| !e.unavailable && !e.user_data.played)
        .or_else(|| current.iter().find(|e| !e.unavailable))
    {
        let start = play_button(next, play);
        start.set_valign(gtk::Align::Center);
        header.append(&start);
    }
    list.append(&header);
    for episode in current {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
        row.add_css_class("season-episode");
        let thumbnail = images.picture(&episode, true, 256, 144, true);
        thumbnail.remove_css_class("top-backdrop");
        thumbnail.add_css_class("resume-art");
        thumbnail.set_content_fit(gtk::ContentFit::Cover);
        let frame = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .min_content_width(256)
            .max_content_width(256)
            .min_content_height(144)
            .max_content_height(144)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .child(&thumbnail)
            .build();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&frame));
        let icon = gtk::Image::from_icon_name("media-playback-start-symbolic");
        icon.set_pixel_size(32);
        icon.add_css_class("detail-poster-icon");
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        icon.set_can_target(false);
        overlay.add_overlay(&icon);
        let direct = play_button(&episode, play);
        direct.remove_css_class("pill");
        direct.remove_css_class("suggested-action");
        direct.add_css_class("detail-poster-button");
        direct.set_child(Some(&overlay));
        direct.set_valign(gtk::Align::Center);
        row.append(&direct);
        let info = vertical(10);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);
        let name = label(
            &format!("{}. {}", episode.index_number.unwrap_or(0), episode.name),
            "title-3",
        );
        name.set_wrap(true);
        info.append(&name);
        let facts = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let duration = episode.run_time_ticks.unwrap_or(0.0) / 10_000_000.0;
        if duration > 0.0 {
            facts.append(&label(
                &format!("{} min", (duration / 60.0).round() as u64),
                "metadata",
            ));
        }
        if let Some(rating) = episode.community_rating {
            let star = label("★", "rating-star");
            facts.append(&star);
            facts.append(&label(&format!("{rating:.1}"), "heading"));
        }
        info.append(&facts);
        if !episode.overview.is_empty() {
            let overview = label(&episode.overview, "synopsis");
            overview.set_lines(4);
            overview.set_ellipsize(gtk::pango::EllipsizeMode::End);
            overview.set_max_width_chars(80);
            info.append(&overview);
        }
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let details = gtk::Button::from_icon_name("dialog-information-symbolic");
        details.set_tooltip_text(Some(&crate::i18n::text("Información multimedia")));
        details.add_css_class("flat");
        details.connect_clicked(glib::clone!(
            #[strong]
            episode,
            #[strong]
            images,
            #[weak]
            nav,
            #[strong]
            play,
            move |_| detail(&episode, &images, &nav, &play)
        ));
        actions.append(&details);
        for (icon, tooltip, active, favorite) in [
            (
                "object-select-symbolic",
                "Visto",
                episode.user_data.played,
                false,
            ),
            (
                "emblem-favorite-symbolic",
                "Favorito",
                play.progress.borrow().favorite(&episode),
                true,
            ),
        ] {
            let toggle = gtk::ToggleButton::new();
            toggle.set_icon_name(icon);
            toggle.add_css_class("flat");
            toggle.set_tooltip_text(Some(&crate::i18n::text(tooltip)));
            toggle.set_active(active);
            toggle.connect_toggled(glib::clone!(
                #[strong]
                episode,
                #[strong]
                play,
                move |b| {
                    let action = if favorite {
                        LibraryAction::ToggleFavorite
                    } else if b.is_active() {
                        LibraryAction::Watched
                    } else {
                        LibraryAction::Unwatched
                    };
                    if let Err(error) = play.progress.borrow_mut().edit(&episode, action) {
                        eprintln!("{error}");
                        return;
                    }
                    play.refresh_cards();
                    play.changed.activate(None);
                }
            ));
            actions.append(&toggle);
        }
        let menu = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text(crate::i18n::text("Más opciones"))
            .build();
        menu.add_css_class("flat");
        menu.set_popover(Some(&title_menu(&episode, images, nav, play, true)));
        actions.append(&menu);
        info.append(&actions);
        row.append(&info);
        list.append(&row);
    }
    content.append(&list);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&content)
        .build();
    scroll.add_css_class("detail-scroll");
    let stage = gtk::Overlay::new();
    stage.set_child(Some(&vertical(0)));
    let background = images.picture(series, true, 400, 400, true);
    background.set_hexpand(true);
    background.set_vexpand(true);
    background.set_can_target(false);
    stage.add_overlay(&background);
    let shade = vertical(0);
    shade.add_css_class("detail-shade");
    shade.set_can_target(false);
    stage.add_overlay(&shade);
    stage.add_overlay(&scroll);
    nav.push(&adw::NavigationPage::new(&stage, title));
}

fn series_sections(
    series: &Item,
    mut episodes: Vec<Item>,
    images: &Rc<Images>,
    nav: &adw::NavigationView,
    play: &Play,
) -> gtk::Box {
    let body = vertical(30);
    episodes.retain(|item| item.kind == "Episode");
    episodes.sort_by_key(|item| (item.parent_index_number, item.index_number));
    for item in &mut episodes {
        play.progress.borrow().apply_to_item(item);
    }
    let next = episodes
        .iter()
        .filter(|item| {
            !item.unavailable
                && !item.user_data.played
                && item.user_data.playback_position_ticks > 0.0
        })
        .max_by_key(|item| play.progress.borrow().last_played(item))
        .or_else(|| {
            episodes
                .iter()
                .find(|item| !item.unavailable && !item.user_data.played)
        });
    if let Some(next) = next {
        let continuation = vertical(14);
        continuation.append(&label("A continuación", "section-title"));
        continuation.append(&card_layout(next, images, nav, play, true, true));
        body.append(&continuation);
    }
    let mut seasons = std::collections::BTreeMap::<Option<u32>, Vec<Item>>::new();
    for episode in episodes {
        seasons
            .entry(episode.parent_index_number)
            .or_default()
            .push(episode);
    }
    body.append(&label("Temporadas", "section-title"));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    for (number, episodes) in seasons {
        let title = season_title(number);
        let mut artwork = series.clone();
        if let Some(path) = number.and_then(|n| series.season_posters.get(&n.to_string())) {
            artwork.local_poster = path.clone();
        }
        let content = vertical(10);
        let picture = images.picture(&artwork, false, 180, 270, true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        let frame = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .min_content_width(180)
            .max_content_width(180)
            .min_content_height(270)
            .max_content_height(270)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .child(&picture)
            .build();
        content.append(&frame);
        content.append(&label(&title, "heading"));
        content.append(&label(
            &format!("{} {}", episodes.len(), crate::i18n::text("episodios")),
            "metadata",
        ));
        let button = gtk::Button::new();
        button.add_css_class("poster-card");
        button.set_child(Some(&content));
        button.set_valign(gtk::Align::Start);
        button.connect_clicked(glib::clone!(
            #[strong]
            images,
            #[weak]
            nav,
            #[strong]
            play,
            #[strong]
            series,
            move |_| {
                season_detail(&series, &artwork, &title, &episodes, &images, &nav, &play);
            }
        ));
        if std::env::var("PROJEKTOR_SEASON_PREVIEW").ok().as_deref()
            == number.map(|n| n.to_string()).as_deref()
        {
            glib::timeout_add_local_once(
                Duration::from_secs(1),
                glib::clone!(
                    #[weak]
                    button,
                    move || button.emit_clicked()
                ),
            );
        }
        row.append(&button);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&row)
        .build();
    body.append(&scroll);
    body
}

fn detail(item: &Item, images: &Rc<Images>, nav: &adw::NavigationView, play: &Play) {
    if item.kind == "Person" {
        person_detail(item, images, nav, play);
        return;
    }
    let body = vertical(0);
    let information = vertical(20);
    margin(&information, 36);
    information.set_margin_top(if item.kind == "Series" { 70 } else { 110 });
    let management = title_menu(item, images, nav, play, true);
    let summary = gtk::Box::new(gtk::Orientation::Horizontal, 40);
    summary.set_valign(gtk::Align::Start);
    let (poster_width, poster_height) = if item.kind == "Series" {
        (320, 480)
    } else {
        (360, 540)
    };
    let poster = images.picture(item, false, poster_width, poster_height, true);
    poster.set_content_fit(gtk::ContentFit::Contain);
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .min_content_width(poster_width)
        .max_content_width(poster_width)
        .min_content_height(poster_height)
        .max_content_height(poster_height)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .valign(gtk::Align::Start)
        .child(&poster)
        .build();
    if item.playable() {
        let direct = play_button(item, play);
        direct.remove_css_class("pill");
        direct.remove_css_class("suggested-action");
        direct.add_css_class("detail-poster-button");
        direct.set_valign(gtk::Align::Start);
        direct.set_tooltip_text(Some(&crate::i18n::text(&format!(
            "Reproducir {}",
            item.title()
        ))));
        let artwork = gtk::Overlay::new();
        artwork.set_child(Some(&frame));
        let icon = gtk::Image::from_icon_name("media-playback-start-symbolic");
        icon.set_pixel_size(32);
        icon.add_css_class("detail-poster-icon");
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        icon.set_can_target(false);
        artwork.add_overlay(&icon);
        direct.set_child(Some(&artwork));
        summary.append(&direct);
    } else {
        summary.append(&frame);
    }
    let text = vertical(24);
    text.add_css_class("detail-information");
    text.set_hexpand(true);
    text.append(&detail_actions(item, play, &management));
    if item.playable() {
        text.append(&detail_tracks(item, play));
    }
    for tagline in &item.taglines {
        text.append(&label(tagline, "title-3"));
    }
    text.append(&label(
        if item.overview.is_empty() {
            "Sin sinopsis disponible en los metadatos."
        } else {
            &item.overview
        },
        "synopsis",
    ));
    let genres = genre_names(item);
    if !genres.is_empty() {
        text.append(&label("Géneros:", "detail-fact-heading"));
        let links = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(4)
            .min_children_per_line(1)
            .max_children_per_line(12)
            .halign(gtk::Align::Start)
            .build();
        for genre in genres {
            let genre = genre.to_owned();
            let button = gtk::Button::with_label(&crate::i18n::text(&genre));
            button.add_css_class("flat");
            button.set_tooltip_text(Some(&crate::i18n::text(&format!(
                "Ver películas de {genre}"
            ))));
            button.connect_clicked(glib::clone!(
                #[strong]
                genre,
                #[strong]
                images,
                #[weak]
                nav,
                #[strong]
                play,
                move |_| genre_detail(&genre, &images, &nav, &play)
            ));
            if std::env::var("PROJEKTOR_GENRE_CLICK_TEST").ok().as_deref() == Some(genre.as_str()) {
                glib::timeout_add_local_once(
                    Duration::from_secs(2),
                    glib::clone!(
                        #[weak]
                        button,
                        move || button.emit_clicked()
                    ),
                );
            }
            links.insert(&button, -1);
        }
        text.append(&links);
    }
    let mut facts = Vec::new();
    let directors = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for person in item.people.iter().filter(|p| p.kind == "Director") {
        let button = gtk::Button::with_label(&crate::i18n::text(&person.name));
        button.add_css_class("flat");
        button.set_halign(gtk::Align::Start);
        let mut provider_ids = HashMap::from([("PersonRole".into(), "Director".into())]);
        if let Some(id) = person.tmdb_id {
            provider_ids.insert("Tmdb".into(), id.to_string());
        }
        let director = Item {
            name: person.name.clone(),
            local_poster: person.local_poster.clone(),
            kind: "Person".into(),
            provider_ids,
            ..Default::default()
        };
        button.connect_clicked(glib::clone!(
            #[strong]
            director,
            #[strong]
            images,
            #[weak]
            nav,
            #[strong]
            play,
            move |_| person_detail(&director, &images, &nav, &play)
        ));
        if std::env::var("PROJEKTOR_DIRECTOR_CLICK_TEST")
            .ok()
            .as_deref()
            == Some(person.name.as_str())
        {
            glib::timeout_add_local_once(
                Duration::from_secs(2),
                glib::clone!(
                    #[weak]
                    button,
                    #[weak]
                    nav,
                    #[strong]
                    director,
                    move || {
                        button.emit_clicked();
                        assert_eq!(nav.visible_page().unwrap().title(), director.name);
                        eprintln!("DIRECTOR_CLICK_TEST: clic abre ficha del director");
                    }
                ),
            );
        }
        directors.append(&button);
    }
    if directors.first_child().is_some() {
        text.append(&label("Dirección:", "detail-fact-heading"));
        text.append(&directors);
    }
    {
        let (heading, kind) = ("Guion", "Writer");
        facts.push((
            heading,
            item.people
                .iter()
                .filter(|p| p.kind == kind)
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    facts.push((
        "Estudios",
        item.studios
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    ));
    facts.push(("Países", item.production_locations.join(", ")));
    facts.push(("Etiquetas", item.tags.join(" · ")));
    for (heading, value) in facts {
        if !value.is_empty() {
            text.append(&detail_fact(heading, &value));
        }
    }
    let links = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    for (provider, prefix) in [
        ("Imdb", "https://www.imdb.com/title/"),
        ("Tmdb", "https://www.themoviedb.org/movie/"),
    ] {
        if let Some(id) = item.provider_ids.get(provider)
            && id.chars().all(|c| c.is_ascii_alphanumeric())
        {
            let prefix = if provider == "Tmdb" && item.kind == "Series" {
                "https://www.themoviedb.org/tv/"
            } else {
                prefix
            };
            links.append(&gtk::LinkButton::with_label(
                &format!("{prefix}{id}"),
                provider,
            ));
        }
    }
    text.append(&links);
    summary.append(&text);
    information.append(&summary);
    let children = vertical(24);
    if item.kind == "Series" {
        text.append(&children);
    } else {
        information.append(&children);
    }
    let cast: Vec<_> = item
        .people
        .iter()
        .filter(|p| p.kind == "Actor")
        .take(16)
        .map(|p| Item {
            name: p.name.clone(),
            overview: p.role.clone().unwrap_or_default(),
            local_poster: p.local_poster.clone(),
            kind: "Person".into(),
            provider_ids: p
                .tmdb_id
                .map(|id| HashMap::from([("Tmdb".into(), id.to_string())]))
                .unwrap_or_default(),
            ..Default::default()
        })
        .collect();
    if !cast.is_empty() {
        information.append(&shelf("Reparto", &cast, images, nav, play));
    }
    if item.playable() {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(query(None));
        });
        glib::timeout_add_local(
            Duration::from_millis(100),
            glib::clone!(
                #[weak]
                information,
                #[weak]
                nav,
                #[strong]
                images,
                #[strong]
                play,
                #[strong]
                item,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let Ok(result) = rx.try_recv() else {
                        return glib::ControlFlow::Continue;
                    };
                    if let Ok(catalog) = result {
                        let mut similar: Vec<_> = catalog
                            .items
                            .into_iter()
                            .filter(|i| i.kind == "Movie" && i.path != item.path)
                            .map(|i| {
                                let score =
                                    i.genres.iter().filter(|g| item.genres.contains(g)).count();
                                (score, i)
                            })
                            .filter(|(score, _)| *score > 0)
                            .collect();
                        similar.sort_by(|a, b| {
                            b.0.cmp(&a.0).then_with(|| {
                                b.1.community_rating
                                    .unwrap_or(0.0)
                                    .total_cmp(&a.1.community_rating.unwrap_or(0.0))
                            })
                        });
                        let related: Vec<_> =
                            similar.into_iter().take(20).map(|(_, i)| i).collect();
                        if !related.is_empty() {
                            information.append(&shelf(
                                "Más como esto",
                                &related,
                                &images,
                                &nav,
                                &play,
                            ));
                        }
                    }
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    if !item.playable() {
        let pending = label("Cargando títulos…", "metadata");
        children.append(&pending);
        let (tx, rx) = mpsc::channel();
        let id = item.id.clone();
        thread::spawn(move || {
            let _ = tx.send(query(Some(&id)));
        });
        glib::timeout_add_local(
            Duration::from_millis(100),
            glib::clone!(
                #[weak]
                children,
                #[weak]
                pending,
                #[strong]
                item,
                #[strong]
                images,
                #[weak]
                nav,
                #[strong]
                play,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if let Ok(result) = rx.try_recv() {
                        match result {
                            Ok(c) => {
                                pending.set_visible(false);
                                if item.kind == "Series" {
                                    children.append(&series_sections(
                                        &item, c.items, &images, &nav, &play,
                                    ));
                                } else {
                                    children.append(&grid_priority(
                                        c.items, &images, &nav, &play, true,
                                    ));
                                }
                            }
                            Err(e) => pending.set_text(&crate::i18n::text(&e)),
                        }
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    body.append(&information);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    let stage = gtk::Overlay::new();
    stage.set_child(Some(&gtk::Box::new(gtk::Orientation::Vertical, 0)));
    let background = images.picture(item, true, 400, 400, true);
    background.remove_css_class("top-backdrop");
    background.set_content_fit(gtk::ContentFit::Cover);
    background.set_hexpand(true);
    background.set_vexpand(true);
    background.set_can_target(false);
    stage.add_overlay(&background);
    let shade = vertical(0);
    shade.add_css_class("detail-shade");
    shade.set_can_target(false);
    stage.add_overlay(&shade);
    scroll.add_css_class("detail-scroll");
    stage.add_overlay(&scroll);
    nav.push(&adw::NavigationPage::new(&stage, &item.title()));
}

pub fn build(
    open_media: OpenMedia,
    progress: Rc<RefCell<Progress>>,
    preferences: Rc<RefCell<crate::settings::Settings>>,
) -> gtk::Box {
    let open = Rc::new(glib::clone!(
        #[strong]
        progress,
        move |item: Item, start: f64| {
            if let Some(path) = item.local_path() {
                progress.borrow_mut().register_item(&item);
                open_media(path, start, item.title());
            }
        }
    ));
    let play = Play {
        preferences,
        open,
        progress: progress.clone(),
        cards: Rc::new(RefCell::new(Vec::new())),
        changed: gio::SimpleAction::new("library-state", None),
    };
    let root = vertical(0);
    root.add_css_class("library");
    let images = Images::new();
    let nav = adw::NavigationView::new();
    nav.set_vexpand(true);
    let page = vertical(0);
    let navigation = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    margin(&navigation, 14);
    navigation.add_css_class("library-navigation");
    let logo_texture = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(
        concat!(env!("CARGO_MANIFEST_DIR"), "/resources/djr-logo.svg"),
        104,
        44,
        true,
    )
    .ok()
    .map(|p| gdk::Texture::for_pixbuf(&p));
    let logo = gtk::Picture::new();
    logo.set_paintable(logo_texture.as_ref());
    logo.set_can_shrink(true);
    logo.set_content_fit(gtk::ContentFit::Contain);
    logo.set_size_request(104, 44);
    logo.set_valign(gtk::Align::Center);
    let logo_button = gtk::Button::new();
    logo_button.set_child(Some(&logo));
    logo_button.add_css_class("flat");
    logo_button.set_valign(gtk::Align::Center);
    logo_button.set_tooltip_text(Some(&crate::i18n::text("Inicio")));
    logo_button.update_property(&[gtk::accessible::Property::Label(&crate::i18n::text(
        "Inicio",
    ))]);
    navigation.append(&logo_button);
    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    let back_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    back_content.append(&gtk::Image::from_icon_name("go-previous-symbolic"));
    back_content.append(&gtk::Label::new(Some(&crate::i18n::text("Volver"))));
    back.set_child(Some(&back_content));
    back.set_tooltip_text(Some(&crate::i18n::text("Volver a la ficha anterior")));
    back.add_css_class("flat");
    back.set_valign(gtk::Align::Center);
    back.set_sensitive(false);
    back.connect_clicked(glib::clone!(
        #[weak]
        nav,
        move |_| {
            nav.pop();
        }
    ));
    nav.connect_visible_page_notify(glib::clone!(
        #[weak]
        back,
        move |nav| back.set_sensitive(nav.navigation_stack().n_items() > 1)
    ));
    navigation.append(&back);
    let forward = gtk::Button::from_icon_name("go-next-symbolic");
    forward.set_tooltip_text(Some(&crate::i18n::text("Avanzar")));
    forward.add_css_class("flat");
    forward.set_valign(gtk::Align::Center);
    forward.set_sensitive(false);
    let future = Rc::new(RefCell::new(Vec::<adw::NavigationPage>::new()));
    let advancing = Rc::new(Cell::new(false));
    nav.connect_popped(glib::clone!(
        #[strong]
        future,
        #[weak]
        forward,
        move |_, page| {
            future.borrow_mut().push(page.clone());
            forward.set_sensitive(true);
        }
    ));
    nav.connect_pushed(glib::clone!(
        #[strong]
        future,
        #[strong]
        advancing,
        #[weak]
        forward,
        move |_| {
            if !advancing.get() {
                future.borrow_mut().clear();
                forward.set_sensitive(false);
            }
        }
    ));
    forward.connect_clicked(glib::clone!(
        #[weak]
        nav,
        #[strong]
        future,
        #[strong]
        advancing,
        move |button| {
            let next = future.borrow_mut().pop();
            if let Some(page) = next {
                advancing.set(true);
                nav.push(&page);
                advancing.set(false);
            }
            button.set_sensitive(!future.borrow().is_empty());
        }
    ));
    navigation.append(&forward);
    if let Ok(expected) = std::env::var("PROJEKTOR_BACK_BUTTON_TEST") {
        glib::timeout_add_local_once(
            Duration::from_secs(5),
            glib::clone!(
                #[weak]
                nav,
                #[weak]
                back,
                #[weak]
                forward,
                move || {
                    assert_eq!(nav.visible_page().unwrap().title(), expected);
                    assert!(back.is_sensitive());
                    back.emit_clicked();
                    assert_eq!(
                        nav.visible_page().unwrap().title(),
                        "Sin City: Ciudad del pecado"
                    );
                    glib::timeout_add_local_once(
                        Duration::from_millis(700),
                        glib::clone!(
                            #[weak]
                            nav,
                            #[weak]
                            forward,
                            move || {
                                assert!(forward.is_sensitive());
                                forward.emit_clicked();
                                assert_eq!(nav.visible_page().unwrap().title(), expected);
                                eprintln!(
                                    "BACK_BUTTON_TEST: volver y avanzar por fichas correctos"
                                );
                            }
                        ),
                    );
                }
            ),
        );
    }
    let tabs = [
        "Inicio",
        "Películas",
        "Series",
        "Sagas",
        "Favoritos",
        "Videos musicales",
        "Música",
    ];
    let icons = [
        "go-home-symbolic",
        "video-x-generic-symbolic",
        "video-display-symbolic",
        "folder-videos-symbolic",
        "emblem-favorite-symbolic",
        "folder-music-symbolic",
        "audio-x-generic-symbolic",
    ];
    let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let mut buttons = Vec::new();
    for (name, icon) in tabs.iter().zip(icons) {
        let button = gtk::ToggleButton::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&gtk::Image::from_icon_name(icon));
        content.append(&gtk::Label::new(Some(&crate::i18n::text(name))));
        button.set_child(Some(&content));
        button.set_tooltip_text(Some(&crate::i18n::text(name)));
        button.add_css_class("nav-tab");
        button.set_visible(*name != "Música");
        button.set_valign(gtk::Align::Center);
        if let Some(first) = buttons.first() {
            button.set_group(Some(first));
        }
        tab_bar.append(&button);
        buttons.push(button);
    }
    let tab_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .max_content_width(980)
        .hexpand(true)
        .child(&tab_bar)
        .build();
    navigation.append(&tab_scroll);
    buttons[0].set_active(true);
    let home_button = buttons[0].clone();
    logo_button.connect_clicked(glib::clone!(
        #[weak]
        home_button,
        move |_| home_button.emit_clicked()
    ));
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(&crate::i18n::text("Buscar en la biblioteca")));
    search.set_hexpand(false);
    search.set_width_chars(18);
    search.set_valign(gtk::Align::Center);
    navigation.append(&search);
    let cast_control = crate::cast::button();
    cast_control.set_valign(gtk::Align::Center);
    cast_control.connect_clicked(glib::clone!(
        #[weak]
        nav,
        #[strong]
        progress,
        #[strong]
        play,
        move |_| {
            let action = play.changed.clone();
            crate::cast::show_active(
                &nav,
                progress.clone(),
                Rc::new(move || action.activate(None)),
            );
        }
    ));
    navigation.append(&cast_control);

    root.append(&navigation);
    root.append(&nav);
    let state_label = label("Leyendo biblioteca local…", "metadata");
    state_label.set_margin_start(28);
    state_label.set_margin_bottom(8);
    page.append(&state_label);
    let retry = gtk::Button::with_label(&crate::i18n::text("Actualizar catálogo"));
    retry.set_halign(gtk::Align::Center);
    retry.set_visible(false);
    page.append(&retry);
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    page.append(&stack);
    let home = adw::NavigationPage::new(&page, "Projektor");
    nav.add(&home);
    let catalog = Rc::new(RefCell::new(None::<Catalog>));
    let selected = Rc::new(Cell::new(0usize));
    let resume_slot = vertical(0);
    let update_resume: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        catalog,
        #[strong]
        progress,
        #[weak]
        resume_slot,
        #[strong]
        images,
        #[weak]
        nav,
        #[strong]
        play,
        move || {
            while let Some(child) = resume_slot.first_child() {
                resume_slot.remove(&child);
            }
            if let Some(c) = catalog.borrow().as_ref() {
                let items = watching_items(c, &progress.borrow());
                if !items.is_empty() {
                    resume_slot.append(&shelf_layout(
                        "Seguir viendo",
                        &items,
                        &images,
                        &nav,
                        &play,
                        true,
                    ));
                }
            }
        }
    ));
    let weak_resume = Rc::downgrade(&update_resume);
    play.changed.connect_activate(move |_, _| {
        if let Some(update) = weak_resume.upgrade() {
            update();
        }
    });
    root.connect_map(glib::clone!(
        #[strong]
        play,
        #[strong]
        update_resume,
        move |_| {
            play.refresh_cards();
            update_resume();
        }
    ));
    let rebuild: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        catalog,
        #[weak]
        stack,
        #[weak]
        nav,
        #[weak]
        search,
        #[strong]
        selected,
        #[strong]
        resume_slot,
        #[strong]
        update_resume,
        #[strong]
        images,
        #[strong]
        play,
        move || {
            let data = catalog.borrow();
            let Some(c) = data.as_ref() else {
                return;
            };
            let query = search.text().to_lowercase();
            let key = if query.is_empty() {
                format!("tab{}", selected.get())
            } else {
                "search".into()
            };
            if query.is_empty() && selected.get() != 4 && stack.child_by_name(&key).is_some() {
                stack.set_visible_child_name(&key);
                return;
            }
            if let Some(child) = stack.child_by_name(&key) {
                stack.remove(&child);
            }
            let body = vertical(28);
            margin(&body, 26);
            if selected.get() == 0 && query.is_empty() {
                body.append(&featured(&c.items, "Movie", &images, &play, &nav));
                if let Some(parent) = resume_slot.parent().and_downcast::<gtk::Box>() {
                    parent.remove(&resume_slot);
                }
                update_resume();
                for carousel in crate::home_layout::configured(&c.items)
                    .into_iter()
                    .filter(|r| r.enabled)
                {
                    if carousel.key == "watching" {
                        body.append(&resume_slot);
                        continue;
                    }
                    let mut items: Vec<Item> = match carousel.key.as_str() {
                        "latest" => latest_movies(&c.items),
                        "next" => c.next_up.clone(),
                        "sagas" => c
                            .items
                            .iter()
                            .filter(|i| i.kind == "BoxSet" && i.media_category != "MusicVideo")
                            .cloned()
                            .collect(),
                        "series" => c
                            .items
                            .iter()
                            .filter(|i| i.kind == "Series")
                            .cloned()
                            .collect(),
                        "musicvideos" => c
                            .items
                            .iter()
                            .filter(|i| i.media_category == "MusicVideo")
                            .cloned()
                            .collect(),
                        "favorites" => c
                            .items
                            .iter()
                            .filter(|i| play.progress.borrow().favorite(i))
                            .cloned()
                            .collect(),
                        key => key.strip_prefix("genre:").map_or_else(Vec::new, |genre| {
                            c.items
                                .iter()
                                .filter(|i| {
                                    matches!(i.kind.as_str(), "Movie" | "Series")
                                        && genre_names(i).contains(&genre)
                                })
                                .cloned()
                                .collect()
                        }),
                    };
                    if carousel.key == "musicvideos" {
                        items.sort_by_key(|i| (i.kind != "BoxSet", i.name.to_lowercase()));
                    }
                    if !items.is_empty() {
                        body.append(&shelf(&carousel.title, &items, &images, &nav, &play));
                    }
                }
            } else {
                let mut items: Vec<_> = c
                    .items
                    .iter()
                    .filter(|i| {
                        if !query.is_empty() {
                            matches!(i.kind.as_str(), "Movie" | "Series" | "BoxSet")
                                && i.matches_search(&query)
                        } else {
                            match selected.get() {
                                1 => i.kind == "Movie" && i.media_category != "MusicVideo",
                                2 => i.kind == "Series",
                                4 => play.progress.borrow().favorite(i),
                                5 => i.media_category == "MusicVideo",
                                6 => {
                                    matches!(
                                        i.kind.as_str(),
                                        "MusicAlbum" | "MusicArtist" | "Audio"
                                    ) && !i.unavailable
                                }
                                _ => i.kind == "BoxSet" || i.kind == "Series",
                            }
                        }
                    })
                    .cloned()
                    .collect();
                items.sort_by_key(|i| i.name.to_lowercase());
                if query.is_empty() && matches!(selected.get(), 1..=3) {
                    let kind = match selected.get() {
                        2 => "Series",
                        3 => "BoxSet",
                        _ => "Movie",
                    };
                    body.append(&featured(&items, kind, &images, &play, &nav));
                }
                body.append(&label(
                    &if query.is_empty() {
                        if selected.get() == 6 {
                            format!(
                                "Música · {} álbumes · {} artistas · {} canciones",
                                items.iter().filter(|i| i.kind == "MusicAlbum").count(),
                                items.iter().filter(|i| i.kind == "MusicArtist").count(),
                                items.iter().filter(|i| i.kind == "Audio").count()
                            )
                        } else {
                            format!("{} · {} títulos", tabs[selected.get()], items.len())
                        }
                    } else {
                        format!("Resultados · {} títulos", items.len())
                    },
                    "section-title",
                ));
                if items.is_empty() {
                    body.append(&label(
                        if c.items.is_empty() {
                            "Agregá carpetas y escanealas desde Configuración → Bibliotecas."
                        } else {
                            "No encontramos títulos con esa búsqueda."
                        },
                        "metadata",
                    ));
                }
                if matches!(selected.get(), 3 | 6) && query.is_empty() {
                    let substack = gtk::Stack::new();
                    let filters = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let mut first: Option<gtk::ToggleButton> = None;
                    let filter_file = if selected.get() == 6 {
                        "musica-tab"
                    } else {
                        "colecciones-tab"
                    };
                    let saved = std::fs::read_to_string(
                        glib::user_config_dir().join("projektor").join(filter_file),
                    )
                    .unwrap_or_else(|_| "Todo".into());
                    for name in if selected.get() == 6 {
                        ["Álbumes", "Artistas", "Canciones"]
                    } else {
                        ["Todo", "Sagas", "Series"]
                    } {
                        let list = items
                            .iter()
                            .filter(|i| {
                                name == "Todo"
                                    || (name == "Sagas" && i.kind == "BoxSet")
                                    || (name == "Series" && i.kind == "Series")
                                    || (name == "Álbumes" && i.kind == "MusicAlbum")
                                    || (name == "Artistas" && i.kind == "MusicArtist")
                                    || (name == "Canciones" && i.kind == "Audio")
                            })
                            .cloned()
                            .collect();
                        substack.add_named(&grid(list, &images, &nav, &play), Some(name));
                        let button = gtk::ToggleButton::with_label(&crate::i18n::text(name));
                        if let Some(ref b) = first {
                            button.set_group(Some(b));
                        } else {
                            first = Some(button.clone());
                        }
                        button.connect_toggled(glib::clone!(
                            #[weak]
                            substack,
                            move |b| {
                                if b.is_active() {
                                    substack.set_visible_child_name(name);
                                    let dir = glib::user_config_dir().join("projektor");
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = std::fs::write(dir.join(filter_file), name);
                                }
                            }
                        ));
                        filters.append(&button);
                        if saved == name
                            || (selected.get() == 6 && saved == "Todo" && name == "Álbumes")
                        {
                            button.set_active(true);
                        }
                    }
                    body.append(&filters);
                    body.append(&substack);
                } else {
                    body.append(&grid(items, &images, &nav, &play));
                }
            }
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&body)
                .build();
            stack.add_named(&scroll, Some(&key));
            stack.set_visible_child_name(&key);
            if std::env::var_os("PROJEKTOR_WATCHING_PREVIEW").is_some()
                || std::env::var_os("PROJEKTOR_GENRES_PREVIEW").is_some()
            {
                glib::timeout_add_local_once(
                    Duration::from_millis(500),
                    glib::clone!(
                        #[weak]
                        scroll,
                        move || {
                            if std::env::var_os("PROJEKTOR_GENRES_PREVIEW").is_some() {
                                if let Some(window) = scroll.root().and_downcast::<gtk::Window>() {
                                    window.maximize();
                                }
                                scroll.vadjustment().set_value(1400.0);
                            } else {
                                scroll.vadjustment().set_value(330.0);
                            }
                        }
                    ),
                );
            }
        }
    ));
    for (index, button) in buttons.iter().enumerate() {
        button.connect_clicked(glib::clone!(
            #[weak]
            nav,
            #[weak]
            home,
            #[weak]
            search,
            #[strong]
            rebuild,
            #[strong]
            future,
            #[weak]
            forward,
            move |_| {
                nav.pop_to_page(&home);
                future.borrow_mut().clear();
                forward.set_sensitive(false);
                search.set_text(&crate::i18n::text(""));
                rebuild();
            }
        ));
        button.connect_toggled(glib::clone!(
            #[strong]
            selected,
            #[strong]
            rebuild,
            move |b| {
                if b.is_active() {
                    selected.set(index);
                    rebuild();
                }
            }
        ));
    }
    nav.connect_visible_page_notify(glib::clone!(
        #[strong]
        selected,
        #[strong]
        rebuild,
        move |nav| {
            if nav.navigation_stack().n_items() == 1 && selected.get() == 4 {
                rebuild();
            }
        }
    ));
    search.connect_search_changed(glib::clone!(
        #[strong]
        rebuild,
        #[weak]
        nav,
        #[weak]
        home,
        move |_| {
            nav.pop_to_page(&home);
            rebuild();
        }
    ));
    let applied_view_revision = Rc::new(Cell::new(crate::catalog::view_revision()));
    let refreshing = Rc::new(Cell::new(false));
    let refresh: Rc<dyn Fn()> = Rc::new(glib::clone!(
        #[strong]
        applied_view_revision,
        #[strong]
        refreshing,
        #[weak]
        state_label,
        #[weak]
        retry,
        #[weak]
        stack,
        #[strong]
        catalog,
        #[strong]
        progress,
        #[strong]
        rebuild,
        move || {
            if refreshing.replace(true) {
                return;
            }
            let requested_view_revision = crate::catalog::view_revision();
            if catalog.borrow().is_none() {
                state_label.set_text(&crate::i18n::text("Leyendo biblioteca local…"));
            }
            retry.set_visible(false);
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = tx.send(query(None));
            });
            glib::timeout_add_local(
                Duration::from_millis(100),
                glib::clone!(
                    #[strong]
                    refreshing,
                    #[strong]
                    applied_view_revision,
                    #[weak]
                    state_label,
                    #[weak]
                    retry,
                    #[weak]
                    stack,
                    #[strong]
                    catalog,
                    #[strong]
                    progress,
                    #[strong]
                    rebuild,
                    #[upgrade_or]
                    glib::ControlFlow::Break,
                    move || {
                        if let Ok(result) = rx.try_recv() {
                            refreshing.set(false);
                            match result {
                                Ok(c) => {
                                    if catalog.borrow().as_ref() == Some(&c)
                                        && applied_view_revision.get() == requested_view_revision
                                    {
                                        eprintln!(
                                            "Biblioteca sin cambios: se conserva la interfaz"
                                        );
                                        return glib::ControlFlow::Break;
                                    }
                                    applied_view_revision.set(requested_view_revision);
                                    for item in c.items.iter().chain(&c.resume).chain(&c.next_up) {
                                        progress.borrow_mut().register_existing_item(item);
                                    }
                                    if std::env::var_os("PROJEKTOR_WATCHING_PREVIEW").is_some() {
                                        let movie = c
                                            .items
                                            .iter()
                                            .find(|i| {
                                                i.kind == "Movie" && i.path.contains("12 Monkeys")
                                            })
                                            .unwrap();
                                        let episode = c
                                            .next_up
                                            .iter()
                                            .chain(&c.resume)
                                            .chain(&c.items)
                                            .find(|i| i.kind == "Episode")
                                            .unwrap();
                                        for item in [movie, episode] {
                                            progress.borrow_mut().register_item(item);
                                            let duration =
                                                item.run_time_ticks.unwrap_or(36_000_000_000.0)
                                                    / 10_000_000.0;
                                            progress.borrow_mut().record(&crate::mpv::State {
                                                path: item.local_path().unwrap(),
                                                position: duration * 0.4,
                                                duration,
                                                ..Default::default()
                                            });
                                        }
                                        assert!(
                                            watching_items(&c, &progress.borrow())
                                                .iter()
                                                .any(|i| i.kind == "Episode")
                                        );
                                        eprintln!(
                                            "WATCHING_PREVIEW PASS: película y episodio con progreso local"
                                        );
                                    }
                                    progress.borrow_mut().flush();
                                    state_label.set_text(&crate::i18n::text(&format!(
                                        "BIBLIOTECA LOCAL  ·  {} películas  ·  {} series",
                                        c.items
                                            .iter()
                                            .filter(|i| i.kind == "Movie"
                                                && i.media_category != "MusicVideo")
                                            .count(),
                                        c.items.iter().filter(|i| i.kind == "Series").count()
                                    )));
                                    eprintln!("Biblioteca recibida: {} títulos", c.items.len());
                                    *catalog.borrow_mut() = Some(c);
                                    while let Some(child) = stack.first_child() {
                                        stack.remove(&child);
                                    }
                                    rebuild();
                                }
                                Err(e) => {
                                    state_label.set_text(&crate::i18n::text(&e));
                                    retry.set_visible(true);
                                }
                            }
                            return glib::ControlFlow::Break;
                        }
                        glib::ControlFlow::Continue
                    }
                ),
            );
        }
    ));
    retry.connect_clicked(glib::clone!(
        #[strong]
        refresh,
        move |_| refresh()
    ));
    refresh();
    if std::env::var_os("PROJEKTOR_REFRESH_TEST").is_some() {
        glib::timeout_add_local(
            Duration::from_secs(3),
            glib::clone!(
                #[weak]
                root,
                #[strong]
                refresh,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if root.is_mapped() {
                        refresh();
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    if let Ok(tab) = std::env::var("PROJEKTOR_TAB_PREVIEW")
        && let Some(index) = tabs.iter().position(|name| *name == tab)
    {
        buttons[index].emit_clicked();
        buttons[index].set_active(true);
    }
    if std::env::var_os("PROJEKTOR_NAV_TEST").is_some() {
        glib::timeout_add_local(
            Duration::from_secs(1),
            glib::clone!(
                #[weak]
                nav,
                #[strong]
                catalog,
                #[strong]
                images,
                #[strong]
                play,
                #[weak]
                forward,
                #[strong]
                future,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let Some(item) = catalog
                        .borrow()
                        .as_ref()
                        .and_then(|c| c.items.iter().find(|i| i.kind == "MusicAlbum"))
                        .cloned()
                    else {
                        return glib::ControlFlow::Continue;
                    };
                    detail(&item, &images, &nav, &play);
                    let expected = nav.visible_page().unwrap();
                    glib::timeout_add_local_once(
                        Duration::from_millis(800),
                        glib::clone!(
                            #[weak]
                            nav,
                            #[weak]
                            forward,
                            #[strong]
                            future,
                            move || {
                                assert!(nav.pop());
                                glib::timeout_add_local_once(
                                    Duration::from_millis(800),
                                    glib::clone!(
                                        #[weak]
                                        nav,
                                        #[weak]
                                        forward,
                                        move || {
                                            assert!(!future.borrow().is_empty());
                                            forward.emit_clicked();
                                            assert_eq!(nav.visible_page(), Some(expected));
                                            eprintln!(
                                                "NAV_TEST: volver y avanzar conservan la ficha"
                                            );
                                        }
                                    ),
                                );
                            }
                        ),
                    );
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    if let Ok(name) = std::env::var("PROJEKTOR_DETAIL_PREVIEW") {
        glib::timeout_add_local(
            Duration::from_secs(1),
            glib::clone!(
                #[weak]
                nav,
                #[strong]
                catalog,
                #[strong]
                images,
                #[strong]
                play,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let Some(item) = catalog
                        .borrow()
                        .as_ref()
                        .and_then(|c| c.items.iter().find(|i| i.name == name))
                        .cloned()
                    else {
                        return glib::ControlFlow::Continue;
                    };
                    detail(&item, &images, &nav, &play);
                    if std::env::var_os("PROJEKTOR_SUBTITLES_PREVIEW").is_some() {
                        crate::subtitles::show(&nav, &item, Rc::new(|| {}));
                    }
                    if std::env::var_os("PROJEKTOR_CAST_PREVIEW").is_some() {
                        let mut cast_item = item.clone();
                        if let Ok(path) = std::env::var("PROJEKTOR_CAST_UI_TEST") {
                            cast_item.path = path;
                            cast_item.name = "Projektor · Prueba de controles".into();
                        }
                        crate::cast::show(&nav, &cast_item, play.progress.clone(), Rc::new(|| {}));
                    }
                    if let Some(window) = nav.root().and_downcast::<gtk::Window>() {
                        window.maximize();
                    }
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    if let Ok(text) = std::env::var("PROJEKTOR_SEARCH_PREVIEW") {
        search.set_text(&crate::i18n::text(&text));
    }
    if std::env::var_os("PROJEKTOR_METADATA_UI_TEST").is_some() {
        glib::timeout_add_local(
            Duration::from_secs(1),
            glib::clone!(
                #[weak]
                root,
                #[strong]
                catalog,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let Some(item) = catalog
                        .borrow()
                        .as_ref()
                        .and_then(|c| c.items.iter().find(|i| i.kind == "Movie"))
                        .cloned()
                    else {
                        return glib::ControlFlow::Continue;
                    };
                    crate::metadata::identify(&root, &item, Rc::new(|_| {}));
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    let revision = Rc::new(Cell::new(crate::catalog::revision()));
    glib::timeout_add_local(
        Duration::from_secs(1),
        glib::clone!(
            #[weak]
            root,
            #[strong]
            refresh,
            #[strong]
            revision,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let current = crate::catalog::revision();
                if root.is_mapped() && current != revision.get() {
                    revision.set(current);
                    refresh();
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    if std::env::var_os("PROJEKTOR_LIBRARY_TEST").is_some() {
        let phase = Rc::new(Cell::new(0));
        let playback_wait = Rc::new(Cell::new(0));
        let movie_button = buttons[1].clone();
        glib::timeout_add_local(
            Duration::from_secs(2),
            glib::clone!(
                #[weak]
                root,
                #[strong]
                phase,
                #[strong]
                playback_wait,
                #[strong]
                catalog,
                #[weak]
                nav,
                #[weak]
                stack,
                #[weak]
                search,
                #[strong]
                movie_button,
                #[strong]
                images,
                #[strong]
                play,
                #[strong]
                progress,
                #[weak]
                resume_slot,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let data = catalog.borrow();
                    let Some(c) = data.as_ref() else {
                        eprintln!("LIBRARY_TEST esperando datos");
                        return glib::ControlFlow::Continue;
                    };
                    let item = c
                        .items
                        .iter()
                        .find(|i| i.kind == "Movie" && i.path.contains("12 Monkeys"))
                        .expect("Película de regresión");
                    let n = phase.get();
                    match n {
                        0 => {
                            assert!(c.items.len() > 400);
                            assert_eq!(stack.visible_child_name().as_deref(), Some("tab0"));
                            movie_button.set_active(true);
                        }
                        1 => {
                            assert_eq!(stack.visible_child_name().as_deref(), Some("tab1"));
                            search.set_text(&crate::i18n::text(&item.name));
                        }
                        2 => {
                            assert_eq!(stack.visible_child_name().as_deref(), Some("search"));
                            detail(item, &images, &nav, &play);
                        }
                        3 => {
                            assert_eq!(nav.visible_page().unwrap().title(), item.title());
                            root.root()
                                .and_downcast::<gtk::Window>()
                                .unwrap()
                                .fullscreen();
                            (play.open)(item.clone(), 0.0);
                        }
                        4 => {
                            if playback_wait.get() < 4 {
                                playback_wait.set(playback_wait.get() + 1);
                                return glib::ControlFlow::Continue;
                            }
                            let window = root.root().and_downcast::<gtk::Window>().unwrap();
                            let app = window.application().unwrap();
                            assert_eq!(app.windows().len(), 1);
                            assert!(window.is_fullscreen());
                            app.activate_action("back-to-library", None);
                            nav.pop();
                        }
                        5 => {
                            assert!(root.is_mapped());
                            let watching = watching_items(c, &progress.borrow());
                            let entry = watching
                                .iter()
                                .find(|i| i.id == item.id)
                                .expect("La película recién vista debe aparecer en Seguir viendo");
                            assert!(entry.user_data.playback_position_ticks >= 50_000_000.0);
                            assert!(watching_progress(entry).unwrap().1.starts_with("Faltan"));
                            assert!(resume_slot.first_child().is_some());
                            eprintln!(
                                "WATCHING_RETURN PASS: progreso local y fila actualizados al volver"
                            );
                            assert!(
                                root.root()
                                    .and_downcast::<gtk::Window>()
                                    .unwrap()
                                    .is_fullscreen()
                            );
                            assert_eq!(search.text(), item.name);
                            assert_eq!(stack.visible_child_name().as_deref(), Some("search"));
                            eprintln!(
                                "LIBRARY_TEST PASS: catálogo, películas, búsqueda, ficha, volver con estado preservado"
                            );
                            if let Some(window) = root.root().and_downcast::<gtk::Window>() {
                                window.close();
                            }
                            return glib::ControlFlow::Break;
                        }
                        _ => (),
                    }
                    eprintln!("LIBRARY_TEST paso={n} OK");
                    phase.set(n + 1);
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    if std::env::var_os("PROJEKTOR_CARD_MENU_TEST").is_some() {
        let phase = Rc::new(Cell::new(0_u32));
        glib::timeout_add_local(
            Duration::from_secs(1),
            glib::clone!(
                #[weak]
                root,
                #[weak]
                stack,
                #[weak]
                nav,
                #[weak]
                resume_slot,
                #[strong]
                catalog,
                #[strong]
                play,
                #[strong]
                progress,
                #[strong]
                phase,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let data = catalog.borrow();
                    let Some(c) = data.as_ref() else {
                        return glib::ControlFlow::Continue;
                    };
                    let item = c
                        .items
                        .iter()
                        .find(|i| i.kind == "Movie" && i.local_path().is_some())
                        .unwrap();
                    let path = item.local_path().unwrap();
                    let menu = || {
                        let mut widgets = vec![if phase.get() == 12 {
                            resume_slot.clone().upcast::<gtk::Widget>()
                        } else {
                            stack.clone().upcast::<gtk::Widget>()
                        }];
                        while let Some(widget) = widgets.pop() {
                            if let Some(overlay) = widget.downcast_ref::<gtk::Overlay>()
                                && overlay.child().is_some_and(|w| w.widget_name() == item.id)
                            {
                                let mut child = overlay.first_child();
                                while let Some(w) = child {
                                    child = w.next_sibling();
                                    if let Ok(menu) = w.downcast::<gtk::MenuButton>() {
                                        return menu;
                                    }
                                }
                            }
                            let mut child = widget.first_child();
                            while let Some(w) = child {
                                child = w.next_sibling();
                                widgets.push(w);
                            }
                        }
                        panic!("No se encontró el menú de la carátula");
                    };
                    let click = |label: &str| {
                        let menu = menu();
                        menu.popup();
                        let options = menu.popover().unwrap().child().unwrap();
                        let mut child = options.first_child();
                        while let Some(w) = child {
                            child = w.next_sibling();
                            if let Some(button) = w.downcast_ref::<gtk::Button>()
                                && button.label().as_deref() == Some(label)
                            {
                                button.emit_clicked();
                                return;
                            }
                        }
                        panic!("No se encontró la acción");
                    };
                    let n = phase.get();
                    match n {
                        0 => {
                            if let Some(scroll) =
                                stack.visible_child().and_downcast::<gtk::ScrolledWindow>()
                            {
                                scroll.vadjustment().set_value(680.0);
                            }
                            let menu = menu();
                            menu.popup();
                            let popup = menu.popover().unwrap();
                            glib::timeout_add_local_once(
                                Duration::from_millis(500),
                                glib::clone!(
                                    #[weak]
                                    popup,
                                    #[weak]
                                    root,
                                    move || {
                                        let paintable = gtk::WidgetPaintable::new(Some(&popup));
                                        let snapshot = gtk::Snapshot::new();
                                        paintable.snapshot(
                                            &snapshot,
                                            popup.width() as f64,
                                            popup.height() as f64,
                                        );
                                        if let Some(node) = snapshot.to_node() {
                                            let window =
                                                root.root().and_downcast::<gtk::Window>().unwrap();
                                            window
                                                .renderer()
                                                .unwrap()
                                                .render_texture(&node, None)
                                                .save_to_png(
                                                    std::env::temp_dir()
                                                        .join("projektor-menu-detalle.png"),
                                                )
                                                .unwrap();
                                        }
                                    }
                                ),
                            );
                        }
                        9 => click("Marcar como visto"),
                        10 => {
                            let mut effective = item.clone();
                            progress.borrow().apply_to_item(&mut effective);
                            assert!(effective.user_data.played);
                            assert!(
                                !watching_items(c, &progress.borrow())
                                    .iter()
                                    .any(|i| i.id == item.id)
                            );
                            assert_eq!(nav.visible_page().unwrap().title(), "Projektor");
                            click("Marcar como no visto");
                        }
                        11 => {
                            let mut effective = item.clone();
                            progress.borrow().apply_to_item(&mut effective);
                            assert!(!effective.user_data.played);
                            assert_eq!(effective.user_data.playback_position_ticks, 0.0);
                            progress.borrow_mut().record(&crate::mpv::State {
                                path: path.clone(),
                                duration: 2000.0,
                                position: 600.0,
                                ..Default::default()
                            });
                            progress.borrow_mut().flush();
                            play.refresh_cards();
                            play.changed.activate(None);
                        }
                        12 => click("Quitar de Seguir viendo"),
                        13 => {
                            assert!(
                                !watching_items(c, &progress.borrow())
                                    .iter()
                                    .any(|i| i.id == item.id)
                            );
                            let persisted = Progress::load();
                            assert!(persisted.hidden(item));
                            assert_eq!(persisted.resume_at(&path, 0.0), Some(600.0));
                            eprintln!(
                                "CARD_MENU_TEST PASS: visto, no visto, ocultar conservando posición, persistencia y menú sin abrir ficha"
                            );
                            root.root().and_downcast::<gtk::Window>().unwrap().close();
                            return glib::ControlFlow::Break;
                        }
                        _ => (),
                    }
                    phase.set(n + 1);
                    glib::ControlFlow::Continue
                }
            ),
        );
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn featured_uses_available_movies_and_falls_back_without_art() {
        let movie = Item {
            id: "one".into(),
            kind: "Movie".into(),
            path: "/tmp/a.mp4".into(),
            ..Default::default()
        };
        let unavailable = Item {
            id: "two".into(),
            unavailable: true,
            ..movie.clone()
        };
        let series = Item {
            id: "three".into(),
            kind: "Series".into(),
            ..movie.clone()
        };
        assert_eq!(
            featured_candidates(&[movie.clone(), unavailable, series], 1, "Movie"),
            vec![movie.clone()]
        );
        let art = Item {
            id: "art".into(),
            local_backdrop: "/tmp/art.jpg".into(),
            ..movie.clone()
        };
        assert_eq!(
            featured_candidates(&[movie, art.clone()], 2, "Movie"),
            vec![art]
        );
    }

    #[test]
    fn featured_sections_keep_series_and_sagas_separate() {
        let series = Item {
            id: "series".into(),
            kind: "Series".into(),
            ..Default::default()
        };
        let saga = Item {
            id: "saga".into(),
            kind: "BoxSet".into(),
            ..Default::default()
        };
        let music = Item {
            id: "music".into(),
            media_category: "MusicVideo".into(),
            ..saga.clone()
        };
        let items = vec![series.clone(), saga.clone(), music];
        assert_eq!(featured_candidates(&items, 1, "Series"), vec![series]);
        assert_eq!(featured_candidates(&items, 1, "BoxSet"), vec![saga]);
        assert!(featured_candidates(&items, 1, "Movie").is_empty());
    }

    #[test]
    fn newest_movies_use_added_date_not_name_or_release_year() {
        let old = Item {
            name: "007".into(),
            kind: "Movie".into(),
            added_at: 100.0,
            production_year: Some(2026),
            ..Default::default()
        };
        let new = Item {
            name: "Z".into(),
            kind: "Movie".into(),
            added_at: 300.0,
            production_year: Some(1980),
            ..Default::default()
        };
        let series = Item {
            kind: "Series".into(),
            added_at: 400.0,
            ..Default::default()
        };
        let music = Item {
            kind: "Movie".into(),
            media_category: "MusicVideo".into(),
            added_at: 500.0,
            ..Default::default()
        };
        let episode = Item {
            kind: "Episode".into(),
            added_at: 600.0,
            ..Default::default()
        };
        let items = latest_movies(&[old, new, series, music, episode]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Z");
    }

    #[test]
    fn genre_results_only_include_movies_and_merge_aliases() {
        let movie = Item {
            name: "Z".into(),
            kind: "Movie".into(),
            genres: vec!["Comedy".into()],
            ..Default::default()
        };
        let mut series = movie.clone();
        series.kind = "Series".into();
        let mut music = movie.clone();
        music.media_category = "MusicVideo".into();
        let mut other = movie.clone();
        other.genres = vec!["Drama".into()];
        let mut first = movie.clone();
        first.name = "A".into();
        first.genres = vec!["Humor".into()];
        let result = movies_in_genre(vec![movie, series, music, other, first], "Comedia y humor");
        assert_eq!(
            result.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            vec!["A", "Z"]
        );
    }

    #[test]
    fn genres_merge_aliases_without_duplicate_membership() {
        let item = Item {
            genres: vec![
                "Comedia".into(),
                "Comedy".into(),
                "Action Comedy".into(),
                "Drama".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            genre_names(&item),
            vec!["Comedia y humor", "Acción", "Drama"]
        );
        assert!(genre_names(&Item::default()).is_empty());
    }

    #[test]
    fn translated_title_keeps_original_and_local_searchable() {
        let item = Item {
            name: "Back to the Future".into(),
            localized_title: "Regreso al futuro".into(),
            english_title: "Back to the Future".into(),
            original_title: "Back to the Future".into(),
            local_title: "Volver al futuro".into(),
            ..Default::default()
        };
        for query in ["regreso", "BACK TO THE FUTURE", " volver "] {
            assert!(item.matches_search(query));
        }
        assert!(!item.matches_search("Star Wars"));
        let existing = Item {
            original_title: String::new(),
            local_title: "Back to the Future".into(),
            ..item
        };
        assert!(existing.matches_search("back"));
    }

    #[test]
    fn resume_merges_local_movies_and_episodes_without_duplicates() {
        let movie = Item {
            id: "movie".into(),
            name: "Película".into(),
            kind: "Movie".into(),
            path: "/mnt/toshiba/movie.mkv".into(),
            run_time_ticks: Some(72_000_000_000.0),
            user_data: UserData {
                playback_position_ticks: 60_000_000.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let episode = Item {
            id: "episode".into(),
            name: "Capítulo".into(),
            kind: "Episode".into(),
            series_name: "Serie".into(),
            path: "/mnt/toshiba/episode.mkv".into(),
            ..Default::default()
        };
        let catalog = Catalog {
            items: vec![movie.clone()],
            resume: vec![movie.clone()],
            ..Default::default()
        };
        let mut progress = Progress::default();
        progress.register_item(&episode);
        let mut state = crate::mpv::State {
            path: movie.local_path().unwrap(),
            position: 3600.0,
            duration: 7200.0,
            ..Default::default()
        };
        progress.record(&state);
        progress.record(&crate::mpv::State {
            path: episode.local_path().unwrap(),
            position: 600.0,
            duration: 1800.0,
            ..Default::default()
        });
        let items = watching_items(&catalog, &progress);
        assert_eq!(items.len(), 2);
        let card = items.iter().find(|i| i.id == "movie").unwrap();
        assert_eq!(
            watching_progress(card).unwrap(),
            (0.5, "Faltan 1 h 00 min".into())
        );
        assert!(
            items
                .iter()
                .any(|i| i.kind == "Episode" && watching_progress(i).unwrap().1 == "Faltan 20 min")
        );
        state.eof = true;
        progress.record(&state);
        assert_eq!(watching_items(&catalog, &progress).len(), 1);
        state.eof = false;
        state.position = 1.0;
        progress.record(&state);
        assert_eq!(watching_items(&catalog, &progress).len(), 1);
    }
    #[test]
    fn card_actions_change_state_without_deleting_progress_or_remote_fallback() {
        let item = Item {
            id: "one".into(),
            kind: "Episode".into(),
            path: "/mnt/toshiba/episode.mkv".into(),
            run_time_ticks: Some(20_000_000_000.0),
            user_data: UserData {
                playback_position_ticks: 6_000_000_000.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let c = Catalog {
            resume: vec![item.clone()],
            ..Default::default()
        };
        let mut p = Progress::default();
        p.edit(&item, LibraryAction::Hide).unwrap();
        assert!(watching_items(&c, &p).is_empty());
        assert_eq!(p.resume_at(&item.local_path().unwrap(), 0.0), Some(600.0));
        p.begin(&item.local_path().unwrap(), 600.0);
        assert_eq!(watching_items(&c, &p).len(), 1);
        p.edit(&item, LibraryAction::Watched).unwrap();
        assert!(watching_items(&c, &p).is_empty());
        let mut shown = item.clone();
        p.apply_to_item(&mut shown);
        assert!(shown.user_data.played);
        p.edit(&item, LibraryAction::Unwatched).unwrap();
        p.apply_to_item(&mut shown);
        assert!(!shown.user_data.played);
        assert_eq!(p.resume_at(&item.local_path().unwrap(), 600.0), None);
        assert!(watching_items(&c, &p).is_empty());
    }
    #[test]
    fn maps_only_known_mounts() {
        let i = Item {
            path: "/mnt/toshiba2/videos2/Peliculas2/A.mkv".into(),
            ..Default::default()
        };
        assert_eq!(
            i.local_path().unwrap(),
            "/media/Nas2/videos2/Peliculas2/A.mkv"
        );
        assert_eq!(
            Item {
                path: "/tmp/projektor-test/file.mkv".into(),
                ..Default::default()
            }
            .local_path()
            .as_deref(),
            Some("/tmp/projektor-test/file.mkv")
        );
        assert!(
            Item {
                path: "https://example.com/video".into(),
                ..Default::default()
            }
            .local_path()
            .is_none()
        );
    }
}

// Prepara el mismo formato de caché que usa la biblioteca, sin abrir ventanas ni el motor.
pub fn prepare_thumbnails(manifest: &str) -> Result<(), String> {
    let paths: Vec<PathBuf> =
        serde_json::from_slice(&std::fs::read(manifest).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let total = paths.len();
    let jobs = Arc::new(Mutex::new(paths.into_iter()));
    let (send, receive) = mpsc::channel();
    for _ in 0..4 {
        let jobs = jobs.clone();
        let send = send.clone();
        thread::spawn(move || {
            loop {
                let Some(path) = jobs.lock().unwrap().next() else {
                    break;
                };
                let ready = load_artwork(&path, 360, 540, true).is_some();
                if send.send((path, ready)).is_err() {
                    break;
                }
            }
        });
    }
    drop(send);
    let mut failed = Vec::new();
    let mut completed = 0;
    for (path, ready) in receive {
        completed += 1;
        if !ready {
            failed.push(path);
        }
        if completed % 100 == 0 || completed == total {
            eprintln!("Miniaturas: {completed}/{total}; errores: {}", failed.len());
        }
    }
    println!(
        "{}",
        serde_json::json!({"total": total, "prepared": completed - failed.len(), "failed": failed})
    );
    if completed != total {
        return Err("Preparación incompleta".into());
    }
    Ok(())
}
