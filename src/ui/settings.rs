use rune::{Cx, El, FileDialogOptions, LineCap, ScrollSpec, Shape, canvas, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, SegmentedControl, Slider, Switch, TextInput};

use crate::audio::dsp::eq_curve_db;
use crate::icons;
use crate::model::{
    ActiveModal, BufferSizePreset, EQ_LABELS, EQ_PRESETS, SettingsSection, SpatialMode, ThemePreset,
};
use crate::state::{SonaraApp, ToastTone};
use crate::theme::{ACCENT_SWATCHES, SonaraTheme, hex_color};
use crate::ui::common::{pill_chip, section_heading, sub_label, tnum};

pub fn view(s: &SonaraApp, cx: &Cx<SonaraApp>, th: &SonaraTheme) -> El {
    let header = col()
        .w_full()
        .px(24.0)
        .pt(20.0)
        .pb(12.0)
        .gap(12.0)
        .child(section_heading("Settings", th))
        .child(
            SegmentedControl::new(
                &["Audio Output", "Equalizer", "Appearance", "Library & Accounts"],
                Some(match s.settings_section {
                    SettingsSection::Audio => 0,
                    SettingsSection::Equalizer => 1,
                    SettingsSection::Appearance => 2,
                    SettingsSection::Library => 3,
                }),
            )
            .label("Settings section")
            .as_tabs()
            .fit()
            .on_pick(|app: &mut SonaraApp, idx, _| {
                app.settings_section = match idx {
                    0 => SettingsSection::Audio,
                    1 => SettingsSection::Equalizer,
                    2 => SettingsSection::Appearance,
                    _ => SettingsSection::Library,
                };
            })
            .build(&th.kit),
        );

    let body = match s.settings_section {
        SettingsSection::Audio => audio_section(s, th),
        SettingsSection::Equalizer => eq_section(s, cx, th),
        SettingsSection::Appearance => appearance_section(s, th),
        SettingsSection::Library => library_section(s, th),
    };

    col()
        .key("screen-settings")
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
                .child(body.px(24.0).pb(24.0))
                .child(el().h(20.0)),
        )
}

fn audio_section(s: &SonaraApp, th: &SonaraTheme) -> El {
    let tel = &s.telemetry;
    let devices_card = col()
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
                .child(section_heading("WASAPI Hardware Output", th).grow(1.0).shrink())
                .child(
                    text(format!(
                        "{} · {} Hz · {} frames ({:.1} ms)",
                        tel.device_name, tel.sample_rate, tel.buffer_frames, tel.latency_ms
                    ))
                    .font(tnum(th.kit.ty.small))
                    .color(th.kit.c.text_muted),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .children(s.audio_devices.iter().map(|dev| {
                    let active = s.audio_device_id == dev.id;
                    let dev_id = dev.id.clone();
                    let label = if dev.id.is_empty() {
                        format!("{} ({} Hz)", dev.name, dev.default_rate)
                    } else {
                        dev.name.clone()
                    };
                    pill_chip(&label, active, th)
                        .key(format!("dev-{}", dev.name))
                        .on_press(move |app: &mut SonaraApp| {
                            let buf = app.buffer_preset;
                            app.select_output_device(dev_id.clone(), buf);
                        })
                })),
        )
        .child(sub_label("Hardware buffer request", th))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .children(BufferSizePreset::ALL.iter().map(|preset| {
                    let p = *preset;
                    let active = s.buffer_preset == p;
                    pill_chip(p.label(), active, th)
                        .key(format!("buf-{}", p.label()))
                        .on_press(move |app: &mut SonaraApp| {
                            let id = app.audio_device_id.clone();
                            app.select_output_device(id, p);
                        })
                })),
        );

    let spatial_card = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Spatial Acoustics & Dynamics", th))
        .child(
            SegmentedControl::new(
                &["Direct Studio", "Wide Stage", "Warm Room", "Concert Hall"],
                Some(s.eq.spatial.index()),
            )
            .label("Spatial Acoustics")
            .fit()
            .on_pick(|app: &mut SonaraApp, idx, _| {
                app.eq.spatial = SpatialMode::from_index(idx);
                app.audio.apply_eq(&app.eq);
                app.mark_dirty();
            })
            .build(&th.kit),
        )
        .child(setting_toggle_row(
            "RMS Loudness Normalization",
            "Balances track levels cleanly toward -14 dBFS with soft peak limiting",
            s.eq.loudness_norm,
            |app: &mut SonaraApp| {
                app.eq.loudness_norm = !app.eq.loudness_norm;
                app.audio.apply_eq(&app.eq);
                app.mark_dirty();
            },
            th,
        ))
        .child(setting_toggle_row(
            "Auto-DJ Continuous Queue",
            "Queues similar tracks automatically from Last.fm + YouTube Music near the end",
            s.auto_dj,
            |app: &mut SonaraApp| {
                app.auto_dj = !app.auto_dj;
                app.mark_dirty();
            },
            th,
        ))
        .child(
            row()
                .w_full()
                .gap(20.0)
                .flex_wrap()
                .child(slider_block(
                    "playback-speed",
                    "Playback Speed",
                    format!("{:.2}x", s.eq.playback_speed),
                    s.eq.playback_speed,
                    0.5..=2.0,
                    0.05,
                    |app: &mut SonaraApp, v| {
                        app.eq.playback_speed = v;
                        app.audio.apply_eq(&app.eq);
                    },
                    th,
                ))
                .child(slider_block(
                    "bass-boost",
                    "Bass Boost (85 Hz)",
                    format!("+{:.1} dB", s.eq.bass_boost_db),
                    s.eq.bass_boost_db,
                    0.0..=12.0,
                    0.5,
                    |app: &mut SonaraApp, v| {
                        app.eq.bass_boost_db = v;
                        app.audio.apply_eq(&app.eq);
                    },
                    th,
                ))
                .child(slider_block(
                    "treble-boost",
                    "Treble Boost (10 kHz)",
                    format!("+{:.1} dB", s.eq.treble_boost_db),
                    s.eq.treble_boost_db,
                    0.0..=12.0,
                    0.5,
                    |app: &mut SonaraApp, v| {
                        app.eq.treble_boost_db = v;
                        app.audio.apply_eq(&app.eq);
                    },
                    th,
                )),
        );

    col().w_full().gap(16.0).child(devices_card).child(spatial_card)
}

fn eq_section(s: &SonaraApp, cx: &Cx<SonaraApp>, th: &SonaraTheme) -> El {
    let top_row = row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(section_heading("10-Band Parametric Equalizer", th).grow(1.0).shrink())
        .child(
            Switch::new(s.eq.enabled)
                .label("Enable Equalizer")
                .on_toggle(|app: &mut SonaraApp| {
                    app.eq.enabled = !app.eq.enabled;
                    app.audio.apply_eq(&app.eq);
                    app.mark_dirty();
                })
                .build(&th.kit),
        )
        .child(
            Button::new("Reset flat")
                .variant(ButtonVariant::Neutral)
                .on_press(|app: &mut SonaraApp| {
                    app.apply_eq_preset("Flat");
                })
                .build(&th.kit),
        );

    let presets = row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .children(EQ_PRESETS.iter().map(|(name, _)| {
            let active = s.eq.active_preset == *name;
            let n = (*name).to_string();
            pill_chip(name, active, th)
                .key(format!("eq-pre-{name}"))
                .on_press(move |app: &mut SonaraApp| {
                    app.apply_eq_preset(&n);
                })
        }));

    let curve_w = cx
        .layout_size("eq-card-host")
        .map(|sz| (sz[0] - 32.0).clamp(320.0, 1100.0))
        .unwrap_or(720.0);
    let slider_w = (curve_w - 62.0 - 68.0 - 24.0).clamp(240.0, 820.0);
    let curve = eq_response_canvas(s, curve_w, 120.0, th);

    let bands_grid = col().w_full().gap(8.0).children((0..10).map(|i| {
        let db = s.eq.bands[i];
        row()
            .key(format!("eq-band-{i}"))
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                text(format!("{} Hz", EQ_LABELS[i]))
                    .font(tnum(th.kit.ty.small_medium))
                    .color(th.kit.c.text_muted)
                    .w(62.0),
            )
            .child(
                Slider::new(format!("eq-slider-{i}"), db)
                    .range(-12.0..=12.0)
                    .step(0.5)
                    .label(format!("{} Hz gain", EQ_LABELS[i]))
                    .hide_label()
                    .width(slider_w)
                    .disabled(!s.eq.enabled)
                    .on_change(move |app: &mut SonaraApp, val, _| {
                        app.set_eq_band(i, val);
                    })
                    .build(&th.kit),
            )
            .child(
                text(format!("{db:+.1} dB"))
                    .font(tnum(th.kit.ty.small_medium))
                    .color(if db.abs() > 0.1 { th.accent } else { th.kit.c.text_muted })
                    .w(68.0),
            )
    }));

    col()
        .key("eq-card-host")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(top_row)
        .child(presets)
        .child(curve)
        .child(bands_grid)
}

fn eq_response_canvas(s: &SonaraApp, w: f32, h: f32, th: &SonaraTheme) -> El {
    let mut shape = Shape::new();
    let mid_y = h * 0.5;
    shape = shape.line([0.0, mid_y], [w, mid_y], 0.75, LineCap::Butt, th.hairline);
    for frac in [0.25_f32, 0.75] {
        shape = shape.line([0.0, h * frac], [w, h * frac], 0.5, LineCap::Butt, th.hairline);
    }

    let steps = 64usize;
    let sr = s.telemetry.sample_rate.max(44100) as f64;
    let min_f = 20.0_f64.ln();
    let max_f = 20000.0_f64.ln();
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let freq = (min_f + (max_f - min_f) * t).exp();
        let db = eq_curve_db(&s.eq, sr, freq);
        let x = (t as f32) * w;
        let y = (mid_y - (db / 14.0) * (h * 0.42)).clamp(4.0, h - 4.0);
        pts.push([x, y]);
    }
    shape = shape.stroke(pts, 2.0, if s.eq.enabled { th.accent } else { th.kit.c.text_faint });

    canvas(shape)
        .w(w)
        .h(h)
        .radius(8.0)
        .fill(th.bg_app)
        .border(0.5, th.hairline)
}

fn appearance_section(s: &SonaraApp, th: &SonaraTheme) -> El {
    let surfaces = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Surfaces & Presets", th))
        .child(setting_toggle_row(
            "Light Studio Surface",
            "Switches the app canvas between dark graphite and warm stone light mode",
            s.theme_cfg.is_light,
            |app: &mut SonaraApp| {
                app.theme_cfg.is_light = !app.theme_cfg.is_light;
                app.mark_dirty();
            },
            th,
        ))
        .child(setting_toggle_row(
            "OLED Pure Black",
            "Uses zero-luminance black backgrounds in dark mode",
            s.theme_cfg.is_oled,
            |app: &mut SonaraApp| {
                app.theme_cfg.is_oled = !app.theme_cfg.is_oled;
                app.mark_dirty();
            },
            th,
        ))
        .child(setting_toggle_row(
            "Dynamic Artwork Accent",
            "Samples dominant color directly from active track album artwork",
            s.theme_cfg.dynamic_art_accent,
            |app: &mut SonaraApp| {
                app.theme_cfg.dynamic_art_accent = !app.theme_cfg.dynamic_art_accent;
                app.mark_dirty();
            },
            th,
        ))
        .child(sub_label("Studio themes", th))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .children(ThemePreset::ALL.iter().map(|pre| {
                    let p = *pre;
                    let active = !s.theme_cfg.use_custom_hsl && s.theme_cfg.preset == p;
                    pill_chip(p.label(), active, th)
                        .key(format!("tpreset-{}", p.label()))
                        .on_press(move |app: &mut SonaraApp| {
                            app.theme_cfg.preset = p;
                            app.theme_cfg.use_custom_hsl = false;
                            let (h, sa, l) = p.hsl();
                            app.theme_cfg.custom_hue = h;
                            app.theme_cfg.custom_sat = sa;
                            app.theme_cfg.custom_light = l;
                            app.hex_input = rune::TextEdit::new(p.hex());
                            app.mark_dirty();
                        })
                })),
        );

    let swatches = row()
        .w_full()
        .gap(8.0)
        .flex_wrap()
        .children(ACCENT_SWATCHES.iter().map(|(name, hex)| {
            let color = hex_color(hex);
            let h_str = (*hex).to_string();
            let active = th.accent_hex.eq_ignore_ascii_case(hex);
            row()
                .key(format!("swatch-{name}"))
                .role("button")
                .label(format!("{name} {hex}"))
                .h(30.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(8.0)
                .fill(if active { th.bg_elevated } else { th.bg_app })
                .border(if active { 1.0 } else { 0.5 }, if active { th.accent } else { th.hairline })
                .on_press(move |app: &mut SonaraApp| {
                    app.hex_input = rune::TextEdit::new(h_str.clone());
                    app.apply_hex_theme();
                })
                .child(el().size(12.0, 12.0).radius(6.0).fill(color))
                .child(text(*name).font(th.kit.ty.small_medium).color(th.kit.c.text_base))
        }));

    let hsl_card = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Universal Color Lab", th))
        .child(swatches)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .flex_wrap()
                .child(slider_block(
                    "hsl-hue",
                    "Hue",
                    format!("{:.0} deg", s.theme_cfg.custom_hue),
                    s.theme_cfg.custom_hue,
                    0.0..=360.0,
                    1.0,
                    |app: &mut SonaraApp, v| {
                        app.theme_cfg.custom_hue = v;
                        app.theme_cfg.use_custom_hsl = true;
                    },
                    th,
                ))
                .child(slider_block(
                    "hsl-sat",
                    "Saturation",
                    format!("{:.0}%", s.theme_cfg.custom_sat),
                    s.theme_cfg.custom_sat,
                    0.0..=100.0,
                    1.0,
                    |app: &mut SonaraApp, v| {
                        app.theme_cfg.custom_sat = v;
                        app.theme_cfg.use_custom_hsl = true;
                    },
                    th,
                ))
                .child(slider_block(
                    "hsl-light",
                    "Lightness",
                    format!("{:.0}%", s.theme_cfg.custom_light),
                    s.theme_cfg.custom_light,
                    18.0..=84.0,
                    1.0,
                    |app: &mut SonaraApp, v| {
                        app.theme_cfg.custom_light = v;
                        app.theme_cfg.use_custom_hsl = true;
                    },
                    th,
                )),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    TextInput::new(&s.hex_input)
                        .placeholder("#1ed760")
                        .label("Custom Hex")
                        .width(Some(140.0))
                        .on_edit(|app: &mut SonaraApp| &mut app.hex_input)
                        .on_submit(|app: &mut SonaraApp, _| app.apply_hex_theme())
                        .build(&th.kit),
                )
                .child(
                    Button::new("Apply Hex")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|app: &mut SonaraApp| app.apply_hex_theme())
                        .build(&th.kit),
                ),
        );

    col().w_full().gap(16.0).child(surfaces).child(hsl_card)
}

fn library_section(s: &SonaraApp, th: &SonaraTheme) -> El {
    let folders_card = col()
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
                .child(section_heading("Watched Music Folders", th).grow(1.0).shrink())
                .child(
                    Button::new("Add folder")
                        .icon(&icons::FOLDER)
                        .variant(ButtonVariant::Contrast)
                        .on_press_tx(|_app: &mut SonaraApp, tx| {
                            tx.open_folder(
                                FileDialogOptions {
                                    title: "Select music folder".into(),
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
                ),
        )
        .child(setting_toggle_row(
            "Live File Watcher",
            "Automatically imports new audio files added to watched folders",
            s.watch_folders,
            |app: &mut SonaraApp| {
                app.watch_folders = !app.watch_folders;
                app.mark_dirty();
            },
            th,
        ))
        .child(if s.local_folders.is_empty() {
            sub_label("No local music folders added yet.", th)
        } else {
            col().w_full().gap(6.0).children(s.local_folders.iter().map(|folder| {
                let f_rm = folder.clone();
                row()
                    .w_full()
                    .px(10.0)
                    .py(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(8.0)
                    .fill(th.bg_app)
                    .child(
                        text(folder.clone())
                            .font(th.kit.ty.small)
                            .color(th.kit.c.text_base)
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(
                        Button::new("Remove")
                            .variant(ButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .on_press(move |app: &mut SonaraApp| {
                                app.remove_local_folder(&f_rm);
                            })
                            .build(&th.kit),
                    )
            }))
        });

    let accounts_card = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(th.bg_surface)
        .border(0.5, th.hairline)
        .child(section_heading("Connected Services & Cache", th))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .gap(2.0)
                        .child(text("YouTube Music Liked Sync").font(th.kit.ty.body_medium).color(th.kit.c.text_base))
                        .child(
                            text(
                                if s.youtube_account.synced_count > 0 {
                                    format!("Last synced {} liked track(s)", s.youtube_account.synced_count)
                                } else {
                                    "Import your YouTube Music Liked songs via local browser session".into()
                                },
                            )
                            .font(th.kit.ty.small)
                            .color(th.kit.c.text_muted),
                        ),
                )
                .child(
                    Button::new("Configure Sync")
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut SonaraApp| {
                            app.modal = ActiveModal::YouTubeAccount;
                        })
                        .build(&th.kit),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .gap(2.0)
                        .child(text("Last.fm Scrobbling & Radio").font(th.kit.ty.body_medium).color(th.kit.c.text_base))
                        .child(
                            text(if s.lastfm.session_key.is_empty() {
                                "Connect Last.fm for automatic 50% scrobbles".to_string()
                            } else {
                                format!("Signed in as {}", s.lastfm.username)
                            })
                            .font(th.kit.ty.small)
                            .color(th.kit.c.text_muted),
                        ),
                )
                .child(if s.lastfm.session_key.is_empty() {
                    Button::new("Connect Last.fm")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|app: &mut SonaraApp| app.start_lastfm_auth())
                        .build(&th.kit)
                } else {
                    Button::new("Disconnect")
                        .variant(ButtonVariant::Danger)
                        .on_press(|app: &mut SonaraApp| {
                            app.lastfm.session_key.clear();
                            app.lastfm.username.clear();
                            app.lastfm.enabled = false;
                            app.push_toast("Disconnected Last.fm", ToastTone::Info);
                            app.mark_dirty();
                        })
                        .build(&th.kit)
                }),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .pt(6.0)
                .child(
                    Button::new("Clear Stream & Artwork Cache")
                        .icon(&icons::TRASH)
                        .variant(ButtonVariant::Neutral)
                        .on_press(|app: &mut SonaraApp| {
                            app.clear_all_caches();
                        })
                        .build(&th.kit),
                ),
        );

    col().w_full().gap(16.0).child(folders_card).child(accounts_card)
}

fn setting_toggle_row(
    title: &str,
    desc: &str,
    checked: bool,
    on_toggle: fn(&mut SonaraApp),
    th: &SonaraTheme,
) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(text(title).font(th.kit.ty.body_medium).color(th.kit.c.text_base))
                .child(text(desc).font(th.kit.ty.small).color(th.kit.c.text_muted).wrap()),
        )
        .child(
            Switch::new(checked)
                .label(title)
                .hide_label()
                .on_toggle(on_toggle)
                .build(&th.kit),
        )
}

fn slider_block(
    key: &str,
    label: &str,
    readout: String,
    val: f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    on_change: fn(&mut SonaraApp, f32),
    th: &SonaraTheme,
) -> El {
    col()
        .gap(6.0)
        .w(210.0)
        .child(
            row()
                .w_full()
                .child(sub_label(label, th).grow(1.0))
                .child(text(readout).font(tnum(th.kit.ty.small_medium)).color(th.accent)),
        )
        .child(
            Slider::new(key, val)
                .range(range)
                .step(step)
                .label(label)
                .hide_label()
                .width(210.0)
                .on_change(move |app: &mut SonaraApp, v, done| {
                    on_change(app, v);
                    if done {
                        app.mark_dirty();
                    }
                })
                .build(&th.kit),
        )
}
