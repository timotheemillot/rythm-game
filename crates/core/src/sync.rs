//! Relie l'horloge de l'ordinateur à celle de la carte son.
//!
//! Les deux dérivent l'une par rapport à l'autre (jusqu'à quelques dizaines de ms sur un morceau).
//! Chaque relevé dit « à tel instant de l'ordinateur, la carte son jouait telle position » ; on lisse
//! l'écart pour que le défilement reste régulier malgré le bruit de mesure.

use crate::Us;

#[derive(Clone, Debug, Default)]
pub struct SyncClock {
    offset: Option<f64>,
    /// Écart du dernier relevé par rapport à l'estimation, en µs.
    pub last_error: f64,
    pub resyncs: u32,
}

const SMOOTHING: f64 = 0.03;
/// Au-delà, ce n'est plus du bruit mais une coupure du son : on se recale d'un coup.
const JUMP_US: f64 = 30_000.0;

impl SyncClock {
    pub fn feed(&mut self, host_ns: i64, media_us: f64) {
        let measured = media_us - host_ns as f64 / 1000.0;
        match self.offset {
            None => self.offset = Some(measured),
            Some(o) => {
                self.last_error = measured - o;
                if self.last_error.abs() > JUMP_US {
                    self.offset = Some(measured);
                    self.resyncs += 1;
                } else {
                    self.offset = Some(o + self.last_error * SMOOTHING);
                }
            }
        }
    }

    /// Position de la carte son à un instant de l'ordinateur.
    pub fn media_at(&self, host_ns: i64) -> Option<Us> {
        self.offset.map(|o| (host_ns as f64 / 1000.0 + o).round() as Us)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 5 minutes, dérive de 100 ppm et ±1 ms de bruit : l'erreur doit rester sous 0,5 ms.
    #[test]
    fn follows_drift_and_filters_noise() {
        let mut clock = SyncClock::default();
        let mut seed = 1u32;
        for i in 0..30_000i64 {
            let host_us = i * 10_000;
            let truth = host_us as f64 * 1.0001 + 5_000.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 16) as f64 / 65_535.0 * 2_000.0 - 1_000.0;
            clock.feed(host_us * 1000, truth + noise);
            if i > 300 {
                let err = clock.media_at(host_us * 1000).unwrap() as f64 - truth;
                assert!(err.abs() < 500.0, "erreur {err} µs au relevé {i}");
            }
        }
        assert_eq!(clock.resyncs, 0);
    }

    #[test]
    fn resyncs_after_a_dropout() {
        let mut clock = SyncClock::default();
        clock.feed(0, 0.0);
        clock.feed(10_000_000, 10_000.0 - 80_000.0);
        assert_eq!(clock.media_at(10_000_000), Some(-70_000));
        assert_eq!(clock.resyncs, 1);
    }
}
