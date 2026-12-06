use std::time::Duration;

use serde::Deserialize;

use crate::model::{LyricsData, LyricsLine, Track, clean_radio_title};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibItem {
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    instrumental: Option<bool>,
}

pub fn fetch_lyrics(track: &Track) -> Result<LyricsData, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("SonaraRune/5.0 (https://github.com/sonara-music)")
        .build()
        .map_err(|e| e.to_string())?;

    let clean_title = clean_radio_title(&track.title);
    let clean_artist = track
        .artist
        .split([',', '&'])
        .next()
        .unwrap_or(&track.artist)
        .replace(" - Topic", "")
        .trim()
        .to_string();

    if track.duration_secs > 10.0 {
        let mut get_url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}&duration={}",
            urlencoding::encode(&clean_title),
            urlencoding::encode(&clean_artist),
            track.duration_secs.round() as u64
        );
        if let Some(album) = &track.album {
            if !album.is_empty() {
                get_url.push_str("&album_name=");
                get_url.push_str(&urlencoding::encode(album));
            }
        }
        if let Ok(resp) = client.get(&get_url).send() {
            if resp.status().is_success() {
                if let Ok(item) = resp.json::<LrcLibItem>() {
                    return Ok(build_lyrics_data(&track.id, item));
                }
            }
        }
    }

    let query = format!("{clean_artist} {clean_title}");
    let search_url = format!("https://lrclib.net/api/search?q={}", urlencoding::encode(&query));
    let resp = client
        .get(&search_url)
        .send()
        .map_err(|e| format!("LRCLIB unavailable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("LRCLIB HTTP {}", resp.status()));
    }
    let items: Vec<LrcLibItem> = resp.json().map_err(|e| format!("LRCLIB parse error: {e}"))?;
    let best = items
        .into_iter()
        .max_by_key(|it| {
            let synced_score = if it.synced_lyrics.as_deref().is_some_and(|s| !s.is_empty()) {
                10
            } else {
                0
            };
            let plain_score = if it.plain_lyrics.as_deref().is_some_and(|s| !s.is_empty()) {
                1
            } else {
                0
            };
            synced_score + plain_score
        })
        .ok_or_else(|| "No lyrics found for this track".to_string())?;
    Ok(build_lyrics_data(&track.id, best))
}

fn build_lyrics_data(track_id: &str, item: LrcLibItem) -> LyricsData {
    let synced = item
        .synced_lyrics
        .as_deref()
        .map(parse_lrc)
        .unwrap_or_default();
    LyricsData {
        track_id: track_id.to_string(),
        synced,
        plain: item.plain_lyrics.filter(|s| !s.trim().is_empty()),
        instrumental: item.instrumental.unwrap_or(false),
    }
}

/// Parses standard LRC `[mm:ss.xx]Text` including stacked multi-timestamp tags per line.
pub fn parse_lrc(raw: &str) -> Vec<LyricsLine> {
    let mut lines = Vec::new();
    for raw_line in raw.lines() {
        let mut rest = raw_line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            if let Some(close) = rest.find(']') {
                let tag = &rest[1..close];
                if let Some(secs) = parse_lrc_timestamp(tag) {
                    timestamps.push(secs);
                }
                rest = rest[close + 1..].trim_start();
            } else {
                break;
            }
        }
        let body = rest.trim();
        if !timestamps.is_empty() && !body.is_empty() {
            for ts in timestamps {
                lines.push(LyricsLine {
                    time_secs: ts,
                    text: body.to_string(),
                });
            }
        }
    }
    lines.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (mins_str, sec_str) = tag.split_once(':')?;
    let mins: f64 = mins_str.trim().parse().ok()?;
    let secs: f64 = sec_str.trim().parse().ok()?;
    if mins.is_finite() && secs.is_finite() && mins >= 0.0 && secs >= 0.0 {
        Some(mins * 60.0 + secs)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lrc_handles_stacked_timestamps_and_sorting() {
        let sample = "[00:12.50][01:05.20]Chorus line\n[00:05.00]Intro line\n[ar:Artist]";
        let parsed = parse_lrc(sample);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].text, "Intro line");
        assert!((parsed[0].time_secs - 5.0).abs() < 1e-6);
        assert_eq!(parsed[1].text, "Chorus line");
        assert!((parsed[1].time_secs - 12.5).abs() < 1e-6);
        assert!((parsed[2].time_secs - 65.2).abs() < 1e-6);
    }
}
