use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread;

use velvetamp_audio::read_track_from_path;
use velvetamp_core::{MusicLibrary, Track, is_supported_audio_path};

/// Progress events emitted by the background folder scanner thread.
pub enum ScanEvent {
    Discovering {
        files_found: usize,
        current_dir: String,
    },
    Progress {
        completed: usize,
        total: usize,
        current_file: String,
    },
    Finished {
        tracks: Vec<Track>,
        prune_missing: bool,
        add_to_playlist: bool,
        autoplay_if_idle: bool,
        cancelled: bool,
    },
}

/// Active background scan job state tracked by the UI.
pub struct ActiveScan {
    pub rx: Receiver<ScanEvent>,
    pub cancel: Arc<AtomicBool>,
    pub discovering: bool,
    pub files_found: usize,
    pub completed: usize,
    pub total: usize,
    pub status_detail: String,
}

/// Spawns a non-blocking folder scan + tag indexing worker thread.
pub fn spawn_folder_scan(
    folders: Vec<PathBuf>,
    prune_missing: bool,
    add_to_playlist: bool,
    autoplay_if_idle: bool,
) -> ActiveScan {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    thread::spawn(move || {
        let mut discovered: Vec<PathBuf> = Vec::new();
        for folder in &folders {
            if cancel_worker.load(Ordering::Relaxed) {
                break;
            }
            discover_audio_files_with_progress(folder, &mut discovered, &tx, &cancel_worker);
        }
        discovered.sort();

        let total = discovered.len();
        let mut tracks = Vec::with_capacity(total);
        let mut cancelled = cancel_worker.load(Ordering::Relaxed);

        for (idx, file) in discovered.into_iter().enumerate() {
            if cancel_worker.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let file_name = file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("audio file")
                .to_string();
            let _ = tx.send(ScanEvent::Progress {
                completed: idx + 1,
                total,
                current_file: file_name,
            });
            tracks.push(read_track_from_path(&file));
        }

        let _ = tx.send(ScanEvent::Finished {
            tracks,
            prune_missing,
            add_to_playlist,
            autoplay_if_idle,
            cancelled,
        });
    });

    ActiveScan {
        rx,
        cancel,
        discovering: true,
        files_found: 0,
        completed: 0,
        total: 0,
        status_detail: "Discovering audio files...".to_string(),
    }
}

fn discover_audio_files_with_progress(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    tx: &Sender<ScanEvent>,
    cancel: &AtomicBool,
) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| dir.to_string_lossy().into_owned());
    let _ = tx.send(ScanEvent::Discovering {
        files_found: out.len(),
        current_dir: dir_name,
    });

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        if path.is_dir() {
            discover_audio_files_with_progress(&path, out, tx, cancel);
        } else if path.is_file() && is_supported_audio_path(&path) {
            out.push(path);
            if out.len().is_multiple_of(16) {
                let _ = tx.send(ScanEvent::Discovering {
                    files_found: out.len(),
                    current_dir: dir.to_string_lossy().into_owned(),
                });
            }
        }
    }
}

/// Coalescing background persistence worker so `library.json` disk writes never hitch the UI.
pub struct BackgroundLibrarySaver {
    tx: Sender<MusicLibrary>,
}

impl BackgroundLibrarySaver {
    pub fn new(target_path: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel::<MusicLibrary>();
        thread::spawn(move || {
            while let Ok(mut latest) = rx.recv() {
                // Coalesce any burst of queued updates so we only write the newest snapshot.
                while let Ok(newer) = rx.try_recv() {
                    latest = newer;
                }
                if let Some(ref path) = target_path {
                    let _ = latest.save_to_path(path);
                }
            }
        });
        Self { tx }
    }

    pub fn enqueue(&self, library: &MusicLibrary) {
        let _ = self.tx.send(library.clone());
    }
}
