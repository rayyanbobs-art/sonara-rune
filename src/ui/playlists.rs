use rune::{El, FileDialogOptions, ScrollSpec, TextEdit, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant};

use crate::icons;
use crate::model::{ActiveModal, NavigationTab, Track};
use crate::state::{SonaraApp, ToastTone};
use crate::theme::SonaraTheme;
use crate::ui::common::{artwork_box, empty_state, section_heading, tnum, track_row};

pub fn view_favorites(s: &SonaraApp, th: &SonaraTheme) -> El {
    let liked: Vec<Track> = s
        .library
        .iter()
        .filter(|t| s.favorites.contains(&t.id))
        .cloned()
        .collect();
    let count = liked.len();

    let mut header = row()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .center_y()
        .child(section_heading("Liked Songs", th).grow(1.0).shrink())
        .child(
            text(format!("{count} tracks"))
                .font(tnum(th.kit.ty.small_medium))
                .color(th.kit.c.text_muted),
        );

    if let Some(first) = liked.first().cloned() {
        let all = liked.clone();
        header = header.child(
            Button::new("Play all")
                .icon(&icons::PLAY)
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut SonaraApp| {
                    app.play_track(first.clone(), Some(all.clone()));
                })
                .build(&th.kit),
        );
    }

    let body = if liked.is_empty() {
        col().px(24.0).py(12.0).child(empty_state(
            th,
            &icons::HEART,
            "No liked songs yet",
            "Use the heart icon on any track or sync your YouTube Music Liked playlist in Settings.",
            Some(
                Button::new("Browse catalog")
                    .icon(&icons::SEARCH)
                    .variant(ButtonVariant::Neutral)
                    .on_press(|app: &mut SonaraApp| {
                        app.tab = NavigationTab::Search;
                    })
                    .build(&th.kit),
            ),
        ))
    } else {
        col()
            .w_full()
            .px(12.0)
            .gap(2.0)
            .children(
                liked
                    .iter()
                    .enumerate()
                    .map(|(i, t)| track_row(s, th, t, &liked, Some(i), "fav")),
            )
    };

    col()
        .key("screen-favorites")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body)
                .child(el().h(16.0)),
        )
}

pub fn view_playlists(s: &SonaraApp, th: &SonaraTheme) -> El {
    if let Some(pl_id) = &s.selected_playlist_id {
        if let Some(pl) = s.playlists.iter().find(|p| &p.id == pl_id).cloned() {
            return view_playlist_detail(s, th, &pl);
        }
    }

    let header = row()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(8.0)
        .center_y()
        .child(section_heading("Playlists", th).grow(1.0).shrink())
        .child(
            Button::new("Sync YouTube")
                .icon(&icons::RADIO)
                .variant(ButtonVariant::Neutral)
                .on_press(|app: &mut SonaraApp| {
                    app.modal_input = TextEdit::default();
                    app.modal = ActiveModal::SyncYoutube;
                })
                .build(&th.kit),
        )
        .child(
            Button::new("Import Spotify")
                .icon(&icons::EXTERNAL)
                .variant(ButtonVariant::Neutral)
                .on_press(|app: &mut SonaraApp| {
                    app.modal_input = TextEdit::default();
                    app.modal = ActiveModal::ImportSpotify;
                })
                .build(&th.kit),
        )
        .child(
            Button::new("New playlist")
                .icon(&icons::PLUS)
                .variant(ButtonVariant::Contrast)
                .on_press(|app: &mut SonaraApp| {
                    app.modal_input = TextEdit::default();
                    app.modal = ActiveModal::CreatePlaylist;
                })
                .build(&th.kit),
        );

    let body = if s.playlists.is_empty() {
        col().px(24.0).py(12.0).child(empty_state(
            th,
            &icons::LIST_MUSIC,
            "No playlists created",
            "Create a collection manually or import playlists directly from YouTube Music or Spotify.",
            None,
        ))
    } else {
        row()
            .w_full()
            .px(24.0)
            .gap(14.0)
            .flex_wrap()
            .children(s.playlists.iter().map(|pl| {
                let id_open = pl.id.clone();
                let count = pl.track_ids.len();
                let cover = pl.cover_url.as_deref().or_else(|| {
                    pl.track_ids
                        .first()
                        .and_then(|tid| s.library.iter().find(|t| &t.id == tid))
                        .and_then(|t| t.artwork_url.as_deref())
                });
                col()
                    .key(format!("pl-card-{}", pl.id))
                    .role("button")
                    .label(pl.name.clone())
                    .w(188.0)
                    .padding(12.0)
                    .gap(10.0)
                    .radius(12.0)
                    .fill(th.bg_surface)
                    .border(0.5, th.hairline)
                    .hover_fill(th.bg_elevated)
                    .on_press(move |app: &mut SonaraApp| {
                        app.selected_playlist_id = Some(id_open.clone());
                    })
                    .child(artwork_box(s, th, cover, 164.0, 8.0, None, None))
                    .child(
                        col()
                            .gap(2.0)
                            .child(
                                text(pl.name.clone())
                                    .font(TextStyle {
                                        size: 14.0,
                                        weight: 600.0,
                                        line_height: 18.0,
                                        ..th.kit.ty.body_medium
                                    })
                                    .color(th.kit.c.text_base)
                                    .truncate()
                                    .w_full(),
                            )
                            .child(
                                text(format!("{count} tracks"))
                                    .font(tnum(th.kit.ty.small))
                                    .color(th.kit.c.text_muted),
                            ),
                    )
            }))
    };

    col()
        .key("screen-playlists")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body)
                .child(el().h(16.0)),
        )
}

fn view_playlist_detail(
    s: &SonaraApp,
    th: &SonaraTheme,
    pl: &crate::model::Playlist,
) -> El {
    let tracks: Vec<Track> = pl
        .track_ids
        .iter()
        .filter_map(|id| s.library.iter().find(|t| &t.id == id).cloned())
        .collect();
    let pl_id_export = pl.id.clone();
    let pl_name_export = pl.name.clone();
    let pl_id_del = pl.id.clone();

    let mut header = row()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .center_y()
        .child(
            IconButton::new(&icons::CHEVRON_LEFT)
                .variant(IconButtonVariant::Neutral)
                .label("Back to playlists")
                .on_press(|app: &mut SonaraApp| {
                    app.selected_playlist_id = None;
                })
                .build(&th.kit),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(section_heading(&pl.name, th))
                .child(
                    text(format!("{} tracks", tracks.len()))
                        .font(tnum(th.kit.ty.small))
                        .color(th.kit.c.text_muted),
                ),
        )
        .child(
            Button::new("Export M3U")
                .icon(&icons::DOWNLOAD)
                .variant(ButtonVariant::Neutral)
                .on_press_tx(move |_app: &mut SonaraApp, tx| {
                    let pid = pl_id_export.clone();
                    tx.save_file(
                        FileDialogOptions {
                            title: "Export Playlist M3U".into(),
                            file_name: Some(format!("{pl_name_export}.m3u")),
                            ..Default::default()
                        }
                        .filter("M3U Playlist", &["m3u"]),
                        move |app: &mut SonaraApp, res, _| {
                            if let Ok(Some(path)) = res {
                                app.export_playlist_m3u(&pid, path);
                            }
                        },
                    );
                })
                .build(&th.kit),
        )
        .child(
            Button::new("Delete")
                .icon(&icons::TRASH)
                .variant(ButtonVariant::Danger)
                .on_press(move |app: &mut SonaraApp| {
                    app.playlists.retain(|p| p.id != pl_id_del);
                    app.selected_playlist_id = None;
                    app.push_toast("Playlist removed", ToastTone::Info);
                    app.mark_dirty();
                })
                .build(&th.kit),
        );

    if let Some(first) = tracks.first().cloned() {
        let all = tracks.clone();
        header = header.child(
            Button::new("Play")
                .icon(&icons::PLAY)
                .variant(ButtonVariant::Contrast)
                .on_press(move |app: &mut SonaraApp| {
                    app.play_track(first.clone(), Some(all.clone()));
                })
                .build(&th.kit),
        );
    }

    let list = if tracks.is_empty() {
        col().px(24.0).py(12.0).child(empty_state(
            th,
            &icons::LIST_MUSIC,
            "Empty playlist",
            "Add tracks from Home, Search, or All Songs using the + button on any track.",
            None,
        ))
    } else {
        col()
            .w_full()
            .px(12.0)
            .gap(2.0)
            .children(
                tracks
                    .iter()
                    .enumerate()
                    .map(|(i, t)| track_row(s, th, t, &tracks, Some(i), "pld")),
            )
    };

    col()
        .key(format!("screen-pl-{}", pl.id))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list)
                .child(el().h(16.0)),
        )
}
