use rune::{
    Color, El, SurfaceFit, TextStyle, col, el, icon, row, text,
};
use rune_kit::{Badge, BadgeVariant, ControlSize, IconButton, IconButtonVariant};

use crate::icons;
use crate::model::{ActiveModal, Track, format_time};
use crate::state::{SonaraApp, ToastTone};
use crate::theme::SonaraTheme;

pub fn tnum(style: TextStyle) -> TextStyle {
    TextStyle {
        features: "'tnum' 1",
        ..style
    }
}

pub fn section_heading(title: &str, th: &SonaraTheme) -> El {
    text(title)
        .font(TextStyle {
            size: 16.0,
            weight: 600.0,
            line_height: 22.0,
            ..th.kit.ty.body_medium
        })
        .color(th.kit.c.text_base)
}

pub fn sub_label(label: &str, th: &SonaraTheme) -> El {
    text(label)
        .font(TextStyle {
            size: 12.0,
            weight: 500.0,
            line_height: 16.0,
            ..th.kit.ty.body_medium
        })
        .color(th.kit.c.text_muted)
}

pub fn artwork_box(
    s: &SonaraApp,
    th: &SonaraTheme,
    art_url: Option<&str>,
    size: f32,
    radius: f32,
    matched_key: Option<&str>,
    glyph_hint: Option<&Track>,
) -> El {
    let mut box_el = el()
        .size(size, size)
        .radius(radius)
        .clip_rounded(radius)
        .fill(th.bg_elevated)
        .border(0.5, th.hairline)
        .center();

    if let Some(mk) = matched_key {
        box_el = box_el.matched(mk);
    }

    if let Some(url) = art_url {
        if let Some(img) = s.loaded_images.get(url) {
            if img.is_ready() && img.error().is_none() {
                return box_el
                    .child(el().w_full().h_full().pixels_fit(img.pixels(), SurfaceFit::Fill));
            }
        }
    }

    let icon_size = (size * 0.36).clamp(14.0, 44.0);
    let _ = glyph_hint;
    box_el.child(
        icon(&icons::MUSIC, icon_size)
            .color(th.kit.c.text_faint)
            .a11y_hidden(),
    )
}

/// Tactile track card for Home Feed carousels/grids with nested radii and direct play trigger.
pub fn track_card(
    s: &SonaraApp,
    th: &SonaraTheme,
    track: &Track,
    context: &[Track],
    card_w: f32,
    key_prefix: &str,
) -> El {
    let is_active = s.current_track().is_some_and(|t| t.id == track.id);
    let is_playing = is_active && s.audio.is_playing();
    let art_size = card_w - 24.0;
    let t_play = track.clone();
    let ctx_play = context.to_vec();
    let t_hover = track.clone();
    let t_like = track.clone();
    let t_add = track.clone();
    let liked = s.favorites.contains(&track.id);

    col()
        .key(format!("{key_prefix}-card-{}", track.id))
        .role("button")
        .label(format!("Play {} by {}", track.title, track.artist))
        .w(card_w)
        .padding(12.0)
        .gap(10.0)
        .radius(12.0)
        .fill(if is_active { th.bg_elevated } else { th.bg_surface })
        .border(
            if is_active { 1.0 } else { 0.5 },
            if is_active { th.accent_border } else { th.hairline },
        )
        .hover_fill(th.bg_elevated)
        .on_hover(move |app: &mut SonaraApp| {
            app.prefetch_track(&t_hover);
        })
        .on_press(move |app: &mut SonaraApp| {
            app.play_track(t_play.clone(), Some(ctx_play.clone()));
        })
        .child(
            el().size(art_size, art_size)
                .child(artwork_box(
                    s,
                    th,
                    track.artwork_url.as_deref(),
                    art_size,
                    8.0,
                    None,
                    Some(track),
                ))
                .child(
                    el().pin(None, Some(8.0), Some(8.0), None)
                        .size(32.0, 32.0)
                        .radius(8.0)
                        .fill(if is_playing { th.accent } else { crate::theme::srgba(16, 16, 18, 0.86) })
                        .border(0.5, crate::theme::srgba(255, 255, 255, 0.14))
                        .center()
                        .child(
                            icon(
                                if is_playing { &icons::PAUSE } else { &icons::PLAY },
                                14.0,
                            )
                            .color(if is_playing { th.kit.c.text_contrast } else { Color::WHITE })
                            .a11y_hidden(),
                        ),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(2.0)
                .child(
                    text(track.title.clone())
                        .font(TextStyle {
                            size: 13.0,
                            weight: 500.0,
                            line_height: 18.0,
                            ..th.kit.ty.body_medium
                        })
                        .color(if is_active { th.accent } else { th.kit.c.text_base })
                        .truncate()
                        .w_full(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(track.artist.clone())
                                .font(TextStyle {
                                    size: 12.0,
                                    weight: 400.0,
                                    line_height: 16.0,
                                    ..th.kit.ty.small
                                })
                                .color(th.kit.c.text_muted)
                                .truncate()
                                .grow(1.0)
                                .shrink(),
                        )
                        .child(
                            IconButton::new(if liked { &icons::HEART_FILLED } else { &icons::HEART })
                                .variant(IconButtonVariant::GhostMuted)
                                .control_size(ControlSize::Small)
                                .label(if liked { "Unlike" } else { "Like" })
                                .on_press(move |app: &mut SonaraApp| {
                                    app.toggle_favorite(&t_like);
                                })
                                .build(&th.kit),
                        )
                        .child(
                            IconButton::new(&icons::LIST_PLUS)
                                .variant(IconButtonVariant::GhostMuted)
                                .control_size(ControlSize::Small)
                                .label("Add to playlist")
                                .on_press(move |app: &mut SonaraApp| {
                                    app.modal = ActiveModal::AddToPlaylist(t_add.clone());
                                })
                                .build(&th.kit),
                        ),
                ),
        )
}

/// High-density single-line track row for Search, All Songs, Favorites, and Playlist Details.
pub fn track_row(
    s: &SonaraApp,
    th: &SonaraTheme,
    track: &Track,
    context: &[Track],
    row_index: Option<usize>,
    key_prefix: &str,
) -> El {
    let is_active = s.current_track().is_some_and(|t| t.id == track.id);
    let is_playing = is_active && s.audio.is_playing();
    let liked = s.favorites.contains(&track.id);
    let t_play = track.clone();
    let ctx_play = context.to_vec();
    let t_hover = track.clone();
    let t_like = track.clone();
    let t_next = track.clone();
    let t_pl = track.clone();
    let t_dl = track.clone();

    let mut row_el = row()
        .key(format!("{key_prefix}-row-{}", track.id))
        .role("button")
        .label(format!("{} by {}", track.title, track.artist))
        .w_full()
        .h(52.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(8.0)
        .fill(if is_active { th.accent_soft } else { Color::TRANSPARENT })
        .hover_fill(if is_active { th.accent_soft } else { th.bg_elevated })
        .on_hover(move |app: &mut SonaraApp| {
            app.prefetch_track(&t_hover);
        })
        .on_press(move |app: &mut SonaraApp| {
            app.play_track(t_play.clone(), Some(ctx_play.clone()));
        });

    if let Some(num) = row_index {
        let num_el = if is_playing {
            el().w(24.0)
                .center()
                .child(icon(&icons::PLAY, 12.0).color(th.accent).a11y_hidden())
        } else {
            text(format!("{:>2}", num + 1))
                .font(tnum(TextStyle {
                    size: 12.0,
                    weight: 400.0,
                    line_height: 16.0,
                    ..th.kit.ty.small
                }))
                .color(if is_active { th.accent } else { th.kit.c.text_faint })
                .w(24.0)
        };
        row_el = row_el.child(num_el);
    }

    row_el = row_el
        .child(artwork_box(
            s,
            th,
            track.artwork_url.as_deref(),
            36.0,
            6.0,
            None,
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
                            weight: 500.0,
                            line_height: 17.0,
                            ..th.kit.ty.body_medium
                        })
                        .color(if is_active { th.accent } else { th.kit.c.text_base })
                        .truncate()
                        .w_full(),
                )
                .child(
                    text(track.artist.clone())
                        .font(TextStyle {
                            size: 12.0,
                            weight: 400.0,
                            line_height: 15.0,
                            ..th.kit.ty.small
                        })
                        .color(th.kit.c.text_muted)
                        .truncate()
                        .w_full(),
                ),
        )
        .child(
            Badge::new(if track.is_local() { "Local" } else { "Stream" })
                .variant(BadgeVariant::Subtle)
                .build(&th.kit),
        )
        .child(
            text(format_time(track.duration_secs))
                .font(tnum(TextStyle {
                    size: 12.0,
                    weight: 400.0,
                    line_height: 16.0,
                    ..th.kit.ty.small
                }))
                .color(th.kit.c.text_muted)
                .w(44.0),
        )
        .child(
            IconButton::new(if liked { &icons::HEART_FILLED } else { &icons::HEART })
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .label(if liked { "Remove from liked" } else { "Add to liked" })
                .on_press(move |app: &mut SonaraApp| {
                    app.toggle_favorite(&t_like);
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(&icons::LIST_PLUS)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Play next")
                .on_press(move |app: &mut SonaraApp| {
                    app.play_next_in_queue(t_next.clone());
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(&icons::PLUS)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Add to playlist")
                .on_press(move |app: &mut SonaraApp| {
                    app.modal = ActiveModal::AddToPlaylist(t_pl.clone());
                })
                .build(&th.kit),
        );

    if !track.is_local() {
        row_el = row_el.child(
            IconButton::new(&icons::DOWNLOAD)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .help("Save MP3 offline")
                .on_press(move |app: &mut SonaraApp| {
                    app.start_track_download(t_dl.clone());
                })
                .build(&th.kit),
        );
    } else {
        row_el = row_el.child(el().size(24.0, 24.0));
    }

    row_el
}

pub fn empty_state(
    th: &SonaraTheme,
    glyph: &'static rune::Icon,
    heading: &str,
    detail: &str,
    action: Option<El>,
) -> El {
    let mut box_el = col()
        .w_full()
        .py(48.0)
        .px(24.0)
        .gap(12.0)
        .center()
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(
            el().size(44.0, 44.0)
                .radius(10.0)
                .fill(th.bg_elevated)
                .center()
                .child(icon(glyph, 20.0).color(th.kit.c.text_muted).a11y_hidden()),
        )
        .child(
            text(heading)
                .font(TextStyle {
                    size: 15.0,
                    weight: 600.0,
                    line_height: 20.0,
                    ..th.kit.ty.body_medium
                })
                .color(th.kit.c.text_base),
        )
        .child(
            text(detail)
                .font(th.kit.ty.body)
                .color(th.kit.c.text_muted)
                .wrap()
                .max_w(420.0),
        );
    if let Some(btn) = action {
        box_el = box_el.child(el().h(4.0)).child(btn);
    }
    box_el
}

pub fn toast_overlay(s: &SonaraApp, th: &SonaraTheme) -> El {
    if s.toasts.is_empty() {
        return el().w(0.0).h(0.0);
    }
    let mut stack = col().gap(8.0).w(340.0);
    for toast in &s.toasts {
        let dot_color = match toast.tone {
            ToastTone::Success => crate::theme::hex_color("#22c55e"),
            ToastTone::Error => crate::theme::hex_color("#ef4444"),
            ToastTone::Info => th.accent,
        };
        let tid = toast.id;
        stack = stack.child(
            row()
                .key(format!("toast-{tid}"))
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(10.0)
                .center_y()
                .radius(10.0)
                .fill(th.bg_elevated)
                .border(0.5, th.hairline)
                .child(el().size(8.0, 8.0).radius(4.0).fill(dot_color).a11y_hidden())
                .child(
                    text(toast.message.clone())
                        .font(th.kit.ty.small_medium)
                        .color(th.kit.c.text_base)
                        .wrap()
                        .grow(1.0)
                        .shrink(),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Small)
                        .label("Dismiss")
                        .on_press(move |app: &mut SonaraApp| {
                            app.toasts.retain(|t| t.id != tid);
                        })
                        .build(&th.kit),
                ),
        );
    }
    el().pin(None, Some(92.0), Some(20.0), None).child(stack)
}

pub fn pill_chip(label: &str, active: bool, th: &SonaraTheme) -> El {
    row()
        .h(30.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .fill(if active { th.accent_soft } else { th.bg_surface })
        .border(
            if active { 1.0 } else { 0.5 },
            if active { th.accent_border } else { th.hairline },
        )
        .hover_fill(th.bg_elevated)
        .child(
            text(label)
                .font(TextStyle {
                    size: 12.0,
                    weight: if active { 600.0 } else { 500.0 },
                    line_height: 16.0,
                    ..th.kit.ty.small_medium
                })
                .color(if active { th.accent } else { th.kit.c.text_base }),
        )
}
