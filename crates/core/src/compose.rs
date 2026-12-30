//! Morceaux fournis avec le jeu, écrits ici sous une forme compacte.

use crate::{keys, song::*};

const Q: u32 = PPQ;

pub fn builtin() -> Vec<Song> {
    vec![laque_noire(), petite_mecanique(), grand_large(), precision()]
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
    melody_in(Q, text)
}

/// La même chose avec une autre unité ; sans durée écrite, la note vaut une unité.
fn melody_in(unit: u32, text: &str) -> Vec<(u32, u32, u8)> {
    let mut tick = 0;
    text.split_whitespace()
        .filter(|w| *w != "|")
        .map(|w| {
            let (p, d) = w.split_once('/').unwrap_or((w, "1"));
            let len = d.parse::<u32>().unwrap() * unit;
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
        "Gm" => (43, [0, 3, 7]),
        "A" => (45, [0, 4, 7]),
        "Bb" => (34, [0, 4, 7]),
        "Bm" => (35, [0, 3, 7]),
        "D" => (38, [0, 4, 7]),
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

/// Difficile sans être large : tout tient dans une octave, de Do#4 à Ré5, à la main droite.
/// La difficulté vient de la vitesse et des doigtés serrés, jamais des déplacements.
fn petite_mecanique() -> Song {
    let mut s = base("petite-mecanique", "Petite mécanique", 116);
    s.key_fifths = -1;
    let bar = 4 * Q;
    let ca = ["Dm", "Dm", "Gm", "A", "Dm", "Bb", "Gm", "A"];
    let cb = ["F", "C", "Gm", "Dm", "Bb", "F", "Gm", "A"];
    let chords: Vec<_> = ca.iter().chain(&cb).chain(&ca).map(|c| harmony(c)).collect();
    let (intro, last) = (bar, bar * 25);

    let hit = |tick, pitch, velocity| BackingNote { tick, len: Q / 4, pitch, velocity, voice: Voice::Drums };
    for (i, &(root, tones)) in chords.iter().enumerate() {
        let t = intro + i as u32 * bar;
        let middle = (8..16).contains(&i);
        for k in tones {
            s.backing.push(BackingNote { tick: t, len: bar, pitch: root + 12 + k, velocity: 30, voice: Voice::Pad });
            // Les rouages : l'accord piqué à contretemps.
            for beat in 0..4 {
                s.backing.push(BackingNote { tick: t + beat * Q + Q / 2, len: Q / 4, pitch: root + 12 + k, velocity: 34, voice: Voice::Piano });
            }
        }
        let low = root - if root < 40 { 0 } else { 12 };
        for (beat, p) in [(0, low), (1, low), (2, low + 7), (3, low)] {
            s.backing.push(BackingNote { tick: t + beat * Q, len: Q / 2, pitch: p, velocity: if beat == 0 { 88 } else { 70 }, voice: Voice::Bass });
        }
        for e in 0..8 {
            s.backing.push(hit(t + e * Q / 2, 42, if e % 2 == 0 { 58 } else { 36 }));
        }
        s.backing.extend([hit(t, 36, 96), hit(t + 2 * Q, 36, 84)]);
        if middle || i >= 16 {
            s.backing.extend([hit(t + Q, 38, 60), hit(t + 3 * Q, 38, 66)]);
        }
    }
    s.backing.extend((0..4).map(|beat| hit(beat * Q, 42, 90)));
    s.backing.extend([26, 38, 50, 57].map(|pitch| BackingNote { tick: last, len: bar, pitch, velocity: 48, voice: Voice::Pad }));
    s.backing.sort_by_key(|n| n.tick);

    // Rondes et blanches, cinq touches blanches voisines.
    let a = "D4/4 F4/4 | A4/8 | G4/4 D4/4 | E4/8 | D4/4 A4/4 | F4/8 | G4/8 | A4/4 E4/4";
    let b = "A4/4 F4/4 | G4/8 | G4/4 D4/4 | F4/8 | D4/4 F4/4 | A4/8 | G4/8 | E4/8";
    let beginner = format!("{a} {b} {a}");
    // Les mêmes cinq touches, avec quelques noires.
    let a = "D4/4 A4/4 | G4/2 F4/2 D4/4 | G4/4 D4/4 | E4/4 A4/4 | D4/2 F4/2 A4/4 | F4/4 D4/4 | G4/4 D4/4 | A4/4 E4/4";
    let b = "A4/4 F4/4 | G4/4 E4/4 | G4/4 D4/4 | A4/2 F4/2 D4/4 | F4/4 D4/4 | A4/4 F4/4 | G4/2 F4/2 D4/4 | E4/4 A4/4";
    let easy = format!("{a} {b} {a}");
    // Le thème, en noires, avec le Sib et le Do#.
    let a = "D4/2 F4/2 A4/4 | G4/2 F4/2 E4/2 D4/2 | G4/2 A#4/2 G4/4 | A4/2 E4/2 C#4/4 |
             D4/2 F4/2 A4/2 D5/2 | A#4/2 F4/2 D4/4 | G4/2 A4/2 A#4/2 G4/2 | A4/4 C#4/4";
    let b = "A4/2 C5/2 A4/2 F4/2 | G4/2 E4/2 G4/4 | A#4/2 D5/2 A#4/2 G4/2 | A4/2 F4/2 D4/4 |
             D4/2 F4/2 A#4/4 | A4/2 C5/2 A4/4 | G4/2 A#4/2 A4/2 G4/2 | E4/2 C#4/2 E4/4";
    let medium = format!("{a} {b} {a}");
    // Premières croches, deux par deux.
    let a = "D4 E4 F4/2 A4/4 | G4/2 F4/2 E4/2 D4/2 | G4 A4 A#4/2 G4/4 | A4/2 E4/2 C#4/2 E4/2 |
             D4 E4 F4/2 A4/2 D5/2 | A#4/2 F4/2 D4/2 F4/2 | G4 A4 A#4/2 A4/2 G4/2 | A4/2 E4/2 C#4/4";
    let b = "A4/2 C5/2 A4 G4 F4/2 | G4/2 E4/2 G4/4 | A#4/2 D5/2 A#4 A4 G4/2 | A4/2 F4/2 D4/4 |
             D4 F4 A#4/2 F4/4 | A4 C5 A4/2 F4/4 | G4/2 A#4/2 A4 G4 F4/2 | E4/2 C#4/2 E4/4";
    let hard = format!("{a} {b} {a}");
    // La mécanique lancée : quatre croches d'affilée ou plus à chaque mesure.
    let a = "D4 E4 F4 E4 D4/2 A4/2 | G4 F4 E4 F4 D4/2 F4/2 | G4 A4 A#4 A4 G4/2 D4/2 | A4 G4 E4 G4 C#4/2 E4/2 |
             D4 E4 F4 G4 A4/2 D5/2 | A#4 A4 F4 A4 D4/2 F4/2 | G4 A4 A#4 C5 D5 C5 A#4 G4 | A4/2 E4 G4 C#4/4";
    let b = "A4 C5 A4 F4 A4/2 F4/2 | G4 E4 G4 A#4 G4/2 E4/2 | A#4 D5 A#4 G4 A#4/2 G4/2 | A4 F4 D4 F4 A4/4 |
             D4 F4 A#4 F4 D5/2 A#4/2 | C5 A4 F4 A4 C5/4 | D5 C5 A#4 A4 G4 A4 A#4 G4 | A4 G4 F4 E4 C#4/2 E4/2";
    let expert = format!("{a} {b} {a}");

    s.charts = [("Débutant", beginner), ("Facile", easy), ("Moyen", medium), ("Difficile", hard), ("Expert", expert)]
        .map(|(name, text)| {
            let mut notes: Vec<_> = melody_in(Q / 2, &text).into_iter().map(|(t, len, p)| note(intro + t, len, p, Hand::Right)).collect();
            notes.push(note(last, bar, 62, Hand::Right));
            chart(name, notes)
        })
        .into();
    s
}

/// Large sans être difficile : une valse lente, une touche à la fois, d'un bout à l'autre du piano.
/// La main gauche prend les graves, la droite les aigus ; on a toujours le temps d'arriver.
fn grand_large() -> Song {
    let mut s = base("grand-large", "Grand large", 80);
    s.meters[0].beats = 3;
    s.key_fifths = 1;
    let bar = 3 * Q;
    // Par mesure : accord, puis ses notes du grave à l'aigu. Les deux premières à gauche, les autres à droite.
    let a = [
        ("G", "G1 D3 B4 G5 B5"), ("D", "D2 A3 F#4 D5 A5"), ("Em", "E2 B3 G4 E5 G5"), ("C", "C2 G3 E5 C6 E6"),
        ("G", "G1 D3 D5 B5 G6"), ("C", "C1 G2 G5 E6 C7"), ("Am", "A1 E3 C5 A5 E6"), ("D", "D2 A3 F#5 D6 A6"),
    ];
    let b = [
        ("Em", "E1 B2 B4 G5 E6"), ("Bm", "B1 F#3 D5 B5 F#6"), ("C", "C2 G3 E5 C6 G6"), ("G", "G1 D3 D5 G5 D6"),
        ("Am", "A0 E2 C5 A5 E6"), ("Em", "E2 B3 G5 E6 B6"), ("C", "C1 G2 E5 G5 C7"), ("D", "D2 A3 F#5 A5 D7"),
    ];
    let bars: Vec<(&str, Vec<u8>)> = a.iter().chain(&b).chain(&a).map(|(c, w)| (*c, w.split(' ').map(pitch).collect())).collect();
    let (intro, last) = (bar, bar * 25);

    for (i, (name, _)) in bars.iter().enumerate() {
        let t = intro + i as u32 * bar;
        let (root, tones) = harmony(name);
        for k in tones {
            s.backing.push(BackingNote { tick: t, len: bar, pitch: root + 12 + k, velocity: 46, voice: Voice::Pad });
        }
        s.backing.push(BackingNote { tick: t, len: bar, pitch: root, velocity: 62, voice: Voice::Bass });
        let hit = |beat, pitch, velocity| BackingNote { tick: t + beat * Q, len: Q / 4, pitch, velocity, voice: Voice::Drums };
        s.backing.extend([hit(1, 42, 34), hit(2, 42, 40)]);
        if i >= 8 {
            s.backing.push(hit(0, 36, 62));
        }
    }
    // Le chant est joué par le jeu, au milieu du clavier ; le joueur l'entoure.
    let sa = "B4/2 D5/1 | A4/3 | G4/2 B4/1 | E4/2 G4/1 | B4/2 D5/1 | E5/2 C5/1 | C5/2 B4/1 | A4/3";
    let sb = "G4/2 A4/1 | F#4/2 D5/1 | E5/2 C5/1 | B4/3 | C5/2 A4/1 | B4/2 G4/1 | E5/2 C5/1 | A4/2 F#4/1";
    for (t, len, pitch) in melody(&format!("{sa} {sb} {sa} G4/3")) {
        s.backing.push(BackingNote { tick: intro + t, len, pitch, velocity: 50, voice: Voice::Piano });
    }
    for beat in 0..3 {
        s.backing.push(BackingNote { tick: beat * Q, len: Q / 4, pitch: 42, velocity: 80, voice: Voice::Drums });
    }
    s.backing.extend([43, 50, 59, 62].map(|pitch| BackingNote { tick: last, len: 2 * bar, pitch, velocity: 48, voice: Voice::Pad }));
    s.backing.sort_by_key(|n| n.tick);

    let hand = |p: u8| if p < 60 { Hand::Left } else { Hand::Right };
    let line = |text: &str| -> Vec<ChartNote> {
        melody(text).into_iter().map(|(t, len, p)| note(intro + t, len, p, hand(p))).collect()
    };
    // Débutant : une ou deux notes par mesure, déjà sur près de quatre octaves.
    let a = "G2/3 | D5/3 | E2/3 | G5/3 | G2/1 B4/2 | C5/3 | A1/1 E5/2 | D5/3";
    let b = "E2/3 | D5/3 | C2/3 | G5/3 | A1/1 C5/2 | B4/3 | C2/1 E5/2 | D5/3";
    let mut beginner = line(&format!("{a} {b} {a}"));
    beginner.push(note(last, bar, 67, Hand::Right));
    // Facile : un grave sur le premier temps, un aigu qui répond.
    let a = "G2/1 B4/2 | D2/1 A5/2 | E2/1 G4/2 | C2/1 E6/2 | G1/1 D5/2 | C2/1 G5/2 | A1/1 C6/2 | D2/1 A4/2";
    let b = "E2/1 G5/2 | B1/1 F#5/2 | C2/1 E6/2 | G1/1 D5/2 | A1/1 C5/2 | E2/1 B5/2 | C2/1 E5/2 | D2/1 A5/2";
    let mut easy = line(&format!("{a} {b} {a}"));
    easy.push(note(last, bar, 67, Hand::Right));

    // Les trois autres niveaux déroulent l'accord : (note de l'accord, début, durée) en croches.
    let roll = |steps: &[(usize, u32, u32)], lowest: u8| -> Vec<ChartNote> {
        let one = |(i, (_, w)): (usize, &(&str, Vec<u8>))| -> Vec<ChartNote> {
            let t = intro + i as u32 * bar;
            steps
                .iter()
                .map(|&(k, at, len)| {
                    let p = if w[k] < lowest { w[k] + 12 } else { w[k] };
                    note(t + at * Q / 2, len * Q / 2, p, hand(p))
                })
                .collect()
        };
        bars.iter().enumerate().flat_map(one).collect()
    };
    let end = |notes: &mut Vec<ChartNote>, text: &str| {
        notes.extend(melody(text).into_iter().map(|(t, len, p)| note(last + t, len, p, hand(p))));
    };
    let mut medium = roll(&[(0, 0, 2), (2, 2, 2), (3, 4, 2)], 31);
    end(&mut medium, "G1/1 B4/1 G5/1");
    let mut hard = roll(&[(0, 0, 2), (1, 2, 2), (2, 4, 1), (3, 5, 1)], 24);
    end(&mut hard, "G1/1 D3/1 B4/1 G6/3");
    let mut expert = roll(&[(0, 0, 1), (1, 1, 1), (2, 2, 1), (3, 3, 1), (4, 4, 2)], 21);
    end(&mut expert, "G1/1 D3/1 B4/1 G5/1 D6/1 G7/1");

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

    /// Demande de Tim : la difficulté et l'étendue ne vont pas toujours ensemble.
    #[test]
    fn hard_can_be_narrow_and_easy_can_be_wide() {
        let span = |c: &Chart| c.range().1 - c.range().0;
        let (laque, narrow, wide) = (laque_noire(), petite_mecanique(), grand_large());
        for s in [&narrow, &wide] {
            let speeds: Vec<f64> = s.charts.iter().map(|c| density(s, c)).collect();
            println!("{} : {speeds:.2?}, étendues {:?}", s.title, s.charts.iter().map(span).collect::<Vec<_>>());
            assert!(speeds[0] < 0.75 && speeds[4] < 3.1, "{speeds:?}");
            assert!(speeds.windows(2).all(|w| w[1] > w[0] && w[1] < w[0] * 1.75), "{speeds:?}");
        }
        assert!(narrow.charts.iter().all(|c| span(c) <= 13));
        assert!(density(&narrow, &narrow.charts[4]) > density(&laque, &laque.charts[4]));
        assert!(wide.charts.iter().all(|c| span(c) >= 42));
        assert!(density(&wide, &wide.charts[4]) < density(&laque, &laque.charts[4]));
    }

    #[test]
    fn levels_cover_from_five_keys_to_88() {
        let s = laque_noire();
        let spans: Vec<u8> = s.charts.iter().map(|c| c.range().1 - c.range().0).collect();
        assert!(spans.windows(2).all(|w| w[0] <= w[1]), "{spans:?}");
        assert_eq!(s.charts[4].range(), (keys::LOWEST, keys::HIGHEST));
    }
}
