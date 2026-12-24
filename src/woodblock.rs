//! Woodblocks: a physical model. docs/WOODBLOCK.md has the reasoning, the sources and the class of every value.
//!
//! - The block of maple, the air in its slot and the sound outside are worked out together beforehand (`woodblock_table`, from
//!   analysis/wb_modes.py). What is left is a few dozen damped vibrations with complex shares.
//! - The mallet is a ball that meets the top as Hertz describes it. The force follows from both: the top gives way and throws it back.
//! - A slot holds two blocks: the chosen one on C, the next larger one on F.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::kind::Beater;
use crate::modal::contact_force;
use crate::model::{Model, Stroke};
use crate::woodblock_table::{Pole, S0, S1, S2, S3, S4, SPOT};

/// samples between two looks at whether a block still sounds
const STEP: u32 = 32;
/// Hertz's 4/3 E' of maple across the grain under a small ball, without the 4/3 (Pa)
const MAPLE: f64 = 1.0e9;

/// Values that do not come from the block's geometry (docs/WOODBLOCK.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D: speed of the mallet (m/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// D: a stroke of a roll against a single one (speed): at 7 strokes a second in each hand the head swings 5 cm at the most
    pub roll: f64,
    /// D: how much the place varies from stroke to stroke (share of the length)
    pub vary: f64,
    /// D: loss in the mallet's head (s/m)
    pub lambda: f64,
    /// C: Tiny only: speed (m/s) below which the contact gets no longer (docs/WOODBLOCK.md §8c); 0 = Hertz alone
    pub tiny_v: f64,
    /// D: loss under a hand laid on (1/s)
    pub hand: f64,
    /// level only: output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self { Params { speed: 2.5, speed_e: 2.0, roll: 0.45, vary: 0.01, lambda: 0.3, tiny_v: 0.4, hand: 400.0, gain: 0.0141 } }
}

/// one block and the mallet on it
struct Block {
    poles: &'static [Pole], n: usize, h: f64, over: usize, linear_v: f64,
    // state, turn of one sample and of one step of the contact, what a constant force adds in such a step
    re: Vec<f64>, im: Vec<f64>, cr: Vec<f64>, ci: Vec<f64>, hr: Vec<f64>, hi: Vec<f64>, br: Vec<f64>, bi: Vec<f64>,
    // share at the struck place (into the state, out to the motion there) and of the sound
    wr: Vec<f64>, wi: Vec<f64>, pr: Vec<f64>, pi: Vec<f64>,
    touching: bool, silent: bool, x: f64, v: f64, m: f64, kc: f64, lambda: f64, comp: f64, d_prev: f64, force: f64, age: u32, count: u32, held: f64, hold: f64,
    /// sound directly with the force and with its rate (`direct`), and the force's sum over a sample and value at its start
    c0: f64, c1: f64, sum: f64,
}

impl Block {
    fn new(size: u8, sr: f64, p: &Params) -> Self {
        let all: &'static [Pole] = match size { 0 => &S0, 1 => &S1, 2 => &S2, 3 => &S3, _ => &S4 };
        // (in order of frequency)
        let n = all.iter().filter(|q| (q.f as f64) < 0.46 * sr).count(); let poles = &all[..n];
        let over = (192000.0 / sr).round().max(1.0) as usize; let h = 1.0 / sr / over as f64;
        let turn = |q: &Pole, t: f64| { let (a, r) = (std::f64::consts::TAU * q.f as f64 * t, (-(q.g as f64) * t).exp()); (r * a.cos(), r * a.sin()) };
        let (cr, ci) = poles.iter().map(|q| turn(q, 1.0 / sr)).unzip(); let (hr, hi): (Vec<f64>, Vec<f64>) = poles.iter().map(|q| turn(q, h)).unzip();
        // (e^{s h} - 1) / s with s = -g + i w
        let (br, bi) = poles.iter().zip(hr.iter().zip(&hi)).map(|(q, (&r, &i))| {
            let (a, b) = (-(q.g as f64), std::f64::consts::TAU * q.f as f64); let d = a * a + b * b;
            (((r - 1.0) * a + i * b) / d, (i * a - (r - 1.0) * b) / d)
        }).unzip();
        let z = || vec![0.0; n];
        Block { poles, n, h, over, linear_v: if size == 0 { p.tiny_v } else { 0.0 }, re: z(), im: z(), cr, ci, hr, hi, br, bi, wr: z(), wi: z(), pr: poles.iter().map(|q| 2.0 * p.gain * q.p.0 as f64).collect(), pi: poles.iter().map(|q| 2.0 * p.gain * q.p.1 as f64).collect(),
            touching: false, silent: true, x: 0.0, v: 0.0, m: 1.0, kc: 0.0, lambda: 0.0, comp: 0.0, d_prev: 0.0, force: 0.0, age: 0, count: 0, held: 1.0, hold: (-p.hand / sr).exp(), c0: 0.0, c1: 0.0, sum: 0.0 }
    }

    /// `x`: place along the top (share of the length from the middle)
    fn hit(&mut self, b: &Beater, x: f64, speed: f64, p: &Params) {
        let x = x.abs().min(SPOT[SPOT.len() - 1]); let i = SPOT.partition_point(|&y| y <= x).clamp(1, SPOT.len() - 1) - 1; let a = ((x - SPOT[i]) / (SPOT[i + 1] - SPOT[i])) as f32;
        for k in 0..self.n {
            let (u, w) = (self.poles[k].w[i], self.poles[k].w[i + 1]);
            self.wr[k] = (u.0 + a * (w.0 - u.0)) as f64; self.wi[k] = (u.1 + a * (w.1 - u.1)) as f64;
        }
        // stiffness of the head: 1 MPa (hardness 0) .. 4 GPa (1); nylon and hard wood are near the top
        let e = 1.0 / (1.0 / (1e6 * 10f64.powf(3.6 * b.hardness.clamp(0.0, 1.0))) + 1.0 / MAPLE);
        self.kc = 4.0 / 3.0 * e * (b.radius_mm * 1e-3).clamp(5e-4, 0.05).sqrt() * (self.linear_v / speed).max(1.0).sqrt(); self.m = (b.mass_g * 1e-3).max(1e-3); self.lambda = p.lambda;
        // displacement at the end of one step per newton during it, of both together: Re(2 i w w b)
        self.comp = 0.5 * self.h * self.h / self.m - 2.0 * (0..self.n).map(|k| { let (r, i) = (self.wr[k], self.wi[k]); 2.0 * r * i * self.br[k] + (r * r - i * i) * self.bi[k] }).sum::<f64>();
        self.direct();
        self.x = self.here(); self.v = speed; self.d_prev = 0.0; self.force = 0.0; self.age = 0; self.touching = true; self.silent = false; self.held = 1.0; self.count = STEP;
    }
    /// A slowly changing force makes next to no sound, but the poles alone leave a rest there (they answer rightly near and above their
    /// own frequencies). The value and the slope of that rest at 0 Hz are taken off: the first two terms of its series.
    fn direct(&mut self) {
        let (mut c0, mut c1) = (0.0, 0.0);
        for k in 0..self.n {
            let q = &self.poles[k]; let (a, b) = (std::f64::consts::TAU * q.f as f64, q.g as f64); let d = a * a + b * b;
            let (r, i) = (self.wr[k] * self.pr[k] - self.wi[k] * self.pi[k], self.wr[k] * self.pi[k] + self.wi[k] * self.pr[k]);
            let (r, i) = ((r * a + i * b) / d, (i * a - r * b) / d); c0 += r; // share / W, W = a + i b
            c1 += (i * a - r * b) / d;
        }
        self.c0 = c0; self.c1 = c1;
    }
    /// displacement at the struck place: 2 Re(i w z)
    fn here(&self) -> f64 { -2.0 * (0..self.n).map(|k| self.wr[k] * self.im[k] + self.wi[k] * self.re[k]).sum::<f64>() }

    /// one step with the mallet on the top
    fn meet(&mut self) {
        for k in 0..self.n { let (a, b) = (self.re[k], self.im[k]); self.re[k] = a * self.hr[k] - b * self.hi[k]; self.im[k] = a * self.hi[k] + b * self.hr[k]; }
        self.x += self.v * self.h;
        let d = self.x - self.here();
        let f = contact_force(d, self.comp, self.kc, 1.5, self.lambda, self.d_prev, self.h, self.force);
        self.d_prev = (d - self.comp * f).max(0.0); self.force = f;
        if f > 0.0 {
            for k in 0..self.n { let (r, i) = (self.wr[k] * f, self.wi[k] * f); self.re[k] += r * self.br[k] - i * self.bi[k]; self.im[k] += r * self.bi[k] + i * self.br[k]; }
            self.v -= f * self.h / self.m; self.x -= 0.5 * f * self.h * self.h / self.m;
        } else if d < 0.0 && self.v <= 0.0 { self.touching = false; }
    }
    fn quiet(&mut self) { self.re.fill(0.0); self.im.fill(0.0); self.touching = false; self.silent = true; self.held = 1.0; }

    fn tick(&mut self, sr: f64) -> f64 {
        if self.silent { return 0.0; }
        if self.count == 0 {
            // −140 dB
            if !self.touching && (0..self.n).map(|k| (self.pr[k].powi(2) + self.pi[k].powi(2)) * (self.re[k].powi(2) + self.im[k].powi(2))).sum::<f64>() < 1e-14 { self.quiet(); return 0.0; }
            self.count = STEP;
        }
        self.count -= 1;
        if self.touching {
            let before = self.force; self.sum = 0.0;
            for _ in 0..self.over { if self.touching { self.meet(); self.sum += self.force; } else { self.force = 0.0; self.free_step(); } }
            let straight = self.c0 * self.sum / self.over as f64 + self.c1 * (self.force - before) * sr;
            self.age += 1; if self.age as f64 > 8e-3 * sr { self.touching = false; }
            return straight - (0..self.n).map(|k| self.pr[k] * self.im[k] + self.pi[k] * self.re[k]).sum::<f64>();
        }
        let n = self.n; let mut y = 0.0;
        let (re, im, c, s, p, q) = (&mut self.re[..n], &mut self.im[..n], &self.cr[..n], &self.ci[..n], &self.pr[..n], &self.pi[..n]);
        for k in 0..n {
            let (a, b) = (re[k] * self.held, im[k] * self.held);
            re[k] = a * c[k] - b * s[k]; im[k] = a * s[k] + b * c[k]; y -= p[k] * im[k] + q[k] * re[k];
        }
        y
    }
    fn free_step(&mut self) { for k in 0..self.n { let (a, b) = (self.re[k], self.im[k]); self.re[k] = a * self.hr[k] - b * self.hi[k]; self.im[k] = a * self.hi[k] + b * self.hr[k]; } }
}

pub struct Woodblocks { p: Params, sr: f64, blocks: [Block; 2], rng: u64 }

impl Woodblocks {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        // the largest has no larger neighbour: both keys strike the same size
        Woodblocks { blocks: [Block::new(size.min(4), sr, &p), Block::new((size + 1).min(4), sr, &p)], p, sr, rng: 0x9E37_79B9_7F4A_7C15 }
    }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
}

impl Model for Woodblocks {
    fn strike(&mut self, s: Stroke) {
        let which = matches!(s.art, Art::Extra(0)) as usize;
        let speed = self.p.speed * s.vel.clamp(0.0, 1.0).powf(self.p.speed_e) * if s.in_roll { self.p.roll } else { 1.0 };
        if speed <= 0.0 { return; }
        // 0 the middle, 0.5 the usual place, a little beside it, 1 the end, over solid wood
        let pos = s.position.clamp(0.0, 1.0); let x = if pos < 0.5 { 0.16 * pos } else { 0.08 + 0.8 * (pos - 0.5) } + self.p.vary * self.rnd();
        let p = self.p; self.blocks[which].hit(&s.beater, x, speed, &p);
    }
    fn damp(&mut self) { for b in &mut self.blocks { b.held = b.hold; } }
    fn silence(&mut self) { for b in &mut self.blocks { b.quiet(); } }
    fn is_silent(&self) -> bool { self.blocks.iter().all(|b| b.silent) }
    fn tick(&mut self) -> f64 { let sr = self.sr; self.blocks[0].tick(sr) + self.blocks[1].tick(sr) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(art: Art, vel: f64, b: usize, pos: f64) -> Stroke { Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: pos, beater: Kind::Woodblocks.beaters()[b], muffle: false, hand: false } }
    fn still() -> Params { Params { vary: 0.0, ..Params::default() } }
    fn run(t: &mut Woodblocks, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }
    fn line(x: &[f64], f: f64) -> f64 {
        let w = std::f64::consts::TAU * f / SR;
        let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| (a + v * (w * i as f64).cos(), b + v * (w * i as f64).sin()));
        (a * a + b * b).sqrt()
    }
    /// frequency of the strongest part between 500 and 3000 Hz
    fn pitch(x: &[f64]) -> f64 { (100..600).map(|i| 5.0 * i as f64).max_by(|&a, &b| line(x, a).total_cmp(&line(x, b))).unwrap() }

    /// what still rings 6 to 22 ms after the stroke, against the owner's recordings, softer strokes (docs/WOODBLOCK.md §8), within 2 %
    #[test]
    fn sounds_at_the_recorded_pitches() {
        for (size, f) in [(0, 1633.0), (1, 1507.0), (2, 1119.0), (3, 1008.0), (4, 780.0)] {
            let mut t = Woodblocks::with(size, SR, still()); t.strike(st(Art::Hit, 0.35, 0, 0.5)); run(&mut t, 0.006); let p = pitch(&run(&mut t, 0.016));
            assert!((p / f - 1.0).abs() < 0.02, "size {size}: {p} Hz, recorded {f}");
        }
    }
    /// a soft stroke must not leave the block's own sound out: a force lasting T hardly moves what vibrates at 1.5 / T (docs/WOODBLOCK.md §8a)
    #[test]
    fn a_soft_stroke_still_rings() {
        // (Tiny also in the softest rolls)
        for (size, vel, in_roll) in (0..5).flat_map(|s| [0.35, 0.5, 0.7, 1.0].map(|v| (s, v, false))).chain([0.2, 0.28, 0.35, 0.43, 0.55].map(|v| (0, v, true))) {
            let mut t = Woodblocks::with(size, SR, still()); t.strike(Stroke { in_roll, ..st(Art::Hit, vel, 0, 0.5) }); let x = run(&mut t, 0.014);
            let from = x.iter().position(|v| v.abs() > 0.05 * x.iter().fold(0.0, |m: f64, v| m.max(v.abs()))).unwrap(); let e = |x: &[f64]| x.iter().map(|v| v * v).sum::<f64>();
            let d = 10.0 * (e(&x[from + 192..]) / e(&x[from..from + 192])).log10(); assert!(d > -8.5, "size {size} velocity {vel} roll {in_roll}: {d} dB");
        }
    }
    #[test]
    fn stays_finite_and_below_full_scale() {
        for sr in [44100.0, 96000.0] { for size in 0..5 { for b in 0..4 { for pos in [0.0, 0.5, 1.0] { for art in [Art::Hit, Art::Extra(0)] {
            let mut t = Woodblocks::new(size, sr); let mut p = 0f64;
            for i in 0..(sr * 0.5) as usize {
                if i % 2000 == 0 { t.strike(st(art, 1.0, b, pos)); }
                let x = t.tick(); assert!(x.is_finite()); p = p.max(x.abs());
            }
            assert!(p > 0.002 && p < 1.5, "{sr} size {size} beater {b} pos {pos} {art:?}: {p}");
        } } } } }
    }
    /// the sound carries less energy than the mallet brings (sound over the half space above the table)
    #[test]
    fn radiates_less_than_the_mallet_brings() {
        for size in 0..5 { for b in 0..4 { for vel in [0.4, 1.0] {
            let p = still(); let mut t = Woodblocks::with(size, SR, p); t.strike(st(Art::Hit, vel, b, 0.0));
            let out = std::f64::consts::TAU * run(&mut t, 0.3).iter().map(|v| (v / p.gain).powi(2)).sum::<f64>() / SR / 413.0;
            let brought = 0.5 * Kind::Woodblocks.beaters()[b].mass_g * 1e-3 * (p.speed * vel.powf(p.speed_e)).powi(2);
            assert!(out < brought, "size {size} beater {b}: {out} of {brought} J");
        } } }
    }
    /// the same stroke at two sample rates
    #[test]
    fn does_not_depend_on_the_sample_rate() {
        let e = |sr: f64| { let mut t = Woodblocks::with(2, sr, still()); t.strike(st(Art::Hit, 0.6, 0, 0.5)); (0..(0.2 * sr) as usize).map(|_| t.tick().powi(2)).sum::<f64>() / sr };
        assert!((e(48000.0) / e(96000.0) - 1.0).abs() < 0.02, "{} {}", e(48000.0), e(96000.0));
    }
    #[test]
    fn louder_with_velocity_and_brighter_with_a_harder_mallet() {
        let x = |v, b| { let mut t = Woodblocks::with(2, SR, still()); t.strike(st(Art::Hit, v, b, 0.5)); run(&mut t, 0.1) };
        let l: Vec<f64> = [0.1, 0.3, 0.6, 1.0].iter().map(|&v| rms(&x(v, 0))).collect(); assert!(l.windows(2).all(|w| w[1] > 1.5 * w[0]), "{l:?}");
        let high = |b| { let x = x(0.6, b); let sum = |a: usize, b: usize| (a..b).map(|i| line(&x, 50.0 * i as f64).powi(2)).sum::<f64>(); sum(40, 160) / sum(10, 40) }; // above 2 kHz against below
        assert!(high(1) < high(0) && high(0) < high(2), "{} {} {}", high(1), high(0), high(2));
    }
    /// F is the next larger, lower block; the largest has none
    #[test]
    fn the_second_key_is_the_lower_block() {
        let p = |size, art| { let mut t = Woodblocks::with(size, SR, still()); t.strike(st(art, 0.53, 0, 0.5)); pitch(&run(&mut t, 0.03)) };
        for s in 0..4 { assert!(p(s, Art::Extra(0)) < 0.95 * p(s, Art::Hit)); assert_eq!(p(s, Art::Extra(0)), p(s + 1, Art::Hit)); }
        assert_eq!(p(4, Art::Extra(0)), p(4, Art::Hit));
    }
    #[test]
    fn a_hand_stops_it_and_it_falls_silent() {
        let left = |hand: bool| { let mut t = Woodblocks::with(4, SR, still()); t.strike(st(Art::Hit, 0.7, 0, 0.5)); run(&mut t, 0.02); if hand { t.damp(); } run(&mut t, 0.02); rms(&run(&mut t, 0.02)) };
        assert!(left(true) < 0.01 * left(false));
        let mut t = Woodblocks::new(4, SR); assert!(t.is_silent()); t.strike(st(Art::Hit, 1.0, 0, 0.5)); assert!(!t.is_silent()); run(&mut t, 1.0); assert!(t.is_silent());
        t.strike(st(Art::Hit, 1.0, 0, 0.5)); t.silence(); assert_eq!(t.tick(), 0.0);
    }
}
