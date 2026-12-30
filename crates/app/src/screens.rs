//! Écrans autour de la partie : choix du morceau, résultats, réglages. Dessin seulement.

use crate::{
    gfx::{Align, Canvas, Color, Face},
    play::{percent, thousands},
    stats::Summary,
    store::{Record, Settings, Store, View},
    theme,
    ui::{Action, Style, Ui},
};
use rythm_core::{
    judge::{grade, Tier, WINDOWS},
    keys,
    song::Song,
    Us,
};
use std::sync::Arc;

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

/// Nombre de morceaux affichés à la fois.
pub fn visible_songs(height: f32) -> usize {
    let s = height / 1080.0;
    (((height - 172.0 * s - 150.0 * s) / (84.0 * s)) as usize).max(1)
}

pub struct Menu<'a> {
    pub songs: &'a [Arc<Song>],
    pub song: usize,
    pub chart: usize,
    /// Premier morceau affiché.
    pub scroll: usize,
    pub store: &'a Store,
    pub status: &'a Status,
}

pub fn menu(c: &mut Canvas, ui: &mut Ui, m: &Menu) {
    let &Menu { songs, song, chart, scroll, store, status } = m;
    let s = c.height / 1080.0;
    title(c, "Rythm Game");
    let right = c.width - 72.0 * s;
    let (text, color) = match (&status.piano, &status.midi_error) {
        (Some(p), _) => (format!("Piano connecté : {p}"), theme::IVORY),
        (None, Some(e)) => (format!("Piano inaccessible : {e}"), theme::ALERT),
        (None, None) => ("Aucun piano détecté : branche-le en USB et allume-le".to_string(), theme::BRASS),
    };
    let bh = 56.0 * s;
    let mut bx = right;
    let mut top_button = |c: &mut Canvas, ui: &mut Ui, label: &str, action| {
        let bw = Ui::width(c, bh, label);
        bx -= bw;
        ui.button(c, [bx, 50.0 * s, bw, bh], label, Style::Normal, action);
        bx -= 14.0 * s;
    };
    if store.settings.fullscreen {
        // En fenêtre, la croix de Windows suffit.
        top_button(c, ui, "Quitter", Action::Quit);
    }
    top_button(c, ui, "Réglages", Action::OpenSettings);
    let text = fit(c, Face::Medium, 22.0 * s, &text, c.width * 0.45);
    c.text(bx - 14.0 * s, 86.0 * s, 22.0 * s, Face::Medium, Align::Right, color, &text);

    // Morceaux
    let (x, w) = (72.0 * s, (c.width - 144.0 * s) * 0.34);
    let (y0, row) = (172.0 * s, 84.0 * s);
    let visible = visible_songs(c.height);
    for (i, sg) in songs.iter().enumerate().skip(scroll).take(visible) {
        let y = y0 + (i - scroll) as f32 * row;
        let hover = ui.zone([x, y, w, row - 10.0 * s], Action::Song(i));
        if i == song || hover {
            c.rect(x, y, w, row - 10.0 * s, 8.0 * s, if i == song { theme::PANEL_HI } else { theme::PANEL });
        }
        let name = fit(c, Face::Bold, 27.0 * s, &sg.title, w - 48.0 * s);
        c.text(x + 24.0 * s, y + 34.0 * s, 27.0 * s, Face::Bold, Align::Left, if i == song || hover { theme::IVORY } else { theme::MUTED }, &name);
        c.text(x + 24.0 * s, y + 60.0 * s, 18.0 * s, Face::Medium, Align::Left, theme::MUTED, &sg.composer);
    }
    if songs.len() > visible {
        // Repère de défilement : la molette fait défiler la liste.
        let (track, n) = (visible as f32 * row - 10.0 * s, songs.len() as f32);
        c.rect(x + w + 10.0 * s, y0, 5.0 * s, track, 2.5 * s, theme::PANEL);
        c.rect(x + w + 10.0 * s, y0 + track * scroll as f32 / n, 5.0 * s, track * visible as f32 / n, 2.5 * s, theme::MUTED);
    }
    let by = c.height - 108.0 * s;
    ui.button(c, [x, by, w, 60.0 * s], "Ajouter un fichier MIDI", Style::Normal, Action::Import);
    if let Some((m, error)) = &status.message {
        let m = fit(c, Face::Medium, 20.0 * s, m, w);
        c.text(x, by - 16.0 * s, 20.0 * s, Face::Medium, Align::Left, if *error { theme::ALERT } else { theme::BRASS }, &m);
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
    let row = (122.0 * s).min((by - 14.0 * s - 276.0 * s) / sg.charts.len() as f32);
    let mine = store.settings.keyboard_range();
    for (i, ch) in sg.charts.iter().enumerate() {
        let y = 276.0 * s + i as f32 * row;
        let selected = i == chart;
        let hover = ui.zone([x, y, w, row - 12.0 * s], Action::Chart(i));
        c.rect(x, y, w, row - 12.0 * s, 8.0 * s, if selected { theme::PANEL_HI } else if hover { theme::PANEL.mix(theme::PANEL_HI, 0.35) } else { theme::PANEL });
        let (lo, hi) = ch.range();
        let too_wide = lo < mine.0 || hi > mine.1;
        let ink = if selected || hover { theme::IVORY } else { theme::MUTED };
        c.text(x + 24.0 * s, y + 34.0 * s, 27.0 * s, Face::Bold, Align::Left, ink, &ch.name);
        let seconds = sg.time_of(ch.notes.last().map_or(0, |n| n.tick)).max(1_000_000) as f64 / 1e6;
        let speed = format!("{:.1}", ch.notes.len() as f64 / seconds).replace('.', ",");
        let mut detail = format!("{} notes, {speed} par seconde, de {} à {}", ch.notes.len(), keys::name(lo), keys::name(hi));
        if too_wide {
            detail += " : dépasse ton clavier";
        }
        c.text(x + 24.0 * s, y + 58.0 * s, 19.0 * s, Face::Medium, Align::Left, if too_wide { theme::ALERT } else { theme::MUTED }, &detail);
        mini_keyboard(c, x + 24.0 * s, y + 70.0 * s, w - 48.0 * s, row - 94.0 * s, (lo, hi), if selected { theme::BRASS } else { theme::MUTED });
        match store.best(&crate::store::score_key(sg, i)) {
            Some(b) if !b.failed => {
                c.number(x + w - 24.0 * s, y + 34.0 * s, 30.0 * s, Face::Bold, Align::Right, ink, &thousands(b.score));
                let line = format!("{}, {}", grade(b.accuracy), percent(b.accuracy));
                c.text(x + w - 24.0 * s, y + 58.0 * s, 19.0 * s, Face::Medium, Align::Right, theme::MUTED, &line);
            }
            _ => c.text(x + w - 24.0 * s, y + 34.0 * s, 19.0 * s, Face::Medium, Align::Right, theme::MUTED, "pas encore joué"),
        }
    }
    let demo = Ui::width(c, 60.0 * s, "Démonstration");
    ui.button(c, [x, by, demo, 60.0 * s], "Démonstration", Style::Normal, Action::Demo);
    // Affichage de la partie : deux moitiés d'un même bouton.
    let mut vx = x + demo + 16.0 * s;
    for (label, view) in [("Vertical", View::Vertical), ("Partition", View::Partition)] {
        let vw = 148.0 * s;
        let on = store.settings.view == view;
        let hover = ui.zone([vx, by, vw, 60.0 * s], Action::View(view));
        c.rect(vx, by, vw, 60.0 * s, 8.0 * s, if on { theme::PANEL_HI } else { theme::PANEL });
        if on {
            c.rect(vx + 16.0 * s, by + 53.0 * s, vw - 32.0 * s, 3.0 * s, 1.5 * s, theme::BRASS);
        }
        c.text(vx + vw / 2.0, by + 38.0 * s, 24.0 * s, Face::Bold, Align::Center, if on || hover { theme::IVORY } else { theme::MUTED }, label);
        vx += vw;
    }
    vx += 16.0 * s;
    ui.button(c, [vx, by, x + w - vx, 60.0 * s], "Jouer", Style::Main, Action::Play);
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

pub fn results(c: &mut Canvas, ui: &mut Ui, r: &Results) {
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
        let label = format!("Corriger ce décalage ({o} ms)");
        let bw = Ui::width(c, 52.0 * s, &label);
        ui.button(c, [hx, base + 100.0 * s, bw, 52.0 * s], &label, Style::Normal, Action::FixOffset);
    }
    let by = c.height - 108.0 * s;
    let back = Ui::width(c, 60.0 * s, "Retour aux morceaux");
    ui.button(c, [x, by, back, 60.0 * s], "Retour aux morceaux", Style::Normal, Action::Back);
    let again = if r.demo { "Revoir" } else { "Rejouer" };
    ui.button(c, [x + back + 16.0 * s, by, 300.0 * s, 60.0 * s], again, Style::Main, Action::Play);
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

pub const OPTIONS: usize = 13;

enum Kind {
    Choice,
    Toggle(bool),
    Slider(i32),
}

/// Bornes et pas des réglages à glissière.
pub fn slider_range(i: usize) -> Option<(i32, i32, i32)> {
    match i {
        4 | 5 => Some((0, 100, 5)),
        6 => Some((400, 4000, 100)),
        7 | 8 => Some((-300, 300, 1)),
        _ => None,
    }
}

fn option(i: usize, s: &Settings, piano: &Option<String>) -> (&'static str, String, &'static str, Kind) {
    let toggle = |b: bool| (if b { "oui" } else { "non" }.to_string(), Kind::Toggle(b));
    let slider = |v: i32, unit: &str| (format!("{v} {unit}"), Kind::Slider(v));
    let choice = |v: String| (v, Kind::Choice);
    let (name, (value, kind), help) = match i {
        0 => ("Clavier", choice(piano.clone().unwrap_or("aucun".into())), "Le jeu choisit seul un piano ; change ici si tu en as plusieurs."),
        1 => ("Nombre de touches", choice(s.keyboard_keys.to_string()), "Sert à signaler les niveaux trop larges pour ton clavier."),
        2 => ("Son du piano par le jeu", toggle(s.piano_sound), "Laisse « non » si ton clavier a ses propres sons : ils sont immédiats."),
        3 => (
            "Sortie audio",
            choice(
                match s.audio_mode {
                    crate::audio::Mode::Auto => "automatique",
                    crate::audio::Mode::Shared => "partagée",
                    crate::audio::Mode::Exclusive => "exclusive",
                }
                .into(),
            ),
            "Exclusive est la plus rapide, mais coupe le son des autres logiciels.",
        ),
        4 => ("Volume de l'accompagnement", slider(s.backing_volume as i32, "%"), ""),
        5 => ("Volume du piano du jeu", slider(s.piano_volume as i32, "%"), ""),
        6 => ("Durée visible", slider(s.scroll_ms as i32, "ms"), "Plus court : les notes défilent plus vite. En jeu : la molette. La partition montre 2,4 fois plus."),
        7 => ("Décalage des frappes", slider(s.input_offset_ms, "ms"), "Joue le « Test de précision » : le jeu te propose la bonne valeur."),
        8 => ("Décalage de l'image", slider(s.visual_offset_ms, "ms"), "À augmenter si les notes semblent arriver après le son."),
        9 => ("Synchronisation verticale", toggle(s.vsync), "« Non » donne la latence la plus faible, avec de légères coupures d'image."),
        10 => ("Plein écran", toggle(s.fullscreen), ""),
        11 => ("Barre de vie", toggle(s.health_bar), "Le morceau s'arrête quand elle est vide."),
        _ => ("Noms des notes", toggle(s.note_names), ""),
    };
    (name, value, help, kind)
}

/// Réglage dont la ligne est sous ce point.
pub fn option_at(x: f32, y: f32, width: f32, height: f32) -> Option<usize> {
    let k = height / 1080.0;
    let i = (y - 164.0 * k) / (56.0 * k);
    let within = x >= 72.0 * k && x < 72.0 * k + (width - 144.0 * k) * 0.60;
    (within && i >= 0.0 && i < OPTIONS as f32).then_some(i as usize)
}

pub fn settings(c: &mut Canvas, ui: &mut Ui, s: &Settings, selected: usize, status: &Status, d: &Diagnostics) {
    let k = c.height / 1080.0;
    title(c, "Réglages");
    let (x, w, row) = (72.0 * k, (c.width - 144.0 * k) * 0.60, 56.0 * k);
    let controls = x + w * 0.44;
    for i in 0..OPTIONS {
        let y = 164.0 * k + i as f32 * row;
        let (name, value, help, kind) = option(i, s, &status.piano);
        let on = i == selected;
        if on {
            c.rect(x, y, w, row - 6.0 * k, 6.0 * k, theme::PANEL);
            c.text(x + 20.0 * k, 164.0 * k + OPTIONS as f32 * row + 30.0 * k, 21.0 * k, Face::Medium, Align::Left, theme::MUTED, help);
        }
        let (middle, base) = (y + (row - 6.0 * k) / 2.0, y + 33.0 * k);
        c.text(x + 20.0 * k, base, 23.0 * k, Face::Medium, Align::Left, if on { theme::IVORY } else { theme::MUTED }, name);
        let (left, right, side) = (controls, x + w - 10.0 * k, 38.0 * k);
        let small = |c: &mut Canvas, ui: &mut Ui, x: f32, label: &str, by: i32| {
            ui.button(c, [x, middle - side / 2.0, side, side], label, Style::Normal, Action::Step(i, by));
        };
        match kind {
            Kind::Choice => {
                small(c, ui, left, "‹", -1);
                small(c, ui, right - side, "›", 1);
                let value = fit(c, Face::Bold, 23.0 * k, &value, right - left - 2.5 * side);
                c.text((left + right) / 2.0, base, 23.0 * k, Face::Bold, Align::Center, theme::IVORY, &value);
            }
            Kind::Toggle(yes) => {
                let zone = [left, y, right - left, row - 6.0 * k];
                let hover = ui.zone(zone, Action::Step(i, 1));
                let (tw, th) = (64.0 * k, 32.0 * k);
                let track = if yes { theme::BRASS } else { theme::LINE };
                c.rect(right - tw, middle - th / 2.0, tw, th, th / 2.0, if hover { track.mix(theme::IVORY, 0.2) } else { track });
                let knob = th - 8.0 * k;
                let kx = if yes { right - knob - 4.0 * k } else { right - tw + 4.0 * k };
                c.rect(kx, middle - knob / 2.0, knob, knob, knob / 2.0, theme::IVORY);
                c.text(right - tw - 16.0 * k, base, 23.0 * k, Face::Bold, Align::Right, theme::IVORY, &value);
            }
            Kind::Slider(v) => {
                let (lo, hi, _) = slider_range(i).expect("réglage à glissière");
                small(c, ui, left, "−", -1);
                small(c, ui, right - side, "+", 1);
                let text_w = 104.0 * k;
                let track = [left + side + 22.0 * k, y, right - left - 2.0 * side - 44.0 * k - text_w, row - 6.0 * k];
                let hover = ui.zone(track, Action::Slider(i)) || ui.drag.is_some_and(|d| d.0 == i);
                let at = (v - lo) as f32 / (hi - lo) as f32;
                c.rect(track[0], middle - 3.0 * k, track[2], 6.0 * k, 3.0 * k, theme::LINE);
                // Pour un décalage, le trait part de zéro, au milieu.
                let zero = (-lo).max(0) as f32 / (hi - lo) as f32;
                let (from, to) = (at.min(zero), at.max(zero));
                c.rect(track[0] + track[2] * from, middle - 3.0 * k, track[2] * (to - from), 6.0 * k, 3.0 * k, theme::BRASS);
                let knob = if hover { 26.0 * k } else { 20.0 * k };
                c.rect(track[0] + track[2] * at - knob / 2.0, middle - knob / 2.0, knob, knob, knob / 2.0, theme::IVORY);
                c.number(right - side - 14.0 * k, base, 23.0 * k, Face::Bold, Align::Right, theme::IVORY, &value);
            }
        }
    }
    let by = c.height - 108.0 * k;
    let back = Ui::width(c, 60.0 * k, "Retour");
    ui.button(c, [x, by, back, 60.0 * k], "Retour", Style::Main, Action::Back);
    let reset = "Remettre les réglages d'origine";
    let rw = Ui::width(c, 60.0 * k, reset);
    ui.button(c, [x + back + 16.0 * k, by, rw, 60.0 * k], reset, Style::Normal, Action::ResetSettings);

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
}
