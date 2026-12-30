use std::env;
use velvetamp_audio::AudioEngine;
use velvetamp_core::Track;

fn main() {
    let mut engine = AudioEngine::new();

    if let Some(path) = env::args().nth(1) {
        let track = Track::from_path(path);
        println!("VelvetAmp — loaded: {}", track.display_name());
        engine.load(track);
        engine.play();
        println!("Playback state: {:?}", engine.state());
    } else {
        println!("VelvetAmp v{}", env!("CARGO_PKG_VERSION"));
        println!("Usage: velvetamp <audio-file>");
    }
}
