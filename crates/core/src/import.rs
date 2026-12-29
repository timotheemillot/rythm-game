//! Import d'un fichier MIDI et création automatique des niveaux.

use crate::{keys, song::*};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct Raw {
    tick: u32,
    len: u32,
    pitch: u8,
    velocity: u8,
    track: usize,
    channel: u8,
    program: u8,
}

pub fn import(bytes: &[u8], name: &str) -> Result<Song, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("fichier MIDI illisible : {e}"))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err("les fichiers MIDI en temps SMPTE ne sont pas pris en charge".into());
    };
    let ppq = u16::from(ppq).max(1) as u64;
    let scale = |t: u64| ((t * PPQ as u64 + ppq / 2) / ppq).min(u32::MAX as u64 / 4) as u32;

    let mut tempos = BTreeMap::from([(0u32, 500_000u32)]);
    let mut meters = BTreeMap::from([(0u32, (4u8, 4u8))]);
    let mut key_fifths = 0;
    let mut raw = Vec::new();
    for (track, events) in smf.tracks.iter().enumerate() {
        let mut now = 0u64;
        let mut open: BTreeMap<(u8, u8), (u64, u8)> = BTreeMap::new();
        let mut program = [0u8; 16];
        for e in events {
            now += u32::from(e.delta) as u64;
            match e.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(t)) if u32::from(t) > 0 => {
                    tempos.insert(scale(now), t.into());
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, ..)) if n > 0 && d <= 5 => {
                    meters.insert(scale(now), (n, 1 << d));
                }
                TrackEventKind::Meta(MetaMessage::KeySignature(k, _)) if now == 0 => key_fifths = k,
                TrackEventKind::Midi { channel, message } => {
                    let ch = u8::from(channel);
                    let (key, velocity) = match message {
                        MidiMessage::NoteOn { key, vel } => (u8::from(key), u8::from(vel)),
                        MidiMessage::NoteOff { key, .. } => (u8::from(key), 0),
                        MidiMessage::ProgramChange { program: p } => {
                            program[ch as usize] = p.into();
                            continue;
                        }
                        _ => continue,
                    };
                    // Une touche rejouée sans avoir été relâchée termine la note précédente.
                    if let Some((start, vel)) = open.remove(&(ch, key)) {
                        let (tick, end) = (scale(start), scale(now));
                        raw.push(Raw {
                            tick,
                            len: (end - tick).max(1),
                            pitch: key,
                            velocity: vel,
                            track,
                            channel: ch,
                            program: program[ch as usize],
                        });
                    }
                    if velocity > 0 {
                        open.insert((ch, key), (now, velocity));
                    }
                }
                _ => {}
            }
        }
    }

    // Les pianos se jouent ; à défaut de piano, tous les instruments mélodiques.
    let melodic = |r: &Raw| r.channel != 9 && (keys::LOWEST..=keys::HIGHEST).contains(&r.pitch);
    let has_piano = raw.iter().any(|r| melodic(r) && r.program < 8);
    let (played, rest): (Vec<Raw>, Vec<Raw>) =
        raw.into_iter().partition(|r| melodic(r) && (!has_piano || r.program < 8));
    if played.is_empty() {
        return Err("aucune note jouable au piano dans ce fichier".into());
    }
    let mut backing: Vec<BackingNote> = rest.iter().map(|r| back(r, voice_of(r))).collect();
    backing.sort_by_key(|b| b.tick);

    let full = dedupe(split_hands(&played));
    let mut song = Song {
        format: FORMAT,
        id: format!("midi-{:016x}", bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))),
        title: name.to_string(),
        composer: "Fichier MIDI importé".into(),
        tempos: tempos.into_iter().map(|(tick, us_per_quarter)| Tempo { tick, us_per_quarter }).collect(),
        meters: meters.into_iter().map(|(tick, (beats, unit))| Meter { tick, beats, unit }).collect(),
        key_fifths,
        backing,
        charts: vec![],
    };
    song.charts = make_levels(&song, &full);
    song.validate()?;
    Ok(song)
}

fn voice_of(r: &Raw) -> Voice {
    match (r.channel, r.program) {
        (9, _) => Voice::Drums,
        (_, 32..=39) => Voice::Bass,
        (_, 40..=55 | 88..=95) => Voice::Pad,
        _ => Voice::Piano,
    }
}

fn back(r: &Raw, voice: Voice) -> BackingNote {
    BackingNote { tick: r.tick, len: r.len, pitch: r.pitch, velocity: r.velocity, voice }
}

/// Main droite et main gauche : par piste quand le fichier en sépare deux, sinon par hauteur.
fn split_hands(raw: &[Raw]) -> Vec<ChartNote> {
    let mut tracks: BTreeMap<(usize, u8), (u64, u64)> = BTreeMap::new();
    for r in raw {
        let e = tracks.entry((r.track, r.channel)).or_default();
        e.0 += r.pitch as u64;
        e.1 += 1;
    }
    let mean = |v: &(u64, u64)| v.0 as f64 / v.1 as f64;
    let left_track = (tracks.len() == 2).then(|| {
        let (a, b) = (tracks.iter().next().unwrap(), tracks.iter().next_back().unwrap());
        if mean(a.1) <= mean(b.1) { *a.0 } else { *b.0 }
    });
    raw.iter()
        .map(|r| {
            let left = left_track.map_or(r.pitch < 60, |t| t == (r.track, r.channel));
            ChartNote { tick: r.tick, len: r.len, pitch: r.pitch, hand: if left { Hand::Left } else { Hand::Right } }
        })
        .collect()
}

/// Trie, supprime les doublons et raccourcit une note qui déborde sur la suivante de même hauteur.
fn dedupe(mut notes: Vec<ChartNote>) -> Vec<ChartNote> {
    notes.sort_by_key(|n| (n.tick, n.pitch, std::cmp::Reverse(n.len)));
    notes.dedup_by_key(|n| (n.tick, n.pitch));
    let mut last: [Option<usize>; 128] = [None; 128];
    for i in 0..notes.len() {
        let n = notes[i];
        if let Some(p) = last[n.pitch as usize].replace(i) {
            let room = n.tick - notes[p].tick;
            notes[p].len = notes[p].len.min(room);
        }
    }
    notes
}

const ORIGINAL: &str = "Complet";

/// Refait les niveaux d'un morceau importé par une version précédente du jeu.
pub fn refresh_levels(song: &mut Song) {
    if !song.id.starts_with("midi-") {
        return;
    }
    if let Some(full) = song.charts.iter().find(|c| c.name == ORIGINAL).map(|c| c.notes.clone()) {
        song.charts = make_levels(song, &full);
    }
}

/// Ce qu'on garde du morceau d'origine pour un niveau.
struct Level {
    name: &'static str,
    per_hand: usize,
    /// Temps minimal entre deux frappes d'une même main, en µs.
    right_gap: i64,
    /// `None` : la main gauche est jouée par l'accompagnement.
    left_gap: Option<i64>,
    /// De préférence, seulement les notes placées sur les temps.
    on_beat: bool,
    range: (u8, u8),
}

/// Réglés sur « Laque noire » : au plus 0,7 frappe par seconde pour débuter, environ 3,5 en Expert.
const LEVELS: [Level; 5] = [
    Level { name: "Débutant", per_hand: 1, right_gap: 1_400_000, left_gap: None, on_beat: true, range: (60, 71) },
    Level { name: "Facile", per_hand: 1, right_gap: 900_000, left_gap: None, on_beat: true, range: (60, 72) },
    Level { name: "Moyen", per_hand: 1, right_gap: 640_000, left_gap: None, on_beat: true, range: (60, 76) },
    Level { name: "Difficile", per_hand: 1, right_gap: 640_000, left_gap: Some(1_800_000), on_beat: false, range: (48, 84) },
    Level { name: "Expert", per_hand: 1, right_gap: 420_000, left_gap: Some(900_000), on_beat: false, range: (36, 96) },
];

/// Du plus simple au complet. Les notes retirées d'un niveau sont jouées par l'accompagnement.
fn make_levels(song: &Song, full: &[ChartNote]) -> Vec<Chart> {
    let mut levels: Vec<Chart> = LEVELS.iter().map(|l| simplify(song, full, l)).collect();
    levels.push(Chart { name: ORIGINAL.into(), notes: full.to_vec(), backing: vec![], pedal: vec![] });
    // Un morceau déjà simple donnerait plusieurs fois le même niveau : on garde le plus élevé.
    let mut kept: Vec<Chart> = Vec::new();
    for l in levels {
        if kept.last().is_some_and(|k| k.notes == l.notes) {
            kept.pop();
        }
        if !l.notes.is_empty() {
            kept.push(l);
        }
    }
    kept
}

fn simplify(song: &Song, full: &[ChartNote], level: &Level) -> Chart {
    let free = thin(song, full, level, false);
    if level.on_beat {
        // Un fichier enregistré en direct tombe rarement pile sur les temps : on n'exige alors rien.
        let strict = thin(song, full, level, true);
        if strict.notes.len() * 2 >= free.notes.len() {
            return strict;
        }
    }
    free
}

fn thin(song: &Song, full: &[ChartNote], level: &Level, on_beat: bool) -> Chart {
    let &Level { name, per_hand, right_gap, left_gap, range, .. } = level;
    let mut kept = Vec::new();
    let mut removed = Vec::new();
    let mut last = [i64::MIN / 2; 2];
    let mut i = 0;
    while i < full.len() {
        let tick = full[i].tick;
        let j = i + full[i..].iter().take_while(|n| n.tick == tick).count();
        for hand in [Hand::Right, Hand::Left] {
            let mut group: Vec<ChartNote> = full[i..j].iter().copied().filter(|n| n.hand == hand).collect();
            // La mélodie est en haut à droite, la basse en bas à gauche : on garde d'abord celles-là.
            group.sort_by_key(|n| if hand == Hand::Right { -(n.pitch as i32) } else { n.pitch as i32 });
            let time = song.time_of(tick);
            let gap = if hand == Hand::Right { Some(right_gap) } else { left_gap };
            let playable = gap.is_some_and(|g| time - last[hand as usize] >= g) && (!on_beat || is_on_beat(song, tick));
            if playable && !group.is_empty() {
                last[hand as usize] = time;
            }
            for (k, mut n) in group.into_iter().enumerate() {
                if playable && k < per_hand {
                    while n.pitch > range.1 {
                        n.pitch -= 12;
                    }
                    while n.pitch < range.0 {
                        n.pitch += 12;
                    }
                    kept.push(n);
                } else {
                    removed.push(BackingNote { tick: n.tick, len: n.len, pitch: n.pitch, velocity: 70, voice: Voice::Piano });
                }
            }
        }
        i = j;
    }
    Chart { name: name.into(), notes: dedupe(kept), backing: removed, pedal: vec![] }
}

fn is_on_beat(song: &Song, tick: u32) -> bool {
    let meter = song.meters.iter().rev().find(|m| m.tick <= tick).unwrap_or(&song.meters[0]);
    let beat = PPQ * 4 / meter.unit as u32;
    let off = (tick - meter.tick) % beat;
    off.min(beat - off) <= PPQ / 24
}

#[cfg(test)]
mod tests {
    use super::*;
    use midly::{Format, Header, TrackEvent};

    /// Deux mains, 96 ticks par noire, avec un changement de tempo.
    fn sample() -> Vec<u8> {
        let on = |d: u32, ch: u8, key: u8, vel: u8| TrackEvent {
            delta: d.into(),
            kind: TrackEventKind::Midi { channel: ch.into(), message: MidiMessage::NoteOn { key: key.into(), vel: vel.into() } },
        };
        let meta = |d: u32, m| TrackEvent { delta: d.into(), kind: TrackEventKind::Meta(m) };
        let mut right = vec![meta(0, MetaMessage::Tempo(600_000.into())), meta(96, MetaMessage::Tempo(300_000.into()))];
        let mut left = vec![];
        for i in 0..16 {
            let p = 72 + (i % 5) as u8;
            right.extend([on(0, 0, p, 90), on(0, 0, p - 4, 80), on(24, 0, p, 0), on(0, 0, p - 4, 0)]);
            left.extend([on(0, 1, 36 + (i % 3) as u8, 70), on(24, 1, 36 + (i % 3) as u8, 0)]);
        }
        right.push(meta(0, MetaMessage::EndOfTrack));
        left.push(meta(0, MetaMessage::EndOfTrack));
        let mut out = vec![];
        Smf { header: Header::new(Format::Parallel, Timing::Metrical(96.into())), tracks: vec![right, left] }.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn imports_notes_hands_and_tempo() {
        let song = import(&sample(), "essai").unwrap();
        let full = song.charts.last().unwrap();
        assert_eq!(full.name, "Complet");
        assert_eq!(full.notes.len(), 48);
        assert_eq!(full.notes.iter().filter(|n| n.hand == Hand::Left).count(), 16);
        // 96 ticks à 600 ms la noire, puis 24 ticks à 300 ms la noire.
        assert_eq!(song.time_of(PPQ + PPQ / 4), 675_000);
        let first = |h| full.notes.iter().find(|n| n.hand == h).unwrap().tick;
        assert_eq!((first(Hand::Left), first(Hand::Right)), (0, PPQ));
    }

    #[test]
    fn levels_get_harder_and_lose_no_music() {
        let song = import(&sample(), "essai").unwrap();
        let counts: Vec<usize> = song.charts.iter().map(|c| c.notes.len()).collect();
        assert!(counts.windows(2).all(|w| w[0] <= w[1]) && counts.len() >= 4, "{counts:?}");
        for c in &song.charts {
            assert_eq!(c.notes.len() + c.backing.len(), 48, "{}", c.name);
        }
        let (lo, hi) = song.charts[0].range();
        assert!(lo >= 60 && hi <= 71 && song.charts[0].notes.iter().all(|n| n.hand == Hand::Right));
    }

    #[test]
    fn songs_imported_by_an_older_version_get_the_new_levels() {
        let fresh = import(&sample(), "essai").unwrap();
        let mut old = fresh.clone();
        old.charts.drain(..old.charts.len() - 1);
        refresh_levels(&mut old);
        assert_eq!(old, fresh);
    }

    #[test]
    fn garbage_never_panics() {
        assert!(import(b"", "x").is_err());
        assert!(import(b"MThd rien", "x").is_err());
        let good = sample();
        for cut in 0..good.len() {
            let _ = import(&good[..cut], "x");
            let mut flipped = good.clone();
            flipped[cut] ^= 0x5A;
            let _ = import(&flipped, "x");
        }
    }
}
