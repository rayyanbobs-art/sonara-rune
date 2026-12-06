use serde::{Deserialize, Serialize};

pub const EQ_FREQUENCIES: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const EQ_LABELS: [&str; 10] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

pub const EQ_PRESETS: &[(&str, [f32; 10])] = &[
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Warm", [3.0, 2.5, 1.5, 0.5, 0.0, -0.5, -1.0, -1.0, -0.5, -0.5]),
    ("Bass", [5.5, 4.5, 3.0, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0]),
    ("Air", [-0.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.5, 2.5, 3.5, 4.0]),
    ("Rock", [4.0, 3.0, 1.5, -0.5, -1.5, 0.0, 2.0, 3.5, 4.0, 3.5]),
    ("Pop", [-1.5, 1.0, 3.5, 4.0, 2.0, -1.0, -1.5, 0.0, 1.5, 2.5]),
    ("Hip-Hop", [5.5, 4.5, 2.5, 0.5, -1.0, -0.5, 1.5, 1.0, 2.5, 3.0]),
    ("Electronic", [4.5, 3.5, 1.0, -1.5, -1.0, 1.0, 2.5, 3.5, 4.5, 4.0]),
    ("Jazz", [2.5, 1.5, 0.5, 1.5, -1.0, -1.0, 0.5, 1.5, 2.5, 3.0]),
    ("Classical", [2.5, 2.0, 1.0, 0.0, -0.5, 0.0, 1.5, 2.5, 3.5, 3.5]),
    ("Vocal", [-2.5, -1.5, 0.0, 2.5, 4.0, 3.5, 2.5, 1.5, 0.5, -0.5]),
];

pub const CURATED_GENRES: &[(&str, &str)] = &[
    ("Late Night Lo-Fi", "lofi chill beats instrumental mix"),
    ("Electronic Pulse", "electronic synthwave deep house music"),
    ("Acoustic & Folk", "acoustic indie folk sessions"),
    ("Hip-Hop Essentials", "hip hop rap boom bap mix"),
    ("Indie & Alt", "indie rock alternative music"),
    ("Jazz Trio", "modern jazz quartet instrumental"),
    ("Classical Piano", "solo classical piano nocturne"),
    ("Focus Ambient", "ambient study focus electronic"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum NavigationTab {
    #[default]
    Home,
    Search,
    Songs,
    Favorites,
    Playlists,
    Stats,
    Settings,
}

impl NavigationTab {
    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::Search => "nav-search",
            Self::Songs => "nav-songs",
            Self::Favorites => "nav-favorites",
            Self::Playlists => "nav-playlists",
            Self::Stats => "nav-stats",
            Self::Settings => "nav-settings",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Search => "Search",
            Self::Songs => "All Songs",
            Self::Favorites => "Liked Songs",
            Self::Playlists => "Playlists",
            Self::Stats => "Audio Lab & Stats",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SourceKind {
    #[default]
    YouTube,
    Local,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    pub video_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: f64,
    pub artwork_url: Option<String>,
    pub local_path: Option<String>,
    pub stream_url: Option<String>,
    pub stream_expires_at: Option<u64>,
    pub source: SourceKind,
    pub added_at: u64,
    pub play_count: u64,
    pub codec_hint: Option<String>,
}

impl Track {
    #[allow(dead_code)]
    pub fn key_id(&self) -> &str {
        &self.id
    }

    pub fn is_local(&self) -> bool {
        self.source == SourceKind::Local || self.local_path.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub track_ids: Vec<String>,
    pub cover_url: Option<String>,
    pub source_youtube_playlist_id: Option<String>,
    pub created_at: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LyricsLine {
    pub time_secs: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LyricsData {
    pub track_id: String,
    pub synced: Vec<LyricsLine>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CuePoint {
    pub id: String,
    pub label: String,
    pub time_secs: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repeat off",
            Self::All => "Repeat all",
            Self::One => "Repeat one",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpatialMode {
    #[default]
    Studio,
    Wide,
    Club,
    Concert,
}

impl SpatialMode {
    pub const ALL: [SpatialMode; 4] = [Self::Studio, Self::Wide, Self::Club, Self::Concert];

    pub fn label(self) -> &'static str {
        match self {
            Self::Studio => "Direct Studio",
            Self::Wide => "Wide Stage",
            Self::Club => "Warm Room",
            Self::Concert => "Concert Hall",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Studio => 0,
            Self::Wide => 1,
            Self::Club => 2,
            Self::Concert => 3,
        }
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Studio)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    Obsidian,
    Spotify,
    SoundCloud,
    Deezer,
    Glacier,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 5] = [
        Self::Obsidian,
        Self::Spotify,
        Self::SoundCloud,
        Self::Deezer,
        Self::Glacier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Spotify => "Emerald",
            Self::SoundCloud => "Ember",
            Self::Deezer => "Violet",
            Self::Glacier => "Glacier",
        }
    }

    pub fn hex(self) -> &'static str {
        match self {
            Self::Obsidian => "#d4d4d8",
            Self::Spotify => "#1ed760",
            Self::SoundCloud => "#ff5500",
            Self::Deezer => "#a238ff",
            Self::Glacier => "#38bdf8",
        }
    }

    pub fn hsl(self) -> (f32, f32, f32) {
        match self {
            Self::Obsidian => (240.0, 5.0, 78.0),
            Self::Spotify => (141.0, 76.0, 48.0),
            Self::SoundCloud => (20.0, 100.0, 50.0),
            Self::Deezer => (272.0, 100.0, 61.0),
            Self::Glacier => (199.0, 92.0, 60.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub preset: ThemePreset,
    pub is_light: bool,
    pub is_oled: bool,
    pub use_custom_hsl: bool,
    pub custom_hue: f32,
    pub custom_sat: f32,
    pub custom_light: f32,
    pub dynamic_art_accent: bool,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        let (h, s, l) = ThemePreset::Spotify.hsl();
        Self {
            preset: ThemePreset::Obsidian,
            is_light: false,
            is_oled: false,
            use_custom_hsl: false,
            custom_hue: h,
            custom_sat: s,
            custom_light: l,
            dynamic_art_accent: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    pub enabled: bool,
    pub bands: [f32; 10],
    pub bass_boost_db: f32,
    pub treble_boost_db: f32,
    pub spatial: SpatialMode,
    pub loudness_norm: bool,
    pub playback_speed: f32,
    pub active_preset: String,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bands: [0.0; 10],
            bass_boost_db: 0.0,
            treble_boost_db: 0.0,
            spatial: SpatialMode::Studio,
            loudness_norm: false,
            playback_speed: 1.0,
            active_preset: "Flat".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub default_rate: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BufferSizePreset {
    #[default]
    Auto,
    Frames256,
    Frames512,
    Frames1024,
    Frames2048,
}

impl BufferSizePreset {
    pub const ALL: [BufferSizePreset; 5] = [
        Self::Auto,
        Self::Frames256,
        Self::Frames512,
        Self::Frames1024,
        Self::Frames2048,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Frames256 => "256 smp",
            Self::Frames512 => "512 smp",
            Self::Frames1024 => "1024 smp",
            Self::Frames2048 => "2048 smp",
        }
    }

    pub fn frames(self) -> Option<u32> {
        match self {
            Self::Auto => None,
            Self::Frames256 => Some(256),
            Self::Frames512 => Some(512),
            Self::Frames1024 => Some(1024),
            Self::Frames2048 => Some(2048),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AudioTelemetry {
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub buffer_frames: u32,
    pub latency_ms: f32,
    pub codec: String,
    pub rms_db: f32,
    pub peak_db: f32,
    pub spectrum: [f32; 32],
    pub waveform: [f32; 48],
    pub using_ffmpeg_pipe: bool,
}

impl Default for AudioTelemetry {
    fn default() -> Self {
        Self {
            device_name: "System Default".to_string(),
            sample_rate: 48000,
            channels: 2,
            sample_format: "f32".to_string(),
            buffer_frames: 512,
            latency_ms: 10.7,
            codec: "Idle".to_string(),
            rms_db: -96.0,
            peak_db: -96.0,
            spectrum: [0.0; 32],
            waveform: [0.0; 48],
            using_ffmpeg_pipe: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SongSortField {
    Title,
    Artist,
    Duration,
    #[default]
    Added,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SongSourceFilter {
    #[default]
    All,
    Local,
    YouTube,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExpandedStageMode {
    #[default]
    Artwork,
    Vinyl,
    Visualizer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Audio,
    Equalizer,
    Appearance,
    Library,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ActiveModal {
    None,
    CreatePlaylist,
    AddToPlaylist(Track),
    SyncYoutube,
    ImportSpotify,
    YouTubeAccount,
    TrackInspector(Track),
    Shortcuts,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ListeningStats {
    pub total_listening_secs: u64,
    pub tracks_played: u64,
    pub artist_plays: Vec<(String, u64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct YouTubeAccountState {
    pub browser_source: Option<String>,
    pub google_email: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub last_sync_epoch: Option<u64>,
    pub synced_count: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LastFmSession {
    pub username: String,
    pub session_key: String,
    pub enabled: bool,
    pub pending_token: Option<String>,
}

pub fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".to_string();
    }
    let total = secs.round() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let rem = total % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{rem:02}")
    } else {
        format!("{mins}:{rem:02}")
    }
}

pub fn format_duration_words(total_secs: u64) -> String {
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m")
    } else {
        format!("{total_secs}s")
    }
}

/// Strips parenthetical/bracketed video noise ("Official Video", "Lyrics", "ft. ...")
/// so Auto-DJ and Last.fm similarity lookups match canonical studio recordings.
pub fn clean_radio_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth_paren = 0usize;
    let mut depth_brack = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '[' => depth_brack += 1,
            ']' => depth_brack = depth_brack.saturating_sub(1),
            _ if depth_paren == 0 && depth_brack == 0 => out.push(ch),
            _ => {}
        }
    }
    let lower = out.to_lowercase();
    for marker in [" feat.", " ft.", " feat ", " ft "] {
        if let Some(pos) = lower.find(marker) {
            out.truncate(pos);
            break;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalizes a track's title + artist to an alphanumeric key for Auto-DJ duplicate suppression.
pub fn radio_key(title: &str, artist: &str) -> String {
    let t = clean_radio_title(title)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    let first_artist = artist
        .split([',', '&', 'x'])
        .next()
        .unwrap_or(artist)
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    format!(
        "{}::{}",
        t.split_whitespace().collect::<Vec<_>>().join(" "),
        first_artist.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

/// Reorders upcoming tracks after `current_idx` without moving the currently playing index.
pub fn reorder_upcoming(
    queue: &[Track],
    current_idx: usize,
    from_offset: usize,
    to_offset: usize,
) -> Option<Vec<Track>> {
    let base = current_idx + 1;
    let from = base + from_offset;
    let to = base + to_offset;
    if from >= queue.len() || to >= queue.len() || from == to {
        return None;
    }
    let mut next = queue.to_vec();
    let item = next.remove(from);
    next.insert(to, item);
    Some(next)
}

/// Scores fuzzy subsequence and token overlap for local library filtering.
pub fn search_score(query: &str, title: &str, artist: &str) -> i32 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 1;
    }
    let title_l = title.to_lowercase();
    let artist_l = artist.to_lowercase();
    if title_l == q {
        return 1000;
    }
    if title_l.starts_with(&q) {
        return 750;
    }
    if title_l.contains(&q) {
        return 500;
    }
    if artist_l.contains(&q) {
        return 420;
    }
    let hay = format!("{title_l} {artist_l}");
    let tokens: Vec<&str> = q.split_whitespace().collect();
    if !tokens.is_empty() && tokens.iter().all(|t| hay.contains(t)) {
        return 360;
    }
    let mut q_chars = q.chars().peekable();
    let mut matched = 0i32;
    for ch in hay.chars() {
        if let Some(&target) = q_chars.peek() {
            if ch == target {
                matched += 1;
                q_chars.next();
            }
        }
    }
    if q_chars.peek().is_none() {
        120 + matched
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_track(id: &str, title: &str) -> Track {
        Track {
            id: id.into(),
            video_id: None,
            title: title.into(),
            artist: "Artist".into(),
            album: None,
            duration_secs: 180.0,
            artwork_url: None,
            local_path: None,
            stream_url: None,
            stream_expires_at: None,
            source: SourceKind::Local,
            added_at: 0,
            play_count: 0,
            codec_hint: None,
        }
    }

    #[test]
    fn clean_radio_title_strips_brackets_and_feat() {
        assert_eq!(
            clean_radio_title("Blinding Lights (Official Audio) [HD] feat. Chromeo"),
            "Blinding Lights"
        );
        assert_eq!(clean_radio_title("Midnight City (M83 Remix)"), "Midnight City");
    }

    #[test]
    fn radio_key_normalizes_punctuation_and_features() {
        let a = radio_key("Starboy (Official Video)", "The Weeknd, Daft Punk");
        let b = radio_key("Starboy", "The Weeknd");
        assert_eq!(a, b);
    }

    #[test]
    fn reorder_upcoming_preserves_current_track_slot() {
        let q = vec![
            sample_track("0", "Playing"),
            sample_track("1", "Next A"),
            sample_track("2", "Next B"),
            sample_track("3", "Next C"),
        ];
        let moved = reorder_upcoming(&q, 0, 2, 0).expect("reorder should succeed");
        let ids: Vec<&str> = moved.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["0", "3", "1", "2"]);
    }

    #[test]
    fn format_time_handles_hours_and_edge_cases() {
        assert_eq!(format_time(-5.0), "0:00");
        assert_eq!(format_time(f64::NAN), "0:00");
        assert_eq!(format_time(65.0), "1:05");
        assert_eq!(format_time(3661.0), "1:01:01");
    }
}
