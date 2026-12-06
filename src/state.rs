use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use rune::{Color, Image, ImageCache, Key, KeyEvent, Latest, Live, LiveText, TextEdit, Tx, Waker};

use crate::audio::engine::PlaybackSource;
use crate::audio::AudioEngine;
use crate::model::*;
use crate::services::artwork::load_artwork_bytes;
use crate::services::library::{
    FolderWatcherHandle, export_m3u, import_m3u, read_local_track, scan_folders,
    start_folder_watcher,
};
use crate::services::storage::{
    CachedStreamEntry, PersistedState, clear_media_caches, load_state, load_stream_cache,
    save_state, save_stream_cache,
};
use crate::services::youtube::{
    ResolvedStream, SearchResponse, download_track_offline, fetch_suggestions,
    fetch_youtube_playlist, resolve_stream, search_youtube, sync_browser_liked_music,
};
use crate::services::{lastfm, lyrics, recommend, spotify};
use crate::theme::{SonaraTheme, color_to_hsl, parse_hex_color};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub tone: ToastTone,
    pub expires_at: f64,
}

pub enum AppEvent {
    FeedLoaded {
        trending: Vec<Track>,
        chill: Vec<Track>,
        focus: Vec<Track>,
        offline: bool,
    },
    SuggestionsLoaded {
        query: String,
        items: Vec<String>,
    },
    StreamResolved {
        play_req: u64,
        track_id: String,
        result: Result<ResolvedStream, String>,
    },
    StreamPrefetched {
        video_id: String,
        entry: CachedStreamEntry,
    },
    LyricsLoaded {
        track_id: String,
        result: Result<LyricsData, String>,
    },
    ArtworkLoaded {
        key: String,
        bytes: Vec<u8>,
        dominant_accent: Option<Color>,
    },
    RecommendLoaded {
        radio_gen: u64,
        tracks: Vec<Track>,
    },
    LocalScanFinished(Vec<Track>),
    PlaylistImported {
        name: String,
        tracks: Vec<Track>,
        youtube_id: Option<String>,
        error: Option<String>,
    },
    LastFmAuthDone(Result<(String, String), String>),
    YouTubeSynced(Result<Vec<Track>, String>),
    TrackDownloaded(Result<Track, String>),
}

pub struct SonaraApp {
    pub tab: NavigationTab,
    pub settings_section: SettingsSection,
    pub selected_playlist_id: Option<String>,
    pub sidebar_w: f32,
    pub sidebar_collapsed: bool,

    pub library: Vec<Track>,
    pub playlists: Vec<Playlist>,
    pub favorites: HashSet<String>,
    pub search_history: Vec<String>,
    pub local_folders: Vec<String>,
    pub watch_folders: bool,

    pub feed_trending: Vec<Track>,
    pub feed_chill: Vec<Track>,
    pub feed_focus: Vec<Track>,
    pub feed_loading: bool,
    pub feed_offline: bool,

    pub search_input: TextEdit,
    pub search_results: Vec<Track>,
    pub search_corrected: Option<String>,
    pub search_suggestions: Vec<String>,
    pub search_error: Option<String>,
    pub search_loading: bool,
    pub search_latest: Latest<(String, Result<SearchResponse, String>)>,

    pub songs_filter: TextEdit,
    pub songs_sort: SongSortField,
    pub songs_sort_desc: bool,
    pub songs_source_filter: SongSourceFilter,
    pub scanning_local: bool,

    pub queue: Vec<Track>,
    pub current_idx: usize,
    pub original_queue: Vec<Track>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub auto_dj: bool,
    pub resolving_track_id: Option<String>,
    pub play_req_counter: u64,
    pub radio_gen_counter: u64,
    pub radio_cancel: Arc<AtomicBool>,
    pub loading_radio: bool,
    pub cue_points: Vec<CuePoint>,

    pub volume: f32,
    pub muted: bool,
    pub scrubbing: bool,
    pub scrub_preview_secs: f64,
    pub eq: EqSettings,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub audio_device_id: String,
    pub buffer_preset: BufferSizePreset,
    pub telemetry: AudioTelemetry,

    pub expanded_player: bool,
    pub stage_mode: ExpandedStageMode,
    pub queue_drawer_open: bool,
    pub mini_mode: bool,
    pub modal: ActiveModal,
    pub modal_input: TextEdit,
    pub hex_input: TextEdit,
    pub browser_input: TextEdit,
    pub syncing_modal: bool,

    pub lyrics: Option<LyricsData>,
    pub lyrics_loading: bool,
    pub lyrics_error: Option<String>,
    pub lyrics_offset_secs: f64,

    pub stats: ListeningStats,
    pub last_stat_tick: f64,
    pub scrobbled_track_id: Option<String>,
    pub youtube_account: YouTubeAccountState,
    pub lastfm: LastFmSession,
    pub theme_cfg: ThemeConfig,
    pub art_accent: Option<Color>,

    pub toasts: Vec<ToastItem>,
    pub toast_seq: u64,

    pub live_pos_frac: Live<f32>,
    pub live_time_pos: LiveText,
    pub live_time_dur: LiveText,
    pub live_vinyl_angle: Live<f32>,

    pub audio: AudioEngine,
    pub image_cache: ImageCache,
    pub loaded_images: HashMap<String, Image>,
    pub requested_art: HashSet<String>,
    pub art_bytes_cache: HashMap<String, (Vec<u8>, Option<Color>)>,
    pub stream_cache: HashMap<String, CachedStreamEntry>,
    pub prefetched_videos: HashSet<String>,

    pub tx: mpsc::Sender<AppEvent>,
    pub rx: mpsc::Receiver<AppEvent>,
    pub watcher_tx: mpsc::Sender<Vec<PathBuf>>,
    pub watcher_rx: mpsc::Receiver<Vec<PathBuf>>,
    pub watcher_handle: Option<FolderWatcherHandle>,
    pub waker: Option<Waker>,
    pub dirty_save: bool,
    pub last_save_at: f64,
    pub last_poll_now: f64,
}

impl SonaraApp {
    pub fn init() -> Self {
        let persisted = load_state();
        let stream_cache = load_stream_cache();
        let (tx, rx) = mpsc::channel();
        let (watcher_tx, watcher_rx) = mpsc::channel();

        let headless = rune::is_headless();
        let mut audio = AudioEngine::new(&persisted.eq, None);
        if !headless && !persisted.audio_device_id.is_empty() {
            let _ = audio.configure_output(&persisted.audio_device_id, persisted.buffer_preset);
        }
        audio.set_volume(persisted.volume);
        audio.set_muted(persisted.muted);
        audio.apply_eq(&persisted.eq);

        let devices = if headless {
            vec![AudioDeviceInfo {
                id: String::new(),
                name: "System Default".to_string(),
                is_default: true,
                default_rate: 48000,
            }]
        } else {
            AudioEngine::enumerate_devices()
        };

        let mut app = Self {
            tab: NavigationTab::Home,
            settings_section: SettingsSection::Audio,
            selected_playlist_id: None,
            sidebar_w: 236.0,
            sidebar_collapsed: false,

            library: persisted.library_tracks,
            playlists: persisted.playlists,
            favorites: persisted.favorites.into_iter().collect(),
            search_history: persisted.search_history,
            local_folders: persisted.local_folders,
            watch_folders: persisted.watch_folders,

            feed_trending: Vec::new(),
            feed_chill: Vec::new(),
            feed_focus: Vec::new(),
            feed_loading: !headless,
            feed_offline: false,

            search_input: TextEdit::default(),
            search_results: Vec::new(),
            search_corrected: None,
            search_suggestions: Vec::new(),
            search_error: None,
            search_loading: false,
            search_latest: Latest::default().debounce(Duration::from_millis(240)),

            songs_filter: TextEdit::default(),
            songs_sort: SongSortField::Added,
            songs_sort_desc: true,
            songs_source_filter: SongSourceFilter::All,
            scanning_local: false,

            queue: Vec::new(),
            current_idx: 0,
            original_queue: Vec::new(),
            shuffle: persisted.shuffle,
            repeat: persisted.repeat,
            auto_dj: persisted.auto_dj,
            resolving_track_id: None,
            play_req_counter: 0,
            radio_gen_counter: 0,
            radio_cancel: Arc::new(AtomicBool::new(false)),
            loading_radio: false,
            cue_points: Vec::new(),

            volume: persisted.volume,
            muted: persisted.muted,
            scrubbing: false,
            scrub_preview_secs: 0.0,
            eq: persisted.eq,
            audio_devices: devices,
            audio_device_id: persisted.audio_device_id,
            buffer_preset: persisted.buffer_preset,
            telemetry: audio.telemetry(),

            expanded_player: false,
            stage_mode: ExpandedStageMode::Artwork,
            queue_drawer_open: false,
            mini_mode: false,
            modal: ActiveModal::None,
            modal_input: TextEdit::default(),
            hex_input: TextEdit::new("#1ed760"),
            browser_input: TextEdit::new("auto"),
            syncing_modal: false,

            lyrics: None,
            lyrics_loading: false,
            lyrics_error: None,
            lyrics_offset_secs: persisted.lyrics_offset_secs,

            stats: persisted.stats,
            last_stat_tick: 0.0,
            scrobbled_track_id: None,
            youtube_account: persisted.youtube_account,
            lastfm: persisted.lastfm,
            theme_cfg: persisted.theme,
            art_accent: None,

            toasts: Vec::new(),
            toast_seq: 0,

            live_pos_frac: Live::new(0.0),
            live_time_pos: LiveText::new("0:00"),
            live_time_dur: LiveText::new("0:00"),
            live_vinyl_angle: Live::new(0.0),

            audio,
            image_cache: ImageCache::new(Arc::new(|| {})),
            loaded_images: HashMap::new(),
            requested_art: HashSet::new(),
            art_bytes_cache: HashMap::new(),
            stream_cache,
            prefetched_videos: HashSet::new(),

            tx,
            rx,
            watcher_tx,
            watcher_rx,
            watcher_handle: None,
            waker: None,
            dirty_save: false,
            last_save_at: 0.0,
            last_poll_now: 0.0,
        };

        if !headless {
            if let Some(last_id) = &persisted.last_track_id {
                if let Some(t) = app.library.iter().find(|t| &t.id == last_id).cloned() {
                    app.queue = vec![t];
                    app.current_idx = 0;
                    app.live_time_dur.set(format_time(app.queue[0].duration_secs));
                }
            }
        }
        app
    }

    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker.clone());
        let wake_img = waker.clone();
        self.image_cache = ImageCache::new(Arc::new(move || (wake_img)()));
        self.search_latest.set_waker(waker.clone());
        self.audio.set_waker(waker.clone());

        if rune::is_headless() {
            return;
        }

        if self.watch_folders {
            self.watcher_handle =
                start_folder_watcher(&self.local_folders, self.watcher_tx.clone(), Some(waker.clone()));
        }

        if !self.local_folders.is_empty() {
            self.trigger_local_scan(false);
        }
        self.spawn_feed_load();
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.queue.get(self.current_idx)
    }

    pub fn theme(&self) -> SonaraTheme {
        SonaraTheme::build(&self.theme_cfg, self.art_accent)
    }

    pub fn push_toast(&mut self, msg: impl Into<String>, tone: ToastTone) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        let message = msg.into();
        if let Some(existing) = self.toasts.iter_mut().find(|t| t.message == message) {
            existing.expires_at = self.last_poll_now + 4.0;
            return;
        }
        self.toasts.push(ToastItem {
            id,
            message,
            tone,
            expires_at: self.last_poll_now + 4.0,
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn mark_dirty(&mut self) {
        self.dirty_save = true;
    }

    pub fn persist_now(&mut self) {
        if rune::is_headless() {
            return;
        }
        let mut favs: Vec<String> = self.favorites.iter().cloned().collect();
        favs.sort();
        let snap = PersistedState {
            library_tracks: self.library.clone(),
            playlists: self.playlists.clone(),
            favorites: favs,
            search_history: self.search_history.clone(),
            local_folders: self.local_folders.clone(),
            watch_folders: self.watch_folders,
            stats: self.stats.clone(),
            theme: self.theme_cfg.clone(),
            eq: self.eq.clone(),
            volume: self.volume,
            muted: self.muted,
            shuffle: self.shuffle,
            repeat: self.repeat,
            auto_dj: self.auto_dj,
            audio_device_id: self.audio_device_id.clone(),
            buffer_preset: self.buffer_preset,
            youtube_account: self.youtube_account.clone(),
            lastfm: self.lastfm.clone(),
            lyrics_offset_secs: self.lyrics_offset_secs,
            last_track_id: self.current_track().map(|t| t.id.clone()),
        };
        let _ = save_state(&snap);
        self.dirty_save = false;
    }

    pub fn request_art(&mut self, url_or_path: &str) -> Option<&Image> {
        if url_or_path.is_empty() {
            return None;
        }
        if self.loaded_images.contains_key(url_or_path) {
            return self.loaded_images.get(url_or_path);
        }
        if !self.requested_art.insert(url_or_path.to_string()) || rune::is_headless() {
            return None;
        }
        let key = url_or_path.to_string();
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("sonara-art".into())
            .spawn(move || {
                if let Ok(fetched) = load_artwork_bytes(&key) {
                    let _ = tx.send(AppEvent::ArtworkLoaded {
                        key,
                        bytes: fetched.bytes,
                        dominant_accent: fetched.dominant_accent,
                    });
                    if let Some(w) = waker {
                        (w)();
                    }
                }
            })
            .ok();
        None
    }

    pub fn spawn_feed_load(&mut self) {
        self.feed_loading = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("sonara-feed".into())
            .spawn(move || {
                let (r1, r2, r3) = std::thread::scope(|s| {
                    let a = s.spawn(|| search_youtube("top music hits audio 2025", 12));
                    let b = s.spawn(|| search_youtube("chill lofi acoustic evening mix", 10));
                    let c = s.spawn(|| search_youtube("deep focus electronic synth instrumental", 10));
                    (
                        a.join().ok().and_then(Result::ok),
                        b.join().ok().and_then(Result::ok),
                        c.join().ok().and_then(Result::ok),
                    )
                });
                let offline = r1.is_none() && r2.is_none() && r3.is_none();
                let _ = tx.send(AppEvent::FeedLoaded {
                    trending: r1.map(|r| r.tracks).unwrap_or_default(),
                    chill: r2.map(|r| r.tracks).unwrap_or_default(),
                    focus: r3.map(|r| r.tracks).unwrap_or_default(),
                    offline,
                });
                if let Some(w) = waker {
                    (w)();
                }
            })
            .ok();
    }

    pub fn on_search_edit(&mut self) {
        let q = self.search_input.text.trim().to_string();
        if q.is_empty() {
            self.search_results.clear();
            self.search_corrected = None;
            self.search_suggestions.clear();
            self.search_error = None;
            self.search_loading = false;
            return;
        }
        self.search_loading = true;
        self.search_error = None;
        self.search_latest.request(q.clone(), |query| {
            let res = search_youtube(&query, 32);
            (query, res)
        });

        if q.len() >= 2 && !rune::is_headless() {
            let tx = self.tx.clone();
            let waker = self.waker.clone();
            std::thread::spawn(move || {
                let items = fetch_suggestions(&q);
                let _ = tx.send(AppEvent::SuggestionsLoaded { query: q, items });
                if let Some(w) = waker {
                    (w)();
                }
            });
        }
    }

    pub fn submit_search(&mut self, query: String) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_input = TextEdit::new(q.clone());
        self.search_suggestions.clear();
        self.search_history.retain(|h| !h.eq_ignore_ascii_case(&q));
        self.search_history.insert(0, q.clone());
        self.search_history.truncate(8);
        self.search_loading = true;
        self.search_error = None;
        self.search_latest.request(q.clone(), |query| {
            let res = search_youtube(&query, 36);
            (query, res)
        });
        self.mark_dirty();
    }

    pub fn play_track(&mut self, track: Track, context_list: Option<Vec<Track>>) {
        let mut queue = context_list.unwrap_or_else(|| vec![track.clone()]);
        if !queue.iter().any(|t| t.id == track.id) {
            queue.insert(0, track.clone());
        }
        let idx = queue.iter().position(|t| t.id == track.id).unwrap_or(0);
        self.original_queue = queue.clone();
        if self.shuffle && queue.len() > 2 {
            use rand::seq::SliceRandom;
            let active = queue.remove(idx);
            let mut rng = rand::rng();
            queue.shuffle(&mut rng);
            queue.insert(0, active);
            self.queue = queue;
            self.current_idx = 0;
        } else {
            self.queue = queue;
            self.current_idx = idx;
        }

        self.start_current_track();
    }

    pub fn play_next_in_queue(&mut self, track: Track) {
        if self.queue.is_empty() {
            self.play_track(track, None);
            return;
        }
        let insert_at = (self.current_idx + 1).min(self.queue.len());
        self.queue.insert(insert_at, track.clone());
        self.push_toast(format!("Queued next: {}", track.title), ToastTone::Info);
    }

    #[allow(dead_code)]
    pub fn add_to_queue(&mut self, track: Track) {
        if self.queue.is_empty() {
            self.play_track(track, None);
            return;
        }
        self.queue.push(track.clone());
        self.push_toast(format!("Added to queue: {}", track.title), ToastTone::Info);
    }

    pub fn remove_from_queue(&mut self, index: usize) {
        if index >= self.queue.len() {
            return;
        }
        if index == self.current_idx {
            self.queue.remove(index);
            if self.queue.is_empty() {
                self.audio.stop_decode();
                self.current_idx = 0;
            } else {
                self.current_idx = self.current_idx.min(self.queue.len() - 1);
                self.start_current_track();
            }
            return;
        }
        self.queue.remove(index);
        if index < self.current_idx {
            self.current_idx = self.current_idx.saturating_sub(1);
        }
    }

    pub fn start_current_track(&mut self) {
        let Some(track) = self.current_track().cloned() else {
            return;
        };

        self.cue_points.clear();
        self.lyrics = None;
        self.lyrics_error = None;
        self.scrobbled_track_id = None;
        self.resolving_track_id = None;
        self.radio_cancel.store(true, Ordering::Release);
        self.play_req_counter += 1;
        let play_req = self.play_req_counter;

        self.live_pos_frac.set(0.0);
        self.live_time_pos.set("0:00");
        self.live_time_dur.set(format_time(track.duration_secs));

        self.upsert_library_track(track.clone(), true);
        self.stats.tracks_played += 1;
        if let Some((_, count)) = self
            .stats
            .artist_plays
            .iter_mut()
            .find(|(a, _)| a.eq_ignore_ascii_case(&track.artist))
        {
            *count += 1;
        } else {
            self.stats.artist_plays.push((track.artist.clone(), 1));
        }
        self.stats.artist_plays.sort_by(|a, b| b.1.cmp(&a.1));
        self.stats.artist_plays.truncate(16);
        self.mark_dirty();

        if let Some(art) = &track.artwork_url {
            if let Some((_, dom)) = self.art_bytes_cache.get(art) {
                self.art_accent = *dom;
            }
            self.request_art(art);
        } else {
            self.art_accent = None;
        }

        if !rune::is_headless() {
            self.spawn_lyrics_fetch(&track);
            if self.lastfm.enabled && !self.lastfm.session_key.is_empty() {
                let sk = self.lastfm.session_key.clone();
                let t = track.clone();
                std::thread::spawn(move || lastfm::update_now_playing(&sk, &t));
            }
        }

        if let Some(lp) = &track.local_path {
            let p = PathBuf::from(lp);
            if p.is_file() {
                self.audio
                    .load_and_play(PlaybackSource::Local(p), 0.0, track.duration_secs);
                self.prefetch_upcoming();
                self.maybe_refill_auto_dj();
                return;
            }
        }

        if let Some(vid) = &track.video_id {
            let now = now_epoch_secs();
            if let Some(hit) = self.stream_cache.get(vid).filter(|e| e.expires_at > now + 90) {
                self.audio.load_and_play(
                    PlaybackSource::Url {
                        url: hit.url.clone(),
                        codec_hint: hit.codec_hint.clone(),
                    },
                    0.0,
                    hit.duration_secs.unwrap_or(track.duration_secs),
                );
                self.prefetch_upcoming();
                self.maybe_refill_auto_dj();
                return;
            }
            if !rune::is_headless() {
                self.resolving_track_id = Some(track.id.clone());
                self.audio.stop_decode();
                let vid_clone = vid.clone();
                let tid = track.id.clone();
                let tx = self.tx.clone();
                let waker = self.waker.clone();
                let cache_clone = self.stream_cache.clone();
                std::thread::Builder::new()
                    .name("sonara-resolve".into())
                    .spawn(move || {
                        let res = resolve_stream(&vid_clone, Some(&cache_clone));
                        let _ = tx.send(AppEvent::StreamResolved {
                            play_req,
                            track_id: tid,
                            result: res,
                        });
                        if let Some(w) = waker {
                            (w)();
                        }
                    })
                    .ok();
            }
        }
        self.prefetch_upcoming();
        self.maybe_refill_auto_dj();
    }

    pub fn prefetch_track(&mut self, track: &Track) {
        if rune::is_headless() || track.is_local() {
            return;
        }
        let Some(vid) = track.video_id.clone() else {
            return;
        };
        let now = now_epoch_secs();
        if self
            .stream_cache
            .get(&vid)
            .is_some_and(|e| e.expires_at > now + 90)
            || !self.prefetched_videos.insert(vid.clone())
        {
            return;
        }
        let tx = self.tx.clone();
        std::thread::Builder::new()
            .name("sonara-prefetch".into())
            .spawn(move || {
                if let Ok(resolved) = resolve_stream(&vid, None) {
                    let _ = tx.send(AppEvent::StreamPrefetched {
                        video_id: vid,
                        entry: CachedStreamEntry {
                            url: resolved.url,
                            expires_at: resolved.expires_at,
                            codec_hint: resolved.codec_hint,
                            duration_secs: resolved.duration_secs,
                        },
                    });
                }
            })
            .ok();
    }

    fn prefetch_upcoming(&mut self) {
        if let Some(next) = self.queue.get(self.current_idx + 1).cloned() {
            self.prefetch_track(&next);
        }
    }

    fn maybe_refill_auto_dj(&mut self) {
        if !self.auto_dj || self.loading_radio || rune::is_headless() {
            return;
        }
        let remaining = self.queue.len().saturating_sub(self.current_idx + 1);
        if remaining > 1 {
            return;
        }
        let Some(seed) = self.current_track().cloned() else {
            return;
        };
        self.radio_gen_counter += 1;
        let radio_seq = self.radio_gen_counter;
        self.radio_cancel = Arc::new(AtomicBool::new(false));
        let cancel = Arc::clone(&self.radio_cancel);
        self.loading_radio = true;

        let mut avoid: HashSet<String> = self
            .queue
            .iter()
            .map(|t| radio_key(&t.title, &t.artist))
            .collect();
        avoid.insert(radio_key(&seed.title, &seed.artist));

        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("sonara-autodj".into())
            .spawn(move || {
                let tracks = recommend::generate_recommendations(&seed, &avoid, &cancel, 5);
                let _ = tx.send(AppEvent::RecommendLoaded {
                    radio_gen: radio_seq,
                    tracks,
                });
                if let Some(w) = waker {
                    (w)();
                }
            })
            .ok();
    }

    fn spawn_lyrics_fetch(&mut self, track: &Track) {
        self.lyrics_loading = true;
        let t = track.clone();
        let tid = track.id.clone();
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("sonara-lyrics".into())
            .spawn(move || {
                let res = lyrics::fetch_lyrics(&t);
                let _ = tx.send(AppEvent::LyricsLoaded {
                    track_id: tid,
                    result: res,
                });
                if let Some(w) = waker {
                    (w)();
                }
            })
            .ok();
    }

    pub fn upsert_library_track(&mut self, track: Track, bump_play: bool) {
        if let Some(existing) = self.library.iter_mut().find(|t| t.id == track.id) {
            if bump_play {
                existing.play_count += 1;
            }
            if existing.artwork_url.is_none() {
                existing.artwork_url = track.artwork_url;
            }
            if existing.duration_secs <= 0.0 && track.duration_secs > 0.0 {
                existing.duration_secs = track.duration_secs;
            }
        } else {
            let mut copy = track;
            if bump_play {
                copy.play_count = 1;
            }
            self.library.insert(0, copy);
        }
    }

    pub fn toggle_play_pause(&mut self) {
        if self.queue.is_empty() {
            if let Some(first) = self
                .library
                .first()
                .or_else(|| self.feed_trending.first())
                .cloned()
            {
                self.play_track(first, None);
            }
            return;
        }
        let next = !self.audio.is_playing();
        self.audio.set_playing(next);
    }

    pub fn next_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if self.repeat == RepeatMode::One {
            self.audio.seek(0.0);
            self.audio.set_playing(true);
            return;
        }
        if self.current_idx + 1 < self.queue.len() {
            self.current_idx += 1;
            self.start_current_track();
        } else if self.repeat == RepeatMode::All {
            self.current_idx = 0;
            self.start_current_track();
        } else {
            self.audio.set_playing(false);
            self.maybe_refill_auto_dj();
        }
    }

    pub fn prev_track(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        if self.audio.position_secs() > 3.0 {
            self.audio.seek(0.0);
            return;
        }
        if self.current_idx > 0 {
            self.current_idx -= 1;
            self.start_current_track();
        } else if self.repeat == RepeatMode::All {
            self.current_idx = self.queue.len() - 1;
            self.start_current_track();
        } else {
            self.audio.seek(0.0);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.queue.len() > 2 {
            let cur_id = self.current_track().map(|t| t.id.clone());
            if self.shuffle {
                use rand::seq::SliceRandom;
                self.original_queue = self.queue.clone();
                if let Some(cid) = cur_id {
                    let mut rest: Vec<Track> =
                        self.queue.iter().filter(|t| t.id != cid).cloned().collect();
                    let active = self.queue.iter().find(|t| t.id == cid).cloned();
                    rest.shuffle(&mut rand::rng());
                    if let Some(a) = active {
                        rest.insert(0, a);
                    }
                    self.queue = rest;
                    self.current_idx = 0;
                }
            } else if !self.original_queue.is_empty() {
                self.queue = self.original_queue.clone();
                if let Some(cid) = cur_id {
                    self.current_idx = self
                        .queue
                        .iter()
                        .position(|t| t.id == cid)
                        .unwrap_or(0);
                }
            }
        }
        self.mark_dirty();
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = self.repeat.next();
        self.mark_dirty();
    }

    pub fn toggle_favorite(&mut self, track: &Track) {
        if self.favorites.contains(&track.id) {
            self.favorites.remove(&track.id);
        } else {
            self.favorites.insert(track.id.clone());
            self.upsert_library_track(track.clone(), false);
        }
        self.mark_dirty();
    }

    pub fn set_volume(&mut self, vol: f32) {
        self.volume = vol.clamp(0.0, 1.0);
        if self.volume > 0.01 && self.muted {
            self.muted = false;
            self.audio.set_muted(false);
        }
        self.audio.set_volume(self.volume);
        self.mark_dirty();
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.audio.set_muted(self.muted);
        self.mark_dirty();
    }

    pub fn apply_eq_preset(&mut self, name: &str) {
        if let Some((_, bands)) = EQ_PRESETS.iter().find(|(n, _)| *n == name) {
            self.eq.bands = *bands;
            self.eq.active_preset = name.to_string();
            self.audio.apply_eq(&self.eq);
            self.mark_dirty();
        }
    }

    pub fn set_eq_band(&mut self, idx: usize, db: f32) {
        if idx < 10 {
            self.eq.bands[idx] = db.clamp(-12.0, 12.0);
            self.eq.active_preset = "Custom".to_string();
            self.audio.apply_eq(&self.eq);
            self.mark_dirty();
        }
    }

    pub fn select_output_device(&mut self, device_id: String, preset: BufferSizePreset) {
        match self.audio.configure_output(&device_id, preset) {
            Ok(()) => {
                self.audio_device_id = device_id;
                self.buffer_preset = preset;
                self.telemetry = self.audio.telemetry();
                self.push_toast(
                    format!(
                        "Audio output: {} ({} Hz, {:.1} ms)",
                        self.telemetry.device_name,
                        self.telemetry.sample_rate,
                        self.telemetry.latency_ms
                    ),
                    ToastTone::Success,
                );
                self.mark_dirty();
            }
            Err(err) => {
                self.push_toast(err, ToastTone::Error);
            }
        }
    }

    pub fn add_cue_point(&mut self) {
        let pos = self.audio.position_secs();
        let n = self.cue_points.len() + 1;
        self.cue_points.push(CuePoint {
            id: format!("cue_{n}_{}", now_epoch_secs()),
            label: format!("Cue {n}"),
            time_secs: pos,
        });
    }

    pub fn add_local_folder(&mut self, path: PathBuf) {
        let s = path.to_string_lossy().into_owned();
        if !self.local_folders.iter().any(|p| p.eq_ignore_ascii_case(&s)) {
            self.local_folders.push(s);
            if self.watch_folders {
                self.watcher_handle = start_folder_watcher(
                    &self.local_folders,
                    self.watcher_tx.clone(),
                    self.waker.clone(),
                );
            }
            self.trigger_local_scan(true);
            self.mark_dirty();
        }
    }

    pub fn remove_local_folder(&mut self, path: &str) {
        self.local_folders.retain(|p| p != path);
        if self.watch_folders {
            self.watcher_handle = start_folder_watcher(
                &self.local_folders,
                self.watcher_tx.clone(),
                self.waker.clone(),
            );
        }
        self.mark_dirty();
    }

    pub fn trigger_local_scan(&mut self, notify: bool) {
        if self.scanning_local {
            return;
        }
        let folders = self.local_folders.clone();
        if folders.is_empty() {
            if notify {
                self.push_toast("Add a music folder first to scan files", ToastTone::Info);
            }
            return;
        }
        self.scanning_local = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::Builder::new()
            .name("sonara-scan".into())
            .spawn(move || {
                let found = scan_folders(&folders);
                let _ = tx.send(AppEvent::LocalScanFinished(found));
                if let Some(w) = waker {
                    (w)();
                }
            })
            .ok();
    }

    pub fn create_playlist(&mut self, name: String, seed_track: Option<Track>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = format!("pl_{}_{}", now_epoch_secs(), self.playlists.len() + 1);
        let mut track_ids = Vec::new();
        if let Some(t) = seed_track {
            track_ids.push(t.id.clone());
            self.upsert_library_track(t, false);
        }
        self.playlists.push(Playlist {
            id: id.clone(),
            name: trimmed.to_string(),
            description: None,
            track_ids,
            cover_url: None,
            source_youtube_playlist_id: None,
            created_at: now_epoch_secs(),
        });
        self.selected_playlist_id = Some(id);
        self.mark_dirty();
    }

    pub fn add_track_to_playlist(&mut self, playlist_id: &str, track: Track) {
        self.upsert_library_track(track.clone(), false);
        let mut toast_msg = None;
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == playlist_id) {
            if !pl.track_ids.contains(&track.id) {
                pl.track_ids.push(track.id.clone());
                if pl.cover_url.is_none() {
                    pl.cover_url = track.artwork_url.clone();
                }
                toast_msg = Some((format!("Added to {}", pl.name), ToastTone::Success));
            } else {
                toast_msg = Some(("Track is already in this playlist".into(), ToastTone::Info));
            }
        }
        if let Some((msg, tone)) = toast_msg {
            self.push_toast(msg, tone);
            if tone == ToastTone::Success {
                self.mark_dirty();
            }
        }
    }

    pub fn enqueue_art_for_tracks(&mut self, tracks: &[Track], max_count: usize) {
        for t in tracks.iter().take(max_count) {
            if let Some(art) = t.artwork_url.clone() {
                let _ = self.request_art(&art);
            }
        }
    }

    pub fn save_queue_as_playlist(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let tracks = self.queue.clone();
        for t in &tracks {
            self.upsert_library_track(t.clone(), false);
        }
        let name = format!("Queue Mix ({})", tracks.len());
        let cover = tracks.first().and_then(|t| t.artwork_url.clone());
        let id = format!("pl_q_{}", now_epoch_secs());
        self.playlists.push(Playlist {
            id: id.clone(),
            name: name.clone(),
            description: Some("Saved from live queue".into()),
            track_ids: tracks.into_iter().map(|t| t.id).collect(),
            cover_url: cover,
            source_youtube_playlist_id: None,
            created_at: now_epoch_secs(),
        });
        self.push_toast(format!("Saved playlist: {name}"), ToastTone::Success);
        self.mark_dirty();
    }

    pub fn start_youtube_playlist_import(&mut self, url_or_id: String) {
        if url_or_id.trim().is_empty() || self.syncing_modal {
            return;
        }
        self.syncing_modal = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            match fetch_youtube_playlist(&url_or_id) {
                Ok((name, tracks)) => {
                    let _ = tx.send(AppEvent::PlaylistImported {
                        name,
                        tracks,
                        youtube_id: Some(url_or_id),
                        error: None,
                    });
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::PlaylistImported {
                        name: String::new(),
                        tracks: Vec::new(),
                        youtube_id: None,
                        error: Some(err),
                    });
                }
            }
            if let Some(w) = waker {
                (w)();
            }
        });
    }

    pub fn start_spotify_playlist_import(&mut self, url_or_id: String) {
        if url_or_id.trim().is_empty() || self.syncing_modal {
            return;
        }
        self.syncing_modal = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            match spotify::fetch_public_playlist(&url_or_id) {
                Ok(sp) => {
                    let mut resolved = Vec::new();
                    for item in sp.tracks.into_iter().take(40) {
                        let q = format!("{} {}", item.artist, item.title);
                        if let Ok(sr) = search_youtube(&q, 1) {
                            if let Some(first) = sr.tracks.into_iter().next() {
                                resolved.push(first);
                            }
                        }
                    }
                    if resolved.is_empty() {
                        let _ = tx.send(AppEvent::PlaylistImported {
                            name: String::new(),
                            tracks: Vec::new(),
                            youtube_id: None,
                            error: Some("Could not match Spotify tracks on YouTube Music".into()),
                        });
                    } else {
                        let _ = tx.send(AppEvent::PlaylistImported {
                            name: sp.name,
                            tracks: resolved,
                            youtube_id: None,
                            error: None,
                        });
                    }
                }
                Err(err) => {
                    let _ = tx.send(AppEvent::PlaylistImported {
                        name: String::new(),
                        tracks: Vec::new(),
                        youtube_id: None,
                        error: Some(err),
                    });
                }
            }
            if let Some(w) = waker {
                (w)();
            }
        });
    }

    pub fn start_youtube_cookie_sync(&mut self, browser: String) {
        if self.syncing_modal {
            return;
        }
        self.syncing_modal = true;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let b_clone = browser.clone();
        std::thread::spawn(move || {
            let res = sync_browser_liked_music(&b_clone);
            let _ = tx.send(AppEvent::YouTubeSynced(res));
            if let Some(w) = waker {
                (w)();
            }
        });
        if !browser.eq_ignore_ascii_case("auto") {
            self.youtube_account.browser_source = Some(browser);
        }
    }

    pub fn start_lastfm_auth(&mut self) {
        let auth_url = lastfm::build_auth_url();
        let _ = open_system_url(&auth_url);
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let res = lastfm::wait_for_callback_and_exchange(Duration::from_secs(90));
            let _ = tx.send(AppEvent::LastFmAuthDone(res));
            if let Some(w) = waker {
                (w)();
            }
        });
        self.push_toast("Browser opened for Last.fm sign-in", ToastTone::Info);
    }

    pub fn start_track_download(&mut self, track: Track) {
        if rune::is_headless() || track.is_local() {
            return;
        }
        self.push_toast(format!("Downloading {}...", track.title), ToastTone::Info);
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let res = download_track_offline(&track);
            let _ = tx.send(AppEvent::TrackDownloaded(res));
            if let Some(w) = waker {
                (w)();
            }
        });
    }

    pub fn handle_dropped_paths(&mut self, paths: &[PathBuf]) {
        let mut added = Vec::new();
        for p in paths {
            if p.is_dir() {
                self.add_local_folder(p.clone());
            } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8") {
                    if let Ok((name, tracks)) = import_m3u(p) {
                        self.import_resolved_playlist(name, tracks, None);
                    }
                } else if let Some(track) = read_local_track(p) {
                    added.push(track);
                }
            }
        }
        if !added.is_empty() {
            let n = added.len();
            let first = added[0].clone();
            for t in &added {
                self.upsert_library_track(t.clone(), false);
            }
            self.play_track(first, Some(added));
            self.push_toast(format!("Added {n} dropped audio track(s)"), ToastTone::Success);
        }
    }

    fn import_resolved_playlist(
        &mut self,
        name: String,
        tracks: Vec<Track>,
        yt_id: Option<String>,
    ) {
        let count = tracks.len();
        let cover = tracks.first().and_then(|t| t.artwork_url.clone());
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        for t in tracks {
            self.upsert_library_track(t, false);
        }
        let pl = Playlist {
            id: format!("pl_{}_{}", now_epoch_secs(), self.playlists.len() + 1),
            name: name.clone(),
            description: None,
            track_ids: ids,
            cover_url: cover,
            source_youtube_playlist_id: yt_id,
            created_at: now_epoch_secs(),
        };
        let id = pl.id.clone();
        self.playlists.push(pl);
        self.selected_playlist_id = Some(id);
        self.tab = NavigationTab::Playlists;
        self.push_toast(format!("Imported '{name}' ({count} tracks)"), ToastTone::Success);
        self.mark_dirty();
    }

    pub fn export_playlist_m3u(&mut self, pl_id: &str, dest: PathBuf) {
        if let Some(pl) = self.playlists.iter().find(|p| p.id == pl_id) {
            match export_m3u(pl, &self.library, &dest) {
                Ok(()) => self.push_toast("Exported M3U playlist", ToastTone::Success),
                Err(e) => self.push_toast(e, ToastTone::Error),
            }
        }
    }

    pub fn filtered_sorted_library(&self) -> Vec<Track> {
        let q = self.songs_filter.text.trim().to_string();
        let mut items: Vec<Track> = self
            .library
            .iter()
            .filter(|t| match self.songs_source_filter {
                SongSourceFilter::All => true,
                SongSourceFilter::Local => t.is_local(),
                SongSourceFilter::YouTube => !t.is_local(),
            })
            .filter(|t| q.is_empty() || search_score(&q, &t.title, &t.artist) > 0)
            .cloned()
            .collect();

        items.sort_by(|a, b| {
            let ord = match self.songs_sort {
                SongSortField::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                SongSortField::Artist => a.artist.to_lowercase().cmp(&b.artist.to_lowercase()),
                SongSortField::Duration => a.duration_secs.total_cmp(&b.duration_secs),
                SongSortField::Added => a.added_at.cmp(&b.added_at),
            };
            if self.songs_sort_desc { ord.reverse() } else { ord }
        });
        items
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let prev_now = self.last_poll_now;
        let dt = (now - prev_now).clamp(0.0, 0.1);
        self.last_poll_now = now;
        let mut changed = false;

        if let Some((q, res)) = self.search_latest.take() {
            if q == self.search_input.text.trim() {
                self.search_loading = false;
                match res {
                    Ok(resp) => {
                        self.enqueue_art_for_tracks(&resp.tracks, 24);
                        self.search_corrected = resp.corrected_query;
                        self.search_results = resp.tracks;
                        self.search_error = None;
                    }
                    Err(e) => {
                        self.search_error = Some(e);
                    }
                }
                changed = true;
            }
        }

        while let Ok(ev) = self.rx.try_recv() {
            changed = true;
            match ev {
                AppEvent::FeedLoaded {
                    trending,
                    chill,
                    focus,
                    offline,
                } => {
                    self.enqueue_art_for_tracks(&trending, 12);
                    self.enqueue_art_for_tracks(&chill, 10);
                    self.enqueue_art_for_tracks(&focus, 10);
                    self.feed_trending = trending;
                    self.feed_chill = chill;
                    self.feed_focus = focus;
                    self.feed_loading = false;
                    self.feed_offline = offline;
                }
                AppEvent::SuggestionsLoaded { query, items } => {
                    if query == self.search_input.text.trim() {
                        self.search_suggestions = items;
                    }
                }
                AppEvent::StreamResolved {
                    play_req,
                    track_id,
                    result,
                } => {
                    if play_req == self.play_req_counter {
                        self.resolving_track_id = None;
                        match result {
                            Ok(resolved) => {
                                if let Some(t) = self.current_track().cloned() {
                                    if t.id == track_id {
                                        if let Some(vid) = &t.video_id {
                                            self.stream_cache.insert(
                                                vid.clone(),
                                                CachedStreamEntry {
                                                    url: resolved.url.clone(),
                                                    expires_at: resolved.expires_at,
                                                    codec_hint: resolved.codec_hint.clone(),
                                                    duration_secs: resolved.duration_secs,
                                                },
                                            );
                                            let sc_copy = self.stream_cache.clone();
                                            std::thread::spawn(move || save_stream_cache(&sc_copy));
                                        }
                                        let dur = resolved.duration_secs.unwrap_or(t.duration_secs);
                                        self.live_time_dur.set(format_time(dur));
                                        self.audio.load_and_play(
                                            PlaybackSource::Url {
                                                url: resolved.url,
                                                codec_hint: resolved.codec_hint,
                                            },
                                            0.0,
                                            dur,
                                        );
                                    }
                                }
                            }
                            Err(err) => {
                                self.push_toast(format!("Stream error: {err}"), ToastTone::Error);
                            }
                        }
                    }
                }
                AppEvent::StreamPrefetched { video_id, entry } => {
                    self.stream_cache.insert(video_id, entry);
                    let copy = self.stream_cache.clone();
                    std::thread::spawn(move || save_stream_cache(&copy));
                }
                AppEvent::LyricsLoaded { track_id, result } => {
                    if self.current_track().is_some_and(|t| t.id == track_id) {
                        self.lyrics_loading = false;
                        match result {
                            Ok(data) => {
                                self.lyrics = Some(data);
                                self.lyrics_error = None;
                            }
                            Err(e) => {
                                self.lyrics = None;
                                self.lyrics_error = Some(e);
                            }
                        }
                    }
                }
                AppEvent::ArtworkLoaded {
                    key,
                    bytes,
                    dominant_accent,
                } => {
                    let img = self.image_cache.load_scaled(bytes.clone(), 300.0, 2.0);
                    self.loaded_images.insert(key.clone(), img);
                    if self
                        .current_track()
                        .and_then(|t| t.artwork_url.as_deref())
                        == Some(key.as_str())
                    {
                        self.art_accent = dominant_accent;
                    }
                    self.art_bytes_cache.insert(key, (bytes, dominant_accent));
                }
                AppEvent::RecommendLoaded { radio_gen, tracks } => {
                    if radio_gen == self.radio_gen_counter {
                        self.loading_radio = false;
                        for t in tracks {
                            if !self.queue.iter().any(|q| q.id == t.id) {
                                self.queue.push(t);
                            }
                        }
                        self.prefetch_upcoming();
                    }
                }
                AppEvent::LocalScanFinished(found) => {
                    self.scanning_local = false;
                    let added = found.len();
                    for t in found {
                        self.upsert_library_track(t, false);
                    }
                    if added > 0 {
                        self.mark_dirty();
                    }
                }
                AppEvent::PlaylistImported {
                    name,
                    tracks,
                    youtube_id,
                    error,
                } => {
                    self.syncing_modal = false;
                    self.modal = ActiveModal::None;
                    if let Some(err) = error {
                        self.push_toast(err, ToastTone::Error);
                    } else {
                        self.import_resolved_playlist(name, tracks, youtube_id);
                    }
                }
                AppEvent::LastFmAuthDone(res) => match res {
                    Ok((user, sk)) => {
                        self.lastfm.username = user.clone();
                        self.lastfm.session_key = sk;
                        self.lastfm.enabled = true;
                        self.push_toast(format!("Connected Last.fm as {user}"), ToastTone::Success);
                        self.mark_dirty();
                    }
                    Err(err) => self.push_toast(err, ToastTone::Error),
                },
                AppEvent::YouTubeSynced(res) => {
                    self.syncing_modal = false;
                    self.modal = ActiveModal::None;
                    match res {
                        Ok(tracks) => {
                            let n = tracks.len();
                            for t in tracks {
                                self.favorites.insert(t.id.clone());
                                self.upsert_library_track(t, false);
                            }
                            self.youtube_account.last_sync_epoch = Some(now_epoch_secs());
                            self.youtube_account.synced_count = n;
                            self.push_toast(
                                format!("Synced {n} YouTube Music liked tracks"),
                                ToastTone::Success,
                            );
                            self.mark_dirty();
                        }
                        Err(err) => self.push_toast(err, ToastTone::Error),
                    }
                }
                AppEvent::TrackDownloaded(res) => match res {
                    Ok(local) => {
                        let title = local.title.clone();
                        self.upsert_library_track(local, false);
                        self.push_toast(
                            format!("Saved offline copy: {title}"),
                            ToastTone::Success,
                        );
                        self.mark_dirty();
                    }
                    Err(err) => self.push_toast(format!("Download failed: {err}"), ToastTone::Error),
                },
            }
        }

        while let Ok(paths) = self.watcher_rx.try_recv() {
            let mut count = 0usize;
            for p in paths {
                if p.is_file() {
                    if let Some(track) = read_local_track(&p) {
                        self.upsert_library_track(track, false);
                        count += 1;
                    }
                }
            }
            if count > 0 {
                self.mark_dirty();
                changed = true;
            }
        }

        if let Some(err) = self.audio.take_error() {
            self.push_toast(err, ToastTone::Error);
            changed = true;
        }

        if self.audio.take_ended_generation().is_some() {
            self.next_track();
            changed = true;
        }

        let pos = if self.scrubbing {
            self.scrub_preview_secs
        } else {
            self.audio.position_secs()
        };
        let dur = self
            .audio
            .duration_secs()
            .max(self.current_track().map(|t| t.duration_secs).unwrap_or(0.0));
        let frac = if dur > 0.1 {
            (pos / dur).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        self.live_pos_frac.set(frac);
        self.live_time_pos.set(format_time(pos));
        self.live_time_dur.set(format_time(dur));

        if self.audio.is_playing() {
            let next_angle = (self.live_vinyl_angle.get() + (dt as f32) * 0.45)
                % (std::f32::consts::TAU);
            self.live_vinyl_angle.set(next_angle);

            if now - self.last_stat_tick >= 1.0 {
                self.last_stat_tick = now;
                self.stats.total_listening_secs += 1;
                self.dirty_save = true;

                if dur > 20.0 && pos >= (dur * 0.5).min(240.0) {
                    if let Some(cur) = self.current_track().cloned() {
                        if self.scrobbled_track_id.as_deref() != Some(&cur.id)
                            && self.lastfm.enabled
                            && !self.lastfm.session_key.is_empty()
                        {
                            self.scrobbled_track_id = Some(cur.id.clone());
                            let sk = self.lastfm.session_key.clone();
                            std::thread::spawn(move || {
                                let _ = lastfm::scrobble(&sk, &cur);
                            });
                        }
                    }
                }
            }
            if self.expanded_player || self.tab == NavigationTab::Stats {
                self.telemetry = self.audio.telemetry();
                changed = true;
            }
        }

        let before_toasts = self.toasts.len();
        self.toasts.retain(|t| t.expires_at > now);
        if self.toasts.len() != before_toasts {
            changed = true;
        }

        if self.dirty_save && now - self.last_save_at > 4.0 {
            self.last_save_at = now;
            self.persist_now();
        }

        let _ = tx;
        changed
    }

    pub fn handle_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key == Key::Command('k') {
            self.tab = NavigationTab::Search;
            self.expanded_player = false;
            tx.focus("search-input", true);
            return true;
        }
        if ev.key == Key::Escape {
            if self.modal != ActiveModal::None {
                self.modal = ActiveModal::None;
                return true;
            }
            if self.queue_drawer_open {
                self.queue_drawer_open = false;
                return true;
            }
            if self.expanded_player {
                self.expanded_player = false;
                return true;
            }
            return false;
        }

        if tx.focused().is_some() {
            return false;
        }

        match &ev.key {
            Key::Text(s) if s == " " => {
                self.toggle_play_pause();
                true
            }
            Key::Text(s) if s == "/" => {
                self.tab = NavigationTab::Search;
                tx.focus("search-input", true);
                true
            }
            Key::Text(s) if s == "?" => {
                self.modal = if self.modal == ActiveModal::Shortcuts {
                    ActiveModal::None
                } else {
                    ActiveModal::Shortcuts
                };
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("m") => {
                self.toggle_mute();
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("s") => {
                self.toggle_shuffle();
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("r") => {
                self.cycle_repeat();
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("q") => {
                self.queue_drawer_open = !self.queue_drawer_open;
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("f") => {
                if !self.queue.is_empty() {
                    self.expanded_player = !self.expanded_player;
                }
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("l") => {
                if !self.queue.is_empty() {
                    self.expanded_player = true;
                }
                true
            }
            Key::Text(s) if s.eq_ignore_ascii_case("i") => {
                if let Some(t) = self.current_track().cloned() {
                    self.modal = ActiveModal::TrackInspector(t);
                }
                true
            }
            Key::Right => {
                if ev.mods.shift {
                    self.next_track();
                } else {
                    let pos = self.audio.position_secs();
                    self.audio.seek(pos + 5.0);
                }
                true
            }
            Key::Left => {
                if ev.mods.shift {
                    self.prev_track();
                } else {
                    let pos = self.audio.position_secs();
                    self.audio.seek((pos - 5.0).max(0.0));
                }
                true
            }
            Key::Up => {
                self.set_volume(self.volume + 0.05);
                true
            }
            Key::Down => {
                self.set_volume(self.volume - 0.05);
                true
            }
            _ => false,
        }
    }

    pub fn clear_all_caches(&mut self) {
        self.stream_cache.clear();
        self.art_bytes_cache.clear();
        self.loaded_images.clear();
        self.requested_art.clear();
        self.prefetched_videos.clear();
        let n = clear_media_caches();
        self.push_toast(format!("Cleared {n} cached media artifact(s)"), ToastTone::Success);
    }

    pub fn apply_hex_theme(&mut self) {
        if let Some(c) = parse_hex_color(&self.hex_input.text) {
            let (h, s, l) = color_to_hsl(c);
            self.theme_cfg.custom_hue = h;
            self.theme_cfg.custom_sat = s;
            self.theme_cfg.custom_light = l;
            self.theme_cfg.use_custom_hsl = true;
            self.mark_dirty();
        }
    }

    /// Populates realistic deterministic fixture data when invoked with `--scene <name>` for
    /// visual and accessibility verification.
    pub fn seed_scene_fixtures(&mut self, scene: &str) {
        let sample = vec![
            fixture_track("f1", "Midnight Signal", "Kiasmos", "Blurred", 248.0, SourceKind::YouTube),
            fixture_track("f2", "Nautilus", "Anna Meredith", "Varmints", 232.0, SourceKind::Local),
            fixture_track("f3", "Aegis", "Rival Consoles", "Persona", 274.0, SourceKind::YouTube),
            fixture_track("f4", "Quietude", "Nils Frahm", "Spaces", 312.0, SourceKind::Local),
            fixture_track("f5", "Solaris", "Floex", "Zorya", 195.0, SourceKind::YouTube),
            fixture_track("f6", "Glassworks", "Philip Glass", "Works", 260.0, SourceKind::Local),
        ];
        self.library = sample.clone();
        self.feed_trending = sample.clone();
        self.feed_chill = sample[1..5].to_vec();
        self.feed_focus = sample[2..6].to_vec();
        self.feed_loading = false;
        self.queue = sample.clone();
        self.current_idx = 0;
        self.favorites.insert("f1".into());
        self.favorites.insert("f4".into());
        self.playlists = vec![
            Playlist {
                id: "pl_night".into(),
                name: "Late Mastering".into(),
                description: Some("Reference acoustic & electronic tracks".into()),
                track_ids: vec!["f1".into(), "f2".into(), "f3".into(), "f4".into()],
                cover_url: None,
                source_youtube_playlist_id: None,
                created_at: 100,
            },
            Playlist {
                id: "pl_studio".into(),
                name: "Deep Focus".into(),
                description: None,
                track_ids: vec!["f4".into(), "f6".into()],
                cover_url: None,
                source_youtube_playlist_id: None,
                created_at: 200,
            },
        ];
        self.stats = ListeningStats {
            total_listening_secs: 14_820,
            tracks_played: 64,
            artist_plays: vec![
                ("Kiasmos".into(), 19),
                ("Rival Consoles".into(), 14),
                ("Nils Frahm".into(), 11),
                ("Anna Meredith".into(), 8),
            ],
        };
        self.live_pos_frac.set(0.38);
        self.live_time_pos.set("1:34");
        self.live_time_dur.set("4:08");
        self.telemetry.rms_db = -14.2;
        self.telemetry.peak_db = -2.4;
        self.telemetry.codec = "AAC LC (mp4a)".into();
        for (i, slot) in self.telemetry.spectrum.iter_mut().enumerate() {
            let x = i as f32 / 31.0;
            *slot = (0.72 * (1.0 - x * 0.55) * ((i as f32 * 0.65).sin() * 0.25 + 0.75)).clamp(0.08, 0.96);
        }
        for (i, slot) in self.telemetry.waveform.iter_mut().enumerate() {
            *slot = ((i as f32 * 0.45).sin() * 0.6) + ((i as f32 * 1.1).cos() * 0.25);
        }
        self.lyrics = Some(LyricsData {
            track_id: "f1".into(),
            synced: vec![
                LyricsLine { time_secs: 30.0, text: "Subtle pulse across the quiet floor".into() },
                LyricsLine { time_secs: 78.0, text: "Harmonics settle in an open room".into() },
                LyricsLine { time_secs: 92.0, text: "Signals drifting under midnight air".into() },
                LyricsLine { time_secs: 118.0, text: "Hold the measure till the fading Chord".into() },
                LyricsLine { time_secs: 150.0, text: "Nothing left between the sound and listener".into() },
            ],
            plain: None,
            instrumental: false,
        });

        match scene {
            "search" => {
                self.tab = NavigationTab::Search;
                self.search_input = TextEdit::new("kiasmos");
                self.search_results = sample;
            }
            "songs" => self.tab = NavigationTab::Songs,
            "favorites" => self.tab = NavigationTab::Favorites,
            "playlists" => self.tab = NavigationTab::Playlists,
            "playlist_detail" => {
                self.tab = NavigationTab::Playlists;
                self.selected_playlist_id = Some("pl_night".into());
            }
            "stats" => self.tab = NavigationTab::Stats,
            "settings_audio" => {
                self.tab = NavigationTab::Settings;
                self.settings_section = SettingsSection::Audio;
            }
            "settings_eq" => {
                self.tab = NavigationTab::Settings;
                self.settings_section = SettingsSection::Equalizer;
                self.apply_eq_preset("Warm");
            }
            "settings_appearance" => {
                self.tab = NavigationTab::Settings;
                self.settings_section = SettingsSection::Appearance;
                self.theme_cfg.preset = ThemePreset::Spotify;
            }
            "settings_library" => {
                self.tab = NavigationTab::Settings;
                self.settings_section = SettingsSection::Library;
            }
            "expanded" => {
                self.expanded_player = true;
                self.stage_mode = ExpandedStageMode::Artwork;
            }
            "expanded_vinyl" => {
                self.expanded_player = true;
                self.stage_mode = ExpandedStageMode::Vinyl;
            }
            "expanded_viz" => {
                self.expanded_player = true;
                self.stage_mode = ExpandedStageMode::Visualizer;
            }
            "queue" => {
                self.queue_drawer_open = true;
            }
            "shortcuts" => {
                self.modal = ActiveModal::Shortcuts;
            }
            "inspector" => {
                self.modal = ActiveModal::TrackInspector(self.library[0].clone());
            }
            "mini" => {
                self.mini_mode = true;
            }
            "light" => {
                self.theme_cfg.is_light = true;
                self.theme_cfg.preset = ThemePreset::SoundCloud;
            }
            _ => {}
        }
    }
}

fn fixture_track(
    id: &str,
    title: &str,
    artist: &str,
    album: &str,
    dur: f64,
    source: SourceKind,
) -> Track {
    Track {
        id: id.into(),
        video_id: (source == SourceKind::YouTube).then(|| format!("vid_{id}")),
        title: title.into(),
        artist: artist.into(),
        album: Some(album.into()),
        duration_secs: dur,
        artwork_url: None,
        local_path: (source == SourceKind::Local).then(|| format!("C:\\Music\\{title}.flac")),
        stream_url: None,
        stream_expires_at: None,
        source,
        added_at: 1000,
        play_count: 7,
        codec_hint: Some(if source == SourceKind::Local { "flac".into() } else { "m4a".into() }),
    }
}

pub fn open_system_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = url;
    Ok(())
}
