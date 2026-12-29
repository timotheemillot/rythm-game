//! Morceaux fournis avec le jeu, écrits ici sous une forme compacte.

use crate::{keys, song::*};

const Q: u32 = PPQ;

pub fn builtin() -> Vec<Song> {
    vec![laque_noire(), precision()]
}

fn base(id: &str, title: &str, bpm: u32) -> Song {
    Song {
        format: FORMAT,
        id: id.into(),
        title: title.into(),
        composer: "Claude".into(),
        tempos: vec![Tempo { tick: 0, us_per_quarter: 60_000_000 / bpm }],
        meters: vec![Meter { tick: 0, beats: 4, unit: 4 }],
        key_fifths: 0,
        backing: vec![],
        charts: vec![],
    }
}

fn pitch(s: &str) -> u8 {
    let (letter, rest) = s.split_at(1);
    let step = [9, 11, 0, 2, 4, 5, 7][(letter.as_bytes()[0] - b'A') as usize];
    let (sharp, octave) = rest.strip_prefix('#').map_or((0, rest), |o| (1, o));
    (octave.parse::<i32>().unwrap() * 12 + 12 + step + sharp) as u8
}

/// « E4/1 A4/2 » : hauteur, puis durée en noires. Les barres de mesure sont ignorées.
fn melody(text: &str) -> Vec<(u32, u32, u8)> {
    let mut tick = 0;
    text.split_whitespace()
        .filter(|w| *w != "|")
        .map(|w| {
            let (p, d) = w.split_once('/').unwrap();
            let len = d.parse::<u32>().unwrap() * Q;
            tick += len;
            (tick - len, len, pitch(p))
        })
        .collect()
}

fn note(tick: u32, len: u32, pitch: u8, hand: Hand) -> ChartNote {
    // Un léger espace entre deux notes laisse le temps de relever le doigt.
    ChartNote { tick, len: len - (len / 8).min(60), pitch, hand }
}

fn chart(name: &str, mut notes: Vec<ChartNote>) -> Chart {
    notes.sort_by_key(|n| (n.tick, n.pitch));
    notes.dedup_by_key(|n| (n.tick, n.pitch));
    for i in 0..notes.len() {
        let n = notes[i];
        if let Some(next) = notes[i + 1..].iter().find(|m| m.pitch == n.pitch) {
            notes[i].len = n.len.min((next.tick - n.tick) * 7 / 8);
        }
    }
    Chart { name: name.into(), notes, backing: vec![], pedal: vec![] }
}

/// Pour régler son décalage et mesurer sa régularité : une seule touche à la fois, puis des accords de deux notes.
fn precision() -> Song {
    let mut s = base("precision", "Test de précision", 100);
    let bar = 4 * Q;
    let mut one = vec![];
    for beat in 0..64u32 {
        let t = bar + beat * Q;
        let p = if beat < 32 { 60 } else { 64 };
        one.push(note(t, Q / 2, p, Hand::Right));
    }
    let mut chords = vec![];
    for beat in 0..64u32 {
        let t = bar + beat * Q;
        if beat % 2 == 0 {
            chords.extend([60, 64].map(|p| note(t, Q / 2, p, Hand::Right)));
        } else {
            chords.push(note(t, Q / 2, 48, Hand::Left));
        }
    }
    for beat in 0..68u32 {
        s.backing.push(BackingNote { tick: beat * Q, len: Q / 4, pitch: 42, velocity: if beat % 4 == 0 { 100 } else { 60 }, voice: Voice::Drums });
    }
    s.charts = vec![chart("Une note", one), chart("Accords", chords)];
    s
}

/// Accords : fondamentale (dans l'octave 2) et notes de l'accord en demi-tons.
fn harmony(name: &str) -> (u8, [u8; 3]) {
    match name {
        "Am" => (45, [0, 3, 7]),
        "Dm" => (38, [0, 3, 7]),
        "Em" => (40, [0, 3, 7]),
        "F" => (41, [0, 4, 7]),
        "C" => (36, [0, 4, 7]),
        "G" => (43, [0, 4, 7]),
        "E" => (40, [0, 4, 7]),
        _ => unreachable!("accord {name}"),
    }
}

fn right_hand(from: u32, text: &str) -> Vec<ChartNote> {
    melody(text).into_iter().map(|(t, len, p)| note(from + t, len, p, Hand::Right)).collect()
}

fn laque_noire() -> Song {
    let mut s = base("laque-noire", "Laque noire", 104);
    let bar = 4 * Q;
    let ma = "E4/1 A4/1 B4/1 C5/1 | A4/2 F4/1 A4/1 | G4/1 E4/1 G4/1 C5/1 | B4/2 D4/1 G4/1 |
             C5/1 B4/1 A4/1 E4/1 | F4/2 A4/2 | D4/1 F4/1 A4/1 F4/1 | E4/2 G#4/2";
    let mb = "A4/1 C5/1 A4/1 F4/1 | G4/1 B4/1 G4/1 D4/1 | E4/1 G4/1 B4/1 G4/1 | A4/3 E4/1 |
             F4/1 A4/1 C5/1 A4/1 | B4/1 G4/1 D4/1 G4/1 | C5/2 G4/2 | B4/1 G#4/1 E4/2";
    let tune = melody(&format!("{ma} {mb} {ma}"));
    let ca = ["Am", "F", "C", "G", "Am", "F", "Dm", "E"];
    let cb = ["F", "G", "Em", "Am", "F", "G", "C", "E"];
    let chords: Vec<_> = ca.iter().chain(&cb).chain(&ca).map(|c| harmony(c)).collect();
    // Une mesure d'introduction, 24 mesures, puis l'accord final.
    let (intro, last) = (bar, bar * 25);

    for (i, &(root, tones)) in chords.iter().enumerate() {
        let t = intro + i as u32 * bar;
        for k in tones {
            s.backing.push(BackingNote { tick: t, len: bar, pitch: root + 12 + k, velocity: 46, voice: Voice::Pad });
        }
        for (at, len) in [(0, 3 * Q / 2), (3 * Q / 2, Q / 2), (2 * Q, 3 * Q / 2)] {
            s.backing.push(BackingNote { tick: t + at, len, pitch: root - 12 + if root < 40 { 12 } else { 0 }, velocity: 84, voice: Voice::Bass });
        }
        for e in 0..8 {
            let hit = |pitch, velocity| BackingNote { tick: t + e * Q / 2, len: Q / 4, pitch, velocity, voice: Voice::Drums };
            s.backing.push(hit(42, if e % 2 == 0 { 62 } else { 40 }));
            match e {
                0 | 5 => s.backing.push(hit(36, 100)),
                2 | 6 if i >= 8 => s.backing.push(hit(38, 80)),
                _ => {}
            }
        }
    }
    for beat in 0..4 {
        s.backing.push(BackingNote { tick: beat * Q, len: Q / 4, pitch: 42, velocity: 90, voice: Voice::Drums });
    }
    for p in [45, 57, 60, 64] {
        s.backing.push(BackingNote { tick: last, len: bar, pitch: p, velocity: 50, voice: Voice::Pad });
    }
    s.backing.sort_by_key(|n| n.tick);

    let r = Hand::Right;
    let l = Hand::Left;
    let end = |p: u8, h| note(last, bar, p, h);

    // Débutant : cinq touches blanches voisines (Mi4 à Si4), un doigt par touche, la main ne bouge pas.
    let a = "E4/2 A4/2 | A4/4 | G4/2 E4/2 | G4/4 | A4/2 E4/2 | F4/4 | F4/2 A4/2 | B4/4";
    let b = "A4/4 | G4/2 B4/2 | G4/4 | A4/2 E4/2 | F4/2 A4/2 | B4/2 G4/2 | G4/2 E4/2 | B4/4";
    let mut beginner = right_hand(intro, &format!("{a} {b} {a}"));
    beginner.push(end(69, r));

    // Facile : surtout des blanches, sur une octave, touches blanches seulement.
    let a = "E4/2 C5/2 | A4/2 F4/1 A4/1 | G4/2 C5/2 | B4/2 G4/2 | C5/2 A4/1 E4/1 | F4/2 A4/2 | D4/2 A4/1 F4/1 | E4/2 B4/2";
    let b = "A4/2 F4/2 | G4/2 B4/2 | E4/2 G4/1 B4/1 | A4/4 | F4/2 C5/2 | B4/2 G4/2 | C5/2 G4/1 E4/1 | B4/2 E4/2";
    let mut easy = right_hand(intro, &format!("{a} {b} {a}"));
    easy.push(end(69, r));

    // Moyen : la vraie mélodie, en noires, à une main.
    let mut medium = right_hand(intro, &format!("{ma} {mb} {ma}"));
    medium.push(end(69, r));

    // Difficile : la même, avec une basse tenue par mesure à la main gauche.
    let mut hard = medium.clone();
    for (i, &(root, _)) in chords.iter().enumerate() {
        hard.push(note(intro + i as u32 * bar, bar, root, l));
    }
    hard.push(end(45, l));

    // Notes de passage : une croche de la gamme entre deux noires éloignées.
    let scale = |p: u8| !keys::is_black(p);
    let mut flowing = vec![];
    for (i, &(t, len, p)) in tune.iter().enumerate() {
        let next = tune.get(i + 1).map(|n| n.2).filter(|n| n.abs_diff(p) > 2 && len == Q);
        match next {
            Some(n) if i % 2 == 0 => {
                let step = if n > p { (p + 1..n).find(|&x| scale(x)) } else { (n..p).rev().find(|&x| scale(x)) };
                flowing.push((t, Q / 2, p));
                flowing.push((t + Q / 2, Q / 2, step.unwrap()));
            }
            _ => flowing.push((t, len, p)),
        }
    }

    // Expert : mélodie en croches, deux basses par mesure, et une fin sur tout le clavier.
    let mut expert: Vec<ChartNote> = flowing.iter().map(|&(t, len, p)| note(intro + t, len, p, r)).collect();
    for (i, &(root, _)) in chords.iter().enumerate() {
        let t = intro + i as u32 * bar;
        expert.extend([note(t, 2 * Q, root, l), note(t + 2 * Q, 2 * Q, root + 7, l)]);
    }
    // De la touche la plus grave (La0) à la plus aiguë (Do8), une noire par saut.
    for (i, p) in [21, 33, 45, 57, 69, 81, 93, 108].into_iter().enumerate() {
        expert.push(note(last + i as u32 * Q, Q, p, if i < 4 { l } else { r }));
    }

    s.charts = vec![
        chart("Débutant", beginner),
        chart("Facile", easy),
        chart("Moyen", medium),
        chart("Difficile", hard),
        chart("Expert", expert),
    ];
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_songs_are_valid_and_playable() {
        for s in builtin() {
            s.validate().unwrap_or_else(|e| panic!("{} : {e}", s.title));
            for c in &s.charts {
                let (lo, hi) = c.range();
                println!("{} / {} : {} notes, {} à {}", s.title, c.name, c.notes.len(), keys::name(lo), keys::name(hi));
                // Une main ne joue jamais plus d'une octave et une tierce d'écart, ni plus de 4 notes à la fois.
                for (i, n) in c.notes.iter().enumerate() {
                    let same: Vec<_> = c.notes[i..].iter().take_while(|m| m.tick == n.tick).filter(|m| m.hand == n.hand).collect();
                    let span = same.iter().map(|m| m.pitch).max().unwrap() - n.pitch;
                    assert!(same.len() <= 4 && span <= 15, "{} / {} au tick {}", s.title, c.name, n.tick);
                }
            }
        }
    }

    /// Notes par seconde, en moyenne.
    fn density(s: &Song, c: &Chart) -> f64 {
        c.notes.len() as f64 / (s.time_of(c.notes.last().unwrap().tick) as f64 / 1e6)
    }

    #[test]
    fn levels_start_gently_and_climb_in_small_steps() {
        let s = laque_noire();
        let speeds: Vec<f64> = s.charts.iter().map(|c| density(&s, c)).collect();
        println!("notes par seconde : {speeds:.2?}");
        assert!(speeds[0] < 0.75 && speeds[4] < 3.0, "{speeds:?}");
        assert!(speeds.windows(2).all(|w| w[1] > w[0] && w[1] < w[0] * 1.6), "{speeds:?}");
        let (lo, hi) = s.charts[0].range();
        assert!((lo..=hi).filter(|&p| !keys::is_black(p)).count() <= 5, "une main posée, sans déplacement");
        assert!(s.charts[..2].iter().flat_map(|c| &c.notes).all(|n| !keys::is_black(n.pitch)));
    }

    #[test]
    fn levels_cover_from_five_keys_to_88() {
        let s = laque_noire();
        let spans: Vec<u8> = s.charts.iter().map(|c| c.range().1 - c.range().0).collect();
        assert!(spans.windows(2).all(|w| w[0] <= w[1]), "{spans:?}");
        assert_eq!(s.charts[4].range(), (keys::LOWEST, keys::HIGHEST));
    }
}
