use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use velvetamp_core::{PlaybackState, Track, TrackId};

/// Discord application client ID for VelvetAmp Rich Presence.
#[cfg(not(target_os = "android"))]
const DISCORD_CLIENT_ID: &str = "1324567890123456789";

/// Coordinates optional background integrations:
/// - **Discord Rich Presence** ("Listening to <Track>" on desktop)
/// - **ListenBrainz Scrobbling** (`playing_now` on track start, `single` listen at 50% or 4 min)
pub struct IntegrationsManager {
    pub discord_enabled: bool,
    pub listenbrainz_token: String,
    #[cfg(not(target_os = "android"))]
    discord: Option<discord_rich_presence::DiscordIpcClient>,
    last_track_id: Option<TrackId>,
    last_state: Option<PlaybackState>,
    scrobbled_track_id: Option<TrackId>,
}

impl IntegrationsManager {
    pub fn new(discord_enabled: bool, listenbrainz_token: String) -> Self {
        let mut mgr = Self {
            discord_enabled,
            listenbrainz_token,
            #[cfg(not(target_os = "android"))]
            discord: None,
            last_track_id: None,
            last_state: None,
            scrobbled_track_id: None,
        };
        if discord_enabled {
            mgr.connect_discord();
        }
        mgr
    }

    pub fn set_discord_enabled(&mut self, enabled: bool) {
        if self.discord_enabled == enabled {
            return;
        }
        self.discord_enabled = enabled;
        #[cfg(not(target_os = "android"))]
        if enabled {
            self.connect_discord();
        } else if let Some(mut client) = self.discord.take() {
            use discord_rich_presence::DiscordIpc;
            let _ = client.clear_activity();
            let _ = client.close();
        }
    }

    #[cfg(not(target_os = "android"))]
    fn connect_discord(&mut self) {
        use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
        if self.discord.is_some() {
            return;
        }
        if let Ok(mut client) = DiscordIpcClient::new(DISCORD_CLIENT_ID)
            && client.connect().is_ok()
        {
            self.discord = Some(client);
        }
    }

    #[cfg(target_os = "android")]
    fn connect_discord(&mut self) {}

    /// Synchronizes Discord Rich Presence & ListenBrainz scrobbling with current playback.
    pub fn sync(
        &mut self,
        track: Option<&Track>,
        stream_name: Option<&str>,
        state: PlaybackState,
        position: Duration,
    ) {
        let track_id = track.map(|t| t.id);
        let changed = track_id != self.last_track_id || Some(state) != self.last_state;

        if changed {
            self.last_track_id = track_id;
            self.last_state = Some(state);
            self.update_discord(track, stream_name, state);

            // ListenBrainz `playing_now` notification when starting a new track.
            if state == PlaybackState::Playing
                && let Some(t) = track
                && !self.listenbrainz_token.trim().is_empty()
            {
                submit_listenbrainz(
                    self.listenbrainz_token.trim().to_string(),
                    t.display_title(),
                    t.display_artist().to_string(),
                    t.display_album().to_string(),
                    true,
                );
            }
        }

        // ListenBrainz `single` scrobble once 50% of track or 4 minutes have played.
        if state == PlaybackState::Playing
            && let Some(t) = track
            && self.scrobbled_track_id != Some(t.id)
            && !self.listenbrainz_token.trim().is_empty()
        {
            let threshold = t
                .metadata
                .duration
                .map(|d| (d / 2).min(Duration::from_secs(240)))
                .unwrap_or(Duration::from_secs(60));
            if position >= threshold && position >= Duration::from_secs(15) {
                self.scrobbled_track_id = Some(t.id);
                submit_listenbrainz(
                    self.listenbrainz_token.trim().to_string(),
                    t.display_title(),
                    t.display_artist().to_string(),
                    t.display_album().to_string(),
                    false,
                );
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn update_discord(
        &mut self,
        track: Option<&Track>,
        stream_name: Option<&str>,
        state: PlaybackState,
    ) {
        use discord_rich_presence::{DiscordIpc, activity};

        if !self.discord_enabled {
            return;
        }
        if self.discord.is_none() {
            self.connect_discord();
        }
        let Some(client) = self.discord.as_mut() else {
            return;
        };

        if state == PlaybackState::Stopped {
            let _ = client.clear_activity();
            return;
        }

        let (details, state_text) = if let Some(radio) = stream_name {
            (format!("📻 {radio}"), "Live Internet Radio".to_string())
        } else if let Some(t) = track {
            let prefix = if state == PlaybackState::Paused {
                "⏸ "
            } else {
                ""
            };
            (
                format!("{prefix}{}", t.display_title()),
                format!("by {} • {}", t.display_artist(), t.display_album()),
            )
        } else {
            return;
        };

        let payload = activity::Activity::new()
            .details(&details)
            .state(&state_text);
        if client.set_activity(payload).is_err() {
            self.discord = None;
        }
    }

    #[cfg(target_os = "android")]
    fn update_discord(
        &mut self,
        _track: Option<&Track>,
        _stream_name: Option<&str>,
        _state: PlaybackState,
    ) {
    }
}

fn submit_listenbrainz(
    token: String,
    title: String,
    artist: String,
    album: String,
    playing_now: bool,
) {
    thread::spawn(move || {
        let listen_type = if playing_now { "playing_now" } else { "single" };
        let mut entry = serde_json::json!({
            "track_metadata": {
                "artist_name": artist,
                "track_name": title,
                "release_name": album,
                "additional_info": {
                    "media_player": "VelvetAmp",
                    "media_player_version": env!("CARGO_PKG_VERSION"),
                }
            }
        });
        if !playing_now {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            entry["listened_at"] = serde_json::json!(ts);
        }
        let body = serde_json::json!({
            "listen_type": listen_type,
            "payload": [entry],
        });
        let _ = ureq::post("https://api.listenbrainz.org/1/submit-listens")
            .set("Authorization", &format!("Token {token}"))
            .set("Content-Type", "application/json")
            .timeout(Duration::from_secs(8))
            .send_json(body);
    });
}
