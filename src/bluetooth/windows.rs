//! Windows: verbundene Geraete ueber WinRT, Akkustand in zwei Stufen:
//! 1. Geraeteeigenschaft, die auch die Windows-Einstellungen nutzen (Headsets per HFP, viele LE-Geraete)
//! 2. Battery Service (GATT 0x180F) direkt vom LE-Geraet lesen

use crate::device::{classify, valid_percent, Device, Hints};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::{Result, GUID, PCWSTR};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicUuids, GattCommunicationStatus, GattDeviceService, GattServiceUuids,
};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{DEVPROPKEY, DEVPROPTYPE, DEVPROP_TYPE_BYTE};

/// Akkustand in Prozent; von Microsoft nicht dokumentiert, aber seit Windows 10 stabil.
const BATTERY_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

/// Eine GATT-Abfrage weckt das Geraet, deshalb nicht bei jedem Durchlauf.
const GATT_INTERVAL: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Reader {
    gatt: HashMap<String, (Instant, Option<u8>)>,
}

impl Reader {
    pub fn scan(&mut self) -> std::result::Result<Vec<Device>, String> {
        let nodes = battery_nodes().unwrap_or_default();
        let classic = classic_devices(&nodes);
        let le = self.le_devices(&nodes);
        match (classic, le) {
            (Err(e), Err(_)) => Err(e.message()),
            (c, l) => {
                let mut all = c.unwrap_or_default();
                all.extend(l.unwrap_or_default());
                Ok(all)
            }
        }
    }

    fn le_devices(&mut self, nodes: &[(String, u8)]) -> Result<Vec<Device>> {
        let selector = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        )?;
        let mut out = Vec::new();
        for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()? {
            // Ein einzelnes Geraet, das gerade verschwindet, darf den Rest nicht verhindern.
            let Ok(dev) = info
                .Id()
                .and_then(|id| BluetoothLEDevice::FromIdAsync(&id))
                .and_then(|op| op.get())
            else {
                continue;
            };
            let Ok(address) = dev.BluetoothAddress() else {
                continue;
            };
            let id = format!("{address:012x}");
            let name = device_name(dev.Name(), &id);
            let hints = Hints {
                appearance: dev.Appearance().and_then(|a| a.RawValue()).ok(),
                ..Default::default()
            };
            let battery = node_battery(nodes, &id).or_else(|| self.gatt_battery(&id, &dev));
            out.push(Device {
                kind: classify(&name, &hints),
                id,
                name,
                battery,
            });
            let _ = dev.Close();
        }
        Ok(out)
    }

    fn gatt_battery(&mut self, id: &str, dev: &BluetoothLEDevice) -> Option<u8> {
        if let Some((at, value)) = self.gatt.get(id) {
            if at.elapsed() < GATT_INTERVAL {
                return *value;
            }
        }
        let value = read_gatt(dev).ok().flatten();
        self.gatt.insert(id.to_string(), (Instant::now(), value));
        value
    }
}

fn classic_devices(nodes: &[(String, u8)]) -> Result<Vec<Device>> {
    let selector = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )?;
    let mut out = Vec::new();
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.get()? {
        let Ok(dev) = info
            .Id()
            .and_then(|id| BluetoothDevice::FromIdAsync(&id))
            .and_then(|op| op.get())
        else {
            continue;
        };
        let Ok(address) = dev.BluetoothAddress() else {
            continue;
        };
        let id = format!("{address:012x}");
        let name = device_name(dev.Name(), &id);
        let hints = Hints {
            class: dev.ClassOfDevice().and_then(|c| c.RawValue()).ok(),
            ..Default::default()
        };
        out.push(Device {
            kind: classify(&name, &hints),
            battery: node_battery(nodes, &id),
            id,
            name,
        });
        let _ = dev.Close();
    }
    Ok(out)
}

fn device_name(name: Result<windows::core::HSTRING>, id: &str) -> String {
    name.map(|n| n.to_string())
        .ok()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| id.to_string())
}

fn read_gatt(dev: &BluetoothLEDevice) -> Result<Option<u8>> {
    let services = dev
        .GetGattServicesForUuidAsync(GattServiceUuids::Battery()?)?
        .get()?;
    if services.Status()? != GattCommunicationStatus::Success {
        return Ok(None);
    }
    for service in services.Services()? {
        let value = read_level(&service);
        let _ = service.Close();
        if let Ok(Some(v)) = value {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

fn read_level(service: &GattDeviceService) -> Result<Option<u8>> {
    let chars = service
        .GetCharacteristicsForUuidAsync(GattCharacteristicUuids::BatteryLevel()?)?
        .get()?;
    if chars.Status()? != GattCommunicationStatus::Success {
        return Ok(None);
    }
    for c in chars.Characteristics()? {
        let read = c
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)?
            .get()?;
        if read.Status()? != GattCommunicationStatus::Success {
            continue;
        }
        let reader = DataReader::FromBuffer(&read.Value()?)?;
        if reader.UnconsumedBufferLength()? > 0 {
            return Ok(valid_percent(reader.ReadByte()?));
        }
    }
    Ok(None)
}

/// Die Instanz-ID enthaelt die Adresse, z. B. `BTHENUM\{0000111E-...}\7&..&AABBCCDDEEFF_C00000000`.
fn node_battery(nodes: &[(String, u8)], id: &str) -> Option<u8> {
    nodes
        .iter()
        .find(|(instance, _)| instance.contains(id))
        .map(|(_, v)| *v)
}

/// Alle Bluetooth-Geraeteknoten (Instanz-ID klein geschrieben) mit gueltigem Akkustand.
fn battery_nodes() -> Result<Vec<(String, u8)>> {
    // SAFETY: Das Handle gehoert uns und wird unten genau einmal freigegeben.
    unsafe {
        let set =
            SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_ALLCLASSES | DIGCF_PRESENT)?;
        let mut out = Vec::new();
        let mut data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let mut i = 0;
        while SetupDiEnumDeviceInfo(set, i, &mut data).is_ok() {
            i += 1;
            if let Some(node) = battery_node(set, &data) {
                out.push(node);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        Ok(out)
    }
}

/// SAFETY: `set` muss gueltig sein und `data` aus diesem Satz stammen.
unsafe fn battery_node(set: HDEVINFO, data: &SP_DEVINFO_DATA) -> Option<(String, u8)> {
    let mut id = [0u16; 512];
    let mut len = 0u32;
    SetupDiGetDeviceInstanceIdW(set, data, Some(&mut id), Some(&mut len)).ok()?;
    let id = String::from_utf16_lossy(&id[..(len as usize).saturating_sub(1)]).to_lowercase();
    if !id.starts_with("bth") {
        return None;
    }
    let mut kind = DEVPROPTYPE(0);
    let mut value = [0u8; 1];
    SetupDiGetDevicePropertyW(
        set,
        data,
        &BATTERY_KEY,
        &mut kind,
        Some(&mut value),
        None,
        0,
    )
    .ok()?;
    if kind != DEVPROP_TYPE_BYTE {
        return None;
    }
    Some((id, valid_percent(value[0])?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_is_matched_by_address() {
        let nodes = vec![(
            r"bthenum\{0000111e-0000-1000-8000-00805f9b34fb}\7&1&0&aabbccddeeff_c00000000"
                .to_string(),
            60,
        )];
        assert_eq!(node_battery(&nodes, "aabbccddeeff"), Some(60));
        assert_eq!(node_battery(&nodes, "aabbccddee00"), None);
    }

    /// Laeuft in der CI ohne Bluetooth: Die Abfragen muessen sauber zurueckkehren.
    #[test]
    fn scan_without_devices_does_not_fail_hard() {
        assert!(battery_nodes().is_ok());
        let _ = Reader::default().scan();
    }
}
