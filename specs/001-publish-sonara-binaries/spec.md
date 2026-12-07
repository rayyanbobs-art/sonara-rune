# Feature Specification: Publish Sonara Rune EXE & Restored Android / LastWave APKs

**Feature Branch**: `001-publish-sonara-binaries`
**Created**: 2026-12-07
**Status**: Clarified & Approved
**Input**: User request to recover missing Android (Sonara + LastWave fork) APKs and publish them alongside `SonaraRune.exe` into `rayyanbobs-art/sonara-rune`.

## Clarifications Resolved

- **CL-1 Publishing channel**: GitHub Releases on `rayyanbobs-art/sonara-rune` (no huge binary blobs bloated directly inside git history; keep `.gitignore` `*.exe` rule intact).
- **CL-2 Exact APK naming & scope**:
  - Publish the native Android build (`D:\software\myst\sonara-native\app\build\outputs\apk\release\app-release.apk`, `com.sonara.stream` `v4.0.3` / `versionCode 19`, `22,822,626` bytes) cleanly named **`Sonara-Native-v4.0.3.apk`** — strictly omitting any `"LastWave fork"` wording per user request.
  - Publish the earlier Capacitor Sonara Android APK (`D:\software\myst\sonara-stream-v4\SonaraStream-Android-APK\SonaraStream-Android.apk`, `com.sonara.stream` `v0.6.7` / `versionCode 6007`, `48,306,705` bytes) cleanly named **`Sonara-Stream-v0.6.7-Android.apk`**.
- **CL-3 Desktop EXE build**: Build a fresh `--release` binary directly from `D:\software\myst\sonara-rune` (`main` @ `c81f741`, v5.0.0 with Rune UI + Grok Smart Radio), verify via `cargo test --release`, and publish as **`SonaraRune.exe`**.

## Discovered Source & Binary Inventory

1. **Main Target Repository (`rayyanbobs-art/sonara-rune`)**:
   - Local checkout: `D:\software\myst\sonara-rune` (`main` @ `c81f741`, Rust v5.0.0 with Rune UI + Grok Smart Radio). Currently 0 GitHub Releases; only `target\debug\sonara-rune.exe` built locally.
   - Older Rune release EXE (`11/25` pre-Grok build): `E:\F_Drive\gptstuff\sonara-rune\sonara-rune.exe` (`36,627,968` bytes).
2. **LastWave Fork with Sonara Integrations (`D:\software\myst\sonara-native`)**:
   - Git commit `7e9c90a` ("complete rebuild of Sonara Stream on native Android (LastWave-Native clone)") through `a2be83b` (v4.0.3, `versionCode 19`, `applicationId = "com.sonara.stream"`).
   - Diff vs `D:\software\myst\LastWave-native`: 18 customized Android files (`AndroidManifest.xml`, `MusicPlayer.kt`, `MusicPlaybackService.kt`, `InnerTubeMusicApi.kt`, `SettingsScreen.kt`, `LoginScreen.kt`, `strings.xml`, etc.) plus Compose Desktop port.
   - Only pushed previously to private repo `rayyanbobs-art/sonara-stream` (hidden on Dec 6).
   - Built APK: `D:\software\myst\sonara-native\app\build\outputs\apk\release\app-release.apk` (`22,822,626` bytes, 2026-10-01).
3. **Legacy Capacitor Sonara Android (`D:\software\myst\sonara-stream-v4\SonaraStream-Android-APK\SonaraStream-Android.apk`)**:
   - Built APK: `48,306,705` bytes (also published on `rayyanbobs-art/sonara-v4-lab` tag `v0.6.7`).
4. **Upstream Unmodified LastWave Reference (`D:\software\myst\LastWave-native`)**:
   - Clone of `Clash-Projects/LastWave-native` (`4d92a71`), `com.lastwave.app` v4.0.0 (`22,822,522` bytes), zero source edits relative to upstream `origin/main`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Download Ready-to-Run Desktop & Mobile Builds from `sonara-rune` (Priority: P1)

Users visiting `https://github.com/rayyanbobs-art/sonara-rune` can immediately find and download both the Windows desktop binary (`SonaraRune.exe`) and the restored Android APK(s) without hunting through private or archived repos.

**Why this priority**: Solves the core missing-artifacts problem directly.

**Independent Test**: Verify assets exist at public GitHub URLs (`gh release view` / `git ls-tree`), non-zero file sizes match local SHA-256 hashes, and `SonaraRune.exe` runs `cargo test` cleanly.

### User Story 2 - Restore LastWave-Fork Android Code Visibility (Priority: P2)

Optionally preserve the modified `sonara-native` Android source alongside or linked from `sonara-rune` so future APK builds can be reproduced from public source.

## Requirements *(mandatory)*

- **FR-001**: System MUST identify and verify SHA-256 checksums of the exact Sonara Android, LastWave-fork Android, and `SonaraRune.exe` binaries.
- **FR-002**: System MUST verify desktop compilation and tests (`cargo test`, `cargo build --release`) before packaging `SonaraRune.exe`.
- **FR-003**: System MUST publish verified artifacts to `rayyanbobs-art/sonara-rune` via the user-selected channel (`Release assets`, `git repo commit`, or `both`) without leaking `.env` secrets or debug keystores.
