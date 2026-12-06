use rune::{Color, El, LineCap, ScrollSpec, Shape, TextStyle, canvas, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, SegmentedControl};

use crate::icons;
use crate::model::{ActiveModal, ExpandedStageMode, Track, format_time};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{artwork_box, sub_label, tnum};
use crate::ui::stats::build_spectrum_canvas;

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let Some(track) = s.current_track().cloned() else {
        return el().w(0.0).h(0.0);
    };

    let liked = s.favorites.contains(&track.id);
    let t_like = track.clone();
    let t_info = track.clone();

    let top_bar = row()
        .w_full()
        .px(24.0)
        .py(14.0)
        .center_y()
        .border_sides([0.0, 0.0, 0.5, 0.0], th.hairline)
        .child(
            SegmentedControl::new(
                &["Artwork", "Vinyl Deck", "Spectrum"],
                Some(match s.stage_mode {
                    ExpandedStageMode::Artwork => 0,
                    ExpandedStageMode::Vinyl => 1,
                    ExpandedStageMode::Visualizer => 2,
                }),
            )
            .label("Stage mode")
            .fit()
            .on_pick(|app: &mut SonaraApp, idx, _| {
                app.stage_mode = match idx {
                    0 => ExpandedStageMode::Artwork,
                    1 => ExpandedStageMode::Vinyl,
                    _ => ExpandedStageMode::Visualizer,
                };
            })
            .build(&th.kit),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    IconButton::new(&icons::INFO)
                        .variant(IconButtonVariant::Neutral)
                        .help("Track & DSP Inspector")
                        .shortcut("i")
                        .on_press(move |app: &mut SonaraApp| {
                            app.modal = ActiveModal::TrackInspector(t_info.clone());
                        })
                        .build(&th.kit),
                )
                .child(
                    IconButton::new(if liked { &icons::HEART_FILLED } else { &icons::HEART })
                        .variant(IconButtonVariant::Neutral)
                        .label(if liked { "Unlike" } else { "Like" })
                        .on_press(move |app: &mut SonaraApp| {
                            app.toggle_favorite(&t_like);
                        })
                        .build(&th.kit),
                )
                .child(
                    Button::new("Minimize")
                        .icon(&icons::CHEVRON_DOWN)
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut SonaraApp| {
                            app.expanded_player = false;
                        })
                        .build(&th.kit),
                ),
        );

    let stage_visual = match s.stage_mode {
        ExpandedStageMode::Artwork => artwork_box(
            s,
            th,
            track.artwork_url.as_deref(),
            292.0,
            14.0,
            Some("active-art"),
            Some(&track),
        ),
        ExpandedStageMode::Vinyl => vinyl_deck(s, th, &track),
        ExpandedStageMode::Visualizer => visualizer_stage(s, th),
    };

    let mut cue_strip = row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .center()
        .child(
            Button::new("+ Mark cue")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(|app: &mut SonaraApp| app.add_cue_point())
                .build(&th.kit),
        );
    for cue in &s.cue_points {
        let jump_secs = cue.time_secs;
        cue_strip = cue_strip.child(
            Button::new(format!("{} {}", cue.label, format_time(jump_secs)))
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(move |app: &mut SonaraApp| {
                    app.audio.seek(jump_secs);
                })
                .build(&th.kit),
        );
    }

    let left_pane = col()
        .key("expanded-left")
        .w(360.0)
        .h_full()
        .padding(24.0)
        .gap(16.0)
        .center()
        .child(stage_visual)
        .child(
            col()
                .w_full()
                .center()
                .gap(4.0)
                .child(
                    text(track.title.clone())
                        .font(TextStyle {
                            size: 18.0,
                            weight: 600.0,
                            line_height: 24.0,
                            ..th.kit.ty.body_medium
                        })
                        .color(th.kit.c.text_base)
                        .truncate()
                        .max_w(320.0),
                )
                .child(
                    text(track.artist.clone())
                        .font(th.kit.ty.body)
                        .color(th.kit.c.text_muted)
                        .truncate()
                        .max_w(320.0),
                ),
        )
        .child(cue_strip);

    let right_pane = lyrics_pane(s, th);

    col()
        .key("expanded-stage")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(th.bg_app)
        .child(top_bar)
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(left_pane)
                .child(el().w(0.5).h_full().fill(th.hairline))
                .child(right_pane),
        )
}

fn vinyl_deck(s: &SonaraApp, th: &SonaraTheme, track: &Track) -> El {
    let size = 280.0_f32;
    let cx = size * 0.5;
    let cy = size * 0.5;

    let mut grooves = Shape::new();
    // Dark matte vinyl platter disc
    grooves = grooves.fill(circle_points(cx, cy, 138.0, 48), crate::theme::hex_color("#0c0c0f"));
    for radius in [132.0, 120.0, 108.0, 96.0, 84.0] {
        grooves = grooves.stroke_with(
            circle_points(cx, cy, radius, 40),
            true,
            0.75,
            LineCap::Round,
            crate::theme::srgba(255, 255, 255, 0.08),
        );
    }

    let art_pad = (size - 106.0) * 0.5;
    let spindle_pad = (size - 14.0) * 0.5;
    let disc = el()
        .size(size, size)
        .live_rotation(&s.live_vinyl_angle)
        .child(canvas(grooves).size(size, size).absolute(0.0, 0.0))
        .child(
            artwork_box(
                s,
                th,
                track.artwork_url.as_deref(),
                106.0,
                53.0,
                Some("active-art"),
                Some(track),
            )
            .absolute(art_pad, art_pad),
        )
        .child(
            el().size(14.0, 14.0)
                .radius(7.0)
                .fill(th.bg_elevated)
                .border(1.5, th.accent)
                .absolute(spindle_pad, spindle_pad),
        );

    // Precision machined tonearm pivot overlay in top-right corner
    let arm_color = th.kit.c.text_muted;
    let arm = Shape::new()
        .line([254.0, 26.0], [234.0, 118.0], 2.5, LineCap::Round, arm_color)
        .line([234.0, 118.0], [208.0, 146.0], 2.0, LineCap::Round, th.accent);

    el().size(size, size)
        .child(disc.absolute(0.0, 0.0))
        .child(canvas(arm).size(size, size).absolute(0.0, 0.0).a11y_hidden())
}

fn visualizer_stage(s: &SonaraApp, th: &SonaraTheme) -> El {
    let tel = &s.telemetry;
    let w = 316.0_f32;
    let h = 92.0_f32;
    let mut wave_pts = Vec::with_capacity(tel.waveform.len());
    for (i, &sample) in tel.waveform.iter().enumerate() {
        let x = (i as f32 / (tel.waveform.len() - 1).max(1) as f32) * w;
        let y = (h * 0.5) - sample.clamp(-1.0, 1.0) * (h * 0.40);
        wave_pts.push([x, y]);
    }
    let scope = Shape::new()
        .line([0.0, h * 0.5], [w, h * 0.5], 0.5, LineCap::Butt, th.hairline)
        .stroke(wave_pts, 1.75, th.accent);

    col()
        .w(316.0)
        .gap(12.0)
        .child(build_spectrum_canvas(&tel.spectrum, 316.0, 152.0, th))
        .child(
            canvas(scope)
                .size(w, h)
                .radius(8.0)
                .fill(th.bg_surface)
                .border(0.5, th.hairline),
        )
        .child(
            row()
                .w_full()
                .child(sub_label(
                    &format!("{} · {} Hz", tel.codec, tel.sample_rate),
                    th,
                ))
                .child(el().grow(1.0))
                .child(
                    text(format!("RMS {:.1} dB", tel.rms_db))
                        .font(tnum(th.kit.ty.small))
                        .color(th.accent),
                ),
        )
}

fn lyrics_pane(s: &SonaraApp, th: &SonaraTheme) -> El {
    let pos_adjusted = s.audio.position_secs() + s.lyrics_offset_secs;

    let offset_bar = row()
        .w_full()
        .px(24.0)
        .pt(16.0)
        .pb(8.0)
        .gap(8.0)
        .center_y()
        .child(
            text("Lyrics")
                .font(TextStyle {
                    size: 14.0,
                    weight: 600.0,
                    line_height: 18.0,
                    ..th.kit.ty.body_medium
                })
                .color(th.kit.c.text_base)
                .grow(1.0),
        )
        .child(
            text(format!("Offset {:+.1}s", s.lyrics_offset_secs))
                .font(tnum(th.kit.ty.small))
                .color(th.kit.c.text_muted),
        )
        .child(
            Button::new("-0.2s")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(|app: &mut SonaraApp| {
                    app.lyrics_offset_secs = (app.lyrics_offset_secs - 0.2).clamp(-10.0, 10.0);
                    app.mark_dirty();
                })
                .build(&th.kit),
        )
        .child(
            Button::new("+0.2s")
                .variant(ButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .on_press(|app: &mut SonaraApp| {
                    app.lyrics_offset_secs = (app.lyrics_offset_secs + 0.2).clamp(-10.0, 10.0);
                    app.mark_dirty();
                })
                .build(&th.kit),
        );

    let body = if s.lyrics_loading {
        col().padding(24.0).child(
            text("Loading synchronized lyrics...")
                .font(th.kit.ty.body)
                .color(th.kit.c.text_muted),
        )
    } else if let Some(lyr) = &s.lyrics {
        if !lyr.synced.is_empty() {
            let active_idx = lyr
                .synced
                .iter()
                .rposition(|line| line.time_secs <= pos_adjusted)
                .unwrap_or(0);
            let offset = s.lyrics_offset_secs;
            col()
                .w_full()
                .px(24.0)
                .py(12.0)
                .gap(8.0)
                .children(lyr.synced.iter().enumerate().map(|(i, line)| {
                    let is_cur = i == active_idx;
                    let seek_target = (line.time_secs - offset).max(0.0);
                    row()
                        .key(format!("lyr-{i}"))
                        .role("button")
                        .label(line.text.clone())
                        .w_full()
                        .px(12.0)
                        .py(8.0)
                        .gap(12.0)
                        .center_y()
                        .radius(8.0)
                        .fill(if is_cur { th.accent_soft } else { Color::TRANSPARENT })
                        .hover_fill(th.bg_surface)
                        .on_press(move |app: &mut SonaraApp| {
                            app.audio.seek(seek_target);
                        })
                        .child(
                            el().w(3.0)
                                .h(18.0)
                                .radius(1.5)
                                .fill(if is_cur { th.accent } else { Color::TRANSPARENT }),
                        )
                        .child(
                            text(line.text.clone())
                                .font(TextStyle {
                                    size: if is_cur { 17.0 } else { 15.0 },
                                    weight: if is_cur { 600.0 } else { 400.0 },
                                    line_height: 24.0,
                                    ..th.kit.ty.body
                                })
                                .color(if is_cur {
                                    th.kit.c.text_base
                                } else {
                                    th.kit.c.text_muted
                                })
                                .wrap()
                                .grow(1.0)
                                .shrink(),
                        )
                }))
        } else if let Some(plain) = &lyr.plain {
            col().w_full().px(24.0).py(12.0).child(
                text(plain.clone())
                    .font(TextStyle {
                        size: 14.0,
                        weight: 400.0,
                        line_height: 22.0,
                        ..th.kit.ty.body
                    })
                    .color(th.kit.c.text_base)
                    .wrap()
                    .w_full(),
            )
        } else {
            col().padding(24.0).child(sub_label(
                if lyr.instrumental {
                    "Instrumental recording."
                } else {
                    "No lyrics text returned."
                },
                th,
            ))
        }
    } else {
        col().padding(24.0).child(sub_label(
            s.lyrics_error
                .as_deref()
                .unwrap_or("No lyrics available for this track."),
            th,
        ))
    };

    col()
        .key("expanded-lyrics")
        .grow(1.0)
        .shrink()
        .h_full()
        .min_h(0.0)
        .child(offset_bar)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body)
                .child(el().h(24.0)),
        )
}

fn circle_points(cx: f32, cy: f32, r: f32, steps: usize) -> Vec<[f32; 2]> {
    (0..steps)
        .map(|i| {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            [cx + a.cos() * r, cy + a.sin() * r]
        })
        .collect()
}
