# Implementation Plan: Publish Sonara Rune EXE & Restored Android APKs

**Branch**: `001-publish-sonara-binaries` | **Date**: 2026-12-07 | **Spec**: [spec.md](./spec.md)

## Summary
Verify and publish three downloadable release binaries to GitHub Releases on `rayyanbobs-art/sonara-rune` (`v5.0.0`):
1. `SonaraRune.exe` — compiled cleanly via `cargo build --release` from `D:\software\myst\sonara-rune` (`main`, Rust 2024 edition, Rune UI + Grok Smart Radio) and verified with `cargo test` + release binary smoke check.
2. `Sonara-Native-v4.0.3.apk` — staged from `D:\software\myst\sonara-native\app\build\outputs\apk\release\app-release.apk` (`com.sonara.stream` `v4.0.3`, `22,822,626` bytes), verified with `aapt2` and `apksigner`, named cleanly without any `"LastWave fork"` wording.
3. `Sonara-Stream-v0.6.7-Android.apk` — staged from `D:\software\myst\sonara-stream-v4\SonaraStream-Android-APK\SonaraStream-Android.apk` (`com.sonara.stream` `v0.6.7`, `48,306,705` bytes), verified with `aapt2` and `apksigner`.

## Technical Context
- **Repository**: `https://github.com/rayyanbobs-art/sonara-rune` (`D:\software\myst\sonara-rune`, remote `origin`, branch `main`).
- **Desktop Stack**: Rust `edition = "2024"`, `rune` + `rune-kit` GPU UI (`rev f93467ec`), `cpal` 0.15, `symphonia` 0.5, `rustfft` 6, `lofty` 0.22, `notify` 7, `reqwest` 0.12.
- **Android Packaging Tools**: Android SDK Build-Tools `36.0.0` (`aapt2.exe`, `apksigner.bat`) for binary verification; staged copies stored strictly in the session scratch folder before upload (never committed as git blobs).
- **Release Tooling**: `gh` CLI (`gh release create v5.0.0 ...`, `gh release view v5.0.0 -R rayyanbobs-art/sonara-rune`).

## Constitution Check
- **Native Performance**: Built fresh from `D:\software\myst\sonara-rune` in `--release` with passing `cargo test`.
- **Clean Git History**: `.exe` and `.apk` assets go exclusively to GitHub Releases; only `.specify/`, `specs/`, and a clean `README.md` `## Downloads` section are committed to `main`.
- **Secret Safety**: Zero `.env`, keystore files, API keys, or tokens committed or included in release text.
- **Terminology Constraint**: Zero occurrences of `"LastWave fork"` or `"LastWave"` fork labels in any `Sonara Native` filename, README entry, or release notes (explicitly use `Sonara Native`).

## Verification Strategy
1. Run `cargo test --release` in `D:\software\myst\sonara-rune` and verify all tests pass.
2. Run `cargo build --release` in `D:\software\myst\sonara-rune` and verify `target\release\sonara-rune.exe` starts cleanly and exits without panic/crash (`--help` / live startup probe).
3. Stage all 3 artifacts under `<scratch>/release_stage/` with clean exact upload filenames (`SonaraRune.exe`, `Sonara-Native-v4.0.3.apk`, `Sonara-Stream-v0.6.7-Android.apk`), re-verify `apksigner verify` and compute exact SHA-256 digests.
4. Update `D:\software\myst\sonara-rune\README.md` with release download links + SHA-256 verification guidance, commit `.specify/`, `specs/`, and `README.md`, and `git push origin main`.
5. Run `gh release create v5.0.0` uploading the 3 binaries, then run `gh release view v5.0.0 -R rayyanbobs-art/sonara-rune` and verify all 3 asset sizes match the local SHA-256 staging files identically.
