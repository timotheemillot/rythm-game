//! Une partie en cours : relie l'horloge du son, les frappes et le jugement.
//!
//! [`Play::update`] fait avancer le jeu ; [`Play::draw`] ne fait que montrer l'état. Le mode
//! partition ([`partition`]) est une autre fonction de dessin sur le même état.

mod partition;

use crate::{
    audio::{Audio, Command},
    clock::now_ns,
    gfx::{Align, Canvas, Color, Face},
    midi_in::Stamped,
    sim::Sim,
    store::{Settings, View},
    theme,
    ui::{Action, Style, Ui},
};
use rythm_core::{
    judge::{Feedback, Judge, NoteState, Tier},
    keys,
    notation::Score,
    replay::{pack, PAUSE},
    song::{Compiled, Song, Sound, Voice},
    sync::SyncClock,
    Us,
};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc,
};

/// Temps laissé avant le début du morceau.
const LEAD: Us = 2_000_000;
/// Les notes ne sont déclarées ratées qu'avec ce retard, au cas où une frappe serait encore en route.
const SAFETY: Us = 20_000;
/// Silence après la dernière note, avant les résultats.
const TAIL: Us = 1_200_000;
/// Décompte avant la reprise : le morceau recule d'autant, pour revoir les notes arriver.
const COUNTDOWN: Us = 3_000_000;
const RECENT: usize = 40;

pub struct Play {
    pub song: Arc<Song>,
    pub chart: usize,
    pub compiled: Compiled,
    pub judge: Judge,
    pub events: Vec<(Us, u8, u8)>,
    pub sim: Option<Sim>,
    pub failed: bool,
    pause: Pause,
    /// Où le morceau reprend après une pause. Avant, c'est le décompte.
    resume_at: Us,
    id: u32,
    origin_us: Option<f64>,
    now: Us,
    first: usize,
    range: (u8, u8),
    geometry: Vec<(f32, f32)>,
    /// Dernier effet par touche : (heure, couleur).
    flashes: [(Us, Color); 128],
    verdict: Option<(Us, Tier, Us)>,
    ghost_at: Us,
    recent: [(Us, Us); RECENT],
    recent_at: usize,
    score: Score,
    /// Taille pour laquelle les signes de musique sont prêts.
    music_size: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Pause {
    Off,
    /// Demandée ; faite à la prochaine image, une fois jugées les frappes déjà reçues.
    Asked,
    On,
}

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Accompagnement restant à partir de `from`. Les nappes en cours sont relancées, les autres sons s'éteignent.
fn sounds_from(sounds: &[Sound], from: Us) -> Vec<Sound> {
    sounds
        .iter()
        .filter(|s| s.start >= from || (s.voice == Voice::Pad && s.end > from))
        .map(|s| Sound { start: s.start.max(from), ..*s })
        .collect()
}

impl Play {
    pub fn start(song: Arc<Song>, chart: usize, audio: &Audio, sim: Option<Sim>) -> Play {
        let id = NEXT_ID.fetch_add(1, Relaxed);
        let compiled = song.compile(chart);
        let judge = Judge::new(&compiled);
        let sounds = Arc::new(compiled.backing.clone());
        audio.shared.commands.force_push(Command::Play { id, sounds, lead: LEAD });
        let (lo, hi) = song.charts[chart].range();
        let range = keys::display_range(lo, hi);
        Play {
            geometry: (0..128u8).map(|p| if (range.0..=range.1).contains(&p) { keys::geometry(p, range) } else { (0.0, 0.0) }).collect(),
            events: Vec::with_capacity(compiled.notes.len() * 3),
            score: Score::new(&song, chart),
            music_size: 0.0,
            song,
            chart,
            compiled,
            judge,
            sim,
            failed: false,
            pause: Pause::Off,
            resume_at: Us::MIN,
            id,
            origin_us: None,
            now: -LEAD,
            first: 0,
            range,
            flashes: [(Us::MIN / 2, theme::IVORY); 128],
            verdict: None,
            ghost_at: Us::MIN / 2,
            recent: [(Us::MIN / 2, 0); RECENT],
            recent_at: 0,
        }
    }

    pub fn paused(&self) -> bool {
        self.pause != Pause::Off
    }

    /// Heure du morceau, et vrai si elle avance vers la fin (ni pause, ni décompte).
    pub fn position(&self) -> (Us, bool) {
        (self.now, !self.paused() && self.origin_us.is_some() && self.now >= self.resume_at)
    }

    pub fn ask_pause(&mut self) {
        if !self.paused() && !self.over() {
            self.pause = Pause::Asked;
        }
    }

    fn do_pause(&mut self, audio: &Audio, t: Us) {
        self.pause = Pause::On;
        audio.shared.commands.force_push(Command::Stop);
        self.judge.pause(t);
        self.judge.feedback.clear();
        self.events.push((t, PAUSE, 0));
        // Une pause pendant le décompte ne fait pas reculer le point de reprise.
        self.resume_at = self.resume_at.max(self.now);
        self.origin_us = None;
        if let Some(sim) = &self.sim {
            sim.origin_ns.store(i64::MAX, Relaxed);
        }
    }

    pub fn resume(&mut self, audio: &Audio) {
        match self.pause {
            Pause::Off => return,
            Pause::Asked => {
                self.pause = Pause::Off;
                return;
            }
            Pause::On => self.pause = Pause::Off,
        }
        self.id = NEXT_ID.fetch_add(1, Relaxed);
        let sounds = Arc::new(sounds_from(&self.compiled.backing, self.resume_at));
        audio.shared.commands.force_push(Command::Play { id: self.id, sounds, lead: COUNTDOWN - self.resume_at });
        // Le temps recule : les notes déjà passées redeviennent visibles et les effets en cours s'effacent.
        self.first = 0;
        self.flashes = [(Us::MIN / 2, theme::IVORY); 128];
        self.verdict = None;
        self.ghost_at = Us::MIN / 2;
        self.recent = [(Us::MIN / 2, 0); RECENT];
    }

    /// Traite les frappes reçues depuis la dernière image, puis fait avancer le temps.
    pub fn update(&mut self, audio: &Audio, clock: &SyncClock, inputs: &[Stamped], settings: &Settings) {
        while let Some((id, origin)) = audio.shared.started.pop() {
            if id == self.id {
                self.origin_us = Some(origin);
            }
        }
        let Some(origin) = self.origin_us else { return };
        let origin = origin.round() as Us;
        let host = now_ns();
        let Some(media) = clock.media_at(host) else { return };
        self.now = media - origin;
        // Le piano simulé joue exactement sur le son : le décalage du joueur ne le concerne pas.
        let offset = if self.sim.is_some() { 0 } else { settings.input_offset_ms as Us * 1000 };
        if let Some(sim) = &self.sim {
            sim.origin_ns.store(host - self.now * 1000, Relaxed);
        }
        if self.failed {
            self.pause = Pause::Off;
            return;
        }
        for i in inputs {
            if let Some(m) = clock.media_at(i.at_ns) {
                let t = m - origin - offset;
                self.judge.event(t, i.event);
                self.events.push(pack(t, i.event));
            }
        }
        self.judge.advance(self.now - offset - SAFETY);
        for k in 0..self.judge.feedback.len() {
            self.react(self.judge.feedback[k]);
        }
        self.judge.feedback.clear();
        if settings.health_bar && self.judge.health() <= 0.0 {
            self.failed = true;
        }
        if self.pause == Pause::Asked && !self.failed {
            self.do_pause(audio, self.now - offset - SAFETY);
        }
    }

    fn react(&mut self, f: Feedback) {
        match f {
            Feedback::Hit { note, tier, error } => {
                self.verdict = Some((self.now, tier, error));
                self.flashes[self.compiled.notes[note].pitch as usize] = (self.now, theme::tier(tier));
                self.recent[self.recent_at] = (self.now, error);
                self.recent_at = (self.recent_at + 1) % RECENT;
            }
            Feedback::Miss { .. } => self.verdict = Some((self.now, Tier::Miss, 0)),
            Feedback::Ghost { pitch } => {
                self.flashes[pitch as usize] = (self.now, theme::ALERT);
                self.ghost_at = self.now;
            }
            Feedback::HoldDone { .. } | Feedback::HoldDropped { .. } => {}
        }
    }

    pub fn over(&self) -> bool {
        self.failed || (self.judge.finished() && self.now > self.compiled.end + TAIL)
    }

    pub fn draw(&mut self, c: &mut Canvas, down: &[bool; 128], settings: &Settings, connected: bool) {
        if settings.view == View::Partition {
            return self.draw_partition(c, down, settings, connected);
        }
        let s = c.height / 1080.0;
        let (w, h) = (c.width, c.height);
        let now = self.now + settings.visual_offset_ms as Us * 1000;
        let window = settings.scroll_ms as Us * 1000;

        let whites = keys::white_count(self.range) as f32;
        let key_w = (w / whites).min(96.0 * s);
        let field_w = key_w * whites;
        let x0 = ((w - field_w) / 2.0).round();
        let key_h = (key_w * 5.2).clamp(110.0 * s, 210.0 * s);
        let top = 92.0 * s;
        let hit_y = h - key_h;
        let speed = (hit_y - top) / window as f32;
        let y_of = |t: Us| hit_y - (t - now) as f32 * speed;

        // Fond : couloirs des touches noires, puis séparations d'octave.
        c.rect(x0, top, field_w, hit_y - top, 0.0, theme::PANEL);
        for p in self.range.0..=self.range.1 {
            let (kx, kw) = self.geometry[p as usize];
            let (x, lane) = (x0 + kx * key_w, kw * key_w);
            if keys::is_black(p) {
                c.rect(x, top, lane, hit_y - top, 0.0, theme::LACQUER.alpha(0.55));
            } else if p % 12 == 0 || p % 12 == 5 {
                c.rect(x.round(), top, 1.0, hit_y - top, 0.0, if p % 12 == 0 { theme::MUTED.alpha(0.45) } else { theme::LINE });
            }
            if down[p as usize] {
                c.shape(x, hit_y - 260.0 * s, lane, 260.0 * s, 0.0, 1.0, theme::IVORY.alpha(0.0), theme::IVORY.alpha(0.13));
            }
        }
        let at = self.compiled.beats.partition_point(|b| b.time < now);
        for b in self.compiled.beats[at..].iter().take_while(|b| b.time < now + window) {
            c.rect(x0, y_of(b.time).round(), field_w, 1.0, 0.0, theme::MUTED.alpha(if b.downbeat { 0.38 } else { 0.12 }));
        }

        // Notes : blanches d'abord, noires par-dessus.
        while self.first < self.compiled.notes.len() && self.compiled.notes[self.first].end < now - 500_000 {
            self.first += 1;
        }
        for black in [false, true] {
            for i in self.first..self.compiled.notes.len() {
                let n = self.compiled.notes[i];
                if n.start > now + window {
                    break;
                }
                if keys::is_black(n.pitch) != black {
                    continue;
                }
                let state = self.judge.state(i);
                let holding = state == NoteState::Holding || state == NoteState::HoldDone;
                if state == NoteState::Hit || (holding && n.end <= now) {
                    continue;
                }
                let (kx, kw) = self.geometry[n.pitch as usize];
                let gap = if black { 0.0 } else { (key_w * 0.05).max(1.0) };
                let (x, lane) = (x0 + kx * key_w + gap, kw * key_w - 2.0 * gap);
                // Pendant le décompte, une tenue déjà acquise redescend avec le reste.
                let bottom = if holding && self.now >= self.resume_at { hit_y } else { y_of(n.start) };
                let y = y_of(n.end).min(bottom - 10.0 * s).max(top);
                if bottom <= top {
                    continue;
                }
                let bottom = bottom.min(hit_y);
                let mut color = theme::hand(n.hand);
                if black {
                    color = color.mix(theme::LACQUER, 0.30);
                }
                match state {
                    NoteState::Missed | NoteState::HoldDropped => color = color.mix(theme::PANEL, 0.72),
                    NoteState::Holding | NoteState::HoldDone => color = color.mix(theme::IVORY, 0.35),
                    _ => {}
                }
                let r = (key_w * 0.16).min(7.0 * s);
                c.rect(x - 1.0, y - 1.0, lane + 2.0, bottom - y + 2.0, r + 1.0, theme::LACQUER.alpha(0.8));
                c.shape(x, y, lane, bottom - y, r, 1.0, color.mix(theme::LACQUER, 0.22), color);
                // Une attaque claire en bas : c'est elle qu'on aligne sur le feutre.
                if state == NoteState::Waiting {
                    c.rect(x + r * 0.5, bottom - 4.0 * s, lane - r, 3.0 * s, 1.5 * s, theme::IVORY.alpha(0.85));
                    if settings.note_names && lane > 22.0 * s && bottom - y > 26.0 * s {
                        let name = keys::name(n.pitch);
                        c.text(x + lane / 2.0, bottom - 11.0 * s, 16.0 * s, Face::Bold, Align::Center, theme::EBONY, name.trim_end_matches(char::is_numeric));
                    }
                }
            }
        }

        self.draw_keyboard(c, down, now, (x0, hit_y, key_w, key_h, s), settings);
        let (x, y) = (w / 2.0, top + (hit_y - top) * 0.34);
        if !self.draw_countdown(c, (x, y + 60.0 * s, 200.0 * s)) {
            self.draw_combo(c, (x, y, 92.0 * s));
            self.draw_verdict(c, now, (x, y + 52.0 * s, s));
            self.draw_error_bar(c, now, (x, y + 106.0 * s, s));
            self.draw_ghost(c, now, (x, y + 146.0 * s, s));
        }
        self.draw_header(c, now, (w, top, s), settings, connected);
    }

    /// Boutons montrés quand on bouge la souris.
    pub fn draw_buttons(&self, c: &mut Canvas, ui: &mut Ui) {
        let s = c.height / 1080.0;
        let (h, y) = (54.0 * s, 108.0 * s);
        let w = Ui::width(c, h, "Pause");
        ui.button(c, [c.width - 32.0 * s - w, y, w, h], "Pause", Style::Normal, Action::Pause);
    }

    pub fn draw_pause(&self, c: &mut Canvas, ui: &mut Ui) {
        let s = c.height / 1080.0;
        c.rect(0.0, 0.0, c.width, c.height, 0.0, theme::LACQUER.alpha(0.78));
        c.text(c.width / 2.0, 360.0 * s, 72.0 * s, Face::Bold, Align::Center, theme::IVORY, "Pause");
        let (w, h) = (420.0 * s, 76.0 * s);
        let mut y = 430.0 * s;
        for (label, style, action) in [
            ("Reprendre", Style::Main, Action::Resume),
            ("Recommencer", Style::Normal, Action::Restart),
            ("Quitter le morceau", Style::Normal, Action::Back),
        ] {
            ui.button(c, [(c.width - w) / 2.0, y, w, h], label, style, action);
            y += h + 18.0 * s;
        }
    }

    fn draw_keyboard(&self, c: &mut Canvas, down: &[bool; 128], now: Us, (x0, y, key_w, key_h, s): (f32, f32, f32, f32, f32), settings: &Settings) {
        let glow = |p: u8| {
            let (t, color) = self.flashes[p as usize];
            (1.0 - (now - t).max(0) as f32 / 260_000.0, color)
        };
        for black in [false, true] {
            for p in (self.range.0..=self.range.1).filter(|&p| keys::is_black(p) == black) {
                let (kx, kw) = self.geometry[p as usize];
                let (x, lane) = (x0 + kx * key_w, kw * key_w);
                let len = if black { key_h * 0.62 } else { key_h };
                let (k, color) = glow(p);
                let mut base = if black { theme::EBONY } else { theme::IVORY };
                if down[p as usize] {
                    base = base.mix(if k > 0.0 { color } else { theme::BRASS }, if black { 0.75 } else { 0.55 });
                }
                let shade = if black { base.mix(theme::IVORY, 0.12) } else { base.mix(theme::LACQUER, 0.10) };
                c.rect(x, y, lane, len + 1.0, 0.0, theme::LACQUER);
                c.shape(x + 0.5, y, lane - 1.0, len, 3.0 * s, 1.0, base, shade);
                if !black && (p % 12 == 0 || p == self.range.0) && key_w > 20.0 * s {
                    c.text(x + lane / 2.0, y + key_h - 12.0 * s, (key_w * 0.36).min(17.0 * s), Face::Medium, Align::Center, theme::EBONY.alpha(0.7), &keys::name(p));
                } else if !black && settings.note_names && key_w > 44.0 * s {
                    let name = keys::name(p);
                    c.text(x + lane / 2.0, y + key_h - 12.0 * s, 15.0 * s, Face::Medium, Align::Center, theme::EBONY.alpha(0.45), name.trim_end_matches(char::is_numeric));
                }
            }
        }
        // Le feutre rouge : la ligne à viser.
        c.rect(x0, y - 4.0 * s, key_w * keys::white_count(self.range) as f32, 7.0 * s, 0.0, theme::FELT);
        for p in self.range.0..=self.range.1 {
            let (k, color) = glow(p);
            if k > 0.0 {
                let (kx, kw) = self.geometry[p as usize];
                let (x, lane) = (x0 + kx * key_w, kw * key_w);
                c.shape(x, y - 14.0 * s, lane, 26.0 * s, 12.0 * s, 22.0 * s, color.alpha(k * 0.9), color.alpha(k * 0.9));
            }
        }
    }

    /// Décompte avant une reprise. Renvoie faux s'il n'y en a pas.
    fn draw_countdown(&self, c: &mut Canvas, (x, y, size): (f32, f32, f32)) -> bool {
        let counting = !self.paused() && self.origin_us.is_some() && self.now < self.resume_at;
        if counting {
            let seconds = ((self.resume_at - self.now + 999_999) / 1_000_000).min(COUNTDOWN / 1_000_000);
            c.text(x, y, size, Face::Bold, Align::Center, theme::BRASS, &seconds.to_string());
        }
        counting
    }

    fn draw_combo(&self, c: &mut Canvas, (x, y, size): (f32, f32, f32)) {
        let combo = self.judge.totals.combo;
        if combo >= 5 {
            c.text(x, y, size, Face::Bold, Align::Center, theme::IVORY.alpha(0.55), &combo.to_string());
        }
    }

    fn draw_verdict(&self, c: &mut Canvas, now: Us, (x, y, s): (f32, f32, f32)) {
        let Some((t, tier, error)) = self.verdict else { return };
        let k = 1.0 - (now - t).max(0) as f32 / 700_000.0;
        if k > 0.0 {
            c.text(x, y, 36.0 * s, Face::Bold, Align::Center, theme::tier(tier).alpha(k * 2.0), tier.label());
            if tier != Tier::Exact && tier != Tier::Miss {
                let side = if error < 0 { "en avance" } else { "en retard" };
                c.text(x, y + 30.0 * s, 21.0 * s, Face::Medium, Align::Center, theme::IVORY.alpha(k * 1.4), side);
            }
        }
    }

    fn draw_ghost(&self, c: &mut Canvas, now: Us, (x, y, s): (f32, f32, f32)) {
        let k = 1.0 - (now - self.ghost_at).max(0) as f32 / 500_000.0;
        if k > 0.0 {
            c.text(x, y, 22.0 * s, Face::Medium, Align::Center, theme::ALERT.alpha(k * 1.6), "fausse note");
        }
    }

    /// Barre d'erreur : à gauche en avance, à droite en retard.
    fn draw_error_bar(&self, c: &mut Canvas, now: Us, (x, y, s): (f32, f32, f32)) {
        let half = 150.0 * s;
        c.rect(x - half, y, half * 2.0, 2.0 * s, 0.0, theme::MUTED.alpha(0.35));
        c.rect(x - 1.0 * s, y - 7.0 * s, 2.0 * s, 16.0 * s, 0.0, theme::IVORY.alpha(0.7));
        for &(t, error) in &self.recent {
            let k = 1.0 - (now - t).max(0) as f32 / 4_000_000.0;
            if k > 0.0 {
                let dx = error as f32 / 120_000.0 * half;
                c.rect(x + dx - 1.5 * s, y - 5.0 * s, 3.0 * s, 12.0 * s, 1.0 * s, theme::tier(Tier::of(error)).alpha(k * 0.8));
            }
        }
    }

    fn draw_header(&self, c: &mut Canvas, now: Us, (w, top, s): (f32, f32, f32), settings: &Settings, connected: bool) {
        c.rect(0.0, 0.0, w, top, 0.0, theme::LACQUER);
        let progress = (now as f32 / self.compiled.end.max(1) as f32).clamp(0.0, 1.0);
        c.rect(0.0, top - 3.0 * s, w, 3.0 * s, 0.0, theme::LINE);
        c.rect(0.0, top - 3.0 * s, w * progress, 3.0 * s, 0.0, theme::BRASS);
        c.text(32.0 * s, 42.0 * s, 28.0 * s, Face::Bold, Align::Left, theme::IVORY, &self.song.title);
        let level = &self.song.charts[self.chart].name;
        if self.sim.is_some() {
            c.text(32.0 * s, 70.0 * s, 20.0 * s, Face::Medium, Align::Left, theme::BRASS, &format!("{level}, démonstration"));
        } else if !connected {
            c.text(32.0 * s, 70.0 * s, 20.0 * s, Face::Medium, Align::Left, theme::ALERT, &format!("{level}, piano débranché"));
        } else {
            c.text(32.0 * s, 70.0 * s, 20.0 * s, Face::Medium, Align::Left, theme::MUTED, level);
        }
        c.number(w - 32.0 * s, 54.0 * s, 48.0 * s, Face::Bold, Align::Right, theme::IVORY, &thousands(self.judge.score()));
        c.number(w - 290.0 * s, 54.0 * s, 28.0 * s, Face::Medium, Align::Right, theme::MUTED, &percent(self.judge.accuracy()));
        if settings.health_bar {
            let (bw, x) = (320.0 * s, w / 2.0 - 160.0 * s);
            let k = self.judge.health();
            c.rect(x, 40.0 * s, bw, 10.0 * s, 5.0 * s, theme::LINE);
            c.rect(x, 40.0 * s, bw * k, 10.0 * s, 5.0 * s, if k < 0.3 { theme::ALERT } else { theme::IVORY });
        }
    }
}

pub fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(d);
    }
    out
}

pub fn percent(k: f64) -> String {
    // Tronqué : 99,999 % ne doit pas s'afficher 100 %.
    format!("{:.2} %", (k * 10_000.0).floor() / 100.0).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backing_resumes_where_it_stopped() {
        let sound = |start, end, voice| Sound { start, end, pitch: 60, velocity: 80, voice };
        let all = [sound(0, 50, Voice::Pad), sound(0, 200, Voice::Pad), sound(90, 200, Voice::Bass), sound(100, 200, Voice::Drums)];
        let left: Vec<_> = sounds_from(&all, 100).iter().map(|s| (s.start, s.voice)).collect();
        assert_eq!(left, [(100, Voice::Pad), (100, Voice::Drums)]);
    }
}
