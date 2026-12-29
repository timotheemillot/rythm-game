//! Son : accompagnement, et piano du jeu pour les claviers qui n'ont pas leurs propres sons.
//!
//! Un seul fil remplit la carte son. Il publie des relevés « heure de l'ordinateur ↔ position jouée »
//! dont le jeu déduit la position exacte du morceau.

mod null;
mod synth;
#[cfg(windows)]
mod wasapi_out;

use crossbeam_queue::ArrayQueue;
use rythm_core::{midi::KeyEvent, song::Sound, Us};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed},
    Arc, Mutex,
};
use synth::Synth;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Exclusif si le jeu produit le son du piano, partagé sinon.
    Auto,
    Shared,
    Exclusive,
}

pub enum Command {
    /// Lance une séquence ; le temps 0 du morceau sera entendu après `lead` µs.
    Play { id: u32, sounds: Arc<Vec<Sound>>, lead: Us },
    Stop,
}

/// Ce que le fil audio partage avec le reste du jeu.
pub struct Shared {
    pub commands: ArrayQueue<Command>,
    pub live: Arc<ArrayQueue<KeyEvent>>,
    /// (heure en ns, position jouée en µs)
    pub clock: ArrayQueue<(i64, f64)>,
    /// (identifiant de la séquence, position de la carte son au temps 0 du morceau)
    pub started: ArrayQueue<(u32, f64)>,
    pub volume: AtomicU32,
    pub live_volume: AtomicU32,
    /// Temps entre l'écriture d'un son et sa sortie, en µs.
    pub latency_us: AtomicI64,
    pub underruns: AtomicU32,
    pub description: Mutex<String>,
    exclusive: AtomicBool,
    reopen: AtomicBool,
}

pub struct Audio {
    pub shared: Arc<Shared>,
}

impl Audio {
    pub fn start(exclusive: bool, silent: bool) -> Audio {
        let shared = Arc::new(Shared {
            commands: ArrayQueue::new(16),
            live: Arc::new(ArrayQueue::new(256)),
            clock: ArrayQueue::new(256),
            started: ArrayQueue::new(4),
            volume: AtomicU32::new(70),
            live_volume: AtomicU32::new(80),
            latency_us: AtomicI64::new(0),
            underruns: AtomicU32::new(0),
            description: Mutex::new("ouverture…".into()),
            exclusive: AtomicBool::new(exclusive),
            reopen: AtomicBool::new(false),
        });
        let s = shared.clone();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || run(s, silent))
            .expect("création du fil audio");
        Audio { shared }
    }

    pub fn set_exclusive(&self, on: bool) {
        if self.shared.exclusive.swap(on, Relaxed) != on {
            self.shared.reopen.store(true, Relaxed);
        }
    }
}

fn run(shared: Arc<Shared>, silent: bool) {
    let mut engine = Engine::new(shared.clone());
    loop {
        shared.reopen.store(false, Relaxed);
        #[cfg(windows)]
        if !silent {
            let exclusive = shared.exclusive.load(Relaxed);
            let mut result = wasapi_out::run(&mut engine, exclusive);
            if exclusive && result.is_err() {
                // Carte occupée ou mode exclusif interdit : on joue quand même.
                result = wasapi_out::run(&mut engine, false);
            }
            match result {
                Ok(()) => continue,
                Err(e) => *shared.description.lock().unwrap() = format!("aucune sortie audio ({e})"),
            }
        }
        if silent || cfg!(not(windows)) {
            *shared.description.lock().unwrap() = "sans son".into();
        }
        // Sans carte son, le morceau avance sur l'horloge de l'ordinateur ; on réessaie régulièrement.
        null::run(&mut engine, if silent { None } else { Some(3.0) });
    }
}

/// Produit les échantillons et tient le compte du temps, quelle que soit la sortie.
pub struct Engine {
    shared: Arc<Shared>,
    synth: Synth,
    rate: f64,
    /// Position de la carte son (µs) au début du flux en cours : la position ne recule jamais.
    base_us: f64,
    written: u64,
    sequence: Option<(Arc<Vec<Sound>>, usize, f64)>,
    offs: Vec<(f64, u32)>,
}

impl Engine {
    fn new(shared: Arc<Shared>) -> Engine {
        Engine {
            shared,
            synth: Synth::new(48_000.0),
            rate: 48_000.0,
            base_us: 0.0,
            written: 0,
            sequence: None,
            offs: Vec::with_capacity(1024),
        }
    }

    fn written_us(&self) -> f64 {
        self.base_us + self.written as f64 * 1e6 / self.rate
    }

    /// À appeler à l'ouverture d'une sortie.
    pub fn open(&mut self, rate: f64, description: String) {
        self.base_us = self.written_us();
        self.written = 0;
        self.rate = rate;
        self.synth = Synth::new(rate as f32);
        self.offs.clear();
        *self.shared.description.lock().unwrap() = description;
    }

    pub fn should_close(&self) -> bool {
        self.shared.reopen.load(Relaxed)
    }

    #[cfg(windows)]
    pub fn underrun(&self) {
        self.shared.underruns.fetch_add(1, Relaxed);
    }

    /// Relevé d'horloge : à `at_ns`, la carte son avait joué `position_s` secondes du flux en cours.
    pub fn report(&self, at_ns: i64, position_s: f64) {
        let position = self.base_us + position_s * 1e6;
        self.shared.clock.force_push((at_ns, position));
        let latency = (self.written_us() - position) as i64;
        let old = self.shared.latency_us.load(Relaxed);
        self.shared.latency_us.store(if old == 0 { latency } else { (old * 31 + latency) / 32 }, Relaxed);
    }

    /// Remplit `out` (stéréo entrelacée). Aucune allocation ni verrou ici.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        while let Some(c) = self.shared.commands.pop() {
            self.synth.release_all();
            self.offs.clear();
            self.sequence = None;
            if let Command::Play { id, sounds, lead } = c {
                let zero = self.written_us() + lead as f64;
                self.shared.started.force_push((id, zero));
                self.sequence = Some((sounds, 0, zero));
            }
        }
        while let Some(e) = self.shared.live.pop() {
            match e {
                KeyEvent::On { pitch, velocity } => self.synth.live_on(pitch, velocity),
                KeyEvent::Off { pitch } => self.synth.live_off(pitch),
                KeyEvent::Sustain(v) => self.synth.live_pedal(v >= 64),
            }
        }
        self.synth.volume = self.shared.volume.load(Relaxed) as f32 / 100.0;
        self.synth.live_volume = self.shared.live_volume.load(Relaxed) as f32 / 100.0;

        let frames = out.len() / 2;
        let step = 1e6 / self.rate;
        let start = self.written_us();
        let mut done = 0;
        // On coupe le tampon à chaque début ou fin de note : précision à l'échantillon près.
        while done < frames {
            let now = start + done as f64 * step;
            let mut next = frames;
            if let Some((sounds, at, zero)) = &mut self.sequence {
                while let Some(s) = sounds.get(*at) {
                    let due = *zero + s.start as f64;
                    if due > now {
                        next = next.min(done + ((due - now) / step).ceil() as usize);
                        break;
                    }
                    let voice = self.synth.note_on(s.voice, s.pitch, s.velocity);
                    if self.offs.len() < self.offs.capacity() {
                        self.offs.push((*zero + s.end as f64, voice));
                    }
                    *at += 1;
                }
            }
            let synth = &mut self.synth;
            self.offs.retain(|&(due, voice)| {
                if due <= now {
                    synth.note_off(voice);
                    return false;
                }
                next = next.min(done + ((due - now) / step).ceil() as usize);
                true
            });
            let next = next.clamp(done + 1, frames);
            self.synth.render(&mut out[done * 2..next * 2]);
            done = next;
        }
        self.synth.finish(out);
        self.written += frames as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rythm_core::song::Voice;

    fn engine() -> Engine {
        Engine::new(Audio::start(false, true).shared)
    }

    /// Une note écrite à 100 ms commence à l'échantillon attendu, quelle que soit la taille du tampon.
    #[test]
    fn notes_start_on_the_exact_sample() {
        for size in [64, 480, 1000] {
            let mut e = engine();
            // Le fil audio de test partage la file : on passe la séquence directement.
            let sounds = vec![Sound { start: 100_000, end: 300_000, pitch: 60, velocity: 100, voice: Voice::Piano }];
            e.sequence = Some((Arc::new(sounds), 0, 0.0));
            let mut all = vec![];
            while all.len() < 48_000 {
                let mut b = vec![0.0; size * 2];
                e.render(&mut b);
                all.extend(b);
            }
            let first = all.iter().position(|s| s.abs() > 1e-6).unwrap() / 2;
            assert!((4800..4810).contains(&first), "tampon {size} : {first}");
            assert!(all.iter().all(|s| s.abs() <= 1.0));
        }
    }

    #[test]
    fn position_never_goes_back_when_the_output_changes() {
        let mut e = engine();
        e.render(&mut [0.0; 9600]);
        assert_eq!(e.written_us(), 100_000.0);
        e.open(44_100.0, String::new());
        assert_eq!(e.written_us(), 100_000.0);
        e.render(&mut [0.0; 8820]);
        assert_eq!(e.written_us(), 200_000.0);
    }

    /// Le pire cas (tout le clavier enfoncé) doit rester loin du temps réel.
    #[test]
    fn full_polyphony_is_fast_enough() {
        let mut s = Synth::new(48_000.0);
        for p in 21..=108 {
            s.live_on(p, 100);
        }
        let mut b = vec![0.0; 48_000 * 2];
        let t = std::time::Instant::now();
        s.render(&mut b);
        s.finish(&mut b);
        let load = t.elapsed().as_secs_f64();
        println!("synthèse à pleine charge : {:.1} % d'un cœur", load * 100.0);
        assert!(load < 0.5);
    }
}
