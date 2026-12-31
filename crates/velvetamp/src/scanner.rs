use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread;

use velvetamp_core::{MetadataReader, MusicLibrary, Repository, Track, walk_audio_directory};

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

/// Spawns a non-blocking folder scan + tag indexing worker thread using an injected `MetadataReader` (DIP).
pub fn spawn_folder_scan(
    folders: Vec<PathBuf>,
    reader: Arc<dyn MetadataReader>,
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
            walk_audio_directory(
                folder,
                &mut discovered,
                &|| cancel_worker.load(Ordering::Relaxed),
                &mut |dir, files_found| {
                    let dir_name = dir
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_string)
                        .unwrap_or_else(|| dir.to_string_lossy().into_owned());
                    let _ = tx.send(ScanEvent::Discovering {
                        files_found,
                        current_dir: dir_name,
                    });
                },
            );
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
            tracks.push(reader.read_track(&file));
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

/// Coalescing background persistence worker backed by an injected `Repository<MusicLibrary>` (DIP).
pub struct BackgroundLibrarySaver {
    tx: Sender<MusicLibrary>,
}

impl BackgroundLibrarySaver {
    pub fn new(repo: Option<Box<dyn Repository<MusicLibrary>>>) -> Self {
        let (tx, rx) = mpsc::channel::<MusicLibrary>();
        thread::spawn(move || {
            while let Ok(mut latest) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    latest = newer;
                }
                if let Some(ref repo) = repo {
                    let _ = repo.save(&latest);
                }
            }
        });
        Self { tx }
    }

    pub fn enqueue(&self, library: &MusicLibrary) {
        let _ = self.tx.send(library.clone());
    }
}
