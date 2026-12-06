use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{
    BufferSizePreset, EqSettings, LastFmSession, ListeningStats, Playlist, RepeatMode,
    ThemeConfig, Track, YouTubeAccountState, now_epoch_secs,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedStreamEntry {
    pub url: String,
    pub expires_at: u64,
    #[serde(default)]
    pub codec_hint: Option<String>,
    #[serde(default)]
    pub duration_secs: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    pub library_tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub favorites: Vec<String>,
    pub search_history: Vec<String>,
    pub local_folders: Vec<String>,
    pub watch_folders: bool,
    pub stats: ListeningStats,
    pub theme: ThemeConfig,
    pub eq: EqSettings,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub auto_dj: bool,
    pub audio_device_id: String,
    pub buffer_preset: BufferSizePreset,
    pub youtube_account: YouTubeAccountState,
    pub lastfm: LastFmSession,
    pub lyrics_offset_secs: f64,
    pub last_track_id: Option<String>,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            library_tracks: Vec::new(),
            playlists: Vec::new(),
            favorites: Vec::new(),
            search_history: Vec::new(),
            local_folders: default_music_folders(),
            watch_folders: true,
            stats: ListeningStats::default(),
            theme: ThemeConfig::default(),
            eq: EqSettings::default(),
            volume: 0.80,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            auto_dj: true,
            audio_device_id: String::new(),
            buffer_preset: BufferSizePreset::Auto,
            youtube_account: YouTubeAccountState::default(),
            lastfm: LastFmSession::default(),
            lyrics_offset_secs: 0.0,
            last_track_id: None,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData/Roaming")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("SonaraRune")
}

pub fn music_preview_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Music").join("Sonara Preview")
}

pub fn artwork_cache_dir() -> PathBuf {
    music_preview_dir().join(".artwork_cache")
}

pub fn default_music_folders() -> Vec<String> {
    let mut out = Vec::new();
    let preview = music_preview_dir();
    if preview.is_dir() {
        out.push(preview.to_string_lossy().into_owned());
    }
    out
}

pub fn state_file_path() -> PathBuf {
    app_data_dir().join("state.json")
}

pub fn stream_cache_path() -> PathBuf {
    music_preview_dir().join(".stream_cache.json")
}

pub fn load_state() -> PersistedState {
    let path = state_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedState::default();
    };
    serde_json::from_str::<PersistedState>(&raw).unwrap_or_default()
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("serialize failed: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("write failed: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::copy(&tmp, &path);
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn load_stream_cache() -> HashMap<String, CachedStreamEntry> {
    let path = stream_cache_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    let now = now_epoch_secs();
    if let Some(obj) = val.as_object() {
        for (vid, entry) in obj {
            let url = entry.get("url").and_then(|v| v.as_str()).map(str::to_string);
            let exp = entry
                .get("expires_at")
                .or_else(|| entry.get("expiresAt"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if let Some(url) = url {
                if exp > now + 60 {
                    out.insert(
                        vid.clone(),
                        CachedStreamEntry {
                            url,
                            expires_at: exp,
                            codec_hint: entry
                                .get("codec_hint")
                                .or_else(|| entry.get("mimeType"))
                                .and_then(|v| v.as_str())
                                .map(str::to_string),
                            duration_secs: entry
                                .get("duration_secs")
                                .or_else(|| entry.get("duration"))
                                .and_then(|v| v.as_f64()),
                        },
                    );
                }
            }
        }
    }
    out
}

pub fn save_stream_cache(map: &HashMap<String, CachedStreamEntry>) {
    let path = stream_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let now = now_epoch_secs();
    let pruned: HashMap<&String, &CachedStreamEntry> =
        map.iter().filter(|(_, e)| e.expires_at > now + 60).collect();
    if let Ok(json) = serde_json::to_string_pretty(&pruned) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

pub fn clear_media_caches() -> usize {
    let mut removed = 0usize;
    let sc = stream_cache_path();
    if sc.is_file() && fs::remove_file(&sc).is_ok() {
        removed += 1;
    }
    let art = artwork_cache_dir();
    if art.is_dir() {
        if let Ok(entries) = fs::read_dir(&art) {
            for entry in entries.flatten() {
                if fs::remove_file(entry.path()).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

#[allow(dead_code)]
pub fn dedup_favorites(favs: &mut Vec<String>) {
    let mut seen = HashSet::new();
    favs.retain(|id| seen.insert(id.clone()));
}
