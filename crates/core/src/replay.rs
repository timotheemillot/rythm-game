//! Enregistrement d'une partie : les frappes horodatées suffisent à recalculer le score.

use crate::{judge::Judge, midi::KeyEvent, song::Compiled, Us};
use serde::{Deserialize, Serialize};

pub const RULES: u32 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    /// Version des règles de score, à augmenter si le jugement change.
    pub rules: u32,
    pub song: String,
    pub chart: String,
    pub hash: u64,
    /// (temps en µs, touche, 128 pour la pédale ou [`PAUSE`], vélocité ou 0 au relâchement)
    pub events: Vec<(Us, u8, u8)>,
}

/// Mise en pause, à la place du numéro de touche.
pub const PAUSE: u8 = 129;

pub fn pack(t: Us, e: KeyEvent) -> (Us, u8, u8) {
    match e {
        KeyEvent::On { pitch, velocity } => (t, pitch, velocity),
        KeyEvent::Off { pitch } => (t, pitch, 0),
        KeyEvent::Sustain(v) => (t, 128, v),
    }
}

fn unpack(pitch: u8, v: u8) -> KeyEvent {
    match (pitch, v) {
        (128.., v) => KeyEvent::Sustain(v),
        (pitch, 0) => KeyEvent::Off { pitch },
        (pitch, velocity) => KeyEvent::On { pitch, velocity },
    }
}

impl Replay {
    /// Rejoue la partie. Refuse si le morceau ou les règles ont changé depuis.
    pub fn run(&self, song: &Compiled) -> Result<Judge, String> {
        if self.rules != RULES || self.hash != song.hash {
            return Err("cette partie a été jouée sur une autre version du morceau ou des règles".into());
        }
        let mut judge = Judge::new(song);
        for &(t, p, v) in &self.events {
            if p == PAUSE {
                judge.pause(t);
            } else {
                judge.event(t, unpack(p, v));
            }
        }
        judge.advance(song.end + 10_000_000);
        Ok(judge)
    }
}
