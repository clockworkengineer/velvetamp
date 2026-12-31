use std::fs;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{CoreError, CoreResult};
use crate::track::is_supported_audio_path;

/// Generic persistence abstraction for loading and saving domain aggregates (DIP).
pub trait Repository<T>: Send {
    fn load(&self) -> CoreResult<T>;
    fn save(&self, value: &T) -> CoreResult<()>;
}

/// Concrete atomic JSON file repository.
pub struct JsonFileRepository<T> {
    path: PathBuf,
    label: &'static str,
    _marker: PhantomData<fn() -> T>,
}

impl<T> JsonFileRepository<T> {
    pub fn new(path: PathBuf, label: &'static str) -> Self {
        Self {
            path,
            label,
            _marker: PhantomData,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl<T: Serialize + DeserializeOwned + Send> Repository<T> for JsonFileRepository<T> {
    fn load(&self) -> CoreResult<T> {
        load_json(&self.path, self.label)
    }

    fn save(&self, value: &T) -> CoreResult<()> {
        save_json_atomic(&self.path, value, self.label)
    }
}

/// Returns the default OS-appropriate path under the VelvetAmp config directory.
pub fn config_file_path(file_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

    base.map(|dir| dir.join("VelvetAmp").join(file_name))
}

/// Reads and deserializes a JSON file from disk.
pub fn load_json<T: DeserializeOwned>(path: &Path, label: &str) -> CoreResult<T> {
    let data = fs::read_to_string(path)?;
    serde_json::from_str(&data)
        .map_err(|e| CoreError::Serialization(format!("failed to parse {label}: {e}")))
}

/// Serializes `value` as compact JSON and writes atomically via a temporary file + rename.
pub fn save_json_atomic<T: Serialize>(path: &Path, value: &T, label: &str) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec(value)
        .map_err(|e| CoreError::Serialization(format!("failed to serialize {label}: {e}")))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Recursively collects supported audio files from a directory, sorted lexicographically.
pub fn scan_audio_directory(dir: &Path) -> CoreResult<Vec<PathBuf>> {
    let mut results = Vec::new();
    let _ = fs::read_dir(dir)?;
    walk_audio_directory(dir, &mut results, &|| false, &mut |_, _| {});
    results.sort();
    Ok(results)
}

/// Shared recursive directory walker for supported audio files with cancellation and progress hooks.
pub fn walk_audio_directory(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    should_stop: &dyn Fn() -> bool,
    on_progress: &mut impl FnMut(&Path, usize),
) {
    if should_stop() {
        return;
    }
    on_progress(dir, out.len());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if should_stop() {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            walk_audio_directory(&path, out, should_stop, on_progress);
        } else if path.is_file() && is_supported_audio_path(&path) {
            out.push(path);
            if out.len().is_multiple_of(16) {
                on_progress(dir, out.len());
            }
        }
    }
}
