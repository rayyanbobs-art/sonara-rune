use rune::{El, FileDialogOptions, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, TextInput};

use crate::icons;
use crate::model::{SongSortField, SongSourceFilter};
use crate::services::library::import_m3u;
use crate::state::{SonaraApp, ToastTone};
use crate::theme::SonaraTheme;
use crate::ui::common::{empty_state, pill_chip, section_heading, tnum, track_row};

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let items = s.filtered_sorted_library();
    let count = items.len();

    let header = col()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(section_heading("All Songs", th).grow(1.0).shrink())
                .child(
                    text(format!("{count} tracks"))
                        .font(tnum(th.kit.ty.small_medium))
                        .color(th.kit.c.text_muted),
                )
                .child(
                    Button::new("Scan folder")
                        .icon(&icons::FOLDER)
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press_tx(|_app: &mut SonaraApp, tx| {
                            tx.open_folder(
                                FileDialogOptions {
                                    title: "Choose local music folder".into(),
                                    ..Default::default()
                                },
                                |app: &mut SonaraApp, res, _| {
                                    if let Ok(Some(path)) = res {
                                        app.add_local_folder(path);
                                    }
                                },
                            );
                        })
                        .build(&th.kit),
                )
                .child(
                    Button::new("Import M3U")
                        .icon(&icons::LIST_PLUS)
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press_tx(|_app: &mut SonaraApp, tx| {
                            tx.open_file(
                                FileDialogOptions {
                                    title: "Import M3U Playlist".into(),
                                    ..Default::default()
                                }
                                .filter("M3U Playlists", &["m3u", "m3u8"]),
                                |app: &mut SonaraApp, res, _| {
                                    if let Ok(Some(path)) = res {
                                        match import_m3u(&path) {
                                            Ok((name, tracks)) => {
                                                let n = tracks.len();
                                                for t in &tracks {
                                                    app.upsert_library_track(t.clone(), false);
                                                }
                                                app.create_playlist(name, None);
                                                if let Some(pl_id) = app.selected_playlist_id.clone() {
                                                    for t in tracks {
                                                        app.add_track_to_playlist(&pl_id, t);
                                                    }
                                                }
                                                app.push_toast(
                                                    format!("Imported {n} M3U track(s)"),
                                                    ToastTone::Success,
                                                );
                                            }
                                            Err(err) => app.push_toast(err, ToastTone::Error),
                                        }
                                    }
                                },
                            );
                        })
                        .build(&th.kit),
                )
                .child(
                    Button::new(if s.scanning_local { "Scanning..." } else { "Rescan" })
                        .icon(&icons::REFRESH)
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .disabled(s.scanning_local)
                        .on_press(|app: &mut SonaraApp| {
                            app.trigger_local_scan(true);
                        })
                        .build(&th.kit),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(
                    TextInput::new(&s.songs_filter)
                        .placeholder("Filter library by title or artist")
                        .label("Filter songs")
                        .leading_icon(&icons::SEARCH)
                        .clear_button()
                        .width(Some(280.0))
                        .on_edit(|app: &mut SonaraApp| &mut app.songs_filter)
                        .build(&th.kit)
                        .key("songs-filter"),
                )
                .child(source_chip("All", SongSourceFilter::All, s.songs_source_filter, th))
                .child(source_chip("Local", SongSourceFilter::Local, s.songs_source_filter, th))
                .child(source_chip("Stream", SongSourceFilter::YouTube, s.songs_source_filter, th))
                .child(el().w(8.0))
                .child(sort_chip("Added", SongSortField::Added, s, th))
                .child(sort_chip("Title", SongSortField::Title, s, th))
                .child(sort_chip("Artist", SongSortField::Artist, s, th))
                .child(sort_chip("Duration", SongSortField::Duration, s, th)),
        );

    let list_body = if items.is_empty() {
        col().px(24.0).py(12.0).child(empty_state(
            th,
            &icons::MUSIC,
            "No tracks match your view",
            "Drop audio files onto the window, scan a music folder, or play streams from Search.",
            None,
        ))
    } else {
        let items_keys = items.clone();
        let items_render = items;
        let list = col()
            .key("songs-virtual-list")
            .w_full()
            .px(12.0)
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                54.0,
                move |_app: &SonaraApp, i| {
                    items_keys
                        .get(i)
                        .map(|t| std::borrow::Cow::Owned(t.id.clone()))
                        .unwrap_or_else(|| std::borrow::Cow::Owned(format!("lib-{i}")))
                },
                move |app: &SonaraApp, i| {
                    if let Some(t) = items_render.get(i) {
                        let t_th = app.theme();
                        track_row(app, &t_th, t, &items_render, Some(i), "lib")
                    } else {
                        el().h(0.0)
                    }
                },
            );
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list)
    };

    col()
        .key("screen-songs")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(list_body)
}

fn source_chip(
    label: &str,
    target: SongSourceFilter,
    current: SongSourceFilter,
    th: &SonaraTheme,
) -> El {
    pill_chip(label, current == target, th)
        .key(format!("src-{label}"))
        .on_press(move |app: &mut SonaraApp| {
            app.songs_source_filter = target;
        })
}

fn sort_chip(label: &str, field: SongSortField, s: &SonaraApp, th: &SonaraTheme) -> El {
    let active = s.songs_sort == field;
    let display = if active {
        format!("{label} {}", if s.songs_sort_desc { "↓" } else { "↑" })
    } else {
        label.to_string()
    };
    pill_chip(&display, active, th)
        .key(format!("sort-{label}"))
        .font(TextStyle { ..th.kit.ty.small_medium })
        .on_press(move |app: &mut SonaraApp| {
            if app.songs_sort == field {
                app.songs_sort_desc = !app.songs_sort_desc;
            } else {
                app.songs_sort = field;
                app.songs_sort_desc = matches!(field, SongSortField::Added);
            }
        })
}
