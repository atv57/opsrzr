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
