use rune::{
    Color, Cx, Drag, El, Phase, TextStyle, Tx, col, el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Slider, WindowTitlebar};

use crate::icons;
use crate::model::{ActiveModal, NavigationTab, Playlist, RepeatMode, format_time};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::{
    common::{artwork_box, sub_label, tnum, toast_overlay},
    expanded, feed, modals, playlists, queue_drawer, search, settings, songs, stats,
};

pub fn root_view(s: &SonaraApp, cx: &mut Cx<SonaraApp>) -> El {
    let th = s.theme();

    if s.mini_mode {
        return mini_player_view(s, cx, &th);
    }

    let titlebar = WindowTitlebar::from_insets(cx.chrome_insets())
        .height(40.0)
        .fill(th.bg_sidebar)
        .leading(
            IconButton::new(&icons::DISC)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Toggle sidebar")
                .on_press(|app: &mut SonaraApp| {
                    app.sidebar_collapsed = !app.sidebar_collapsed;
                })
                .build(&th.kit),
        )
        .leading(
            row()
                .gap(6.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(th.accent))
                .child(
                    text("Sonara")
                        .font(TextStyle {
                            size: 13.0,
                            weight: 600.0,
                            line_height: 16.0,
                            ..th.kit.ty.body_medium
                        })
                        .color(th.kit.c.text_base),
                ),
        )
        .trailing(
            Button::new("Find  Ctrl+K")
                .icon(&icons::SEARCH)
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press_tx(|app: &mut SonaraApp, tx| {
                    app.tab = NavigationTab::Search;
                    app.expanded_player = false;
                    tx.focus("search-input", true);
                })
                .build(&th.kit),
        )
        .trailing(
            IconButton::new(&icons::KEYBOARD)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Keyboard shortcuts (?)")
                .on_press(|app: &mut SonaraApp| {
                    app.modal = ActiveModal::Shortcuts;
                })
                .build(&th.kit),
        )
        .trailing(
            IconButton::new(&icons::MINIMIZE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Switch to Mini Deck")
                .on_press_tx(|app: &mut SonaraApp, tx| {
                    app.mini_mode = true;
                    tx.resize_window((430.0, 214.0));
                })
                .build(&th.kit),
        )
        .build(&th.kit)
        .border_sides([0.0, 0.0, 0.5, 0.0], th.hairline);

    let main_body = if s.expanded_player && !s.queue.is_empty() {
        expanded::view(s, &th)
    } else {
        match s.tab {
            NavigationTab::Home => feed::view(s, &th),
            NavigationTab::Search => search::view(s, &th),
            NavigationTab::Songs => songs::view(s, &th),
            NavigationTab::Favorites => playlists::view_favorites(s, &th),
            NavigationTab::Playlists => playlists::view_playlists(s, &th),
            NavigationTab::Stats => stats::view(s, cx, &th),
            NavigationTab::Settings => settings::view(s, cx, &th),
        }
    };

    let mut center_row = row()
        .w_full()
        .grow(1.0)
        .min_h(0.0);

    if !s.sidebar_collapsed {
        center_row = center_row
            .child(sidebar_view(s, &th))
            .child(
                el().key("sidebar-resizer")
                    .w(4.0)
                    .h_full()
                    .center()
                    .on_drag(|app: &mut SonaraApp, d: &mut Drag, tx: &mut Tx| {
                        match d.phase {
                            Phase::Down => d.data = app.sidebar_w,
                            Phase::Move | Phase::Up if !d.cancelled() => {
                                tx.instant();
                                app.sidebar_w = (d.data + d.dx).clamp(184.0, 320.0);
                            }
                            _ => {}
                        }
                    })
                    .child(el().w(0.5).h_full().fill(th.hairline)),
            );
    }

    center_row = center_row.child(
        col()
            .key("main-stage")
            .grow(1.0)
            .shrink()
            .h_full()
            .min_h(0.0)
            .fill(th.bg_app)
            .child(main_body),
    );

    if s.queue_drawer_open {
        center_row = center_row.child(queue_drawer::view(s, &th));
    }

    col()
        .key("sonara-root")
        .w_full()
        .h_full()
        .fill(th.bg_app)
        .on_drop_files(|app: &mut SonaraApp, paths, _| {
            app.handle_dropped_paths(&paths);
        })
        .child(titlebar)
        .child(center_row)
        .child(player_bar_view(s, cx, &th))
        .child(toast_overlay(s, &th))
        .child(modals::view(s, &th))
}

fn sidebar_view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let browse = [
        (NavigationTab::Home, &icons::HOME),
        (NavigationTab::Search, &icons::SEARCH),
        (NavigationTab::Songs, &icons::MUSIC),
        (NavigationTab::Favorites, &icons::HEART),
        (NavigationTab::Playlists, &icons::LIST_MUSIC),
    ];
    let studio = [
        (NavigationTab::Stats, &icons::BAR_CHART),
        (NavigationTab::Settings, &icons::SETTINGS),
    ];

    let mut rail = col()
        .key("sidebar")
        .w(s.sidebar_w)
        .h_full()
        .min_h(0.0)
        .fill(th.bg_sidebar)
        .padding(12.0)
        .gap(16.0);

    let browse_col = col()
        .w_full()
        .gap(2.0)
        .child(sub_label("Browse", th).px(10.0).pb(4.0))
        .children(browse.into_iter().map(|(tab, ic)| sidebar_item(s, th, tab, ic)));

    let studio_col = col()
        .w_full()
        .gap(2.0)
        .child(sub_label("Studio", th).px(10.0).pb(4.0))
        .children(studio.into_iter().map(|(tab, ic)| sidebar_item(s, th, tab, ic)));

    let collections_col = col()
        .w_full()
        .gap(2.0)
        .grow(1.0)
        .min_h(0.0)
        .child(
            row()
                .w_full()
                .px(10.0)
                .pb(4.0)
                .center_y()
                .child(sub_label("Playlists", th).grow(1.0))
                .child(
                    IconButton::new(&icons::PLUS)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Small)
                        .label("Create playlist")
                        .on_press(|app: &mut SonaraApp| {
                            app.modal_input = rune::TextEdit::default();
                            app.modal = ActiveModal::CreatePlaylist;
                        })
                        .build(&th.kit),
                ),
        )
        .children(
            s.playlists
                .iter()
                .take(8)
                .map(|pl| playlist_sidebar_row(s, th, pl)),
        );

    let footer = col()
        .w_full()
        .pt(10.0)
        .gap(4.0)
        .border_sides([0.5, 0.0, 0.0, 0.0], th.hairline)
        .child(
            row()
                .w_full()
                .px(8.0)
                .gap(6.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(3.0).fill(th.accent))
                .child(
                    text(format!(
                        "{} Hz · {:.1} ms",
                        s.telemetry.sample_rate, s.telemetry.latency_ms
                    ))
                    .font(tnum(th.kit.ty.small))
                    .color(th.kit.c.text_muted)
                    .truncate(),
                ),
        );

    rail = rail
        .child(browse_col)
        .child(studio_col)
        .child(collections_col)
        .child(footer);

    rail
}

fn sidebar_item(
    s: &SonaraApp,
    th: &SonaraTheme,
    tab: NavigationTab,
    glyph: &'static rune::Icon,
) -> El {
    let active = !s.expanded_player && s.tab == tab;
    let count_hint = match tab {
        NavigationTab::Songs if !s.library.is_empty() => Some(s.library.len().to_string()),
        NavigationTab::Favorites if !s.favorites.is_empty() => Some(s.favorites.len().to_string()),
        _ => None,
    };

    let mut r = row()
        .key(tab.key())
        .role("button")
        .label(tab.label())
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .fill(if active { th.accent_soft } else { Color::TRANSPARENT })
        .hover_fill(if active { th.accent_soft } else { th.bg_elevated })
        .on_press(move |app: &mut SonaraApp| {
            app.tab = tab;
            app.expanded_player = false;
            if tab == NavigationTab::Playlists {
                app.selected_playlist_id = None;
            }
        })
        .child(
            icon(glyph, 16.0)
                .color(if active { th.accent } else { th.kit.c.text_muted })
                .a11y_hidden(),
        )
        .child(
            text(tab.label())
                .font(TextStyle {
                    size: 13.0,
                    weight: if active { 600.0 } else { 500.0 },
                    line_height: 17.0,
                    ..th.kit.ty.body_medium
                })
                .color(if active { th.kit.c.text_base } else { th.kit.c.text_muted })
                .grow(1.0)
                .shrink(),
        );

    if let Some(c) = count_hint {
        r = r.child(
            text(c)
                .font(tnum(th.kit.ty.small))
                .color(if active { th.accent } else { th.kit.c.text_faint }),
        );
    }
    r
}

fn playlist_sidebar_row(s: &SonaraApp, th: &SonaraTheme, pl: &Playlist) -> El {
    let active = !s.expanded_player
        && s.tab == NavigationTab::Playlists
        && s.selected_playlist_id.as_deref() == Some(&pl.id);
    let pid = pl.id.clone();

    row()
        .key(format!("sb-pl-{}", pl.id))
        .role("button")
        .label(pl.name.clone())
        .w_full()
        .h(30.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if active { th.accent_soft } else { Color::TRANSPARENT })
        .hover_fill(th.bg_elevated)
        .on_press(move |app: &mut SonaraApp| {
            app.tab = NavigationTab::Playlists;
            app.selected_playlist_id = Some(pid.clone());
            app.expanded_player = false;
        })
        .child(
            text(pl.name.clone())
                .font(th.kit.ty.small_medium)
                .color(if active { th.accent } else { th.kit.c.text_muted })
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .child(
            text(pl.track_ids.len().to_string())
                .font(tnum(th.kit.ty.small))
                .color(th.kit.c.text_faint),
        )
}

fn player_bar_view(s: &SonaraApp, cx: &Cx<SonaraApp>, th: &SonaraTheme) -> El {
    let cur = s.current_track();
    let is_playing = s.audio.is_playing();
    let dur = s
        .audio
        .duration_secs()
        .max(cur.map(|t| t.duration_secs).unwrap_or(0.0))
        .max(1.0);
    let pos = if s.scrubbing {
        s.scrub_preview_secs
    } else {
        s.audio.position_secs()
    };
    let frac = (pos / dur).clamp(0.0, 1.0) as f32;
    let scrub_w = cx
        .layout_size("scrub-slot")
        .map(|sz| (sz[0] - 96.0).clamp(140.0, 560.0))
        .unwrap_or(320.0);

    let left_track = if let Some(track) = cur {
        let liked = s.favorites.contains(&track.id);
        let t_like = track.clone();
        let art_match = (!s.expanded_player).then_some("active-art");
        let is_resolving = s.resolving_track_id.as_deref() == Some(&track.id);

        row()
            .w(276.0)
            .gap(12.0)
            .center_y()
            .child(
                row()
                    .role("button")
                    .label("Expand Now Playing")
                    .gap(10.0)
                    .center_y()
                    .grow(1.0)
                    .shrink()
                    .on_press(|app: &mut SonaraApp| {
                        app.expanded_player = !app.expanded_player;
                    })
                    .child(artwork_box(
                        s,
                        th,
                        track.artwork_url.as_deref(),
                        48.0,
                        8.0,
                        art_match,
                        Some(track),
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .gap(2.0)
                            .child(
                                text(track.title.clone())
                                    .font(TextStyle {
                                        size: 13.0,
                                        weight: 600.0,
                                        line_height: 17.0,
                                        ..th.kit.ty.body_medium
                                    })
                                    .color(th.kit.c.text_base)
                                    .truncate()
                                    .w_full(),
                            )
                            .child(
                                text(if is_resolving {
                                    "Resolving stream...".to_string()
                                } else {
                                    track.artist.clone()
                                })
                                .font(th.kit.ty.small)
                                .color(if is_resolving {
                                    th.accent
                                } else {
                                    th.kit.c.text_muted
                                })
                                .truncate()
                                .w_full(),
                            ),
                    ),
            )
            .child(
                IconButton::new(if liked { &icons::HEART_FILLED } else { &icons::HEART })
                    .variant(IconButtonVariant::GhostMuted)
                    .control_size(ControlSize::Regular)
                    .label(if liked { "Unlike track" } else { "Like track" })
                    .on_press(move |app: &mut SonaraApp| {
                        app.toggle_favorite(&t_like);
                    })
                    .build(&th.kit),
            )
    } else {
        row()
            .w(276.0)
            .gap(10.0)
            .center_y()
            .child(artwork_box(s, th, None, 48.0, 8.0, None, None))
            .child(
                col()
                    .gap(2.0)
                    .child(text("Ready").font(th.kit.ty.body_medium).color(th.kit.c.text_base))
                    .child(sub_label("Select a track or drop audio files", th)),
            )
    };

    let center_transport = col()
        .key("scrub-slot")
        .grow(1.0)
        .shrink()
        .center()
        .gap(6.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    IconButton::new(&icons::SHUFFLE)
                        .variant(if s.shuffle {
                            IconButtonVariant::Contrast
                        } else {
                            IconButtonVariant::GhostMuted
                        })
                        .control_size(ControlSize::Regular)
                        .label("Shuffle (S)")
                        .on_press(|app: &mut SonaraApp| app.toggle_shuffle())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(&icons::SKIP_BACK)
                        .variant(IconButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .label("Previous track")
                        .on_press(|app: &mut SonaraApp| app.prev_track())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(if is_playing { &icons::PAUSE } else { &icons::PLAY })
                        .variant(IconButtonVariant::Submit)
                        .control_size(ControlSize::ExtraLarge)
                        .label(if is_playing { "Pause" } else { "Play" })
                        .on_press(|app: &mut SonaraApp| app.toggle_play_pause())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(&icons::SKIP_FORWARD)
                        .variant(IconButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .label("Next track")
                        .on_press(|app: &mut SonaraApp| app.next_track())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(&icons::REPEAT)
                        .variant(if s.repeat != RepeatMode::Off {
                            IconButtonVariant::Contrast
                        } else {
                            IconButtonVariant::GhostMuted
                        })
                        .control_size(ControlSize::Regular)
                        .help(s.repeat.label())
                        .on_press(|app: &mut SonaraApp| app.cycle_repeat())
                        .build(&th.kit),
                ),
        )
        .child(
            row()
                .w_full()
                .center()
                .gap(8.0)
                .child(
                    text("0:00")
                        .font(tnum(th.kit.ty.small))
                        .color(th.kit.c.text_muted)
                        .live_text(&s.live_time_pos)
                        .w(42.0),
                )
                .child(
                    Slider::new("player-scrub", frac)
                        .range(0.0..=1.0)
                        .step(0.002)
                        .label("Seek position")
                        .hide_label()
                        .control_size(ControlSize::Small)
                        .width(scrub_w)
                        .disabled(cur.is_none())
                        .on_change(move |app: &mut SonaraApp, v, done| {
                            let target = (v as f64) * dur;
                            app.scrubbing = !done;
                            app.scrub_preview_secs = target;
                            app.live_time_pos.set(format_time(target));
                            if done {
                                app.audio.seek(target);
                            }
                        })
                        .build(&th.kit),
                )
                .child(
                    text("0:00")
                        .font(tnum(th.kit.ty.small))
                        .color(th.kit.c.text_muted)
                        .live_text(&s.live_time_dur)
                        .w(42.0),
                ),
        );

    let t_inspect = cur.cloned();
    let right_controls = row()
        .w(276.0)
        .gap(6.0)
        .center_y()
        .child(el().grow(1.0))
        .child(
            IconButton::new(&icons::INFO)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .disabled(t_inspect.is_none())
                .help("Audio Inspector (I)")
                .on_press(move |app: &mut SonaraApp| {
                    if let Some(t) = &t_inspect {
                        app.modal = ActiveModal::TrackInspector(t.clone());
                    }
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(&icons::QUOTE)
                .variant(if s.expanded_player {
                    IconButtonVariant::Contrast
                } else {
                    IconButtonVariant::GhostMuted
                })
                .control_size(ControlSize::Regular)
                .disabled(cur.is_none())
                .help("Lyrics & Stage (F / L)")
                .on_press(|app: &mut SonaraApp| {
                    app.expanded_player = !app.expanded_player;
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(&icons::LIST_MUSIC)
                .variant(if s.queue_drawer_open {
                    IconButtonVariant::Contrast
                } else {
                    IconButtonVariant::GhostMuted
                })
                .control_size(ControlSize::Regular)
                .help("Queue Drawer (Q)")
                .on_press(|app: &mut SonaraApp| {
                    app.queue_drawer_open = !app.queue_drawer_open;
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(if s.muted || s.volume <= 0.01 {
                &icons::VOLUME_X
            } else {
                &icons::VOLUME_2
            })
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Regular)
            .help("Mute (M)")
            .on_press(|app: &mut SonaraApp| app.toggle_mute())
            .build(&th.kit),
        )
        .child(
            Slider::new("player-vol", if s.muted { 0.0 } else { s.volume })
                .range(0.0..=1.0)
                .step(0.02)
                .label("Master Volume")
                .hide_label()
                .control_size(ControlSize::Small)
                .width(86.0)
                .on_change(|app: &mut SonaraApp, v, done| {
                    app.set_volume(v);
                    if done {
                        app.mark_dirty();
                    }
                })
                .build(&th.kit),
        );

    row()
        .key("player-bar")
        .w_full()
        .h(78.0)
        .px(16.0)
        .gap(16.0)
        .center_y()
        .fill(th.bg_bar)
        .border_sides([0.5, 0.0, 0.0, 0.0], th.hairline)
        .child(left_track)
        .child(center_transport)
        .child(right_controls)
}

fn mini_player_view(s: &SonaraApp, cx: &Cx<SonaraApp>, th: &SonaraTheme) -> El {
    let cur = s.current_track();
    let is_playing = s.audio.is_playing();
    let dur = s
        .audio
        .duration_secs()
        .max(cur.map(|t| t.duration_secs).unwrap_or(0.0))
        .max(1.0);
    let pos = s.audio.position_secs();
    let frac = (pos / dur).clamp(0.0, 1.0) as f32;

    let titlebar = WindowTitlebar::from_insets(cx.chrome_insets())
        .height(34.0)
        .fill(th.bg_sidebar)
        .leading(
            text("Sonara Mini")
                .font(th.kit.ty.small_medium)
                .color(th.kit.c.text_muted),
        )
        .trailing(
            Button::new("Expand")
                .icon(&icons::MAXIMIZE)
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press_tx(|app: &mut SonaraApp, tx| {
                    app.mini_mode = false;
                    tx.resize_window((1280.0, 800.0));
                })
                .build(&th.kit),
        )
        .build(&th.kit);

    let mini_scrub_w = cx
        .layout_size("mini-player")
        .map(|sz| (sz[0] - 116.0).clamp(160.0, 600.0))
        .unwrap_or(280.0);

    let deck = col()
        .w_full()
        .grow(1.0)
        .padding(14.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(artwork_box(
                    s,
                    th,
                    cur.and_then(|t| t.artwork_url.as_deref()),
                    52.0,
                    8.0,
                    None,
                    cur,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .gap(2.0)
                        .child(
                            text(cur.map(|t| t.title.clone()).unwrap_or_else(|| "Idle".into()))
                                .font(th.kit.ty.body_medium)
                                .color(th.kit.c.text_base)
                                .truncate()
                                .w_full(),
                        )
                        .child(
                            text(cur.map(|t| t.artist.clone()).unwrap_or_else(|| "Sonara Audio".into()))
                                .font(th.kit.ty.small)
                                .color(th.kit.c.text_muted)
                                .truncate()
                                .w_full(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text("0:00")
                        .font(tnum(th.kit.ty.small))
                        .color(th.kit.c.text_muted)
                        .live_text(&s.live_time_pos)
                        .w(36.0),
                )
                .child(
                    Slider::new("mini-scrub", frac)
                        .range(0.0..=1.0)
                        .width(mini_scrub_w)
                        .control_size(ControlSize::Small)
                        .hide_label()
                        .label("Seek")
                        .disabled(cur.is_none())
                        .on_change(move |app: &mut SonaraApp, v, done| {
                            if done {
                                app.audio.seek((v as f64) * dur);
                            }
                        })
                        .build(&th.kit),
                )
                .child(
                    text("0:00")
                        .font(tnum(th.kit.ty.small))
                        .color(th.kit.c.text_muted)
                        .live_text(&s.live_time_dur)
                        .w(36.0),
                ),
        )
        .child(
            row()
                .w_full()
                .center()
                .gap(12.0)
                .child(
                    IconButton::new(&icons::SKIP_BACK)
                        .variant(IconButtonVariant::Ghost)
                        .label("Previous")
                        .on_press(|app: &mut SonaraApp| app.prev_track())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(if is_playing { &icons::PAUSE } else { &icons::PLAY })
                        .variant(IconButtonVariant::Submit)
                        .control_size(ControlSize::Large)
                        .label("Play Pause")
                        .on_press(|app: &mut SonaraApp| app.toggle_play_pause())
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(&icons::SKIP_FORWARD)
                        .variant(IconButtonVariant::Ghost)
                        .label("Next")
                        .on_press(|app: &mut SonaraApp| app.next_track())
                        .build(&th.kit),
                ),
        );

    col()
        .key("mini-player")
        .w_full()
        .h_full()
        .fill(th.bg_app)
        .child(titlebar)
        .child(deck)
}
