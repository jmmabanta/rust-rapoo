use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::protocol::catalog::MouseModelSpec;
use crate::protocol::{DEBOUNCE_MAX_MS, SENSOR_ANGLE_MAX, SENSOR_ANGLE_MIN, clamp_dpi_for};
use crate::ui::app::RapooApp;
use crate::ui::theme::Theme;

/// Identifies which draggable slider is currently active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SliderKind {
    DpiX,
    DpiY,
    SensorAngle,
    LiftOffDistance,
    DebouncePress,
    DebounceRelease,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSliderDrag {
    pub kind: SliderKind,
    pub preview_value: i32,
}

pub type SliderBoundsMap = Rc<RefCell<HashMap<SliderKind, Bounds<Pixels>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderMode {
    /// Standard left-to-right fill bar.
    Standard,
    /// Center-out bipolar bar with a 0 reference tick (e.g. -30°..+30°).
    BipolarCenter,
}

/// Convert a pointer X coordinate inside `bounds` into a normalized `[0.0, 1.0]` ratio.
pub fn ratio_from_x(bounds: Bounds<Pixels>, mouse_x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width);
    if width <= 1.0 {
        return 0.0;
    }
    ((f32::from(mouse_x) - f32::from(bounds.origin.x)) / width).clamp(0.0, 1.0)
}

/// Map a normalized `[0.0, 1.0]` slider ratio to a discrete snapped hardware value for `spec`.
pub fn value_from_ratio(kind: SliderKind, ratio: f32, spec: &MouseModelSpec) -> i32 {
    let r = ratio.clamp(0.0, 1.0);
    match kind {
        SliderKind::DpiX | SliderKind::DpiY => {
            let raw = (spec.dpi_min as f32 + r * (spec.dpi_max - spec.dpi_min) as f32).round()
                as u16;
            clamp_dpi_for(raw, spec.dpi_min, spec.dpi_max, spec.dpi_step) as i32
        }
        SliderKind::SensorAngle => {
            let span = (SENSOR_ANGLE_MAX - SENSOR_ANGLE_MIN) as f32;
            (SENSOR_ANGLE_MIN as f32 + r * span)
                .round()
                .clamp(SENSOR_ANGLE_MIN as f32, SENSOR_ANGLE_MAX as f32) as i32
        }
        SliderKind::LiftOffDistance => (1.0 + r * 10.0).round().clamp(1.0, 11.0) as i32,
        SliderKind::DebouncePress | SliderKind::DebounceRelease => (r * DEBOUNCE_MAX_MS as f32)
            .round()
            .clamp(0.0, DEBOUNCE_MAX_MS as f32)
            as i32,
    }
}

/// Map a discrete hardware value back to a normalized `[0.0, 1.0]` thumb position for `spec`.
pub fn ratio_from_value(kind: SliderKind, value: i32, spec: &MouseModelSpec) -> f32 {
    match kind {
        SliderKind::DpiX | SliderKind::DpiY => {
            let span = (spec.dpi_max.saturating_sub(spec.dpi_min)).max(1) as f32;
            ((value - spec.dpi_min as i32) as f32 / span).clamp(0.0, 1.0)
        }
        SliderKind::SensorAngle => ((value - SENSOR_ANGLE_MIN as i32) as f32
            / (SENSOR_ANGLE_MAX - SENSOR_ANGLE_MIN) as f32)
            .clamp(0.0, 1.0),
        SliderKind::LiftOffDistance => ((value.clamp(1, 11) - 1) as f32 / 10.0).clamp(0.0, 1.0),
        SliderKind::DebouncePress | SliderKind::DebounceRelease => {
            (value.clamp(0, DEBOUNCE_MAX_MS as i32) as f32 / DEBOUNCE_MAX_MS as f32).clamp(0.0, 1.0)
        }
    }
}

/// Render a smooth click-and-drag GPUI slider track with live bounds capture.
#[allow(clippy::too_many_arguments)]
pub fn render_slider(
    id: impl Into<ElementId>,
    kind: SliderKind,
    value: i32,
    spec: &'static MouseModelSpec,
    mode: SliderMode,
    discrete_ticks: Option<usize>,
    scale_labels: &[String],
    app: &RapooApp,
    cx: &mut Context<RapooApp>,
) -> Div {
    let ratio = ratio_from_value(kind, value, spec);
    let is_dragging = app.active_drag.is_some_and(|drag| drag.kind == kind);
    let bounds_map = app.slider_bounds.clone();

    let mut rail = div()
        .relative()
        .w_full()
        .h(px(8.0))
        .rounded_full()
        .bg(Theme::bg_canvas())
        .border_1()
        .border_color(Theme::border());

    match mode {
        SliderMode::Standard => {
            rail = rail.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .h_full()
                    .w(relative(ratio))
                    .rounded_full()
                    .bg(Theme::accent()),
            );
        }
        SliderMode::BipolarCenter => {
            let left = ratio.min(0.5);
            let width = (ratio - 0.5).abs();
            rail = rail
                .child(
                    div()
                        .absolute()
                        .left(relative(0.5))
                        .top(px(-2.0))
                        .w(px(2.0))
                        .h(px(12.0))
                        .ml(px(-1.0))
                        .bg(Theme::border_strong()),
                )
                .when(width > 0.001, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left(relative(left))
                            .top_0()
                            .h_full()
                            .w(relative(width))
                            .rounded_full()
                            .bg(Theme::accent()),
                    )
                });
        }
    }

    if let Some(count) = discrete_ticks
        && count >= 2
    {
        for i in 0..count {
            let pos = i as f32 / (count - 1) as f32;
            let passed = pos <= ratio + 0.001;
            rail = rail.child(
                div()
                    .absolute()
                    .left(relative(pos))
                    .top(px(1.5))
                    .size(px(4.0))
                    .ml(px(-2.0))
                    .rounded_full()
                    .bg(if passed {
                        rgb(0xDBEAFE)
                    } else {
                        Theme::border_strong()
                    }),
            );
        }
    }

    // Solid circular thumb rendered as a sibling *after* `rail` so the rail's border/fill
    // never paints over or shows through the handle.
    let thumb_size = if is_dragging { 18.0 } else { 16.0 };
    let thumb = div()
        .absolute()
        .left(relative(ratio))
        .top(px((28.0 - thumb_size) / 2.0))
        .size(px(thumb_size))
        .ml(px(-thumb_size / 2.0))
        .rounded_full()
        .bg(if is_dragging {
            rgb(0xFFFFFF)
        } else {
            rgb(0xF1F5F9)
        })
        .shadow_sm();

    let bounds_tracker = canvas(
        move |bounds, _window, _cx| {
            bounds_map.borrow_mut().insert(kind, bounds);
        },
        |_bounds, _state, _window, _cx| {},
    )
    .absolute()
    .inset_0()
    .size_full();

    let track_hit_area = div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(px(28.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                this.begin_slider_drag(kind, ev.position.x, cx);
            }),
        )
        .child(bounds_tracker)
        .child(rail)
        .child(thumb);

    let mut labels_row = div()
        .flex()
        .items_center()
        .justify_between()
        .text_xs()
        .text_color(Theme::text_muted());
    for lbl in scale_labels {
        labels_row = labels_row.child(lbl.clone());
    }

    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(track_hit_area)
        .when(!scale_labels.is_empty(), |this| this.child(labels_row))
}

#[cfg(test)]
mod tests {
    use super::{SliderKind, ratio_from_value, value_from_ratio};
    use crate::protocol::DEBOUNCE_MAX_MS;
    use crate::protocol::catalog::MOUSE_CATALOG;

    #[test]
    fn debounce_slider_roundtrips_every_1ms_step() {
        let spec = &MOUSE_CATALOG[0];
        for kind in [SliderKind::DebouncePress, SliderKind::DebounceRelease] {
            for ms in 0..=(DEBOUNCE_MAX_MS as i32) {
                let ratio = ratio_from_value(kind, ms, spec);
                assert_eq!(value_from_ratio(kind, ratio, spec), ms);
            }
            assert_eq!(value_from_ratio(kind, -0.5, spec), 0);
            assert_eq!(value_from_ratio(kind, 1.5, spec), DEBOUNCE_MAX_MS as i32);
            assert_eq!(ratio_from_value(kind, -5, spec), 0.0);
            assert_eq!(ratio_from_value(kind, 99, spec), 1.0);
        }
    }
}
