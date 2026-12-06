use std::fs;
use std::path::Path;
use std::time::Duration;

use image::GenericImageView;
use rune::Color;
use sha2::{Digest, Sha256};

use crate::services::storage::artwork_cache_dir;
use crate::theme::color_to_hsl;

pub struct FetchedArtwork {
    pub bytes: Vec<u8>,
    pub dominant_accent: Option<Color>,
}

pub fn cache_key_for_url(url_or_path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url_or_path.as_bytes());
    let digest = hasher.finalize();
    digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

pub fn load_artwork_bytes(url_or_path: &str) -> Result<FetchedArtwork, String> {
    let local_p = Path::new(url_or_path);
    if local_p.is_file() {
        let bytes = fs::read(local_p).map_err(|e| e.to_string())?;
        let dominant_accent = extract_vibrant_accent(&bytes);
        return Ok(FetchedArtwork {
            bytes,
            dominant_accent,
        });
    }

    if !url_or_path.starts_with("http://") && !url_or_path.starts_with("https://") {
        return Err("Unsupported artwork path".to_string());
    }

    let dir = artwork_cache_dir();
    let _ = fs::create_dir_all(&dir);
    let cached = dir.join(format!("{}.bin", cache_key_for_url(url_or_path)));
    if cached.is_file() {
        if let Ok(bytes) = fs::read(&cached) {
            if !bytes.is_empty() {
                let dominant_accent = extract_vibrant_accent(&bytes);
                return Ok(FetchedArtwork {
                    bytes,
                    dominant_accent,
                });
            }
        }
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(url_or_path)
        .send()
        .map_err(|e| format!("Artwork HTTP failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Artwork HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?.to_vec();
    if bytes.is_empty() {
        return Err("Empty artwork response".to_string());
    }
    let _ = fs::write(&cached, &bytes);
    let dominant_accent = extract_vibrant_accent(&bytes);
    Ok(FetchedArtwork {
        bytes,
        dominant_accent,
    })
}

/// Samples a cover image down to 24x24 and picks the highest vibrancy studio accent color.
pub fn extract_vibrant_accent(bytes: &[u8]) -> Option<Color> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.thumbnail(24, 24);
    let mut best: Option<(f32, Color)> = None;

    for (_, _, px) in small.pixels() {
        if px[3] < 200 {
            continue;
        }
        let c = crate::theme::srgba(px[0], px[1], px[2], 1.0);
        let (_, sat, lum) = color_to_hsl(c);
        if sat < 22.0 || lum < 22.0 || lum > 82.0 {
            continue;
        }
        let lum_score = 100.0 - (lum - 54.0).abs() * 1.4;
        let score = sat * 1.2 + lum_score;
        if best.is_none_or(|(b_score, _)| score > b_score) {
            best = Some((score, c));
        }
    }
    best.map(|(_, c)| c)
}
