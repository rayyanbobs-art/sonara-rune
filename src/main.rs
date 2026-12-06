#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod icons;
mod model;
mod services;
mod state;
mod theme;
mod ui;

use rune::{App, AppSpec, Cx, El, KeyEvent, Titlebar, Tx, Waker};
use state::SonaraApp;

fn init() -> SonaraApp {
    SonaraApp::init()
}

fn setup(app: &mut SonaraApp, waker: Waker) {
    app.setup(waker);
}

fn poll(app: &mut SonaraApp, now: f64, tx: &mut Tx) -> bool {
    app.poll(now, tx)
}

fn on_key(app: &mut SonaraApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    app.handle_key(ev, tx)
}

fn view(app: &SonaraApp, cx: &mut Cx<SonaraApp>) -> El {
    ui::shell::root_view(app, cx)
}

macro_rules! scene_fn {
    ($fn_name:ident, $name:expr) => {
        fn $fn_name(app: &mut SonaraApp) {
            app.seed_scene_fixtures($name);
        }
    };
}

scene_fn!(scene_home, "home");
scene_fn!(scene_search, "search");
scene_fn!(scene_songs, "songs");
scene_fn!(scene_favorites, "favorites");
scene_fn!(scene_playlists, "playlists");
scene_fn!(scene_playlist_detail, "playlist_detail");
scene_fn!(scene_stats, "stats");
scene_fn!(scene_settings_audio, "settings_audio");
scene_fn!(scene_settings_eq, "settings_eq");
scene_fn!(scene_settings_appearance, "settings_appearance");
scene_fn!(scene_settings_library, "settings_library");
scene_fn!(scene_expanded, "expanded");
scene_fn!(scene_expanded_vinyl, "expanded_vinyl");
scene_fn!(scene_expanded_viz, "expanded_viz");
scene_fn!(scene_queue, "queue");
scene_fn!(scene_shortcuts, "shortcuts");
scene_fn!(scene_inspector, "inspector");
scene_fn!(scene_mini, "mini");
scene_fn!(scene_light, "light");

fn app_spec() -> AppSpec<SonaraApp> {
    AppSpec {
        min_size: Some((380.0, 180.0)),
        scenes: &[
            ("home", scene_home),
            ("search", scene_search),
            ("songs", scene_songs),
            ("favorites", scene_favorites),
            ("playlists", scene_playlists),
            ("playlist_detail", scene_playlist_detail),
            ("stats", scene_stats),
            ("settings_audio", scene_settings_audio),
            ("settings_eq", scene_settings_eq),
            ("settings_appearance", scene_settings_appearance),
            ("settings_library", scene_settings_library),
            ("expanded", scene_expanded),
            ("expanded_vinyl", scene_expanded_vinyl),
            ("expanded_viz", scene_expanded_viz),
            ("queue", scene_queue),
            ("shortcuts", scene_shortcuts),
            ("inspector", scene_inspector),
            ("mini", scene_mini),
            ("light", scene_light),
        ],
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Sonara", (1280.0, 800.0), init, view)
    }
}

fn main() {
    App::new(app_spec())
        .titlebar(Titlebar::new(40.0))
        .on_close(|app, _| {
            app.persist_now();
        })
        .run();
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use rune::{Env, Key, Mods, Runtime};

    fn test_runtime(scene: &str) -> Runtime<SonaraApp> {
        let mut s = SonaraApp::init();
        s.seed_scene_fixtures(scene);
        let mut rt = Runtime::new(s, view, (1280.0, 800.0), Env::default());
        rt.poll = Some(poll);
        rt.on_key = Some(on_key);
        rt.frame(0.05);
        rt
    }

    fn tap_key(rt: &mut Runtime<SonaraApp>, key: &str) {
        let rect = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("missing element key {key}"));
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(0.05);
    }

    fn tap_text(rt: &mut Runtime<SonaraApp>, label: &str) {
        let rect = rt
            .elements()
            .into_iter()
            .find(|e| e.text.as_deref() == Some(label) || e.label.as_deref() == Some(label))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("missing element label {label}"));
        let cx = rect[0] + rect[2] * 0.5;
        let cy = rect[1] + rect[3] * 0.5;
        rt.pointer_move(cx, cy);
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(0.05);
    }

    #[test]
    fn sidebar_navigation_switches_between_all_screens() {
        let mut rt = test_runtime("home");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("screen-feed")));

        tap_key(&mut rt, "nav-search");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("screen-search")));

        tap_key(&mut rt, "nav-songs");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("screen-songs")));

        tap_key(&mut rt, "nav-stats");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("screen-stats")));

        tap_key(&mut rt, "nav-settings");
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("screen-settings")));
    }

    #[test]
    fn shortcuts_toggle_queue_expanded_stage_and_modal() {
        let mut rt = test_runtime("home");

        rt.key(KeyEvent { key: Key::Text("q".into()), mods: Mods::default() });
        rt.frame(0.05);
        assert!(rt.state.queue_drawer_open);
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("queue-drawer")));

        rt.key(KeyEvent { key: Key::Text("f".into()), mods: Mods::default() });
        rt.frame(0.05);
        assert!(rt.state.expanded_player);
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("expanded-stage")));

        rt.key(KeyEvent { key: Key::Text("?".into()), mods: Mods::default() });
        rt.frame(0.05);
        assert_eq!(rt.state.modal, model::ActiveModal::Shortcuts);

        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        rt.frame(0.05);
        assert_eq!(rt.state.modal, model::ActiveModal::None);
    }

    #[test]
    fn settings_eq_preset_updates_processor_and_state() {
        let mut rt = test_runtime("settings_audio");

        tap_text(&mut rt, "Equalizer");
        assert_eq!(rt.state.settings_section, model::SettingsSection::Equalizer);

        tap_key(&mut rt, "eq-pre-Bass");
        assert_eq!(rt.state.eq.active_preset, "Bass");
        assert!(rt.state.eq.bands[0] > 4.0);
    }

    #[test]
    #[ignore = "requires live internet access and WASAPI audio hardware"]
    fn live_search_stream_and_wasapi_smoke() {
        use std::time::{Duration, Instant};
        use crate::audio::engine::{AudioEngine, PlaybackSource};
        use crate::model::{EQ_PRESETS, EqSettings};

        let t0 = Instant::now();
        let fuzzy = crate::services::youtube::search_youtube("blnding lghts weeknd", 10)
            .expect("fuzzy search failed");
        let fuzzy_ms = t0.elapsed().as_millis();
        println!(
            "LIVE_FUZZY_SEARCH: {} ms | corrected={:?} | count={} | top={:?}",
            fuzzy_ms,
            fuzzy.corrected_query,
            fuzzy.tracks.len(),
            fuzzy.tracks.first().map(|t| format!("{} — {}", t.title, t.artist))
        );
        assert!(
            !fuzzy.tracks.is_empty(),
            "fuzzy/typo query returned zero tracks"
        );

        let t1 = Instant::now();
        let exact = crate::services::youtube::search_youtube("kiasmos blurred", 10)
            .expect("exact search failed");
        let exact_ms = t1.elapsed().as_millis();
        let track = exact
            .tracks
            .first()
            .expect("exact search returned zero tracks")
            .clone();
        println!(
            "LIVE_EXACT_SEARCH: {} ms | count={} | picked={} ({})",
            exact_ms,
            exact.tracks.len(),
            track.title,
            track.video_id.as_deref().unwrap_or("")
        );

        let vid = track.video_id.as_deref().expect("missing video_id");
        let t2 = Instant::now();
        let resolved = crate::services::youtube::resolve_stream(vid, None)
            .expect("resolve_stream failed");
        let resolve_ms = t2.elapsed().as_millis();
        println!(
            "LIVE_STREAM_RESOLVE: {} ms | codec={:?} | dur={:?}s",
            resolve_ms, resolved.codec_hint, resolved.duration_secs
        );
        assert!(resolved.url.starts_with("http"), "expected https URL");

        let mut eq = EqSettings::default();
        if let Some((_, bass_vals)) = EQ_PRESETS.iter().find(|(n, _)| *n == "Bass") {
            eq.bands = *bass_vals;
        }
        let mut engine = AudioEngine::new(&eq, None);
        let devices = AudioEngine::enumerate_devices();
        println!("WASAPI_DEVICES: {} found", devices.len());
        assert!(!devices.is_empty(), "no WASAPI devices enumerated");

        let t3 = Instant::now();
        engine.load_and_play(
            PlaybackSource::Url {
                url: resolved.url,
                codec_hint: resolved.codec_hint,
            },
            0.0,
            resolved.duration_secs.unwrap_or(0.0),
        );

        let mut first_audio_ms = None;
        let mut last_tel = engine.telemetry();
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if let Some(err) = engine.take_error() {
                panic!("AudioEngine runtime error: {err}");
            }
            last_tel = engine.telemetry();
            if last_tel.rms_db > -80.0 || last_tel.peak_db > -80.0 {
                first_audio_ms = Some(t3.elapsed().as_millis());
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        println!(
            "LIVE_FIRST_AUDIO: {:?} ms | dev={} | {} Hz | {} frames ({:.1} ms) | codec={} | ffmpeg={} | rms={:.1} dB",
            first_audio_ms,
            last_tel.device_name,
            last_tel.sample_rate,
            last_tel.buffer_frames,
            last_tel.latency_ms,
            last_tel.codec,
            last_tel.using_ffmpeg_pipe,
            last_tel.rms_db
        );
        assert!(
            first_audio_ms.is_some(),
            "audio remained silent past 6s (telemetry: {last_tel:?})"
        );
        engine.stop_decode();
    }
}
