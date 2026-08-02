//! Embeds the repository's `devices/*.toml` registry definitions into the
//! compiled binary at build time, so the installed app never depends on a
//! `devices/` folder existing next to the executable.
//!
//! `razer_hid::Registry::load_dir` remains available separately (unused by
//! default here) for a dev-time override that reads loose TOML files.

use razer_hid::Registry;

/// Build the registry from the definitions embedded at compile time.
///
/// Any single source failing to parse is logged and skipped rather than
/// panicking the app at startup — the remaining embedded devices still load.
/// `embedded_registry_parses_all_sources` below guards against this actually
/// happening for the checked-in `devices/*.toml` files.
pub fn embedded_registry() -> Registry {
    const SOURCES: &[&str] = &[
        include_str!("../../devices/basilisk-v3.toml"),
        include_str!("../../devices/blackwidow-v3.toml"),
        include_str!("../../devices/deathadder-elite.toml"),
        include_str!("../../devices/deathadder-v2-mini.toml"),
        include_str!("../../devices/deathadder-v2-x-hyperspeed.toml"),
        include_str!("../../devices/deathadder-v2.toml"),
    ];

    let mut registry = Registry::new();
    for src in SOURCES {
        match Registry::parse_def(src) {
            Ok(def) => registry.push(def),
            Err(err) => {
                eprintln!("opsrzr: embedded device definition failed to parse: {err}");
            }
        }
    }
    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_registry_parses_all_sources() {
        let reg = embedded_registry();
        assert_eq!(reg.devices().len(), 6, "one of the devices/*.toml sources failed to parse");
    }

    #[test]
    fn embedded_registry_includes_deathadder_elite() {
        let reg = embedded_registry();
        let def = reg
            .find_by_pid(0x005C)
            .expect("DeathAdder Elite (maintainer's wired device) must be embedded");
        assert_eq!(def.name, "Razer DeathAdder Elite");
        assert_eq!(def.transaction_id, 0x3F);
        assert!(def.capabilities.lighting);
        assert!(def.capabilities.dpi);
        assert!(!def.capabilities.battery, "wired device must not advertise battery");
        assert_eq!(def.dpi_max, Some(16000));
    }

    #[test]
    fn embedded_registry_includes_deathadder_v2_x_hyperspeed() {
        let reg = embedded_registry();
        let def = reg
            .find_by_pid(0x009C)
            .expect("DeathAdder V2 X HyperSpeed (maintainer's 2.4GHz device) must be embedded");
        assert_eq!(def.name, "Razer DeathAdder V2 X HyperSpeed");
        assert_eq!(def.transaction_id, 0x1F);
        assert!(def.capabilities.battery, "wireless device must advertise battery");
        assert!(!def.capabilities.rechargeable, "single-AA device is not rechargeable");
        assert!(def.capabilities.dpi);
        assert!(!def.capabilities.lighting, "device has no addressable lighting");
        assert!(def.led_regions.is_empty());
    }

    #[test]
    fn embedded_registry_includes_deathadder_v2_mini() {
        let reg = embedded_registry();
        let def = reg
            .find_by_pid(0x008C)
            .expect("DeathAdder V2 Mini (dev machine's attached device) must be embedded");
        assert_eq!(def.name, "Razer DeathAdder V2 Mini");
        assert!(!def.capabilities.battery, "wired device must not advertise battery");
    }

    #[test]
    fn embedded_registry_has_no_duplicate_pids() {
        let reg = embedded_registry();
        let mut pids: Vec<u16> = reg.devices().iter().map(|d| d.usb_pid).collect();
        let before = pids.len();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), before, "duplicate usb_pid across embedded devices/*.toml");
    }
}
