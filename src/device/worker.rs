use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use hidapi::HidApi;
use log::{debug, error, info, warn};

use crate::device::{DeviceError, Vt3Device};
use crate::protocol::{
    ButtonAction, CommProtocol, ConnectionMode, DeviceSnapshot, PhysicalButton, PollingRate,
    RfStrategy, TelemetrySnapshot,
};

/// Commands sent from the GPUI thread to the dedicated HID worker thread.
#[derive(Debug, Clone)]
pub enum DeviceCommand {
    Reconnect,
    Refresh,
    SwitchProfile(u8),
    SetActiveDpiStage(u8),
    SetDpiStage { stage: u8, x: u16, y: u16 },
    SetEnabledDpiCount(u8),
    SetPollingRate(PollingRate),
    SetRfStrategy(RfStrategy),
    SetCommProtocol(CommProtocol),
    SetLodStep(u8),
    SetMotionSync(bool),
    SetAngleSnapping(bool),
    SetRippleControl(bool),
    SetSensorAngle(i8),
    SetDebouncePress(u8),
    SetDebounceRelease(u8),
    SetSleepTime(u8),
    SetButtonAction { button: PhysicalButton, action: ButtonAction },
    ResetAllButtons,
    Shutdown,
}

/// Events emitted by the HID worker thread back to the GPUI app.
#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Connected(DeviceSnapshot),
    Disconnected { reason: Option<String> },
    StateUpdated { snapshot: DeviceSnapshot, notice: Option<String> },
    Telemetry(TelemetrySnapshot),
    Error(String),
}

pub struct HidWorkerHandle {
    pub tx: Sender<DeviceCommand>,
    pub rx: Receiver<DeviceEvent>,
}

/// Spawn the background thread that owns `HidApi` and serializes all mouse firmware I/O.
pub fn spawn_hid_worker() -> HidWorkerHandle {
    let (cmd_tx, cmd_rx) = unbounded::<DeviceCommand>();
    let (evt_tx, evt_rx) = unbounded::<DeviceEvent>();

    thread::Builder::new()
        .name("rapoo-hid-worker".into())
        .spawn(move || worker_loop(cmd_rx, evt_tx))
        .expect("failed to spawn HID worker thread");

    HidWorkerHandle {
        tx: cmd_tx,
        rx: evt_rx,
    }
}

fn worker_loop(cmd_rx: Receiver<DeviceCommand>, evt_tx: Sender<DeviceEvent>) {
    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(err) => {
            let _ = evt_tx.send(DeviceEvent::Error(format!(
                "Failed to initialize HID subsystem: {err}"
            )));
            return;
        }
    };

    let mut device: Option<Vt3Device> = None;
    let mut snapshot: Option<DeviceSnapshot> = None;
    let mut last_telemetry: Option<TelemetrySnapshot> = None;
    let mut last_scan = Instant::now() - Duration::from_secs(10);
    let mut last_hotplug_check = Instant::now();

    loop {
        // 1. Auto-connect when disconnected.
        if device.is_none() && last_scan.elapsed() >= Duration::from_millis(1500) {
            last_scan = Instant::now();
            match Vt3Device::open(&mut api) {
                Ok(dev) => match dev.read_full_snapshot(last_telemetry) {
                    Ok(snap) => {
                        info!("Connected and loaded VT3 Gen 2 snapshot");
                        snapshot = Some(snap.clone());
                        device = Some(dev);
                        let _ = evt_tx.send(DeviceEvent::Connected(snap));
                    }
                    Err(err) => {
                        warn!("Opened VT3 Gen 2 but initial EEPROM read failed: {}", err);
                        let _ = evt_tx.send(DeviceEvent::Disconnected {
                            reason: Some(format!("Mouse asleep or unreachable: {err}")),
                        });
                    }
                },
                Err(DeviceError::NotFound) => {
                    // Normal when unplugged; stay quiet unless requested explicitly.
                }
                Err(err) => {
                    warn!("Failed to open VT3 Gen 2: {}", err);
                    let _ = evt_tx.send(DeviceEvent::Disconnected {
                        reason: Some(err.to_string()),
                    });
                }
            }
        }

        // 2. While connected, periodically check for wired <-> wireless switch or unplug.
        if let Some(ref dev) = device
            && last_hotplug_check.elapsed() >= Duration::from_secs(2)
        {
            last_hotplug_check = Instant::now();
            let switched_to_wired =
                dev.mode() == ConnectionMode::Wireless && Vt3Device::is_wired_present(&mut api);
            let current_gone = !Vt3Device::is_pid_present(&mut api, dev.pid());

            if switched_to_wired || current_gone {
                info!(
                    "USB topology changed (switched_to_wired={}, gone={}), reconnecting...",
                    switched_to_wired, current_gone
                );
                device = None;
                snapshot = None;
                last_scan = Instant::now() - Duration::from_secs(10);
                let _ = evt_tx.send(DeviceEvent::Disconnected { reason: None });
                continue;
            }
        }

        // 3. Process any queued UI commands.
        loop {
            match cmd_rx.try_recv() {
                Ok(DeviceCommand::Shutdown) => return,
                Ok(DeviceCommand::Reconnect) => {
                    device = None;
                    snapshot = None;
                    last_scan = Instant::now() - Duration::from_secs(10);
                    break;
                }
                Ok(cmd) => {
                    if let (Some(dev), Some(snap)) = (device.as_ref(), snapshot.as_mut()) {
                        if let Err(err) = handle_command(dev, snap, cmd, &evt_tx) {
                            error!("HID command failed: {}", err);
                            if matches!(err, DeviceError::Hid(_)) {
                                device = None;
                                snapshot = None;
                                let _ = evt_tx.send(DeviceEvent::Disconnected {
                                    reason: Some(err.to_string()),
                                });
                                break;
                            } else {
                                let _ = evt_tx.send(DeviceEvent::Error(err.to_string()));
                            }
                        }
                    } else {
                        let _ = evt_tx.send(DeviceEvent::Error(
                            "No Rapoo VT3 Gen 2 connected.".to_string(),
                        ));
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        // 4. Poll passive Report ID `0x07` telemetry (non-blocking 60ms wait).
        if let Some(ref dev) = device {
            match dev.poll_telemetry(60) {
                Ok(Some(telemetry)) => {
                    debug!(
                        "Telemetry 0x07: bat={}% ({:?}), dpi_stage={} ({}x{})",
                        telemetry.battery_percent,
                        telemetry.battery_status,
                        telemetry.active_dpi_stage,
                        telemetry.active_x_dpi,
                        telemetry.active_y_dpi
                    );
                    last_telemetry = Some(telemetry);
                    let mut profile_changed = false;
                    if let Some(ref mut snap) = snapshot {
                        snap.telemetry = Some(telemetry);
                        if (telemetry.active_dpi_stage as usize) < snap.dpi.stages.len() {
                            snap.dpi.active_stage = telemetry.active_dpi_stage;
                        }
                        if let Some(rate) = telemetry.polling_rate {
                            snap.performance.polling_rate = rate;
                        }
                        if let Some(prof) = telemetry.active_profile
                            && prof != snap.active_profile
                        {
                            profile_changed = true;
                        }
                    }
                    let _ = evt_tx.send(DeviceEvent::Telemetry(telemetry));

                    // If user switched onboard profile via a mouse button, reload full slot state.
                    if profile_changed
                        && let Ok(fresh) = dev.read_full_snapshot(last_telemetry)
                    {
                        snapshot = Some(fresh.clone());
                        let _ = evt_tx.send(DeviceEvent::StateUpdated {
                            snapshot: fresh,
                            notice: Some("Synced profile change from mouse".to_string()),
                        });
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    warn!("Telemetry read failed (device may have unplugged): {}", err);
                    device = None;
                    snapshot = None;
                    let _ = evt_tx.send(DeviceEvent::Disconnected {
                        reason: Some("Mouse disconnected".to_string()),
                    });
                }
            }
        } else {
            thread::sleep(Duration::from_millis(80));
        }
    }
}

fn handle_command(
    dev: &Vt3Device,
    snap: &mut DeviceSnapshot,
    cmd: DeviceCommand,
    evt_tx: &Sender<DeviceEvent>,
) -> Result<(), DeviceError> {
    let slot = snap.active_profile;
    let notice = match cmd {
        DeviceCommand::Refresh => {
            *snap = dev.read_full_snapshot(snap.telemetry)?;
            "Synced from mouse onboard memory".to_string()
        }
        DeviceCommand::SwitchProfile(new_slot) => {
            dev.set_active_profile(new_slot)?;
            *snap = dev.read_full_snapshot(snap.telemetry)?;
            format!("Switched to onboard Profile {}", snap.active_profile + 1)
        }
        DeviceCommand::SetActiveDpiStage(stage) => {
            dev.write_active_dpi_stage(slot, stage)?;
            snap.dpi.active_stage = stage.min(snap.dpi.enabled_count.saturating_sub(1));
            format!("Active DPI stage set to Stage {}", snap.dpi.active_stage + 1)
        }
        DeviceCommand::SetDpiStage { stage, x, y } => {
            dev.write_dpi_stage(slot, stage, x, y)?;
            if let Some(st) = snap.dpi.stages.get_mut(stage as usize) {
                st.x = crate::protocol::clamp_dpi(x);
                st.y = crate::protocol::clamp_dpi(y);
            }
            format!(
                "Saved Stage {} DPI ({}×{}) to onboard memory",
                stage + 1,
                crate::protocol::clamp_dpi(x),
                crate::protocol::clamp_dpi(y)
            )
        }
        DeviceCommand::SetEnabledDpiCount(count) => {
            let clamped = count.clamp(1, 7);
            dev.write_enabled_dpi_count(slot, clamped)?;
            snap.dpi.enabled_count = clamped;
            if snap.dpi.active_stage >= clamped {
                let new_active = clamped - 1;
                dev.write_active_dpi_stage(slot, new_active)?;
                snap.dpi.active_stage = new_active;
            }
            format!("Enabled DPI stages set to {clamped}")
        }
        DeviceCommand::SetPollingRate(rate) => {
            dev.write_polling_rate(slot, rate)?;
            snap.performance.polling_rate = rate;
            format!("Polling rate saved: {rate}")
        }
        DeviceCommand::SetRfStrategy(strategy) => {
            dev.write_rf_strategy(slot, strategy)?;
            snap.performance.rf_strategy = strategy;
            format!("Wireless RF Strategy saved: {}", strategy.label())
        }
        DeviceCommand::SetCommProtocol(protocol) => {
            dev.write_comm_protocol(protocol)?;
            snap.performance.comm_protocol = protocol;
            format!("Communication Protocol saved: {}", protocol.label())
        }
        DeviceCommand::SetLodStep(step) => {
            let clamped = step.clamp(1, 11);
            dev.write_lod_step(slot, clamped)?;
            snap.performance.lod_step = clamped;
            format!("Lift-Off Distance saved: {:.1} mm", snap.performance.lod_mm())
        }
        DeviceCommand::SetMotionSync(enabled) => {
            dev.write_motion_sync(slot, enabled)?;
            snap.performance.motion_sync = enabled;
            format!("Motion Sync {}", if enabled { "enabled" } else { "disabled" })
        }
        DeviceCommand::SetAngleSnapping(enabled) => {
            dev.write_linear_ripple(slot, enabled, snap.performance.ripple_control)?;
            snap.performance.angle_snapping = enabled;
            format!(
                "Angle Snapping {}",
                if enabled { "enabled" } else { "disabled" }
            )
        }
        DeviceCommand::SetRippleControl(enabled) => {
            dev.write_linear_ripple(slot, snap.performance.angle_snapping, enabled)?;
            snap.performance.ripple_control = enabled;
            format!(
                "Ripple Control {}",
                if enabled { "enabled" } else { "disabled" }
            )
        }
        DeviceCommand::SetSensorAngle(angle) => {
            let clamped = angle.clamp(-30, 30);
            dev.write_sensor_angle(slot, clamped)?;
            snap.performance.sensor_angle = clamped;
            format!("Sensor rotation saved: {clamped}°")
        }
        DeviceCommand::SetDebouncePress(ms) => {
            let clamped = ms.min(32);
            dev.write_debounce_press(slot, clamped)?;
            snap.performance.debounce_press_ms = clamped;
            format!("Press debounce saved: {clamped} ms")
        }
        DeviceCommand::SetDebounceRelease(ms) => {
            let clamped = ms.min(32);
            dev.write_debounce_release(slot, clamped)?;
            snap.performance.debounce_release_ms = clamped;
            format!("Release debounce saved: {clamped} ms")
        }
        DeviceCommand::SetSleepTime(minutes) => {
            dev.write_sleep_time(slot, minutes)?;
            snap.performance.sleep_time_min = minutes;
            if minutes == 255 {
                "Wireless sleep timer disabled".to_string()
            } else {
                format!("Sleep timer saved: {minutes} min")
            }
        }
        DeviceCommand::SetButtonAction { button, action } => {
            dev.write_button_action(slot, button, action)?;
            if let Some(entry) = snap.buttons.iter_mut().find(|(b, _)| *b == button) {
                entry.1 = action;
            }
            format!("Saved {}: {}", button.label(), action.display_label())
        }
        DeviceCommand::ResetAllButtons => {
            dev.reset_all_buttons(slot)?;
            snap.buttons = dev.read_button_map(slot)?;
            "Restored all 10 buttons to factory defaults".to_string()
        }
        DeviceCommand::Reconnect | DeviceCommand::Shutdown => unreachable!(),
    };

    let _ = evt_tx.send(DeviceEvent::StateUpdated {
        snapshot: snap.clone(),
        notice: Some(notice),
    });

    Ok(())
}
