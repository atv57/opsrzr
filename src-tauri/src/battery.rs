//! Background battery-poll loop (~60s): reads level + charging for every
//! currently-open, battery-capable device, emits `battery-updated`, updates
//! the tray tooltip, and fires a once-per-discharge-cycle low-battery
//! notification.
//!
//! On a wired-only setup (no battery-capable device open) the loop simply
//! finds nothing to do each tick and idles harmlessly. A failed read (the
//! attached DA V2 Mini is known to occasionally NACK with status 0xfc/0x05)
//! is logged and skipped for that cycle — never treated as fatal or as the
//! device having disappeared (hotplug polling owns that).

use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::image::Image;
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::device_manager::DeviceManager;
use crate::dto::BatteryDto;
use crate::tray::{update_tray_tooltip, TooltipDevice, TRAY_ID};

const POLL_INTERVAL: Duration = Duration::from_secs(60);
const LOW_BATTERY_THRESHOLD: u8 = 15;

const TASKBAR_ICON_SIZE: usize = 32;
const DIGIT_ROWS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

fn paint_rect(
    rgba: &mut [u8],
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
    color: [u8; 4],
) {
    for y in top..bottom.min(TASKBAR_ICON_SIZE) {
        for x in left..right.min(TASKBAR_ICON_SIZE) {
            let offset = (y * TASKBAR_ICON_SIZE + x) * 4;
            rgba[offset..offset + 4].copy_from_slice(&color);
        }
    }
}

fn paint_digit(rgba: &mut [u8], digit: u8, left: usize, top: usize, color: [u8; 4]) {
    const SCALE: usize = 2;
    for (row, bits) in DIGIT_ROWS[usize::from(digit)].iter().copied().enumerate() {
        for column in 0..3 {
            if bits & (1 << (2 - column)) != 0 {
                let x = left + column * SCALE;
                let y = top + row * SCALE;
                paint_rect(rgba, x, y, x + SCALE, y + SCALE, color);
            }
        }
    }
}

/// Render a compact battery with its numeric percentage. A fixed bitmap font
/// keeps the icon deterministic and avoids a font/rendering dependency.
fn taskbar_battery_icon(level_percent: u8, charging: bool) -> Image<'static> {
    const INNER_LEFT: usize = 4;
    const INNER_WIDTH: usize = 22;
    const GLYPH_WIDTH: usize = 6;
    const GLYPH_GAP: usize = 1;

    let level = level_percent.min(100);
    let mut rgba = vec![0; TASKBAR_ICON_SIZE * TASKBAR_ICON_SIZE * 4];

    paint_rect(&mut rgba, 2, 4, 28, 28, [238, 242, 247, 255]);
    paint_rect(&mut rgba, 4, 6, 26, 26, [20, 24, 30, 255]);
    paint_rect(&mut rgba, 28, 11, 31, 21, [238, 242, 247, 255]);

    let fill_color = if charging {
        [42, 201, 151, 255]
    } else if level <= LOW_BATTERY_THRESHOLD {
        [230, 76, 86, 255]
    } else if level <= 40 {
        [238, 169, 55, 255]
    } else {
        [42, 201, 151, 255]
    };
    let fill_width = (INNER_WIDTH * usize::from(level) + 99) / 100;
    paint_rect(
        &mut rgba,
        INNER_LEFT,
        6,
        INNER_LEFT + fill_width,
        26,
        fill_color,
    );

    let (digits, digit_count) = if level == 100 {
        ([1, 0, 0], 3)
    } else if level >= 10 {
        ([level / 10, level % 10, 0], 2)
    } else {
        ([level, 0, 0], 1)
    };
    let text_width = digit_count * GLYPH_WIDTH + (digit_count - 1) * GLYPH_GAP;
    let text_left = (TASKBAR_ICON_SIZE - text_width) / 2;
    for (index, digit) in digits.iter().copied().take(digit_count).enumerate() {
        let x = text_left + index * (GLYPH_WIDTH + GLYPH_GAP);
        paint_digit(&mut rgba, digit, x + 1, 12, [0, 0, 0, 210]);
        paint_digit(&mut rgba, digit, x, 11, [255, 255, 255, 255]);
    }

    Image::new_owned(rgba, TASKBAR_ICON_SIZE as u32, TASKBAR_ICON_SIZE as u32)
}

/// Choose the lowest live battery reading so the taskbar always surfaces the
/// device that needs attention first when several wireless devices are open.
fn taskbar_battery(devices: &[TooltipDevice]) -> Option<BatteryDto> {
    devices
        .iter()
        .filter_map(|device| device.battery)
        .min_by_key(|battery| battery.level_percent)
}

/// Mirror the most actionable device battery across Windows status surfaces.
/// The taskbar icon and system-tray icon carry the numeric percentage, the
/// progress bar gives an at-a-glance level, and the title exposes the exact
/// state to accessibility tools and the taskbar hover preview.
pub(crate) fn update_battery_surfaces(app: &AppHandle, devices: &[TooltipDevice]) {
    let battery = taskbar_battery(devices);
    let icon = match battery {
        Some(BatteryDto {
            level_percent,
            charging,
        }) => Some(taskbar_battery_icon(level_percent, charging)),
        None => app.default_window_icon().cloned(),
    };

    if let (Some(tray), Some(icon)) = (app.tray_by_id(TRAY_ID), icon.as_ref()) {
        if let Err(err) = tray.set_icon(Some(icon.clone())) {
            eprintln!("opsrzr: failed to update system-tray battery icon: {err}");
        }
    }

    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Some(icon) = icon {
        if let Err(err) = window.set_icon(icon) {
            eprintln!("opsrzr: failed to update taskbar battery icon: {err}");
        }
    }

    let (progress_state, title) = match battery {
        Some(BatteryDto {
            level_percent,
            charging,
        }) => {
            let status = if level_percent <= LOW_BATTERY_THRESHOLD && !charging {
                ProgressBarStatus::Error
            } else {
                ProgressBarStatus::Normal
            };
            let suffix = if charging { " (charging)" } else { "" };
            (
                ProgressBarState {
                    status: Some(status),
                    progress: Some(u64::from(level_percent.min(100))),
                },
                format!("opsrzr — battery {level_percent}%{suffix}"),
            )
        }
        None => (
            ProgressBarState {
                status: Some(ProgressBarStatus::None),
                progress: None,
            },
            "opsrzr".to_string(),
        ),
    };

    if let Err(err) = window.set_progress_bar(progress_state) {
        eprintln!("opsrzr: failed to update taskbar battery progress: {err}");
    }
    if let Err(err) = window.set_title(&title) {
        eprintln!("opsrzr: failed to update taskbar battery title: {err}");
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatteryUpdatedPayload {
    pid: u16,
    level_percent: u8,
    charging: bool,
}

/// Spawn the background battery-poll thread.
pub fn spawn_battery_loop(app: AppHandle) {
    thread::spawn(move || loop {
        poll_once(&app);
        thread::sleep(POLL_INTERVAL);
    });
}

pub(crate) fn poll_once(app: &AppHandle) {
    let mgr = app.state::<DeviceManager>();

    let pids = mgr.battery_capable_open_pids();

    for pid in pids {
        // Each `read_battery` call locks only that pid's own device mutex
        // for the blocking HID round-trip — never the whole manager — so a
        // slow or NACKing device here never stalls `list_devices` /
        // `get_battery` commands, or reads for other pids.
        let outcome = match mgr.read_battery(pid) {
            Ok(Some(reading)) => {
                let notify = mgr.should_notify_low_battery(
                    pid,
                    reading.level_percent,
                    LOW_BATTERY_THRESHOLD,
                );
                Some((reading, notify))
            }
            Ok(None) => None,
            Err(err) => {
                eprintln!(
                    "opsrzr: battery read failed for pid {pid:#06x}, skipping this cycle: {err}"
                );
                None
            }
        };

        let Some((
            BatteryDto {
                level_percent,
                charging,
            },
            notify,
        )) = outcome
        else {
            continue;
        };

        if let Err(err) = app.emit(
            "battery-updated",
            BatteryUpdatedPayload {
                pid,
                level_percent,
                charging,
            },
        ) {
            eprintln!("opsrzr: failed to emit battery-updated for pid {pid:#06x}: {err}");
        }

        // Shared with the hotplug loop via `tray::format_tooltip` so both
        // stay consistent (see tray.rs doc comment).
        let tooltip_devices = mgr.tooltip_devices();
        update_tray_tooltip(app, &tooltip_devices);
        update_battery_surfaces(app, &tooltip_devices);

        if notify && !charging {
            notify_low_battery(app, level_percent);
        }
    }
}

fn notify_low_battery(app: &AppHandle, level_percent: u8) {
    if let Err(err) = app
        .notification()
        .builder()
        .title("opsrzr")
        .body(format!("Battery low: {level_percent}%"))
        .show()
    {
        eprintln!("opsrzr: failed to show low-battery notification: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, level_percent: Option<u8>, charging: bool) -> TooltipDevice {
        TooltipDevice {
            name: name.to_string(),
            battery: level_percent.map(|level_percent| BatteryDto {
                level_percent,
                charging,
            }),
        }
    }

    #[test]
    fn taskbar_surfaces_lowest_available_battery() {
        let devices = [
            device("wired", None, false),
            device("mouse", Some(72), false),
            device("headset", Some(18), true),
        ];
        assert_eq!(
            taskbar_battery(&devices),
            Some(BatteryDto {
                level_percent: 18,
                charging: true,
            })
        );
    }

    #[test]
    fn taskbar_has_no_battery_without_live_readings() {
        assert_eq!(taskbar_battery(&[device("wired", None, false)]), None);
    }
}
