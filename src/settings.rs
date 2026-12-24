//! Einstellungen eines Buttons (aus dem Property Inspector).

use crate::device::{Device, Kind};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Fest angepinntes Geraet; `None` = alle Geraete durchschalten. Name und Typ sind
    /// mitgespeichert, damit der Button es auch ohne Verbindung anzeigen kann.
    pub pinned: Option<Device>,
    /// Automatisch weiterschalten; `None` = nur per Tastendruck.
    pub interval: Option<Duration>,
    /// Bis einschliesslich `low` Prozent gilt die erste Farbe, bis `mid` die zweite, darueber die dritte.
    pub low: u8,
    pub mid: u8,
    pub color_low: String,
    pub color_mid: String,
    pub color_high: String,
    pub show_name: bool,
}

/// Nur #rrggbb zulassen, der Wert landet direkt im SVG.
fn color(v: &Value, default: &str) -> String {
    v.as_str()
        .filter(|s| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        })
        .unwrap_or(default)
        .to_string()
}

impl Settings {
    pub fn from(v: &Value) -> Self {
        let percent = |key: &str, default: u64| v[key].as_u64().unwrap_or(default);
        let low = percent("low", 20).clamp(1, 98) as u8;
        let mid = percent("mid", 50).clamp(u64::from(low) + 1, 99) as u8;
        let text = |key: &str| v[key].as_str().unwrap_or("").to_string();
        let pinned = Some(text("device"))
            .filter(|id| !id.is_empty())
            .map(|id| Device {
                id,
                name: text("deviceName"),
                kind: Kind::from_code(&text("deviceKind")),
                battery: None,
            });
        Settings {
            pinned,
            interval: v["interval"]
                .as_u64()
                .filter(|s| *s > 0)
                .map(|s| Duration::from_secs(s.min(3600))),
            low,
            mid,
            color_low: color(&v["colorLow"], "#f97066"),
            color_mid: color(&v["colorMid"], "#fdb022"),
            color_high: color(&v["colorHigh"], "#32d583"),
            show_name: v["showName"].as_bool().unwrap_or(true),
        }
    }

    pub fn color_for(&self, percent: u8) -> &str {
        if percent <= self.low {
            &self.color_low
        } else if percent <= self.mid {
            &self.color_mid
        } else {
            &self.color_high
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_and_ranges() {
        let s = Settings::from(&json!({}));
        assert_eq!(s.interval, None);
        assert_eq!(s.pinned, None);
        assert!(s.show_name);
        for (p, c) in [
            (0, &s.color_low),
            (20, &s.color_low),
            (21, &s.color_mid),
            (50, &s.color_mid),
            (51, &s.color_high),
            (100, &s.color_high),
        ] {
            assert_eq!(s.color_for(p), c, "{p}");
        }
    }

    #[test]
    fn pinned_device() {
        let s = Settings::from(&json!({"device": "aa0000000001", "deviceName": "Maus",
            "deviceKind": "mouse"}));
        let p = s.pinned.unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str()), ("aa0000000001", "Maus"));
        assert_eq!((p.kind, p.battery), (Kind::Mouse, None));
        assert_eq!(Settings::from(&json!({"device": ""})).pinned, None);
    }

    #[test]
    fn invalid_values_are_corrected() {
        let s = Settings::from(&json!({"low": 60, "mid": 30, "interval": 0,
            "colorLow": "\"/><script>", "colorMid": "#12345G", "colorHigh": "#ABCDEF"}));
        assert_eq!((s.low, s.mid), (60, 61));
        assert_eq!(s.interval, None);
        assert_eq!(s.color_low, "#f97066");
        assert_eq!(s.color_mid, "#fdb022");
        assert_eq!(s.color_high, "#ABCDEF");
        let s = Settings::from(&json!({"low": 500, "mid": 500, "interval": 5}));
        assert_eq!((s.low, s.mid), (98, 99));
        assert_eq!(s.interval, Some(Duration::from_secs(5)));
    }
}
