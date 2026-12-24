# JuiceBox

*Formerly BLBattery. The folder and tags keep the old name. It has a new plugin ID since v0.4.0, so OpenDeck treats it as a new plugin: add its actions to your keys again, then remove the old version.*

OpenDeck plugin for Windows and Linux: a key shows the battery level of your connected Bluetooth devices, with a matching icon, a color-coded percentage, a bar and the device name.

![JuiceBox: key states and settings](docs/vorschau.png)

## Features
- **Only devices with a readable battery:** Unless you pin a device, it appears on the key only once a valid value (0 to 100%) has been read. The settings list all connected devices, including those without a readable battery level.
- **Switching:** Pressing the key shows the next device. The dots at the bottom show which device is currently displayed.
- **Pin a device:** Under *Device* in the settings you can assign one device to a key. The key then always shows that device, even while it is disconnected (gray icon and "Disconnected"). Pressing the key refreshes the battery level. Use several keys to see several devices at once.
- **Timer:** If you like, the key switches automatically every 3, 5, 10, 15, 30 or 60 seconds. Pressing the key restarts the timer.
- **Three color ranges:** By default, red up to 20%, yellow up to 50% and green above that. Limits and colors can be set for each key.
- **Icons:** Mouse, keyboard, headset, gamepad, speaker, phone, watch and pen, otherwise the Bluetooth symbol. The type comes from the device's Bluetooth information or, failing that, from its name.
- Devices and battery levels are refreshed every 10 seconds.

## Where the battery level comes from
- **Windows:** first the device property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` (e.g. headsets using the hands-free profile), otherwise directly from the device through the Battery Service (Bluetooth LE, at most every 2 minutes).
- **Linux:** BlueZ over D-Bus (`org.bluez.Battery1`), otherwise the kernel (`/sys/class/power_supply`, e.g. gamepads). Depending on the BlueZ version and the device, headsets may need `Experimental = true` in `/etc/bluetooth/main.conf`.

Devices with their own USB receiver (e.g. Logitech Bolt/Unifying) are not Bluetooth devices and don't appear.

## Installation
1. Download `JuiceBox-vX.Y.Z.zip` from the [releases](https://github.com/CaptainCookLP/opendeck/releases?q=blbattery) (test builds: Actions → *JuiceBox CI* → Artifacts).
2. OpenDeck → Plugins → *Install from file*.
3. Drag the **Bluetooth battery** action (category JuiceBox) onto a key.

## Development
```bash
cargo test              # needs dbus-daemon on Linux (simulated BlueZ)
cargo build --release
python3 scripts/validate_plugin.py
```
Releases: start Actions → *JuiceBox Release* on `main` with a version number, see the [main README](https://github.com/CaptainCookLP/opendeck/blob/main/README.md#publishing-a-release).

## Status
Alpha. Tested against a simulated OpenDeck and BlueZ, not yet with real Bluetooth devices.

*Note: This plugin was developed with the help of AI (Claude).*

---

This repository is generated from the [opendeck](https://github.com/CaptainCookLP/opendeck) monorepo with every release.
Please open issues and pull requests [there](https://github.com/CaptainCookLP/opendeck/issues).
