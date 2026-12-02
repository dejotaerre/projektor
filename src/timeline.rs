use crate::image_decode::jpeg;
use crate::mpv::Player;
use gtk::{gdk, glib, prelude::*};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Job {
    generation: u64,
    path: String,
    duration: u64,
}
#[derive(Deserialize)]
struct Index {
    path: String,
    width: i32,
    height: i32,
    columns: i32,
    rows: i32,
    count: u64,
    interval: u64,
}
struct Pixels {
    bytes: glib::Bytes,
    width: i32,
    height: i32,
    stride: usize,
    alpha: bool,
}
impl Pixels {
    fn from_image(image: &gtk::gdk_pixbuf::Pixbuf) -> Option<Self> {
        let image = image.scale_simple(
            240,
            (240 * image.height() / image.width()).max(1),
            gtk::gdk_pixbuf::InterpType::Bilinear,
        )?;
        Some(Self {
            bytes: image.read_pixel_bytes(),
            width: image.width(),
            height: image.height(),
            stride: image.rowstride() as usize,
            alpha: image.has_alpha(),
        })
    }
    fn texture(self) -> gdk::Texture {
        gdk::MemoryTexture::new(
            self.width,
            self.height,
            if self.alpha {
                gdk::MemoryFormat::R8g8b8a8
            } else {
                gdk::MemoryFormat::R8g8b8
            },
            &self.bytes,
            self.stride,
        )
        .upcast()
    }
}
fn jpeg_file(path: &Path) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    jpeg(&std::fs::read(path).ok()?)
}
fn cache_dir(path: &str) -> PathBuf {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    if let Ok(meta) = std::fs::metadata(path) {
        meta.len().hash(&mut hash);
        meta.modified().ok().hash(&mut hash);
    }
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".cache"))
        .join("projektor/trickplay-v1")
        .join(format!("{:016x}", hash.finish()))
}
fn index(path: &str) -> Option<Index> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| glib::home_dir().join(".local/share"));
    let entries: Vec<Index> =
        serde_json::from_slice(&std::fs::read(data.join("projektor/trickplay-index.json")).ok()?)
            .ok()?;
    entries
        .into_iter()
        .filter(|i| {
            i.path == path
                && i.width > 0
                && i.height > 0
                && i.columns > 0
                && i.rows > 0
                && i.count > 0
                && i.count <= 2000
                && i.interval >= 1000
        })
        .min_by_key(|i| (i.width - 320).abs())
}
fn tile_position(index: u64, columns: i32, rows: i32) -> (u64, i32, i32) {
    let per_tile = columns as u64 * rows as u64;
    (
        index / per_tile,
        (index % per_tile % columns as u64) as i32,
        (index % per_tile / columns as u64) as i32,
    )
}
fn load_tiles(
    job: &Job,
    epoch: &AtomicU64,
    hover: &AtomicU64,
    done: &mpsc::Sender<(u64, u64, Pixels)>,
) -> bool {
    let Some(info) = index(&job.path) else {
        return false;
    };
    if std::env::var_os("PROJEKTOR_TRICKPLAY_TRACE").is_some() {
        eprintln!("TRICKPLAY_INDEX count={}", info.count);
    }
    let folder = Path::new(&job.path)
        .with_extension("trickplay")
        .join(format!("{} - {}x{}", info.width, info.columns, info.rows));
    let started = Instant::now();
    let cached = cache_dir(&job.path).join("mosaics");
    let _ = std::fs::create_dir_all(&cached);
    let mut tile = None;
    let mut last = u64::MAX;
    let per_sheet = info.columns as u64 * info.rows as u64;
    let mut remaining: std::collections::BTreeSet<u64> =
        (0..info.count.div_ceil(per_sheet)).collect();
    while !remaining.is_empty() {
        let preferred = hover.load(Ordering::Relaxed) * 1000 / info.interval / per_sheet;
        let sheet = if remaining.contains(&preferred) {
            preferred
        } else {
            *remaining.first().unwrap()
        };
        remaining.remove(&sheet);
        for n in sheet * per_sheet..((sheet + 1) * per_sheet).min(info.count) {
            if epoch.load(Ordering::Relaxed) != job.generation {
                return true;
            }
            let (sheet, x, y) = tile_position(n, info.columns, info.rows);
            if sheet != last {
                let local = cached.join(format!("{sheet}.jpg"));
                tile = jpeg_file(&local);
                if tile.is_none()
                    && let Ok(bytes) = std::fs::read(folder.join(format!("{sheet}.jpg")))
                {
                    tile = jpeg(&bytes);
                    if tile.is_some() {
                        let temp = local.with_extension(format!("{}.tmp", std::process::id()));
                        if std::fs::write(&temp, bytes).is_ok() {
                            let _ = std::fs::rename(&temp, &local);
                        }
                        let _ = std::fs::remove_file(temp);
                    }
                }
                last = sheet;
                if std::env::var_os("PROJEKTOR_TRICKPLAY_TRACE").is_some() {
                    eprintln!(
                        "TRICKPLAY_SHEET {} loaded={} elapsed={:.3}",
                        sheet,
                        tile.is_some(),
                        started.elapsed().as_secs_f64()
                    );
                }
            }
            let Some(ref image) = tile else { return false };
            if (x + 1) * info.width > image.width() || (y + 1) * info.height > image.height() {
                return false;
            }
            let crop =
                image.new_subpixbuf(x * info.width, y * info.height, info.width, info.height);
            if let Some(pixels) = Pixels::from_image(&crop)
                && done
                    .send((job.generation, n * info.interval / 1000, pixels))
                    .is_err()
            {
                return true;
            }
        }
    }
    if std::env::var_os("PROJEKTOR_TRICKPLAY_TRACE").is_some() {
        eprintln!(
            "TRICKPLAY_READY frames={} interval={}ms elapsed={:.3}s",
            info.count,
            info.interval,
            started.elapsed().as_secs_f64()
        );
    }
    true
}
fn frame(path: &str, second: u64) -> Option<Vec<u8>> {
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-ss",
            &second.to_string(),
            "-threads",
            "1",
            "-i",
            path,
            "-frames:v",
            "1",
            "-vf",
            "scale=320:180:force_original_aspect_ratio=decrease",
            "-an",
            "-sn",
            "-threads",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "mjpeg",
            "-q:v",
            "5",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let output = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        output.take(2_000_000).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    });
    let started = Instant::now();
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if started.elapsed() < Duration::from_secs(6) => {
                std::thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let bytes = reader.join().ok().flatten()?;
    (success && !bytes.is_empty()).then_some(bytes)
}

fn prepare(
    job: &Job,
    epoch: &AtomicU64,
    hover: &AtomicU64,
    done: &mpsc::Sender<(u64, u64, Pixels)>,
) {
    if std::env::var_os("PROJEKTOR_TRICKPLAY_TRACE").is_some() {
        eprintln!(
            "TRICKPLAY_JOB generation={} current={}",
            job.generation,
            epoch.load(Ordering::Relaxed)
        );
    }
    if load_tiles(job, epoch, hover, done) {
        return;
    }
    let folder = cache_dir(&job.path);
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let step = 10.max(job.duration.div_ceil(1000));
    let count = job.duration.div_ceil(step).max(1);
    let mut ready = std::collections::HashSet::new();
    // Recupera primero las miniaturas persistidas, sin volver a decodificar el video.
    for n in 0..count {
        if epoch.load(Ordering::Relaxed) != job.generation {
            return;
        }
        let second = n * step;
        if let Some(image) = jpeg_file(&folder.join(format!("{second}.jpg")))
            && let Some(pixels) = Pixels::from_image(&image)
        {
            ready.insert(n);
            if done.send((job.generation, second, pixels)).is_err() {
                return;
            }
        }
    }
    while ready.len() < (count as usize) && epoch.load(Ordering::Relaxed) == job.generation {
        let preferred = (hover.load(Ordering::Relaxed) / step).min(count - 1);
        let n = if ready.contains(&preferred) {
            (0..count).find(|n| !ready.contains(n)).unwrap()
        } else {
            preferred
        };
        let second = n * step;
        ready.insert(n);
        let Some(bytes) = frame(&job.path, second) else {
            continue;
        };
        if epoch.load(Ordering::Relaxed) != job.generation {
            return;
        }
        if let Some(image) = jpeg(&bytes)
            && let Some(pixels) = Pixels::from_image(&image)
        {
            // Publica solo archivos completos; una interrupción no deja JPEG parciales.
            let temp = folder.join(format!("{second}.{}.tmp", std::process::id()));
            if std::fs::write(&temp, &bytes).is_ok() {
                let _ = std::fs::rename(&temp, folder.join(format!("{second}.jpg")));
            }
            let _ = std::fs::remove_file(temp);
            if done.send((job.generation, second, pixels)).is_err() {
                return;
            }
        }
    }
}

pub fn install(seek: &gtk::Scale, overlay: &gtk::Overlay, player: &Rc<Player>) {
    // Una capa sin superficie emergente evita robar el puntero a la barra de tiempo.
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 6);
    preview.add_css_class("timeline-preview");
    preview.set_can_focus(false);
    preview.set_can_target(false);
    preview.set_halign(gtk::Align::Start);
    preview.set_valign(gtk::Align::End);
    preview.set_visible(false);
    let picture = gtk::Picture::new();
    picture.set_size_request(320, 180);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_visible(false);
    let time = gtk::Label::new(None);
    time.add_css_class("heading");
    preview.append(&picture);
    preview.append(&time);
    overlay.add_overlay(&preview);
    let textures = Rc::new(RefCell::new(BTreeMap::<u64, gdk::Texture>::new()));
    let active = Rc::new(RefCell::new(None::<u64>));
    let epoch = Arc::new(AtomicU64::new(0));
    let hover = Arc::new(AtomicU64::new(0));
    let (tx, rx) = mpsc::channel::<Job>();
    let (done, results) = mpsc::channel();
    let worker_epoch = epoch.clone();
    let worker_hover = hover.clone();
    std::thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            for newer in rx.try_iter() {
                job = newer;
            }
            prepare(&job, &worker_epoch, &worker_hover, &done);
        }
    });
    let show: Rc<dyn Fn(u64)> = Rc::new(glib::clone!(
        #[weak]
        picture,
        #[weak]
        time,
        #[strong]
        textures,
        move |second| {
            if let Some((at, image)) = textures
                .borrow()
                .range(second.saturating_sub(10)..=second)
                .next_back()
            {
                time.set_text(&crate::clock(*at as f64));
                picture.set_paintable(Some(image));
                picture.set_visible(true);
            } else if !picture.is_visible() {
                time.set_text(&crate::clock(second as f64));
            }
        }
    ));
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    motion.connect_motion(glib::clone!(
        #[weak]
        overlay,
        #[weak]
        seek,
        #[weak]
        preview,
        #[strong]
        player,
        #[strong]
        active,
        #[strong]
        hover,
        #[strong]
        show,
        move |_, x, y| {
            let Some(bounds) = seek.compute_bounds(&overlay).filter(|_| seek.is_mapped()) else {
                preview.set_visible(false);
                active.borrow_mut().take();
                return;
            };
            let near = x >= f64::from(bounds.x())
                && x <= f64::from(bounds.x() + bounds.width())
                && y >= f64::from(bounds.y()) - 8.0
                && y <= f64::from(bounds.y() + bounds.height()) + 4.0;
            if !near {
                preview.set_visible(false);
                active.borrow_mut().take();
                return;
            }
            let local_x = x - f64::from(bounds.x());
            let state = player.state();
            if state.duration <= 0.0 || state.path.is_empty() || state.idle {
                return;
            }
            let rect = seek.range_rect();
            let fraction =
                ((local_x - rect.x() as f64) / rect.width().max(1) as f64).clamp(0.0, 1.0);
            let second = (fraction * state.duration).min((state.duration - 0.1).max(0.0)) as u64;
            hover.store(second, Ordering::Relaxed);
            *active.borrow_mut() = Some(second);
            show(second);
            let width = preview.width().max(336);
            preview.set_margin_start(
                (x as i32 - width / 2).clamp(0, (overlay.width() - width).max(0)),
            );
            preview.set_margin_bottom((overlay.height() - bounds.y() as i32 + 12).max(0));
            preview.set_visible(true);
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        preview,
        #[strong]
        active,
        move |_| {
            preview.set_visible(false);
            active.borrow_mut().take();
        }
    ));
    overlay.add_controller(motion);
    seek.connect_unrealize(glib::clone!(
        #[weak]
        preview,
        move |_| preview.set_visible(false)
    ));
    seek.connect_destroy(glib::clone!(
        #[weak]
        preview,
        #[strong]
        epoch,
        move |_| {
            epoch.fetch_add(1, Ordering::Relaxed);
            preview.set_visible(false);
        }
    ));
    let mut current = String::new();
    glib::timeout_add_local(
        Duration::from_millis(16),
        glib::clone!(
            #[weak]
            seek,
            #[weak]
            preview,
            #[weak]
            picture,
            #[strong]
            player,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move || {
                let state = player.state();
                if !current.is_empty() && (state.idle || state.path.is_empty()) {
                    epoch.fetch_add(1, Ordering::Relaxed);
                    current.clear();
                    textures.borrow_mut().clear();
                    picture.set_paintable(None::<&gdk::Texture>);
                    picture.set_visible(false);
                    preview.set_visible(false);
                    active.borrow_mut().take();
                }
                if current != state.path && state.loaded && !state.idle && state.duration > 0.0 {
                    current = state.path.clone();
                    let generation = epoch.fetch_add(1, Ordering::Relaxed) + 1;
                    textures.borrow_mut().clear();
                    picture.set_paintable(None::<&gdk::Texture>);
                    picture.set_visible(false);
                    active.borrow_mut().take();
                    preview.set_visible(false);
                    hover.store(state.position as u64, Ordering::Relaxed);
                    let _ = tx.send(Job {
                        generation,
                        path: current.clone(),
                        duration: state.duration.ceil() as u64,
                    });
                }
                if !seek.is_mapped() {
                    preview.set_visible(false);
                    active.borrow_mut().take();
                }
                let mut changed = false;
                for _ in 0..24 {
                    let Ok((generation, second, pixels)) = results.try_recv() else {
                        break;
                    };
                    if generation == epoch.load(Ordering::Relaxed) {
                        textures.borrow_mut().insert(second, pixels.texture());
                        changed = true;
                    }
                }
                if changed && let Some(second) = *active.borrow() {
                    show(second);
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
    fn mosaics_use_row_major_order_and_cross_sheet_boundaries() {
        assert_eq!(tile_position(0, 10, 10), (0, 0, 0));
        assert_eq!(tile_position(77, 10, 10), (0, 7, 7));
        assert_eq!(tile_position(99, 10, 10), (0, 9, 9));
        assert_eq!(tile_position(100, 10, 10), (1, 0, 0));
        assert_eq!(tile_position(103, 4, 3), (8, 3, 1));
    }
}
