use serde::{Deserialize, Serialize};

pub const RAZER_VID: u16 = 0x1532;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mouse,
    Keyboard,
    Mousepad,
    Headset,
    Keypad,
    Dock,
    Laptop,
    Accessory,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Dpi,
    DpiStages,
    Polling,
    Battery,
    Lighting,
    Brightness,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Led {
    pub id: u8,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub pid: u16,
    pub name: String,
    pub kind: Kind,
    pub transaction_id: Option<u8>,
    #[serde(default)]
    pub dpi_max: Option<u16>,
    #[serde(default)]
    pub polling_rates: Vec<u32>,
    #[serde(default)]
    pub leds: Vec<Led>,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default = "yes")]
    pub known: bool,
    #[serde(default)]
    pub wireless: bool,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

fn yes() -> bool {
    true
}

impl DeviceInfo {
    pub fn has(&self, c: Capability) -> bool {
        self.capabilities.contains(&c)
    }

    pub fn unknown(pid: u16, product_string: Option<&str>, kind: Kind) -> Self {
        DeviceInfo {
            pid,
            name: product_string
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Razer device {pid:04X}")),
            kind,
            transaction_id: None,
            dpi_max: None,
            polling_rates: vec![],
            leds: vec![],
            capabilities: vec![],
            known: false,
            wireless: false,
            verified: false,
            notes: vec![],
        }
    }
}

static CATALOG_JSON: &str = include_str!("../data/devices.json");

pub fn catalog() -> &'static [DeviceInfo] {
    use std::sync::OnceLock;
    static CATALOG: OnceLock<Vec<DeviceInfo>> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(CATALOG_JSON).expect("devices.json is valid"))
}

pub fn lookup(pid: u16) -> Option<&'static DeviceInfo> {
    catalog().iter().find(|d| d.pid == pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_has_deathadder_v2_mini() {
        let d = lookup(0x008C).unwrap();
        assert_eq!(d.kind, Kind::Mouse);
        assert_eq!(d.transaction_id, Some(0x1F));
        assert!(d.has(Capability::Dpi));
        assert!(d.verified);
    }

    #[test]
    fn catalog_is_broad() {
        assert!(catalog().len() > 250);
    }

    #[test]
    fn pids_are_unique() {
        let mut pids: Vec<u16> = catalog().iter().map(|d| d.pid).collect();
        let n = pids.len();
        pids.sort();
        pids.dedup();
        assert_eq!(pids.len(), n);
    }
}
