//! Écrans autour de la partie : choix du morceau, résultats, réglages. Dessin seulement.

use crate::{
    gfx::{Align, Canvas, Color, Face},
    play::{percent, thousands},
    stats::Summary,
    store::{Record, Settings, Store},
    theme,
};
use rythm_core::{
    judge::{grade, Tier, WINDOWS},
    keys,
    song::Song,
    Us,
};
use std::sync::Arc;

/// Zone cliquable de l'écran, avec l'action associée.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Song(usize),
    Chart(usize),
    Option(usize, i32),
}

pub type Hits = Vec<([f32; 4], Hit)>;

pub struct Status {
    pub piano: Option<String>,
    pub midi_error: Option<String>,
    pub message: Option<(String, bool)>,
}

fn title(c: &mut Canvas, text: &str) {
    let s = c.height / 1080.0;
    c.text(72.0 * s, 98.0 * s, 52.0 * s, Face::Bold, Align::Left, theme::IVORY, text);
    // Un filet de feutre, comme sous le couvercle du clavier.
    c.rect(0.0, 130.0 * s, c.width, 5.0 * s, 0.0, theme::FELT);
}

fn footer(c: &mut Canvas, keys: &[(&str, &str)]) {
    let s = c.height / 1080.0;
    let (mut x, y) = (72.0 * s, c.height - 40.0 * s);
    for (key, action) in keys {
        let w = c.measure(Face::Bold, 19.0 * s, key) + 20.0 * s;
        c.rect(x, y - 22.0 * s, w, 30.0 * s, 5.0 * s, theme::PANEL_HI);
        c.text(x + 10.0 * s, y, 19.0 * s, Face::Bold, Align::Left, theme::IVORY, key);
        x += w + 10.0 * s;
        c.text(x, y, 19.0 * s, Face::Medium, Align::Left, theme::MUTED, action);
        x += c.measure(Face::Medium, 19.0 * s, action) + 34.0 * s;
    }
}

/// Coupe un texte trop long.
fn fit(c: &mut Canvas, face: Face, size: f32, text: &str, width: f32) -> String {
    if c.measure(face, size, text) <= width {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && c.measure(face, size, &out) + c.measure(face, size, "…") > width {
        out.pop();
    }
    out.trim_end().to_string() + "…"
}

/// Clavier miniature où l'étendue du niveau est allumée.
fn mini_keyboard(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, range: (u8, u8), lit: Color) {
    let whole = (keys::LOWEST, keys::HIGHEST);
    let unit = w / keys::white_count(whole) as f32;
    for black in [false, true] {
        for p in (whole.0..=whole.1).filter(|&p| keys::is_black(p) == black) {
            let (kx, kw) = keys::geometry(p, whole);
            let on = (range.0..=range.1).contains(&p);
            let color = match (black, on) {
                (false, true) => lit,
                (false, false) => theme::LINE,
                (true, true) => lit.mix(theme::LACQUER, 0.75),
                (true, false) => theme::PANEL,
            };
            let gap = if black { 0.0 } else { 1.0 };
            c.rect(x + kx * unit, y, kw * unit - gap, if black { h * 0.6 } else { h }, 0.0, color);
        }
    }
}

pub fn menu(c: &mut Canvas, hits: &mut Hits, songs: &[Arc<Song>], song: usize, chart: usize, store: &Store, status: &Status) {
    let s = c.height / 1080.0;
    title(c, "Rythm Game");
    let right = c.width - 72.0 * s;
    let (text, color) = match (&status.piano, &status.midi_error) {
        (Some(p), _) => (format!("Piano connecté : {p}"), theme::IVORY),
        (None, Some(e)) => (format!("Piano inaccessible : {e}"), theme::ALERT),
        (None, None) => ("Aucun piano détecté : branche-le en USB et allume-le".to_string(), theme::BRASS),
    };
    let text = fit(c, Face::Medium, 22.0 * s, &text, c.width * 0.6);
    c.text(right, 94.0 * s, 22.0 * s, Face::Medium, Align::Right, color, &text);

    // Morceaux
    let (x, w) = (72.0 * s, (c.width - 144.0 * s) * 0.34);
    let (y0, row) = (172.0 * s, 84.0 * s);
    let visible = (((c.height - y0 - 100.0 * s) / row) as usize).max(1);
    let from = song.saturating_sub(visible.saturating_sub(1));
    for (i, sg) in songs.iter().enumerate().skip(from).take(visible) {
        let y = y0 + (i - from) as f32 * row;
        if i == song {
            c.rect(x, y, w, row - 10.0 * s, 8.0 * s, theme::PANEL_HI);
        }
        let name = fit(c, Face::Bold, 27.0 * s, &sg.title, w - 48.0 * s);
        c.text(x + 24.0 * s, y + 34.0 * s, 27.0 * s, Face::Bold, Align::Left, if i == song { theme::IVORY } else { theme::MUTED }, &name);
        c.text(x + 24.0 * s, y + 60.0 * s, 18.0 * s, Face::Medium, Align::Left, theme::MUTED, &sg.composer);
        hits.push(([x, y, w, row - 10.0 * s], Hit::Song(i)));
    }

    // Niveaux du morceau choisi
    let Some(sg) = songs.get(song) else { return };
    let x = x + w + 56.0 * s;
    let w = right - x;
    let bpm = 60_000_000.0 / sg.tempos[0].us_per_quarter as f64;
    let end = sg.charts.iter().flat_map(|c| c.notes.last()).map(|n| sg.time_of(n.tick + n.len)).max().unwrap_or(0);
    let name = fit(c, Face::Bold, 44.0 * s, &sg.title, w);
    c.text(x, 214.0 * s, 44.0 * s, Face::Bold, Align::Left, theme::IVORY, &name);
    let info = format!("{}, {:.0} à la noire, {}:{:02}", sg.composer, bpm, end / 60_000_000, end / 1_000_000 % 60);
    c.text(x, 250.0 * s, 22.0 * s, Face::Medium, Align::Left, theme::MUTED, &info);
    let row = (124.0 * s).min((c.height - 390.0 * s) / sg.charts.len() as f32);
    let mine = store.settings.keyboard_range();
    for (i, ch) in sg.charts.iter().enumerate() {
        let y = 284.0 * s + i as f32 * row;
        let selected = i == chart;
        c.rect(x, y, w, row - 12.0 * s, 8.0 * s, if selected { theme::PANEL_HI } else { theme::PANEL });
        let (lo, hi) = ch.range();
        let too_wide = lo < mine.0 || hi > mine.1;
        let ink = if selected { theme::IVORY } else { theme::MUTED };
        c.text(x + 24.0 * s, y + 34.0 * s, 27.0 * s, Face::Bold, Align::Left, ink, &ch.name);
        let seconds = sg.time_of(ch.notes.last().map_or(0, |n| n.tick)).max(1_000_000) as f64 / 1e6;
        let speed = format!("{:.1}", ch.notes.len() as f64 / seconds).replace('.', ",");
        let mut detail = format!("{} notes, {speed} par seconde, de {} à {}", ch.notes.len(), keys::name(lo), keys::name(hi));
        if too_wide {
            detail += " : dépasse ton clavier";
        }
        c.text(x + 24.0 * s, y + 58.0 * s, 19.0 * s, Face::Medium, Align::Left, if too_wide { theme::ALERT } else { theme::MUTED }, &detail);
        mini_keyboard(c, x + 24.0 * s, y + 70.0 * s, w - 48.0 * s, row - 94.0 * s, (lo, hi), if selected { theme::BRASS } else { theme::MUTED });
        match store.best(&score_key(sg, i)) {
            Some(b) if !b.failed => {
                c.number(x + w - 24.0 * s, y + 34.0 * s, 30.0 * s, Face::Bold, Align::Right, ink, &thousands(b.score));
                let line = format!("{}, {}", grade(b.accuracy), percent(b.accuracy));
                c.text(x + w - 24.0 * s, y + 58.0 * s, 19.0 * s, Face::Medium, Align::Right, theme::MUTED, &line);
            }
            _ => c.text(x + w - 24.0 * s, y + 34.0 * s, 19.0 * s, Face::Medium, Align::Right, theme::MUTED, "pas encore joué"),
        }
        hits.push(([x, y, w, row - 12.0 * s], Hit::Chart(i)));
    }
    if let Some((m, error)) = &status.message {
        let color = if *error { theme::ALERT } else { theme::BRASS };
        c.text(right, c.height - 84.0 * s, 20.0 * s, Face::Medium, Align::Right, color, m);
    }
    footer(
        c,
        &[("Flèches", "choisir"), ("Entrée", "jouer"), ("D", "démonstration"), ("R", "réglages"), ("F11", "plein écran"), ("Échap", "quitter")],
    );
    c.text(right, c.height - 40.0 * s, 19.0 * s, Face::Medium, Align::Right, theme::MUTED, "Dépose un fichier MIDI ici pour l'ajouter");
}

/// Identifie un niveau dans la table des scores ; change si ses notes changent.
pub fn score_key(song: &Song, chart: usize) -> String {
    use std::cell::RefCell;
    use std::collections::HashMap;
    // Compiler un morceau à chaque image serait trop lent : on garde l'empreinte.
    thread_local!(static CACHE: RefCell<HashMap<(String, usize), String>> = RefCell::default());
    CACHE.with(|m| {
        m.borrow_mut()
            .entry((song.id.clone(), chart))
            .or_insert_with(|| format!("{}/{}/{:016x}/r{}", song.id, song.charts[chart].name, song.compile(chart).hash, rythm_core::replay::RULES))
            .clone()
    })
}

pub struct Results {
    pub song: Arc<Song>,
    pub chart: usize,
    pub record: Record,
    pub errors: Vec<Us>,
    pub best: bool,
    pub demo: bool,
    pub offset_ms: i32,
    pub offset_applied: bool,
}

impl Results {
    /// Correction proposée quand le joueur est nettement et régulièrement décalé.
    pub fn suggestion(&self) -> Option<i32> {
        let r = &self.record;
        let useful = !self.demo && !self.offset_applied && self.errors.len() >= 20 && r.mean_ms.abs() >= 5.0;
        useful.then(|| self.offset_ms + r.mean_ms.round() as i32)
    }
}

pub fn results(c: &mut Canvas, r: &Results) {
    let s = c.height / 1080.0;
    let heading = if r.demo { "Démonstration terminée" } else if r.record.failed { "Barre de vie vide" } else { "Résultat" };
    title(c, heading);
    let right = c.width - 72.0 * s;
    let what = format!("{}, {}", r.song.title, r.song.charts[r.chart].name);
    c.text(right, 94.0 * s, 24.0 * s, Face::Medium, Align::Right, theme::MUTED, &what);

    let x = 72.0 * s;
    let t = &r.record.totals;
    c.text(x, 330.0 * s, 190.0 * s, Face::Bold, Align::Left, theme::BRASS, grade(r.record.accuracy));
    let gx = x + 330.0 * s;
    c.number(gx, 262.0 * s, 84.0 * s, Face::Bold, Align::Left, theme::IVORY, &thousands(r.record.score));
    let line = format!("{} de précision, combo maximal {}", percent(r.record.accuracy), t.max_combo);
    c.text(gx, 308.0 * s, 26.0 * s, Face::Medium, Align::Left, theme::IVORY, &line);
    if r.best {
        c.text(gx, 344.0 * s, 24.0 * s, Face::Bold, Align::Left, theme::BRASS, "Nouveau record");
    }

    // Décompte
    let mut y = 440.0 * s;
    let col = 520.0 * s;
    let max = t.tiers.iter().copied().max().unwrap_or(1).max(1) as f32;
    for tier in Tier::ALL {
        let n = t.tiers[tier as usize];
        c.text(x, y, 26.0 * s, Face::Medium, Align::Left, theme::tier(tier), tier.label());
        c.rect(x + 130.0 * s, y - 16.0 * s, (col - 230.0 * s) * n as f32 / max, 14.0 * s, 3.0 * s, theme::tier(tier).alpha(0.75));
        c.number(x + col, y, 26.0 * s, Face::Bold, Align::Right, theme::IVORY, &n.to_string());
        y += 48.0 * s;
    }
    y += 12.0 * s;
    for (name, n) in [("Fausses notes", t.ghosts), ("Notes tenues", t.holds_done), ("Tenues lâchées trop tôt", t.holds_dropped)] {
        c.text(x, y, 24.0 * s, Face::Medium, Align::Left, theme::MUTED, name);
        c.number(x + col, y, 24.0 * s, Face::Bold, Align::Right, theme::IVORY, &n.to_string());
        y += 42.0 * s;
    }

    // Répartition des erreurs, par tranches de 6 ms
    let (hx, hw) = (x + col + 120.0 * s, right - x - col - 120.0 * s);
    let (hy, hh) = (430.0 * s, 330.0 * s);
    c.text(hx, hy, 26.0 * s, Face::Bold, Align::Left, theme::IVORY, "Écart de tes frappes avec la musique");
    let mut bins = [0u32; 41];
    for e in &r.errors {
        bins[((e + 123_000).clamp(0, 245_999) / 6_000) as usize] += 1;
    }
    let peak = bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let bw = hw / bins.len() as f32;
    let base = hy + hh;
    for (i, &n) in bins.iter().enumerate() {
        let center = (i as Us - 20) * 6_000;
        let bh = (hh - 40.0 * s) * n as f32 / peak;
        c.rect(hx + i as f32 * bw + 1.0, base - bh, bw - 2.0, bh, 2.0 * s, theme::tier(Tier::of(center)));
    }
    c.rect(hx, base, hw, 2.0 * s, 0.0, theme::LINE);
    c.rect(hx + hw / 2.0 - 1.0, hy + 24.0 * s, 2.0, hh - 24.0 * s, 0.0, theme::IVORY.alpha(0.35));
    let limit = WINDOWS[3].1 / 1000;
    for (k, label) in [(0.0, format!("{limit} ms en avance")), (1.0, format!("{limit} ms en retard"))] {
        c.text(hx + hw * k, base + 32.0 * s, 19.0 * s, Face::Medium, if k == 0.0 { Align::Left } else { Align::Right }, theme::MUTED, &label);
    }
    let side = if r.record.mean_ms < 0.0 { "en avance" } else { "en retard" };
    let line = format!("En moyenne {:.1} ms {side}, régularité ±{:.1} ms", r.record.mean_ms.abs(), r.record.spread_ms).replace('.', ",");
    c.text(hx, base + 80.0 * s, 26.0 * s, Face::Medium, Align::Left, theme::IVORY, &line);
    if r.offset_applied {
        c.text(hx, base + 118.0 * s, 22.0 * s, Face::Medium, Align::Left, theme::BRASS, &format!("Décalage réglé à {} ms", r.offset_ms));
    } else if let Some(o) = r.suggestion() {
        c.text(hx, base + 118.0 * s, 22.0 * s, Face::Medium, Align::Left, theme::BRASS, &format!("Appuie sur C pour corriger ce décalage (réglage : {o} ms)"));
    }
    footer(c, &[("Entrée", "rejouer"), ("Échap", "retour aux morceaux")]);
}

pub struct Diagnostics {
    pub fps: f64,
    pub frame: Summary,
    pub input: Summary,
    pub midi_jitter_us: i64,
    pub audio: String,
    pub audio_latency_us: i64,
    pub underruns: u32,
    pub adapter: String,
    pub last_key: Option<(u8, u8)>,
    pub midi_error: Option<String>,
}

pub const OPTIONS: usize = 14;

fn option(i: usize, s: &Settings, piano: &Option<String>) -> (&'static str, String, &'static str) {
    let yes = |b: bool| if b { "oui" } else { "non" }.to_string();
    match i {
        0 => ("Clavier", piano.clone().unwrap_or("aucun".into()), "Le jeu choisit seul un piano ; change ici si tu en as plusieurs."),
        1 => ("Nombre de touches", s.keyboard_keys.to_string(), "Sert à signaler les niveaux trop larges pour ton clavier."),
        2 => ("Son du piano par le jeu", yes(s.piano_sound), "Laisse « non » si ton clavier a ses propres sons : ils sont immédiats."),
        3 => (
            "Sortie audio",
            match s.audio_mode {
                crate::audio::Mode::Auto => "automatique",
                crate::audio::Mode::Shared => "partagée",
                crate::audio::Mode::Exclusive => "exclusive",
            }
            .into(),
            "Exclusive est la plus rapide, mais coupe le son des autres logiciels.",
        ),
        4 => ("Volume de l'accompagnement", format!("{} %", s.backing_volume), ""),
        5 => ("Volume du piano du jeu", format!("{} %", s.piano_volume), ""),
        6 => ("Durée visible", format!("{} ms", s.scroll_ms), "Plus court : les notes défilent plus vite. En jeu : flèches haut et bas."),
        7 => ("Décalage des frappes", format!("{} ms", s.input_offset_ms), "Joue le « Test de précision » : le jeu te propose la bonne valeur."),
        8 => ("Décalage de l'image", format!("{} ms", s.visual_offset_ms), "À augmenter si les notes semblent arriver après le son."),
        9 => ("Synchronisation verticale", yes(s.vsync), "« Non » donne la latence la plus faible, avec de légères coupures d'image."),
        10 => ("Plein écran", yes(s.fullscreen), ""),
        11 => ("Barre de vie", yes(s.health_bar), "Le morceau s'arrête quand elle est vide."),
        12 => ("Noms des notes", yes(s.note_names), ""),
        _ => ("Remettre les réglages d'origine", String::new(), "Appuie sur Entrée."),
    }
}

pub fn settings(c: &mut Canvas, hits: &mut Hits, s: &Settings, selected: usize, status: &Status, d: &Diagnostics) {
    let k = c.height / 1080.0;
    title(c, "Réglages");
    let (x, w, row) = (72.0 * k, (c.width - 144.0 * k) * 0.56, 52.0 * k);
    for i in 0..OPTIONS {
        let y = 168.0 * k + i as f32 * row;
        let (name, value, help) = option(i, s, &status.piano);
        let on = i == selected;
        if on {
            c.rect(x, y, w, row - 6.0 * k, 6.0 * k, theme::PANEL_HI);
            c.text(x + 20.0 * k, 168.0 * k + OPTIONS as f32 * row + 36.0 * k, 21.0 * k, Face::Medium, Align::Left, theme::MUTED, help);
        }
        let base = y + 31.0 * k;
        c.text(x + 20.0 * k, base, 23.0 * k, Face::Medium, Align::Left, if on { theme::IVORY } else { theme::MUTED }, name);
        let value = fit(c, Face::Bold, 23.0 * k, &value, w * 0.45);
        c.text(x + w - 48.0 * k, base, 23.0 * k, Face::Bold, Align::Right, theme::IVORY, &value);
        if on && !value.is_empty() {
            let vw = c.measure(Face::Bold, 23.0 * k, &value);
            c.text(x + w - 64.0 * k - vw, base, 23.0 * k, Face::Bold, Align::Right, theme::BRASS, "‹");
            c.text(x + w - 32.0 * k, base, 23.0 * k, Face::Bold, Align::Left, theme::BRASS, "›");
        }
        hits.push(([x, y, w * 0.8, row - 6.0 * k], Hit::Option(i, -1)));
        hits.push(([x + w * 0.8, y, w * 0.2, row - 6.0 * k], Hit::Option(i, 1)));
    }

    let (x, w) = (x + w + 64.0 * k, c.width - 72.0 * k - (x + w + 64.0 * k));
    c.text(x, 200.0 * k, 28.0 * k, Face::Bold, Align::Left, theme::IVORY, "Mesures");
    let ms = |v: f64| format!("{v:.2} ms").replace('.', ",");
    let last = d.last_key.map_or("joue une note".into(), |(p, v)| format!("{}, vélocité {v}", keys::name(p)));
    let lines = [
        ("Dernière touche", last),
        ("De la frappe à l'image (médiane)", if d.input.median_ms > 0.0 { ms(d.input.median_ms) } else { "joue une note".into() }),
        ("De la frappe à l'image (99 %)", if d.input.p99_ms > 0.0 { ms(d.input.p99_ms) } else { String::new() }),
        ("Irrégularité MIDI", if d.midi_jitter_us >= 0 { ms(d.midi_jitter_us as f64 / 1000.0) } else { "joue une note".into() }),
        ("Images par seconde", format!("{:.0}", d.fps)),
        ("Durée d'image (99 %)", ms(d.frame.p99_ms)),
        ("Image la plus lente", ms(d.frame.max_ms)),
        ("Sortie du son", ms(d.audio_latency_us as f64 / 1000.0)),
        ("Coupures du son", d.underruns.to_string()),
    ];
    let mut y = 250.0 * k;
    for (name, value) in lines {
        c.text(x, y, 21.0 * k, Face::Medium, Align::Left, theme::MUTED, name);
        c.number(x + w, y, 21.0 * k, Face::Bold, Align::Right, theme::IVORY, &value);
        y += 40.0 * k;
    }
    y += 10.0 * k;
    for line in [Some(d.audio.clone()), Some(d.adapter.clone()), d.midi_error.clone()].into_iter().flatten() {
        let line = fit(c, Face::Medium, 19.0 * k, &line, w);
        c.text(x, y, 19.0 * k, Face::Medium, Align::Left, theme::MUTED, &line);
        y += 30.0 * k;
    }
    footer(c, &[("Haut et bas", "choisir"), ("Gauche et droite", "modifier"), ("Échap", "retour")]);
}
