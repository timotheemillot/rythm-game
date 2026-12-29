//! Entrée du piano.
//!
//! Le pilote appelle [`Sink::message`] sur son propre fil : la frappe est datée là, avant tout le
//! reste, puis envoyée au jeu et au synthétiseur par des files sans verrou. L'affichage ne peut donc
//! ni la retarder ni en fausser l'heure.

use crate::clock::now_ns;
use crossbeam_queue::ArrayQueue;
use midir::{Ignore, MidiInput, MidiInputConnection};
use rythm_core::midi::{self, KeyEvent};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
pub struct Stamped {
    pub at_ns: i64,
    pub event: KeyEvent,
}

/// Points d'arrivée d'une frappe, partagés entre un vrai piano et le piano simulé.
#[derive(Clone)]
pub struct Sink {
    pub game: Arc<ArrayQueue<Stamped>>,
    pub synth: Arc<ArrayQueue<KeyEvent>>,
    pub synth_on: Arc<AtomicBool>,
    /// Irrégularité du trajet pilote → jeu, en µs (moyenne glissante).
    pub jitter_us: Arc<AtomicI64>,
}

impl Sink {
    pub fn new(synth: Arc<ArrayQueue<KeyEvent>>) -> Sink {
        Sink {
            game: Arc::new(ArrayQueue::new(4096)),
            synth,
            synth_on: Arc::new(AtomicBool::new(false)),
            jitter_us: Arc::new(AtomicI64::new(-1)),
        }
    }

    pub fn message(&self, bytes: &[u8]) {
        let at_ns = now_ns();
        let Some(event) = midi::parse(bytes) else { return };
        if self.synth_on.load(Relaxed) {
            let _ = self.synth.push(event);
        }
        let _ = self.game.push(Stamped { at_ns, event });
    }
}

#[derive(Clone, Default)]
pub struct Devices {
    pub names: Vec<String>,
    pub connected: Option<String>,
    pub error: Option<String>,
}

pub struct MidiIn {
    pub devices: Arc<Mutex<Devices>>,
    wanted: Arc<Mutex<Option<String>>>,
    watcher: std::thread::Thread,
}

impl MidiIn {
    /// Surveille les branchements sur un fil à part : brancher le piano en cours de route suffit.
    pub fn start(sink: Sink, wanted: Option<String>) -> MidiIn {
        let devices = Arc::new(Mutex::new(Devices::default()));
        let wanted = Arc::new(Mutex::new(wanted));
        let (d, w) = (devices.clone(), wanted.clone());
        let handle = std::thread::Builder::new()
            .name("midi-surveillance".into())
            .spawn(move || {
                let mut connection: Option<(String, MidiInputConnection<()>)> = None;
                loop {
                    let wanted = w.lock().unwrap().clone();
                    let state = scan(&sink, wanted, &mut connection);
                    // Un piano connecté est moins surveillé, pour ne pas déranger le pilote en pleine partie.
                    let pause = if state.connected.is_some() { 5000 } else { 1000 };
                    *d.lock().unwrap() = state;
                    std::thread::park_timeout(Duration::from_millis(pause));
                }
            })
            .expect("création du fil MIDI");
        MidiIn { devices, wanted, watcher: handle.thread().clone() }
    }

    pub fn choose(&self, name: Option<String>) {
        let mut wanted = self.wanted.lock().unwrap();
        if *wanted != name {
            *wanted = name;
            self.watcher.unpark();
        }
    }
}

fn scan(sink: &Sink, wanted: Option<String>, connection: &mut Option<(String, MidiInputConnection<()>)>) -> Devices {
    let mut input = match MidiInput::new("Rythm Game") {
        Ok(i) => i,
        Err(e) => return Devices { error: Some(e.to_string()), ..Default::default() },
    };
    input.ignore(Ignore::All);
    let ports = input.ports();
    let names: Vec<String> = ports.iter().map(|p| input.port_name(p).unwrap_or_default()).collect();
    let target = pick(&names, wanted.as_deref());
    let target_name = target.map(|i| names[i].clone());
    let mut error = None;
    if connection.as_ref().map(|c| &c.0) != target_name.as_ref() {
        *connection = None;
        if let (Some(i), Some(name)) = (target, target_name) {
            let s = sink.clone();
            // Compare l'horloge du pilote à la nôtre pour mesurer la régularité du trajet.
            let mut last: Option<(u64, i64)> = None;
            let opened = input.connect(
                &ports[i],
                "piano",
                move |driver_us, bytes, _| {
                    s.message(bytes);
                    let now = now_ns() / 1000;
                    if let Some((d, n)) = last {
                        let gap = ((now - n) - (driver_us as i64 - d as i64)).abs();
                        let old = s.jitter_us.load(Relaxed);
                        s.jitter_us.store(if old < 0 { gap } else { (old * 15 + gap) / 16 }, Relaxed);
                    }
                    last = Some((driver_us, now));
                },
                (),
            );
            match opened {
                Ok(c) => *connection = Some((name, c)),
                Err(e) => error = Some(format!("{name} : {e} (déjà utilisé par un autre logiciel ?)")),
            }
        }
    }
    Devices { names, connected: connection.as_ref().map(|c| c.0.clone()), error }
}

/// Le clavier choisi, sinon le premier qui ressemble à un piano, sinon le premier port réel.
fn pick(names: &[String], wanted: Option<&str>) -> Option<usize> {
    if let Some(i) = wanted.and_then(|w| names.iter().position(|n| n == w)) {
        return Some(i);
    }
    let has = |n: &String, words: &[&str]| words.iter().any(|w| n.to_lowercase().contains(w));
    names
        .iter()
        .position(|n| has(n, &["piano", "yamaha", "keyboard", "clavier"]))
        .or_else(|| names.iter().position(|n| !has(n, &["loopback", "loopmidi", "through"])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_a_piano_first() {
        let n: Vec<String> = ["Midi Through 0", "Launchpad", "Digital Piano"].map(String::from).into();
        assert_eq!(pick(&n, None), Some(2));
        assert_eq!(pick(&n, Some("Launchpad")), Some(1));
        assert_eq!(pick(&n, Some("débranché")), Some(2));
        assert_eq!(pick(&n[..2], None), Some(1));
        assert_eq!(pick(&n[..1], None), None);
    }
}
