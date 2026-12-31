use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::device::worker::DeviceCommand;
use crate::protocol::catalog::MouseModelSpec;
use crate::protocol::{DPI_MAX_STAGES, DeviceSnapshot, clamp_dpi_for};
use crate::ui::app::RapooApp;
use crate::ui::slider::{SliderKind, SliderMode, render_slider};
use crate::ui::theme::Theme;
use crate::ui::widgets::{card, pill_button, section_title, toggle_row};

const ALL_DPI_PRESETS: [u16; 11] = [
    400, 800, 1200, 1600, 2400, 3200, 6400, 12000, 26000, 45000, 60000,
];

pub fn render_dpi_view(app: &RapooApp, snap: &DeviceSnapshot, cx: &mut Context<RapooApp>) -> Div {
    let spec = snap.spec;
    let dpi = &snap.dpi;
    let active_idx = (dpi.active_stage as usize).min(DPI_MAX_STAGES - 1);
    let active_stage = dpi.stages[active_idx];
    let split_xy = spec.independent_xy && (app.independent_xy || active_stage.independent_xy());

    let display_x = app.slider_preview_or(SliderKind::DpiX, active_stage.x as i32) as u16;
    let display_y = if split_xy {
        app.slider_preview_or(SliderKind::DpiY, active_stage.y as i32) as u16
    } else {
        display_x
    };

    // 1. Enabled DPI stage count bar
    let mut count_row = div().flex().items_center().gap_2();
    for count in 1..=(DPI_MAX_STAGES as u8) {
        let is_selected = dpi.enabled_count == count;
        count_row = count_row.child(
            pill_button(("dpi-count", count as usize), format!("{count}"), is_selected).on_click(
                cx.listener(move |this, _ev, _win, cx| {
                    this.send_command(DeviceCommand::SetEnabledDpiCount(count), cx);
                }),
            ),
        );
    }

    // 2. Stage selector cards (1..7)
    let mut stage_grid = div().flex().flex_wrap().gap_2();
    for (idx, stage) in dpi.stages.iter().enumerate() {
        let stage_u8 = idx as u8;
        let enabled = stage_u8 < dpi.enabled_count;
        let active = stage_u8 == dpi.active_stage;

        let bg = if active {
            Theme::accent_soft()
        } else if enabled {
            Theme::bg_elevated()
        } else {
            Theme::bg_sidebar()
        };
        let border = if active {
            Theme::accent()
        } else {
            Theme::border()
        };
        let (card_x, card_y) = if active {
            (display_x, display_y)
        } else {
            (stage.x, stage.y)
        };
        let value_text = if spec.independent_xy && card_x != card_y {
            format!("{card_x} / {card_y}")
        } else {
            format!("{card_x}")
        };

        let mut tile = div()
            .id(("dpi-stage-card", idx))
            .flex()
            .flex_col()
            .gap_1()
            .w(px(108.0))
            .p_3()
            .rounded_lg()
            .bg(bg)
            .border_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if active {
                                Theme::accent()
                            } else if enabled {
                                Theme::text_secondary()
                            } else {
                                Theme::text_muted()
                            })
                            .child(format!("Stage {}", idx + 1)),
                    )
                    .when(active, |this| {
                        this.child(div().size(px(7.0)).rounded_full().bg(Theme::accent()))
                    }),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if enabled {
                        Theme::text_primary()
                    } else {
                        Theme::text_muted()
                    })
                    .child(value_text),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(Theme::text_muted())
                    .child(if active {
                        "Active"
                    } else if enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    }),
            );

        if enabled {
            tile = tile
                .cursor_pointer()
                .hover(|s| s.border_color(Theme::accent()))
                .on_click(cx.listener(move |this, _ev, _win, cx| {
                    this.independent_xy = this
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.dpi.stages.get(idx))
                        .is_some_and(|st| st.independent_xy());
                    this.send_command(DeviceCommand::SetActiveDpiStage(stage_u8), cx);
                }));
        }

        stage_grid = stage_grid.child(tile);
    }

    // 3. Active stage editor card with draggable DPI slider(s)
    let mut editor = card()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(
                    format!("Edit Stage {} Sensitivity", active_idx + 1),
                    format!(
                        "Drag the slider or click a preset ({} – {} DPI, {} DPI step)",
                        spec.dpi_min, spec.dpi_max, spec.dpi_step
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
                        .child(if split_xy {
                            format!("X: {display_x}  ·  Y: {display_y} DPI")
                        } else {
                            format!("{display_x} DPI")
                        }),
                ),
        )
        .when(spec.independent_xy, |this| {
            this.child(toggle_row(
                "dpi-independent-xy",
                "Independent X / Y DPI",
                "Set horizontal (X) and vertical (Y) sensitivity separately in mouse hardware",
                split_xy,
                cx.listener(move |this, _ev, _win, cx| {
                    let next = !split_xy;
                    this.independent_xy = next;
                    if !next {
                        this.send_command(
                            DeviceCommand::SetDpiStage {
                                stage: active_idx as u8,
                                x: active_stage.x,
                                y: active_stage.x,
                            },
                            cx,
                        );
                    } else {
                        cx.notify();
                    }
                }),
            ))
        })
        .child(render_dpi_axis_editor(
            if split_xy { "X-Axis DPI" } else { "DPI Value" },
            SliderKind::DpiX,
            active_idx as u8,
            display_x,
            active_stage.x,
            active_stage.y,
            split_xy,
            spec,
            app,
            cx,
        ));

    if split_xy {
        editor = editor.child(render_dpi_axis_editor(
            "Y-Axis DPI",
            SliderKind::DpiY,
            active_idx as u8,
            display_y,
            active_stage.x,
            active_stage.y,
            true,
            spec,
            app,
            cx,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(section_title(
                            "Onboard DPI Stages",
                            "Click any enabled stage to switch immediately, or adjust total active stages (1–7)",
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(Theme::text_secondary())
                                        .child("Enabled stages:"),
                                )
                                .child(count_row),
                        ),
                )
                .child(stage_grid),
        )
        .child(editor)
}

#[allow(clippy::too_many_arguments)]
fn render_dpi_axis_editor(
    label: &'static str,
    kind: SliderKind,
    stage_idx: u8,
    display_val: u16,
    cur_x: u16,
    cur_y: u16,
    split_xy: bool,
    spec: &'static MouseModelSpec,
    app: &RapooApp,
    cx: &mut Context<RapooApp>,
) -> Div {
    let axis_tag = if kind == SliderKind::DpiX { "x" } else { "y" };

    let make_target = move |new_val: u16| -> (u16, u16) {
        let snapped = clamp_dpi_for(new_val, spec.dpi_min, spec.dpi_max, spec.dpi_step);
        if !split_xy {
            (snapped, snapped)
        } else if kind == SliderKind::DpiX {
            (snapped, cur_y)
        } else {
            (cur_x, snapped)
        }
    };

    let mut presets: Vec<u16> = ALL_DPI_PRESETS
        .iter()
        .copied()
        .filter(|&p| p >= spec.dpi_min && p <= spec.dpi_max)
        .collect();
    if presets.last().copied() != Some(spec.dpi_max) {
        presets.push(spec.dpi_max);
    }

    let mut preset_row = div().flex().items_center().flex_wrap().gap_1p5();
    for (i, preset) in presets.into_iter().enumerate() {
        let (nx, ny) = make_target(preset);
        preset_row = preset_row.child(
            pill_button(
                (SharedString::from(format!("dpi-preset-{axis_tag}")), i),
                format!("{preset}"),
                display_val == preset,
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.send_command(
                    DeviceCommand::SetDpiStage {
                        stage: stage_idx,
                        x: nx,
                        y: ny,
                    },
                    cx,
                );
            })),
        );
    }

    let q1 = clamp_dpi_for(
        spec.dpi_min + (spec.dpi_max - spec.dpi_min) / 4,
        spec.dpi_min,
        spec.dpi_max,
        spec.dpi_step,
    );
    let q2 = clamp_dpi_for(
        spec.dpi_min + (spec.dpi_max - spec.dpi_min) / 2,
        spec.dpi_min,
        spec.dpi_max,
        spec.dpi_step,
    );
    let q3 = clamp_dpi_for(
        spec.dpi_min + (spec.dpi_max - spec.dpi_min) * 3 / 4,
        spec.dpi_min,
        spec.dpi_max,
        spec.dpi_step,
    );
    let scale_labels = vec![
        spec.dpi_min.to_string(),
        q1.to_string(),
        q2.to_string(),
        q3.to_string(),
        spec.dpi_max.to_string(),
    ];

    div()
        .flex()
        .flex_col()
        .gap_2p5()
        .p_3()
        .rounded_md()
        .bg(Theme::bg_elevated())
        .border_1()
        .border_color(Theme::border())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::text_secondary())
                        .child(label),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(Theme::text_primary())
                        .child(format!("{display_val} DPI")),
                ),
        )
        .child(render_slider(
            SharedString::from(format!("dpi-slider-{axis_tag}")),
            kind,
            display_val as i32,
            spec,
            SliderMode::Standard,
            None,
            &scale_labels,
            app,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .child("Quick presets:"),
                )
                .child(preset_row),
        )
}
