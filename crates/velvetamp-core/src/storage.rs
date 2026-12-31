use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{CoreError, CoreResult};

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
