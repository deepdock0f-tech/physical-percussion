//! PLACEHOLDER sound: a few decaying sine modes and a decaying noise band per instrument, so that the key layout,
//! rolls and routing can be tried in a DAW before the physical models exist. The numbers are rough guesses with no
//! measurement behind them (class D). This is not a physical model and is to be replaced instrument by instrument.

use crate::keymap::Art;
use crate::kind::Kind;
use crate::model::{Model, Stroke};

const MAX_MODES: usize = 8;

#[derive(Clone, Copy)]
struct Mode { f: f64, t60: f64, amp: f64 }

struct Recipe { modes: &'static [(f64, f64, f64)], noise: f64, noise_t60: f64, noise_lp: f64 }

fn recipe(kind: Kind) -> Recipe {
    match kind {
        Kind::GranCassa => Recipe { modes: &[(48.0, 3.0, 1.0), (77.0, 2.2, 0.6), (103.0, 1.6, 0.4), (129.0, 1.2, 0.3)], noise: 0.08, noise_t60: 0.05, noise_lp: 0.2 },
        Kind::Snare => Recipe { modes: &[(185.0, 0.4, 1.0), (330.0, 0.3, 0.5), (420.0, 0.25, 0.4)], noise: 0.9, noise_t60: 0.35, noise_lp: 0.7 },
        Kind::Tomtom => Recipe { modes: &[(110.0, 0.9, 1.0), (178.0, 0.6, 0.5), (241.0, 0.5, 0.3)], noise: 0.1, noise_t60: 0.04, noise_lp: 0.4 },
        Kind::Triangle => Recipe { modes: &[(1180.0, 8.0, 0.5), (2950.0, 6.0, 0.6), (4870.0, 5.0, 0.5), (6700.0, 4.0, 0.4), (8300.0, 3.0, 0.3)], noise: 0.0, noise_t60: 0.01, noise_lp: 0.9 },
        Kind::SuspCymbal => Recipe { modes: &[(420.0, 6.0, 0.3), (612.0, 5.0, 0.3), (883.0, 5.0, 0.3), (1210.0, 4.0, 0.3), (1730.0, 4.0, 0.3), (2470.0, 3.0, 0.3), (3390.0, 3.0, 0.3), (4820.0, 2.5, 0.3)], noise: 0.5, noise_t60: 3.0, noise_lp: 0.8 },
        Kind::Piatti => Recipe { modes: &[(510.0, 4.0, 0.3), (744.0, 4.0, 0.3), (1060.0, 3.5, 0.3), (1490.0, 3.0, 0.3), (2130.0, 3.0, 0.3), (3020.0, 2.5, 0.3), (4180.0, 2.0, 0.3), (5600.0, 2.0, 0.3)], noise: 0.7, noise_t60: 2.5, noise_lp: 0.85 },
        Kind::Tamtam => Recipe { modes: &[(62.0, 15.0, 0.5), (97.0, 14.0, 0.4), (143.0, 12.0, 0.4), (211.0, 10.0, 0.3), (305.0, 9.0, 0.3), (447.0, 8.0, 0.2), (650.0, 6.0, 0.2), (930.0, 5.0, 0.2)], noise: 0.05, noise_t60: 0.5, noise_lp: 0.3 },
        Kind::Slapstick | Kind::SoundEffects => Recipe { modes: &[(900.0, 0.06, 0.5), (2300.0, 0.04, 0.3)], noise: 0.9, noise_t60: 0.08, noise_lp: 0.8 },
        Kind::Almglocken => Recipe { modes: &[(350.0, 1.0, 0.5), (740.0, 2.0, 0.4)], noise: 0.0, noise_t60: 0.1, noise_lp: 0.5 },
        Kind::SleighBells => Recipe { modes: &[(2600.0, 0.3, 0.4), (6850.0, 0.3, 0.4)], noise: 0.3, noise_t60: 0.3, noise_lp: 0.9 },
        Kind::WindMachine => Recipe { modes: &[(290.0, 0.3, 0.1)], noise: 0.9, noise_t60: 1.0, noise_lp: 0.3 },
        Kind::ThunderSheet => Recipe { modes: &[(250.0, 1.0, 0.4), (500.0, 1.0, 0.5)], noise: 0.5, noise_t60: 1.0, noise_lp: 0.3 },
        Kind::BellPlates => Recipe { modes: &[(2600.0, 0.3, 0.4), (6850.0, 0.3, 0.4)], noise: 0.3, noise_t60: 0.3, noise_lp: 0.9 },
        Kind::Castanets => Recipe { modes: &[(1700.0, 0.02, 1.0), (4900.0, 0.02, 0.4)], noise: 0.1, noise_t60: 0.01, noise_lp: 0.8 },
        Kind::Woodblocks => Recipe { modes: &[(1000.0, 0.15, 1.0), (2700.0, 0.1, 0.4)], noise: 0.1, noise_t60: 0.01, noise_lp: 0.8 },
        // a dull, short, non-metallic thud of wood on wood (Mahler: "dumpf ... nicht metallischem Charakter")
        Kind::Hammer => Recipe { modes: &[(85.0, 0.35, 1.0), (150.0, 0.25, 0.6), (270.0, 0.15, 0.4), (520.0, 0.08, 0.25)], noise: 0.5, noise_t60: 0.06, noise_lp: 0.5 },
        Kind::Tambourine => Recipe { modes: &[(300.0, 0.2, 0.4), (5200.0, 0.5, 0.3), (7100.0, 0.4, 0.3)], noise: 0.8, noise_t60: 0.6, noise_lp: 0.9 },
    }
}

pub struct Placeholder {
    kind: Kind,
    sr: f64,
    n: usize,
    base: [Mode; MAX_MODES],
    // per mode: complex state z and rotation c (|c| sets the decay)
    zr: [f64; MAX_MODES], zi: [f64; MAX_MODES],
    cr: [f64; MAX_MODES], ci: [f64; MAX_MODES],
    noise: f64, noise_env: f64, noise_k: f64, noise_lp: f64, lp: f64, rng: u64,
    recipe_noise: f64, recipe_noise_t60: f64,
    sleeping: bool,
}

/// Below this (−200 dB re full scale) a mode counts as silent.
const SILENT: f64 = 1e-10;

fn decay_per_sample(t60: f64, sr: f64) -> f64 { 10f64.powf(-3.0 / (t60.max(1e-3) * sr)) }

impl Placeholder {
    pub fn new(kind: Kind, size: u8, sr: f64) -> Self {
        let r = recipe(kind);
        // the recipe is for the usual size; another size only shifts the pitch (crude)
        let (s0, s) = (kind.size(kind.default_size()), kind.size(size));
        let fs = if s.diameter_cm <= 0.0 || s0.diameter_cm <= 0.0 { 1.0 }
            else if kind.is_plate() { (s.thickness / s0.thickness) * (s0.diameter_cm / s.diameter_cm).powi(2) }
            else { s0.diameter_cm / s.diameter_cm };
        let mut base = [Mode { f: 0.0, t60: 0.0, amp: 0.0 }; MAX_MODES];
        let n = r.modes.len().min(MAX_MODES);
        for (k, &(f, t60, amp)) in r.modes.iter().take(n).enumerate() { base[k] = Mode { f: f * fs, t60, amp }; }
        let mut p = Placeholder { kind, sr, n, base, zr: [0.0; MAX_MODES], zi: [0.0; MAX_MODES], cr: [0.0; MAX_MODES], ci: [0.0; MAX_MODES],
            noise: 0.0, noise_env: 0.0, noise_k: 0.0, noise_lp: r.noise_lp, lp: 0.0, rng: 0x2545F4914F6CDD1D,
            recipe_noise: r.noise, recipe_noise_t60: r.noise_t60, sleeping: true };
        p.set_decay(1.0, 1.0);
        p
    }

    /// Sets the decay of every mode to its t60 × `t_scale` (muting, damping) and the pitch to × `f_scale`.
    fn set_decay(&mut self, t_scale: f64, f_scale: f64) {
        for k in 0..self.n {
            let m = self.base[k];
            let f = (m.f * f_scale).min(0.45 * self.sr);
            let r = decay_per_sample(m.t60 * t_scale, self.sr);
            let w = 2.0 * std::f64::consts::PI * f / self.sr;
            self.cr[k] = r * w.cos(); self.ci[k] = r * w.sin();
        }
        self.noise_k = decay_per_sample(self.recipe_noise_t60 * t_scale, self.sr);
    }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

impl Model for Placeholder {
    fn strike(&mut self, s: Stroke) {
        // 0.75: every key at 127 stays under −1 dBFS (owner 2026-12-19: clipped)
        self.sleeping = false;
        let amp = 0.75 * s.vel.clamp(0.0, 1.0).powi(2);
        // articulation: only a crude difference in decay and pitch, enough to tell the keys apart
        let (t_scale, f_scale, noise) = match s.art {
            Art::Hit => (1.0, 1.0, 1.0),
            Art::Muted => (if self.kind.has_muted() { 0.12 } else { 1.0 }, 1.0, 0.6),
            Art::Extra(i) => match self.kind {
                Kind::Woodblocks => (1.0, if i == 0 { 0.75 } else { 1.0 }, 1.0), // low block
                _ => (1.0, [1.15, 1.3, 0.9, 1.6][i as usize % 4], [1.5, 0.5, 1.2, 0.3][i as usize % 4]),
            },
        };
        let t_scale = if s.hand { 0.12 * t_scale } else { t_scale };
        self.set_decay(t_scale, f_scale);
        // position: only a crude tilt (centre = more of the lowest mode, edge = more of the upper ones)
        let p = s.position.clamp(0.0, 1.0);
        for k in 0..self.n {
            // beater: harder = more of the upper modes (crude)
            let h = s.beater.hardness.clamp(0.0, 1.0);
            let tilt = if k == 0 { 1.5 - p } else { (0.5 + p) * (0.4 + 1.2 * h) };
            // in a roll a ringing mode is struck again before it has died away, so its level builds up (cymbals by
            // +12 dB): each roll stroke is scaled so that strokes at 14 /s keep the single hit's level even when they
            // add in phase, 1 − 10^(−3 / (14 t60))
            let roll = if s.in_roll { 1.0 - 10f64.powf(-3.0 / (14.0 * self.base[k].t60.max(1e-3))) } else { 1.0 };
            self.zr[k] += amp * roll * self.base[k].amp * tilt;
        }
        let roll = if s.in_roll { 1.0 - 10f64.powf(-3.0 / (14.0 * self.recipe_noise_t60.max(1e-3))) } else { 1.0 };
        self.noise_env += amp * roll * self.recipe_noise * noise * (0.3 + s.beater.hardness.clamp(0.0, 1.0));
    }
    fn damp(&mut self) { self.set_decay(0.03, 1.0); }
    fn silence(&mut self) {
        self.zr = [0.0; MAX_MODES]; self.zi = [0.0; MAX_MODES]; self.noise_env = 0.0; self.lp = 0.0;
        self.sleeping = true;
    }
    fn is_silent(&self) -> bool { self.sleeping }
    fn tick(&mut self) -> f64 {
        if self.sleeping { return 0.0; }
        let (mut y, mut big) = (0.0, 0.0f64);
        for k in 0..self.n {
            let (zr, zi) = (self.zr[k], self.zi[k]);
            self.zr[k] = zr * self.cr[k] - zi * self.ci[k];
            self.zi[k] = zr * self.ci[k] + zi * self.cr[k];
            y += self.zi[k];
            big = big.max(zr * zr + zi * zi);
        }
        if self.noise_env > 1e-6 {
            let w = self.rand();
            self.lp += self.noise_lp * (w - self.lp);
            self.noise = self.lp * self.noise_env;
            self.noise_env *= self.noise_k;
        } else {
            self.noise = 0.0;
            // the noise band's filter state stays: the next stroke's noise goes on from it
            if big < SILENT * SILENT { self.zr = [0.0; MAX_MODES]; self.zi = [0.0; MAX_MODES]; self.sleeping = true; }
        }
        0.25 * (y + self.noise)
    }
}
