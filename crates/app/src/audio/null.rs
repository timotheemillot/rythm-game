//! Sortie muette : même déroulement qu'une carte son, sur l'horloge de l'ordinateur.

use super::Engine;
use crate::clock::now_ns;
use std::time::Duration;

const RATE: f64 = 48_000.0;
const BLOCK: usize = 480;

/// Tourne pendant `seconds`, ou sans fin.
pub fn run(engine: &mut Engine, seconds: Option<f64>) {
    let description = engine.shared.description.lock().unwrap().clone();
    engine.open(RATE, description);
    let start = now_ns();
    let mut buffer = [0.0f32; BLOCK * 2];
    let mut written = 0.0;
    loop {
        let played = (now_ns() - start) as f64 / 1e9;
        if seconds.is_some_and(|s| played > s) || engine.should_close() {
            return;
        }
        while written < played + 2.0 * BLOCK as f64 / RATE {
            engine.render(&mut buffer);
            written += BLOCK as f64 / RATE;
        }
        engine.report(now_ns(), (now_ns() - start) as f64 / 1e9);
        std::thread::sleep(Duration::from_millis(5));
    }
}
