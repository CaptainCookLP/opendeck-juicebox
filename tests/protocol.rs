//! End-to-End-Test: startet das echte Plugin gegen einen Fake-OpenDeck-WebSocket-Server.
//! Unter Linux kommt ein nachgebautes BlueZ auf einem eigenen D-Bus dazu.

use base64::Engine;
use serde_json::{json, Value};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tungstenite::{accept, Message, WebSocket};

const ACTION: &str = "io.github.captaincooklp.juicebox.battery";

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Deck {
    ws: WebSocket<TcpStream>,
    _plugin: Kill,
}

impl Deck {
    /// `bus` ersetzt den System-Bus des Plugins (nur unter Linux von Bedeutung).
    fn start(bus: &str) -> Deck {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port().to_string();
        let child = Command::new(env!("CARGO_BIN_EXE_blbattery"))
            .args(["-port", &port, "-pluginUUID", "UUID1"])
            .args(["-registerEvent", "registerPlugin"])
            .args(["-info", r#"{"application":{"language":"de"}}"#])
            .env("DBUS_SYSTEM_BUS_ADDRESS", bus)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let plugin = Kill(child);
        let (s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut deck = Deck {
            ws: accept(s).unwrap(),
            _plugin: plugin,
        };
        let reg = deck.recv();
        assert_eq!(reg["event"], "registerPlugin");
        assert_eq!(reg["uuid"], "UUID1");
        deck
    }

    fn recv(&mut self) -> Value {
        loop {
            if let Message::Text(t) = self.ws.read().unwrap() {
                return serde_json::from_str(t.as_str()).unwrap();
            }
        }
    }

    fn send(&mut self, event: &str, payload: Value) {
        let m =
            json!({"event":event,"action":ACTION,"context":"CTX","device":"D","payload":payload});
        self.ws.send(Message::text(m.to_string())).unwrap();
    }

    /// Naechstes Button-Bild als SVG-Text.
    fn image(&mut self) -> String {
        loop {
            let m = self.recv();
            if m["event"] == "setImage" {
                assert_eq!(m["context"], "CTX");
                let uri = m["payload"]["image"].as_str().unwrap();
                let b64 = uri.strip_prefix("data:image/svg+xml;base64,").unwrap();
                let raw = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .unwrap();
                return String::from_utf8(raw).unwrap();
            }
        }
    }
}

#[test]
fn shows_searching_then_a_result_without_devices() {
    let mut deck = Deck::start("unix:path=/gibt/es/nicht");
    deck.send("willAppear", json!({"settings":{}}));
    assert!(deck.image().contains("Suche…"));
    let result = deck.image();
    assert!(
        result.contains("Kein Bluetooth") || result.contains("Kein Gerät"),
        "{result}"
    );
}

#[cfg(target_os = "linux")]
mod bluez {
    use super::*;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::sync::{Arc, Mutex};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value as Variant};

    type Props = HashMap<String, OwnedValue>;
    type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

    struct Dev {
        address: &'static str,
        name: &'static str,
        icon: &'static str,
        connected: bool,
        battery: Option<u8>,
    }

    struct Manager(Arc<Mutex<Vec<Dev>>>);

    fn v<'a>(x: impl Into<Variant<'a>>) -> OwnedValue {
        x.into().try_to_owned().unwrap()
    }

    #[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
    impl Manager {
        fn get_managed_objects(&self) -> Objects {
            let mut out = Objects::new();
            for d in self.0.lock().unwrap().iter() {
                let mut ifaces = HashMap::from([(
                    "org.bluez.Device1".to_string(),
                    Props::from([
                        ("Address".into(), v(d.address)),
                        ("Alias".into(), v(d.name)),
                        ("Icon".into(), v(d.icon)),
                        ("Connected".into(), v(d.connected)),
                    ]),
                )]);
                if let Some(b) = d.battery {
                    ifaces.insert(
                        "org.bluez.Battery1".into(),
                        Props::from([("Percentage".into(), v(b))]),
                    );
                }
                let path = format!("/org/bluez/hci0/dev_{}", d.address.replace(':', "_"));
                out.insert(OwnedObjectPath::try_from(path).unwrap(), ifaces);
            }
            out
        }
    }

    struct Bluez {
        address: String,
        devices: Arc<Mutex<Vec<Dev>>>,
        _service: zbus::blocking::Connection,
        _daemon: Kill,
    }

    fn bluez() -> Bluez {
        let mut daemon = Kill(
            Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon wird fuer diesen Test gebraucht"),
        );
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_string();
        let dev = |address, name, icon, connected, battery| Dev {
            address,
            name,
            icon,
            connected,
            battery,
        };
        let devices = Arc::new(Mutex::new(vec![
            dev("AA:00:00:00:00:01", "A Maus", "input-mouse", true, Some(15)),
            dev(
                "AA:00:00:00:00:02",
                "B Tasten",
                "input-keyboard",
                true,
                Some(40),
            ),
            dev(
                "AA:00:00:00:00:03",
                "C Kopf",
                "audio-headset",
                true,
                Some(90),
            ),
            dev("AA:00:00:00:00:04", "Ohne Akku", "audio-card", true, None),
            dev(
                "AA:00:00:00:00:05",
                "Getrennt",
                "input-mouse",
                false,
                Some(50),
            ),
            dev(
                "AA:00:00:00:00:06",
                "Ungueltig",
                "input-mouse",
                true,
                Some(255),
            ),
        ]));
        let service = zbus::blocking::connection::Builder::address(address.as_str())
            .unwrap()
            .name("org.bluez")
            .unwrap()
            .serve_at("/", Manager(devices.clone()))
            .unwrap()
            .build()
            .unwrap();
        Bluez {
            address,
            devices,
            _service: service,
            _daemon: daemon,
        }
    }

    /// Hervorgehobener Punkt fuer Geraet `n` von `total`.
    fn active_dot(n: usize, total: usize) -> String {
        let x = 72.0 + (n as f32 - 1.0 - (total as f32 - 1.0) / 2.0) * 12.0;
        format!(r#"cx="{x:.1}" cy="136" r="3.5""#)
    }

    fn assert_shows(svg: &str, parts: &[&str]) {
        for p in parts {
            assert!(svg.contains(p), "{p} fehlt in {svg}");
        }
    }

    #[test]
    fn key_press_cycles_only_devices_with_battery() {
        let b = bluez();
        let mut deck = Deck::start(&b.address);
        deck.send("willAppear", json!({"settings":{}}));
        assert_shows(&deck.image(), &["Suche…"]);
        assert_shows(
            &deck.image(),
            &["A Maus", "15%", "#f97066", &active_dot(1, 3)],
        );
        deck.send("keyDown", json!({}));
        assert_shows(
            &deck.image(),
            &["B Tasten", "40%", "#fdb022", &active_dot(2, 3)],
        );
        deck.send("keyDown", json!({}));
        assert_shows(
            &deck.image(),
            &["C Kopf", "90%", "#32d583", &active_dot(3, 3)],
        );
        deck.send("keyDown", json!({}));
        assert_shows(&deck.image(), &["A Maus", &active_dot(1, 3)]);

        deck.send("sendToPlugin", json!({"cmd":"devices"}));
        let p = deck.recv()["payload"].clone();
        assert_eq!(p["status"], "ok");
        let list = p["devices"].as_array().unwrap();
        assert_eq!(list.len(), 5, "getrennte Geraete fehlen: {list:?}");
        let find = |n: &str| list.iter().find(|d| d["name"] == n).unwrap();
        assert_eq!(find("Ohne Akku")["battery"], Value::Null);
        assert_eq!(find("Ungueltig")["battery"], Value::Null);
        assert_eq!(find("C Kopf")["kind"], "headset");
    }

    #[test]
    fn timer_switches_and_settings_apply() {
        let b = bluez();
        let mut deck = Deck::start(&b.address);
        let settings = json!({"interval":1,"low":10,"mid":15,"colorMid":"#123456"});
        deck.send("willAppear", json!({"settings":settings}));
        assert_shows(&deck.image(), &["Suche…"]);
        // Der Timer laeuft schon waehrend der Suche, daher ist das erste Geraet nicht festgelegt.
        let mut seen: Vec<String> = (0..4).map(|_| deck.image()).collect();
        let maus = seen.iter().position(|s| s.contains("A Maus")).unwrap();
        assert_shows(&seen[maus], &["#123456"]);
        seen.truncate(3);
        for n in ["A Maus", "B Tasten", "C Kopf"] {
            assert!(seen.iter().any(|s| s.contains(n)), "{n}");
        }
    }

    #[test]
    fn pinned_device_stays_on_its_key() {
        let b = bluez();
        let mut deck = Deck::start(&b.address);
        let settings = json!({"device":"aa0000000002","deviceName":"Alter Name",
            "deviceKind":"keyboard","interval":1});
        deck.send("willAppear", json!({"settings":settings}));
        assert_shows(&deck.image(), &["Suche…", "Alter Name"]);
        let svg = deck.image();
        assert_shows(&svg, &["B Tasten", "40%"]);
        assert!(!svg.contains("<circle"), "keine Punkte: {svg}");

        // Weder Timer noch Tastendruck wechseln das Geraet, der Druck liest neu ein.
        std::thread::sleep(Duration::from_millis(1500));
        b.devices.lock().unwrap()[1].battery = Some(39);
        deck.send("keyDown", json!({}));
        assert_shows(&deck.image(), &["B Tasten", "39%"]);

        b.devices.lock().unwrap()[1].battery = None;
        deck.send("keyDown", json!({}));
        assert_shows(&deck.image(), &["B Tasten", "Kein Wert"]);

        b.devices.lock().unwrap()[1].connected = false;
        deck.send("keyDown", json!({}));
        assert_shows(&deck.image(), &["Alter Name", "Getrennt"]);

        b.devices.lock().unwrap()[1].connected = true;
        b.devices.lock().unwrap()[1].battery = Some(80);
        deck.send("keyDown", json!({}));
        assert_shows(&deck.image(), &["B Tasten", "80%"]);

        // Pin geloest: wieder alle Geraete.
        deck.send("didReceiveSettings", json!({"settings":{"device":""}}));
        assert_shows(&deck.image(), &["A Maus", &active_dot(1, 3)]);
        deck.send("sendToPlugin", json!({"cmd":"devices"}));
        assert_eq!(deck.recv()["payload"]["devices"][0]["id"], "aa0000000001");
    }

    #[test]
    fn disconnected_device_disappears_after_rescan() {
        let b = bluez();
        let mut deck = Deck::start(&b.address);
        deck.send("willAppear", json!({"settings":{}}));
        assert_shows(&deck.image(), &["Suche…"]);
        assert_shows(&deck.image(), &["A Maus", &active_dot(1, 3)]);
        b.devices.lock().unwrap()[0].connected = false;
        deck.send("sendToPlugin", json!({"cmd":"rescan"}));
        assert_shows(&deck.image(), &["B Tasten", &active_dot(1, 2)]);
        for d in b.devices.lock().unwrap().iter_mut() {
            d.connected = false;
        }
        deck.send("sendToPlugin", json!({"cmd":"rescan"}));
        assert_shows(&deck.image(), &["Kein Gerät"]);
    }
}
