use rune::{El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, TextInput};

use crate::icons;
use crate::model::{CURATED_GENRES, Track, search_score};
use crate::state::SonaraApp;
use crate::theme::SonaraTheme;
use crate::ui::common::{empty_state, pill_chip, section_heading, tnum, track_row};

pub fn view(s: &SonaraApp, th: &SonaraTheme) -> El {
    let mut header = col()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .child(section_heading("Search", th))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    TextInput::new(&s.search_input)
                        .placeholder("Search songs, artists, remixes, or rough lyrics")
                        .label("Search catalog")
                        .leading_icon(&icons::SEARCH)
                        .clear_button()
                        .large()
                        .width(None)
                        .on_edit(|app: &mut SonaraApp| &mut app.search_input)
                        .on_change(|app: &mut SonaraApp, _| {
                            app.on_search_edit();
                        })
                        .on_submit(|app: &mut SonaraApp, _| {
                            let q = app.search_input.text.clone();
                            app.submit_search(q);
                        })
                        .build(&th.kit)
                        .key("search-input")
                        .grow(1.0)
                        .shrink(),
                )
                .child(
                    Button::new("Find")
                        .variant(ButtonVariant::Contrast)
                        .control_size(ControlSize::Large)
                        .on_press(|app: &mut SonaraApp| {
                            let q = app.search_input.text.clone();
                            app.submit_search(q);
                        })
                        .build(&th.kit),
                ),
        );

    if !s.search_suggestions.is_empty() && !s.search_input.text.trim().is_empty() {
        let chips = row()
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .children(s.search_suggestions.iter().map(|sug| {
                let q = sug.clone();
                pill_chip(sug, false, th)
                    .key(format!("sug-{sug}"))
                    .on_press(move |app: &mut SonaraApp| {
                        app.submit_search(q.clone());
                    })
            }));
        header = header.child(chips);
    }

    if let Some(corr) = &s.search_corrected {
        let q = corr.clone();
        header = header.child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text("Did you mean")
                        .font(th.kit.ty.small)
                        .color(th.kit.c.text_muted),
                )
                .child(
                    pill_chip(corr, true, th).on_press(move |app: &mut SonaraApp| {
                        app.submit_search(q.clone());
                    }),
                ),
        );
    }

    let q_trimmed = s.search_input.text.trim();
    if q_trimmed.is_empty() {
        let mut discovery = col().w_full().px(24.0).pb(24.0).gap(20.0);

        if !s.search_history.is_empty() {
            let hist_chips = row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .children(s.search_history.iter().map(|h| {
                    let q = h.clone();
                    pill_chip(h, false, th)
                        .key(format!("hist-{h}"))
                        .on_press(move |app: &mut SonaraApp| {
                            app.submit_search(q.clone());
                        })
                }));
            discovery = discovery.child(
                col()
                    .w_full()
                    .gap(10.0)
                    .child(section_heading("Recent searches", th))
                    .child(hist_chips),
            );
        }

        let genre_cards = row()
            .w_full()
            .gap(10.0)
            .flex_wrap()
            .children(CURATED_GENRES.iter().map(|(label, query)| {
                let q = (*query).to_string();
                col()
                    .key(format!("genre-{label}"))
                    .role("button")
                    .label(*label)
                    .w(212.0)
                    .padding(14.0)
                    .gap(4.0)
                    .radius(10.0)
                    .fill(th.bg_surface)
                    .border(0.5, th.hairline)
                    .hover_fill(th.bg_elevated)
                    .on_press(move |app: &mut SonaraApp| {
                        app.submit_search(q.clone());
                    })
                    .child(
                        text(*label)
                            .font(TextStyle {
                                size: 14.0,
                                weight: 600.0,
                                line_height: 18.0,
                                ..th.kit.ty.body_medium
                            })
                            .color(th.kit.c.text_base),
                    )
                    .child(
                        text("Explore mix")
                            .font(th.kit.ty.small)
                            .color(th.kit.c.text_muted),
                    )
            }));

        discovery = discovery.child(
            col()
                .w_full()
                .gap(10.0)
                .child(section_heading("Browse genres", th))
                .child(genre_cards),
        );

        return col()
            .key("screen-search")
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
                    .child(discovery),
            );
    }

    let local_hits: Vec<Track> = s
        .library
        .iter()
        .filter(|t| t.is_local() && search_score(q_trimmed, &t.title, &t.artist) > 0)
        .cloned()
        .collect();

    let mut combined = s.search_results.clone();
    for lt in local_hits {
        if !combined.iter().any(|r| r.id == lt.id) {
            combined.push(lt);
        }
    }

    if let Some(err) = &s.search_error {
        header = header.child(
            row()
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .center_y()
                .radius(10.0)
                .fill(th.bg_surface)
                .border(0.5, th.kit.c.danger.fg)
                .child(
                    text(err.clone())
                        .font(th.kit.ty.body)
                        .color(th.kit.c.text_base)
                        .grow(1.0)
                        .shrink(),
                )
                .child(
                    Button::new("Retry")
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut SonaraApp| {
                            let q = app.search_input.text.clone();
                            app.submit_search(q);
                        })
                        .build(&th.kit),
                ),
        );
    }

    let body = if combined.is_empty() && s.search_loading {
        col().px(24.0).py(24.0).child(
            text(format!("Searching for \"{q_trimmed}\"..."))
                .font(th.kit.ty.body)
                .color(th.kit.c.text_muted),
        )
    } else if combined.is_empty() {
        col().px(24.0).py(12.0).child(empty_state(
            th,
            &icons::SEARCH,
            "No matches found",
            "Try broader keywords or check your network connection.",
            None,
        ))
    } else {
        let count = combined.len();
        let count_bar = row()
            .w_full()
            .px(24.0)
            .pb(6.0)
            .child(
                text(format!("{count} results"))
                    .font(tnum(th.kit.ty.small))
                    .color(th.kit.c.text_muted),
            );
        let ctx_keys = combined.clone();
        let ctx_list = combined;
        let list = col()
            .key("search-results-rows")
            .w_full()
            .px(12.0)
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                54.0,
                move |_app: &SonaraApp, i| {
                    ctx_keys
                        .get(i)
                        .map(|t| std::borrow::Cow::Owned(t.id.clone()))
                        .unwrap_or_else(|| std::borrow::Cow::Owned(format!("sr-{i}")))
                },
                move |app: &SonaraApp, i| {
                    if let Some(t) = ctx_list.get(i) {
                        let t_app_th = app.theme();
                        track_row(app, &t_app_th, t, &ctx_list, Some(i), "sr")
                    } else {
                        el().h(0.0)
                    }
                },
            );
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(count_bar)
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .child(list),
            )
    };

    col()
        .key("screen-search")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(header)
        .child(body)
}
