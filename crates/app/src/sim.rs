//! Piano simulé : envoie de vrais messages MIDI, à l'heure réelle, par le même chemin qu'un clavier.
//! Il sert au mode démonstration et aux tests automatiques.

use crate::{clock::now_ns, midi_in::Sink};
use rythm_core::{song::Compiled, Us};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};

pub struct Sim {
    stop: Arc<AtomicBool>,
    /// Heure de l'ordinateur (ns) à laquelle le morceau commence ; tenue à jour par le jeu.
    pub origin_ns: Arc<AtomicI64>,
    /// Écart réel (µs) de chaque frappe avec la note, retards de Windows compris. Comparé à ce que
    /// le jeu a jugé, il donne l'erreur propre à la chaîne de mesure.
    pub sent: Arc<Mutex<Vec<Us>>>,
}

impl Sim {
    pub fn start(song: &Compiled, jitter_us: Us, sink: Sink) -> Sim {
        let mut events: Vec<(Us, [u8; 3], Us)> = Vec::new();
        let mut seed = 0x2545_F491u32;
        for n in &song.notes {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let error = if jitter_us == 0 { 0 } else { (seed as i64 % (2 * jitter_us + 1)) - jitter_us };
            events.push((n.start + error, [0x90, n.pitch, 80], n.start));
            events.push((n.end + error - 10_000, [0x90, n.pitch, 0], 0));
        }
        events.sort_by_key(|e| e.0);
        let stop = Arc::new(AtomicBool::new(false));
        let origin_ns = Arc::new(AtomicI64::new(i64::MAX));
        let sent = Arc::new(Mutex::new(Vec::with_capacity(song.notes.len())));
        let (s, o, log) = (stop.clone(), origin_ns.clone(), sent.clone());
        std::thread::Builder::new()
            .name("piano-simule".into())
            .spawn(move || {
                let mut down = [false; 128];
                'notes: for (t, bytes, start) in events {
                    loop {
                        if s.load(Relaxed) {
                            break 'notes;
                        }
                        let origin = o.load(Relaxed);
                        let wait = if origin == i64::MAX { 5_000_000 } else { origin + t * 1000 - now_ns() };
                        if wait <= 0 {
                            break;
                        }
                        // On dort par petits pas, puis on attend activement la dernière demi-milliseconde.
                        if wait > 500_000 {
                            std::thread::sleep(Duration::from_nanos((wait as u64 - 400_000).min(5_000_000)));
                        } else {
                            std::hint::spin_loop();
                        }
                    }
                    down[bytes[1] as usize] = bytes[2] > 0;
                    let at = (now_ns() - o.load(Relaxed)) / 1000 - start;
                    sink.message(&bytes);
                    if bytes[2] > 0 {
                        log.lock().unwrap().push(at);
                    }
                }
                for p in (0..128u8).filter(|&p| down[p as usize]) {
                    sink.message(&[0x90, p, 0]);
                }
            })
            .expect("création du piano simulé");
        Sim { stop, origin_ns, sent }
    }
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
