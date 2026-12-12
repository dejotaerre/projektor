use crate::{library::Item, mpv};
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Position {
    #[serde(default)]
    favorite: bool,
    seconds: f64,
    duration: f64,
    finished: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    updated: u64,
    #[serde(default)]
    item: Option<Item>,
}
#[derive(Clone, Copy)]
pub enum LibraryAction {
    Watched,
    Unwatched,
    Hide,
    ToggleFavorite,
}
#[derive(Default)]
pub struct Progress {
    positions: HashMap<String, Position>,
    path: Option<PathBuf>,
    dirty: bool,
    known_items: HashMap<String, Item>,
}
impl Progress {
    pub fn load() -> Self {
        if std::env::var_os("PROJEKTOR_SELF_TEST").is_some()
            && std::env::var_os("PROJEKTOR_PROGRESS_TEST").is_none()
        {
            return Self::default();
        }
        let path = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| glib::home_dir().join(".local/state"))
            .join("projektor/progress.json");
        let positions: HashMap<String, Position> = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let known_items = positions
            .iter()
            .filter_map(|(path, p)| p.item.clone().map(|i| (path.clone(), i)))
            .collect();
        let mut result = Self {
            known_items,
            positions,
            path: Some(path),
            dirty: false,
        };
        result.import_cast();
        result
    }
    pub fn import_cast(&mut self) {
        let Some(path) = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.join("cast-progress.json"))
        else {
            return;
        };
        let values: HashMap<String, Position> = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for (path, mut value) in values {
            if self
                .positions
                .get(&path)
                .is_none_or(|old| value.updated > old.updated)
            {
                value.favorite = self.positions.get(&path).is_some_and(|p| p.favorite);
                if let Some(item) = &value.item {
                    self.known_items.insert(path.clone(), item.clone());
                }
                self.positions.insert(path, value);
                self.dirty = true;
            }
        }
    }
    pub fn record(&mut self, state: &mpv::State) {
        if state.path.is_empty()
            || state.idle
            || state.duration <= 0.0
            || !state.duration.is_finite()
            || !state.position.is_finite()
            || !state.error.is_empty()
        {
            return;
        }
        let seconds = state.position.clamp(0.0, state.duration);
        let position = Position {
            favorite: self.positions.get(&state.path).is_some_and(|p| p.favorite),
            seconds,
            duration: state.duration,
            finished: state.eof || seconds >= state.duration - 2.0,
            hidden: false,
            updated: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            item: self.known_items.get(&state.path).cloned(),
        };
        if self.positions.get(&state.path).is_some_and(|p| {
            p.seconds == position.seconds
                && p.duration == position.duration
                && p.finished == position.finished
                && p.item == position.item
                && p.hidden == position.hidden
        }) {
            return;
        }
        self.positions.insert(state.path.clone(), position);
        self.dirty = true;
    }
    pub fn register_existing_item(&mut self, item: &Item) {
        if item
            .local_path()
            .is_some_and(|path| self.positions.contains_key(&path))
        {
            self.register_item(item);
        }
    }
    pub fn register_item(&mut self, item: &Item) {
        if let Some(path) = item.local_path() {
            self.known_items.insert(path.clone(), item.clone());
            if let Some(position) = self.positions.get_mut(&path)
                && position.item.as_ref() != Some(item)
            {
                position.item = Some(item.clone());
                self.dirty = true;
            }
        }
    }
    pub fn item_for_path(&self, path: &str) -> Option<&Item> {
        self.known_items.get(path)
    }
    pub fn remembered_items(&self) -> Vec<Item> {
        self.known_items.values().cloned().collect()
    }
    pub fn apply_to_item(&self, item: &mut Item) {
        if let Some(path) = item.local_path()
            && let Some(p) = self.positions.get(&path)
        {
            item.user_data.playback_position_ticks = p.seconds * 10_000_000.0;
            item.run_time_ticks = Some(p.duration * 10_000_000.0);
            item.user_data.played = p.finished;
            item.user_data.played_percentage = if p.duration > 0.0 {
                100.0 * p.seconds / p.duration
            } else {
                0.0
            };
        }
    }
    pub fn last_played(&self, item: &Item) -> u64 {
        item.local_path()
            .and_then(|path| self.positions.get(&path))
            .map_or(0, |p| p.updated)
    }
    pub fn begin(&mut self, path: &str, start: f64) {
        if let Some(position) = self.positions.get_mut(path) {
            position.seconds = start;
            position.finished = false;
            position.hidden = false;
            self.dirty = true;
            self.flush();
        }
    }
    pub fn resume_at(&self, path: &str, remote: f64) -> Option<f64> {
        if let Some(position) = self.positions.get(path) {
            if position.finished
                || !position.seconds.is_finite()
                || !position.duration.is_finite()
                || position.seconds < 5.0
                || position.seconds >= position.duration - 2.0
            {
                return None;
            }
            Some(position.seconds)
        } else if remote.is_finite() && remote >= 5.0 {
            Some(remote)
        } else {
            None
        }
    }
    pub fn hidden(&self, item: &Item) -> bool {
        item.local_path()
            .and_then(|path| self.positions.get(&path))
            .is_some_and(|p| p.hidden)
    }
    pub fn favorite(&self, item: &Item) -> bool {
        item.local_path()
            .and_then(|p| self.positions.get(&p))
            .is_some_and(|p| p.favorite)
    }
    pub fn edit(&mut self, item: &Item, action: LibraryAction) -> Result<(), String> {
        let path = item
            .local_path()
            .ok_or("Ubicación del título no disponible")?;
        let previous = self.positions.get(&path).cloned();
        let was_dirty = self.dirty;
        let duration = (item.run_time_ticks.unwrap_or(0.0) / 10_000_000.0).max(0.0);
        let mut position = previous.clone().unwrap_or(Position {
            favorite: false,
            seconds: item.user_data.playback_position_ticks / 10_000_000.0,
            duration,
            finished: item.user_data.played,
            hidden: false,
            updated: 0,
            item: Some(item.clone()),
        });
        match action {
            LibraryAction::Watched => {
                position.finished = true;
                position.seconds = position.duration;
                position.hidden = false;
            }
            LibraryAction::Unwatched => {
                position.finished = false;
                position.seconds = 0.0;
                position.hidden = false;
            }
            LibraryAction::Hide => position.hidden = true,
            LibraryAction::ToggleFavorite => position.favorite = !position.favorite,
        }
        position.item = Some(item.clone());
        self.positions.insert(path.clone(), position);
        self.dirty = true;
        if let Err(error) = self.save() {
            if let Some(previous) = previous {
                self.positions.insert(path, previous);
            } else {
                self.positions.remove(&path);
            }
            self.dirty = was_dirty;
            return Err(error);
        }
        self.known_items.insert(path, item.clone());
        Ok(())
    }
    fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(
            &temp,
            serde_json::to_vec_pretty(&self.positions).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        std::fs::rename(temp, path).map_err(|e| e.to_string())?;
        self.dirty = false;
        Ok(())
    }
    pub fn flush(&mut self) {
        self.import_cast();
        if let Err(e) = self.save() {
            eprintln!("No se pudo guardar el progreso: {e}");
        }
    }
    pub fn checkpoint(&mut self, state: &mpv::State) {
        self.record(state);
        self.flush();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn episode_metadata_is_saved_with_position() {
        let mut p = Progress::default();
        let item = Item {
            id: "episode".into(),
            kind: "Episode".into(),
            name: "Capítulo".into(),
            path: "/mnt/toshiba/episode.mkv".into(),
            ..Default::default()
        };
        p.register_item(&item);
        p.record(&mpv::State {
            path: item.local_path().unwrap(),
            position: 600.0,
            duration: 1800.0,
            ..Default::default()
        });
        let persisted: HashMap<String, Position> =
            serde_json::from_slice(&serde_json::to_vec(&p.positions).unwrap()).unwrap();
        assert_eq!(
            persisted["/media/Nas/episode.mkv"]
                .item
                .as_ref()
                .unwrap()
                .id,
            "episode"
        );
        assert!(persisted["/media/Nas/episode.mkv"].updated > 0);
    }
    #[test]
    fn local_progress_wins_and_completed_does_not_resume_remote() {
        let mut p = Progress::default();
        let mut s = mpv::State {
            path: "one".into(),
            duration: 100.0,
            position: 40.0,
            ..Default::default()
        };
        p.record(&s);
        assert_eq!(p.resume_at("one", 80.0), Some(40.0));
        assert_eq!(p.resume_at("two", 30.0), Some(30.0));
        s.eof = true;
        p.record(&s);
        assert_eq!(p.resume_at("one", 80.0), None);
        s.eof = false;
        s.position = 1.0;
        p.record(&s);
        assert_eq!(p.resume_at("one", 80.0), None);
        s.path.clear();
        s.position = 60.0;
        p.record(&s);
        assert_eq!(p.resume_at("one", 80.0), None);
    }
}

#[cfg(test)]
mod favorite_tests {
    use super::*;
    #[test]
    fn favorite_survives_playback_and_does_not_change_position() {
        let item = Item {
            path: "/tmp/movie.mkv".into(),
            kind: "Movie".into(),
            ..Default::default()
        };
        let mut progress = Progress::default();
        let mut state = mpv::State {
            path: item.path.clone(),
            position: 40.0,
            duration: 200.0,
            ..Default::default()
        };
        progress.record(&state);
        progress.edit(&item, LibraryAction::ToggleFavorite).unwrap();
        assert!(progress.favorite(&item));
        assert_eq!(progress.positions[&item.path].seconds, 40.0);
        state.position = 50.0;
        progress.record(&state);
        assert!(progress.favorite(&item));
        let serialized = serde_json::to_string(&progress.positions).unwrap();
        let restored: HashMap<String, Position> = serde_json::from_str(&serialized).unwrap();
        assert!(restored[&item.path].favorite);
    }
}

#[cfg(test)]
mod cast_import_tests {
    use super::*;
    #[test]
    fn cast_updates_preserve_favorites_and_newer_manual_choices() {
        let directory =
            std::env::temp_dir().join(format!("projektor-progress-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let old = Position {
            favorite: true,
            seconds: 10.0,
            duration: 120.0,
            finished: false,
            hidden: false,
            updated: 10,
            item: None,
        };
        let mut progress = Progress {
            path: Some(directory.join("progress.json")),
            positions: HashMap::from([("movie".into(), old.clone())]),
            ..Default::default()
        };
        let incoming = Position {
            favorite: false,
            seconds: 40.0,
            updated: 20,
            ..old.clone()
        };
        std::fs::write(
            directory.join("cast-progress.json"),
            serde_json::to_vec(&HashMap::from([("movie", incoming)])).unwrap(),
        )
        .unwrap();
        progress.import_cast();
        assert_eq!(progress.positions["movie"].seconds, 40.0);
        assert!(progress.positions["movie"].favorite);
        progress.positions.get_mut("movie").unwrap().updated = 30;
        progress.positions.get_mut("movie").unwrap().hidden = true;
        progress.import_cast();
        assert!(progress.positions["movie"].hidden);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
