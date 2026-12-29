//! Mesures de fluidité et de latence.

/// Les dernières valeurs d'une mesure, en µs.
pub struct Series {
    values: Vec<u32>,
    at: usize,
    pub count: u64,
    pub max: u32,
}

#[derive(Clone, Copy, Default)]
pub struct Summary {
    pub median_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
}

const KEEP: usize = 8192;

impl Series {
    pub fn new() -> Series {
        Series { values: Vec::with_capacity(KEEP), at: 0, count: 0, max: 0 }
    }

    pub fn push(&mut self, us: i64) {
        let v = us.clamp(0, u32::MAX as i64) as u32;
        self.count += 1;
        self.max = self.max.max(v);
        if self.values.len() < KEEP {
            self.values.push(v);
        } else {
            self.values[self.at] = v;
            self.at = (self.at + 1) % KEEP;
        }
    }

    pub fn clear(&mut self) {
        self.values.clear();
        (self.at, self.count, self.max) = (0, 0, 0);
    }

    pub fn summary(&self) -> Summary {
        if self.values.is_empty() {
            return Summary::default();
        }
        let mut v = self.values.clone();
        v.sort_unstable();
        let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize] as f64 / 1000.0;
        Summary { median_ms: at(0.5), p99_ms: at(0.99), max_ms: self.max as f64 / 1000.0 }
    }
}
