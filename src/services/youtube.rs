use std::collections::{HashMap, HashSet};
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::model::{SourceKind, Track, now_epoch_secs};
use crate::services::library::read_local_track;
use crate::services::storage::{CachedStreamEntry, music_preview_dir};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct SearchResponse {
    pub query: String,
    pub corrected_query: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug)]
pub struct ResolvedStream {
    pub url: String,
    pub expires_at: u64,
    pub codec_hint: Option<String>,
    pub duration_secs: Option<f64>,
}

fn fast_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(9))
        .connect_timeout(Duration::from_secs(5))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub fn locate_yt_dlp() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("yt-dlp.exe"));
            candidates.push(dir.join("binaries/yt-dlp.exe"));
            candidates.push(dir.join("../binaries/yt-dlp.exe"));
            candidates.push(dir.join("../../binaries/yt-dlp.exe"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("binaries/yt-dlp.exe"));
        candidates.push(cwd.join("../binaries/yt-dlp.exe"));
    }
    if let Ok(bin_dir) = std::env::var("SONARA_BIN_DIR") {
        candidates.push(PathBuf::from(bin_dir).join("yt-dlp.exe"));
    }
    for p in candidates {
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("yt-dlp")
}

pub fn locate_yt_dlp_plugin_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("binaries/yt-dlp-plugins"));
            candidates.push(dir.join("../binaries/yt-dlp-plugins"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("binaries/yt-dlp-plugins"));
        candidates.push(cwd.join("../binaries/yt-dlp-plugins"));
    }
    if let Ok(bin_dir) = std::env::var("SONARA_BIN_DIR") {
        candidates.push(PathBuf::from(bin_dir).join("yt-dlp-plugins"));
    }
    candidates.into_iter().find(|p| p.is_dir())
}

pub fn fetch_suggestions(query: &str) -> Vec<String> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://suggestqueries.google.com/complete/search?client=youtube&ds=yt&q={}",
        urlencoding::encode(q)
    );
    let Ok(text) = fast_client().get(&url).send().and_then(|r| r.text()) else {
        return Vec::new();
    };
    let Some(start) = text.find('(') else {
        return Vec::new();
    };
    let Some(end) = text.rfind(')') else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(&text[start + 1..end]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = json.get(1).and_then(|v| v.as_array()) {
        for item in arr.iter().take(7) {
            if let Some(s) = item.get(0).and_then(|v| v.as_str()) {
                let s = s.trim();
                if !s.is_empty() && !s.eq_ignore_ascii_case(q) {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

/// Runs YouTube Music Song search + standard YouTube spell-corrected search in parallel so both
/// studio tracks and fuzzy/gibberish queries return matching results like youtube.com.
pub fn search_youtube(query: &str, max_results: usize) -> Result<SearchResponse, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(SearchResponse {
            query: String::new(),
            corrected_query: None,
            tracks: Vec::new(),
        });
    }

    let (ytm_res, yt_web_res) = std::thread::scope(|scope| {
        let h1 = scope.spawn(|| search_yt_music_innertube(q));
        let h2 = scope.spawn(|| search_youtube_web_innertube(q));
        (
            h1.join().unwrap_or_else(|_| Err("YTM thread panic".into())),
            h2.join().unwrap_or_else(|_| Err("YT thread panic".into())),
        )
    });

    let mut corrected_query = None;
    let mut merged = Vec::new();
    let mut seen_ids = HashSet::new();

    // Prioritize official YT Music song matches when available, then blend standard YT
    // spell-corrected / remix / broad matches immediately underneath.
    if let Ok(ytm_tracks) = &ytm_res {
        for t in ytm_tracks {
            if let Some(vid) = &t.video_id {
                if seen_ids.insert(vid.clone()) {
                    merged.push(t.clone());
                }
            }
        }
    }
    match &yt_web_res {
        Ok((corr, web_tracks)) => {
            if corr.is_some() {
                corrected_query = corr.clone();
            }
            for t in web_tracks {
                if let Some(vid) = &t.video_id {
                    if seen_ids.insert(vid.clone()) {
                        merged.push(t.clone());
                    }
                }
            }
        }
        Err(err_web) if ytm_res.is_err() => {
            return Err(format!("YouTube search unreachable: {err_web}"));
        }
        Err(_) => {}
    }

    if merged.len() > max_results {
        merged.truncate(max_results);
    }

    Ok(SearchResponse {
        query: q.to_string(),
        corrected_query,
        tracks: merged,
    })
}

fn search_yt_music_innertube(query: &str) -> Result<Vec<Track>, String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250402.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query,
        "params": "EgWKAQIIAWoOEAMQBBAJEAoQBRAREBA%3D"
    });
    let resp = fast_client()
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .json(&body)
        .send()
        .map_err(|e| format!("YTM request error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("YTM status {}", resp.status()));
    }
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    let mut tracks = Vec::new();
    collect_ytm_items(&val, &mut tracks);
    Ok(tracks)
}

fn search_youtube_web_innertube(query: &str) -> Result<(Option<String>, Vec<Track>), String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250402.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "query": query
    });
    let resp = fast_client()
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .map_err(|e| format!("YouTube request error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("YouTube status {}", resp.status()));
    }
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    let mut corrected = None;
    let mut tracks = Vec::new();
    collect_youtube_web_items(&val, &mut corrected, &mut tracks);
    Ok((corrected, tracks))
}

fn collect_ytm_items(node: &Value, out: &mut Vec<Track>) {
    match node {
        Value::Array(arr) => {
            for v in arr {
                collect_ytm_items(v, out);
            }
        }
        Value::Object(obj) => {
            if let Some(renderer) = obj.get("musicResponsiveListItemRenderer") {
                if let Some(track) = parse_ytm_renderer(renderer) {
                    out.push(track);
                }
            }
            for v in obj.values() {
                collect_ytm_items(v, out);
            }
        }
        _ => {}
    }
}

fn parse_ytm_renderer(renderer: &Value) -> Option<Track> {
    let vid = renderer
        .pointer("/playlistItemData/videoId")
        .or_else(|| {
            renderer.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        })
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    if vid.is_empty() {
        return None;
    }

    let flex = renderer.get("flexColumns").and_then(|v| v.as_array())?;
    let title = extract_runs_text(flex.first()?.pointer("/musicResponsiveListItemFlexColumnRenderer/text"))
        .unwrap_or_else(|| "Untitled".to_string());

    let mut artist = String::new();
    let mut duration_secs = 0.0;
    if let Some(col2) = flex.get(1) {
        if let Some(runs) = col2
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
            .and_then(|v| v.as_array())
        {
            for r in runs {
                if let Some(txt) = r.get("text").and_then(|v| v.as_str()) {
                    let t = txt.trim();
                    if let Some(d) = parse_mm_ss(t) {
                        duration_secs = d;
                    } else if artist.is_empty()
                        && t != "•"
                        && !t.eq_ignore_ascii_case("song")
                        && !t.eq_ignore_ascii_case("video")
                        && !t.is_empty()
                    {
                        artist = t.to_string();
                    }
                }
            }
        }
    }
    if artist.is_empty() {
        artist = "YouTube Music".to_string();
    }

    let thumb = renderer
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")));

    Some(Track {
        id: format!("yt_{vid}"),
        video_id: Some(vid),
        title,
        artist,
        album: None,
        duration_secs,
        artwork_url: thumb,
        local_path: None,
        stream_url: None,
        stream_expires_at: None,
        source: SourceKind::YouTube,
        added_at: now_epoch_secs(),
        play_count: 0,
        codec_hint: None,
    })
}

fn collect_youtube_web_items(
    node: &Value,
    corrected: &mut Option<String>,
    out: &mut Vec<Track>,
) {
    match node {
        Value::Array(arr) => {
            for v in arr {
                collect_youtube_web_items(v, corrected, out);
            }
        }
        Value::Object(obj) => {
            if corrected.is_none() {
                if let Some(sr) = obj.get("showingResultsForRenderer").or_else(|| obj.get("didYouMeanRenderer")) {
                    if let Some(txt) = extract_runs_text(sr.get("correctedQuery")) {
                        *corrected = Some(txt);
                    }
                }
            }
            if let Some(vr) = obj.get("videoRenderer") {
                if let Some(track) = parse_web_video_renderer(vr) {
                    out.push(track);
                }
            }
            if let Some(pvr) = obj.get("playlistVideoRenderer") {
                if let Some(track) = parse_web_video_renderer(pvr) {
                    out.push(track);
                }
            }
            for v in obj.values() {
                collect_youtube_web_items(v, corrected, out);
            }
        }
        _ => {}
    }
}

fn parse_web_video_renderer(vr: &Value) -> Option<Track> {
    let vid = vr.get("videoId").and_then(|v| v.as_str())?.trim().to_string();
    if vid.is_empty() {
        return None;
    }
    let title = extract_runs_text(vr.get("title")).unwrap_or_else(|| format!("Video {vid}"));
    let artist = extract_runs_text(vr.get("ownerText"))
        .or_else(|| extract_runs_text(vr.get("shortBylineText")))
        .or_else(|| extract_runs_text(vr.get("longBylineText")))
        .unwrap_or_else(|| "YouTube".to_string())
        .replace(" - Topic", "");
    let dur_text = vr
        .pointer("/lengthText/simpleText")
        .and_then(|v| v.as_str())
        .or_else(|| {
            vr.pointer("/lengthSeconds")
                .and_then(|v| v.as_str())
        });
    let duration_secs = dur_text
        .and_then(|s| parse_mm_ss(s).or_else(|| s.parse::<f64>().ok()))
        .unwrap_or(0.0);

    // Skip livestreams (0 length without timestamp or "LIVE" badge) when searching songs.
    let is_live = vr
        .pointer("/badges/0/metadataBadgeRenderer/style")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.contains("LIVE"));
    if is_live && duration_secs <= 0.0 {
        return None;
    }

    let thumb = vr
        .pointer("/thumbnail/thumbnails")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")));

    Some(Track {
        id: format!("yt_{vid}"),
        video_id: Some(vid),
        title,
        artist,
        album: None,
        duration_secs,
        artwork_url: thumb,
        local_path: None,
        stream_url: None,
        stream_expires_at: None,
        source: SourceKind::YouTube,
        added_at: now_epoch_secs(),
        play_count: 0,
        codec_hint: None,
    })
}

fn extract_runs_text(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(simple) = v.get("simpleText").and_then(|s| s.as_str()) {
        let t = simple.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    let runs = v.get("runs").and_then(|r| r.as_array())?;
    let mut joined = String::new();
    for r in runs {
        if let Some(t) = r.get("text").and_then(|s| s.as_str()) {
            joined.push_str(t);
        }
    }
    let trimmed = joined.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn parse_mm_ss(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    match parts.as_slice() {
        [m, s] => {
            let mins = m.parse::<f64>().ok()?;
            let secs = s.parse::<f64>().ok()?;
            Some(mins * 60.0 + secs)
        }
        [h, m, s] => {
            let hrs = h.parse::<f64>().ok()?;
            let mins = m.parse::<f64>().ok()?;
            let secs = s.parse::<f64>().ok()?;
            Some(hrs * 3600.0 + mins * 60.0 + secs)
        }
        _ => None,
    }
}

/// Resolves a direct playable audio URL in ~200ms via InnerTube ANDROID player API,
/// checking cached URLs first and falling back cleanly to `yt-dlp.exe`.
pub fn resolve_stream(
    video_id: &str,
    cache: Option<&HashMap<String, CachedStreamEntry>>,
) -> Result<ResolvedStream, String> {
    let now = now_epoch_secs();
    if let Some(map) = cache {
        if let Some(hit) = map.get(video_id) {
            if hit.expires_at > now + 90 {
                return Ok(ResolvedStream {
                    url: hit.url.clone(),
                    expires_at: hit.expires_at,
                    codec_hint: hit.codec_hint.clone(),
                    duration_secs: hit.duration_secs,
                });
            }
        }
    }

    if let Ok(resolved) = resolve_via_innertube_android(video_id) {
        return Ok(resolved);
    }

    resolve_via_yt_dlp(video_id)
}

fn resolve_via_innertube_android(video_id: &str) -> Result<ResolvedStream, String> {
    let body = json!({
        "videoId": video_id,
        "context": {
            "client": {
                "clientName": "ANDROID",
                "clientVersion": "21.26.364",
                "androidSdkVersion": 30,
                "hl": "en",
                "gl": "US"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    let resp = fast_client()
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", "com.google.android.youtube/21.26.364 (Linux; U; Android 11) gzip")
        .header("X-Youtube-Client-Name", "3")
        .header("X-Youtube-Client-Version", "21.26.364")
        .json(&body)
        .send()
        .map_err(|e| format!("InnerTube player error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("InnerTube status {}", resp.status()));
    }
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    let status = val
        .pointer("/playabilityStatus/status")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if status != "OK" && status != "LIVE_STREAM_OFFLINE" && !status.is_empty() {
        return Err(format!("Playability status: {status}"));
    }

    let duration_secs = val
        .pointer("/videoDetails/lengthSeconds")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok());

    let adaptive = val
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let muxed = val
        .pointer("/streamingData/formats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // Rank direct MP4/M4A AAC formats highest (`itag 140` / `139`) so in-process Symphonia
    // begins streaming immediately without spawning subprocesses, falling back to Opus (`251`).
    let mut best_score = -1i32;
    let mut best: Option<(String, Option<String>)> = None;

    for fmt in adaptive.iter().chain(muxed.iter()) {
        let Some(url) = fmt.get("url").and_then(|v| v.as_str()) else {
            continue;
        };
        let itag = fmt.get("itag").and_then(|v| v.as_i64()).unwrap_or(0);
        let mime = fmt
            .get("mimeType")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        if !mime.starts_with("audio/") && itag != 18 && itag != 22 {
            continue;
        }
        let bitrate = fmt.get("bitrate").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let score = match itag {
            140 => 10_000 + bitrate / 1000,
            139 => 8_000 + bitrate / 1000,
            251 => 6_500 + bitrate / 1000,
            250 | 249 => 5_500 + bitrate / 1000,
            18 => 4_000,
            _ if mime.contains("audio/mp4") => 7_500 + bitrate / 1000,
            _ if mime.contains("audio/") => 5_000 + bitrate / 1000,
            _ => 1_000,
        };
        if score > best_score {
            best_score = score;
            let codec_hint = if mime.contains("mp4") || itag == 140 || itag == 139 || itag == 18 {
                Some("m4a".to_string())
            } else if mime.contains("opus") || mime.contains("webm") {
                Some("opus".to_string())
            } else {
                None
            };
            best = Some((url.to_string(), codec_hint));
        }
    }

    let (url, codec_hint) = best.ok_or_else(|| "No direct stream URL in player JSON".to_string())?;
    let expires_at = extract_expire_timestamp(&url).unwrap_or_else(|| now_epoch_secs() + 18_000);
    Ok(ResolvedStream {
        url,
        expires_at,
        codec_hint,
        duration_secs,
    })
}

fn resolve_via_yt_dlp(video_id: &str) -> Result<ResolvedStream, String> {
    let bin = locate_yt_dlp();
    let mut cmd = Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "-f",
        "140/ba[ext=m4a]/18/ba",
        "-g",
        &format!("https://music.youtube.com/watch?v={video_id}"),
    ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("yt-dlp exec failed: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("yt-dlp error: {}", stderr.trim()));
    }
    let url = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if url.is_empty() {
        return Err("yt-dlp returned empty URL".to_string());
    }
    let expires_at = extract_expire_timestamp(&url).unwrap_or_else(|| now_epoch_secs() + 18_000);
    let codec_hint = if url.contains("mime=audio%2Fmp4") || url.contains("itag=140") {
        Some("m4a".into())
    } else if url.contains("webm") || url.contains("itag=251") {
        Some("opus".into())
    } else {
        None
    };
    Ok(ResolvedStream {
        url,
        expires_at,
        codec_hint,
        duration_secs: None,
    })
}

fn extract_expire_timestamp(url: &str) -> Option<u64> {
    let idx = url.find("expire=")?;
    let rest = &url[idx + "expire=".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

pub fn extract_playlist_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(idx) = trimmed.find("list=") {
        let after = &trimmed[idx + 5..];
        let id = after.split(['&', '#']).next()?.trim();
        return (!id.is_empty()).then(|| id.to_string());
    }
    if trimmed.starts_with("PL") || trimmed.starts_with("OLAK5uy_") || trimmed == "LM" {
        return Some(trimmed.to_string());
    }
    None
}

pub fn fetch_youtube_playlist(url_or_id: &str) -> Result<(String, Vec<Track>), String> {
    let pl_id = extract_playlist_id(url_or_id)
        .ok_or_else(|| "Enter a valid YouTube or YouTube Music playlist URL or ID".to_string())?;
    let browse_id = if pl_id.starts_with("VL") {
        pl_id.clone()
    } else {
        format!("VL{pl_id}")
    };

    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250402.01.00",
                "hl": "en",
                "gl": "US"
            }
        },
        "browseId": browse_id
    });
    let resp = fast_client()
        .post("https://www.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .json(&body)
        .send()
        .map_err(|e| format!("YouTube browse error: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("YouTube playlist HTTP {}", resp.status()));
    }
    let val: Value = resp.json().map_err(|e| e.to_string())?;
    let name = val
        .pointer("/header/playlistHeaderRenderer/title/simpleText")
        .and_then(|v| v.as_str())
        .or_else(|| val.pointer("/metadata/playlistMetadataRenderer/title").and_then(|v| v.as_str()))
        .unwrap_or("YouTube Playlist")
        .to_string();

    let mut dummy = None;
    let mut tracks = Vec::new();
    collect_youtube_web_items(&val, &mut dummy, &mut tracks);
    if tracks.is_empty() {
        return Err("No public tracks returned for this YouTube playlist".to_string());
    }
    Ok((name, tracks))
}

/// Syncs a signed-in user's YouTube Music Liked Music (`LM`) or library using local browser cookies
/// cleanly in a headless subprocess.
pub fn sync_browser_liked_music(browser: &str) -> Result<Vec<Track>, String> {
    let bin = locate_yt_dlp();
    let browsers: &[&str] = if browser.eq_ignore_ascii_case("auto") || browser.is_empty() {
        &["edge", "chrome", "brave", "firefox"]
    } else {
        std::slice::from_ref(&browser)
    };

    let plugin_dir = locate_yt_dlp_plugin_dir();
    let mut last_err = String::from("No signed-in browser session found");

    for b in browsers {
        let mut cmd = Command::new(&bin);
        if let Some(pd) = &plugin_dir {
            cmd.arg("--plugin-dirs").arg(pd);
        }
        cmd.args([
            "--cookies-from-browser",
            b,
            "--flat-playlist",
            "--playlist-end",
            "60",
            "--dump-single-json",
            "--no-warnings",
            "https://music.youtube.com/playlist?list=LM",
        ]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let Ok(out) = cmd.output() else {
            continue;
        };
        if !out.status.success() {
            last_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            continue;
        }
        let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else {
            continue;
        };
        let mut tracks = Vec::new();
        if let Some(entries) = json.get("entries").and_then(|v| v.as_array()) {
            for e in entries {
                let Some(vid) = e.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let title = e
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Untitled")
                    .to_string();
                let artist = e
                    .get("uploader")
                    .or_else(|| e.get("channel"))
                    .or_else(|| e.get("artist"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("YouTube Music")
                    .replace(" - Topic", "");
                let dur = e.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                tracks.push(Track {
                    id: format!("yt_{vid}"),
                    video_id: Some(vid.to_string()),
                    title,
                    artist,
                    album: None,
                    duration_secs: dur,
                    artwork_url: Some(format!("https://i.ytimg.com/vi/{vid}/hqdefault.jpg")),
                    local_path: None,
                    stream_url: None,
                    stream_expires_at: None,
                    source: SourceKind::YouTube,
                    added_at: now_epoch_secs(),
                    play_count: 0,
                    codec_hint: None,
                });
            }
        }
        if !tracks.is_empty() {
            return Ok(tracks);
        }
    }
    Err(last_err)
}

pub fn download_track_offline(track: &Track) -> Result<Track, String> {
    let vid = track
        .video_id
        .as_deref()
        .ok_or_else(|| "Track has no YouTube ID to download".to_string())?;
    let out_dir = music_preview_dir();
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Failed creating Music folder: {e}"))?;

    let safe_name = format!("{} - {}", track.artist, track.title)
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect::<String>();
    let template = out_dir.join(format!("{safe_name}.%(ext)s"));

    let bin = locate_yt_dlp();
    let mut cmd = Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "-x",
        "--audio-format",
        "mp3",
        "--audio-quality",
        "0",
        "--embed-thumbnail",
        "--add-metadata",
        "-o",
        &template.to_string_lossy(),
        &format!("https://music.youtube.com/watch?v={vid}"),
    ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().map_err(|e| format!("Download spawn error: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }

    let mp3_path = out_dir.join(format!("{safe_name}.mp3"));
    if let Some(local) = read_local_track(&mp3_path) {
        return Ok(local);
    }
    Err("Downloaded file not found after conversion".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playlist_ids_and_timestamps() {
        assert_eq!(
            extract_playlist_id("https://music.youtube.com/playlist?list=PL12345abc"),
            Some("PL12345abc".to_string())
        );
        assert_eq!(parse_mm_ss("3:45"), Some(225.0));
        assert_eq!(parse_mm_ss("1:02:03"), Some(3723.0));
        assert_eq!(
            extract_expire_timestamp("https://example.com/v?foo=1&expire=1799999999&bar=2"),
            Some(1_799_999_999)
        );
    }
}
