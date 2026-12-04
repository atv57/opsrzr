use crate::catalog::{self, Capability, DeviceInfo, Kind, RAZER_VID};
use crate::protocol::{cmd, LiveEffect, Report, Status, MODE_DRIVER, MODE_NORMAL, REPORT_LEN, STORE_PERSISTENT, STORE_VOLATILE};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Duration;

const CANDIDATE_TRANSACTION_IDS: [u8; 3] = [0x1F, 0x3F, 0xFF];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("HID error: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error("device returned status {0:?}")]
    Status(Status),
    #[error("device is busy (no answer after retries)")]
    Busy,
    #[error("no control interface answered")]
    NoControlInterface,
    #[error("value out of range: {0}")]
    Range(String),
    #[error("not supported by this device")]
    Unsupported,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Dpi {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DpiStages {
    pub active: u8,
    pub stages: Vec<Dpi>,
}

pub struct Device {
    pub info: DeviceInfo,
    pub path: String,
    pub transaction_id: u8,
    handle: HidDevice,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device")
            .field("name", &self.info.name)
            .field("pid", &format_args!("{:04X}", self.info.pid))
            .field("transaction_id", &format_args!("{:#04x}", self.transaction_id))
            .finish()
    }
}

// Interfaces of one physical device share everything in the path before "&mi_".
fn physical_key(pid: u16, path: &str) -> String {
    let p = path.to_ascii_lowercase();
    let base = p.split("&mi_").next().unwrap_or(&p);
    format!("{pid:04x}|{base}")
}

fn kind_from_usage(page: u16, usage: u16) -> Kind {
    match (page, usage) {
        (0x01, 0x02) => Kind::Mouse,
        (0x01, 0x06) => Kind::Keyboard,
        _ => Kind::Unknown,
    }
}

pub fn scan(api: &mut HidApi) -> Vec<Device> {
    let _ = api.refresh_devices();
    let mut groups: BTreeMap<String, Vec<hidapi::DeviceInfo>> = BTreeMap::new();
    for d in api.device_list().filter(|d| d.vendor_id() == RAZER_VID) {
        let path = d.path().to_string_lossy().into_owned();
        groups.entry(physical_key(d.product_id(), &path)).or_default().push(d.clone());
    }

    let mut found = Vec::new();
    for (_, mut ifaces) in groups {
        ifaces.sort_by_key(|i| {
            let rank = match kind_from_usage(i.usage_page(), i.usage()) {
                Kind::Mouse => 0,
                Kind::Keyboard => 1,
                _ => 2,
            };
            (i.interface_number().max(0), rank)
        });
        let pid = ifaces[0].product_id();
        let kind_hint = ifaces
            .iter()
            .map(|i| kind_from_usage(i.usage_page(), i.usage()))
            .find(|k| *k != Kind::Unknown)
            .unwrap_or(Kind::Unknown);
        let info = catalog::lookup(pid).cloned().unwrap_or_else(|| {
            DeviceInfo::unknown(pid, ifaces[0].product_string(), kind_hint)
        });

        for iface in &ifaces {
            let Ok(handle) = iface.open_device(api) else { continue };
            // the catalog's transaction id is wrong for some devices, so try the others too
            let mut tids: Vec<u8> = info.transaction_id.into_iter().collect();
            tids.extend(CANDIDATE_TRANSACTION_IDS.iter().filter(|t| Some(**t) != info.transaction_id));
            if let Some(tid) = tids.into_iter().find(|&t| probe(&handle, t)) {
                found.push(Device {
                    info: info.clone(),
                    path: iface.path().to_string_lossy().into_owned(),
                    transaction_id: tid,
                    handle,
                });
                break;
            }
        }
    }
    found
}

fn probe(handle: &HidDevice, tid: u8) -> bool {
    matches!(exchange(handle, &cmd::firmware(tid)), Ok(r) if r.status() == Status::Ok)
}

// The device only keeps one response, so if another program talks to it at the same
// time we can read their answer instead of ours. In that case just send again.
fn exchange(handle: &HidDevice, req: &Report) -> Result<Report> {
    let mut out = [0u8; REPORT_LEN + 1];
    out[1..].copy_from_slice(&req.to_bytes());
    for _send in 0..4 {
        handle.send_feature_report(&out)?;
        for attempt in 0..6 {
            std::thread::sleep(Duration::from_millis(if attempt == 0 { 6 } else { 15 }));
            let mut buf = [0u8; REPORT_LEN + 1];
            let n = handle.get_feature_report(&mut buf)?;
            let body = if n == REPORT_LEN + 1 { &buf[1..] } else { &buf[..REPORT_LEN] };
            let Some(resp) = Report::from_bytes(body) else { continue };
            if !resp.answers(req) {
                break;
            }
            match resp.status() {
                Status::Busy | Status::New => continue,
                _ => return Ok(resp),
            }
        }
    }
    Err(Error::Busy)
}

impl Device {
    fn call(&self, req: Report) -> Result<Report> {
        let resp = exchange(&self.handle, &req)?;
        match resp.status() {
            Status::Ok => Ok(resp),
            s => Err(Error::Status(s)),
        }
    }

    fn t(&self) -> u8 {
        self.transaction_id
    }

    pub fn firmware(&self) -> Result<String> {
        let r = self.call(cmd::firmware(self.t()))?;
        Ok(format!("{}.{:02}", r.args[0], r.args[1]))
    }

    pub fn serial(&self) -> Result<String> {
        let r = self.call(cmd::serial(self.t()))?;
        let s: String = r.args[..22].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
        Ok(s.trim().to_owned())
    }

    pub fn dpi(&self) -> Result<Dpi> {
        let r = self.call(cmd::get_dpi(self.t(), STORE_PERSISTENT))?;
        Ok(Dpi { x: u16::from_be_bytes([r.args[1], r.args[2]]), y: u16::from_be_bytes([r.args[3], r.args[4]]) })
    }

    pub fn set_dpi(&self, dpi: Dpi) -> Result<()> {
        self.check_dpi(dpi)?;
        self.call(cmd::set_dpi(self.t(), STORE_PERSISTENT, dpi.x, dpi.y)).map(|_| ())
    }

    pub fn dpi_stages(&self) -> Result<DpiStages> {
        let r = self.call(cmd::get_dpi_stages(self.t(), STORE_PERSISTENT))?;
        let count = (r.args[2] as usize).min(5);
        let stages = (0..count)
            .map(|i| {
                let o = 3 + i * 7;
                Dpi {
                    x: u16::from_be_bytes([r.args[o + 1], r.args[o + 2]]),
                    y: u16::from_be_bytes([r.args[o + 3], r.args[o + 4]]),
                }
            })
            .collect();
        Ok(DpiStages { active: r.args[1], stages })
    }

    pub fn set_dpi_stages(&self, s: &DpiStages) -> Result<()> {
        if s.stages.is_empty() || s.stages.len() > 5 || s.active == 0 || s.active as usize > s.stages.len() {
            return Err(Error::Range("1-5 stages, active stage within range".into()));
        }
        for d in &s.stages {
            self.check_dpi(*d)?;
        }
        let pairs: Vec<(u16, u16)> = s.stages.iter().map(|d| (d.x, d.y)).collect();
        self.call(cmd::set_dpi_stages(self.t(), STORE_PERSISTENT, s.active, &pairs)).map(|_| ())
    }

    fn check_dpi(&self, d: Dpi) -> Result<()> {
        let max = self.info.dpi_max.unwrap_or(30000);
        if d.x < 100 || d.y < 100 || d.x > max || d.y > max {
            return Err(Error::Range(format!("DPI must be 100..={max}")));
        }
        Ok(())
    }

    pub fn polling_rate(&self) -> Result<u32> {
        let r = self.call(cmd::get_polling(self.t()))?;
        Ok(match r.args[0] {
            0x01 => 1000,
            0x02 => 500,
            0x08 => 125,
            other => return Err(Error::Range(format!("unknown polling code {other:#04x}"))),
        })
    }

    pub fn set_polling_rate(&self, hz: u32) -> Result<()> {
        let code = match hz {
            1000 => 0x01,
            500 => 0x02,
            125 => 0x08,
            _ => return Err(Error::Range("polling rate must be 125, 500 or 1000".into())),
        };
        if !self.info.polling_rates.is_empty() && !self.info.polling_rates.contains(&hz) {
            return Err(Error::Unsupported);
        }
        self.call(cmd::set_polling(self.t(), code)).map(|_| ())
    }

    pub fn battery(&self) -> Result<u8> {
        if !self.info.has(Capability::Battery) {
            return Err(Error::Unsupported);
        }
        let r = self.call(cmd::battery(self.t()))?;
        Ok(((r.args[1] as u16 * 100 + 127) / 255) as u8)
    }

    pub fn brightness(&self, led: u8) -> Result<u8> {
        let r = self.call(cmd::get_brightness(self.t(), STORE_VOLATILE, led))?;
        Ok(r.args[2])
    }

    pub fn set_brightness(&self, led: u8, value: u8) -> Result<()> {
        self.take_lighting_control()?;
        for store in [STORE_VOLATILE, STORE_PERSISTENT] {
            self.call(cmd::set_brightness(self.t(), store, led, value))?;
        }
        Ok(())
    }

    pub fn effect(&self, led: u8) -> Result<LiveEffect> {
        let r = self.call(cmd::get_effect(self.t(), STORE_VOLATILE, led))?;
        Ok(LiveEffect::parse(&r.args))
    }

    pub fn supported_effects(&self, led: u8) -> Result<Vec<u8>> {
        let r = self.call(cmd::led_effects(self.t(), led))?;
        let n = (r.data_size as usize).clamp(1, crate::protocol::ARGS_LEN);
        let mut ids: Vec<u8> = Vec::new();
        for &e in &r.args[1..n] {
            if !ids.contains(&e) {
                ids.push(e);
            }
        }
        Ok(ids)
    }

    pub fn set_effect(&self, led: u8, effect: Effect) -> Result<()> {
        self.take_lighting_control()?;
        let t = self.t();
        for store in [STORE_VOLATILE, STORE_PERSISTENT] {
            let req = match effect {
                Effect::Off => cmd::effect_off(t, store, led),
                Effect::Static(rgb) => cmd::effect_static(t, store, led, rgb),
                Effect::Breathing(rgb) => cmd::effect_breathing_single(t, store, led, rgb),
                Effect::Spectrum => cmd::effect_spectrum(t, store, led),
            };
            self.call(req)?;
        }
        Ok(())
    }

    // in driver mode the device ignores its own effects, so switch back to normal first
    fn take_lighting_control(&self) -> Result<()> {
        let mode = self.call(cmd::get_device_mode(self.t()))?.args[0];
        if mode == MODE_DRIVER {
            self.call(cmd::set_device_mode(self.t(), MODE_NORMAL))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, serde::Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", content = "color", rename_all = "lowercase")]
pub enum Effect {
    Off,
    Static([u8; 3]),
    Breathing([u8; 3]),
    Spectrum,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interfaces_of_one_device_share_a_key() {
        let a = r"\\?\hid#vid_1532&pid_008c&mi_00#8&181a763e&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let b = r"\\?\hid#vid_1532&pid_008c&mi_01&col01#8&56e9f9&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(physical_key(0x8c, a), physical_key(0x8c, b));
    }
}
