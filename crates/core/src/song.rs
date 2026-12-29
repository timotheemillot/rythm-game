//! Format des morceaux.
//!
//! Les positions sont stockées en *ticks* musicaux (480 par noire), jamais en millisecondes :
//! c'est ce qu'il faudra au mode partition et à l'éditeur. [`Song::compile`] les convertit en temps réel.

use crate::{keys, Us};
use serde::{Deserialize, Serialize};

pub const PPQ: u32 = 480;
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Song {
    pub format: u32,
    pub id: String,
    pub title: String,
    pub composer: String,
    pub tempos: Vec<Tempo>,
    pub meters: Vec<Meter>,
    /// Armure : nombre de dièses (positif) ou de bémols (négatif). Pour le mode partition.
    #[serde(default)]
    pub key_fifths: i8,
    /// Accompagnement commun à tous les niveaux.
    #[serde(default)]
    pub backing: Vec<BackingNote>,
    pub charts: Vec<Chart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    pub tick: u32,
    pub us_per_quarter: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub tick: u32,
    pub beats: u8,
    pub unit: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hand {
    Left,
    Right,
}

/// Une note à jouer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartNote {
    pub tick: u32,
    pub len: u32,
    pub pitch: u8,
    pub hand: Hand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    Piano,
    Bass,
    Pad,
    /// Percussions, numérotées comme en General MIDI (36 grosse caisse, 38 caisse claire, 42 charleston).
    Drums,
}

/// Une note jouée par le jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackingNote {
    pub tick: u32,
    pub len: u32,
    pub pitch: u8,
    pub velocity: u8,
    pub voice: Voice,
}

/// Un niveau de difficulté.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    pub name: String,
    pub notes: Vec<ChartNote>,
    /// Accompagnement propre à ce niveau (par exemple les notes retirées pour simplifier).
    #[serde(default)]
    pub backing: Vec<BackingNote>,
    /// Pédale forte : (tick, enfoncée). Enregistrée mais pas encore notée.
    #[serde(default)]
    pub pedal: Vec<(u32, bool)>,
}

impl Chart {
    /// Touche la plus grave et la plus aiguë.
    pub fn range(&self) -> (u8, u8) {
        let p = || self.notes.iter().map(|n| n.pitch);
        (p().min().unwrap_or(60), p().max().unwrap_or(60))
    }
}

/// Une note à jouer, en temps réel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub start: Us,
    pub end: Us,
    pub pitch: u8,
    pub hand: Hand,
}

#[derive(Clone, Copy, Debug)]
pub struct Sound {
    pub start: Us,
    pub end: Us,
    pub pitch: u8,
    pub velocity: u8,
    pub voice: Voice,
}

/// Un temps de la mesure, pour les lignes de l'écran et le métronome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    pub time: Us,
    pub downbeat: bool,
}

/// Un niveau prêt à jouer.
#[derive(Clone, Debug)]
pub struct Compiled {
    pub notes: Vec<Note>,
    pub backing: Vec<Sound>,
    pub beats: Vec<Beat>,
    pub end: Us,
    /// Empreinte des notes et de leurs temps : un score n'est comparable qu'à empreinte égale.
    pub hash: u64,
}

impl Song {
    pub fn from_json(text: &str) -> Result<Song, String> {
        let song: Song = serde_json::from_str(text).map_err(|e| e.to_string())?;
        song.validate()?;
        Ok(song)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("un morceau est toujours sérialisable")
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT {
            return Err(format!("format {} inconnu (attendu : {FORMAT})", self.format));
        }
        if self.tempos.first().map(|t| t.tick) != Some(0) || self.meters.first().map(|m| m.tick) != Some(0) {
            return Err("le tempo et la mesure doivent être définis dès le début".into());
        }
        if self.tempos.windows(2).any(|w| w[0].tick >= w[1].tick)
            || self.meters.windows(2).any(|w| w[0].tick >= w[1].tick)
            || self.tempos.iter().any(|t| t.us_per_quarter == 0)
            || self.meters.iter().any(|m| m.beats == 0 || !m.unit.is_power_of_two() || m.unit > 32)
        {
            return Err("tempo ou mesure invalide".into());
        }
        if self.charts.is_empty() {
            return Err("aucun niveau".into());
        }
        for c in &self.charts {
            if c.notes.is_empty() {
                return Err(format!("le niveau « {} » est vide", c.name));
            }
            let mut free_at = [0u64; 128];
            let mut last = 0;
            for n in &c.notes {
                if !(keys::LOWEST..=keys::HIGHEST).contains(&n.pitch) || n.len == 0 {
                    return Err(format!("note invalide dans « {} » (tick {})", c.name, n.tick));
                }
                if n.tick < last {
                    return Err(format!("notes non triées dans « {} »", c.name));
                }
                last = n.tick;
                let free = &mut free_at[n.pitch as usize];
                if (n.tick as u64) < *free {
                    return Err(format!("{} se chevauche dans « {} » (tick {})", keys::name(n.pitch), c.name, n.tick));
                }
                *free = n.tick as u64 + n.len as u64;
            }
        }
        Ok(())
    }

    /// Temps réel d'un tick.
    pub fn time_of(&self, tick: u32) -> Us {
        let mut us_x_ppq = 0i128;
        for (i, t) in self.tempos.iter().enumerate() {
            let until = self.tempos.get(i + 1).map_or(tick, |n| n.tick.min(tick));
            if until <= t.tick {
                break;
            }
            us_x_ppq += (until - t.tick) as i128 * t.us_per_quarter as i128;
        }
        ((us_x_ppq + PPQ as i128 / 2) / PPQ as i128) as Us
    }

    pub fn compile(&self, chart: usize) -> Compiled {
        let chart = &self.charts[chart];
        let notes: Vec<Note> = chart
            .notes
            .iter()
            .map(|n| Note {
                start: self.time_of(n.tick),
                end: self.time_of(n.tick.saturating_add(n.len)),
                pitch: n.pitch,
                hand: n.hand,
            })
            .collect();
        let mut backing: Vec<Sound> = self
            .backing
            .iter()
            .chain(&chart.backing)
            .map(|b| Sound {
                start: self.time_of(b.tick),
                end: self.time_of(b.tick.saturating_add(b.len)),
                pitch: b.pitch,
                velocity: b.velocity,
                voice: b.voice,
            })
            .collect();
        backing.sort_by_key(|s| s.start);

        let last_tick = chart.notes.iter().map(|n| n.tick.saturating_add(n.len)).max().unwrap_or(0);
        let mut beats = Vec::new();
        let (mut tick, mut meter, mut in_bar) = (0u32, 0usize, 0u8);
        while tick <= last_tick && beats.len() < 200_000 {
            while self.meters.get(meter + 1).is_some_and(|m| m.tick <= tick) {
                meter += 1;
                in_bar = 0;
            }
            let m = self.meters[meter];
            beats.push(Beat { time: self.time_of(tick), downbeat: in_bar == 0 });
            in_bar = (in_bar + 1) % m.beats;
            tick += PPQ * 4 / m.unit as u32;
        }

        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for n in &notes {
            for v in [n.start, n.end, n.pitch as i64] {
                for b in v.to_le_bytes() {
                    hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
        let end = notes.iter().map(|n| n.end).max().unwrap_or(0);
        Compiled { notes, backing, beats, end, hash }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Song {
        let note = |tick, pitch| ChartNote { tick, len: 240, pitch, hand: Hand::Right };
        Song {
            format: FORMAT,
            id: "t".into(),
            title: "t".into(),
            composer: String::new(),
            tempos: vec![Tempo { tick: 0, us_per_quarter: 500_000 }, Tempo { tick: 960, us_per_quarter: 250_000 }],
            meters: vec![Meter { tick: 0, beats: 3, unit: 4 }],
            key_fifths: 0,
            backing: vec![],
            charts: vec![Chart { name: "a".into(), notes: vec![note(0, 60), note(960, 60), note(1440, 62)], backing: vec![], pedal: vec![] }],
        }
    }

    #[test]
    fn tempo_changes_are_applied() {
        let c = song().compile(0);
        assert_eq!(c.notes.iter().map(|n| n.start).collect::<Vec<_>>(), [0, 1_000_000, 1_250_000]);
        assert_eq!(c.beats.iter().map(|b| b.downbeat).collect::<Vec<_>>(), [true, false, false, true]);
    }

    #[test]
    fn json_round_trip() {
        let s = song();
        assert_eq!(Song::from_json(&s.to_json()).unwrap(), s);
    }

    #[test]
    fn rejects_broken_songs() {
        let mut s = song();
        s.charts[0].notes[1].tick = 100;
        assert!(s.validate().is_err(), "chevauchement");
        let mut s = song();
        s.charts[0].notes[0].pitch = 10;
        assert!(s.validate().is_err(), "hors du piano");
        let mut s = song();
        s.tempos.clear();
        assert!(s.validate().is_err(), "sans tempo");
        let mut s = song();
        s.format = 99;
        assert!(s.validate().is_err());
    }
}
