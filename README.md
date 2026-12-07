# Sonara Stream Studio (Rune)

Native 120Hz GPU-rendered desktop music player and audio workstation written in Rust on top of [Rune](https://github.com/anomalyco/rune), `cpal` / WASAPI audio output, `symphonia` decoding, and `rustfft` spectrum analysis.

## Highlights

- **Native GPU UI (`rune` + `rune-kit`):** 120Hz hardware-accelerated rendering with zero WebView overhead, smooth spring drawers, mini-player mode, light/dark themes, and live HSL accent theming.
- **Native Rust Audio & DSP (`cpal` + `symphonia` + `rustfft`):** Local lossless/lossy playback (FLAC, MP3, AAC, OGG, WAV) plus real-time 10-band EQ (`31Hz` to `16kHz`), 11 presets, loudness normalization, and live FFT spectrum metering.
- **Hybrid Library & Streaming:** Unified offline folder scanning (`notify` live watcher + `lofty` metadata/artwork + M3U import/export) alongside YouTube Music / InnerTube search, stream caching, and synced LRCLIB lyrics.
- **Auto-DJ & xAI Grok Smart Radio:** Continues playback automatically via Last.fm similarity graphs or optional xAI Grok (`XAI_API_KEY`, `POST https://api.x.ai/v1/responses` with `grok-4.7`) track continuation hints.

## Screenshots

<p align="center">
  <img src="docs/screenshots/home.png" width="32%" alt="Sonara Home View" />
  <img src="docs/screenshots/expanded_viz.png" width="32%" alt="Expanded Visualizer and Lyrics View" />
  <img src="docs/screenshots/equalizer.png" width="32%" alt="10-Band Parametric Equalizer" />
</p>

## Downloads

Pre-built binaries are published on the [GitHub Releases](https://github.com/rayyanbobs-art/sonara-rune/releases/tag/v5.0.0) page:

| Platform | Variant | Artifact |
| :--- | :--- | :--- |
| Windows x64 | Desktop Workstation (Rust + Rune GPU + Grok Radio) | [`SonaraRune.exe`](https://github.com/rayyanbobs-art/sonara-rune/releases/download/v5.0.0/SonaraRune.exe) |
| Android | Sonara Native (`v4.0.3`, `com.sonara.stream`) | [`Sonara-Native-v4.0.3.apk`](https://github.com/rayyanbobs-art/sonara-rune/releases/download/v5.0.0/Sonara-Native-v4.0.3.apk) |
| Android | Sonara Stream (`v0.6.7`, `com.sonara.stream`) | [`Sonara-Stream-v0.6.7-Android.apk`](https://github.com/rayyanbobs-art/sonara-rune/releases/download/v5.0.0/Sonara-Stream-v0.6.7-Android.apk) |

## Build & Run

Requires the Rust toolchain (`cargo`) and `yt-dlp` on `PATH` (or via `SONARA_BIN_DIR`) for online stream resolution.

```bash
cargo run --release
```

Run tests:

```bash
cargo test
```

## Optional Environment Variables

- `XAI_API_KEY`: Enables xAI Grok Smart Radio track continuation (`/v1/responses`, model configurable via `XAI_MODEL`, defaults to `grok-4.7`).
- `LASTFM_API_KEY` / `LASTFM_API_SECRET`: Enables Last.fm OAuth scrobbling and similar-track graph lookup.
- `SONARA_BIN_DIR`: Custom directory containing `yt-dlp.exe` and `yt-dlp-plugins`.

## License

MIT
