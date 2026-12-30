use std::path::PathBuf;
use thiserror::Error;

/// Core errors produced by VelvetAmp playlist, metadata, or audio backend operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("playlist is empty")]
    EmptyPlaylist,

    #[error("track index {index} is out of bounds (playlist length: {len})")]
    InvalidTrackIndex { index: usize, len: usize },

    #[error("unsupported audio format: {0}")]
    UnsupportedFormat(PathBuf),

    #[error("audio backend error: {0}")]
    AudioBackend(String),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type CoreResult<T> = Result<T, CoreError>;
