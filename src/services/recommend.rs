use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::model::{Track, clean_radio_title, radio_key};
use crate::services::lastfm::SimilarTrackHint;
use crate::services::{lastfm, youtube};

const DEFAULT_XAI_BASE_URL: &str = "https://api.x.ai/v1";
const DEFAULT_XAI_MODEL: &str = "grok-4.7";

/// Parses Grok `/v1/responses` JSON payload into song continuation hints.
pub fn parse_grok_hints_response(body: &Value) -> Vec<SimilarTrackHint> {
    let text = body
        .get("output_text")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| {
            body.get("output")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    let mut collected = String::new();
                    for item in arr {
                        if let Some(parts) = item.get("content").and_then(|c| c.as_array()) {
                            for part in parts {
                                if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                                    collected.push_str(t);
                                }
                            }
                        }
                    }
                    (!collected.is_empty()).then_some(collected)
                })
        })
        .unwrap_or_default();

    let trimmed = text.trim();
    let json_slice = if let (Some(s), Some(e)) = (trimmed.find('['), trimmed.rfind(']')) {
        if e > s { &trimmed[s..=e] } else { trimmed }
    } else {
        trimmed
    };

    let Ok(arr) = serde_json::from_str::<Vec<Value>>(json_slice) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim().to_string();
            let artist = item.get("artist")?.as_str()?.trim().to_string();
            (!title.is_empty() && !artist.is_empty()).then_some(SimilarTrackHint { title, artist })
        })
        .collect()
}

/// Optional xAI Grok Smart DJ continuation via `/v1/responses` when `XAI_API_KEY` is set.
pub fn fetch_grok_similar_hints(seed: &Track, count: usize) -> Vec<SimilarTrackHint> {
    let Ok(api_key) = std::env::var("XAI_API_KEY") else {
        return Vec::new();
    };
    if api_key.trim().is_empty() {
        return Vec::new();
    }

    let base_url = std::env::var("XAI_BASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_XAI_BASE_URL.to_string());
    let model = std::env::var("XAI_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_XAI_MODEL.to_string());

    let prompt = format!(
        "Suggest {count} real songs that smoothly follow \"{}\" by \"{}\". Reply with JSON array only: [{{\"title\":\"...\",\"artist\":\"...\"}}].",
        clean_radio_title(&seed.title),
        seed.artist
    );
    let url = format!("{}/responses", base_url.trim_end_matches('/'));
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let payload = json!({
        "model": model,
        "input": prompt,
        "temperature": 0.4
    });

    let Ok(resp) = client
        .post(&url)
        .bearer_auth(api_key.trim())
        .json(&payload)
        .send()
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json_body) = resp.json::<Value>() else {
        return Vec::new();
    };
    parse_grok_hints_response(&json_body)
}

/// Builds a deduplicated Auto-DJ recommendation list from optional xAI Grok Smart Radio,
/// Last.fm similarity graphs, and YouTube Music fallback searches.
pub fn generate_recommendations(
    seed: &Track,
    avoid_keys: &HashSet<String>,
    cancel: &Arc<AtomicBool>,
    count: usize,
) -> Vec<Track> {
    if cancel.load(Ordering::Relaxed) {
        return Vec::new();
    }

    let mut seen_keys = avoid_keys.clone();
    seen_keys.insert(radio_key(&seed.title, &seed.artist));

    let mut hints = fetch_grok_similar_hints(seed, count);
    if hints.len() < count * 2 && !cancel.load(Ordering::Relaxed) {
        hints.extend(lastfm::get_similar(&seed.title, &seed.artist, count * 2));
    }

    let mut results = Vec::new();

    for hint in hints {
        if cancel.load(Ordering::Relaxed) || results.len() >= count {
            break;
        }
        let rk = radio_key(&hint.title, &hint.artist);
        if !seen_keys.insert(rk) {
            continue;
        }
        let q = format!("{} {} audio", hint.artist, hint.title);
        if let Ok(resp) = youtube::search_youtube(&q, 3) {
            for cand in resp.tracks {
                let ck = radio_key(&cand.title, &cand.artist);
                if seen_keys.contains(&ck)
                    && !cand.title.to_lowercase().contains(&hint.title.to_lowercase())
                {
                    continue;
                }
                if cand.duration_secs > 900.0 {
                    continue;
                }
                seen_keys.insert(ck);
                results.push(cand);
                break;
            }
        }
    }

    if results.len() < count && !cancel.load(Ordering::Relaxed) {
        let clean_t = clean_radio_title(&seed.title);
        let fallback_q = format!("{} {} official audio", seed.artist, clean_t);
        if let Ok(resp) = youtube::search_youtube(&fallback_q, count * 2) {
            for cand in resp.tracks {
                if cancel.load(Ordering::Relaxed) || results.len() >= count {
                    break;
                }
                let ck = radio_key(&cand.title, &cand.artist);
                if cand.duration_secs <= 900.0 && seen_keys.insert(ck) {
                    results.push(cand);
                }
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_grok_responses_output_text_and_nested_array() {
        let direct = json!({
            "output_text": "```json\n[{\"title\":\"Midnight City\",\"artist\":\"M83\"}]\n```"
        });
        let parsed = parse_grok_hints_response(&direct);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Midnight City");
        assert_eq!(parsed[0].artist, "M83");

        let nested = json!({
            "output": [{
                "content": [{
                    "text": "[{\"title\":\"Resonance\",\"artist\":\"HOME\"}]"
                }]
            }]
        });
        let parsed2 = parse_grok_hints_response(&nested);
        assert_eq!(parsed2.len(), 1);
        assert_eq!(parsed2[0].title, "Resonance");
    }
}
