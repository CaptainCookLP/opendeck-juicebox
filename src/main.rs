//! JuiceBox: OpenDeck-Plugin. Zeigt den Akkustand verbundener Bluetooth-Geraete auf einem Button.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod bluetooth;
mod device;
mod i18n;
mod render;
mod settings;

use bluetooth::{Scan, Scanner};
use device::Device;
use i18n::{Lang, Text};
use serde_json::{json, Value};
use settings::Settings;
use std::collections::HashMap;
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

const ACTION_UUID: &str = "io.github.captaincooklp.juicebox.battery";
const SCAN_INTERVAL: Duration = Duration::from_secs(10);

struct Button {
    settings: Settings,
    /// Adresse des angezeigten Geraets; bleibt auch erhalten, wenn sich die Liste aendert.
    current: Option<String>,
    switched: Instant,
    last_image: String,
}

impl Button {
    fn index(&self, list: &[&Device]) -> usize {
        list.iter()
            .position(|d| Some(&d.id) == self.current.as_ref())
            .unwrap_or(0)
    }

    fn next(&mut self, list: &[&Device]) {
        self.switched = Instant::now();
        if !list.is_empty() {
            self.current = Some(list[(self.index(list) + 1) % list.len()].id.clone());
        }
    }
}

struct App {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    lang: Lang,
    buttons: HashMap<String, Button>, // context -> Button
    scanner: Scanner,
    last_request: Option<Instant>,
    scan: Option<Scan>, // None = noch kein Durchlauf fertig
}

/// Nur Geraete, bei denen sich der Akkustand wirklich lesen liess.
fn with_battery(scan: &Option<Scan>) -> Vec<&Device> {
    match scan {
        Some(Ok(all)) => all.iter().filter(|d| d.battery.is_some()).collect(),
        _ => Vec::new(),
    }
}

/// Bild fuer ein angepinntes Geraet, auch wenn es gerade fehlt.
fn pinned(p: &Device, scan: &Option<Scan>, s: &Settings, lang: Lang) -> String {
    let (d, hint) = match scan {
        None => (p, Text::Searching),
        Some(Err(_)) => (p, Text::NoBluetooth),
        Some(Ok(all)) => match all.iter().find(|d| d.id == p.id) {
            None => (p, Text::Disconnected),
            Some(d) => match d.battery {
                Some(percent) => return render::device(d, percent, (1, 1), s),
                None => (d, Text::NoValue),
            },
        },
    };
    render::unavailable(d, lang.t(hint), s)
}

impl App {
    fn send(&mut self, v: Value) {
        let _ = self.ws.send(Message::text(v.to_string()));
    }

    fn request_scan(&mut self) {
        self.last_request = Some(Instant::now());
        self.scanner.request();
    }

    fn show(&mut self, ctx: &str) {
        let list = with_battery(&self.scan);
        let Some(b) = self.buttons.get_mut(ctx) else {
            return;
        };
        let i = b.index(&list);
        let svg = match (&b.settings.pinned, list.get(i)) {
            (Some(p), _) => pinned(p, &self.scan, &b.settings, self.lang),
            (None, Some(d)) => {
                b.current = Some(d.id.clone());
                let percent = d.battery.unwrap_or_default();
                render::device(d, percent, (i + 1, list.len()), &b.settings)
            }
            (None, None) => render::message(self.lang.t(match &self.scan {
                None => Text::Searching,
                Some(Ok(_)) => Text::NoDevice,
                Some(Err(_)) => Text::NoBluetooth,
            })),
        };
        if b.last_image == svg {
            return;
        }
        let image = render::data_uri(&svg);
        b.last_image = svg;
        self.send(json!({"event":"setImage","context":ctx,"payload":{"image":image,"target":0}}));
    }

    fn show_all(&mut self) {
        let ctxs: Vec<String> = self.buttons.keys().cloned().collect();
        for c in ctxs {
            self.show(&c);
        }
    }

    fn tick(&mut self) {
        if let Some(scan) = self.scanner.poll() {
            self.scan = Some(scan);
        }
        if self.buttons.is_empty() {
            return;
        }
        if self
            .last_request
            .is_none_or(|t| t.elapsed() >= SCAN_INTERVAL)
        {
            self.request_scan();
        }
        let list = with_battery(&self.scan);
        for b in self.buttons.values_mut() {
            if b.settings.pinned.is_none()
                && b.settings
                    .interval
                    .is_some_and(|i| b.switched.elapsed() >= i)
            {
                b.next(&list);
            }
        }
        self.show_all();
    }

    /// Geraeteliste fuer den Property Inspector, auch mit den Geraeten ohne lesbaren Akku.
    fn send_devices(&mut self, action: &Value, ctx: &str) {
        let (status, devices) = match &self.scan {
            None => ("searching", vec![]),
            Some(Err(_)) => ("error", vec![]),
            Some(Ok(all)) => (
                "ok",
                all.iter()
                    .map(|d| json!({"id":d.id,"name":d.name,"kind":d.kind.code(),"battery":d.battery}))
                    .collect(),
            ),
        };
        self.send(
            json!({"event":"sendToPropertyInspector","action":action,"context":ctx,
                   "payload":{"status":status,"devices":devices}}),
        );
    }

    fn handle(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<Value>(msg) else {
            return;
        };
        let ctx = v["context"].as_str().unwrap_or("").to_string();
        match v["event"].as_str().unwrap_or("") {
            "willAppear" | "didReceiveSettings" if v["action"] == ACTION_UUID => {
                let settings = Settings::from(&v["payload"]["settings"]);
                let current = self.buttons.remove(&ctx).and_then(|b| b.current);
                self.buttons.insert(
                    ctx.clone(),
                    Button {
                        settings,
                        current,
                        switched: Instant::now(),
                        last_image: String::new(),
                    },
                );
                self.show(&ctx);
            }
            "willDisappear" => {
                self.buttons.remove(&ctx);
            }
            "keyDown" => {
                let list = with_battery(&self.scan);
                match self.buttons.get_mut(&ctx) {
                    // Angepinnt gibt es nichts umzuschalten, dafuer neu einlesen.
                    Some(b) if b.settings.pinned.is_some() => self.request_scan(),
                    Some(b) => b.next(&list),
                    None => {}
                }
                self.show(&ctx);
            }
            "sendToPlugin" => {
                if v["payload"]["cmd"] == "rescan" {
                    self.request_scan();
                }
                self.send_devices(&v["action"], &ctx);
            }
            _ => {}
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(port), Some(uuid), Some(reg)) = (
        arg(&args, "-port"),
        arg(&args, "-pluginUUID"),
        arg(&args, "-registerEvent"),
    ) else {
        eprintln!(
            "Aufruf durch OpenDeck: blbattery -port N -pluginUUID U -registerEvent E -info J"
        );
        std::process::exit(1);
    };

    let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}"))
        .expect("WebSocket-Verbindung fehlgeschlagen");
    if let MaybeTlsStream::Plain(s) = ws.get_mut() {
        let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    }
    let _ = ws.send(Message::text(json!({"event":reg,"uuid":uuid}).to_string()));

    let mut app = App {
        ws,
        lang: Lang::from_info(&arg(&args, "-info").unwrap_or_default()),
        buttons: HashMap::new(),
        scanner: Scanner::start(),
        last_request: None,
        scan: None,
    };
    loop {
        match app.ws.read() {
            Ok(Message::Text(t)) => app.handle(t.as_str()),
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
        app.tick();
    }
}
