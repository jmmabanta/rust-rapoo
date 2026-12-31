use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::protocol::{BatteryStatus, TelemetrySnapshot};
use crate::ui::theme::Theme;

/// Styled section card container.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_lg()
        .bg(Theme::bg_card())
        .border_1()
        .border_color(Theme::border())
}

/// Section heading inside a card.
pub fn section_title(title: impl Into<SharedString>, subtitle: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_primary())
                .child(title.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(Theme::text_secondary())
                .child(subtitle.into()),
        )
}

/// Compact pill button for presets, steppers, and selectors.
pub fn pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> Stateful<Div> {
    let bg = if active {
        Theme::accent()
    } else {
        Theme::bg_elevated()
    };
    let border = if active {
        Theme::accent()
    } else {
        Theme::border()
    };
    let text = if active {
        rgb(0xFFFFFF)
    } else {
        Theme::text_primary()
    };
    let hover_bg = if active {
        Theme::accent_hover()
    } else {
        Theme::bg_hover()
    };

    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(text)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(label.into())
}

/// Toggle switch row with title, description, and clickable pill switch.
pub fn toggle_row<F>(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    enabled: bool,
    on_toggle: F,
) -> Div
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let track_bg = if enabled {
        Theme::accent()
    } else {
        Theme::bg_hover()
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .px_3()
        .rounded_md()
        .bg(Theme::bg_elevated())
        .border_1()
        .border_color(Theme::border())
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(Theme::text_primary())
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_secondary())
                        .child(description.into()),
                ),
        )
        .child(
            div()
                .id(id)
                .flex()
                .items_center()
                .w(px(44.0))
                .h(px(24.0))
                .px(px(3.0))
                .rounded_full()
                .bg(track_bg)
                .cursor_pointer()
                .on_click(on_toggle)
                .when(enabled, |this| this.justify_end())
                .when(!enabled, |this| this.justify_start())
                .child(div().size(px(18.0)).rounded_full().bg(rgb(0xFFFFFF))),
        )
}

/// Visual battery indicator widget for the top header bar.
pub fn battery_badge(telemetry: Option<TelemetrySnapshot>, connected: bool) -> Div {
    if !connected {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(Theme::bg_elevated())
            .border_1()
            .border_color(Theme::border())
            .text_xs()
            .text_color(Theme::text_muted())
            .child("Battery: --");
    }

    let Some(t) = telemetry else {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(Theme::bg_elevated())
            .border_1()
            .border_color(Theme::border())
            .text_xs()
            .text_color(Theme::text_secondary())
            .child("Battery: waiting for signal…");
    };

    if t.battery_status == BatteryStatus::Unknown {
        return div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(Theme::bg_elevated())
            .border_1()
            .border_color(Theme::border())
            .text_xs()
            .text_color(Theme::text_secondary())
            .child("Battery: asleep / unknown");
    }

    let pct = t.battery_percent.min(100);
    let fill_color = match t.battery_status {
        BatteryStatus::Charging => Theme::charging(),
        BatteryStatus::Full => Theme::success(),
        _ if pct >= 50 => Theme::success(),
        _ if pct >= 20 => Theme::warning(),
        _ => Theme::danger(),
    };

    let fill_px = (f32::from(pct) / 100.0 * 30.0).max(2.0);
    let status_suffix = match t.battery_status {
        BatteryStatus::Charging => " ⚡ Charging",
        BatteryStatus::Full => " Full",
        _ => "",
    };

    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(Theme::bg_elevated())
        .border_1()
        .border_color(Theme::border())
        .child(
            // Mini battery icon
            div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .w(px(34.0))
                        .h(px(14.0))
                        .p(px(2.0))
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(Theme::border_strong())
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .w(px(fill_px))
                                .h_full()
                                .rounded(px(1.5))
                                .bg(fill_color),
                        ),
                )
                .child(
                    div()
                        .w(px(2.5))
                        .h(px(6.0))
                        .rounded_r(px(1.5))
                        .bg(Theme::border_strong()),
                ),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Theme::text_primary())
                .child(format!("{pct}%{status_suffix}")),
        )
}
