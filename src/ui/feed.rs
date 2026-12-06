use rune::{El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::icons;
use crate::model::{NavigationTab, format_time};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{artwork_box, empty_state, section_heading, track_card};

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let mut root = col()
        .key("screen-feed")
        .w_full()
        .gap(24.0)
        .padding(24.0);

    // Compact featured focus strip derived from current queue or top trending track.
    if let Some(hero) = s
        .current_track()
        .or_else(|| s.feed_trending.first())
        .or_else(|| s.library.first())
    {
        let h_play = hero.clone();
        let h_ctx = if !s.feed_trending.is_empty() {
            s.feed_trending.clone()
        } else {
            s.library.clone()
        };
        let is_active = s.current_track().is_some_and(|c| c.id == hero.id);
        let is_playing = is_active && s.audio.is_playing();
        let liked = s.favorites.contains(&hero.id);
        let h_like = hero.clone();

        root = root.child(
            row()
                .key("feed-focus-card")
                .w_full()
                .padding(16.0)
                .gap(16.0)
                .center_y()
                .flex_wrap()
                .radius(14.0)
                .fill(th.bg_surface)
                .border(0.5, th.hairline)
                .child(artwork_box(
                    s,
                    th,
                    hero.artwork_url.as_deref(),
                    88.0,
                    10.0,
                    None,
                    Some(hero),
                ))
                .child(
                    col()
                        .min_w(180.0)
                        .grow(1.0)
                        .shrink()
                        .gap(4.0)
                        .child(
                            text(if is_active { "Up on deck" } else { "Listen now" })
                                .font(TextStyle {
                                    size: 11.0,
                                    weight: 600.0,
                                    line_height: 15.0,
                                    ..th.kit.ty.small_medium
                                })
                                .color(th.accent),
                        )
                        .child(
                            text(hero.title.clone())
                                .font(TextStyle {
                                    size: 20.0,
                                    weight: 600.0,
                                    line_height: 26.0,
                                    ..th.kit.ty.body_medium
                                })
                                .color(th.kit.c.text_base)
                                .truncate()
                                .w_full(),
                        )
                        .child(
                            text(format!(
                                "{}  ·  {}",
                                hero.artist,
                                format_time(hero.duration_secs)
                            ))
                            .font(crate::ui::common::tnum(TextStyle {
                                size: 13.0,
                                weight: 400.0,
                                line_height: 18.0,
                                ..th.kit.ty.body
                            }))
                            .color(th.kit.c.text_muted)
                            .truncate()
                            .w_full(),
                        ),
                )
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(
                            Button::new(if is_playing { "Pause" } else if is_active { "Resume" } else { "Play" })
                                .icon(if is_playing { &icons::PAUSE } else { &icons::PLAY })
                                .variant(ButtonVariant::Contrast)
                                .control_size(ControlSize::Large)
                                .on_press(move |app: &mut SonaraApp| {
                                    if is_active {
                                        app.toggle_play_pause();
                                    } else {
                                        app.play_track(h_play.clone(), Some(h_ctx.clone()));
                                    }
                                })
                                .build(&th.kit),
                        )
                        .child(
                            Button::new(if liked { "Saved" } else { "Save" })
                                .icon(if liked { &icons::HEART_FILLED } else { &icons::HEART })
                                .variant(ButtonVariant::Neutral)
                                .control_size(ControlSize::Large)
                                .on_press(move |app: &mut SonaraApp| {
                                    app.toggle_favorite(&h_like);
                                })
                                .build(&th.kit),
                        ),
                ),
        );
    }

    if s.feed_offline && s.feed_trending.is_empty() {
        root = root.child(
            row()
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .center_y()
                .radius(10.0)
                .fill(th.bg_surface)
                .border(0.5, th.hairline)
                .child(
                    text("Network unavailable. Playing from local files and cached library.")
                        .font(th.kit.ty.body)
                        .color(th.kit.c.text_muted)
                        .grow(1.0)
                        .shrink(),
                )
                .child(
                    Button::new("Retry feed")
                        .icon(&icons::REFRESH)
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut SonaraApp| {
                            app.spawn_feed_load();
                        })
                        .build(&th.kit),
                ),
        );
    }

    if !s.feed_trending.is_empty() {
        root = root.child(card_section(
            s,
            th,
            "Trending",
            "feed-trend",
            &s.feed_trending,
        ));
    } else if s.feed_loading {
        root = root.child(
            row()
                .padding(16.0)
                .radius(12.0)
                .fill(th.bg_surface)
                .border(0.5, th.hairline)
                .child(
                    text("Loading curated streams...")
                        .font(th.kit.ty.body)
                        .color(th.kit.c.text_muted),
                ),
        );
    }

    if !s.library.is_empty() {
        let recent: Vec<_> = s.library.iter().take(10).cloned().collect();
        root = root.child(card_section(
            s,
            th,
            "From your library",
            "feed-lib",
            &recent,
        ));
    }

    if !s.feed_chill.is_empty() {
        root = root.child(card_section(
            s,
            th,
            "Evening & Acoustic",
            "feed-chill",
            &s.feed_chill,
        ));
    }

    if !s.feed_focus.is_empty() {
        root = root.child(card_section(
            s,
            th,
            "Deep Focus",
            "feed-focus",
            &s.feed_focus,
        ));
    }

    if s.feed_trending.is_empty() && s.library.is_empty() && !s.feed_loading {
        root = root.child(empty_state(
            th,
            &icons::RADIO,
            "Start your session",
            "Search YouTube Music tracks or open Settings to add a local folder.",
            Some(
                Button::new("Open search")
                    .icon(&icons::SEARCH)
                    .variant(ButtonVariant::Contrast)
                    .on_press_tx(|app: &mut SonaraApp, tx| {
                        app.tab = NavigationTab::Search;
                        tx.focus("search-input", true);
                    })
                    .build(&th.kit),
            ),
        ));
    }

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(root)
        .child(el().h(20.0))
}

fn card_section(
    s: &SonaraApp,
    th: &SonaraTheme,
    title: &str,
    key_prefix: &str,
    tracks: &[crate::model::Track],
) -> El {
    let strip = row()
        .gap(12.0)
        .children(
            tracks
                .iter()
                .take(10)
                .map(|t| track_card(s, th, t, tracks, 168.0, key_prefix)),
        );

    col()
        .key(format!("section-{key_prefix}"))
        .w_full()
        .gap(12.0)
        .child(section_heading(title, th))
        .child(el().w_full().scroll_x().child(strip))
}
