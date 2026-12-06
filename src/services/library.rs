use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sha2::{Digest, Sha256};

use crate::model::{Playlist, SourceKind, Track, now_epoch_secs};
use crate::services::storage::artwork_cache_dir;

const SUPPORTED_EXTS: &[&str] = &[
    "mp3", "flac", "m4a", "wav", "ogg", "aac", "opus", "wma", "alac", "aiff",
];

pub fn is_audio_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| SUPPORTED_EXTS.iter().any(|s| s.eq_ignore_ascii_case(ext)))
}

pub fn local_track_id(path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("local_{hex}")
}

pub fn read_local_track(path: &Path) -> Option<Track> {
    if !is_audio_file(path) {
        return None;
    }
    let id = local_track_id(path);
    let fallback_title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled Track")
        .replace('_', " ");
    let mut title = fallback_title;
    let mut artist = "Local Library".to_string();
    let mut album = None;
    let mut duration_secs = 0.0;
    let mut artwork_url = None;
    let codec_hint = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
        duration_secs = tagged.properties().duration().as_secs_f64();
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
        if let Some(t) = tag {
            if let Some(tt) = t.title() {
                if !tt.trim().is_empty() {
                    title = tt.trim().to_string();
                }
            }
            if let Some(ar) = t.artist() {
                if !ar.trim().is_empty() {
                    artist = ar.trim().to_string();
                }
            }
            if let Some(al) = t.album() {
                if !al.trim().is_empty() {
                    album = Some(al.trim().to_string());
                }
            }
            if let Some(pic) = t.pictures().first() {
                let art_dir = artwork_cache_dir();
                if fs::create_dir_all(&art_dir).is_ok() {
                    let art_file = art_dir.join(format!("{id}.img"));
                    if !art_file.exists() {
                        let _ = fs::write(&art_file, pic.data());
                    }
                    if art_file.is_file() {
                        artwork_url = Some(art_file.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }

    Some(Track {
        id,
        video_id: None,
        title,
        artist,
        album,
        duration_secs,
        artwork_url,
        local_path: Some(path.to_string_lossy().into_owned()),
        stream_url: None,
        stream_expires_at: None,
        source: SourceKind::Local,
        added_at: now_epoch_secs(),
        play_count: 0,
        codec_hint,
    })
}

pub fn scan_folders(folders: &[String]) -> Vec<Track> {
    let mut seen_paths = HashSet::new();
    let mut out = Vec::new();
    for folder in folders {
        let root = PathBuf::from(folder);
        if root.is_dir() {
            collect_recursive(&root, &mut seen_paths, &mut out);
        }
    }
    out
}

fn collect_recursive(dir: &Path, seen: &mut HashSet<PathBuf>, out: &mut Vec<Track>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with('.') {
                collect_recursive(&path, seen, out);
            }
        } else if seen.insert(path.clone()) {
            if let Some(track) = read_local_track(&path) {
                out.push(track);
            }
        }
    }
}

pub struct FolderWatcherHandle {
    _watcher: RecommendedWatcher,
}

pub fn start_folder_watcher(
    folders: &[String],
    tx: mpsc::Sender<Vec<PathBuf>>,
    waker: Option<rune::Waker>,
) -> Option<FolderWatcherHandle> {
    let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
        if let Ok(event) = res {
            let relevant = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Any
            );
            if relevant && !event.paths.is_empty() {
                let _ = tx.send(event.paths);
                if let Some(w) = &waker {
                    (w)();
                }
            }
        }
    })
    .ok()?;

    for folder in folders {
        let p = Path::new(folder);
        if p.is_dir() {
            let _ = watcher.watch(p, RecursiveMode::Recursive);
        }
    }
    Some(FolderWatcherHandle { _watcher: watcher })
}

pub fn export_m3u(playlist: &Playlist, tracks: &[Track], dest: &Path) -> Result<(), String> {
    let mut out = String::from("#EXTM3U\n");
    out.push_str(&format!("#PLAYLIST:{}\n", playlist.name));
    for track_id in &playlist.track_ids {
        if let Some(t) = tracks.iter().find(|item| &item.id == track_id) {
            let dur = t.duration_secs.round() as i64;
            out.push_str(&format!("#EXTINF:{dur},{} - {}\n", t.artist, t.title));
            if let Some(lp) = &t.local_path {
                out.push_str(lp);
                out.push('\n');
            } else if let Some(vid) = &t.video_id {
                out.push_str(&format!("https://music.youtube.com/watch?v={vid}\n"));
            }
        }
    }
    fs::write(dest, out).map_err(|e| format!("Failed writing M3U: {e}"))
}

pub fn import_m3u(path: &Path) -> Result<(String, Vec<Track>), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed reading M3U: {e}"))?;
    let mut name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported Playlist")
        .to_string();
    let mut pending_extinf: Option<(i64, String, String)> = None;
    let mut tracks = Vec::new();
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));

    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(pl) = line.strip_prefix("#PLAYLIST:") {
            let p = pl.trim();
            if !p.is_empty() {
                name = p.to_string();
            }
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            if let Some((dur_s, title_part)) = info.split_once(',') {
                let dur = dur_s.trim().parse::<i64>().unwrap_or(0).max(0);
                let (artist, title) = if let Some((a, t)) = title_part.split_once(" - ") {
                    (a.trim().to_string(), t.trim().to_string())
                } else {
                    ("Unknown Artist".to_string(), title_part.trim().to_string())
                };
                pending_extinf = Some((dur, artist, title));
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        if line.starts_with("http://") || line.starts_with("https://") {
            if let Some(vid) = extract_yt_video_id(line) {
                let (dur, artist, title) = pending_extinf
                    .take()
                    .unwrap_or((0, "YouTube Music".to_string(), format!("Track {vid}")));
                tracks.push(Track {
                    id: format!("yt_{vid}"),
                    video_id: Some(vid.clone()),
                    title,
                    artist,
                    album: None,
                    duration_secs: dur as f64,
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
        } else {
            let candidate = PathBuf::from(line);
            let resolved = if candidate.is_absolute() {
                candidate
            } else {
                base_dir.join(candidate)
            };
            if let Some(track) = read_local_track(&resolved) {
                pending_extinf.take();
                tracks.push(track);
            }
        }
    }

    Ok((name, tracks))
}

pub fn extract_yt_video_id(url: &str) -> Option<String> {
    if let Some(idx) = url.find("v=") {
        let after = &url[idx + 2..];
        let id = after.split(['&', '#']).next()?.trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    if let Some(idx) = url.find("youtu.be/") {
        let after = &url[idx + "youtu.be/".len()..];
        let id = after.split(['?', '/', '#']).next()?.trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m3u_youtube_links_roundtrip_cleanly() {
        let dir = std::env::temp_dir().join("sonara_m3u_test.m3u");
        let t = Track {
            id: "yt_dQw4w9WgXcQ".into(),
            video_id: Some("dQw4w9WgXcQ".into()),
            title: "Never Gonna Give You Up".into(),
            artist: "Rick Astley".into(),
            album: None,
            duration_secs: 213.0,
            artwork_url: None,
            local_path: None,
            stream_url: None,
            stream_expires_at: None,
            source: SourceKind::YouTube,
            added_at: 0,
            play_count: 0,
            codec_hint: None,
        };
        let pl = Playlist {
            id: "pl1".into(),
            name: "Retro Mix".into(),
            description: None,
            track_ids: vec![t.id.clone()],
            cover_url: None,
            source_youtube_playlist_id: None,
            created_at: 0,
        };
        export_m3u(&pl, &[t], &dir).unwrap();
        let (parsed_name, parsed_tracks) = import_m3u(&dir).unwrap();
        let _ = fs::remove_file(&dir);
        assert_eq!(parsed_name, "Retro Mix");
        assert_eq!(parsed_tracks.len(), 1);
        assert_eq!(parsed_tracks[0].video_id.as_deref(), Some("dQw4w9WgXcQ"));
    }
}
