//! Mode partition : le même jeu que le mode vertical, dessiné sur des portées qui défilent vers la
//! gauche. On joue une note quand sa tête touche la ligne rouge.

use super::*;
use rythm_core::{
    judge::is_hold,
    notation::{key_alter, key_signature, Chord, Spelling, Staff, Value, BASS, TREBLE},
};

/// La partition montre plus de temps que le mode vertical, pour une même vitesse choisie : l'écran est
/// plus large que haut, et on lit la musique à l'avance.
const AHEAD: f32 = 2.4;

const PAPER: Color = Color::hex(0xF1EADB);
const INK: Color = Color::hex(0x1B171D);
const RULE: Color = Color::hex(0x8A8088);
const PLAYED: Color = Color::hex(0x2F8F5B);
const MISSED: Color = Color::hex(0xCC2F3C);

// Signes de la police musicale (norme SMuFL).
const CLEFS: [char; 2] = ['\u{E050}', '\u{E062}'];
const HEADS: [char; 3] = ['\u{E0A2}', '\u{E0A3}', '\u{E0A4}'];
const RESTS: [char; 6] = ['\u{E4E3}', '\u{E4E4}', '\u{E4E5}', '\u{E4E6}', '\u{E4E7}', '\u{E4E8}'];
const DOT: char = '\u{E1E7}';
const OCTAVES: [char; 5] = ['\u{E51D}', '\u{E51C}', ' ', '\u{E511}', '\u{E515}'];

fn accidental(alter: i8) -> char {
    ['\u{E264}', '\u{E260}', '\u{E261}', '\u{E262}', '\u{E263}'][(alter.clamp(-2, 2) + 2) as usize]
}

fn digit(n: u8) -> char {
    char::from_u32(0xE080 + n as u32).unwrap()
}

/// Largeurs, en interlignes.
const HEAD: f32 = 1.18;
const STEM: f32 = 0.12;

fn half_head(v: Value) -> f32 {
    if v.kind == 0 { 0.844 } else { HEAD / 2.0 }
}

/// Mise en page de l'image en cours.
struct Page {
    /// Interligne, en pixels.
    sp: f32,
    /// Ordonnée de la ligne du milieu de chaque portée.
    middle: [f32; 2],
    play_x: f32,
    speed: f32,
    now: Us,
}

impl Page {
    fn x(&self, t: Us) -> f32 {
        self.play_x + (t - self.now) as f32 * self.speed
    }
    fn y(&self, staff: usize, position: i8) -> f32 {
        self.middle[staff] - position as f32 * self.sp / 2.0
    }
    fn sign(&self, c: &mut Canvas, x: f32, y: f32, color: Color, sign: char) {
        c.music(x, y, self.sp * 4.0, color, sign);
    }
}

impl Play {
    pub(super) fn draw_partition(&mut self, c: &mut Canvas, down: &[bool; 128], settings: &Settings, connected: bool) {
        let s = c.height / 1080.0;
        let (w, h) = (c.width, c.height);
        let now = self.now + settings.visual_offset_ms as Us * 1000;
        let (top, key_h) = (92.0 * s, 104.0 * s);
        let key_w = (w * 0.7 / keys::white_count(self.range) as f32).min(44.0 * s);
        let (paper_y, paper_end) = (top + 140.0 * s, h - key_h - 26.0 * s);
        let height = paper_end - paper_y;

        // Interligne : le plus grand qui laisse voir toutes les notes du niveau.
        let score = &self.score;
        let used: Vec<usize> = score.used().collect();
        let units: f32 = used.iter().map(|&i| (score.staves[i].high as f32 - score.staves[i].low as f32) / 2.0 + 2.2).sum();
        let sp = (height / units).min(40.0 * s);
        let mut y = paper_y + (height - units * sp) / 2.0;
        let mut middle = [0.0; 2];
        for &i in &used {
            y += sp * 1.1;
            middle[i] = (y + score.staves[i].high as f32 * sp / 2.0).round();
            y += (score.staves[i].high as f32 - score.staves[i].low as f32) * sp / 2.0 + sp * 1.1;
        }
        let panel = (0.8 + 2.9 + score.fifths.unsigned_abs() as f32 + 2.4) * sp;
        let play_x = (w * 0.24).max(panel + 4.0 * sp);
        let speed = (w - play_x) / (settings.scroll_ms as f32 * 1000.0 * AHEAD);
        let page = Page { sp, middle, play_x, speed, now };
        // Une première fois avant que le morceau commence : préparer les signes en jeu ferait un à-coup.
        if self.music_size != sp {
            self.music_size = sp;
            c.warm_music(sp * 4.0);
        }

        c.rect(0.0, paper_y, w, height, 0.0, PAPER);
        let rules = |c: &mut Canvas, to: f32| {
            for &i in &used {
                for line in [-4, -2, 0, 2, 4] {
                    c.rect(0.0, page.y(i, line) - 0.06 * sp, to, (0.12 * sp).max(1.0), 0.0, RULE);
                }
            }
        };
        rules(c, w);
        self.draw_bars(c, &page, &used, w);
        self.draw_trails(c, &page, w);
        // La ligne à jouer, sous les notes.
        c.rect(play_x - 2.5 * s, paper_y, 5.0 * s, height, 0.0, theme::FELT.alpha(0.85));
        for &i in &used {
            self.draw_staff(c, &page, i, w, settings.note_names);
        }
        self.draw_hits(c, &page, &used);

        // Clé, armure et mesure restent en place ; la musique passe dessous.
        c.rect(0.0, paper_y, panel, height, 0.0, PAPER);
        c.shape(panel - 30.0 * s, paper_y, 30.0 * s, height, 0.0, 40.0 * s, PAPER, PAPER);
        rules(c, panel + 12.0 * s);
        let bar = self.score.bars.partition_point(|b| b.time <= now).saturating_sub(1);
        let meter = self.score.bars[bar].meter;
        for &i in &used {
            page.sign(c, 0.8 * sp, page.y(i, if i == TREBLE { -2 } else { 2 }), INK, CLEFS[i]);
            let mut x = 3.9 * sp;
            for p in key_signature(self.score.fifths, i) {
                page.sign(c, x, page.y(i, p), INK, accidental(self.score.fifths.signum()));
                x += sp;
            }
            draw_meter(c, &page, i, x + 1.1 * sp, meter);
        }
        if used.len() == 2 {
            let (a, b) = (page.y(TREBLE, 4), page.y(BASS, -4));
            c.rect(0.0, a, 0.3 * sp, b - a, 0.0, INK);
        }
        // Ce qui dépasse de la feuille est caché.
        c.rect(0.0, top, w, paper_y - top, 0.0, theme::LACQUER);
        c.rect(0.0, paper_end, w, h - paper_end, 0.0, theme::LACQUER);

        let x0 = ((w - key_w * keys::white_count(self.range) as f32) / 2.0).round();
        self.draw_keyboard(c, down, now, (x0, h - key_h, key_w, key_h, s), settings);
        if !self.draw_countdown(c, (play_x, paper_y - 16.0 * s, 130.0 * s)) {
            self.draw_verdict(c, now, (play_x, top + 52.0 * s, s));
            self.draw_error_bar(c, now, (play_x, top + 114.0 * s, s));
            self.draw_combo(c, (play_x + 280.0 * s, top + 92.0 * s, 84.0 * s));
            self.draw_ghost(c, now, (play_x - 230.0 * s, top + 52.0 * s, s));
        }
        self.draw_header(c, now, (w, top, s), settings, connected);
    }

    fn draw_bars(&self, c: &mut Canvas, page: &Page, used: &[usize], w: f32) {
        let sp = page.sp;
        let (Some(&a), Some(&b)) = (used.first(), used.last()) else { return };
        let (y0, y1) = (page.y(a, 4), page.y(b, -4));
        let from = self.score.bars.partition_point(|b| page.x(b.time) < 0.0);
        for bar in &self.score.bars[from..] {
            // La barre passe juste avant la première note, comme sur le papier.
            let x = page.x(bar.time) - if bar.wide { 2.4 } else { 1.3 } * sp;
            if x > w {
                break;
            }
            c.rect(x, y0, (0.14 * sp).max(1.0), y1 - y0, 0.0, INK.alpha(0.75));
            if bar.new_meter {
                used.iter().for_each(|&i| draw_meter(c, page, i, x - 1.2 * sp, bar.meter));
            }
        }
    }

    /// Traînées de couleur : la durée à tenir, dans la couleur de la main.
    fn draw_trails(&mut self, c: &mut Canvas, page: &Page, w: f32) {
        let notes = &self.compiled.notes;
        while self.first < notes.len() && page.x(notes[self.first].end) < 0.0 {
            self.first += 1;
        }
        let sp = page.sp;
        for staff in [TREBLE, BASS] {
            let chords = &self.score.staves[staff].chords;
            // Une note longue peut avoir commencé bien avant le bord de l'écran.
            let from = chords.partition_point(|ch| ch.heads[0].note < self.first && page.x(ch.time) < 0.0);
            let visible = chords[from..].iter().take_while(|ch| page.x(ch.time) < w).filter(|ch| !ch.heads[0].tied);
            for (h, value) in visible.flat_map(|ch| ch.heads.iter().map(|h| (h, ch.value))) {
                let n = &notes[h.note];
                if !is_hold(n) {
                    continue;
                }
                let color = theme::hand(n.hand);
                let state = self.judge.state(h.note);
                let color = match state {
                    NoteState::Missed | NoteState::HoldDropped => RULE.alpha(0.3),
                    NoteState::Holding | NoteState::HoldDone => color,
                    _ => color.alpha(0.6),
                };
                let (x0, x1, y) = (page.x(n.start) + (half_head(value) - 0.1) * sp, page.x(n.end), page.y(staff, h.position));
                c.rect(x0, y - 0.3 * sp, x1 - x0, 0.6 * sp, 0.3 * sp, color);
            }
        }
    }

    fn draw_staff(&self, c: &mut Canvas, page: &Page, i: usize, w: f32, names: bool) {
        let staff = &self.score.staves[i];
        let sp = page.sp;
        let margin = 4.0 * sp;
        let line = (STEM * sp).max(1.0);
        let from = staff.chords.partition_point(|ch| page.x(ch.time) < -margin);
        let visible = staff.chords[from..].iter().take_while(|ch| page.x(ch.time) < w + margin);
        for chord in visible {
            self.draw_chord(c, page, i, chord, names);
        }
        // Ligatures
        let from = staff.beams.partition_point(|b| page.x(staff.chords[b.last].time) < -margin);
        for b in staff.beams[from..].iter().take_while(|b| page.x(staff.chords[b.first].time) < w + margin) {
            let group = &staff.chords[b.first..=b.last];
            let up = group[0].up;
            let y = page.y(i, group[0].tip);
            for level in 3..=group.iter().map(|ch| ch.value.kind).max().unwrap() {
                let y = y + (level - 3) as f32 * 0.75 * sp * if up { 1.0 } else { -1.0 } - if up { 0.0 } else { 0.5 * sp };
                let mut k = 0;
                while k < group.len() {
                    let run = group[k..].iter().take_while(|ch| ch.value.kind >= level).count();
                    if run == 0 {
                        k += 1;
                        continue;
                    }
                    let (mut x0, mut x1) = (stem_x(page, &group[k]), stem_x(page, &group[k + run - 1]) + line);
                    if run == 1 {
                        // Double croche isolée : un petit bout de ligature vers sa voisine.
                        if k == 0 { x1 += sp } else { x0 -= sp }
                    }
                    c.rect(x0, y, x1 - x0, 0.5 * sp, 0.0, INK);
                    k += run;
                }
            }
        }
        self.draw_rests(c, page, i, staff, w);
        for t in staff.tuplets.iter().skip_while(|t| page.x(t.to) < 0.0).take_while(|t| page.x(t.from) < w) {
            let x = (page.x(t.from) + page.x(t.to)) / 2.0;
            page.sign(c, x - 0.6 * sp, page.y(i, t.position), INK, if t.count == 6 { '\u{E886}' } else { '\u{E883}' });
        }
    }

    fn draw_chord(&self, c: &mut Canvas, page: &Page, i: usize, chord: &Chord, names: bool) {
        let sp = page.sp;
        let half = half_head(chord.value) * sp;
        let line = (STEM * sp).max(1.0);
        let x = page.x(chord.time);
        // Lignes supplémentaires
        let ledger = |c: &mut Canvas, p: i8| c.rect(x - half - 0.4 * sp, page.y(i, p) - 0.07 * sp, 2.0 * half + 0.8 * sp, (0.14 * sp).max(1.0), 0.0, INK.alpha(0.8));
        (6..=chord.high()).step_by(2).for_each(|p| ledger(c, p));
        (chord.low()..=-6).filter(|p| p % 2 == 0).for_each(|p| ledger(c, p));

        if chord.value.kind > 0 {
            let sx = stem_x(page, chord);
            let (a, b) = (page.y(i, if chord.up { chord.low() } else { chord.high() }), page.y(i, chord.tip));
            c.rect(sx, a.min(b), line, (a - b).abs(), 0.0, INK);
            if chord.value.kind >= 3 && !chord.beamed {
                let flag = 0xE240 + (chord.value.kind as u32 - 3) * 2 + !chord.up as u32;
                page.sign(c, sx, b, INK, char::from_u32(flag).unwrap());
            }
        }
        for h in &chord.heads {
            let color = match self.judge.state(h.note) {
                NoteState::Waiting => INK,
                NoteState::Missed => MISSED,
                _ => PLAYED,
            };
            let side = if chord.up { 1.0 } else { -1.0 };
            let hx = page.x(h.time) - half + if h.shifted { side * (2.0 * half - line) } else { 0.0 };
            let y = page.y(i, h.position);
            page.sign(c, hx, y, color, HEADS[chord.value.kind.min(2) as usize]);
            if let Some(a) = h.accidental {
                let width = if a == -2 { 1.65 } else { 1.0 };
                let shifted = if chord.heads.iter().any(|h| h.shifted) && !chord.up { 2.0 * half } else { 0.0 };
                page.sign(c, x - half - shifted - (width + 0.2 + 1.1 * h.column as f32) * sp, y, color, accidental(a));
            }
            if chord.value.dotted {
                // Le point se met dans l'interligne au-dessus si la note est sur une ligne.
                let dy = if h.position % 2 == 0 { 0.5 * sp } else { 0.0 };
                page.sign(c, x + half + 0.4 * sp, y - dy, color, DOT);
            }
            if let Some(to) = h.tie_to {
                draw_tie(c, page, (x + half, page.x(to) - half, y), !chord.up, color);
            }
        }
        if chord.octave != 0 && !chord.heads[0].tied {
            let sign = OCTAVES[(chord.octave + 2) as usize];
            let gap = if names { 2 } else { 0 };
            let p = gap * chord.octave.signum() + if chord.octave > 0 { chord.high().max(if chord.up { chord.tip } else { 4 }) + 2 } else { chord.low().min(if chord.up { -4 } else { chord.tip }) - 5 };
            page.sign(c, x - 1.2 * sp, page.y(i, p), INK.alpha(0.75), sign);
        }
        if names && !chord.heads[0].tied {
            // Du côté opposé à la hampe, la seule place toujours libre.
            let text = chord.heads.iter().map(|h| h.spelling.name()).collect::<Vec<_>>().join(" ");
            let y = if chord.up { page.y(i, chord.low()) + 1.45 * sp } else { page.y(i, chord.high()) - 0.85 * sp };
            let size = (0.8 * sp).min(24.0 * c.height / 1080.0);
            let width = c.measure(Face::Medium, size, &text) + 0.3 * sp;
            c.rect(x - width / 2.0, y - 0.8 * size, width, size, 0.2 * sp, PAPER.alpha(0.85));
            c.text(x, y, size, Face::Medium, Align::Center, INK.alpha(0.75), &text);
        }
    }

    fn draw_rests(&self, c: &mut Canvas, page: &Page, i: usize, staff: &Staff, w: f32) {
        let sp = page.sp;
        let from = staff.rests.partition_point(|r| page.x(r.time) < -16.0 * sp);
        for r in staff.rests[from..].iter().take_while(|r| page.x(r.time) < w) {
            let kind = r.value.kind as usize;
            // La pause pend sous la quatrième ligne, la demi-pause est posée sur celle du milieu.
            let y = page.y(i, if kind == 0 { 2 } else { 0 });
            let x = page.x(r.time) - 0.5 * sp;
            page.sign(c, x, y, INK.alpha(0.7), RESTS[kind]);
            if r.value.dotted {
                page.sign(c, x + 1.5 * sp, page.y(i, 1), INK.alpha(0.7), DOT);
            }
        }
    }

    /// Éclat sur les notes jouées, et petite tête rouge à la hauteur d'une fausse note.
    fn draw_hits(&self, c: &mut Canvas, page: &Page, used: &[usize]) {
        let sp = page.sp;
        for (p, &(t, color)) in self.flashes.iter().enumerate() {
            let k = 1.0 - (page.now - t).max(0) as f32 / 260_000.0;
            if k <= 0.0 {
                continue;
            }
            let written = used.iter().find_map(|&i| {
                let chords = &self.score.staves[i].chords;
                let at = chords.partition_point(|ch| ch.time < page.now - 1_000_000);
                let near = chords[at..].iter().take_while(|ch| ch.time < page.now + 200_000).flat_map(|ch| &ch.heads);
                let pitch = |n: usize| self.compiled.notes[n].pitch as usize;
                near.filter(|h| !h.tied && pitch(h.note) == p).last().map(|h| page.y(i, h.position))
            });
            if color == theme::ALERT {
                let i = if used.len() == 1 { used[0] } else if p >= 60 { TREBLE } else { BASS };
                let played = Spelling::new(p as u8, self.score.fifths);
                let (x, y) = (page.play_x - HEAD * sp / 2.0, page.y(i, played.position(i)));
                page.sign(c, x, y, MISSED.alpha(k * 1.5), HEADS[2]);
                if played.alter != key_alter(played.step, self.score.fifths) {
                    page.sign(c, x - 1.2 * sp, y, MISSED.alpha(k * 1.5), accidental(played.alter));
                }
            } else if let Some(y) = written {
                let r = (1.0 + 0.8 * (1.0 - k)) * sp;
                c.shape(page.play_x - r, y - r, 2.0 * r, 2.0 * r, r, 0.8 * sp, PLAYED.alpha(k * 0.45), PLAYED.alpha(k * 0.45));
            }
        }
    }
}

fn stem_x(page: &Page, chord: &Chord) -> f32 {
    let half = half_head(chord.value) * page.sp;
    page.x(chord.time) + if chord.up { half - (STEM * page.sp).max(1.0) } else { -half }
}

/// Chiffrage centré sur `x`.
fn draw_meter(c: &mut Canvas, page: &Page, staff: usize, x: f32, (beats, unit): (u8, u8)) {
    for (n, position) in [(beats, 2), (unit, -2)] {
        let digits: Vec<char> = if n >= 10 { vec![digit(n / 10 % 10), digit(n % 10)] } else { vec![digit(n)] };
        let width: f32 = digits.iter().map(|&d| c.music_width(page.sp * 4.0, d)).sum();
        let mut x = x - width / 2.0;
        for d in digits {
            page.sign(c, x, page.y(staff, position), INK, d);
            x += c.music_width(page.sp * 4.0, d);
        }
    }
}

/// Liaison de durée, faite de petits segments le long d'un arc.
fn draw_tie(c: &mut Canvas, page: &Page, (x0, x1, y): (f32, f32, f32), above: bool, color: Color) {
    let (sp, side) = (page.sp, if above { -1.0 } else { 1.0 });
    let steps = ((x1 - x0) / 5.0).clamp(6.0, 60.0) as usize;
    let height = ((x1 - x0) * 0.12).clamp(0.4 * sp, 1.1 * sp);
    let step = (x1 - x0) / steps as f32;
    for k in 0..steps {
        let u = (k as f32 + 0.5) / steps as f32 * 2.0 - 1.0;
        let bow = 1.0 - u * u;
        let thick = (0.08 + 0.14 * bow) * sp;
        c.rect(x0 + k as f32 * step, y + side * (0.6 * sp + height * bow) - thick / 2.0, step + 1.0, thick, 0.0, color);
    }
}
