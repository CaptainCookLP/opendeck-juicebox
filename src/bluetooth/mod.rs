//! Verbundene Bluetooth-Geraete samt Akkustand lesen.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use self::windows as platform;

use crate::device::{normalize, Device};
use std::sync::mpsc::{channel, Receiver, Sender};

/// Ergebnis eines Durchlaufs; `Err`, wenn Bluetooth gar nicht abgefragt werden konnte.
pub type Scan = Result<Vec<Device>, String>;

/// Liest in einem eigenen Thread, weil Funkabfragen Sekunden dauern koennen.
pub struct Scanner {
    request: Sender<()>,
    result: Receiver<Scan>,
    pending: bool,
}

impl Scanner {
    pub fn start() -> Self {
        let (request, requests) = channel::<()>();
        let (results, result) = channel();
        std::thread::spawn(move || {
            let mut reader = platform::Reader::default();
            while requests.recv().is_ok() {
                if results.send(reader.scan().map(normalize)).is_err() {
                    break;
                }
            }
        });
        Scanner {
            request,
            result,
            pending: false,
        }
    }

    /// Startet einen Durchlauf, sofern nicht schon einer laeuft.
    pub fn request(&mut self) {
        if !self.pending {
            self.pending = self.request.send(()).is_ok();
        }
    }

    pub fn poll(&mut self) -> Option<Scan> {
        let r = self.result.try_recv().ok()?;
        self.pending = false;
        Some(r)
    }
}
