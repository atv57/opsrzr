# opsrzr

A small, fully local replacement for Razer Synapse on Windows. No account, no internet, no Razer drivers or background services. Run it and your Razer devices show up.

![opsrzr](docs/screenshot.png)

It talks to devices directly over HID and ships with a catalog of over 300 Razer devices. Devices that aren't in the catalog are still detected and get whatever settings they answer to.

## Features

- DPI, with a slider or typed value
- DPI stages (up to 5), including which stage is active
- Polling rate
- Lighting: off, static, breathing, spectrum, plus brightness, per zone
- Battery level on wireless devices
- Lives in the tray, optional start at sign-in, dark and light themes
- Works while Synapse is running

## opsrzr vs Razer Synapse

Measured on the same Windows 11 PC with a DeathAdder V2 Mini connected: Synapse 4.0.896 against opsrzr 0.2.1, both left idle. RAM is the private working set (what Task Manager shows as Memory) added up over every process each app runs, including Synapse's background services.

| | opsrzr | Razer Synapse |
|---|---|---|
| RAM, sitting in the tray | 5 MB | 676 MB |
| RAM, window open | 81 MB | 696 MB |
| CPU, sitting in the tray | 0% | 3.3% of a core |
| CPU, window open | 0.03% of a core | 29% of a core |
| Processes in the tray | 1 | 14 |
| Threads in the tray | 37 | 467 |
| Disk | 5 MB | 1.7 GB |
| Background services | none | 2, running as SYSTEM |
| Network access | none | telemetry, account sync, game list updates |

When opsrzr is in the tray it closes its window entirely instead of hiding it, and it waits for Windows to report a Razer device being plugged in or removed rather than checking on a timer. That's why it's close to nothing while it sits there.

## Tested devices

- DeathAdder V2 Mini
- DeathAdder Elite
- DeathAdder V2 X HyperSpeed
- Pro Click V2 Vertical Edition

Everything else in the catalog should work but hasn't been tried on real hardware yet. If your device works, or doesn't, please open an issue with its name and USB PID.

## Building

You need Rust (stable).

    cargo build --release

The app ends up at `target/release/opsrzr.exe`. Settings are saved to `%APPDATA%\dev.opsrzr.app\settings.json`.

## License

GPL-2.0, see [LICENSE](LICENSE).
