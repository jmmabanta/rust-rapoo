use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use hidapi::HidApi;
use log::{debug, error, info, warn};

use crate::device::udev::{PermissionBlockedDevice, install_udev_rule};
use crate::device::{DetectedDevice, DeviceError, RapooDevice};
use crate::protocol::{
    ButtonAction, CommProtocol, DeviceSnapshot, PhysicalButton, PollingRate, RfStrategy,
    TelemetrySnapshot, clamp_dpi_for,
};

/// Commands sent from the GPUI thread to the dedicated HID worker thread.
#[derive(Debug, Clone)]
pub enum DeviceCommand {
    Reconnect,
    Refresh,
    SelectDevice(String),
    InstallUdevRules(PermissionBlockedDevice),
    SwitchProfile(u8),
    RenameProfile { slot: u8, name: String },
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
    Connected {
        snapshot: DeviceSnapshot,
        devices: Vec<DetectedDevice>,
    },
    DevicesChanged(Vec<DetectedDevice>),
    Disconnected {
        reason: Option<String>,
        devices: Vec<DetectedDevice>,
    },
    PermissionRequired(PermissionBlockedDevice),
    UdevInstallResult(Result<String, String>),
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

    let mut device: Option<RapooDevice> = None;
    let mut snapshot: Option<DeviceSnapshot> = None;
    let mut available_devices: Vec<DetectedDevice> = Vec::new();
    let mut preferred_path: Option<String> = None;
    let mut last_telemetry: Option<TelemetrySnapshot> = None;
    let mut last_scan = Instant::now() - Duration::from_secs(10);
    let mut last_hotplug_check = Instant::now();
    let mut last_active_bat_poll = Instant::now();

    loop {
        // 1. Auto-connect when disconnected.
        if device.is_none() && last_scan.elapsed() >= Duration::from_millis(1500) {
            last_scan = Instant::now();
            match RapooDevice::open_preferred(&mut api, preferred_path.as_deref()) {
                Ok((dev, devices)) => {
                    available_devices = devices;
                    match dev.read_full_snapshot(last_telemetry) {
                        Ok(snap) => {
                            info!("Connected and loaded Rapoo {} snapshot", snap.spec.model);
                            preferred_path = Some(snap.path.clone());
                            snapshot = Some(snap.clone());
                            device = Some(dev);
                            let _ = evt_tx.send(DeviceEvent::Connected {
                                snapshot: snap,
                                devices: available_devices.clone(),
                            });
                        }
                        Err(err) => {
                            warn!(
                                "Opened Rapoo {} but initial EEPROM read failed: {}",
                                dev.spec().model,
                                err
                            );
                            let _ = evt_tx.send(DeviceEvent::Disconnected {
                                reason: Some(format!(
                                    "Rapoo {} asleep or unreachable: {err}",
                                    dev.spec().model
                                )),
                                devices: available_devices.clone(),
                            });
                        }
                    }
                }
                Err(DeviceError::NotFound) => {
                    if !available_devices.is_empty() {
                        available_devices.clear();
                        let _ = evt_tx.send(DeviceEvent::DevicesChanged(Vec::new()));
                    }
                }
                Err(DeviceError::PermissionBlocked(blocked)) => {
                    warn!(
                        "Linux hidraw permission denied for Rapoo {} ({})",
                        blocked.model_name,
                        blocked.pid_summary()
                    );
                    let _ = evt_tx.send(DeviceEvent::PermissionRequired(*blocked));
                }
                Err(err) => {
                    warn!("Failed to open Rapoo mouse: {}", err);
                    let _ = evt_tx.send(DeviceEvent::Disconnected {
                        reason: Some(err.to_string()),
                        devices: available_devices.clone(),
                    });
                }
            }
        }

        // 2. While connected, periodically refresh connected mice and watch for unplug.
        if let Some(ref dev) = device
            && last_hotplug_check.elapsed() >= Duration::from_secs(2)
        {
            last_hotplug_check = Instant::now();
            if let Ok(fresh_devices) = RapooDevice::enumerate(&mut api) {
                if fresh_devices != available_devices {
                    available_devices = fresh_devices;
                    let _ = evt_tx.send(DeviceEvent::DevicesChanged(available_devices.clone()));
                }
                let current_still_present =
                    available_devices.iter().any(|d| d.path == dev.path());
                if !current_still_present {
                    info!("Active mouse disconnected ({}), reconnecting...", dev.path());
                    device = None;
                    snapshot = None;
                    preferred_path = None;
                    last_telemetry = None;
                    last_scan = Instant::now() - Duration::from_secs(10);
                    let _ = evt_tx.send(DeviceEvent::Disconnected {
                        reason: None,
                        devices: available_devices.clone(),
                    });
                    continue;
                }
            }
        }

        // 3. Process any queued UI commands.
        loop {
            match cmd_rx.try_recv() {
                Ok(DeviceCommand::Shutdown) => return,
                Ok(DeviceCommand::Reconnect) => {
                    device = None;
                    snapshot = None;
                    last_telemetry = None;
                    last_scan = Instant::now() - Duration::from_secs(10);
                    break;
                }
                Ok(DeviceCommand::SelectDevice(target_path)) => {
                    if device.as_ref().is_some_and(|d| d.path() == target_path) {
                        continue;
                    }
                    info!("Switching active mouse to {}", target_path);
                    preferred_path = Some(target_path);
                    device = None;
                    snapshot = None;
                    last_telemetry = None;
                    last_scan = Instant::now() - Duration::from_secs(10);
                    break;
                }
                Ok(DeviceCommand::InstallUdevRules(blocked)) => {
                    match install_udev_rule(&blocked) {
                        Ok(()) => {
                            let _ = evt_tx.send(DeviceEvent::UdevInstallResult(Ok(format!(
                                "Installed /etc/udev/rules.d/{} for Rapoo {}. Reconnecting…",
                                blocked.rule_filename, blocked.model_name
                            ))));
                            // Trigger immediate reconnect attempt now that udevadm reloaded permissions.
                            device = None;
                            snapshot = None;
                            last_telemetry = None;
                            last_scan = Instant::now() - Duration::from_secs(10);
                        }
                        Err(err) => {
                            let _ = evt_tx.send(DeviceEvent::UdevInstallResult(Err(err)));
                        }
                    }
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
                                    devices: available_devices.clone(),
                                });
                                break;
                            } else {
                                let _ = evt_tx.send(DeviceEvent::Error(err.to_string()));
                            }
                        }
                    } else {
                        let _ = evt_tx.send(DeviceEvent::Error(
                            "No supported Rapoo mouse connected.".to_string(),
                        ));
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        // 4. Poll passive telemetry (or periodic active battery query on Telink3228C).
        if let Some(ref dev) = device {
            if last_active_bat_poll.elapsed() >= Duration::from_secs(15) {
                last_active_bat_poll = Instant::now();
                if let Ok(Some(bat)) = dev.query_active_battery() {
                    last_telemetry = Some(bat);
                    if let Some(ref mut snap) = snapshot {
                        snap.telemetry = Some(bat);
                    }
                    let _ = evt_tx.send(DeviceEvent::Telemetry(bat));
                }
            }

            match dev.poll_telemetry(60) {
                Ok(Some(telemetry)) => {
                    debug!(
                        "Telemetry: bat={}% ({:?}), dpi_stage={} ({}x{})",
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
                            && prof < snap.spec.profile_slots
                        {
                            profile_changed = true;
                        }
                    }
                    let _ = evt_tx.send(DeviceEvent::Telemetry(telemetry));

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
                        devices: available_devices.clone(),
                    });
                }
            }
        } else {
            thread::sleep(Duration::from_millis(80));
        }
    }
}

fn handle_command(
    dev: &RapooDevice,
    snap: &mut DeviceSnapshot,
    cmd: DeviceCommand,
    evt_tx: &Sender<DeviceEvent>,
) -> Result<(), DeviceError> {
    let slot = snap.active_profile;
    let spec = snap.spec;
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
        DeviceCommand::RenameProfile { slot: target, name } => {
            let saved = dev.write_profile_name(target, &name)?;
            if let Some(p) = snap.profiles.iter_mut().find(|p| p.index == target) {
                p.name = saved.clone();
            }
            let default_name = format!("Profile {}", target + 1);
            if saved == default_name {
                format!("Reset Profile {} to default name", target + 1)
            } else {
                format!("Renamed Profile {} to \"{saved}\" (saved onboard)", target + 1)
            }
        }
        DeviceCommand::SetActiveDpiStage(stage) => {
            dev.write_active_dpi_stage(slot, stage)?;
            snap.dpi.active_stage = stage.min(snap.dpi.enabled_count.saturating_sub(1));
            format!("Active DPI stage set to Stage {}", snap.dpi.active_stage + 1)
        }
        DeviceCommand::SetDpiStage { stage, x, y } => {
            let xc = clamp_dpi_for(x, spec.dpi_min, spec.dpi_max, spec.dpi_step);
            let yc = if spec.independent_xy {
                clamp_dpi_for(y, spec.dpi_min, spec.dpi_max, spec.dpi_step)
            } else {
                xc
            };
            dev.write_dpi_stage(slot, stage, xc, yc)?;
            if let Some(st) = snap.dpi.stages.get_mut(stage as usize) {
                st.x = xc;
                st.y = yc;
            }
            format!("Saved Stage {} DPI ({xc}×{yc}) to onboard memory", stage + 1)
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
            let min_t = spec.lod_min_tenths.unwrap_or(10);
            format!(
                "Lift-Off Distance saved: {:.1} mm",
                snap.performance.lod_mm_for(min_t)
            )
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
            format!(
                "Restored all {} buttons to factory defaults",
                snap.buttons.len()
            )
        }
        DeviceCommand::Reconnect
        | DeviceCommand::SelectDevice(_)
        | DeviceCommand::InstallUdevRules(_)
        | DeviceCommand::Shutdown => {
            unreachable!()
        }
    };

    let _ = evt_tx.send(DeviceEvent::StateUpdated {
        snapshot: snap.clone(),
        notice: Some(notice),
    });

    Ok(())
}
