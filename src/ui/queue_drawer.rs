use rune::{El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant};

use crate::icons;
use crate::model::reorder_upcoming;
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{artwork_box, section_heading, sub_label, tnum};

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let header = row()
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 0.5, 0.0], th.hairline)
        .child(section_heading("Queue", th).grow(1.0).shrink())
        .child(
            Button::new("Save mix")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .disabled(s.queue.is_empty())
                .on_press(|app: &mut SonaraApp| {
                    app.save_queue_as_playlist();
                })
                .build(&th.kit),
        )
        .child(
            IconButton::new(&icons::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Small)
                .label("Close queue")
                .on_press(|app: &mut SonaraApp| {
                    app.queue_drawer_open = false;
                })
                .build(&th.kit),
        );

    let mut content = col().w_full().padding(12.0).gap(12.0);

    if let Some(cur) = s.current_track() {
        content = content
            .child(sub_label("Now playing", th).px(4.0))
            .child(
                row()
                    .key(format!("q-now-{}", cur.id))
                    .w_full()
                    .padding(10.0)
                    .gap(10.0)
                    .center_y()
                    .radius(10.0)
                    .fill(th.accent_soft)
                    .border(0.5, th.accent_border)
                    .child(artwork_box(
                        s,
                        th,
                        cur.artwork_url.as_deref(),
                        40.0,
                        6.0,
                        None,
                        Some(cur),
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .gap(2.0)
                            .child(
                                text(cur.title.clone())
                                    .font(th.kit.ty.body_medium)
                                    .color(th.accent)
                                    .truncate()
                                    .w_full(),
                            )
                            .child(
                                text(cur.artist.clone())
                                    .font(th.kit.ty.small)
                                    .color(th.kit.c.text_muted)
                                    .truncate()
                                    .w_full(),
                            ),
                    ),
            );
    }

    let upcoming: Vec<_> = if s.current_idx + 1 < s.queue.len() {
        s.queue[s.current_idx + 1..].iter().enumerate().collect()
    } else {
        Vec::new()
    };
    let up_count = upcoming.len();

    content = content.child(
        row()
            .w_full()
            .px(4.0)
            .center_y()
            .child(sub_label(&format!("Up next ({up_count})"), th).grow(1.0))
            .child(if s.auto_dj {
                text("Auto-DJ on")
                    .font(TextStyle {
                        size: 11.0,
                        weight: 500.0,
                        line_height: 15.0,
                        ..th.kit.ty.small
                    })
                    .color(th.accent)
            } else {
                el().h(0.0)
            }),
    );

    if upcoming.is_empty() {
        content = content.child(
            sub_label(
                if s.loading_radio {
                    "Curating similar upcoming tracks..."
                } else {
                    "No upcoming tracks queued."
                },
                th,
            )
            .px(4.0),
        );
    } else {
        for (offset, track) in upcoming {
            let abs_idx = s.current_idx + 1 + offset;
            let t_jump = track.clone();
            content = content.child(
                row()
                    .key(format!("q-up-{}-{offset}", track.id))
                    .w_full()
                    .padding(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(8.0)
                    .fill(th.bg_surface)
                    .hover_fill(th.bg_elevated)
                    .child(
                        text(format!("{:>2}", offset + 1))
                            .font(tnum(th.kit.ty.small))
                            .color(th.kit.c.text_faint)
                            .w(20.0),
                    )
                    .child(
                        col()
                            .role("button")
                            .label(format!("Play {}", track.title))
                            .grow(1.0)
                            .shrink()
                            .gap(1.0)
                            .on_press(move |app: &mut SonaraApp| {
                                let ctx = app.queue.clone();
                                app.play_track(t_jump.clone(), Some(ctx));
                            })
                            .child(
                                text(track.title.clone())
                                    .font(th.kit.ty.small_medium)
                                    .color(th.kit.c.text_base)
                                    .truncate()
                                    .w_full(),
                            )
                            .child(
                                text(track.artist.clone())
                                    .font(th.kit.ty.small)
                                    .color(th.kit.c.text_muted)
                                    .truncate()
                                    .w_full(),
                            ),
                    )
                    .child(
                        IconButton::new(&icons::CHEVRON_UP)
                            .variant(IconButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .disabled(offset == 0)
                            .label("Move up")
                            .on_press(move |app: &mut SonaraApp| {
                                if let Some(next) = reorder_upcoming(&app.queue, app.current_idx, offset, offset - 1) {
                                    app.queue = next;
                                }
                            })
                            .build(&th.kit),
                    )
                    .child(
                        IconButton::new(&icons::CHEVRON_DOWN)
                            .variant(IconButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .disabled(offset + 1 >= up_count)
                            .label("Move down")
                            .on_press(move |app: &mut SonaraApp| {
                                if let Some(next) = reorder_upcoming(&app.queue, app.current_idx, offset, offset + 1) {
                                    app.queue = next;
                                }
                            })
                            .build(&th.kit),
                    )
                    .child(
                        IconButton::new(&icons::CLOSE)
                            .variant(IconButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .label("Remove")
                            .on_press(move |app: &mut SonaraApp| {
                                app.remove_from_queue(abs_idx);
                            })
                            .build(&th.kit),
                    ),
            );
        }
    }

    col()
        .key("queue-drawer")
        .w(328.0)
        .h_full()
        .fill(th.bg_sidebar)
        .border_sides([0.0, 0.0, 0.0, 0.5], th.hairline)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(content)
                .child(el().h(16.0)),
        )
}
