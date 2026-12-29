//! Petit synthétiseur additif : piano, basse, nappe et percussions, sans échantillons à charger.

use rythm_core::song::Voice as Kind;

const VOICES: usize = 128;
const PARTIALS: usize = 8;

#[derive(Clone, Copy, Default)]
struct Partial {
    re: f32,
    im: f32,
    cos: f32,
    sin: f32,
    amp: f32,
    decay: f32,
}

#[derive(Clone, Copy)]
struct Voice {
    id: u32,
    active: bool,
    live: bool,
    /// Touche relâchée, mais note tenue par la pédale.
    pedaled: bool,
    pitch: u8,
    partials: [Partial; PARTIALS],
    count: usize,
    noise: f32,
    noise_decay: f32,
    noise_tone: f32,
    noise_state: f32,
    attack: f32,
    attack_step: f32,
    gain: f32,
    release: f32,
    released: bool,
    pan: f32,
    age: u32,
}

const SILENT: Voice = Voice {
    id: 0,
    active: false,
    live: false,
    pedaled: false,
    pitch: 0,
    partials: [Partial { re: 0.0, im: 0.0, cos: 0.0, sin: 0.0, amp: 0.0, decay: 0.0 }; PARTIALS],
    count: 0,
    noise: 0.0,
    noise_decay: 0.0,
    noise_tone: 0.0,
    noise_state: 0.0,
    attack: 0.0,
    attack_step: 0.0,
    gain: 1.0,
    release: 0.0,
    released: false,
    pan: 0.5,
    age: 0,
};

pub struct Synth {
    rate: f32,
    voices: Box<[Voice; VOICES]>,
    next_id: u32,
    pedal: bool,
    rng: u32,
    reverb: Reverb,
    pub volume: f32,
    pub live_volume: f32,
}

impl Synth {
    pub fn new(rate: f32) -> Synth {
        Synth {
            rate,
            voices: Box::new([SILENT; VOICES]),
            next_id: 1,
            pedal: false,
            rng: 0x1234_5678,
            reverb: Reverb::new(rate),
            volume: 0.7,
            live_volume: 0.8,
        }
    }

    /// Multiplicateur par échantillon pour perdre 60 dB en `seconds`.
    fn decay(&self, seconds: f32) -> f32 {
        (-6.9 / (seconds * self.rate)).exp()
    }

    pub fn note_on(&mut self, kind: Kind, pitch: u8, velocity: u8) -> u32 {
        self.start(kind, pitch, velocity, false)
    }

    fn start(&mut self, kind: Kind, pitch: u8, velocity: u8, live: bool) -> u32 {
        let v = velocity as f32 / 127.0;
        let freq = 440.0 * 2f32.powf((pitch as f32 - 69.0) / 12.0);
        let mut n = SILENT;
        n.id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        n.active = true;
        n.live = live;
        n.pitch = pitch;
        n.pan = 0.5;
        let add = |n: &mut Voice, f: f32, amp: f32, decay: f32| {
            if n.count < PARTIALS && f < self.rate * 0.45 {
                let w = std::f32::consts::TAU * f / self.rate;
                n.partials[n.count] = Partial { re: 1.0, im: 0.0, cos: w.cos(), sin: w.sin(), amp, decay };
                n.count += 1;
            }
        };
        let (attack, release) = match kind {
            Kind::Piano => {
                n.pan = 0.3 + 0.4 * (pitch as f32 - 21.0) / 87.0;
                // Les graves sonnent longtemps, les aigus s'éteignent vite ; frapper fort ajoute des harmoniques.
                let sustain = 14.0 * 2f32.powf(-(pitch as f32 - 21.0) / 18.0) + 0.5;
                for k in 1..=PARTIALS {
                    let h = k as f32;
                    let stretch = (1.0 + 0.0004 * h * h).sqrt();
                    let amp = 0.30 * v.powf(1.4) / h.powf(1.1 + 1.5 * (1.0 - v));
                    add(&mut n, freq * h * stretch, amp, self.decay(sustain / (1.0 + 0.45 * (h - 1.0))));
                }
                n.noise = 0.05 * v * v;
                n.noise_decay = self.decay(0.03);
                n.noise_tone = 0.25;
                (0.0015, 0.22)
            }
            Kind::Bass => {
                for (h, a) in [(1.0, 0.42), (2.0, 0.16), (3.0, 0.07), (4.0, 0.03)] {
                    add(&mut n, freq * h, a * v, self.decay(3.0 / h));
                }
                (0.006, 0.12)
            }
            Kind::Pad => {
                n.pan = if pitch % 2 == 0 { 0.32 } else { 0.68 };
                for (h, a) in [(0.9985, 0.07), (1.0015, 0.07), (2.001, 0.03), (3.0, 0.012)] {
                    add(&mut n, freq * h, a * v, self.decay(30.0));
                }
                (0.25, 0.9)
            }
            Kind::Drums => match pitch {
                35 | 36 => {
                    add(&mut n, 52.0, 0.75 * v, self.decay(0.28));
                    add(&mut n, 96.0, 0.40 * v, self.decay(0.08));
                    (0.001, 1.0)
                }
                37..=40 => {
                    add(&mut n, 190.0, 0.22 * v, self.decay(0.12));
                    (n.noise, n.noise_decay, n.noise_tone) = (0.30 * v, self.decay(0.2), 0.7);
                    (0.0005, 1.0)
                }
                _ => {
                    // Charleston et cymbales.
                    let long = matches!(pitch, 46 | 49 | 51 | 57);
                    (n.noise, n.noise_decay, n.noise_tone) = (0.16 * v, self.decay(if long { 0.6 } else { 0.07 }), -1.0);
                    n.pan = 0.62;
                    (0.0003, 1.0)
                }
            },
        };
        n.attack_step = 1.0 / (attack * self.rate).max(1.0);
        n.release = self.decay(release);
        // La voix libre, sinon la plus ancienne déjà relâchée, sinon la plus ancienne.
        let slot = (0..VOICES)
            .find(|&i| !self.voices[i].active)
            .or_else(|| (0..VOICES).filter(|&i| self.voices[i].released).max_by_key(|&i| self.voices[i].age))
            .or_else(|| (0..VOICES).max_by_key(|&i| self.voices[i].age))
            .unwrap();
        self.voices[slot] = n;
        n.id
    }

    pub fn note_off(&mut self, id: u32) {
        if let Some(v) = self.voices.iter_mut().find(|v| v.active && v.id == id) {
            v.released = true;
        }
    }

    pub fn live_on(&mut self, pitch: u8, velocity: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.live && v.pitch == pitch) {
            v.released = true;
        }
        self.start(Kind::Piano, pitch, velocity, true);
    }

    pub fn live_off(&mut self, pitch: u8) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.live && v.pitch == pitch && !v.released) {
            if self.pedal {
                v.pedaled = true;
            } else {
                v.released = true;
            }
        }
    }

    pub fn live_pedal(&mut self, down: bool) {
        self.pedal = down;
        if !down {
            for v in self.voices.iter_mut().filter(|v| v.pedaled) {
                v.released = true;
            }
        }
    }

    pub fn release_all(&mut self) {
        self.pedal = false;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            v.released = true;
        }
    }

    /// Ajoute les voix à `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            let level = if v.live { self.live_volume } else { self.volume };
            let (left, right) = ((1.0 - v.pan) * 2.0 * level, v.pan * 2.0 * level);
            let mut peak = 0.0f32;
            for frame in out.chunks_exact_mut(2) {
                let mut s = 0.0;
                for p in &mut v.partials[..v.count] {
                    s += p.im * p.amp;
                    let re = p.re * p.cos - p.im * p.sin;
                    p.im = p.re * p.sin + p.im * p.cos;
                    p.re = re;
                    p.amp *= p.decay;
                }
                if v.noise > 1e-5 {
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 17;
                    self.rng ^= self.rng << 5;
                    let white = self.rng as i32 as f32 / i32::MAX as f32;
                    // Filtre : passe-bas pour un choc feutré, passe-haut (valeur négative) pour le métal.
                    let k = v.noise_tone.abs().min(0.5);
                    v.noise_state += k * (white - v.noise_state);
                    s += v.noise * if v.noise_tone < 0.0 { white - v.noise_state } else { v.noise_state };
                    v.noise *= v.noise_decay;
                }
                if v.attack < 1.0 {
                    v.attack = (v.attack + v.attack_step).min(1.0);
                }
                if v.released {
                    v.gain *= v.release;
                }
                s *= v.attack * v.gain;
                peak = peak.max(s.abs());
                frame[0] += s * left;
                frame[1] += s * right;
            }
            v.age += frames as u32;
            let energy: f32 = v.partials[..v.count].iter().map(|p| p.amp).sum::<f32>() + v.noise;
            if energy * v.gain < 1e-5 && peak < 1e-4 {
                v.active = false;
            }
        }
    }

    /// Réverbération légère et limiteur doux, une fois par tampon.
    pub fn finish(&mut self, out: &mut [f32]) {
        for f in out.chunks_exact_mut(2) {
            let (l, r) = self.reverb.process((f[0] + f[1]) * 0.5);
            for (s, wet) in f.iter_mut().zip([l, r]) {
                let x = *s + wet * 0.18;
                *s = x / (1.0 + x.abs().powi(3)).cbrt();
            }
        }
    }
}

struct Comb {
    buffer: Vec<f32>,
    at: usize,
    low: f32,
}

struct Reverb {
    combs: [Comb; 8],
}

impl Reverb {
    fn new(rate: f32) -> Reverb {
        // Durées sans rapport simple entre elles, pour éviter un son métallique.
        let ms = [29.7, 37.1, 41.1, 43.7, 31.3, 35.9, 39.7, 45.1];
        Reverb { combs: ms.map(|m| Comb { buffer: vec![0.0; (m * rate / 1000.0) as usize], at: 0, low: 0.0 }) }
    }

    fn process(&mut self, x: f32) -> (f32, f32) {
        let mut sum = [0.0; 2];
        for (i, c) in self.combs.iter_mut().enumerate() {
            let y = c.buffer[c.at];
            c.low += 0.45 * (y - c.low);
            // Le petit terme constant évite les nombres dénormalisés, très lents.
            c.buffer[c.at] = x + c.low * 0.80 + 1e-18;
            c.at = (c.at + 1) % c.buffer.len();
            sum[i / 4] += y * 0.25;
        }
        (sum[0], sum[1])
    }
}
