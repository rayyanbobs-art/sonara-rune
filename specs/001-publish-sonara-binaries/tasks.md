# Tasks: Publish Sonara Rune EXE & Restored Android APKs

**Prerequisites**: [spec.md](./spec.md), [plan.md](./plan.md), [constitution.md](../../.specify/memory/constitution.md)

## Phase 1: Desktop Verification & Release Build
- [x] T001 Run `cargo test --release` in `D:\software\myst\sonara-rune` and confirm all unit/UI tests pass (`17 passed; 0 failed; 1 ignored`).
- [x] T002 Run `cargo build --release` in `D:\software\myst\sonara-rune` to produce fresh `target\release\sonara-rune.exe`.
- [x] T003 Smoke-test `target\release\sonara-rune.exe` GPU frame render (`EXIT=0 SNAP=True`, `0.276 ms` mean CPU frame).

## Phase 2: Stage & Verify Exact Binary Assets
- [x] T004 Stage `target\release\sonara-rune.exe` -> `SonaraRune.exe` (`39,148,032` bytes, SHA-256 verified).
- [x] T005 [P] Stage `D:\software\myst\sonara-native\app\build\outputs\apk\release\app-release.apk` -> `Sonara-Native-v4.0.3.apk` (`22,822,626` bytes, `apksigner verify` OK).
- [x] T006 [P] Stage `D:\software\myst\sonara-stream-v4\SonaraStream-Android-APK\SonaraStream-Android.apk` -> `Sonara-Stream-v0.6.7-Android.apk` (`48,306,705` bytes, `apksigner verify` OK).

## Phase 3: Documentation, Git Push & GitHub Release Publication
- [x] T007 Update `D:\software\myst\sonara-rune\README.md` with clean `## Downloads` table (strictly naming `Sonara Native`).
- [ ] T008 Stage and commit `.specify/`, `specs/`, and `README.md` to `main` and push `origin main`.
- [ ] T009 Create GitHub Release `v5.0.0` on `rayyanbobs-art/sonara-rune` uploading `SonaraRune.exe`, `Sonara-Native-v4.0.3.apk`, and `Sonara-Stream-v0.6.7-Android.apk`.
- [ ] T010 Verify published release assets via `gh api` against local sizes and checksums.
