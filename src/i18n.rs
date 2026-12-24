//! Uebersetzung der Texte, die das Plugin selbst auf dem Button anzeigt.
//! Sprachen wie in OpenDeck (translations/): en, de, ko, pt_BR, sv, uk. Fallback: Englisch.
//! Der Property Inspector hat seine eigene Tabelle (pi/index.html).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Ko,
    PtBr,
    Sv,
    Uk,
}

#[derive(Clone, Copy)]
pub enum Text {
    Searching,
    NoDevice,
    NoBluetooth,
    /// Angepinntes Geraet ist nicht verbunden.
    Disconnected,
    /// Angepinntes Geraet ist verbunden, der Akku aber nicht lesbar.
    NoValue,
}

impl Lang {
    /// Aus Sprachcodes wie "de", "de-DE", "pt_BR", "pt-br", "ko_KR".
    pub fn parse(code: &str) -> Lang {
        let c = code.trim().to_ascii_lowercase().replace('-', "_");
        match c.split('_').next().unwrap_or("") {
            "de" => Lang::De,
            "ko" => Lang::Ko,
            "pt" => Lang::PtBr,
            "sv" => Lang::Sv,
            "uk" => Lang::Uk,
            _ => Lang::En,
        }
    }

    /// Sprache aus dem `-info`-JSON, das OpenDeck beim Start uebergibt.
    pub fn from_info(info: &str) -> Lang {
        serde_json::from_str::<serde_json::Value>(info)
            .ok()
            .and_then(|v| v["application"]["language"].as_str().map(Lang::parse))
            .unwrap_or_default()
    }

    pub fn t(self, k: Text) -> &'static str {
        use Text::*;
        match (self, k) {
            (Lang::En, Searching) => "Searching…",
            (Lang::En, NoDevice) => "No device",
            (Lang::En, NoBluetooth) => "No Bluetooth",
            (Lang::En, Disconnected) => "Disconnected",
            (Lang::En, NoValue) => "No reading",
            (Lang::De, Searching) => "Suche…",
            (Lang::De, NoDevice) => "Kein Gerät",
            (Lang::De, NoBluetooth) => "Kein Bluetooth",
            (Lang::De, Disconnected) => "Getrennt",
            (Lang::De, NoValue) => "Kein Wert",
            (Lang::Ko, Searching) => "검색 중…",
            (Lang::Ko, NoDevice) => "기기 없음",
            (Lang::Ko, NoBluetooth) => "블루투스 없음",
            (Lang::Ko, Disconnected) => "연결 끊김",
            (Lang::Ko, NoValue) => "값 없음",
            (Lang::PtBr, Searching) => "Buscando…",
            (Lang::PtBr, NoDevice) => "Sem dispositivo",
            (Lang::PtBr, NoBluetooth) => "Sem Bluetooth",
            (Lang::PtBr, Disconnected) => "Desconectado",
            (Lang::PtBr, NoValue) => "Sem leitura",
            (Lang::Sv, Searching) => "Söker…",
            (Lang::Sv, NoDevice) => "Ingen enhet",
            (Lang::Sv, NoBluetooth) => "Ingen Bluetooth",
            (Lang::Sv, Disconnected) => "Frånkopplad",
            (Lang::Sv, NoValue) => "Inget värde",
            (Lang::Uk, Searching) => "Пошук…",
            (Lang::Uk, NoDevice) => "Немає пристрою",
            (Lang::Uk, NoBluetooth) => "Немає Bluetooth",
            (Lang::Uk, Disconnected) => "Відключено",
            (Lang::Uk, NoValue) => "Немає даних",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_codes() {
        assert_eq!(Lang::parse("de-DE"), Lang::De);
        assert_eq!(Lang::parse("pt_BR"), Lang::PtBr);
        assert_eq!(Lang::parse("fr"), Lang::En);
        assert_eq!(
            Lang::from_info(r#"{"application":{"language":"sv"}}"#),
            Lang::Sv
        );
        assert_eq!(Lang::from_info("kaputt"), Lang::En);
    }
}
