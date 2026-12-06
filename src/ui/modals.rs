use rune::{Color, El, TextEdit, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, TextInput};

use crate::icons;
use crate::model::{ActiveModal, Track, format_time};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{pill_chip, tnum};

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let inner = match &s.modal {
        ActiveModal::None => return el().w(0.0).h(0.0),
        ActiveModal::CreatePlaylist => dialog_frame(
            th,
            "dlg-create-pl",
            "New playlist",
            Some("Create a named collection in your library"),
            TextInput::new(&s.modal_input)
                .placeholder("Playlist name")
                .label("Playlist name")
                .width(None)
                .on_edit(|app: &mut SonaraApp| &mut app.modal_input)
                .on_submit(|app: &mut SonaraApp, _| {
                    let name = app.modal_input.text.clone();
                    app.create_playlist(name, None);
                    app.modal = ActiveModal::None;
                })
                .build(&th.kit),
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                        .build(&th.kit),
                )
                .child(
                    Button::new("Create")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|app: &mut SonaraApp| {
                            let name = app.modal_input.text.clone();
                            app.create_playlist(name, None);
                            app.modal = ActiveModal::None;
                        })
                        .build(&th.kit),
                ),
        ),

        ActiveModal::AddToPlaylist(track) => add_to_playlist_dialog(s, th, track),
        ActiveModal::SyncYoutube => url_import_dialog(
            th,
            "dlg-sync-yt",
            "Sync YouTube Playlist",
            "Paste a YouTube or YouTube Music playlist URL (list=PL...)",
            "https://music.youtube.com/playlist?list=...",
            &s.modal_input,
            s.syncing_modal,
            "Import Playlist",
            |app: &mut SonaraApp| {
                let u = app.modal_input.text.clone();
                app.start_youtube_playlist_import(u);
            },
        ),
        ActiveModal::ImportSpotify => url_import_dialog(
            th,
            "dlg-import-sp",
            "Import Spotify Playlist",
            "Matches public Spotify playlist tracks automatically via YouTube Music",
            "https://open.spotify.com/playlist/...",
            &s.modal_input,
            s.syncing_modal,
            "Match & Import",
            |app: &mut SonaraApp| {
                let u = app.modal_input.text.clone();
                app.start_spotify_playlist_import(u);
            },
        ),
        ActiveModal::YouTubeAccount => youtube_account_dialog(s, th),
        ActiveModal::TrackInspector(track) => inspector_dialog(s, th, track),
        ActiveModal::Shortcuts => shortcuts_dialog(th),
    };

    el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.56))
        .center()
        .on_background_press(|app: &mut SonaraApp| {
            app.modal = ActiveModal::None;
        })
        .child(inner)
}

fn dialog_frame(
    th: &SonaraTheme,
    key: &str,
    title: &str,
    subtitle: Option<&str>,
    body: El,
    footer: El,
) -> El {
    let mut header = col().w_full().gap(4.0).child(
        row()
            .w_full()
            .center_y()
            .child(
                text(title)
                    .font(TextStyle {
                        size: 16.0,
                        weight: 600.0,
                        line_height: 22.0,
                        ..th.kit.ty.body_medium
                    })
                    .color(th.kit.c.text_base)
                    .grow(1.0)
                    .shrink(),
            )
            .child(
                IconButton::new(&icons::CLOSE)
                    .variant(IconButtonVariant::GhostMuted)
                    .control_size(ControlSize::Small)
                    .label("Close dialog")
                    .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                    .build(&th.kit),
            ),
    );
    if let Some(sub) = subtitle {
        header = header.child(
            text(sub)
                .font(th.kit.ty.small)
                .color(th.kit.c.text_muted)
                .wrap()
                .w_full(),
        );
    }

    col()
        .key(key)
        .role("dialog")
        .label(title)
        .w(468.0)
        .padding(20.0)
        .gap(16.0)
        .radius(14.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .on_background_press(|_: &mut SonaraApp| {})
        .child(header)
        .child(body)
        .child(footer)
}

fn add_to_playlist_dialog(s: &SonaraApp, th: &SonaraTheme, track: &Track) -> El {
    let mut list = col().w_full().gap(6.0);
    if s.playlists.is_empty() {
        list = list.child(
            text("No playlists yet. Enter a name below to create one with this track.")
                .font(th.kit.ty.small)
                .color(th.kit.c.text_muted)
                .wrap(),
        );
    } else {
        for pl in &s.playlists {
            let pid = pl.id.clone();
            let tr = track.clone();
            list = list.child(
                row()
                    .role("button")
                    .label(pl.name.clone())
                    .w_full()
                    .px(12.0)
                    .py(10.0)
                    .center_y()
                    .radius(8.0)
                    .fill(th.bg_app)
                    .hover_fill(th.bg_elevated)
                    .on_press(move |app: &mut SonaraApp| {
                        app.add_track_to_playlist(&pid, tr.clone());
                        app.modal = ActiveModal::None;
                    })
                    .child(text(pl.name.clone()).font(th.kit.ty.body_medium).color(th.kit.c.text_base).grow(1.0))
                    .child(
                        text(format!("{} tracks", pl.track_ids.len()))
                            .font(tnum(th.kit.ty.small))
                            .color(th.kit.c.text_muted),
                    ),
            );
        }
    }

    let t_new = track.clone();
    list = list.child(el().h(4.0)).child(
        row()
            .w_full()
            .gap(8.0)
            .child(
                TextInput::new(&s.modal_input)
                    .placeholder("Or create new playlist...")
                    .width(None)
                    .on_edit(|app: &mut SonaraApp| &mut app.modal_input)
                    .build(&th.kit)
                    .grow(1.0),
            )
            .child(
                Button::new("Create & Add")
                    .variant(ButtonVariant::Contrast)
                    .on_press(move |app: &mut SonaraApp| {
                        let name = app.modal_input.text.clone();
                        app.create_playlist(name, Some(t_new.clone()));
                        app.modal = ActiveModal::None;
                    })
                    .build(&th.kit),
            ),
    );

    dialog_frame(
        th,
        "dlg-add-pl",
        &format!("Add \"{}\"", track.title),
        None,
        list,
        row().w_full().child(el().grow(1.0)).child(
            Button::new("Close")
                .variant(ButtonVariant::Neutral)
                .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                .build(&th.kit),
        ),
    )
}

#[allow(clippy::too_many_arguments)]
fn url_import_dialog(
    th: &SonaraTheme,
    key: &str,
    title: &str,
    subtitle: &str,
    placeholder: &str,
    edit: &TextEdit,
    busy: bool,
    cta: &str,
    on_submit: fn(&mut SonaraApp),
) -> El {
    dialog_frame(
        th,
        key,
        title,
        Some(subtitle),
        TextInput::new(edit)
            .placeholder(placeholder)
            .width(None)
            .on_edit(|app: &mut SonaraApp| &mut app.modal_input)
            .on_submit(move |app: &mut SonaraApp, _| on_submit(app))
            .build(&th.kit),
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(
                Button::new("Cancel")
                    .variant(ButtonVariant::Ghost)
                    .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                    .build(&th.kit),
            )
            .child(
                Button::new(if busy { "Syncing..." } else { cta })
                    .variant(ButtonVariant::Contrast)
                    .disabled(busy)
                    .on_press(on_submit)
                    .build(&th.kit),
            ),
    )
}

fn youtube_account_dialog(s: &SonaraApp, th: &SonaraTheme) -> El {
    let browsers = row().w_full().gap(6.0).flex_wrap().children(
        ["auto", "edge", "chrome", "brave", "firefox"].iter().map(|b| {
            let active = s.browser_input.text.eq_ignore_ascii_case(b);
            let chosen = (*b).to_string();
            pill_chip(b, active, th).on_press(move |app: &mut SonaraApp| {
                app.browser_input = TextEdit::new(chosen.clone());
            })
        }),
    );

    dialog_frame(
        th,
        "dlg-yt-account",
        "YouTube Music Library Sync",
        Some("Choose the browser signed into YouTube Music to import Liked Songs cleanly:"),
        browsers,
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(
                Button::new("Close")
                    .variant(ButtonVariant::Ghost)
                    .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                    .build(&th.kit),
            )
            .child(
                Button::new(if s.syncing_modal { "Syncing..." } else { "Sync Liked Music" })
                    .variant(ButtonVariant::Contrast)
                    .disabled(s.syncing_modal)
                    .on_press(|app: &mut SonaraApp| {
                        let b = app.browser_input.text.clone();
                        app.start_youtube_cookie_sync(b);
                    })
                    .build(&th.kit),
            ),
    )
}

fn inspector_dialog(s: &SonaraApp, th: &SonaraTheme, track: &Track) -> El {
    let tel = &s.telemetry;
    let source_detail = track
        .local_path
        .clone()
        .or_else(|| track.video_id.as_ref().map(|v| format!("https://music.youtube.com/watch?v={v}")))
        .unwrap_or_else(|| "Unknown".into());

    let rows = col()
        .w_full()
        .gap(8.0)
        .child(kv("Title", &track.title, th))
        .child(kv("Artist", &track.artist, th))
        .child(kv("Duration", &format_time(track.duration_secs), th))
        .child(kv("Codec", &tel.codec, th))
        .child(kv(
            "WASAPI Output",
            &format!("{} ({} Hz · {}ch · {})", tel.device_name, tel.sample_rate, tel.channels, tel.sample_format),
            th,
        ))
        .child(kv("Buffer Latency", &format!("{} frames ({:.1} ms)", tel.buffer_frames, tel.latency_ms), th))
        .child(kv(
            "DSP Chain",
            &format!(
                "EQ {} · {} · Norm {}",
                if s.eq.enabled { "On" } else { "Bypass" },
                s.eq.spatial.label(),
                if s.eq.loudness_norm { "On" } else { "Off" }
            ),
            th,
        ))
        .child(kv("Source", &source_detail, th));

    let t_dl = track.clone();
    dialog_frame(
        th,
        "dlg-inspector",
        "Audio Signal Inspector",
        None,
        rows,
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(if !track.is_local() {
                Button::new("Download MP3")
                    .variant(ButtonVariant::Neutral)
                    .on_press(move |app: &mut SonaraApp| {
                        app.start_track_download(t_dl.clone());
                        app.modal = ActiveModal::None;
                    })
                    .build(&th.kit)
            } else {
                el().w(0.0)
            })
            .child(
                Button::new("Done")
                    .variant(ButtonVariant::Contrast)
                    .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                    .build(&th.kit),
            ),
    )
}

fn shortcuts_dialog(th: &SonaraTheme) -> El {
    let entries = [
        ("Space", "Play / Pause"),
        ("Left / Right", "Seek -5s / +5s"),
        ("Shift + Left / Right", "Previous / Next track"),
        ("Up / Down", "Volume +5% / -5%"),
        ("Ctrl+K or /", "Jump to Search"),
        ("F", "Toggle Expanded Now-Playing"),
        ("L", "Open Synced Lyrics"),
        ("Q", "Toggle Queue Drawer"),
        ("I", "Open Signal Inspector"),
        ("M / S / R", "Mute / Shuffle / Repeat"),
        ("Esc", "Close dialog or overlay"),
    ];
    let list = col().w_full().gap(6.0).children(entries.iter().map(|(k, desc)| {
        row()
            .w_full()
            .center_y()
            .child(
                text(*k)
                    .font(tnum(TextStyle {
                        size: 12.0,
                        weight: 600.0,
                        line_height: 16.0,
                        ..th.kit.ty.small_medium
                    }))
                    .color(th.accent)
                    .w(150.0),
            )
            .child(text(*desc).font(th.kit.ty.small).color(th.kit.c.text_base))
    }));

    dialog_frame(
        th,
        "dlg-shortcuts",
        "Keyboard Shortcuts",
        Some("Global hotkeys available whenever text inputs are unfocused"),
        list,
        row().w_full().child(el().grow(1.0)).child(
            Button::new("Close")
                .variant(ButtonVariant::Contrast)
                .on_press(|app: &mut SonaraApp| app.modal = ActiveModal::None)
                .build(&th.kit),
        ),
    )
}

fn kv(label: &str, val: &str, th: &SonaraTheme) -> El {
    row()
        .w_full()
        .gap(12.0)
        .child(
            text(label)
                .font(th.kit.ty.small_medium)
                .color(th.kit.c.text_muted)
                .w(110.0),
        )
        .child(
            text(val.to_string())
                .font(tnum(th.kit.ty.small))
                .color(th.kit.c.text_base)
                .wrap()
                .grow(1.0)
                .shrink(),
        )
}
