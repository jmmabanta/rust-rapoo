use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::device::worker::DeviceCommand;
use crate::protocol::{
    CommProtocol, ConnectionMode, DEBOUNCE_MAX_MS, DeviceSnapshot, PollingRate, RfStrategy,
    SLEEP_TIME_MAX_MIN, SLEEP_TIME_MIN_MIN, SLEEP_TIME_OFF,
};
use crate::ui::app::RapooApp;
use crate::ui::slider::{SliderKind, SliderMode, render_slider};
use crate::ui::theme::Theme;
use crate::ui::widgets::{card, pill_button, section_title, toggle_row};

const DEBOUNCE_PRESETS: [u8; 6] = [0, 2, 4, 8, 12, 20];
const SLEEP_PRESETS: [u8; 7] = [2, 5, 10, 15, 30, 60, 120];

pub fn render_perf_view(app: &RapooApp, snap: &DeviceSnapshot, cx: &mut Context<RapooApp>) -> Div {
    let spec = snap.spec;
    let perf = snap.performance;
    let is_wireless = snap.connection_mode == ConnectionMode::Wireless;

    // 1. Polling rate cards (filtered to rates supported by this mouse model)
    let mut rate_grid = div().flex().flex_wrap().gap_2();
    for (idx, &rate) in spec.polling_rates.iter().enumerate() {
        let active = perf.polling_rate == rate;
        rate_grid = rate_grid.child(
            div()
                .id(("polling-rate", idx))
                .flex()
                .flex_col()
                .gap_0p5()
                .w(px(110.0))
                .p_3()
                .rounded_lg()
                .bg(if active {
                    Theme::accent_soft()
                } else {
                    Theme::bg_elevated()
                })
                .border_1()
                .border_color(if active {
                    Theme::accent()
                } else {
                    Theme::border()
                })
                .cursor_pointer()
                .hover(|s| s.border_color(Theme::accent()))
                .on_click(cx.listener(move |this, _ev, _win, cx| {
                    this.send_command(DeviceCommand::SetPollingRate(rate), cx);
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active {
                            rgb(0xFFFFFF)
                        } else {
                            Theme::text_primary()
                        })
                        .child(format!("{} Hz", rate.hz())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_secondary())
                        .child(rate.latency_label()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if matches!(rate, PollingRate::Hz4000 | PollingRate::Hz8000) {
                            Theme::warning()
                        } else {
                            Theme::text_muted()
                        })
                        .child(rate.battery_hint()),
                ),
        );
    }

    let max_hz = spec
        .polling_rates
        .last()
        .map(|r| r.hz())
        .unwrap_or(1000);

    let mut root = div().flex().flex_col().gap_4().child(
        card()
            .child(section_title(
                "USB / Wireless Polling Rate",
                format!("Native hardware report rate (up to {max_hz} Hz on Rapoo {})", spec.model),
            ))
            .child(rate_grid),
    );

    // 2. Wireless RF Strategy & Communication Protocol Settings (when supported)
    if spec.supports_rf_strategy || spec.supports_comm_protocol {
        let mut wireless_card = card();

        if spec.supports_rf_strategy {
            let mut rf_strategy_row = div().flex().gap_2();
            for (idx, strat) in RfStrategy::ALL.iter().copied().enumerate() {
                let active = perf.rf_strategy == strat;
                rf_strategy_row = rf_strategy_row.child(
                    div()
                        .id(("rf-strategy", idx))
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_3()
                        .rounded_md()
                        .bg(if active {
                            Theme::accent_soft()
                        } else {
                            Theme::bg_elevated()
                        })
                        .border_1()
                        .border_color(if active {
                            Theme::accent()
                        } else {
                            Theme::border()
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(Theme::accent()))
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.send_command(DeviceCommand::SetRfStrategy(strat), cx);
                        }))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if active {
                                    rgb(0xFFFFFF)
                                } else {
                                    Theme::text_primary()
                                })
                                .child(strat.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .child(strat.description()),
                        ),
                );
            }
            wireless_card = wireless_card
                .child(section_title(
                    "Wireless RF Strategy",
                    "Control 2.4 GHz radio transmit power for battery savings or maximum anti-interference",
                ))
                .child(rf_strategy_row);
        }

        if spec.supports_comm_protocol {
            let mut comm_proto_row = div().flex().gap_2();
            for (idx, proto) in CommProtocol::ALL.iter().copied().enumerate() {
                let active = perf.comm_protocol == proto;
                comm_proto_row = comm_proto_row.child(
                    div()
                        .id(("comm-proto", idx))
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_3()
                        .rounded_md()
                        .bg(if active {
                            Theme::accent_soft()
                        } else {
                            Theme::bg_elevated()
                        })
                        .border_1()
                        .border_color(if active {
                            Theme::accent()
                        } else {
                            Theme::border()
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(Theme::accent()))
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.send_command(DeviceCommand::SetCommProtocol(proto), cx);
                        }))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if active {
                                    rgb(0xFFFFFF)
                                } else {
                                    Theme::text_primary()
                                })
                                .child(proto.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_secondary())
                                .child(proto.description()),
                        ),
                );
            }

            wireless_card = wireless_card.child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(Theme::border())
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(section_title(
                        "Communication Protocol Settings",
                        if is_wireless {
                            "Select the wireless packet protocol used between the mouse and 2.4 GHz receiver"
                        } else {
                            "Stored in mouse firmware (takes effect in 2.4 GHz Wireless mode)"
                        },
                    ))
                    .child(comm_proto_row),
            );
        }

        root = root.child(wireless_card);
    }

    // 3. Sensor Rotation (-30° to +30° draggable bipolar slider, no buttons)
    if spec.supports_sensor_tuning {
        let display_angle =
            app.slider_preview_or(SliderKind::SensorAngle, perf.sensor_angle as i32) as i8;
        let angle_label = if display_angle > 0 {
            format!("+{display_angle}°")
        } else {
            format!("{display_angle}°")
        };
        let angle_labels: Vec<String> = ["-30°", "-15°", "0°", "+15°", "+30°"]
            .into_iter()
            .map(String::from)
            .collect();

        root = root.child(
            card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(section_title(
                            "Sensor Rotation (Angle Calibration)",
                            "Drag to compensate for natural wrist tilt directly in mouse firmware (-30° to +30°)",
                        ))
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .bg(Theme::accent_soft())
                                .border_1()
                                .border_color(Theme::accent())
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::text_primary())
                                .child(angle_label),
                        ),
                )
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(Theme::bg_elevated())
                        .border_1()
                        .border_color(Theme::border())
                        .child(render_slider(
                            "sensor-angle-slider",
                            SliderKind::SensorAngle,
                            display_angle as i32,
                            spec,
                            SliderMode::BipolarCenter,
                            None,
                            &angle_labels,
                            app,
                            cx,
                        )),
                ),
        );
    }

    // 4. Lift-Off Distance (discrete draggable slider with dynamic 0.7–1.7 or 1.0–2.0 mm scale)
    if let Some(min_tenths) = spec.lod_min_tenths {
        let display_lod_step =
            app.slider_preview_or(SliderKind::LiftOffDistance, perf.lod_step as i32) as u8;
        let display_lod_mm = (min_tenths as f32 + (display_lod_step.clamp(1, 11) - 1) as f32) / 10.0;
        let max_mm = (min_tenths as f32 + 10.0) / 10.0;
        let min_mm = min_tenths as f32 / 10.0;
        let lod_labels: Vec<String> = (0..11u8)
            .map(|i| {
                let mm = (min_tenths as f32 + i as f32) / 10.0;
                if i == 10 {
                    format!("{mm:.1} mm")
                } else {
                    format!("{mm:.1}")
                }
            })
            .collect();

        root = root.child(
            card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(section_title(
                            "Lift-Off Distance (LOD)",
                            format!(
                                "Optical tracking cutoff height above your mousepad ({min_mm:.1} mm – {max_mm:.1} mm in 0.1 mm steps)"
                            ),
                        ))
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded_md()
                                .bg(Theme::accent_soft())
                                .border_1()
                                .border_color(Theme::accent())
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(Theme::text_primary())
                                .child(format!("{display_lod_mm:.1} mm")),
                        ),
                )
                .child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(Theme::bg_elevated())
                        .border_1()
                        .border_color(Theme::border())
                        .child(render_slider(
                            "lod-slider",
                            SliderKind::LiftOffDistance,
                            display_lod_step as i32,
                            spec,
                            SliderMode::Standard,
                            Some(11),
                            &lod_labels,
                            app,
                            cx,
                        )),
                ),
        );
    }

    // 5. Sensor Processing Toggles & 6. Debounce / Wireless Sleep (for gaming mice)
    if spec.supports_sensor_tuning {
        let toggles_card = card()
            .child(section_title(
                "Sensor Processing Toggles",
                "Hardware DSP features executed directly on the mouse MCU",
            ))
            .child(toggle_row(
                "toggle-motion-sync",
                "Motion Sync",
                "Synchronize sensor polling intervals with USB report transmission for smoother tracking",
                perf.motion_sync,
                cx.listener(move |this, _ev, _win, cx| {
                    this.send_command(DeviceCommand::SetMotionSync(!perf.motion_sync), cx);
                }),
            ))
            .child(toggle_row(
                "toggle-angle-snapping",
                "Angle Snapping (Linear Correction)",
                "Straighten slight horizontal/vertical wobble during linear cursor movement",
                perf.angle_snapping,
                cx.listener(move |this, _ev, _win, cx| {
                    this.send_command(DeviceCommand::SetAngleSnapping(!perf.angle_snapping), cx);
                }),
            ))
            .child(toggle_row(
                "toggle-ripple",
                "Ripple Control",
                "Suppress high-DPI micro-jitter (recommended at >= 3200 DPI)",
                perf.ripple_control,
                cx.listener(move |this, _ev, _win, cx| {
                    this.send_command(DeviceCommand::SetRippleControl(!perf.ripple_control), cx);
                }),
            ));

        let press_ms = perf.debounce_press_ms;
        let release_ms = perf.debounce_release_ms;
        let sleep_enabled = perf.sleep_time_min != SLEEP_TIME_OFF;
        let sleep_min = if sleep_enabled {
            perf.sleep_time_min
                .clamp(SLEEP_TIME_MIN_MIN, SLEEP_TIME_MAX_MIN)
        } else {
            10
        };

        let debounce_sleep_card = card()
            .child(section_title(
                "Switch Debounce & Wireless Sleep",
                "Hardware click debounce filters (0–32 ms) and wireless idle sleep timeout",
            ))
            .child(render_debounce_row(
                "Press Debounce",
                "press",
                press_ms,
                cx,
                DeviceCommand::SetDebouncePress,
            ))
            .child(render_debounce_row(
                "Release Debounce",
                "release",
                release_ms,
                cx,
                DeviceCommand::SetDebounceRelease,
            ))
            .child(toggle_row(
                "toggle-sleep-timer",
                "Wireless Auto-Sleep",
                if sleep_enabled {
                    format!("Mouse enters low-power sleep after {sleep_min} min of inactivity")
                } else {
                    "Auto-sleep disabled (mouse stays awake)".to_string()
                },
                sleep_enabled,
                cx.listener(move |this, _ev, _win, cx| {
                    let target = if sleep_enabled { SLEEP_TIME_OFF } else { 10 };
                    this.send_command(DeviceCommand::SetSleepTime(target), cx);
                }),
            ))
            .when(sleep_enabled, |this| {
                let mut row = div().flex().items_center().flex_wrap().gap_1p5();
                for (i, &preset) in SLEEP_PRESETS.iter().enumerate() {
                    row = row.child(
                        pill_button(("sleep-preset", i), format!("{preset}m"), sleep_min == preset)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.send_command(DeviceCommand::SetSleepTime(preset), cx);
                            })),
                    );
                }
                this.child(
                    div()
                        .p_3()
                        .rounded_md()
                        .bg(Theme::bg_elevated())
                        .border_1()
                        .border_color(Theme::border())
                        .child(row),
                )
            });

        root = root.child(toggles_card).child(debounce_sleep_card);
    }

    root
}

fn render_debounce_row(
    label: &'static str,
    tag: &'static str,
    current_ms: u8,
    cx: &mut Context<RapooApp>,
    make_cmd: fn(u8) -> DeviceCommand,
) -> Div {
    let mut presets = div().flex().items_center().flex_wrap().gap_1p5();
    presets = presets.child(
        pill_button(SharedString::from(format!("deb-{tag}-dec")), "-1 ms", false).on_click(
            cx.listener(move |this, _ev, _win, cx| {
                this.send_command(make_cmd(current_ms.saturating_sub(1)), cx);
            }),
        ),
    );

    for (i, &ms) in DEBOUNCE_PRESETS.iter().enumerate() {
        presets = presets.child(
            pill_button(
                (SharedString::from(format!("deb-{tag}-p")), i),
                format!("{ms} ms"),
                current_ms == ms,
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.send_command(make_cmd(ms), cx);
            })),
        );
    }

    presets = presets.child(
        pill_button(SharedString::from(format!("deb-{tag}-inc")), "+1 ms", false).on_click(
            cx.listener(move |this, _ev, _win, cx| {
                this.send_command(make_cmd((current_ms + 1).min(DEBOUNCE_MAX_MS)), cx);
            }),
        ),
    );

    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(Theme::bg_elevated())
        .border_1()
        .border_color(Theme::border())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(Theme::text_primary())
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::accent())
                        .child(format!("{current_ms} ms")),
                ),
        )
        .child(presets)
}
