//! Embeds the repository's `devices/*.toml` registry definitions into the
//! compiled binary at build time, so the installed app never depends on a
//! `devices/` folder existing next to the executable.
//!
//! `razer_hid::Registry::load_dir` remains available separately (unused by
//! default here) for a dev-time override that reads loose TOML files.

use razer_hid::Registry;

#[cfg(test)]
use razer_hid::DeviceDef;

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
        include_str!("../../devices/deathadder-v2-mini.toml"),
        include_str!("../../devices/deathadder-v2.toml"),
        include_str!("../../devices/pro-click-v2-vertical-wired.toml"),
        include_str!("../../devices/pro-click-v2-vertical-wireless.toml"),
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
    fn embedded_registry_includes_pro_click_v2_vertical_both_transports() {
        let reg = embedded_registry();
        for (pid, name) in [
            (0x00C7u16, "Razer Pro Click V2 Vertical Edition (Wired)"),
            (0x00C8u16, "Razer Pro Click V2 Vertical Edition (Wireless)"),
        ] {
            let def = reg.find_by_pid(pid).expect("Pro Click V2 Vertical must be embedded");
            assert_eq!(def.name, name);
            assert_eq!(def.transaction_id, 0x1F);
            assert_eq!(def.wait_us, 31000, "routed to RAZER_NEW_MOUSE_RECEIVER_WAIT_US upstream");
            assert_eq!(def.dpi_max, Some(30000));
            // Both transports of this model report battery: the wired PID is a
            // rechargeable mouse on its charging cable, not a mains-powered one.
            assert!(def.capabilities.battery);

            // Behaviour, not data: these are the two lookups the device's
            // registry entry exists to steer.
            assert_eq!(
                crate::profiles::led_id_for(def),
                0x00,
                "effects and brightness must target ZERO_LED, not the LOGO fallback"
            );
            assert_eq!(
                crate::profiles::varstore_for(def),
                razer_hid::commands::NOSTORE,
                "onboard = false is a deliberate choice; see the TOML's note"
            );
        }
    }

    /// The two entries are one physical model, so they must not drift apart.
    /// Upstream records the same fact as `alias_ids: ["1532:00C8"]` on a single
    /// `devices.yml` entry; this schema has no aliasing, so a test holds the
    /// invariant instead.
    #[test]
    fn pro_click_v2_vertical_transports_differ_only_by_name_and_pid() {
        let reg = embedded_registry();
        let wired = reg.find_by_pid(0x00C7).expect("wired").clone();
        let wireless = reg.find_by_pid(0x00C8).expect("wireless").clone();
        let normalized = DeviceDef {
            name: wired.name.clone(),
            usb_pid: wired.usb_pid,
            ..wireless
        };
        assert_eq!(normalized, wired);
    }

    #[test]
    fn embedded_registry_includes_deathadder_v2_mini() {
        let reg = embedded_registry();
        let def = reg
            .find_by_pid(0x008C)
            .expect("DeathAdder V2 Mini (dev machine's attached device) must be embedded");
        assert_eq!(def.name, "Razer DeathAdder V2 Mini");
        assert!(
            !def.capabilities.battery,
            "this model has no battery at all, so it must not advertise one"
        );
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
