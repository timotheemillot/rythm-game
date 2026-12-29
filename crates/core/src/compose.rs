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

/// Pour régler son décalage et mesurer sa régularité : d'abord une touche, puis deux, puis des accords.
fn precision() -> Song {
    let mut s = base("precision", "Test de précision", 100);
    let bar = 4 * Q;
    let mut one = vec![];
    for beat in 0..64u32 {
        let t = bar + beat * Q;
        let p = if beat < 32 { 60 } else { [60, 64, 67, 72][(beat % 4) as usize] };
        one.push(note(t, Q / 2, p, Hand::Right));
    }
    let mut chords = vec![];
    for beat in 0..64u32 {
        let t = bar + beat * Q;
        if beat % 2 == 0 {
            chords.extend([60, 64, 67].map(|p| note(t, Q / 2, p, Hand::Right)));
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

/// Note de l'accord la plus proche sous `below`.
fn chord_tone_below(chord: (u8, [u8; 3]), below: u8) -> u8 {
    (0..below).rev().find(|p| chord.1.contains(&((p + 120 - chord.0) % 12))).unwrap()
}

fn chord_tone_above(chord: (u8, [u8; 3]), above: u8) -> u8 {
    (above + 1..).find(|p| chord.1.contains(&((p + 120 - chord.0) % 12))).unwrap()
}

fn laque_noire() -> Song {
    let mut s = base("laque-noire", "Laque noire", 104);
    let bar = 4 * Q;
    let a = "E4/1 A4/1 B4/1 C5/1 | A4/2 F4/1 A4/1 | G4/1 E4/1 G4/1 C5/1 | B4/2 D4/1 G4/1 |
             C5/1 B4/1 A4/1 E4/1 | F4/2 A4/2 | D4/1 F4/1 A4/1 F4/1 | E4/2 G#4/2";
    let b = "A4/1 C5/1 A4/1 F4/1 | G4/1 B4/1 G4/1 D4/1 | E4/1 G4/1 B4/1 G4/1 | A4/3 E4/1 |
             F4/1 A4/1 C5/1 A4/1 | B4/1 G4/1 D4/1 G4/1 | C5/2 G4/2 | B4/1 G#4/1 E4/2";
    let tune = melody(&format!("{a} {b} {a}"));
    let ca = ["Am", "F", "C", "G", "Am", "F", "Dm", "E"];
    let cb = ["F", "G", "Em", "Am", "F", "G", "C", "E"];
    let chords: Vec<_> = ca.iter().chain(&cb).chain(&ca).map(|c| harmony(c)).collect();
    // Une mesure d'introduction, 24 mesures, puis l'accord final.
    let (intro, last) = (bar, bar * 25);
    let chord_at = |t: u32| chords[(t / bar) as usize];
    let run_bar = |t: u32| t / bar % 8 == 7;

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

    // Facile : la mélodie seule, sur une octave (Do4 à Do5).
    let mut easy: Vec<ChartNote> = tune.iter().map(|&(t, len, p)| note(intro + t, len, p, r)).collect();
    easy.push(end(69, r));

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

    // Moyen : mélodie en croches et basse, sur trois octaves environ.
    let mut medium: Vec<ChartNote> = flowing.iter().map(|&(t, len, p)| note(intro + t, len, p, r)).collect();
    for (i, &(root, _)) in chords.iter().enumerate() {
        let t = intro + i as u32 * bar;
        medium.extend([note(t, 2 * Q, root, l), note(t + 2 * Q, 2 * Q, root + 7, l)]);
    }
    medium.extend([end(69, r), end(64, r), end(45, l)]);

    // Difficile : seconde voix à droite, arpèges de croches à gauche, sur cinq octaves.
    let mut hard = vec![];
    for &(t, len, p) in &flowing {
        hard.push(note(intro + t, len, p + 12, r));
        if t % (2 * Q) == 0 {
            hard.push(note(intro + t, len, chord_tone_below(chord_at(t), p + 10), r));
        }
    }
    for (i, &(root, k)) in chords.iter().enumerate() {
        let t = intro + i as u32 * bar;
        for (e, p) in [0, k[2], 12, 12 + k[1], 12 + k[2], 12 + k[1], 12, k[2]].into_iter().enumerate() {
            hard.push(note(t + e as u32 * Q / 2, Q / 2, root + p, l));
        }
    }
    hard.extend([end(81, r), end(76, r), end(45, l), end(33, l)]);

    // Expert : octaves et doubles croches à droite, grands arpèges à gauche, traits sur tout le clavier.
    let mut expert = vec![];
    for &(t, len, p) in &tune {
        if run_bar(t) {
            continue;
        }
        let top = p + 12;
        expert.extend([note(intro + t, Q / 4, top, r), note(intro + t, Q / 4, top - 12, r)]);
        let c1 = chord_tone_below(chord_at(t), top);
        let c2 = chord_tone_below(chord_at(t), c1);
        for s in 1..len / (Q / 4) {
            expert.push(note(intro + t + s * Q / 4, Q / 4, [c2, c1, c2, c1][s as usize % 4], r));
        }
    }
    for (i, &(root, k)) in chords.iter().enumerate() {
        let t = i as u32 * bar;
        if run_bar(t) {
            // Trait montant de 16 doubles croches, partagé entre les deux mains.
            let mut p = root - 13;
            for s in 0..16 {
                p = chord_tone_above(chords[i], p);
                expert.push(note(intro + t + s * Q / 4, Q / 4, p, if s < 8 { l } else { r }));
            }
            continue;
        }
        let low = root - 12;
        for (e, p) in [0, k[2], 12, 12 + k[1], 12 + k[2], 12 + k[1], 12, k[2]].into_iter().enumerate() {
            expert.push(note(intro + t + e as u32 * Q / 2, Q / 2, low + p, l));
            if e == 0 && low >= 33 {
                expert.push(note(intro + t, Q / 2, low - 12, l));
            }
        }
    }
    // Final : La mineur de la touche la plus grave (La0) à la plus aiguë (Do8).
    let mut p = keys::LOWEST;
    for i in 0..23 {
        expert.push(note(last + i * Q / 4, if i == 22 { Q } else { Q / 4 }, p, if i < 12 { l } else { r }));
        if i < 22 {
            p = chord_tone_above(harmony("Am"), p);
        }
    }

    s.charts = vec![chart("Facile", easy), chart("Moyen", medium), chart("Difficile", hard), chart("Expert", expert)];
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

    #[test]
    fn levels_cover_from_one_octave_to_88_keys() {
        let s = laque_noire();
        let spans: Vec<u8> = s.charts.iter().map(|c| c.range().1 - c.range().0).collect();
        assert!(spans.windows(2).all(|w| w[0] < w[1]), "{spans:?}");
        assert!(spans[0] <= 12, "le niveau facile tient dans une octave");
        assert_eq!(s.charts[3].range(), (keys::LOWEST, keys::HIGHEST));
    }
}
