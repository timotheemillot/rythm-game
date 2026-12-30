//! Jugement des frappes et score.
//!
//! Le résultat ne dépend que du morceau et de la suite des frappes horodatées. Appeler [`Judge::advance`]
//! plus ou moins souvent (donc jouer à 60 ou 1000 images par seconde) ne change rien au score.

use crate::{
    midi::KeyEvent,
    song::{Compiled, Note},
    Us,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Exact,
    Perfect,
    Good,
    Fair,
    Miss,
}

/// Demi-largeur des fenêtres, en µs, de la plus stricte à la plus large.
pub const WINDOWS: [(Tier, Us); 4] =
    [(Tier::Exact, 18_000), (Tier::Perfect, 36_000), (Tier::Good, 70_000), (Tier::Fair, 120_000)];
pub const MISS_WINDOW: Us = 120_000;

impl Tier {
    pub const ALL: [Tier; 5] = [Tier::Exact, Tier::Perfect, Tier::Good, Tier::Fair, Tier::Miss];

    pub fn of(error: Us) -> Tier {
        WINDOWS.iter().find(|w| error.abs() <= w.1).map_or(Tier::Miss, |w| w.0)
    }

    pub fn points(self) -> i64 {
        [1000, 950, 700, 300, 0][self as usize]
    }

    pub fn label(self) -> &'static str {
        ["Exact", "Parfait", "Bien", "Moyen", "Raté"][self as usize]
    }
}

const HOLD_POINTS: i64 = 500;
/// En dessous de cette durée, une note est une simple frappe : le relâchement ne compte pas.
const HOLD_MIN: Us = 350_000;
/// Marge de relâchement : tenir jusqu'à 200 ms avant la fin, ou 75 % de la durée, donne tous les points.
const RELEASE_GRACE: Us = 200_000;
/// Combo à partir duquel chaque note rapporte le bonus maximal.
const COMBO_CAP: i64 = 100;
const PART_ACCURACY: i64 = 900_000;
const PART_COMBO: i64 = 100_000;
/// Une fausse note n'est comptée qu'autour du morceau : on peut essayer son clavier avant.
const GHOST_MARGIN: Us = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteState {
    Waiting,
    Missed,
    Hit,
    Holding,
    HoldDone,
    HoldDropped,
}

/// Ce qui vient de se passer, pour l'affichage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feedback {
    Hit { note: usize, tier: Tier, error: Us },
    Miss { note: usize },
    /// Touche enfoncée sans note à jouer.
    Ghost { pitch: u8 },
    HoldDone { note: usize },
    HoldDropped { note: usize },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// Nombre de notes par jugement, dans l'ordre de [`Tier::ALL`].
    pub tiers: [u32; 5],
    /// Fausses notes : comptées pour information, sans effet sur le score.
    pub ghosts: u32,
    pub holds_done: u32,
    pub holds_dropped: u32,
    pub combo: u32,
    pub max_combo: u32,
    #[serde(default)]
    pub pauses: u32,
}

pub struct Judge {
    notes: Vec<Note>,
    state: Vec<NoteState>,
    by_pitch: Vec<Vec<u32>>,
    next_in_pitch: [usize; 128],
    next_miss: usize,
    held: [Option<u32>; 128],
    down: [bool; 128],
    now: Us,
    /// Reprise après une pause : avant cette heure, les fausses notes ne sont pas comptées.
    resumes_at: Us,
    earned: i64,
    seen: i64,
    combo_points: i64,
    max_points: i64,
    max_combo_points: i64,
    health: i32,
    pub totals: Totals,
    pub errors: Vec<Us>,
    pub feedback: Vec<Feedback>,
}

/// Vrai si la note doit être tenue.
pub fn is_hold(n: &Note) -> bool {
    n.end - n.start >= HOLD_MIN
}

/// Durée à tenir pour obtenir tous les points.
fn hold_needed(n: &Note) -> Us {
    let len = n.end - n.start;
    (len * 3 / 4).min(len - RELEASE_GRACE).max(1)
}

impl Judge {
    pub fn new(song: &Compiled) -> Judge {
        let notes = song.notes.clone();
        let mut by_pitch = vec![Vec::new(); 128];
        for (i, n) in notes.iter().enumerate() {
            by_pitch[n.pitch as usize].push(i as u32);
        }
        let max_points = notes.iter().map(|n| 1000 + if is_hold(n) { HOLD_POINTS } else { 0 }).sum();
        let max_combo_points = (1..=notes.len() as i64).map(|c| c.min(COMBO_CAP)).sum();
        Judge {
            state: vec![NoteState::Waiting; notes.len()],
            errors: Vec::with_capacity(notes.len()),
            feedback: Vec::with_capacity(64),
            notes,
            by_pitch,
            next_in_pitch: [0; 128],
            next_miss: 0,
            held: [None; 128],
            down: [false; 128],
            now: Us::MIN,
            resumes_at: Us::MIN,
            earned: 0,
            seen: 0,
            combo_points: 0,
            max_points,
            max_combo_points,
            health: 1000,
            totals: Totals::default(),
        }
    }

    pub fn state(&self, note: usize) -> NoteState {
        self.state[note]
    }

    pub fn finished(&self) -> bool {
        self.next_miss >= self.notes.len() && self.held.iter().all(Option::is_none)
    }

    /// Fait avancer le temps : marque les notes ratées et termine les tenues.
    pub fn advance(&mut self, t: Us) {
        if t <= self.now {
            return;
        }
        self.now = t;
        while let Some(n) = self.notes.get(self.next_miss) {
            if self.state[self.next_miss] == NoteState::Waiting {
                if n.start + MISS_WINDOW >= t {
                    break;
                }
                self.miss(self.next_miss);
            }
            self.next_miss += 1;
        }
        for pitch in 0..128 {
            if let Some(i) = self.held[pitch] {
                let n = self.notes[i as usize];
                if t >= n.start + hold_needed(&n) {
                    self.end_hold(pitch, t);
                }
            }
        }
    }

    /// Met la partie en pause. Le joueur va lâcher ses touches : les tenues en cours sont acquises.
    /// À la reprise, le temps recule de quelques secondes ; les notes déjà jugées le restent.
    pub fn pause(&mut self, t: Us) {
        self.advance(t);
        for pitch in 0..128 {
            if let Some(i) = self.held[pitch] {
                let n = self.notes[i as usize];
                self.end_hold(pitch, n.start + hold_needed(&n));
            }
        }
        self.down = [false; 128];
        self.resumes_at = self.now;
        self.totals.pauses += 1;
    }

    pub fn event(&mut self, t: Us, event: KeyEvent) {
        // Une frappe horodatée légèrement avant la dernière avancée garde son heure exacte.
        self.advance(t);
        match event {
            KeyEvent::On { pitch, .. } if pitch < 128 => {
                if self.down[pitch as usize] {
                    self.end_hold(pitch as usize, t);
                }
                self.down[pitch as usize] = true;
                self.press(t, pitch);
            }
            KeyEvent::Off { pitch } if pitch < 128 => {
                self.down[pitch as usize] = false;
                self.end_hold(pitch as usize, t);
            }
            _ => {}
        }
    }

    fn press(&mut self, t: Us, pitch: u8) {
        let lane = &self.by_pitch[pitch as usize];
        let cursor = &mut self.next_in_pitch[pitch as usize];
        while lane.get(*cursor).is_some_and(|&i| self.state[i as usize] != NoteState::Waiting) {
            *cursor += 1;
        }
        let candidate = |k: usize| {
            let i = *lane.get(k)? as usize;
            let error = t - self.notes[i].start;
            (error.abs() <= MISS_WINDOW).then_some((i, error))
        };
        let mut found = candidate(*cursor);
        // Notes répétées : si la première est déjà bien en retard et que la suivante est plus proche,
        // c'est la suivante que le joueur vise. La première sera comptée ratée.
        if let (Some((_, e0)), Some((i1, e1))) = (found, candidate(*cursor + 1)) {
            if e0 > WINDOWS[2].1 && e1.abs() < e0 {
                found = Some((i1, e1));
            }
        }
        match found {
            Some((i, error)) => self.hit(i, error),
            None => self.ghost(t, pitch),
        }
    }

    fn hit(&mut self, i: usize, error: Us) {
        let tier = Tier::of(error);
        self.totals.tiers[tier as usize] += 1;
        self.earned += tier.points();
        self.seen += 1000;
        self.totals.combo += 1;
        self.totals.max_combo = self.totals.max_combo.max(self.totals.combo);
        self.combo_points += (self.totals.combo as i64).min(COMBO_CAP);
        self.heal([12, 10, 6, 0, 0][tier as usize]);
        self.errors.push(error);
        let n = self.notes[i];
        if is_hold(&n) {
            self.state[i] = NoteState::Holding;
            self.held[n.pitch as usize] = Some(i as u32);
        } else {
            self.state[i] = NoteState::Hit;
        }
        self.feedback.push(Feedback::Hit { note: i, tier, error });
    }

    fn miss(&mut self, i: usize) {
        self.state[i] = NoteState::Missed;
        self.totals.tiers[Tier::Miss as usize] += 1;
        self.totals.combo = 0;
        self.seen += 1000 + if is_hold(&self.notes[i]) { HOLD_POINTS } else { 0 };
        self.heal(-60);
        self.feedback.push(Feedback::Miss { note: i });
    }

    fn ghost(&mut self, t: Us, pitch: u8) {
        let (Some(first), Some(last)) = (self.notes.first(), self.notes.last()) else { return };
        if t < self.resumes_at || t < first.start - GHOST_MARGIN || t > last.start + GHOST_MARGIN {
            return;
        }
        self.totals.ghosts += 1;
        self.feedback.push(Feedback::Ghost { pitch });
    }

    fn end_hold(&mut self, pitch: usize, t: Us) {
        let Some(i) = self.held[pitch].take() else { return };
        let i = i as usize;
        let n = self.notes[i];
        // Compté depuis le début écrit de la note, que la frappe ait été en avance ou en retard.
        let (needed, kept) = (hold_needed(&n), (t - n.start).max(0));
        self.seen += HOLD_POINTS;
        self.earned += HOLD_POINTS * kept.min(needed) / needed;
        if kept * 2 >= needed {
            self.totals.holds_done += 1;
            self.state[i] = NoteState::HoldDone;
            self.feedback.push(Feedback::HoldDone { note: i });
        } else {
            self.totals.holds_dropped += 1;
            self.totals.combo = 0;
            self.state[i] = NoteState::HoldDropped;
            self.heal(-20);
            self.feedback.push(Feedback::HoldDropped { note: i });
        }
    }

    fn heal(&mut self, by: i32) {
        if self.health > 0 {
            self.health = (self.health + by).clamp(0, 1000);
        }
    }

    /// Barre de vie de 0 à 1 ; elle reste à 0 une fois vide.
    pub fn health(&self) -> f32 {
        self.health as f32 / 1000.0
    }

    /// Score sur 1 000 000 : 90 % précision, 10 % combo. Les fausses notes ne coûtent rien.
    pub fn score(&self) -> u32 {
        if self.max_points == 0 {
            return 0;
        }
        (PART_ACCURACY * self.earned / self.max_points + PART_COMBO * self.combo_points / self.max_combo_points) as u32
    }

    /// Précision depuis le début, de 0 à 1.
    pub fn accuracy(&self) -> f64 {
        if self.seen == 0 {
            1.0
        } else {
            self.earned as f64 / self.seen as f64
        }
    }
}

pub fn grade(accuracy: f64) -> &'static str {
    match accuracy {
        a if a >= 0.98 => "S+",
        a if a >= 0.95 => "S",
        a if a >= 0.90 => "A",
        a if a >= 0.80 => "B",
        a if a >= 0.70 => "C",
        _ => "D",
    }
}

/// Moyenne et écart-type des erreurs, en ms. Un écart-type faible = un jeu régulier.
pub fn spread(errors: &[Us]) -> (f64, f64) {
    if errors.is_empty() {
        return (0.0, 0.0);
    }
    let n = errors.len() as f64;
    let mean = errors.iter().sum::<Us>() as f64 / n;
    let var = errors.iter().map(|&e| (e as f64 - mean).powi(2)).sum::<f64>() / n;
    (mean / 1000.0, var.sqrt() / 1000.0)
}
