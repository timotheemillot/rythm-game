//! Réglages, morceaux et scores, enregistrés sur le disque.

use crate::audio::Mode;
use rythm_core::{
    compose, import,
    judge::Totals,
    replay::{Replay, RULES},
    song::Song,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Vertical,
    Partition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub view: View,
    pub midi_device: Option<String>,
    /// Nombre de touches du clavier, pour signaler les niveaux trop larges.
    pub keyboard_keys: u8,
    /// Le jeu produit le son du piano (inutile si le clavier a ses propres sons).
    pub piano_sound: bool,
    pub audio_mode: Mode,
    pub backing_volume: u32,
    pub piano_volume: u32,
    /// Durée visible à l'écran, en ms : plus petit = défilement plus rapide.
    pub scroll_ms: u32,
    /// Retranché à l'heure des frappes, en ms.
    pub input_offset_ms: i32,
    /// Avance (+) ou retarde (−) l'affichage par rapport au son, en ms.
    pub visual_offset_ms: i32,
    pub vsync: bool,
    pub fullscreen: bool,
    pub health_bar: bool,
    pub note_names: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            view: View::Vertical,
            midi_device: None,
            keyboard_keys: 88,
            piano_sound: false,
            audio_mode: Mode::Auto,
            backing_volume: 70,
            piano_volume: 80,
            scroll_ms: 1400,
            input_offset_ms: 0,
            visual_offset_ms: 0,
            vsync: false,
            fullscreen: false,
            health_bar: false,
            note_names: true,
        }
    }
}

impl Settings {
    pub fn exclusive_audio(&self) -> bool {
        match self.audio_mode {
            Mode::Auto => self.piano_sound,
            Mode::Shared => false,
            Mode::Exclusive => true,
        }
    }

    /// Étendue du clavier du joueur, selon les tailles courantes.
    pub fn keyboard_range(&self) -> (u8, u8) {
        match self.keyboard_keys {
            76 => (28, 103),
            73 => (28, 100),
            61 => (36, 96),
            49 => (36, 84),
            37 => (48, 84),
            25 => (48, 72),
            _ => (21, 108),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub date: u64,
    pub score: u32,
    pub accuracy: f64,
    pub totals: Totals,
    pub mean_ms: f64,
    pub spread_ms: f64,
    pub failed: bool,
    pub replay: String,
}

pub struct Store {
    pub dir: PathBuf,
    pub settings: Settings,
    scores: HashMap<String, Vec<Record>>,
}

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            // On garde le fichier illisible de côté au lieu de l'écraser à la prochaine sauvegarde.
            log(&format!("{} illisible : {e}", path.display()));
            let _ = fs::rename(path, path.with_extension("illisible"));
            None
        }
    }
}

/// Écrit à côté puis remplace, pour ne jamais laisser un fichier à moitié écrit.
fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, text)?;
    fs::rename(temp, path)
}

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("RYTHM_GAME_DATA") {
        return d.into();
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    base.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("rythm-game")
}

pub fn log(text: &str) {
    eprintln!("{text}");
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("journal.txt")) {
        let _ = writeln!(f, "[{}] {text}", unix_time());
    }
}

fn unix_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Identifie un niveau dans la table des scores ; change si ses notes ou les règles changent.
pub fn score_key(song: &Song, chart: usize) -> String {
    use std::cell::RefCell;
    // Compiler un morceau à chaque image serait trop lent : on garde l'empreinte.
    thread_local!(static CACHE: RefCell<HashMap<(String, usize), String>> = RefCell::default());
    CACHE.with(|m| {
        m.borrow_mut()
            .entry((song.id.clone(), chart))
            .or_insert_with(|| key_for_rules(song, chart, song.compile(chart).hash, RULES))
            .clone()
    })
}

fn key_for_rules(song: &Song, chart: usize, hash: u64, rules: u32) -> String {
    format!("{}/{}/{hash:016x}/r{rules}", song.id, song.charts[chart].name)
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        for d in ["morceaux", "parties"] {
            if let Err(e) = fs::create_dir_all(dir.join(d)) {
                log(&format!("dossier de données inaccessible : {e}"));
            }
        }
        let settings = load(&dir.join("reglages.json")).unwrap_or_default();
        let scores = load(&dir.join("scores.json")).unwrap_or_default();
        Store { dir, settings, scores }
    }

    pub fn save_settings(&self) {
        let text = serde_json::to_string_pretty(&self.settings).expect("réglages sérialisables");
        if let Err(e) = save(&self.dir.join("reglages.json"), &text) {
            log(&format!("réglages non enregistrés : {e}"));
        }
    }

    pub fn songs(&self) -> Vec<Arc<Song>> {
        let mut songs = compose::builtin();
        let mut paths: Vec<_> = fs::read_dir(self.dir.join("morceaux")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let result = match p.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
                Some("json") => fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| {
                    let mut song = Song::from_json(&t)?;
                    import::refresh_levels(&mut song);
                    Ok(song)
                }),
                Some("mid" | "midi") => read_midi(&p),
                _ => continue,
            };
            match result {
                Ok(s) if songs.iter().all(|o| o.id != s.id) => songs.push(s),
                Ok(_) => {}
                Err(e) => log(&format!("{} ignoré : {e}", p.display())),
            }
        }
        songs.into_iter().map(Arc::new).collect()
    }

    /// Importe un fichier MIDI ou un morceau du jeu. Renvoie son identifiant.
    pub fn import(&self, path: &Path) -> Result<String, String> {
        let is_json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let song = if is_json {
            Song::from_json(&fs::read_to_string(path).map_err(|e| e.to_string())?)?
        } else {
            read_midi(path)?
        };
        let file: String = song.id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        save(&self.dir.join("morceaux").join(file + ".json"), &song.to_json()).map_err(|e| e.to_string())?;
        Ok(song.id)
    }

    /// Recalcule avec les règles actuelles les scores obtenus avec les précédentes, à partir des parties
    /// enregistrées. Les anciens scores restent dans le fichier.
    pub fn upgrade_scores(&mut self, songs: &[Arc<Song>]) {
        if RULES < 2 || !self.scores.keys().any(|k| k.ends_with(&format!("/r{}", RULES - 1))) {
            return;
        }
        let mut changed = false;
        for song in songs {
            for chart in 0..song.charts.len() {
                let compiled = song.compile(chart);
                let key = key_for_rules(song, chart, compiled.hash, RULES);
                let Some(old) = self.scores.get(&key_for_rules(song, chart, compiled.hash, RULES - 1)) else { continue };
                if self.scores.contains_key(&key) {
                    continue;
                }
                let mut list: Vec<Record> = old
                    .iter()
                    .filter(|r| !r.failed)
                    .filter_map(|r| {
                        let text = fs::read_to_string(self.dir.join("parties").join(&r.replay)).ok()?;
                        let replay = Replay { rules: RULES, ..serde_json::from_str(&text).ok()? };
                        let j = replay.run(&compiled).ok()?;
                        Some(Record { score: j.score(), accuracy: j.accuracy(), totals: j.totals, ..r.clone() })
                    })
                    .collect();
                list.sort_by_key(|r| std::cmp::Reverse(r.score));
                if !list.is_empty() {
                    self.scores.insert(key, list);
                    changed = true;
                }
            }
        }
        if changed {
            let text = serde_json::to_string(&self.scores).expect("scores sérialisables");
            if let Err(e) = save(&self.dir.join("scores.json"), &text) {
                log(&format!("scores non enregistrés : {e}"));
            }
        }
    }

    pub fn best(&self, key: &str) -> Option<&Record> {
        self.scores.get(key)?.first()
    }

    /// Enregistre un score et sa partie. Renvoie vrai si c'est un record.
    pub fn add_score(&mut self, key: &str, mut record: Record, replay: &Replay) -> bool {
        record.date = unix_time();
        record.replay = format!("{}-{:016x}.json", record.date, replay.hash);
        let text = serde_json::to_string(replay).expect("partie sérialisable");
        let mut result = save(&self.dir.join("parties").join(&record.replay), &text);
        let list = self.scores.entry(key.to_string()).or_default();
        let is_best = !record.failed && list.first().is_none_or(|b| b.failed || record.score > b.score);
        list.push(record);
        list.sort_by_key(|r| (r.failed, std::cmp::Reverse(r.score)));
        list.truncate(50);
        let text = serde_json::to_string(&self.scores).expect("scores sérialisables");
        result = result.and(save(&self.dir.join("scores.json"), &text));
        if let Err(e) = result {
            log(&format!("score non enregistré : {e}"));
        }
        is_best
    }

    /// Ajoute une ligne au journal des mesures, à comparer d'une séance à l'autre.
    pub fn add_measure(&self, line: &serde_json::Value) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.dir.join("mesures.jsonl")) {
            let _ = writeln!(f, "{line}");
        }
    }
}

fn read_midi(path: &Path) -> Result<Song, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let name = path.file_stem().map_or("Sans titre".into(), |n| n.to_string_lossy().replace('_', " "));
    import::import(&bytes, &name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rythm-game-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn scores_survive_a_restart_and_stay_sorted() {
        let dir = temp("scores");
        let replay = Replay { rules: 1, song: "s".into(), chart: "c".into(), hash: 1, events: vec![] };
        let record = |score, failed| Record {
            date: 0, score, accuracy: 0.5, totals: Totals::default(), mean_ms: 0.0, spread_ms: 0.0, failed, replay: String::new(),
        };
        let mut s = Store::open(dir.clone());
        assert!(!s.add_score("k", record(999, true), &replay));
        assert!(s.add_score("k", record(500, false), &replay));
        assert!(!s.add_score("k", record(400, false), &replay));
        assert!(s.add_score("k", record(600, false), &replay));
        assert_eq!(Store::open(dir.clone()).best("k").unwrap().score, 600);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn records_are_recomputed_when_the_rules_change() {
        let dir = temp("regles");
        let song = Arc::new(compose::builtin().remove(0));
        let compiled = song.compile(0);
        // La première note bien jouée, avec une fausse note juste avant.
        let n = compiled.notes[0];
        let events = vec![(n.start - 1000, n.pitch + 1, 80), (n.start, n.pitch, 80)];
        let replay = Replay { rules: RULES - 1, song: song.id.clone(), chart: song.charts[0].name.clone(), hash: compiled.hash, events };
        let mut s = Store::open(dir.clone());
        let old = Record {
            date: 0, score: 3, accuracy: 0.1, totals: Totals::default(), mean_ms: 0.0, spread_ms: 0.0, failed: false, replay: String::new(),
        };
        s.add_score(&key_for_rules(&song, 0, compiled.hash, RULES - 1), old, &replay);
        s.upgrade_scores(std::slice::from_ref(&song));
        let best = Store::open(dir.clone()).best(&score_key(&song, 0)).unwrap().clone();
        assert_eq!((best.totals.tiers[0], best.totals.ghosts), (1, 1));
        assert!(best.score > 3);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imported_midi_files_stay_in_the_list() {
        let dir = temp("import");
        fs::create_dir_all(&dir).unwrap();
        // Un fichier MIDI minimal : do central, une noire.
        let midi = [&b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c"[..], &[0, 0x90, 60, 80, 0x60, 0x80, 60, 0, 0, 0xFF, 0x2F, 0]].concat();
        fs::write(dir.join("mon_air.mid"), midi).unwrap();
        fs::write(dir.join("faux.mid"), "rien").unwrap();
        let s = Store::open(dir.clone());
        let id = s.import(&dir.join("mon_air.mid")).unwrap();
        assert!(s.import(&dir.join("faux.mid")).is_err());
        let songs = Store::open(dir.clone()).songs();
        assert_eq!(songs.iter().find(|s| s.id == id).unwrap().title, "mon air");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn broken_or_old_settings_do_not_block_the_game() {
        let dir = temp("reglages");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("reglages.json"), r#"{"scroll_ms": 900, "inconnu": 1}"#).unwrap();
        let s = Store::open(dir.clone());
        assert_eq!((s.settings.scroll_ms, s.settings.keyboard_keys), (900, 88));
        fs::write(dir.join("reglages.json"), "{{{").unwrap();
        assert_eq!(Store::open(dir.clone()).settings.scroll_ms, 1400);
        assert!(dir.join("reglages.illisible").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
