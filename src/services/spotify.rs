use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpotifyTrackMeta {
    pub title: String,
    pub artist: String,
    pub duration_secs: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpotifyPlaylistData {
    pub name: String,
    pub description: Option<String>,
    pub tracks: Vec<SpotifyTrackMeta>,
}

pub fn parse_spotify_playlist_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("spotify:playlist:") {
        let id = rest.split([':', '?']).next()?.trim();
        return (!id.is_empty()).then(|| id.to_string());
    }
    if let Some(idx) = trimmed.find("playlist/") {
        let after = &trimmed[idx + "playlist/".len()..];
        let id = after.split(['?', '/', '#']).next()?.trim();
        return (!id.is_empty()).then(|| id.to_string());
    }
    if trimmed.len() >= 18 && trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(trimmed.to_string());
    }
    None
}

/// Fetches public Spotify playlist metadata & tracklist using Spotify's embed SSR payload.
pub fn fetch_public_playlist(url_or_id: &str) -> Result<SpotifyPlaylistData, String> {
    let playlist_id = parse_spotify_playlist_id(url_or_id)
        .ok_or_else(|| "Enter a valid Spotify playlist URL or ID".to_string())?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let embed_url = format!("https://open.spotify.com/embed/playlist/{playlist_id}");
    let html = client
        .get(&embed_url)
        .send()
        .map_err(|e| format!("Spotify request failed: {e}"))?
        .text()
        .map_err(|e| format!("Spotify response read failed: {e}"))?;

    parse_embed_html(&html)
}

fn parse_embed_html(html: &str) -> Result<SpotifyPlaylistData, String> {
    let marker = r#"id="__NEXT_DATA__""#;
    let start_tag = html
        .find(marker)
        .ok_or_else(|| "Spotify playlist unavailable or private".to_string())?;
    let json_start = html[start_tag..]
        .find('>')
        .map(|off| start_tag + off + 1)
        .ok_or("Malformed Spotify embed script")?;
    let json_end = html[json_start..]
        .find("</script>")
        .map(|off| json_start + off)
        .ok_or("Unterminated Spotify embed JSON")?;

    let root: Value = serde_json::from_str(&html[json_start..json_end])
        .map_err(|e| format!("Spotify JSON parse error: {e}"))?;
    let entity = root
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| "Spotify playlist entity missing (private playlist?)".to_string())?;

    let name = entity
        .get("name")
        .and_then(|v| v.as_str())
        .or_else(|| entity.get("title").and_then(|v| v.as_str()))
        .unwrap_or("Spotify Import")
        .to_string();
    let description = entity
        .get("subtitle")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let mut tracks = Vec::new();
    if let Some(arr) = entity.get("trackList").and_then(|v| v.as_array()) {
        for item in arr {
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let artist = item
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Artist")
                .replace('\u{a0}', " ")
                .trim()
                .to_string();
            let dur_ms = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
            if !title.is_empty() {
                tracks.push(SpotifyTrackMeta {
                    title: title.to_string(),
                    artist,
                    duration_secs: dur_ms / 1000.0,
                });
            }
        }
    }

    if tracks.is_empty() {
        return Err("No playable tracks found in Spotify playlist".to_string());
    }
    Ok(SpotifyPlaylistData {
        name,
        description,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_spotify_playlist_id_from_urls_and_uris() {
        assert_eq!(
            parse_spotify_playlist_id("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc"),
            Some("37i9dQZF1DXcBWIGoYBM5M".to_string())
        );
        assert_eq!(
            parse_spotify_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
            Some("37i9dQZF1DXcBWIGoYBM5M".to_string())
        );
    }
}
