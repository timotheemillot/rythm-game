//! Jeu de rythme au piano. Voir `docs/architecture.md`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod clock;
mod gfx;
mod midi_in;
mod play;
mod screens;
mod sim;
mod stats;
mod store;
mod theme;
mod ui;

use audio::{Audio, Command, Mode};
use clock::now_ns;
use gfx::Gfx;
use midi_in::{MidiIn, Sink, Stamped};
use play::Play;
use rythm_core::{
    judge,
    midi::KeyEvent,
    replay::{Replay, RULES},
    song::Song,
    sync::SyncClock,
};
use screens::{Diagnostics, Results, Status, OPTIONS};
use sim::Sim;
use stats::Series;
use std::{
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, Arc, Mutex},
    time::{Duration, Instant},
};
use store::{log, Record, Settings, Store};
use ui::{Action, Ui};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Fullscreen, Window, WindowId},
};

enum Screen {
    Menu,
    Settings,
    Play(Box<Play>),
    Results(Box<Results>),
}

/// Lancement automatique avec le piano simulé : `--bench <morceau> <niveau> <imprécision en ms> [pause en ms]`.
/// Avec une pause, la partie s'arrête une seconde à cette heure du morceau, puis reprend.
struct Bench {
    song: String,
    chart: usize,
    jitter_ms: i64,
    pause_ms: Option<i64>,
    paused: Option<Instant>,
}

/// Imprécision du piano simulé dans les démonstrations, pour qu'elles aient l'air humaines.
const DEMO_JITTER_MS: i64 = 12;

struct App {
    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    audio: Audio,
    midi: MidiIn,
    sink: Sink,
    store: Store,
    songs: Vec<Arc<Song>>,
    screen: Screen,
    song: usize,
    chart: usize,
    option: usize,
    down: [bool; 128],
    clock: SyncClock,
    inputs: Vec<Stamped>,
    last_key: Option<(u8, u8)>,
    message: Option<(String, bool, Instant)>,
    ui: Ui,
    hand_cursor: bool,
    /// Pendant une partie, la souris et les boutons n'apparaissent que si on la bouge.
    mouse_moved: Option<Instant>,
    song_scroll: usize,
    wheel: f32,
    /// Fichier choisi dans la fenêtre de Windows, ouverte sur un autre fil.
    picked: Arc<Mutex<Option<PathBuf>>>,
    frames: Series,
    input_latency: Series,
    /// Attente de l'écran, et envoi de l'image : pour savoir d'où vient une lenteur.
    waits: Series,
    submits: Series,
    last_frame: i64,
    diagnostics: Option<(Instant, Diagnostics)>,
    connected: Option<String>,
    midi_error: Option<String>,
    devices: Vec<String>,
    bench: Option<Bench>,
}

impl App {
    fn start(&mut self, demo: Option<i64>) {
        let Some(song) = self.songs.get(self.song).cloned() else { return };
        while self.sink.game.pop().is_some() {}
        let sim = demo.map(|jitter_ms| Sim::start(&song.compile(self.chart), jitter_ms * 1000, self.sink.clone()));
        // Pendant une démonstration, c'est le jeu qui fait entendre le piano.
        self.sink.synth_on.store(self.store.settings.piano_sound || demo.is_some(), Relaxed);
        self.frames.clear();
        self.input_latency.clear();
        self.waits.clear();
        self.submits.clear();
        self.screen = Screen::Play(Box::new(Play::start(song, self.chart, &self.audio, sim)));
        self.mouse_moved = None;
        if let Some(w) = &self.window {
            w.set_cursor_visible(false);
        }
    }

    fn leave_play(&mut self) {
        self.audio.shared.commands.force_push(Command::Stop);
        self.store.save_settings();
        self.sink.synth_on.store(self.store.settings.piano_sound, Relaxed);
        if let Some(w) = &self.window {
            w.set_cursor_visible(true);
        }
    }

    fn finish(&mut self, event_loop: &ActiveEventLoop) {
        let Screen::Play(p) = std::mem::replace(&mut self.screen, Screen::Menu) else { return };
        self.leave_play();
        let j = &p.judge;
        let (mean_ms, spread_ms) = judge::spread(&j.errors);
        let demo = p.sim.is_some();
        let record = Record {
            date: 0,
            score: j.score(),
            accuracy: j.accuracy(),
            totals: j.totals.clone(),
            mean_ms,
            spread_ms,
            failed: p.failed,
            replay: String::new(),
        };
        let (frame, input) = (self.frames.summary(), self.input_latency.summary());
        let shared = &self.audio.shared;
        // Avec le piano simulé, l'heure exacte de chaque frappe est connue : on mesure l'erreur du jeu.
        let own_error = p.sim.as_ref().and_then(|s| {
            let sent = s.sent.lock().unwrap();
            (sent.len() == j.errors.len()).then(|| {
                let diff: Vec<_> = j.errors.iter().zip(sent.iter()).map(|(judged, real)| judged - real).collect();
                judge::spread(&diff)
            })
        });
        let measure = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "morceau": p.song.id, "niveau": p.song.charts[p.chart].name, "demonstration": demo,
            "clavier": self.connected, "score": record.score, "precision": record.accuracy, "jugements": record.totals,
            "erreur_moyenne_ms": mean_ms, "erreur_ecart_type_ms": spread_ms,
            "mesure_erreur_moyenne_ms": own_error.map(|e| e.0), "mesure_erreur_ecart_type_ms": own_error.map(|e| e.1),
            "images": self.frames.count, "image_mediane_ms": frame.median_ms, "image_p99_ms": frame.p99_ms, "image_max_ms": frame.max_ms,
            "attente_ecran_mediane_ms": self.waits.summary().median_ms, "attente_ecran_p99_ms": self.waits.summary().p99_ms,
            "envoi_mediane_ms": self.submits.summary().median_ms, "envoi_p99_ms": self.submits.summary().p99_ms,
            "frappe_image_mediane_ms": input.median_ms, "frappe_image_p99_ms": input.p99_ms, "frappe_image_max_ms": input.max_ms,
            "irregularite_midi_us": self.sink.jitter_us.load(Relaxed),
            "son": *shared.description.lock().unwrap(), "sortie_son_us": shared.latency_us.load(Relaxed),
            "coupures_son": shared.underruns.load(Relaxed), "recalages": self.clock.resyncs,
            "affichage": self.gfx.as_ref().map(|g| g.adapter.clone()),
            "pauses": j.totals.pauses, "decalage_frappes_ms": self.store.settings.input_offset_ms,
        });
        self.store.add_measure(&measure);
        if self.bench.is_some() {
            println!("{measure}");
            event_loop.exit();
        }
        let mut best = false;
        if !demo {
            let replay = Replay {
                rules: RULES,
                song: p.song.id.clone(),
                chart: p.song.charts[p.chart].name.clone(),
                hash: p.compiled.hash,
                events: p.events.clone(),
            };
            best = self.store.add_score(&store::score_key(&p.song, p.chart), record.clone(), &replay);
        }
        self.screen = Screen::Results(Box::new(Results {
            errors: j.errors.clone(),
            song: p.song.clone(),
            chart: p.chart,
            record,
            best,
            demo,
            offset_ms: self.store.settings.input_offset_ms,
            offset_applied: false,
        }));
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gfx) = &mut self.gfx else { return };
        let before = now_ns();
        let target = gfx.acquire();
        self.waits.push((now_ns() - before) / 1000);

        // À partir d'ici, tout est lu au dernier moment avant le dessin.
        while let Some((at, position)) = self.audio.shared.clock.pop() {
            self.clock.feed(at, position);
        }
        self.inputs.clear();
        while let Some(e) = self.sink.game.pop() {
            match e.event {
                KeyEvent::On { pitch, velocity } => {
                    self.down[pitch as usize & 127] = true;
                    self.last_key = Some((pitch, velocity));
                }
                KeyEvent::Off { pitch } => self.down[pitch as usize & 127] = false,
                KeyEvent::Sustain(_) => {}
            }
            self.inputs.push(e);
        }
        if let Ok(d) = self.midi.devices.try_lock() {
            if d.connected != self.connected {
                self.down = [false; 128];
                self.connected.clone_from(&d.connected);
            }
            self.midi_error.clone_from(&d.error);
            self.devices.clone_from(&d.names);
        }
        if let Screen::Play(p) = &mut self.screen {
            p.update(&self.audio, &self.clock, &self.inputs, &self.store.settings);
        }

        let playing = matches!(self.screen, Screen::Play(_));
        if let Some(target) = target {
            self.ui.begin();
            let c = &mut gfx.canvas;
            self.message.take_if(|m| m.2.elapsed() > Duration::from_secs(6));
            let status = Status { piano: self.connected.clone(), midi_error: self.midi_error.clone(), message: self.message.as_ref().map(|m| (m.0.clone(), m.1)) };
            match &mut self.screen {
                Screen::Play(p) => {
                    p.draw(c, &self.down, &self.store.settings, self.connected.is_some());
                    if p.paused() {
                        p.draw_pause(c, &mut self.ui);
                    } else if self.mouse_moved.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                        self.mouse_moved = None;
                        if let Some(w) = &self.window {
                            w.set_cursor_visible(false);
                        }
                    }
                    if self.mouse_moved.is_some() && !p.paused() {
                        p.draw_buttons(c, &mut self.ui);
                    }
                }
                Screen::Menu => {
                    let last = self.songs.len().saturating_sub(screens::visible_songs(c.height));
                    self.song_scroll = self.song_scroll.min(last);
                    let menu = screens::Menu {
                        songs: &self.songs,
                        song: self.song,
                        chart: self.chart,
                        scroll: self.song_scroll,
                        store: &self.store,
                        status: &status,
                    };
                    screens::menu(c, &mut self.ui, &menu);
                }
                Screen::Results(r) => screens::results(c, &mut self.ui, r),
                Screen::Settings => {
                    if self.diagnostics.as_ref().is_none_or(|d| d.0.elapsed() > Duration::from_millis(250)) {
                        let (frame, shared) = (self.frames.summary(), &self.audio.shared);
                        let d = Diagnostics {
                            fps: if frame.median_ms > 0.0 { 1000.0 / frame.median_ms } else { 0.0 },
                            frame,
                            input: self.input_latency.summary(),
                            midi_jitter_us: self.sink.jitter_us.load(Relaxed),
                            audio: shared.description.lock().unwrap().clone(),
                            audio_latency_us: shared.latency_us.load(Relaxed),
                            underruns: shared.underruns.load(Relaxed),
                            adapter: gfx.adapter.clone(),
                            last_key: self.last_key,
                            midi_error: self.midi_error.clone(),
                        };
                        self.diagnostics = Some((Instant::now(), d));
                    }
                    let d = &self.diagnostics.as_ref().unwrap().1;
                    screens::settings(&mut gfx.canvas, &mut self.ui, &self.store.settings, self.option, &status, d);
                }
            }
            let hand = self.ui.drag.is_some() || self.ui.under_mouse().is_some();
            if hand != self.hand_cursor {
                self.hand_cursor = hand;
                if let Some(w) = &self.window {
                    w.set_cursor(if hand { CursorIcon::Pointer } else { CursorIcon::Default });
                }
            }
            let before = now_ns();
            gfx.submit(target, theme::LACQUER);
            let now = now_ns();
            self.submits.push((now - before) / 1000);
            for i in &self.inputs {
                self.input_latency.push((now - i.at_ns) / 1000);
            }
            if self.last_frame > 0 {
                self.frames.push((now - self.last_frame) / 1000);
            }
            self.last_frame = now;
        } else {
            // Fenêtre réduite : on continue d'écouter, sans occuper le processeur.
            std::thread::sleep(Duration::from_millis(5));
            self.last_frame = 0;
        }
        if !playing && !matches!(self.screen, Screen::Settings) {
            std::thread::sleep(Duration::from_millis(4));
        }
        let picked = self.picked.lock().unwrap().take();
        if let Some(path) = picked {
            if matches!(self.screen, Screen::Menu) {
                self.import(&path);
            }
        }
        self.bench_pause(event_loop);
        if matches!(&self.screen, Screen::Play(p) if p.over()) {
            self.finish(event_loop);
        }
    }

    fn bench_pause(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(b), Screen::Play(p)) = (&mut self.bench, &self.screen) else { return };
        if b.pause_ms.is_some_and(|ms| p.position().0 >= ms * 1000) {
            b.pause_ms = None;
            b.paused = Some(Instant::now());
            self.act(event_loop, Action::Pause);
        } else if b.paused.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            b.paused = None;
            self.act(event_loop, Action::Resume);
        }
    }

    fn apply_settings(&mut self) {
        let s = &self.store.settings;
        self.sink.synth_on.store(s.piano_sound, Relaxed);
        self.audio.shared.volume.store(s.backing_volume, Relaxed);
        self.audio.shared.live_volume.store(s.piano_volume, Relaxed);
        self.audio.set_exclusive(s.exclusive_audio());
        self.midi.choose(s.midi_device.clone());
    }

    fn slider(&self, i: usize) -> i32 {
        let s = &self.store.settings;
        match i {
            4 => s.backing_volume as i32,
            5 => s.piano_volume as i32,
            6 => s.scroll_ms as i32,
            7 => s.input_offset_ms,
            _ => s.visual_offset_ms,
        }
    }

    /// Change un réglage à glissière sans l'enregistrer.
    fn set_slider(&mut self, i: usize, v: i32) {
        let Some((lo, hi, _)) = screens::slider_range(i) else { return };
        let v = v.clamp(lo, hi);
        let s = &mut self.store.settings;
        match i {
            4 => s.backing_volume = v as u32,
            5 => s.piano_volume = v as u32,
            6 => s.scroll_ms = v as u32,
            7 => s.input_offset_ms = v,
            _ => s.visual_offset_ms = v,
        }
    }

    fn drag(&mut self) {
        if let Some((i, rect)) = self.ui.drag {
            let Some((lo, hi, step)) = screens::slider_range(i) else { return };
            let raw = lo as f32 + ui::along(rect, self.ui.mouse.0) * (hi - lo) as f32;
            self.set_slider(i, (raw / step as f32).round() as i32 * step);
            self.apply_settings();
        }
    }

    fn change_option(&mut self, i: usize, by: i32) {
        let s = &mut self.store.settings;
        match i {
            0 if self.devices.is_empty() => {}
            0 => {
                let at = self.connected.as_ref().and_then(|c| self.devices.iter().position(|d| d == c)).unwrap_or(0) as i32;
                let n = self.devices.len() as i32;
                s.midi_device = Some(self.devices[(at + by).rem_euclid(n) as usize].clone());
            }
            1 => {
                let sizes = [25, 37, 49, 61, 73, 76, 88];
                let at = sizes.iter().position(|&k| k == s.keyboard_keys).unwrap_or(6) as i32;
                s.keyboard_keys = sizes[(at + by).clamp(0, 6) as usize];
            }
            2 => s.piano_sound = !s.piano_sound,
            3 => {
                let modes = [Mode::Auto, Mode::Shared, Mode::Exclusive];
                let at = modes.iter().position(|&m| m == s.audio_mode).unwrap_or(0) as i32;
                s.audio_mode = modes[(at + by).rem_euclid(3) as usize];
            }
            4..=8 => {
                let (_, _, step) = screens::slider_range(i).expect("réglage à glissière");
                let v = self.slider(i) + by * step;
                self.set_slider(i, v);
            }
            9 => {
                s.vsync = !s.vsync;
                let on = s.vsync;
                if let Some(g) = &mut self.gfx {
                    g.set_vsync(on);
                }
                self.frames.clear();
            }
            10 => return self.toggle_fullscreen(),
            11 => s.health_bar = !s.health_bar,
            _ => s.note_names = !s.note_names,
        }
        self.apply_settings();
        self.store.save_settings();
    }

    fn toggle_fullscreen(&mut self) {
        let on = !self.store.settings.fullscreen;
        self.store.settings.fullscreen = on;
        if let Some(w) = &self.window {
            w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        }
        self.store.save_settings();
    }

    fn select_song(&mut self, i: usize) {
        self.song = i.min(self.songs.len().saturating_sub(1));
        let last = self.songs.get(self.song).map_or(0, |s| s.charts.len() - 1);
        self.chart = self.chart.min(last);
        if let Some(g) = &self.gfx {
            // Garde le morceau choisi visible dans la liste.
            let visible = screens::visible_songs(g.canvas.height);
            self.song_scroll = self.song_scroll.clamp((self.song + 1).saturating_sub(visible), self.song);
        }
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, key: &Key, repeat: bool) {
        let named = |k: NamedKey| *key == Key::Named(k);
        if named(NamedKey::F11) && !repeat {
            return self.toggle_fullscreen();
        }
        let vertical = named(NamedKey::ArrowDown) as i32 - named(NamedKey::ArrowUp) as i32;
        let horizontal = named(NamedKey::ArrowRight) as i32 - named(NamedKey::ArrowLeft) as i32;
        match &mut self.screen {
            Screen::Menu => {
                let charts = self.songs.get(self.song).map_or(1, |s| s.charts.len()) as i32;
                if vertical != 0 {
                    self.chart = (self.chart as i32 + vertical).rem_euclid(charts) as usize;
                } else if horizontal != 0 && !self.songs.is_empty() {
                    self.select_song((self.song as i32 + horizontal).rem_euclid(self.songs.len() as i32) as usize);
                } else if named(NamedKey::Enter) && !repeat {
                    self.act(event_loop, Action::Play);
                }
            }
            Screen::Settings => {
                if vertical != 0 {
                    self.option = (self.option as i32 + vertical).rem_euclid(OPTIONS as i32) as usize;
                } else if horizontal != 0 {
                    self.change_option(self.option, horizontal);
                } else if (named(NamedKey::Escape) || named(NamedKey::Enter)) && !repeat {
                    self.act(event_loop, Action::Back);
                }
            }
            Screen::Play(p) => {
                let paused = p.paused();
                if vertical != 0 {
                    // Haut : plus vite, donc moins longtemps à l'écran. Enregistré en fin de partie :
                    // écrire sur le disque maintenant pourrait provoquer un à-coup.
                    self.set_slider(6, self.slider(6) + vertical * 100);
                } else if named(NamedKey::Escape) && !repeat {
                    self.act(event_loop, if paused { Action::Resume } else { Action::Pause });
                } else if named(NamedKey::Enter) && !repeat && paused {
                    self.act(event_loop, Action::Resume);
                }
            }
            Screen::Results(_) if repeat => {}
            Screen::Results(_) => {
                if named(NamedKey::Escape) {
                    self.act(event_loop, Action::Back);
                } else if named(NamedKey::Enter) {
                    self.act(event_loop, Action::Play);
                }
            }
        }
    }

    /// Exécute l'action d'un bouton, ou de la touche équivalente.
    fn act(&mut self, event_loop: &ActiveEventLoop, action: Action) {
        match action {
            Action::Song(i) => self.select_song(i),
            Action::Chart(i) => self.chart = i,
            Action::Play | Action::Restart => {
                let demo = match &self.screen {
                    Screen::Results(r) => r.demo,
                    Screen::Play(p) => p.sim.is_some(),
                    _ => false,
                };
                self.start(demo.then_some(DEMO_JITTER_MS));
            }
            Action::View(view) => {
                self.store.settings.view = view;
                self.store.save_settings();
            }
            Action::Demo => self.start(Some(DEMO_JITTER_MS)),
            Action::Import => self.pick_file(),
            Action::OpenSettings => {
                self.frames.clear();
                self.input_latency.clear();
                self.screen = Screen::Settings;
            }
            Action::Quit => event_loop.exit(),
            Action::Back => {
                if matches!(self.screen, Screen::Play(_)) {
                    self.leave_play();
                }
                self.screen = Screen::Menu;
            }
            Action::Pause | Action::Resume => {
                let Screen::Play(p) = &mut self.screen else { return };
                if action == Action::Pause {
                    p.ask_pause();
                } else {
                    p.resume(&self.audio);
                }
                self.mouse_moved = None;
                if let Some(w) = &self.window {
                    w.set_cursor_visible(p.paused());
                }
            }
            Action::FixOffset => {
                if let Screen::Results(r) = &mut self.screen {
                    if let Some(o) = r.suggestion() {
                        (r.offset_ms, r.offset_applied) = (o, true);
                        self.store.settings.input_offset_ms = o.clamp(-300, 300);
                        self.store.save_settings();
                    }
                }
            }
            Action::ResetSettings => {
                let Settings { fullscreen, view, .. } = self.store.settings;
                self.store.settings = Settings { fullscreen, view, ..Default::default() };
                if let Some(g) = &mut self.gfx {
                    g.set_vsync(false);
                }
                self.apply_settings();
                self.store.save_settings();
            }
            Action::Step(i, by) => {
                self.option = i;
                self.change_option(i, by);
            }
            Action::Slider(_) => {}
        }
    }

    fn press(&mut self, event_loop: &ActiveEventLoop) {
        match self.ui.under_mouse() {
            Some((rect, Action::Slider(i))) => {
                self.option = i;
                self.ui.drag = Some((i, rect));
                self.drag();
            }
            Some((_, action)) => self.act(event_loop, action),
            None => {}
        }
    }

    fn mouse_moved(&mut self, x: f32, y: f32) {
        if self.ui.mouse == (x, y) {
            return;
        }
        self.ui.mouse = (x, y);
        self.drag();
        if matches!(self.screen, Screen::Play(_)) {
            if self.mouse_moved.replace(Instant::now()).is_none() {
                if let Some(w) = &self.window {
                    w.set_cursor_visible(true);
                }
            }
        } else if let (Screen::Settings, None, Some(g)) = (&self.screen, self.ui.drag, &self.gfx) {
            if let Some(i) = screens::option_at(x, y, g.canvas.width, g.canvas.height) {
                self.option = i;
            }
        }
    }

    fn scroll(&mut self, lines: f32) {
        self.wheel += lines;
        let steps = self.wheel.trunc() as i32;
        self.wheel -= steps as f32;
        match self.screen {
            // `frame` borne le défilement à la longueur de la liste.
            Screen::Menu => self.song_scroll = self.song_scroll.saturating_add_signed(-steps as isize),
            Screen::Play(_) => self.set_slider(6, self.slider(6) - steps * 100),
            _ => {}
        }
    }

    /// Ouvre la fenêtre de choix de Windows sans bloquer le jeu.
    fn pick_file(&mut self) {
        #[cfg(windows)]
        {
            let mut dialog = rfd::FileDialog::new().set_title("Ajouter un fichier MIDI").add_filter("Fichiers MIDI", &["mid", "midi"]);
            if let Some(w) = &self.window {
                dialog = dialog.set_parent(w.as_ref());
            }
            let picked = self.picked.clone();
            std::thread::spawn(move || {
                if let Some(path) = dialog.pick_file() {
                    *picked.lock().unwrap() = Some(path);
                }
            });
        }
        #[cfg(not(windows))]
        {
            self.message = Some(("Dépose un fichier MIDI sur la fenêtre".into(), false, Instant::now()));
        }
    }

    fn import(&mut self, path: &std::path::Path) {
        let result = self.store.import(path);
        self.message = Some(match result {
            Ok(id) => {
                self.songs = self.store.songs();
                if let Some(i) = self.songs.iter().position(|s| s.id == id) {
                    self.select_song(i);
                }
                ("Morceau ajouté".into(), false, Instant::now())
            }
            Err(e) => (format!("Import impossible : {e}"), true, Instant::now()),
        });
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attributes = Window::default_attributes()
            .with_title("Rythm Game")
            .with_inner_size(PhysicalSize::new(1600, 900))
            .with_min_inner_size(PhysicalSize::new(960, 540));
        if self.store.settings.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                log(&format!("fenêtre impossible : {e}"));
                return event_loop.exit();
            }
        };
        match Gfx::new(window.clone(), self.store.settings.vsync) {
            Ok(g) => {
                log(&format!("affichage : {}", g.adapter));
                self.gfx = Some(g);
            }
            Err(e) => {
                log(&format!("affichage impossible : {e}"));
                return event_loop.exit();
            }
        }
        self.window = Some(window);
        if let Some(b) = &self.bench {
            let Some(song) = self.songs.iter().position(|s| s.id == b.song) else {
                log(&format!("morceau {} inconnu", b.song));
                return event_loop.exit();
            };
            (self.song, self.chart) = (song, b.chart.min(self.songs[song].charts.len() - 1));
            let jitter = b.jitter_ms;
            self.start(Some(jitter));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(event_loop, &event.logical_key, event.repeat);
            }
            WindowEvent::CursorMoved { position, .. } => self.mouse_moved(position.x as f32, position.y as f32),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.press(event_loop),
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                if self.ui.drag.take().is_some() {
                    self.store.save_settings();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.scroll(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
            }),
            WindowEvent::DroppedFile(path) if matches!(self.screen, Screen::Menu) => self.import(&path),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| log(&format!("plantage : {info}"))));
    clock::raise_process_priority();
    let args: Vec<String> = std::env::args().collect();
    let bench = args.iter().position(|a| a == "--bench").map(|i| Bench {
        song: args.get(i + 1).cloned().unwrap_or("precision".into()),
        chart: args.get(i + 2).and_then(|v| v.parse().ok()).unwrap_or(0),
        jitter_ms: args.get(i + 3).and_then(|v| v.parse().ok()).unwrap_or(0),
        pause_ms: args.get(i + 4).and_then(|v| v.parse().ok()),
        paused: None,
    });
    let silent = args.iter().any(|a| a == "--silent");

    let mut store = Store::open(store::data_dir());
    let audio = Audio::start(store.settings.exclusive_audio(), silent);
    let sink = Sink::new(audio.shared.live.clone());
    let midi = MidiIn::start(sink.clone(), store.settings.midi_device.clone());
    let songs = store.songs();
    store.upgrade_scores(&songs);
    let mut app = App {
        window: None,
        gfx: None,
        audio,
        midi,
        sink,
        store,
        songs,
        screen: Screen::Menu,
        song: 0,
        chart: 0,
        option: 0,
        down: [false; 128],
        clock: SyncClock::default(),
        inputs: Vec::with_capacity(256),
        last_key: None,
        message: None,
        ui: Ui::default(),
        hand_cursor: false,
        mouse_moved: None,
        song_scroll: 0,
        wheel: 0.0,
        picked: Arc::default(),
        frames: Series::new(),
        input_latency: Series::new(),
        waits: Series::new(),
        submits: Series::new(),
        last_frame: 0,
        diagnostics: None,
        connected: None,
        midi_error: None,
        devices: Vec::new(),
        bench,
    };
    app.apply_settings();

    let result = EventLoop::new().and_then(|event_loop| {
        event_loop.set_control_flow(ControlFlow::Poll);
        event_loop.run_app(&mut app)
    });
    if let Err(e) = result {
        log(&format!("arrêt sur erreur : {e}"));
    }
}
