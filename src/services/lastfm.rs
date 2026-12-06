use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use serde_json::Value;

use crate::model::{Track, clean_radio_title, now_epoch_secs};

fn lastfm_api_key() -> String {
    std::env::var("LASTFM_API_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| option_env!("LASTFM_API_KEY").map(str::to_string))
        .unwrap_or_default()
}

fn lastfm_api_secret() -> String {
    std::env::var("LASTFM_API_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| option_env!("LASTFM_API_SECRET").map(str::to_string))
        .unwrap_or_default()
}

pub const LASTFM_BASE_URL: &str = "https://ws.audioscrobbler.com/2.0/";
pub const LASTFM_CALLBACK_URL: &str = "http://127.0.0.1:8989/callback";

#[derive(Clone, Debug, PartialEq)]
pub struct SimilarTrackHint {
    pub title: String,
    pub artist: String,
}

fn http_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("SonaraRune/5.0")
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

pub fn sign_params(params: &BTreeMap<&str, String>) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        if *k == "format" || *k == "callback" {
            continue;
        }
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(&lastfm_api_secret());
    format!("{:x}", md5::compute(raw.as_bytes()))
}

pub fn get_similar(title: &str, artist: &str, limit: usize) -> Vec<SimilarTrackHint> {
    let api_key = lastfm_api_key();
    if api_key.is_empty() {
        return Vec::new();
    }
    let clean_t = clean_radio_title(title);
    let clean_a = artist
        .split([',', '&'])
        .next()
        .unwrap_or(artist)
        .replace(" - Topic", "")
        .trim()
        .to_string();

    let url = format!(
        "{LASTFM_BASE_URL}?method=track.getSimilar&artist={}&track={}&autocorrect=1&limit={limit}&api_key={api_key}&format=json",
        urlencoding::encode(&clean_a),
        urlencoding::encode(&clean_t)
    );
    let Ok(resp) = http_client().get(&url).send() else {
        return Vec::new();
    };
    let Ok(json) = resp.json::<Value>() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    if let Some(arr) = json.pointer("/similartracks/track").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
            let art = item
                .pointer("/artist/name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if !name.is_empty() && !art.is_empty() {
                out.push(SimilarTrackHint {
                    title: name.to_string(),
                    artist: art.to_string(),
                });
            }
        }
    }
    if !out.is_empty() {
        return out;
    }

    // Fallback to artist top tracks when track.getSimilar has sparse Last.fm graph coverage.
    let artist_url = format!(
        "{LASTFM_BASE_URL}?method=artist.getTopTracks&artist={}&autocorrect=1&limit={limit}&api_key={api_key}&format=json",
        urlencoding::encode(&clean_a)
    );
    if let Ok(resp) = http_client().get(&artist_url).send() {
        if let Ok(json) = resp.json::<Value>() {
            if let Some(arr) = json.pointer("/toptracks/track").and_then(|v| v.as_array()) {
                for item in arr {
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let art = item
                        .pointer("/artist/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&clean_a)
                        .trim();
                    if !name.is_empty() && !name.eq_ignore_ascii_case(&clean_t) {
                        out.push(SimilarTrackHint {
                            title: name.to_string(),
                            artist: art.to_string(),
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn build_auth_url() -> String {
    let api_key = lastfm_api_key();
    format!(
        "https://www.last.fm/api/auth/?api_key={api_key}&cb={}",
        urlencoding::encode(LASTFM_CALLBACK_URL)
    )
}

/// Waits briefly for the Last.fm OAuth callback on `127.0.0.1:8989` and returns `(username, session_key)`.
pub fn wait_for_callback_and_exchange(timeout: Duration) -> Result<(String, String), String> {
    let listener = TcpListener::bind("127.0.0.1:8989")
        .map_err(|e| format!("Port 8989 busy for Last.fm auth: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Listener config error: {e}"))?;

    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let token = extract_query_param(&req, "token");
                let html = if token.is_some() {
                    "<html><body style='background:#111;color:#eee;font-family:sans-serif;padding:40px'><h2>Last.fm connected to Sonara</h2><p>You can close this tab and return to the player.</p></body></html>"
                } else {
                    "<html><body style='background:#111;color:#eee;font-family:sans-serif;padding:40px'><h2>Authorization cancelled</h2></body></html>"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                    html.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();

                if let Some(tok) = token {
                    return exchange_token(&tok);
                }
                return Err("Last.fm callback missing token".to_string());
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => return Err(format!("Callback accept error: {e}")),
        }
    }
    Err("Timed out waiting for Last.fm authorization".to_string())
}

pub fn exchange_token(token: &str) -> Result<(String, String), String> {
    let api_key = lastfm_api_key();
    if api_key.is_empty() || lastfm_api_secret().is_empty() {
        return Err("Set LASTFM_API_KEY and LASTFM_API_SECRET to connect Last.fm".to_string());
    }
    let mut params = BTreeMap::new();
    params.insert("api_key", api_key);
    params.insert("method", "auth.getSession".to_string());
    params.insert("token", token.to_string());
    let sig = sign_params(&params);
    params.insert("api_sig", sig);
    params.insert("format", "json".to_string());

    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{k}={}", urlencoding::encode(v)))
        .collect();
    let url = format!("{LASTFM_BASE_URL}?{}", query.join("&"));
    let json: Value = http_client()
        .get(&url)
        .send()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    if let Some(err_msg) = json.get("message").and_then(|v| v.as_str()) {
        return Err(format!("Last.fm: {err_msg}"));
    }
    let name = json
        .pointer("/session/name")
        .and_then(|v| v.as_str())
        .ok_or("Missing Last.fm session username")?;
    let key = json
        .pointer("/session/key")
        .and_then(|v| v.as_str())
        .ok_or("Missing Last.fm session key")?;
    Ok((name.to_string(), key.to_string()))
}

pub fn update_now_playing(session_key: &str, track: &Track) {
    let api_key = lastfm_api_key();
    if session_key.is_empty() || api_key.is_empty() {
        return;
    }
    let title = clean_radio_title(&track.title);
    let artist = track.artist.replace(" - Topic", "").trim().to_string();
    let mut params = BTreeMap::new();
    params.insert("api_key", api_key);
    params.insert("artist", artist);
    params.insert("method", "track.updateNowPlaying".to_string());
    params.insert("sk", session_key.to_string());
    params.insert("track", title);
    if track.duration_secs > 1.0 {
        params.insert("duration", (track.duration_secs.round() as u64).to_string());
    }
    let sig = sign_params(&params);
    params.insert("api_sig", sig);
    params.insert("format", "json".to_string());
    let form: Vec<(String, String)> = params.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let _ = http_client().post(LASTFM_BASE_URL).form(&form).send();
}

pub fn scrobble(session_key: &str, track: &Track) -> Result<(), String> {
    let api_key = lastfm_api_key();
    if session_key.is_empty() || api_key.is_empty() {
        return Ok(());
    }
    let title = clean_radio_title(&track.title);
    let artist = track.artist.replace(" - Topic", "").trim().to_string();
    let ts = now_epoch_secs().to_string();
    let mut params = BTreeMap::new();
    params.insert("api_key", api_key);
    params.insert("artist", artist);
    params.insert("method", "track.scrobble".to_string());
    params.insert("sk", session_key.to_string());
    params.insert("timestamp", ts);
    params.insert("track", title);
    let sig = sign_params(&params);
    params.insert("api_sig", sig);
    params.insert("format", "json".to_string());
    let form: Vec<(String, String)> = params.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let resp = http_client()
        .post(LASTFM_BASE_URL)
        .form(&form)
        .send()
        .map_err(|e| e.to_string())?;
    if resp.status().is_success() {
        Ok(())
    } else {
        Err(format!("Last.fm scrobble HTTP {}", resp.status()))
    }
}

fn extract_query_param(http_req: &str, key: &str) -> Option<String> {
    let first_line = http_req.lines().next()?;
    let path = first_line.split_whitespace().nth(1)?;
    let (_, qs) = path.split_once('?')?;
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(urlencoding::decode(v).ok()?.into_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_sig_is_deterministic_32_hex_md5() {
        let mut p = BTreeMap::new();
        p.insert("api_key", "key".into());
        p.insert("method", "auth.getSession".into());
        p.insert("token", "tok".into());
        p.insert("format", "json".into());
        let sig = sign_params(&p);
        assert_eq!(sig.len(), 32);
        assert!(sig.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
