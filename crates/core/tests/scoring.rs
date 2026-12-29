//! Vérifie les règles de score avec un clavier simulé.

use rythm_core::{
    compose::builtin,
    judge::*,
    midi::KeyEvent,
    replay::{pack, Replay, RULES},
    song::{Compiled, Hand, Note},
    Us,
};

const MS: Us = 1000;

fn song(notes: &[(Us, Us, u8)]) -> Compiled {
    let notes: Vec<Note> =
        notes.iter().map(|&(s, l, pitch)| Note { start: s * MS, end: (s + l) * MS, pitch, hand: Hand::Right }).collect();
    Compiled { end: notes.iter().map(|n| n.end).max().unwrap(), notes, backing: vec![], beats: vec![], hash: 0 }
}

fn on(pitch: u8) -> KeyEvent {
    KeyEvent::On { pitch, velocity: 80 }
}
fn off(pitch: u8) -> KeyEvent {
    KeyEvent::Off { pitch }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn range(&mut self, lo: Us, hi: Us) -> Us {
        lo + (self.next() % (hi - lo + 1) as u64) as Us
    }
}

/// Joue le morceau avec une imprécision de ±`jitter`, des oublis et des fausses notes.
fn performance(c: &Compiled, jitter: Us, sloppy: bool, seed: u64) -> Vec<(Us, KeyEvent)> {
    let mut rng = Rng(seed);
    let mut ev = vec![];
    for n in &c.notes {
        if sloppy && rng.next() % 12 == 0 {
            continue;
        }
        let e = rng.range(-jitter, jitter);
        ev.push((n.start + e, on(n.pitch)));
        ev.push((n.end - 1000 + e.min(0), off(n.pitch)));
        if sloppy && rng.next() % 15 == 0 {
            ev.push((n.start + 40 * MS, on(n.pitch ^ 1)));
            ev.push((n.start + 90 * MS, off(n.pitch ^ 1)));
        }
    }
    ev.sort_by_key(|e| e.0);
    ev
}

fn play(c: &Compiled, ev: &[(Us, KeyEvent)]) -> Judge {
    let mut j = Judge::new(c);
    for &(t, e) in ev {
        j.event(t, e);
    }
    j.advance(c.end + 1_000 * MS);
    j
}

#[test]
fn perfect_play_scores_exactly_one_million() {
    for s in builtin() {
        for i in 0..s.charts.len() {
            let c = s.compile(i);
            let j = play(&c, &performance(&c, 0, false, 1));
            assert_eq!(j.score(), 1_000_000, "{} / {}", s.title, s.charts[i].name);
            assert_eq!(j.accuracy(), 1.0);
            assert_eq!(j.totals.max_combo as usize, c.notes.len());
            assert!(j.finished());
        }
    }
}

#[test]
fn silence_scores_zero() {
    let c = builtin()[0].compile(0);
    let j = play(&c, &[]);
    assert_eq!((j.score(), j.accuracy()), (0, 0.0));
    assert_eq!(j.totals.tiers[4] as usize, c.notes.len());
    assert_eq!(j.health(), 0.0);
}

#[test]
fn windows_are_symmetric_and_inclusive() {
    for (error, tier) in [
        (0, Tier::Exact), (18, Tier::Exact), (19, Tier::Perfect), (36, Tier::Perfect),
        (37, Tier::Good), (70, Tier::Good), (71, Tier::Fair), (120, Tier::Fair),
    ] {
        for sign in [-1, 1] {
            let j = play(&song(&[(1000, 100, 60)]), &[((1000 + sign * error) * MS, on(60))]);
            assert_eq!(j.totals.tiers[tier as usize], 1, "{error} ms");
            assert_eq!(j.errors, [sign * error * MS]);
        }
    }
    let j = play(&song(&[(1000, 100, 60)]), &[(1121 * MS, on(60))]);
    assert_eq!((j.totals.tiers[4], j.totals.ghosts), (1, 1), "trop tard : raté et fausse note");
}

/// Le cœur d'un jeu équitable : la fluidité de l'affichage ne change pas le score.
#[test]
fn frame_rate_never_changes_the_score() {
    let c = builtin()[0].compile(3);
    for seed in 1..=30 {
        let ev = performance(&c, 90 * MS, true, seed);
        let reference = play(&c, &ev);
        let mut rng = Rng(seed + 1000);
        let mut j = Judge::new(&c);
        let mut frame = 0;
        for &(t, e) in &ev {
            while frame < t {
                j.advance(frame);
                frame += rng.range(MS, 80 * MS);
            }
            j.event(t, e);
        }
        j.advance(c.end + 1_000 * MS);
        assert_eq!(j.score(), reference.score());
        assert_eq!(j.totals, reference.totals);
        assert_eq!(j.health(), reference.health());
    }
}

#[test]
fn mashing_every_key_does_not_pay() {
    let c = builtin()[0].compile(1);
    let mut ev = vec![];
    let mut t = 0;
    while t < c.end {
        for p in 36..84 {
            ev.push((t, on(p)));
            ev.push((t + 50 * MS, off(p)));
        }
        t += 100 * MS;
    }
    let j = play(&c, &ev);
    assert!(j.score() < 30_000, "{}", j.score());
}

#[test]
fn wrong_notes_cost_points_and_combo() {
    let c = song(&[(1000, 100, 60), (1500, 100, 62), (2000, 100, 64)]);
    let ok = [(1000 * MS, on(60)), (1500 * MS, on(62)), (2000 * MS, on(64))];
    let mut bad = ok.to_vec();
    bad.insert(1, (1200 * MS, on(61)));
    let (a, b) = (play(&c, &ok), play(&c, &bad));
    assert!(b.score() < a.score());
    assert_eq!((b.totals.ghosts, b.totals.max_combo), (1, 2));
    // Avant le début du morceau, on peut essayer son clavier.
    let mut warm = vec![(-500 * MS, on(90))];
    warm.extend(ok);
    assert_eq!(play(&c, &warm).score(), 1_000_000);
}

#[test]
fn holding_matters_for_long_notes_only() {
    let long = song(&[(1000, 2000, 60)]);
    let hold = |ms: Us| play(&long, &[(1000 * MS, on(60)), ((1000 + ms) * MS, off(60))]);
    assert_eq!(hold(2000).score(), 1_000_000);
    assert_eq!(hold(1500).score(), 1_000_000, "marge de relâchement");
    assert!(hold(1000).score() < 1_000_000);
    assert!(hold(200).score() < hold(1000).score());
    assert_eq!(hold(200).totals.holds_dropped, 1);
    let late = play(&long, &[(1100 * MS, on(60)), (2900 * MS, off(60))]);
    assert_eq!(late.totals.holds_done, 1);

    let short = song(&[(1000, 200, 60)]);
    assert_eq!(play(&short, &[(1000 * MS, on(60)), (1010 * MS, off(60))]).score(), 1_000_000);
}

#[test]
fn repeated_notes_match_the_right_one() {
    let c = song(&[(1000, 50, 60), (1100, 50, 60), (1200, 50, 60)]);
    // Toute la série jouée 60 ms trop tard : aucune note perdue.
    let late: Vec<_> = [1060, 1160, 1260].iter().flat_map(|&t| [(t * MS, on(60)), ((t + 30) * MS, off(60))]).collect();
    let j = play(&c, &late);
    assert_eq!((j.totals.tiers[2], j.totals.ghosts), (3, 0));
    // Première oubliée : les deux suivantes restent exactes.
    let j = play(&c, &[(1100 * MS, on(60)), (1150 * MS, off(60)), (1200 * MS, on(60))]);
    assert_eq!((j.totals.tiers[0], j.totals.tiers[4], j.totals.ghosts), (2, 1, 0));
}

#[test]
fn chords_are_judged_key_by_key() {
    let c = song(&[(1000, 100, 60), (1000, 100, 64), (1000, 100, 67)]);
    let j = play(&c, &[(995 * MS, on(60)), (1003 * MS, on(67)), (1050 * MS, on(64))]);
    assert_eq!((j.totals.tiers[0], j.totals.tiers[2]), (2, 1));
}

#[test]
fn replay_gives_the_same_score() {
    let c = builtin()[0].compile(2);
    let ev = performance(&c, 60 * MS, true, 7);
    let live = play(&c, &ev);
    let replay = Replay {
        rules: RULES,
        song: "laque-noire".into(),
        chart: "Difficile".into(),
        hash: c.hash,
        events: ev.iter().map(|&(t, e)| pack(t, e)).collect(),
    };
    let text = serde_json::to_string(&replay).unwrap();
    let again = serde_json::from_str::<Replay>(&text).unwrap().run(&c).unwrap();
    assert_eq!((again.score(), &again.totals), (live.score(), &live.totals));
    assert!(replay.run(&builtin()[0].compile(1)).is_err(), "autre niveau");
}
