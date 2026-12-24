//! Gemeinsames Geraetemodell und Erkennung des Geraetetyps (fuer das Icon).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    Gamepad,
    Speaker,
    Phone,
    Watch,
    Pen,
    Other,
}

impl Kind {
    /// Code fuer den Property Inspector.
    pub fn code(self) -> &'static str {
        match self {
            Kind::Mouse => "mouse",
            Kind::Keyboard => "keyboard",
            Kind::Headset => "headset",
            Kind::Gamepad => "gamepad",
            Kind::Speaker => "speaker",
            Kind::Phone => "phone",
            Kind::Watch => "watch",
            Kind::Pen => "pen",
            Kind::Other => "other",
        }
    }

    /// Umkehrung von `code`; Unbekanntes wird `Other`.
    pub fn from_code(code: &str) -> Kind {
        [
            Kind::Mouse,
            Kind::Keyboard,
            Kind::Headset,
            Kind::Gamepad,
            Kind::Speaker,
            Kind::Phone,
            Kind::Watch,
            Kind::Pen,
        ]
        .into_iter()
        .find(|k| k.code() == code)
        .unwrap_or(Kind::Other)
    }
}

/// Verbundenes Bluetooth-Geraet. `battery` ist nur gesetzt, wenn wirklich ein Wert gelesen wurde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Bluetooth-Adresse als 12 Hex-Zeichen, klein geschrieben.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub battery: Option<u8>,
}

/// Nur 0 bis 100 Prozent sind gueltig (0xFF u. ae. bedeutet "unbekannt").
pub fn valid_percent(v: u8) -> Option<u8> {
    (v <= 100).then_some(v)
}

/// Bluetooth Classic: "Class of Device" (Assigned Numbers, Baseband).
fn from_class(cod: u32) -> Kind {
    let major = (cod >> 8) & 0x1f;
    let minor = (cod >> 2) & 0x3f;
    match major {
        0x02 => Kind::Phone,
        0x04 => match minor {
            0x01 | 0x02 | 0x06 => Kind::Headset,
            0x05 | 0x07 | 0x0a => Kind::Speaker,
            _ => Kind::Other,
        },
        0x05 => match (minor >> 4, minor & 0x0f) {
            (0x1 | 0x3, _) => Kind::Keyboard,
            (_, 0x1 | 0x2) => Kind::Gamepad,
            (_, 0x5 | 0x7) => Kind::Pen,
            (0x2, _) => Kind::Mouse,
            _ => Kind::Other,
        },
        0x07 if minor == 0x01 => Kind::Watch,
        _ => Kind::Other,
    }
}

/// Bluetooth LE: "Appearance" (Kategorie in den oberen 10 Bit).
fn from_appearance(a: u16) -> Kind {
    match (a >> 6, a & 0x3f) {
        (0x01, _) => Kind::Phone,
        (0x03, _) => Kind::Watch,
        (0x0f, 0x01) => Kind::Keyboard,
        (0x0f, 0x02) => Kind::Mouse,
        (0x0f, 0x03 | 0x04) => Kind::Gamepad,
        (0x0f, 0x05 | 0x07) => Kind::Pen,
        (0x21, _) => Kind::Speaker,
        (0x25, _) => Kind::Headset,
        _ => Kind::Other,
    }
}

/// Icon-Name, den BlueZ meldet (freedesktop-Namensschema).
fn from_icon(icon: &str) -> Kind {
    match icon {
        "input-mouse" => Kind::Mouse,
        "input-keyboard" => Kind::Keyboard,
        "input-gaming" => Kind::Gamepad,
        "input-tablet" => Kind::Pen,
        "audio-headset" | "audio-headphones" => Kind::Headset,
        "audio-card" => Kind::Speaker,
        "phone" => Kind::Phone,
        _ => Kind::Other,
    }
}

/// Letzter Ausweg: Schluesselwoerter im Geraetenamen.
fn from_name(name: &str) -> Kind {
    const WORDS: [(&[&str], Kind); 6] = [
        (
            &["mouse", "maus", "trackball", "mx master", "mx anywhere"],
            Kind::Mouse,
        ),
        (&["keyboard", "tastatur", "mx keys"], Kind::Keyboard),
        (
            &[
                "headset",
                "headphone",
                "buds",
                "airpods",
                "kopfh",
                "wh-1000",
                "wf-1000",
            ],
            Kind::Headset,
        ),
        (
            &["controller", "gamepad", "dualsense", "joy-con"],
            Kind::Gamepad,
        ),
        (&["speaker", "lautsprecher", "soundbar"], Kind::Speaker),
        (&["watch"], Kind::Watch),
    ];
    let n = name.to_lowercase();
    WORDS
        .iter()
        .find(|(words, _)| words.iter().any(|w| n.contains(w)))
        .map_or(Kind::Other, |(_, k)| *k)
}

/// Was das System ueber den Geraetetyp weiss; je nach Plattform und Geraet fehlt einiges.
#[derive(Default)]
pub struct Hints<'a> {
    pub class: Option<u32>,
    pub appearance: Option<u16>,
    pub icon: Option<&'a str>,
}

pub fn classify(name: &str, h: &Hints) -> Kind {
    [
        h.class.map(from_class),
        h.appearance.map(from_appearance),
        h.icon.map(from_icon),
        Some(from_name(name)),
    ]
    .into_iter()
    .flatten()
    .find(|k| *k != Kind::Other)
    .unwrap_or(Kind::Other)
}

/// Doppelte Adressen zusammenfassen (Classic und LE desselben Geraets) und stabil sortieren.
pub fn normalize(devices: Vec<Device>) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for d in devices {
        match out.iter_mut().find(|o| o.id == d.id) {
            Some(o) => {
                o.battery = o.battery.or(d.battery);
                if o.kind == Kind::Other {
                    o.kind = d.kind;
                }
            }
            None => out.push(d),
        }
    }
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str, kind: Kind, battery: Option<u8>) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
            kind,
            battery,
        }
    }

    #[test]
    fn class_of_device() {
        assert_eq!(from_class(0x002580), Kind::Mouse);
        assert_eq!(from_class(0x002540), Kind::Keyboard);
        assert_eq!(from_class(0x0025c0), Kind::Keyboard); // Kombigeraet
        assert_eq!(from_class(0x002508), Kind::Gamepad);
        assert_eq!(from_class(0x240404), Kind::Headset);
        assert_eq!(from_class(0x240418), Kind::Headset);
        assert_eq!(from_class(0x240414), Kind::Speaker);
        assert_eq!(from_class(0x5a020c), Kind::Phone);
        assert_eq!(from_class(0), Kind::Other);
    }

    #[test]
    fn appearance() {
        assert_eq!(from_appearance(0x03c1), Kind::Keyboard);
        assert_eq!(from_appearance(0x03c2), Kind::Mouse);
        assert_eq!(from_appearance(0x03c4), Kind::Gamepad);
        assert_eq!(from_appearance(0x0941), Kind::Headset);
        assert_eq!(from_appearance(0), Kind::Other);
    }

    #[test]
    fn classify_falls_back_to_icon_then_name() {
        let icon = Hints {
            class: Some(0),
            icon: Some("audio-headset"),
            ..Default::default()
        };
        assert_eq!(classify("XY", &icon), Kind::Headset);
        assert_eq!(classify("MX Master 3", &Hints::default()), Kind::Mouse);
        assert_eq!(classify("Irgendwas", &Hints::default()), Kind::Other);
    }

    #[test]
    fn kind_codes_round_trip() {
        for k in [Kind::Mouse, Kind::Headset, Kind::Pen, Kind::Other] {
            assert_eq!(Kind::from_code(k.code()), k);
        }
        assert_eq!(Kind::from_code("quatsch"), Kind::Other);
    }

    #[test]
    fn percent_range() {
        assert_eq!(valid_percent(0), Some(0));
        assert_eq!(valid_percent(100), Some(100));
        assert_eq!(valid_percent(101), None);
        assert_eq!(valid_percent(255), None);
    }

    #[test]
    fn normalize_merges_and_sorts() {
        let v = normalize(vec![
            dev("b", "zeta", Kind::Mouse, Some(5)),
            dev("a", "Alpha", Kind::Other, None),
            dev("a", "Alpha", Kind::Headset, Some(70)),
        ]);
        assert_eq!(
            v,
            vec![
                dev("a", "Alpha", Kind::Headset, Some(70)),
                dev("b", "zeta", Kind::Mouse, Some(5)),
            ]
        );
    }
}
