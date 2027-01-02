use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::*;

use crate::device::DetectedDevice;
use crate::device::udev::PermissionBlockedDevice;
use crate::device::worker::{DeviceCommand, DeviceEvent, HidWorkerHandle, spawn_hid_worker};
use crate::protocol::catalog::MOUSE_CATALOG;
use crate::protocol::codec::PROFILE_NAME_MAX_BYTES;
use crate::protocol::{
    DEBOUNCE_MAX_MS, DPI_MAX_STAGES, DeviceSnapshot, PhysicalButton, TelemetrySnapshot,
};
use crate::ui::buttons_view::{ActionCategory, render_buttons_view};
use crate::ui::dpi_view::render_dpi_view;
use crate::ui::perf_view::render_perf_view;
use crate::ui::slider::{
    ActiveSliderDrag, SliderBoundsMap, SliderKind, ratio_from_x, value_from_ratio,
};
use crate::ui::theme::Theme;
use crate::ui::widgets::{battery_badge, card, pill_button};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Dpi,
    Performance,
    Buttons,
}

impl ActiveTab {
    pub const ALL: [Self; 3] = [Self::Dpi, Self::Performance, Self::Buttons];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dpi => "DPI Stages",
            Self::Performance => "Performance",
            Self::Buttons => "Button Mapping",
        }
    }
}

pub struct RapooApp {
    worker: HidWorkerHandle,
    pub snapshot: Option<DeviceSnapshot>,
    pub available_devices: Vec<DetectedDevice>,
    pub telemetry: Option<TelemetrySnapshot>,
    pub permission_blocked: Option<PermissionBlockedDevice>,
    pub installing_udev: bool,
    pub active_tab: ActiveTab,
    pub independent_xy: bool,
    pub selected_button: PhysicalButton,
    pub button_category: ActionCategory,
    pub kb_modifiers: u8,
    pub slider_bounds: SliderBoundsMap,
    pub active_drag: Option<ActiveSliderDrag>,
    focus_handle: FocusHandle,
    rename_focus_handle: FocusHandle,
    editing_profile: Option<u8>,
    rename_draft: String,
    rename_cursor: usize,
    rename_select_all: bool,
    manual_cmd_layout: Rc<RefCell<Option<TextLayout>>>,
    manual_cmd_selection: Option<(usize, usize)>,
    manual_cmd_selecting: bool,
    manual_cmd_copied_until: Option<Instant>,
    pub status_notice: Option<String>,
    pub status_error: Option<String>,
    pub disconnect_reason: Option<String>,
    _poll_task: Task<()>,
}

impl RapooApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let worker = spawn_hid_worker();

        let poll_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let updated = this.update(cx, |app, cx| app.drain_worker_events(cx));
                if updated.is_err() {
                    break;
                }
            }
        });

        Self {
            worker,
            snapshot: None,
            available_devices: Vec::new(),
            telemetry: None,
            permission_blocked: None,
            installing_udev: false,
            active_tab: ActiveTab::Dpi,
            independent_xy: false,
            selected_button: PhysicalButton::Left,
            button_category: ActionCategory::Mouse,
            kb_modifiers: 0,
            slider_bounds: Rc::new(RefCell::new(HashMap::new())),
            active_drag: None,
            focus_handle: cx.focus_handle(),
            rename_focus_handle: cx.focus_handle(),
            editing_profile: None,
            rename_draft: String::new(),
            rename_cursor: 0,
            rename_select_all: false,
            manual_cmd_layout: Rc::new(RefCell::new(None)),
            manual_cmd_selection: None,
            manual_cmd_selecting: false,
            manual_cmd_copied_until: None,
            status_notice: Some("Scanning for supported Rapoo mice…".to_string()),
            status_error: None,
            disconnect_reason: None,
            _poll_task: poll_task,
        }
    }

    pub fn send_command(&mut self, cmd: DeviceCommand, cx: &mut Context<Self>) {
        self.status_error = None;
        if matches!(cmd, DeviceCommand::InstallUdevRules(_)) {
            self.installing_udev = true;
            self.status_notice = Some("Requesting administrator permission to install udev rule…".to_string());
        }
        if let Err(err) = self.worker.tx.send(cmd) {
            self.installing_udev = false;
            self.status_error = Some(format!("HID worker channel closed: {err}"));
        }
        cx.notify();
    }

    fn begin_profile_rename(&mut self, slot: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snap) = self.snapshot.as_ref() else {
            return;
        };
        let default_name = format!("Profile {}", slot + 1);
        let current = snap
            .profiles
            .iter()
            .find(|p| p.index == slot)
            .map(|p| p.name.as_str())
            .unwrap_or(&default_name);
        // Pre-fill custom name (or empty if still at default) and select all for instant typing.
        self.rename_draft = if current == default_name {
            String::new()
        } else {
            current.to_string()
        };
        self.rename_cursor = self.rename_draft.len();
        self.rename_select_all = !self.rename_draft.is_empty();
        self.editing_profile = Some(slot);
        window.focus(&self.rename_focus_handle, cx);
        cx.notify();
    }

    fn cancel_profile_rename(&mut self, cx: &mut Context<Self>) {
        if self.editing_profile.is_some() {
            self.editing_profile = None;
            self.rename_draft.clear();
            self.rename_cursor = 0;
            self.rename_select_all = false;
            cx.notify();
        }
    }

    fn commit_profile_rename(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = self.editing_profile.take() else {
            return;
        };
        let name = self.rename_draft.trim().to_string();
        self.rename_draft.clear();
        self.rename_cursor = 0;
        self.rename_select_all = false;
        self.send_command(DeviceCommand::RenameProfile { slot, name }, cx);
    }

    fn reset_profile_rename(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = self.editing_profile.take() else {
            return;
        };
        self.rename_draft.clear();
        self.rename_cursor = 0;
        self.rename_select_all = false;
        self.send_command(
            DeviceCommand::RenameProfile {
                slot,
                name: String::new(),
            },
            cx,
        );
    }

    fn insert_into_rename_draft(&mut self, text: &str) {
        if self.rename_select_all {
            self.rename_draft.clear();
            self.rename_cursor = 0;
            self.rename_select_all = false;
        }
        let cursor = self.rename_cursor.min(self.rename_draft.len());
        let mut insert_at = cursor;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            let ch_len = ch.len_utf8();
            if self.rename_draft.len() + ch_len > PROFILE_NAME_MAX_BYTES {
                break;
            }
            self.rename_draft.insert(insert_at, ch);
            insert_at += ch_len;
        }
        self.rename_cursor = insert_at;
    }

    fn handle_rename_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.editing_profile.is_none() {
            return;
        }
        let mods = &ev.keystroke.modifiers;
        let primary = mods.control || mods.platform;

        if primary {
            match ev.keystroke.key.as_str() {
                "a" | "A" => {
                    self.rename_select_all = !self.rename_draft.is_empty();
                    self.rename_cursor = self.rename_draft.len();
                    cx.notify();
                    return;
                }
                "c" | "C" => {
                    if !self.rename_draft.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(self.rename_draft.clone()));
                    }
                    return;
                }
                "v" | "V" => {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(pasted) = item.text()
                    {
                        self.insert_into_rename_draft(&pasted);
                        cx.notify();
                    }
                    return;
                }
                _ => return,
            }
        }

        match ev.keystroke.key.as_str() {
            "enter" => {
                self.commit_profile_rename(cx);
            }
            "escape" => {
                self.cancel_profile_rename(cx);
            }
            "backspace" => {
                if self.rename_select_all {
                    self.rename_draft.clear();
                    self.rename_cursor = 0;
                    self.rename_select_all = false;
                } else if self.rename_cursor > 0 {
                    let prev = self.rename_draft[..self.rename_cursor]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    self.rename_draft.drain(prev..self.rename_cursor);
                    self.rename_cursor = prev;
                }
                cx.notify();
            }
            "delete" => {
                if self.rename_select_all {
                    self.rename_draft.clear();
                    self.rename_cursor = 0;
                    self.rename_select_all = false;
                } else if self.rename_cursor < self.rename_draft.len() {
                    let next = self.rename_draft[self.rename_cursor..]
                        .chars()
                        .next()
                        .map(|c| self.rename_cursor + c.len_utf8())
                        .unwrap_or(self.rename_draft.len());
                    self.rename_draft.drain(self.rename_cursor..next);
                }
                cx.notify();
            }
            "left" => {
                if self.rename_select_all {
                    self.rename_cursor = 0;
                    self.rename_select_all = false;
                } else if self.rename_cursor > 0 {
                    self.rename_cursor = self.rename_draft[..self.rename_cursor]
                        .char_indices()
                        .next_back()
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                }
                cx.notify();
            }
            "right" => {
                if self.rename_select_all {
                    self.rename_cursor = self.rename_draft.len();
                    self.rename_select_all = false;
                } else if self.rename_cursor < self.rename_draft.len() {
                    self.rename_cursor = self.rename_draft[self.rename_cursor..]
                        .chars()
                        .next()
                        .map(|c| self.rename_cursor + c.len_utf8())
                        .unwrap_or(self.rename_draft.len());
                }
                cx.notify();
            }
            "home" => {
                self.rename_cursor = 0;
                self.rename_select_all = false;
                cx.notify();
            }
            "end" => {
                self.rename_cursor = self.rename_draft.len();
                self.rename_select_all = false;
                cx.notify();
            }
            _ => {
                if let Some(ref text) = ev.keystroke.key_char {
                    let before = self.rename_draft.len();
                    let was_sel = self.rename_select_all;
                    self.insert_into_rename_draft(text);
                    if self.rename_draft.len() != before || was_sel {
                        cx.notify();
                    }
                }
            }
        }
    }

    pub fn slider_preview_or(&self, kind: SliderKind, fallback: i32) -> i32 {
        match self.active_drag {
            Some(drag) if drag.kind == kind => drag.preview_value,
            _ => fallback,
        }
    }

    fn manual_cmd_selected_range(&self, text: &str) -> Option<Range<usize>> {
        let (a, b) = self.manual_cmd_selection?;
        let mut start = a.min(b).min(text.len());
        let mut end = a.max(b).min(text.len());
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }
        (start < end).then_some(start..end)
    }

    fn manual_cmd_index_for_pos(&self, pos: Point<Pixels>, text: &str) -> Option<usize> {
        let layout_ref = self.manual_cmd_layout.borrow();
        let layout = layout_ref.as_ref()?;
        let raw = match layout.index_for_position(pos) {
            Ok(i) | Err(i) => i,
        };
        let mut idx = raw.min(text.len());
        while idx > 0 && !text.is_char_boundary(idx) {
            idx -= 1;
        }
        Some(idx)
    }

    fn copy_text_to_clipboard(&mut self, text: String, notice: &str, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        cx.write_to_primary(ClipboardItem::new_string(text.clone()));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.manual_cmd_copied_until = Some(Instant::now() + Duration::from_secs(2));
        self.status_notice = Some(notice.to_string());
        cx.notify();
    }

    fn begin_manual_cmd_select(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cmd) = self
            .permission_blocked
            .as_ref()
            .map(|b| b.manual_command.clone())
        else {
            return;
        };
        window.focus(&self.focus_handle, cx);
        if ev.click_count >= 2 {
            self.manual_cmd_selection = Some((0, cmd.len()));
            self.manual_cmd_selecting = false;
            #[cfg(target_os = "linux")]
            cx.write_to_primary(ClipboardItem::new_string(cmd));
            cx.notify();
            return;
        }
        if let Some(idx) = self.manual_cmd_index_for_pos(ev.position, &cmd) {
            self.manual_cmd_selection = Some((idx, idx));
            self.manual_cmd_selecting = true;
            cx.notify();
        }
    }

    fn update_manual_cmd_select(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.manual_cmd_selecting {
            return;
        }
        let Some(cmd) = self
            .permission_blocked
            .as_ref()
            .map(|b| b.manual_command.clone())
        else {
            self.manual_cmd_selecting = false;
            return;
        };
        if let (Some((anchor, prev_head)), Some(idx)) = (
            self.manual_cmd_selection,
            self.manual_cmd_index_for_pos(pos, &cmd),
        ) && idx != prev_head
        {
            self.manual_cmd_selection = Some((anchor, idx));
            cx.notify();
        }
    }

    fn finish_manual_cmd_select(&mut self, cx: &mut Context<Self>) {
        if !self.manual_cmd_selecting {
            return;
        }
        self.manual_cmd_selecting = false;
        #[cfg(target_os = "linux")]
        if let Some(cmd) = self
            .permission_blocked
            .as_ref()
            .map(|b| b.manual_command.clone())
            && let Some(range) = self.manual_cmd_selected_range(&cmd)
        {
            cx.write_to_primary(ClipboardItem::new_string(cmd[range].to_string()));
        }
        cx.notify();
    }

    fn handle_manual_cmd_key_down(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(cmd) = self
            .permission_blocked
            .as_ref()
            .map(|b| b.manual_command.clone())
        else {
            return;
        };
        let mods = &ev.keystroke.modifiers;
        let primary = mods.control || mods.platform;
        if !primary {
            return;
        }
        match ev.keystroke.key.as_str() {
            "c" | "C" => {
                let to_copy = match self.manual_cmd_selected_range(&cmd) {
                    Some(range) => cmd[range].to_string(),
                    None => cmd,
                };
                self.copy_text_to_clipboard(to_copy, "Copied terminal command to clipboard", cx);
            }
            "a" | "A" => {
                self.manual_cmd_selection = Some((0, cmd.len()));
                #[cfg(target_os = "linux")]
                cx.write_to_primary(ClipboardItem::new_string(cmd));
                cx.notify();
            }
            _ => {}
        }
    }

    pub fn begin_slider_drag(
        &mut self,
        kind: SliderKind,
        mouse_x: Pixels,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = self.snapshot.as_ref().map(|s| s.spec) else {
            return;
        };
        let Some(bounds) = self.slider_bounds.borrow().get(&kind).copied() else {
            return;
        };
        let ratio = ratio_from_x(bounds, mouse_x);
        let value = value_from_ratio(kind, ratio, spec);
        self.active_drag = Some(ActiveSliderDrag {
            kind,
            preview_value: value,
        });
        cx.notify();
    }

    pub fn update_slider_drag(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(mut drag) = self.active_drag else {
            return;
        };
        let Some(spec) = self.snapshot.as_ref().map(|s| s.spec) else {
            return;
        };
        let Some(bounds) = self.slider_bounds.borrow().get(&drag.kind).copied() else {
            return;
        };
        let ratio = ratio_from_x(bounds, mouse_x);
        let next_val = value_from_ratio(drag.kind, ratio, spec);
        if next_val != drag.preview_value {
            drag.preview_value = next_val;
            self.active_drag = Some(drag);
            cx.notify();
        }
    }

    pub fn commit_slider_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.active_drag.take() else {
            return;
        };
        let Some(snap) = self.snapshot.clone() else {
            cx.notify();
            return;
        };

        match drag.kind {
            SliderKind::DpiX | SliderKind::DpiY => {
                let stage_idx = (snap.dpi.active_stage as usize).min(DPI_MAX_STAGES - 1);
                let cur = snap.dpi.stages[stage_idx];
                let split_xy =
                    snap.spec.independent_xy && (self.independent_xy || cur.independent_xy());
                let target = drag.preview_value as u16;
                let (nx, ny) = if !split_xy {
                    (target, target)
                } else if drag.kind == SliderKind::DpiX {
                    (target, cur.y)
                } else {
                    (cur.x, target)
                };
                if nx != cur.x || ny != cur.y {
                    self.send_command(
                        DeviceCommand::SetDpiStage {
                            stage: stage_idx as u8,
                            x: nx,
                            y: ny,
                        },
                        cx,
                    );
                } else {
                    cx.notify();
                }
            }
            SliderKind::SensorAngle => {
                let angle = drag.preview_value as i8;
                if angle != snap.performance.sensor_angle {
                    self.send_command(DeviceCommand::SetSensorAngle(angle), cx);
                } else {
                    cx.notify();
                }
            }
            SliderKind::LiftOffDistance => {
                let step = drag.preview_value as u8;
                if step != snap.performance.lod_step {
                    self.send_command(DeviceCommand::SetLodStep(step), cx);
                } else {
                    cx.notify();
                }
            }
            SliderKind::DebouncePress => {
                let ms = drag.preview_value.clamp(0, DEBOUNCE_MAX_MS as i32) as u8;
                if ms != snap.performance.debounce_press_ms {
                    self.send_command(DeviceCommand::SetDebouncePress(ms), cx);
                } else {
                    cx.notify();
                }
            }
            SliderKind::DebounceRelease => {
                let ms = drag.preview_value.clamp(0, DEBOUNCE_MAX_MS as i32) as u8;
                if ms != snap.performance.debounce_release_ms {
                    self.send_command(DeviceCommand::SetDebounceRelease(ms), cx);
                } else {
                    cx.notify();
                }
            }
        }
    }

    fn drain_worker_events(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Ok(evt) = self.worker.rx.try_recv() {
            changed = true;
            match evt {
                DeviceEvent::Connected { snapshot, devices } => {
                    let active_idx = snapshot.dpi.active_stage as usize;
                    self.independent_xy = snapshot.spec.independent_xy
                        && snapshot
                            .dpi
                            .stages
                            .get(active_idx)
                            .is_some_and(|st| st.independent_xy());
                    if !snapshot.buttons.iter().any(|(b, _)| *b == self.selected_button)
                        && let Some(&(first_btn, _)) = snapshot.buttons.first()
                    {
                        self.selected_button = first_btn;
                    }
                    self.available_devices = devices;
                    self.telemetry = snapshot.telemetry;
                    self.permission_blocked = None;
                    self.manual_cmd_selection = None;
                    self.manual_cmd_selecting = false;
                    self.manual_cmd_layout.borrow_mut().take();
                    self.installing_udev = false;
                    self.status_notice = Some(format!(
                        "Connected to Rapoo {} ({}) — Profile {}",
                        snapshot.spec.model,
                        snapshot.connection_mode.label(),
                        snapshot.active_profile + 1
                    ));
                    self.status_error = None;
                    self.disconnect_reason = None;
                    self.snapshot = Some(snapshot);
                }
                DeviceEvent::DevicesChanged(devices) => {
                    self.available_devices = devices;
                }
                DeviceEvent::Disconnected { reason, devices } => {
                    self.available_devices = devices;
                    self.snapshot = None;
                    self.telemetry = None;
                    self.editing_profile = None;
                    self.rename_draft.clear();
                    self.disconnect_reason = reason;
                    if self.permission_blocked.is_none() {
                        self.status_notice =
                            Some("Disconnected — waiting for Rapoo mouse…".to_string());
                    }
                }
                DeviceEvent::PermissionRequired(blocked) => {
                    self.snapshot = None;
                    self.status_notice = Some(format!(
                        "Detected Rapoo {} ({}) — Linux hidraw permission required",
                        blocked.model_name,
                        blocked.pid_summary()
                    ));
                    self.permission_blocked = Some(blocked);
                }
                DeviceEvent::UdevInstallResult(res) => {
                    self.installing_udev = false;
                    match res {
                        Ok(msg) => {
                            self.status_error = None;
                            self.status_notice = Some(msg);
                        }
                        Err(err) => {
                            self.status_error = Some(err);
                        }
                    }
                }
                DeviceEvent::StateUpdated { snapshot, notice } => {
                    self.telemetry = snapshot.telemetry.or(self.telemetry);
                    self.snapshot = Some(snapshot);
                    self.status_error = None;
                    if let Some(msg) = notice {
                        self.status_notice = Some(msg);
                    }
                }
                DeviceEvent::Telemetry(t) => {
                    self.telemetry = Some(t);
                    if let Some(ref mut snap) = self.snapshot {
                        snap.telemetry = Some(t);
                        if (t.active_dpi_stage as usize) < snap.dpi.stages.len() {
                            snap.dpi.active_stage = t.active_dpi_stage;
                        }
                        if let Some(rate) = t.polling_rate {
                            snap.performance.polling_rate = rate;
                        }
                    }
                }
                DeviceEvent::Error(msg) => {
                    self.status_error = Some(msg);
                }
            }
        }
        if let Some(until) = self.manual_cmd_copied_until
            && Instant::now() >= until
        {
            self.manual_cmd_copied_until = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let connected = self.snapshot.is_some();
        let title = match self.snapshot.as_ref() {
            Some(snap) => format!("Rapoo {}", snap.spec.model),
            None => "Rapoo Mouse Configurator".to_string(),
        };
        let conn_label = match self.snapshot.as_ref() {
            Some(snap) => snap.connection_mode.label(),
            None if self.permission_blocked.is_some() => "Permission Needed",
            None => "Disconnected",
        };
        let conn_dot = if connected {
            Theme::success()
        } else if self.permission_blocked.is_some() {
            Theme::warning()
        } else {
            Theme::danger()
        };

        let mut profile_bar = div().flex().items_center().flex_wrap().gap_1();
        if let Some(snap) = self.snapshot.as_ref()
            && snap.spec.profile_slots > 1
        {
            profile_bar = profile_bar.child(
                div()
                    .text_xs()
                    .text_color(Theme::text_muted())
                    .mr_1()
                    .child("Profile:"),
            );
            for prof in &snap.profiles {
                let slot = prof.index;
                let is_active = snap.active_profile == slot;
                let default_name = format!("Profile {}", slot + 1);
                let label = if prof.name != default_name {
                    let short: String = prof.name.chars().take(16).collect();
                    format!("{}: {short}", slot + 1)
                } else {
                    format!("P{}", slot + 1)
                };
                profile_bar = profile_bar.child(
                    div()
                        .id(("profile-slot", slot as usize))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .bg(if is_active {
                            Theme::accent()
                        } else {
                            Theme::bg_elevated()
                        })
                        .border_1()
                        .border_color(if is_active {
                            Theme::accent()
                        } else {
                            Theme::border()
                        })
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_active {
                            rgb(0xFFFFFF)
                        } else {
                            Theme::text_secondary()
                        })
                        .cursor_pointer()
                        .hover(|s| s.border_color(Theme::accent()))
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.cancel_profile_rename(cx);
                            this.send_command(DeviceCommand::SwitchProfile(slot), cx);
                        }))
                        .child(label),
                );
            }

            let active_slot = snap.active_profile;
            let is_editing = self.editing_profile == Some(active_slot);
            profile_bar = profile_bar.child(
                div()
                    .id("profile-rename-toggle")
                    .ml_1()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(if is_editing {
                        Theme::accent_soft()
                    } else {
                        Theme::bg_elevated()
                    })
                    .border_1()
                    .border_color(if is_editing {
                        Theme::accent()
                    } else {
                        Theme::border()
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_editing {
                        rgb(0xFFFFFF)
                    } else {
                        Theme::text_secondary()
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(Theme::accent()))
                    .on_click(cx.listener(move |this, _ev, win, cx| {
                        if this.editing_profile == Some(active_slot) {
                            this.cancel_profile_rename(cx);
                        } else {
                            this.begin_profile_rename(active_slot, win, cx);
                        }
                    }))
                    .child("Rename"),
            );
        }

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_3()
            .bg(Theme::bg_sidebar())
            .border_b_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .bg(Theme::bg_elevated())
                            .border_1()
                            .border_color(Theme::border())
                            .child(div().size(px(7.0)).rounded_full().bg(conn_dot))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_secondary())
                                    .child(conn_label),
                            ),
                    ),
            )
            .child(profile_bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(battery_badge(self.telemetry, connected))
                    .child(
                        pill_button(
                            "header-refresh",
                            if connected { "Sync" } else { "Reconnect" },
                            false,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            if connected {
                                this.send_command(DeviceCommand::Refresh, cx);
                            } else {
                                this.send_command(DeviceCommand::Reconnect, cx);
                            }
                        })),
                    ),
            )
    }

    /// Compact switcher bar shown *only* when 2 or more Rapoo mice are connected.
    fn render_device_picker(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.available_devices.len() <= 1 {
            return None;
        }

        let active_path = self.snapshot.as_ref().map(|s| s.path.as_str());
        let labels = DetectedDevice::display_labels(&self.available_devices);

        let mut pills = div().flex().items_center().flex_wrap().gap_2();
        for (idx, (dev, label)) in self
            .available_devices
            .iter()
            .zip(labels)
            .enumerate()
        {
            let is_active = active_path == Some(dev.path.as_str());
            let target_path = dev.path.clone();
            pills = pills.child(
                div()
                    .id(("device-picker-item", idx))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(if is_active {
                        Theme::accent_soft()
                    } else {
                        Theme::bg_elevated()
                    })
                    .border_1()
                    .border_color(if is_active {
                        Theme::accent()
                    } else {
                        Theme::border()
                    })
                    .text_xs()
                    .font_weight(if is_active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if is_active {
                        rgb(0xFFFFFF)
                    } else {
                        Theme::text_secondary()
                    })
                    .cursor_pointer()
                    .hover(|s| s.border_color(Theme::accent()))
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        this.send_command(DeviceCommand::SelectDevice(target_path.clone()), cx);
                    }))
                    .child(div().size(px(6.0)).rounded_full().bg(if is_active {
                        Theme::accent()
                    } else {
                        Theme::text_muted()
                    }))
                    .child(label),
            );
        }

        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_5()
                .py_2()
                .bg(Theme::bg_card())
                .border_b_1()
                .border_color(Theme::border())
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Theme::text_muted())
                        .child(format!("Devices ({}):", self.available_devices.len())),
                )
                .child(pills),
        )
    }

    /// Inline rename bar shown below the header while renaming an onboard profile slot.
    fn render_profile_rename_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let slot = self.editing_profile?;
        self.snapshot.as_ref()?;

        let bytes_used = self.rename_draft.len();
        let cursor = self.rename_cursor.min(bytes_used);

        let input_content = if self.rename_draft.is_empty() {
            div()
                .flex()
                .items_center()
                .child(div().w(px(1.5)).h(px(14.0)).bg(Theme::accent()))
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .child(format!("Profile {} (type a name or leave blank to reset)", slot + 1)),
                )
        } else if self.rename_select_all {
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .px_0p5()
                        .rounded_sm()
                        .bg(Theme::accent())
                        .text_xs()
                        .text_color(rgb(0xFFFFFF))
                        .child(self.rename_draft.clone()),
                )
        } else {
            let before = self.rename_draft[..cursor].to_string();
            let after = self.rename_draft[cursor..].to_string();
            div()
                .flex()
                .items_center()
                .text_xs()
                .text_color(Theme::text_primary())
                .when(!before.is_empty(), |this| this.child(before))
                .child(div().w(px(1.5)).h(px(14.0)).bg(Theme::accent()))
                .when(!after.is_empty(), |this| this.child(after))
        };

        Some(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_5()
                .py_2()
                .bg(Theme::bg_card())
                .border_b_1()
                .border_color(Theme::accent())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Theme::text_primary())
                                .child(format!("Rename Profile {}:", slot + 1)),
                        )
                        .child(
                            div()
                                .id("profile-rename-input")
                                .track_focus(&self.rename_focus_handle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .w(px(300.0))
                                .px_2p5()
                                .py_1p5()
                                .rounded_md()
                                .bg(Theme::bg_canvas())
                                .border_1()
                                .border_color(Theme::accent())
                                .cursor(CursorStyle::IBeam)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _ev: &MouseDownEvent, win, cx| {
                                        win.focus(&this.rename_focus_handle, cx);
                                        this.rename_select_all = false;
                                        this.rename_cursor = this.rename_draft.len();
                                        cx.notify();
                                    }),
                                )
                                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _win, cx| {
                                    this.handle_rename_key_down(ev, cx);
                                }))
                                .child(input_content)
                                .child(
                                    div()
                                        .ml_2()
                                        .text_xs()
                                        .text_color(if bytes_used >= PROFILE_NAME_MAX_BYTES {
                                            Theme::warning()
                                        } else {
                                            Theme::text_muted()
                                        })
                                        .child(format!("{bytes_used}/{PROFILE_NAME_MAX_BYTES} B")),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            pill_button("profile-rename-save", "Save", true).on_click(
                                cx.listener(|this, _ev, _win, cx| {
                                    this.commit_profile_rename(cx);
                                }),
                            ),
                        )
                        .child(
                            pill_button("profile-rename-reset", "Reset Default", false).on_click(
                                cx.listener(|this, _ev, _win, cx| {
                                    this.reset_profile_rename(cx);
                                }),
                            ),
                        )
                        .child(
                            pill_button("profile-rename-cancel", "Cancel", false).on_click(
                                cx.listener(|this, _ev, _win, cx| {
                                    this.cancel_profile_rename(cx);
                                }),
                            ),
                        ),
                ),
        )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> Div {
        let mut nav = div().flex().flex_col().gap_1p5();
        for (i, tab) in ActiveTab::ALL.iter().copied().enumerate() {
            let active = self.active_tab == tab;
            let badge: Option<String> = self.snapshot.as_ref().map(|snap| match tab {
                ActiveTab::Dpi => {
                    let st = snap.dpi.stages[(snap.dpi.active_stage as usize).min(6)];
                    format!("{} DPI", st.x)
                }
                ActiveTab::Performance => format!("{} Hz", snap.performance.polling_rate.hz()),
                ActiveTab::Buttons => format!("{} keys", snap.buttons.len()),
            });

            nav = nav.child(
                div()
                    .id(("nav-tab", i))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2p5()
                    .rounded_md()
                    .bg(if active {
                        Theme::accent_soft()
                    } else {
                        Theme::bg_sidebar()
                    })
                    .border_1()
                    .border_color(if active {
                        Theme::accent()
                    } else {
                        Theme::bg_sidebar()
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::bg_elevated()))
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                rgb(0xFFFFFF)
                            } else {
                                Theme::text_secondary()
                            })
                            .child(tab.label()),
                    )
                    .when_some(badge, |this, b| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(if active {
                                    Theme::accent()
                                } else {
                                    Theme::text_muted()
                                })
                                .child(b),
                        )
                    }),
            );
        }

        div()
            .flex()
            .flex_col()
            .justify_between()
            .w(px(210.0))
            .flex_shrink_0()
            .p_3()
            .bg(Theme::bg_sidebar())
            .border_r_1()
            .border_color(Theme::border())
            .child(nav)
            .child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child("Direct Onboard Flash"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(Theme::text_muted())
                            .child("All settings write directly to mouse EEPROM and persist without running in the background."),
                    ),
            )
    }

    fn render_permission_prompt(
        &self,
        blocked: &PermissionBlockedDevice,
        cx: &mut Context<Self>,
    ) -> Div {
        let blocked_clone = blocked.clone();
        let installing = self.installing_udev;

        let manual_cmd = blocked.manual_command.clone();
        let manual_cmd_for_btn = manual_cmd.clone();
        let copied_recently = self
            .manual_cmd_copied_until
            .is_some_and(|until| Instant::now() < until);

        let mut styled_cmd = StyledText::new(manual_cmd.clone());
        if let Some(sel) = self.manual_cmd_selected_range(&manual_cmd) {
            styled_cmd = styled_cmd.with_highlights([(
                sel,
                HighlightStyle {
                    background_color: Some(Theme::accent().into()),
                    color: Some(rgb(0xFFFFFF).into()),
                    ..Default::default()
                },
            )]);
        }
        *self.manual_cmd_layout.borrow_mut() = Some(styled_cmd.layout().clone());

        let prompt = card()
            .max_w(px(720.0))
            .p_6()
            .gap_4()
            .border_color(Theme::warning())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child(format!(
                                "Linux HID Permission Required — Rapoo {}",
                                blocked.model_name
                            )),
                    )
                    .child(
                        div()
                            .px_2p5()
                            .py_1()
                            .rounded_full()
                            .bg(Theme::warning_soft())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::warning())
                            .child(blocked.pid_summary()),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(Theme::text_secondary())
                    .child(format!(
                        "Detected your Rapoo {} mouse, but Linux blocks non-root access to /dev/hidraw* by default. Click below to install a minimal udev rule strictly for this mouse (/etc/udev/rules.d/{}):",
                        blocked.model_name, blocked.rule_filename
                    )),
            )
            .child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(Theme::bg_canvas())
                    .border_1()
                    .border_color(Theme::border())
                    .text_xs()
                    .text_color(Theme::text_primary())
                    .child(blocked.rule_contents.trim().to_string()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        pill_button(
                            "install-udev-btn",
                            if installing {
                                "Installing udev Rule…".to_string()
                            } else {
                                format!("Install udev Rule for Rapoo {}", blocked.model_name)
                            },
                            true,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            if !this.installing_udev {
                                this.send_command(
                                    DeviceCommand::InstallUdevRules(blocked_clone.clone()),
                                    cx,
                                );
                            }
                        })),
                    )
                    .child(
                        pill_button("retry-after-udev", "Retry Connection", false).on_click(
                            cx.listener(|this, _ev, _win, cx| {
                                this.send_command(DeviceCommand::Reconnect, cx);
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(Theme::text_muted())
                                    .child("Or install manually from a terminal (select + Ctrl+C, double-click, or use Copy):"),
                            )
                            .child(
                                pill_button(
                                    "copy-manual-cmd",
                                    if copied_recently {
                                        "Copied!"
                                    } else {
                                        "Copy Command"
                                    },
                                    copied_recently,
                                )
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.copy_text_to_clipboard(
                                        manual_cmd_for_btn.clone(),
                                        "Copied terminal command to clipboard",
                                        cx,
                                    );
                                })),
                            ),
                    )
                    .child(
                        div()
                            .id("manual-udev-cmd-box")
                            .track_focus(&self.focus_handle)
                            .p_2p5()
                            .rounded_md()
                            .bg(Theme::bg_canvas())
                            .border_1()
                            .border_color(Theme::border())
                            .cursor(CursorStyle::IBeam)
                            .text_xs()
                            .text_color(Theme::text_secondary())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, win, cx| {
                                    this.begin_manual_cmd_select(ev, win, cx);
                                }),
                            )
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _win, cx| {
                                this.handle_manual_cmd_key_down(ev, cx);
                            }))
                            .child(styled_cmd),
                    ),
            );

        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_6()
            .child(prompt)
    }

    fn render_disconnected_state(&self, cx: &mut Context<Self>) -> Div {
        if let Some(ref blocked) = self.permission_blocked {
            return self.render_permission_prompt(blocked, cx);
        }

        let mut box_view = card()
            .max_w(px(580.0))
            .p_6()
            .gap_4()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .text_color(Theme::text_primary())
                    .child("Waiting for a Rapoo Mouse"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(Theme::text_secondary())
                    .child(format!(
                        "Connect any supported Rapoo mouse ({} hub.rapoo.com models supported, wired or 2.4 GHz wireless). If your mouse is asleep, move or click it to wake the radio.",
                        MOUSE_CATALOG.len()
                    )),
            );

        if let Some(ref reason) = self.disconnect_reason {
            box_view = box_view.child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(Theme::danger_soft())
                    .border_1()
                    .border_color(Theme::danger())
                    .text_xs()
                    .text_color(Theme::danger())
                    .child(reason.clone()),
            );
        }

        box_view = box_view.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    pill_button("retry-connect", "Scan Now", true).on_click(cx.listener(
                        |this, _ev, _win, cx| {
                            this.send_command(DeviceCommand::Reconnect, cx);
                        },
                    )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(Theme::text_muted())
                        .child("Linux permissions are auto-detected if a Rapoo mouse is blocked."),
                ),
        );

        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_6()
            .child(box_view)
    }

    fn render_footer(&self) -> Div {
        let (msg, color) = if let Some(ref err) = self.status_error {
            (err.clone(), Theme::danger())
        } else if let Some(ref notice) = self.status_notice {
            (notice.clone(), Theme::text_secondary())
        } else {
            ("Ready".to_string(), Theme::text_muted())
        };

        let right_label = match self.snapshot.as_ref() {
            Some(snap) => format!(
                "{} · {:04X}:{:04X}",
                snap.spec.driver.label(),
                snap.spec.vid,
                snap.pid
            ),
            None => format!("{} Rapoo models supported", MOUSE_CATALOG.len()),
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_2()
            .bg(Theme::bg_sidebar())
            .border_t_1()
            .border_color(Theme::border())
            .child(div().text_xs().text_color(color).child(msg))
            .child(
                div()
                    .text_xs()
                    .text_color(Theme::text_muted())
                    .child(right_label),
            )
    }
}

impl Drop for RapooApp {
    fn drop(&mut self) {
        let _ = self.worker.tx.send(DeviceCommand::Shutdown);
    }
}

impl Render for RapooApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main_content = match self.snapshot.clone() {
            Some(snap) => {
                let inner = match self.active_tab {
                    ActiveTab::Dpi => render_dpi_view(self, &snap, cx),
                    ActiveTab::Performance => render_perf_view(self, &snap, cx),
                    ActiveTab::Buttons => render_buttons_view(self, &snap, cx),
                };
                div()
                    .id("main-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_5()
                    .child(inner)
                    .into_any_element()
            }
            None => self.render_disconnected_state(cx).into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(Theme::bg_canvas())
            .text_color(Theme::text_primary())
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                this.update_slider_drag(ev.position.x, cx);
                this.update_manual_cmd_select(ev.position, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    this.commit_slider_drag(cx);
                    this.finish_manual_cmd_select(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    this.commit_slider_drag(cx);
                    this.finish_manual_cmd_select(cx);
                }),
            )
            .child(self.render_header(cx))
            .when_some(self.render_device_picker(cx), |this, picker| {
                this.child(picker)
            })
            .when_some(self.render_profile_rename_bar(cx), |this, bar| {
                this.child(bar)
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_sidebar(cx))
                    .child(main_content),
            )
            .child(self.render_footer())
    }
}
