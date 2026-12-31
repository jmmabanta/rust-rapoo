use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::device::worker::DeviceCommand;
use crate::protocol::keycodes::{KEYBOARD_KEYS, MEDIA_KEYS};
use crate::protocol::{
    ButtonAction, DeviceSnapshot, DiyAction, DpiAction, ModifierMask, MouseButtonMask,
    PhysicalButton, SpecialAction, WheelDirection,
};
use crate::ui::app::RapooApp;
use crate::ui::theme::Theme;
use crate::ui::widgets::{card, pill_button, section_title};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionCategory {
    Mouse,
    DpiDevice,
    Media,
    Keyboard,
}

impl ActionCategory {
    pub const ALL: [Self; 4] = [Self::Mouse, Self::DpiDevice, Self::Media, Self::Keyboard];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::DpiDevice => "DPI & Device",
            Self::Media => "Media",
            Self::Keyboard => "Keyboard",
        }
    }
}

pub fn render_buttons_view(
    app: &RapooApp,
    snap: &DeviceSnapshot,
    cx: &mut Context<RapooApp>,
) -> Div {
    let selected_btn = if snap.buttons.iter().any(|(b, _)| *b == app.selected_button) {
        app.selected_button
    } else {
        snap.buttons
            .first()
            .map(|(b, _)| *b)
            .unwrap_or(PhysicalButton::Left)
    };
    let current_action = snap
        .buttons
        .iter()
        .find(|(b, _)| *b == selected_btn)
        .map(|(_, a)| *a)
        .unwrap_or(ButtonAction::Default);

    // Count how many buttons currently act as Left Click (safety guard against losing Left Click).
    let left_click_count = snap
        .buttons
        .iter()
        .filter(|(_, act)| {
            matches!(
                act,
                ButtonAction::Mouse {
                    mask: MouseButtonMask::LEFT,
                    double_click: false
                }
            )
        })
        .count();
    let is_sole_left_click = left_click_count <= 1
        && matches!(
            current_action,
            ButtonAction::Mouse {
                mask: MouseButtonMask::LEFT,
                double_click: false
            }
        );

    // Left column: 10 programmable physical buttons
    let mut button_list = div().flex().flex_col().gap_1p5();
    for (idx, (btn, action)) in snap.buttons.iter().copied().enumerate() {
        let is_selected = btn == selected_btn;
        button_list = button_list.child(
            div()
                .id(("phys-btn", idx))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(if is_selected {
                    Theme::accent_soft()
                } else {
                    Theme::bg_elevated()
                })
                .border_1()
                .border_color(if is_selected {
                    Theme::accent()
                } else {
                    Theme::border()
                })
                .cursor_pointer()
                .hover(|s| s.border_color(Theme::accent()))
                .on_click(cx.listener(move |this, _ev, _win, cx| {
                    this.selected_button = btn;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Theme::text_primary())
                                .child(btn.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(Theme::text_muted())
                                .child(btn.group()),
                        ),
                )
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_sm()
                        .bg(Theme::bg_canvas())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if matches!(action, ButtonAction::Disable) {
                            Theme::danger()
                        } else {
                            Theme::text_secondary()
                        })
                        .child(action.display_label()),
                ),
        );
    }

    let left_col = card()
        .w(px(330.0))
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_title(
                    format!("{} Buttons ({})", snap.spec.model, snap.buttons.len()),
                    "Select any button to remap in EEPROM",
                ))
                .child(
                    pill_button("btn-reset-all", "Reset All", false).on_click(cx.listener(
                        |this, _ev, _win, cx| {
                            this.send_command(DeviceCommand::ResetAllButtons, cx);
                        },
                    )),
                ),
        )
        .child(button_list);

    // Right column: Action picker for selected button
    let mut cat_tabs = div().flex().items_center().gap_1p5();
    for (i, cat) in ActionCategory::ALL.iter().copied().enumerate() {
        cat_tabs = cat_tabs.child(
            pill_button(("btn-cat", i), cat.label(), app.button_category == cat).on_click(
                cx.listener(move |this, _ev, _win, cx| {
                    this.button_category = cat;
                    cx.notify();
                }),
            ),
        );
    }

    let picker_body = match app.button_category {
        ActionCategory::Mouse => render_mouse_actions(selected_btn, current_action, is_sole_left_click, cx),
        ActionCategory::DpiDevice => render_device_actions(selected_btn, current_action, is_sole_left_click, cx),
        ActionCategory::Media => render_media_actions(selected_btn, current_action, is_sole_left_click, cx),
        ActionCategory::Keyboard => {
            render_keyboard_actions(app, selected_btn, current_action, is_sole_left_click, cx)
        }
    };

    let right_col = card()
        .flex_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(section_title(
                    format!("Assign Action → {}", selected_btn.label()),
                    format!("Current binding: {}", current_action.display_label()),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            pill_button("btn-set-default", "Restore Default", false).on_click(
                                cx.listener(move |this, _ev, _win, cx| {
                                    this.send_command(
                                        DeviceCommand::SetButtonAction {
                                            button: selected_btn,
                                            action: selected_btn.default_action(),
                                        },
                                        cx,
                                    );
                                }),
                            ),
                        )
                        .child(
                            pill_button(
                                "btn-set-disable",
                                "Disable",
                                matches!(current_action, ButtonAction::Disable),
                            )
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                if is_sole_left_click {
                                    this.status_error = Some(
                                        "Cannot disable the only Left Click button — assign Left Click to another button first."
                                            .to_string(),
                                    );
                                    cx.notify();
                                    return;
                                }
                                this.send_command(
                                    DeviceCommand::SetButtonAction {
                                        button: selected_btn,
                                        action: ButtonAction::Disable,
                                    },
                                    cx,
                                );
                            })),
                        ),
                ),
        )
        .when(is_sole_left_click, |this| {
            this.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(Theme::warning_soft())
                    .border_1()
                    .border_color(Theme::warning())
                    .text_xs()
                    .text_color(Theme::warning())
                    .child("Safety lock: this is your only Left Click button. Bind another button to Left Click before reassigning or disabling it."),
            )
        })
        .child(cat_tabs)
        .child(picker_body);

    div().flex().gap_4().items_start().child(left_col).child(right_col)
}

fn render_action_grid(
    tag: &'static str,
    items: &[(&'static str, ButtonAction)],
    selected_btn: PhysicalButton,
    current: ButtonAction,
    blocked: bool,
    cx: &mut Context<RapooApp>,
) -> Div {
    let mut grid = div().flex().flex_wrap().gap_2();
    for (i, &(label, action)) in items.iter().enumerate() {
        let active = current == action;
        grid = grid.child(
            pill_button((SharedString::from(tag), i), label, active).on_click(cx.listener(
                move |this, _ev, _win, cx| {
                    let preserves_left = matches!(
                        action,
                        ButtonAction::Mouse {
                            mask: MouseButtonMask::LEFT,
                            double_click: false
                        }
                    );
                    if blocked && !preserves_left {
                        this.status_error = Some(
                            "Cannot overwrite your only Left Click button — assign Left Click to another button first."
                                .to_string(),
                        );
                        cx.notify();
                        return;
                    }
                    this.send_command(
                        DeviceCommand::SetButtonAction {
                            button: selected_btn,
                            action,
                        },
                        cx,
                    );
                },
            )),
        );
    }
    grid
}

fn render_mouse_actions(
    selected_btn: PhysicalButton,
    current: ButtonAction,
    blocked: bool,
    cx: &mut Context<RapooApp>,
) -> Div {
    const MOUSE_ACTIONS: &[(&str, ButtonAction)] = &[
        (
            "Left Click",
            ButtonAction::Mouse {
                mask: MouseButtonMask::LEFT,
                double_click: false,
            },
        ),
        (
            "Right Click",
            ButtonAction::Mouse {
                mask: MouseButtonMask::RIGHT,
                double_click: false,
            },
        ),
        (
            "Middle Click",
            ButtonAction::Mouse {
                mask: MouseButtonMask::MIDDLE,
                double_click: false,
            },
        ),
        (
            "Back",
            ButtonAction::Mouse {
                mask: MouseButtonMask::BACK,
                double_click: false,
            },
        ),
        (
            "Forward",
            ButtonAction::Mouse {
                mask: MouseButtonMask::FORWARD,
                double_click: false,
            },
        ),
        (
            "Double Left Click",
            ButtonAction::Mouse {
                mask: MouseButtonMask::LEFT,
                double_click: true,
            },
        ),
        (
            "Scroll Up",
            ButtonAction::VerticalWheel {
                direction: WheelDirection::UpOrLeft,
            },
        ),
        (
            "Scroll Down",
            ButtonAction::VerticalWheel {
                direction: WheelDirection::DownOrRight,
            },
        ),
        (
            "Scroll Left",
            ButtonAction::HorizontalWheel {
                direction: WheelDirection::UpOrLeft,
            },
        ),
        (
            "Scroll Right",
            ButtonAction::HorizontalWheel {
                direction: WheelDirection::DownOrRight,
            },
        ),
    ];

    render_action_grid("act-mouse", MOUSE_ACTIONS, selected_btn, current, blocked, cx)
}

fn render_device_actions(
    selected_btn: PhysicalButton,
    current: ButtonAction,
    blocked: bool,
    cx: &mut Context<RapooApp>,
) -> Div {
    const DEVICE_ACTIONS: &[(&str, ButtonAction)] = &[
        ("DPI +", ButtonAction::Dpi(DpiAction::Increase)),
        ("DPI -", ButtonAction::Dpi(DpiAction::Decrease)),
        ("DPI Cycle +", ButtonAction::Dpi(DpiAction::CycleUp)),
        ("DPI Cycle -", ButtonAction::Dpi(DpiAction::CycleDown)),
        (
            "Polling Rate Switch (DIY)",
            ButtonAction::Diy(DiyAction::PollingRateSwitch),
        ),
        (
            "Profile Cycle",
            ButtonAction::Diy(DiyAction::ProfileCycle),
        ),
        (
            "Fire Button",
            ButtonAction::Special {
                action: SpecialAction::Fire,
                fire_type: 0,
            },
        ),
        (
            "Sniper Button",
            ButtonAction::Special {
                action: SpecialAction::Sniper,
                fire_type: 0,
            },
        ),
    ];

    render_action_grid("act-dev", DEVICE_ACTIONS, selected_btn, current, blocked, cx)
}

fn render_media_actions(
    selected_btn: PhysicalButton,
    current: ButtonAction,
    blocked: bool,
    cx: &mut Context<RapooApp>,
) -> Div {
    let mut grid = div().flex().flex_wrap().gap_2();
    for (i, entry) in MEDIA_KEYS.iter().enumerate() {
        let action = ButtonAction::Media {
            consumer_code: entry.code,
        };
        grid = grid.child(
            pill_button(("act-media", i), entry.label, current == action).on_click(cx.listener(
                move |this, _ev, _win, cx| {
                    if blocked {
                        this.status_error = Some(
                            "Cannot overwrite your only Left Click button — assign Left Click to another button first."
                                .to_string(),
                        );
                        cx.notify();
                        return;
                    }
                    this.send_command(
                        DeviceCommand::SetButtonAction {
                            button: selected_btn,
                            action,
                        },
                        cx,
                    );
                },
            )),
        );
    }
    grid
}

fn render_keyboard_actions(
    app: &RapooApp,
    selected_btn: PhysicalButton,
    current: ButtonAction,
    blocked: bool,
    cx: &mut Context<RapooApp>,
) -> Div {
    let mods = app.kb_modifiers;
    let mod_defs = [
        ("Ctrl", ModifierMask::LEFT_CTRL),
        ("Shift", ModifierMask::LEFT_SHIFT),
        ("Alt", ModifierMask::LEFT_ALT),
        ("Super", ModifierMask::LEFT_GUI),
    ];

    let mut mod_row = div().flex().items_center().gap_2().child(
        div()
            .text_xs()
            .text_color(Theme::text_secondary())
            .child("Modifiers (optional):"),
    );

    for (i, (label, bit)) in mod_defs.iter().copied().enumerate() {
        let active = (mods & bit) != 0;
        mod_row = mod_row.child(
            pill_button(("kb-mod", i), label, active).on_click(cx.listener(
                move |this, _ev, _win, cx| {
                    this.kb_modifiers ^= bit;
                    cx.notify();
                },
            )),
        );
    }

    let mut key_grid = div().flex().flex_wrap().gap_1p5();
    for (i, entry) in KEYBOARD_KEYS.iter().enumerate() {
        let action = if mods == 0 {
            ButtonAction::Keyboard {
                hid_key: entry.code,
            }
        } else {
            ButtonAction::KeyCombo {
                modifiers: mods,
                key1: entry.code,
                key2: 0,
            }
        };
        let active = current == action;

        key_grid = key_grid.child(
            pill_button(("kb-key", i), entry.label, active).on_click(cx.listener(
                move |this, _ev, _win, cx| {
                    if blocked {
                        this.status_error = Some(
                            "Cannot overwrite your only Left Click button — assign Left Click to another button first."
                                .to_string(),
                        );
                        cx.notify();
                        return;
                    }
                    this.send_command(
                        DeviceCommand::SetButtonAction {
                            button: selected_btn,
                            action,
                        },
                        cx,
                    );
                },
            )),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(mod_row)
        .child(key_grid)
}
