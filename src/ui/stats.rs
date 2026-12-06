use rune::{Cx, El, LineCap, ScrollSpec, Shape, TextStyle, canvas, col, el, row, text};

use crate::model::{EQ_PRESETS, format_duration_words};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{pill_chip, section_heading, sub_label, tnum};

pub fn view(s: &SonaraApp, cx: &Cx<SonaraApp>, th: &SonaraTheme) -> El {
    let tel = &s.telemetry;
    let total_local = s.library.iter().filter(|t| t.is_local()).count();
    let total_remote = s.library.len().saturating_sub(total_local);
    let spec_w = cx
        .layout_size("stats-spec-card")
        .map(|sz| (sz[0] - 32.0).clamp(320.0, 1100.0))
        .unwrap_or(720.0);

    let stat_grid = row()
        .w_full()
        .gap(12.0)
        .flex_wrap()
        .child(metric_tile(
            "Listening time",
            &format_duration_words(s.stats.total_listening_secs),
            "Measured this profile",
            th,
        ))
        .child(metric_tile(
            "Tracks played",
            &s.stats.tracks_played.to_string(),
            &format!("{} liked · {} playlists", s.favorites.len(), s.playlists.len()),
            th,
        ))
        .child(metric_tile(
            "Library size",
            &s.library.len().to_string(),
            &format!("{total_local} local · {total_remote} stream"),
            th,
        ))
        .child(metric_tile(
            "Audio output",
            &format!("{} Hz", tel.sample_rate),
            &format!("{} · {:.1} ms", tel.sample_format, tel.latency_ms),
            th,
        ));

    // Real-time 32-band FFT spectrum + DSP chain telemetry card (measured live from WASAPI buffer).
    let spectrum_card = col()
        .key("stats-spec-card")
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(
            row()
                .w_full()
                .center_y()
                .child(section_heading("Live audio engine telemetry", th).grow(1.0).shrink())
                .child(
                    text(format!(
                        "RMS {:>5.1} dBFS  ·  Peak {:>5.1} dBFS  ·  {} ({})",
                        tel.rms_db,
                        tel.peak_db,
                        tel.codec,
                        if tel.using_ffmpeg_pipe { "FFmpeg pipe" } else { "Symphonia" }
                    ))
                    .font(tnum(TextStyle {
                        size: 12.0,
                        weight: 500.0,
                        line_height: 16.0,
                        ..th.kit.ty.small_medium
                    }))
                    .color(th.kit.c.text_muted),
                ),
        )
        .child(build_spectrum_canvas(&tel.spectrum, spec_w, 128.0, th))
        .child(
            row()
                .w_full()
                .gap(16.0)
                .flex_wrap()
                .child(kv_item("Device", &tel.device_name, th))
                .child(kv_item("Buffer", &format!("{} frames ({:.1} ms)", tel.buffer_frames, tel.latency_ms), th))
                .child(kv_item("Spatializer", s.eq.spatial.label(), th))
                .child(kv_item("Speed", &format!("{:.2}x", s.eq.playback_speed), th)),
        );

    let eq_strip = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Quick mastering profiles", th))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .children(EQ_PRESETS.iter().map(|(name, _)| {
                    let active = s.eq.active_preset == *name;
                    let p_name = (*name).to_string();
                    pill_chip(name, active, th)
                        .key(format!("stats-eq-{name}"))
                        .on_press(move |app: &mut SonaraApp| {
                            app.apply_eq_preset(&p_name);
                        })
                })),
        );

    let artists_section = col()
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Most played artists", th))
        .child(if s.stats.artist_plays.is_empty() {
            sub_label("Play tracks to populate real artist play counts.", th)
        } else {
            let max_plays = s.stats.artist_plays.first().map(|(_, c)| *c).unwrap_or(1).max(1);
            col().w_full().gap(8.0).children(
                s.stats.artist_plays.iter().take(8).map(|(artist, count)| {
                    let pct = (*count as f32 / max_plays as f32).clamp(0.05, 1.0);
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(
                            text(artist.clone())
                                .font(th.kit.ty.body_medium)
                                .color(th.kit.c.text_base)
                                .w(180.0)
                                .truncate(),
                        )
                        .child(
                            el().grow(1.0)
                                .h(8.0)
                                .radius(4.0)
                                .fill(th.bg_elevated)
                                .child(
                                    el().w((pct * (spec_w - 280.0).max(200.0)).max(6.0))
                                        .h_full()
                                        .radius(4.0)
                                        .fill(th.accent),
                                ),
                        )
                        .child(
                            text(format!("{count} plays"))
                                .font(tnum(th.kit.ty.small))
                                .color(th.kit.c.text_muted)
                                .w(72.0),
                        )
                }),
            )
        });

    let root = col()
        .key("screen-stats")
        .w_full()
        .padding(24.0)
        .gap(20.0)
        .child(section_heading("Audio Lab & Telemetry", th))
        .child(stat_grid)
        .child(spectrum_card)
        .child(eq_strip)
        .child(artists_section);

    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(root)
        .child(el().h(20.0))
}

pub fn build_spectrum_canvas(bins: &[f32; 32], width: f32, height: f32, th: &SonaraTheme) -> El {
    let mut shape = Shape::new();
    let grid_color = th.hairline;
    for frac in [0.25_f32, 0.5, 0.75] {
        let y = height * frac;
        shape = shape.line([0.0, y], [width, y], 0.5, LineCap::Butt, grid_color);
    }

    let step = width / 32.0;
    let bar_w = (step - 5.0).max(4.0);
    let y1 = height - 6.0;
    for (i, &val) in bins.iter().enumerate() {
        let level = val.clamp(0.03, 1.0);
        let h = level * (height - 16.0);
        let x0 = i as f32 * step + 2.5;
        let x1 = x0 + bar_w;
        let y0 = y1 - h;
        let color = if i > 24 || level > 0.82 {
            th.accent
        } else {
            th.accent.alpha(0.76)
        };
        shape = shape.fill([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], color);
    }

    canvas(shape)
        .w(width)
        .h(height)
        .radius(8.0)
        .fill(th.bg_app)
        .border(0.5, th.hairline)
}

fn metric_tile(label: &str, value: &str, hint: &str, th: &SonaraTheme) -> El {
    col()
        .w(218.0)
        .padding(14.0)
        .gap(4.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(sub_label(label, th))
        .child(
            text(value.to_string())
                .font(tnum(TextStyle {
                    size: 20.0,
                    weight: 600.0,
                    line_height: 26.0,
                    ..th.kit.ty.body_medium
                }))
                .color(th.kit.c.text_base)
                .truncate(),
        )
        .child(
            text(hint.to_string())
                .font(tnum(th.kit.ty.small))
                .color(th.kit.c.text_muted)
                .truncate(),
        )
}

fn kv_item(k: &str, v: &str, th: &SonaraTheme) -> El {
    col()
        .gap(2.0)
        .min_w(140.0)
        .child(sub_label(k, th))
        .child(
            text(v.to_string())
                .font(tnum(th.kit.ty.body_medium))
                .color(th.kit.c.text_base)
                .truncate(),
        )
}
