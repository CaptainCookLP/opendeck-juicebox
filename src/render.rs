//! Button-Bild als SVG (144 x 144), OpenDeck rendert es selbst.

use crate::device::{Device, Kind};
use crate::settings::Settings;
use base64::Engine;

const FOREGROUND: &str = "#f2f4f7";
const LABEL: &str = "#c3cad6";
const MUTED: &str = "#98a2b3";
const ACCENT: &str = "#84adff";
const DOT: &str = "#667085";
/// Linker und rechter Rand; Inhalt ist 120 breit.
const MARGIN: u32 = 12;
const WIDTH: u32 = 120;
const NAME_CHARS: usize = 14;

/// Icon im Raster 48 x 48; Strichfarbe kommt von der umgebenden Gruppe.
fn icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Mouse => r#"<rect x="12" y="4" width="24" height="40" rx="12"/><path d="M24 12v8"/>"#,
        Kind::Keyboard => {
            r#"<rect x="2" y="11" width="44" height="26" rx="5"/><path d="M10 19h.01M17 19h.01M24 19h.01M31 19h.01M38 19h.01M10 25h.01M17 25h.01M24 25h.01M31 25h.01M38 25h.01M16 31h16"/>"#
        }
        Kind::Headset => {
            r#"<path d="M7 30v-6a17 17 0 0 1 34 0v6"/><rect x="4" y="26" width="9" height="14" rx="4"/><rect x="35" y="26" width="9" height="14" rx="4"/><path d="M40 40c0 4-5 5-12 5"/>"#
        }
        Kind::Gamepad => {
            r#"<path d="M15 12h18c7 0 10 7 11 16 1 8-6 11-10 5l-3-4H17l-3 4c-4 6-11 3-10-5 1-9 4-16 11-16z"/><path d="M16 17v7M12.5 20.500h7M31 18h.01M35 23h.01"/>"#
        }
        Kind::Speaker => {
            r#"<rect x="11" y="3" width="26" height="42" rx="5"/><circle cx="24" cy="29" r="8"/><path d="M24 12h.01"/>"#
        }
        Kind::Phone => r#"<rect x="13" y="3" width="22" height="42" rx="5"/><path d="M22 38h4"/>"#,
        Kind::Watch => {
            r#"<circle cx="24" cy="24" r="13"/><path d="M24 17v7l4 3M17 12l2-9h10l2 9M17 36l2 9h10l2-9"/>"#
        }
        Kind::Pen => r#"<path d="M7 41l3-11L33 7a5 5 0 0 1 8 8L18 38zM29 11l8 8"/>"#,
        Kind::Other => r#"<path d="M13 15l22 18-11 10V5l11 10-22 18"/>"#,
    }
}

fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn shorten(s: &str) -> String {
    if s.chars().count() <= NAME_CHARS {
        return s.to_string();
    }
    let cut: String = s.chars().take(NAME_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

fn text(y: u32, size: u32, weight: u32, color: &str, s: &str) -> String {
    format!(
        r#"<text x="{MARGIN}" y="{y}" font-family="sans-serif" font-size="{size}" font-weight="{weight}" fill="{color}">{}</text>"#,
        escape(s)
    )
}

/// Leerraum links vom Icon im 48er-Raster, damit schmale Icons buendig am Rand stehen.
fn inset(kind: Kind) -> f32 {
    match kind {
        Kind::Keyboard => 0.0,
        Kind::Headset | Kind::Gamepad => 2.0,
        Kind::Pen => 5.0,
        Kind::Speaker | Kind::Watch => 9.0,
        Kind::Mouse => 10.0,
        Kind::Phone | Kind::Other => 11.0,
    }
}

fn icon_group(kind: Kind, y: u32, color: &str) -> String {
    const SCALE: f32 = 34.0 / 48.0;
    let x = MARGIN as f32 - inset(kind) * SCALE;
    format!(
        r#"<g transform="translate({x:.2} {y}) scale({SCALE:.4})" fill="none" stroke="{color}" stroke-width="4" stroke-linecap="round" stroke-linejoin="round">{}</g>"#,
        icon(kind)
    )
}

/// Punkte am unteren Rand: welches Geraet von wie vielen.
fn dots(index: usize, count: usize) -> String {
    let gaps = count as f32 - 1.0;
    let gap = (WIDTH as f32 / gaps).min(12.0);
    (0..count)
        .map(|i| {
            let x = 72.0 + (i as f32 - gaps / 2.0) * gap;
            let (r, color) = if i == index {
                (3.5, FOREGROUND)
            } else {
                (2.5, DOT)
            };
            format!(r#"<circle cx="{x:.1}" cy="136" r="{r}" fill="{color}"/>"#)
        })
        .collect()
}

fn document(body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="#14161b"/>{body}</svg>"##
    )
}

/// Geraet mit Akkustand. `position` = (Nummer, Anzahl), nur bei mehreren Geraeten angezeigt.
pub fn device(d: &Device, percent: u8, position: (usize, usize), s: &Settings) -> String {
    let color = s.color_for(percent);
    // Ohne Namen ruecken Icon und Wert in die frei werdende Flaeche.
    let shift = if s.show_name { 0 } else { 8 };
    let mut b = icon_group(d.kind, 12 + shift, ACCENT);
    b += &text(86 + shift, 38, 700, color, &format!("{percent}%"));
    let y = 97 + shift;
    b += &format!(
        r##"<rect x="{MARGIN}" y="{y}" width="{WIDTH}" height="9" rx="4.5" fill="#344054"/>"##
    );
    if percent > 0 {
        // Mindestbreite, damit die runden Enden auch bei wenig Prozent sauber aussehen
        let w = (f32::from(percent) * WIDTH as f32 / 100.0).max(9.0);
        b += &format!(
            r#"<rect x="{MARGIN}" y="{y}" width="{w:.1}" height="9" rx="4.5" fill="{color}"/>"#
        );
    }
    if s.show_name {
        b += &text(124, 15, 500, LABEL, &shorten(&d.name));
    }
    let (n, total) = position;
    if total > 1 {
        b += &dots(n - 1, total);
    }
    document(&b)
}

/// Angepinntes Geraet ohne Akkustand: graues Icon, Hinweis statt Prozentwert, leerer Balken.
pub fn unavailable(d: &Device, hint: &str, s: &Settings) -> String {
    let shift = if s.show_name { 0 } else { 8 };
    let mut b = icon_group(d.kind, 12 + shift, MUTED);
    b += &text(82 + shift, 16, 600, LABEL, hint);
    b += &format!(
        r##"<rect x="{MARGIN}" y="{}" width="{WIDTH}" height="9" rx="4.5" fill="#344054"/>"##,
        97 + shift
    );
    if s.show_name {
        b += &text(124, 15, 500, LABEL, &shorten(&d.name));
    }
    document(&b)
}

/// Hinweis ohne Geraet ("Kein Geraet", "Suche...").
pub fn message(s: &str) -> String {
    document(&(icon_group(Kind::Other, 12, MUTED) + &text(86, 16, 600, LABEL, s)))
}

pub fn data_uri(svg: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(svg);
    format!("data:image/svg+xml;base64,{b64}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dev(name: &str, kind: Kind) -> Device {
        Device {
            id: "aabbccddeeff".into(),
            name: name.into(),
            kind,
            battery: Some(15),
        }
    }

    #[test]
    fn shows_value_color_icon_and_position() {
        let s = Settings::from(&json!({}));
        let svg = device(&dev("Maus", Kind::Mouse), 15, (2, 3), &s);
        for part in ["15%", "#f97066", icon(Kind::Mouse), "Maus"] {
            assert!(svg.contains(part), "{part}");
        }
        assert_eq!(svg.matches("<circle").count(), 3);
        assert!(svg.contains(r#"cx="72.0" cy="136" r="3.5""#));
        let one = device(&dev("Maus", Kind::Mouse), 80, (1, 1), &s);
        assert!(one.contains("#32d583") && !one.contains("<circle"));
    }

    #[test]
    fn unavailable_keeps_icon_and_name() {
        let s = Settings::from(&json!({}));
        let svg = unavailable(&dev("Maus", Kind::Mouse), "Getrennt", &s);
        for part in ["Getrennt", MUTED, icon(Kind::Mouse), "Maus"] {
            assert!(svg.contains(part), "{part}");
        }
        assert!(!svg.contains('%'));
    }

    #[test]
    fn name_is_escaped_shortened_and_optional() {
        let s = Settings::from(&json!({}));
        let svg = device(&dev("<b>&\u{1}", Kind::Other), 50, (1, 1), &s);
        assert!(svg.contains("&lt;b&gt;&amp;</text>"));
        assert_eq!(shorten("Logitech MX Master 3S"), "Logitech MX M…");
        let hidden = Settings::from(&json!({"showName": false}));
        assert!(!device(&dev("Maus", Kind::Mouse), 50, (1, 1), &hidden).contains("Maus"));
    }
}
