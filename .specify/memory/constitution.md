# Sonara Stream Studio (Rune) Constitution

## Core Principles

### I. Native Performance & Honest Telemetry
Every shipped binary must compile cleanly with zero placeholder logic. Desktop builds use native Rust (`rune`, `cpal`/WASAPI, `symphonia`, `rustfft`) without WebView wrappers.

### II. Clean Git History & Binary Hygiene
Git history stores source code, build configs, documentation, and lightweight screenshots. Large binaries (`.exe`, `.apk`, installers) belong in GitHub Releases by default unless explicitly requested in-tree, and `*.exe` remains gitignored unless explicitly overridden.

### III. Spec-First & Verified Releases
Every repository change or binary publication follows `Specify -> Clarify -> Plan -> Tasks -> Implement`. No binary is published before verifying its exact version, source commit, file integrity, and runnable build/tests.

### IV. Secret & Credential Safety
Never commit `.env`, signing keystores, tokens, or API keys (`XAI_API_KEY`, `LASTFM_API_KEY`, `RELEASE_STORE_PASSWORD`, `gho_*`) into git commits or release notes.

## Development Workflow & Quality Gates
- Desktop verification: `cargo test` and `cargo build --release` in `D:\software\myst\sonara-rune`.
- GitHub verification: inspect `gh release view` / `git status` / `git ls-remote` after push.
- Maintain existing Android signing behavior (`release` APK built from source without stripping custom changes).

**Version**: 1.0.0 | **Ratified**: 2026-12-07 | **Last Amended**: 2026-12-07
