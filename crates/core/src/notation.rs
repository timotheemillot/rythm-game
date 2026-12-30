//! Écriture d'un niveau sous forme de partition : portées, figures, altérations, silences.
//!
//! Le résultat dit quoi dessiner et à quelle heure ; il ne change rien au jeu. Chaque tête de note
//! garde l'heure exacte de la note à jouer, même quand sa figure est arrondie à la grille musicale.

use crate::{
    song::{Chart, Hand, Song, PPQ},
    Us,
};

pub const TREBLE: usize = 0;
pub const BASS: usize = 1;

/// Figure : 0 ronde, 1 blanche, 2 noire, 3 croche, 4 double, 5 triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    pub kind: u8,
    pub dotted: bool,
    pub triplet: bool,
}

/// Durées qui s'écrivent d'un seul signe, de la plus longue à la plus courte.
const VALUES: [(u32, Value); 13] = [
    value(1920, 0, false, false),
    value(1440, 1, true, false),
    value(960, 1, false, false),
    value(720, 2, true, false),
    value(480, 2, false, false),
    value(360, 3, true, false),
    value(320, 2, false, true),
    value(240, 3, false, false),
    value(180, 4, true, false),
    value(160, 3, false, true),
    value(120, 4, false, false),
    value(80, 4, false, true),
    value(60, 5, false, false),
];

const fn value(ticks: u32, kind: u8, dotted: bool, triplet: bool) -> (u32, Value) {
    (ticks, Value { kind, dotted, triplet })
}

/// Place d'une hauteur sur une portée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spelling {
    /// Numéro du degré sans altération : 7 par octave, Do4 = 28.
    pub step: i8,
    /// -1 bémol, 0 bécarre, 1 dièse ; ±2 pour les doubles.
    pub alter: i8,
}

impl Spelling {
    /// Écrit une touche dans une armure de `fifths` dièses (ou bémols si négatif).
    pub fn new(pitch: u8, fifths: i8) -> Spelling {
        // Rang dans le cycle des quintes, Fa = -1. Fenêtre qui préfère, en Do : Mib, Sib, Fa#, Do#, Sol#.
        let low = fifths as i32 - 3;
        let any = (pitch as i32 % 12) * 7;
        let rank = low + (any - low).rem_euclid(12);
        let letter = ((rank + 1).rem_euclid(7) * 4 + 3) % 7;
        let alter = (rank + 1).div_euclid(7);
        let natural = [0, 2, 4, 5, 7, 9, 11][letter as usize];
        let octave = (pitch as i32 - alter - natural) / 12 - 1;
        Spelling { step: (octave * 7 + letter) as i8, alter: alter as i8 }
    }

    /// Hauteur sur la portée en demi-interlignes, 0 = ligne du milieu, vers le haut.
    pub fn position(&self, staff: usize) -> i8 {
        self.step - [34, 22][staff]
    }

    pub fn name(&self) -> &'static str {
        const NAMES: [[&str; 7]; 3] = [
            ["Dob", "Réb", "Mib", "Fab", "Solb", "Lab", "Sib"],
            ["Do", "Ré", "Mi", "Fa", "Sol", "La", "Si"],
            ["Do#", "Ré#", "Mi#", "Fa#", "Sol#", "La#", "Si#"],
        ];
        NAMES[(self.alter.clamp(-1, 1) + 1) as usize][self.step.rem_euclid(7) as usize]
    }
}

/// Altération de l'armure pour chaque degré, Do = 0.
pub fn key_alter(step: i8, fifths: i8) -> i8 {
    const SHARPS: [i8; 7] = [3, 0, 4, 1, 5, 2, 6];
    let letter = step.rem_euclid(7);
    let rank = SHARPS.iter().position(|&l| l == letter).unwrap() as i8;
    if fifths > rank {
        1
    } else if -fifths > 6 - rank {
        -1
    } else {
        0
    }
}

/// Positions des signes de l'armure sur une portée, dans l'ordre d'écriture.
pub fn key_signature(fifths: i8, staff: usize) -> Vec<i8> {
    let treble: &[i8] = if fifths > 0 { &[4, 1, 5, 2, -1, 3, 0] } else { &[0, 3, -1, 2, -2, 1, -3] };
    let shift = if staff == TREBLE { 0 } else { -2 };
    treble[..(fifths.unsigned_abs() as usize).min(7)].iter().map(|p| p + shift).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// Indice de la note dans le niveau.
    pub note: usize,
    pub time: Us,
    pub position: i8,
    pub spelling: Spelling,
    pub accidental: Option<i8>,
    /// Colonne de l'altération, la plus proche de la note d'abord.
    pub column: u8,
    /// De l'autre côté de la hampe, car sa voisine occupe la place.
    pub shifted: bool,
    /// Suite d'une note déjà jouée : elle ne se rejoue pas.
    pub tied: bool,
    /// Heure de la tête suivante si la note continue.
    pub tie_to: Option<Us>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub time: Us,
    /// Ticks écrits, pour les ligatures.
    pub tick: u32,
    pub len: u32,
    pub value: Value,
    /// De la plus grave à la plus aiguë.
    pub heads: Vec<Head>,
    pub up: bool,
    /// Bout de la hampe, en demi-interlignes.
    pub tip: i8,
    pub beamed: bool,
    /// Octaves de décalage à l'écriture : 1 = 8va, 2 = 15ma, négatif vers le grave.
    pub octave: i8,
}

impl Chord {
    pub fn low(&self) -> i8 {
        self.heads[0].position
    }
    pub fn high(&self) -> i8 {
        self.heads[self.heads.len() - 1].position
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub time: Us,
    pub tick: u32,
    pub len: u32,
    pub value: Value,
}

/// Accords reliés par une ligature, bornes comprises.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub first: usize,
    pub last: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuplet {
    pub from: Us,
    pub to: Us,
    pub count: u8,
    pub above: bool,
    pub position: i8,
}

#[derive(Clone, Debug, Default)]
pub struct Staff {
    pub chords: Vec<Chord>,
    pub rests: Vec<Rest>,
    pub beams: Vec<Beam>,
    pub tuplets: Vec<Tuplet>,
    /// Place occupée au-dessus et au-dessous de la ligne du milieu.
    pub high: i8,
    pub low: i8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub time: Us,
    pub meter: (u8, u8),
    pub new_meter: bool,
    /// Une altération précède la première note : la barre doit lui laisser la place.
    pub wide: bool,
}

#[derive(Clone, Debug)]
pub struct Score {
    pub fifths: i8,
    pub staves: [Staff; 2],
    pub bars: Vec<Bar>,
}

struct Measure {
    start: u32,
    end: u32,
    meter: (u8, u8),
}

/// Un accord avant découpage en figures.
struct Group {
    tick: u32,
    grid: u32,
    end: u32,
    notes: Vec<usize>,
}

fn beat_len((beats, unit): (u8, u8)) -> u32 {
    match unit {
        8.. if beats % 3 == 0 => 3 * 4 * PPQ / unit as u32,
        8.. => 4 * PPQ / unit as u32,
        _ => PPQ,
    }
}

fn measures(song: &Song, last: u32) -> Vec<Measure> {
    let mut out = Vec::new();
    let (mut at, mut m) = (0u32, 0usize);
    while (at <= last || out.is_empty()) && out.len() < 50_000 {
        while song.meters.get(m + 1).is_some_and(|n| n.tick <= at) {
            m += 1;
        }
        let meter = song.meters[m];
        let full = at + meter.beats as u32 * 4 * PPQ / meter.unit as u32;
        let end = song.meters.get(m + 1).map_or(full, |n| full.min(n.tick));
        out.push(Measure { start: at, end, meter: (meter.beats, meter.unit) });
        at = end;
    }
    out
}

/// Cale les débuts de notes d'un temps sur la grille la plus simple qui leur convient.
fn quantize_beat(offsets: &[u32]) -> (u32, Vec<u32>) {
    let round = |g: u32| -> Vec<u32> { offsets.iter().map(|o| (o + g / 2) / g * g).collect() };
    for tolerance in [30, 60] {
        for grid in [480, 240, 120, 160, 60, 80] {
            let q = round(grid);
            let close = offsets.iter().zip(&q).all(|(&o, &q)| o.abs_diff(q) <= tolerance);
            // Deux frappes distinctes ne doivent pas devenir un accord.
            let distinct = (1..q.len()).all(|i| q[i] != q[i - 1] || offsets[i] - offsets[i - 1] <= 45);
            if close && distinct {
                return (grid, q);
            }
        }
    }
    (60, round(60))
}

fn groups(chart: &Chart, staff_of: &[usize], staff: usize, measures: &[Measure]) -> Vec<Group> {
    let ids: Vec<usize> = (0..chart.notes.len()).filter(|&i| staff_of[i] == staff).collect();
    let mut out: Vec<Group> = Vec::new();
    let mut i = 0;
    for m in measures {
        let mut beat = m.start;
        while beat < m.end {
            let end = (beat + PPQ).min(m.end);
            let count = ids[i..].iter().take_while(|&&n| chart.notes[n].tick < end).count();
            let slice = &ids[i..i + count];
            i += count;
            let offsets: Vec<u32> = slice.iter().map(|&n| chart.notes[n].tick - beat).collect();
            let (grid, q) = quantize_beat(&offsets);
            for (&note, q) in slice.iter().zip(q) {
                let tick = (beat + q).min(end);
                match out.last_mut() {
                    Some(g) if tick <= g.tick => g.notes.push(note),
                    _ => out.push(Group { tick, grid: if grid % 80 == 0 && grid < 240 { 160 } else { 120 }, end: 0, notes: vec![note] }),
                }
            }
            beat = end;
        }
    }
    for k in 0..out.len() {
        let next = out.get(k + 1).map(|g| g.tick);
        let g = &mut out[k];
        let len = g.notes.iter().map(|&n| chart.notes[n].len).max().unwrap();
        let end = g.tick + len;
        // Un petit vide avant la note suivante est du jeu détaché, pas un silence.
        g.end = match next {
            Some(n) if end + 60.max(len / 3) >= n => n,
            _ => {
                let rounded = ((end + g.grid / 2) / g.grid * g.grid).max(g.tick + g.grid);
                next.map_or(rounded, |n| rounded.min(n))
            }
        };
    }
    out
}

/// Découpe une durée en figures, sans cacher les temps quand elle ne s'écrit pas d'un seul signe.
fn split(mut at: u32, end: u32, beat: u32) -> Vec<(u32, u32, Value)> {
    let mut out = Vec::new();
    while at < end {
        let len = end - at;
        let exact = |l: u32| VALUES.iter().find(|v| v.0 == l);
        let to_beat = (beat - at % beat).min(len);
        let found = exact(len)
            .or_else(|| (at % beat != 0).then(|| exact(to_beat)).flatten())
            // Sur le temps : d'abord des temps entiers, puis le reste.
            .or_else(|| (at % beat == 0).then(|| VALUES.iter().find(|v| v.0 <= len && v.0 % beat == 0)).flatten())
            .or_else(|| VALUES.iter().find(|v| v.0 <= to_beat));
        let Some(&(l, v)) = found else {
            // Moins d'une triple croche avant le temps suivant : sans intérêt à l'écrit.
            at += to_beat;
            continue;
        };
        out.push((at, l, v));
        at += l;
    }
    out
}

impl Score {
    pub fn new(song: &Song, chart: usize) -> Score {
        let chart = &song.charts[chart];
        let fifths = song.key_fifths.clamp(-7, 7);
        // La portée suit la main, sauf pour une note trop loin de sa clé.
        let staff_of: Vec<usize> = chart
            .notes
            .iter()
            .map(|n| match n.hand {
                Hand::Right if n.pitch < 53 => BASS,
                Hand::Left if n.pitch >= 67 => TREBLE,
                Hand::Right => TREBLE,
                Hand::Left => BASS,
            })
            .collect();
        let last = chart.notes.iter().map(|n| n.tick + n.len.saturating_sub(1)).max().unwrap_or(0);
        let measures = measures(song, last);
        let mut bars: Vec<Bar> = measures
            .iter()
            .enumerate()
            .map(|(i, m)| Bar { time: song.time_of(m.start), meter: m.meter, new_meter: i > 0 && measures[i - 1].meter != m.meter, wide: false })
            .collect();
        let staves = [TREBLE, BASS].map(|s| staff(song, chart, &staff_of, s, fifths, &measures, &mut bars));
        Score { fifths, staves, bars }
    }

    /// Portées à montrer : celles qui ont des notes.
    pub fn used(&self) -> impl Iterator<Item = usize> + '_ {
        [TREBLE, BASS].into_iter().filter(|&s| !self.staves[s].chords.is_empty())
    }
}

fn staff(song: &Song, chart: &Chart, staff_of: &[usize], staff: usize, fifths: i8, measures: &[Measure], bars: &mut [Bar]) -> Staff {
    let groups = groups(chart, staff_of, staff, measures);
    let mut out = Staff { high: 4, low: -4, ..Default::default() };
    if groups.is_empty() {
        return out;
    }
    let (mut g, mut open) = (0, None::<(usize, Vec<Head>, i8)>);
    for (index, m) in measures.iter().enumerate() {
        let beat = beat_len(m.meter);
        let from_bar = |at: u32, end: u32| split(at - m.start, end - m.start, beat);
        let mut altered: Vec<(i8, i8)> = Vec::new();
        let first_chord = out.chords.len();
        let mut at = m.start;
        loop {
            // La note tenue depuis la mesure d'avant, sinon la prochaine.
            let (k, mut heads, octave) = match open.take() {
                Some(o) => o,
                None => {
                    let next = groups.get(g).map_or(m.end, |g| g.tick.min(m.end));
                    out.rests.extend(from_bar(at, next).into_iter().map(|(t, len, value)| {
                        let tick = m.start + t;
                        Rest { time: song.time_of(tick), tick, len, value }
                    }));
                    if next == m.end {
                        break;
                    }
                    at = next;
                    let (heads, octave) = heads(song, chart, &groups[g].notes, staff, fifths, &mut altered);
                    if at == m.start && heads.iter().any(|h| h.accidental.is_some()) {
                        bars[index].wide = true;
                    }
                    g += 1;
                    (g - 1, heads, octave)
                }
            };
            let end = groups[k].end.min(m.end);
            let pieces = from_bar(at, end);
            let continues = groups[k].end > m.end;
            for (i, &(t, len, value)) in pieces.iter().enumerate() {
                let tick = m.start + t;
                let more = i + 1 < pieces.len() || continues;
                let tie_to = more.then(|| song.time_of(tick + len));
                let (time, tied) = (song.time_of(tick), heads[0].tied);
                heads.iter_mut().for_each(|h| h.tie_to = tie_to);
                let first = heads.iter().map(|h| h.time).min().unwrap();
                let chord = Chord { time: if tied { time } else { first }, tick, len, value, heads: heads.clone(), up: false, tip: 0, beamed: false, octave };
                out.chords.push(chord);
                for h in &mut heads {
                    (h.tied, h.accidental, h.time) = (true, None, song.time_of(tick + len));
                }
            }
            at = end;
            if continues {
                open = Some((k, heads, octave));
                break;
            }
            if at == m.end {
                break;
            }
        }
        beams(&mut out, first_chord, m.start, beat);
        tuplets(&mut out, first_chord, m.start, beat);
    }
    for c in &out.chords {
        // De la place en plus pour l'indication d'octave et le nom de la note.
        out.high = out.high.max(c.high() + 1).max(if c.value.kind > 0 { c.tip } else { 0 }).max(if c.octave > 0 { c.high() + 9 } else { 0 });
        out.low = out.low.min(c.low() - 1).min(if c.value.kind > 0 { c.tip } else { 0 }).min(if c.octave < 0 { c.low() - 9 } else { 0 });
    }
    for t in &out.tuplets {
        (out.high, out.low) = (out.high.max(t.position + 3), out.low.min(t.position - 3));
    }
    out
}

fn heads(song: &Song, chart: &Chart, notes: &[usize], staff: usize, fifths: i8, altered: &mut Vec<(i8, i8)>) -> (Vec<Head>, i8) {
    let mut heads: Vec<Head> = notes
        .iter()
        .map(|&note| {
            let n = &chart.notes[note];
            let spelling = Spelling::new(n.pitch, fifths);
            Head { note, time: song.time_of(n.tick), position: spelling.position(staff), spelling, accidental: None, column: 0, shifted: false, tied: false, tie_to: None }
        })
        .collect();
    heads.sort_by_key(|h| (h.position, h.spelling.alter));
    // Au-delà de cinq lignes supplémentaires, on écrit à l'octave.
    let shift = |extreme: i8| (((extreme - 13).max(0) + 6) / 7).min(2);
    let up = shift(heads[heads.len() - 1].position);
    let octave = if up > 0 { up } else { -shift(-heads[0].position) };
    for h in &mut heads {
        h.position -= 7 * octave;
        let now = altered.iter().rev().find(|a| a.0 == h.spelling.step).map_or(key_alter(h.spelling.step, fifths), |a| a.1);
        if now != h.spelling.alter {
            h.accidental = Some(h.spelling.alter);
            altered.push((h.spelling.step, h.spelling.alter));
        }
    }
    // Chaque altération prend la première colonne où rien ne la touche.
    let mut columns: Vec<i8> = Vec::new();
    for h in heads.iter_mut().rev().filter(|h| h.accidental.is_some()) {
        let free = columns.iter().position(|&low| low - h.position >= 6).unwrap_or(columns.len());
        if free == columns.len() {
            columns.push(0);
        }
        columns[free] = h.position;
        h.column = free as u8;
    }
    let up = stem_up(heads[0].position, heads[heads.len() - 1].position);
    let mut previous: Option<(i8, bool)> = None;
    let order: Vec<usize> = if up { (0..heads.len()).collect() } else { (0..heads.len()).rev().collect() };
    for i in order {
        let p = heads[i].position;
        heads[i].shifted = previous.is_some_and(|(q, shifted)| p.abs_diff(q) <= 1 && !shifted);
        previous = Some((p, heads[i].shifted));
    }
    (heads, octave)
}

fn stem_up(low: i8, high: i8) -> bool {
    low as i32 + (high as i32) < 0
}

fn stem_tip(low: i8, high: i8, up: bool, kind: u8) -> i8 {
    let len = 7 + 2 * (kind.max(4) - 4) as i8;
    if up { (high + len).max(0) } else { (low - len).min(0) }
}

/// Relie les croches et plus courtes d'un même temps, puis fixe toutes les hampes.
fn beams(staff: &mut Staff, from: usize, bar: u32, beat: u32) {
    let mut i = from;
    while i < staff.chords.len() {
        let c = &staff.chords[i];
        let same = |a: &Chord, b: &Chord| b.value.kind >= 3 && a.tick + a.len == b.tick && (a.tick - bar) / beat == (b.tick - bar) / beat;
        let mut last = i;
        while c.value.kind >= 3 && staff.chords.get(last + 1).is_some_and(|n| same(&staff.chords[last], n)) {
            last += 1;
        }
        let group = &mut staff.chords[i..=last];
        let (low, high) = (group.iter().map(Chord::low).min().unwrap(), group.iter().map(Chord::high).max().unwrap());
        let up = stem_up(low, high);
        let tip = stem_tip(low, high, up, group.iter().map(|c| c.value.kind).max().unwrap());
        for c in group.iter_mut() {
            if c.heads.len() > 1 {
                reshift(c, up);
            }
            (c.up, c.tip, c.beamed) = (up, tip, last > i);
        }
        if last > i {
            staff.beams.push(Beam { first: i, last });
        }
        i = last + 1;
    }
}

/// Refait les décalages des secondes quand la ligature impose le sens de la hampe.
fn reshift(c: &mut Chord, up: bool) {
    let mut previous: Option<(i8, bool)> = None;
    let n = c.heads.len();
    for k in 0..n {
        let h = &mut c.heads[if up { k } else { n - 1 - k }];
        h.shifted = previous.is_some_and(|(q, shifted)| h.position.abs_diff(q) <= 1 && !shifted);
        previous = Some((h.position, h.shifted));
    }
}

fn tuplets(staff: &mut Staff, from: usize, bar: u32, beat: u32) {
    let mut i = from;
    while i < staff.chords.len() {
        let beat_of = |c: &Chord| (c.tick - bar) / beat;
        let mut last = i;
        while staff.chords.get(last + 1).is_some_and(|c| beat_of(c) == beat_of(&staff.chords[i])) {
            last += 1;
        }
        let run: Vec<&Chord> = staff.chords[i..=last].iter().filter(|c| c.value.triplet).collect();
        if let (Some(a), Some(b)) = (run.first(), run.last()) {
            let above = a.up;
            let edge = run.iter().map(|c| if above { c.tip.max(c.high()) } else { c.tip.min(c.low()) });
            let position = if above { edge.max().unwrap() + 1 } else { edge.min().unwrap() - 4 };
            let count = if run.iter().any(|c| c.value.kind == 4) { 6 } else { 3 };
            staff.tuplets.push(Tuplet { from: a.time, to: b.time, count, above, position });
        }
        i = last + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        compose::builtin,
        song::{ChartNote, Meter, Tempo, FORMAT},
    };

    const Q: u32 = PPQ;

    fn song(meter: (u8, u8), fifths: i8, notes: &[(u32, u32, u8)]) -> Song {
        let notes = notes.iter().map(|&(tick, len, pitch)| ChartNote { tick, len, pitch, hand: if pitch < 60 { Hand::Left } else { Hand::Right } }).collect();
        Song {
            format: FORMAT,
            id: "t".into(),
            title: "t".into(),
            composer: String::new(),
            tempos: vec![Tempo { tick: 0, us_per_quarter: 500_000 }],
            meters: vec![Meter { tick: 0, beats: meter.0, unit: meter.1 }],
            key_fifths: fifths,
            backing: vec![],
            charts: vec![Chart { name: "a".into(), notes, backing: vec![], pedal: vec![] }],
        }
    }

    fn kinds(s: &Staff) -> Vec<(u8, bool)> {
        s.chords.iter().map(|c| (c.value.kind, c.value.dotted)).collect()
    }

    #[test]
    fn pitches_are_spelled_in_the_key() {
        let name = |p, k| Spelling::new(p, k).name();
        assert_eq!((name(60, 0), name(61, 0), name(63, 0), name(66, 0), name(68, 0), name(70, 0)), ("Do", "Do#", "Mib", "Fa#", "Sol#", "Sib"));
        assert_eq!((name(61, -5), name(66, -5), name(59, -6)), ("Réb", "Solb", "Dob"));
        assert_eq!((name(66, 2), name(65, 6)), ("Fa#", "Mi#"));
        assert_eq!((Spelling::new(60, 0).step, Spelling::new(71, 0).position(TREBLE), Spelling::new(50, 0).position(BASS)), (28, 0, 0));
        assert_eq!((Spelling::new(59, -6).step, Spelling::new(60, 7).step), (28, 27), "Dob4 et Si#3");
        // Chaque touche redonne sa hauteur, dans toutes les armures.
        for k in -7..=7 {
            for p in 21..=108u8 {
                let s = Spelling::new(p, k);
                let back = (s.step as i32 / 7 + 1) * 12 + [0, 2, 4, 5, 7, 9, 11][(s.step % 7) as usize] + s.alter as i32;
                assert_eq!(back, p as i32, "touche {p}, armure {k}");
            }
        }
    }

    #[test]
    fn the_key_signature_replaces_accidentals() {
        // En Ré majeur : Fa# et Do# sans altération, Fa bécarre une seule fois par mesure.
        let s = song((4, 4), 2, &[(0, Q, 66), (Q, Q, 73), (2 * Q, Q, 65), (3 * Q, Q, 65), (4 * Q, Q, 65), (5 * Q, Q, 66)]);
        let s = Score::new(&s, 0);
        let signs: Vec<_> = s.staves[TREBLE].chords.iter().map(|c| c.heads[0].accidental).collect();
        assert_eq!(signs, [None, None, Some(0), None, Some(0), Some(1)]);
        assert_eq!(s.bars.iter().map(|b| b.wide).collect::<Vec<_>>(), [false, true]);
        assert_eq!(key_signature(2, TREBLE), [4, 1]);
        assert_eq!(key_signature(-1, BASS), [-2]);
    }

    #[test]
    fn a_long_note_is_tied_over_the_bar() {
        let s = Score::new(&song((4, 4), 0, &[(3 * Q, 2 * Q, 72)]), 0);
        let c = &s.staves[TREBLE].chords;
        assert_eq!(kinds(&s.staves[TREBLE]), [(2, false), (2, false)]);
        assert_eq!((c[0].heads[0].tie_to, c[1].heads[0].tied, c[1].heads[0].note), (Some(2_000_000), true, 0));
        // Une blanche pointée de silence avant, puis une noire et une blanche après ou l'inverse.
        assert_eq!(s.staves[TREBLE].rests.iter().map(|r| r.len).sum::<u32>(), 6 * Q);
        assert!(s.staves[BASS].chords.is_empty() && s.staves[BASS].rests.is_empty());
    }

    #[test]
    fn eighths_and_triplets_are_beamed_by_beat() {
        let mut notes = vec![(0, 210, 72), (240, 210, 74), (480, 210, 76), (720, 210, 77)];
        notes.extend([(960, 150, 72), (1120, 150, 74), (1280, 150, 76), (1440, 420, 72)]);
        let s = Score::new(&song((4, 4), 0, &notes), 0);
        let t = &s.staves[TREBLE];
        assert_eq!(t.beams, [Beam { first: 0, last: 1 }, Beam { first: 2, last: 3 }, Beam { first: 4, last: 6 }]);
        assert_eq!((t.tuplets.len(), t.tuplets[0].count, t.rests.len()), (1, 3, 0));
        // En 6/8, les croches vont par trois.
        let six: Vec<_> = (0..6).map(|i| (i * 240, 210, 72)).collect();
        assert_eq!(Score::new(&song((6, 8), 0, &six), 0).staves[TREBLE].beams.len(), 2);
    }

    #[test]
    fn human_timing_is_written_simply_but_keeps_its_exact_time() {
        let s = Score::new(&song((4, 4), 0, &[(12, 400, 72), (495, 390, 74), (950, 900, 76)]), 0);
        assert_eq!(kinds(&s.staves[TREBLE]), [(2, false), (2, false), (1, false)]);
        assert!(s.staves[TREBLE].rests.is_empty());
        assert_eq!(s.staves[TREBLE].chords[0].heads[0].time, 12_500);
    }

    #[test]
    fn extreme_notes_are_written_at_the_octave() {
        let s = Score::new(&song((4, 4), 0, &[(0, Q, 108), (Q, Q, 21), (2 * Q, Q, 72)]), 0);
        assert_eq!(s.staves[TREBLE].chords.iter().map(|c| c.octave).collect::<Vec<_>>(), [2, 0]);
        assert_eq!(s.staves[BASS].chords[0].octave, -1);
    }

    /// Quel que soit le niveau : chaque note écrite une seule fois, à son heure, et des mesures pleines
    /// (à une double croche près quand le jeu est trop irrégulier pour la grille).
    #[test]
    fn every_level_fills_its_bars_exactly() {
        let mut rng = 7u32;
        let mut random = |n: u32| {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (rng >> 16) % n
        };
        let mut songs = builtin();
        for meter in [(4, 4), (3, 4), (6, 8), (5, 8), (2, 2), (7, 16)] {
            let mut at = 0;
            let mut notes = vec![];
            for _ in 0..200 {
                at += random(700);
                notes.push((at, 1 + random(1500), 30 + random(60) as u8));
            }
            songs.push(song(meter, random(15) as i8 - 7, &notes));
        }
        for s in &songs {
            for (k, chart) in s.charts.iter().enumerate() {
                let score = Score::new(s, k);
                let mut seen = vec![0; chart.notes.len()];
                for staff in &score.staves {
                    for h in staff.chords.iter().flat_map(|c| &c.heads).filter(|h| !h.tied) {
                        seen[h.note] += 1;
                        assert_eq!(h.time, s.time_of(chart.notes[h.note].tick));
                    }
                    if staff.chords.is_empty() {
                        continue;
                    }
                    let mut spans: Vec<_> = staff.chords.iter().map(|c| (c.tick, c.len)).chain(staff.rests.iter().map(|r| (r.tick, r.len))).collect();
                    spans.sort();
                    let mut at = 0;
                    for (tick, len) in spans {
                        assert!(tick >= at && tick - at < 120, "trou ou chevauchement au tick {at} → {tick}, {:?}", s.meters[0]);
                        at = tick + len;
                    }
                    assert!(staff.chords.windows(2).all(|w| w[0].tick < w[1].tick));
                }
                assert!(seen.iter().all(|&n| n == 1), "{} / {}", s.title, chart.name);
            }
        }
    }
}
