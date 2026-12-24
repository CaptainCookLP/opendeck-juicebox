//! Linux: BlueZ ueber D-Bus, fuer HID-Geraete ohne BlueZ-Akkuwert zusaetzlich der Kernel (sysfs).

use crate::device::{classify, valid_percent, Device, Hints};
use std::collections::HashMap;
use std::path::Path;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

type Props = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

const POWER_SUPPLY: &str = "/sys/class/power_supply";

#[derive(Default)]
pub struct Reader {
    bus: Option<Connection>,
}

impl Reader {
    pub fn scan(&mut self) -> Result<Vec<Device>, String> {
        let r = self.objects().map(|o| devices(&o, Path::new(POWER_SUPPLY)));
        if r.is_err() {
            self.bus = None; // beim naechsten Mal neu verbinden
        }
        r.map_err(|e| e.to_string())
    }

    fn objects(&mut self) -> zbus::Result<Objects> {
        let bus = match &self.bus {
            Some(b) => b,
            None => self.bus.insert(Connection::system()?),
        };
        bus.call_method(
            Some("org.bluez"),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )?
        .body()
        .deserialize()
    }
}

fn get<'a, T: TryFrom<&'a OwnedValue>>(p: &'a Props, key: &str) -> Option<T> {
    p.get(key).and_then(|v| T::try_from(v).ok())
}

fn devices(objects: &Objects, power_supply: &Path) -> Vec<Device> {
    objects
        .values()
        .filter_map(|ifaces| {
            let d = ifaces.get("org.bluez.Device1")?;
            if !get::<bool>(d, "Connected")? {
                return None;
            }
            let address = get::<&str>(d, "Address")?.to_lowercase();
            let name = get::<&str>(d, "Alias")
                .or_else(|| get::<&str>(d, "Name"))
                .unwrap_or(&address)
                .to_string();
            let hints = Hints {
                class: get(d, "Class"),
                appearance: get(d, "Appearance"),
                icon: get(d, "Icon"),
            };
            let battery = ifaces
                .get("org.bluez.Battery1")
                .and_then(|b| get::<u8>(b, "Percentage"))
                .and_then(valid_percent)
                .or_else(|| kernel_battery(power_supply, &address));
            Some(Device {
                kind: classify(&name, &hints),
                id: address.replace(':', ""),
                name,
                battery,
            })
        })
        .collect()
}

/// Kernel-Treiber (z. B. hid-input, playstation) nennen den Akku nach der Bluetooth-Adresse.
fn kernel_battery(dir: &Path, address: &str) -> Option<u8> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_lowercase()
                .contains(address)
        })
        .find_map(|e| {
            let s = std::fs::read_to_string(e.path().join("capacity")).ok()?;
            s.trim().parse().ok().and_then(valid_percent)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_battery_matches_address() {
        let d = std::env::temp_dir().join(format!("blb_ps_{}", std::process::id()));
        for (name, cap) in [
            ("BAT0", "50"),
            ("ps-controller-battery-AA:BB:CC:DD:EE:01", "85\n"),
            ("hid-aa:bb:cc:dd:ee:02-battery", "kaputt"),
        ] {
            std::fs::create_dir_all(d.join(name)).unwrap();
            std::fs::write(d.join(name).join("capacity"), cap).unwrap();
        }
        assert_eq!(kernel_battery(&d, "aa:bb:cc:dd:ee:01"), Some(85));
        assert_eq!(kernel_battery(&d, "aa:bb:cc:dd:ee:02"), None);
        assert_eq!(kernel_battery(&d, "aa:bb:cc:dd:ee:03"), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
