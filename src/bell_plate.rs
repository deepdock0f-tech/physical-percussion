//! Bell plates: a physical model. docs/BELL_PLATE.md has the reasoning, the sources and the class of every value.
//!
//! - 12 aluminium plates (C2 to B2: the low bells; owner 2026-12-26), each hung from two cords. Their free vibrations, the sound these send out and what that costs
//!   them are worked out beforehand (`bell_plate_table`, from analysis/bp_modes.py).
//! - The mallet is a ball with a head that stiffens as it is pressed in. The force follows from both: the plate gives way and throws it back.
//! - While the mallet pushes, the plate also moves as a whole. That sends out a short thump, which belongs to the stroke (`Thump`).
//! - The key chooses the plate (`Model::pick`). Every plate rings on by itself, also under the next stroke.
//!
//! `new` allocates; everything else does not.

use crate::bell_plate_table::{Plate, CORD, PLACES, PLATE, PLATES, SHAPE};
use crate::kind::Beater;
use crate::modal::contact_force;
use crate::model::{Model, Stroke};
use crate::simd::{Lanes, F4};

/// samples between two looks at the hand and at what still sounds
const STEP: u32 = 32;
/// the plate moved as a whole: to and fro, and turned about its two middle lines
const WHOLE: usize = 3;
/// where the table's strokes go: beside the middle line by this share of half the width, and further out towards the edge
fn beside(y: f64) -> f64 { 0.10 + 0.15 * y }

/// Values that do not come from the plate's geometry (docs/BELL_PLATE.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// C: rubbing of the two cords in their holes (kg/s, both together)
    pub cord: f64,
    /// C: loss that is the same for all modes (1/s): warmth, air, the frame
    pub base: f64,
    /// D: hands and body laid on the plate (kg/s at 100 Hz), and the growth with frequency (exponent)
    pub hand: f64, pub hand_f: f64,
    /// D: time they take to close or let go (s)
    pub hand_t: f64,
    /// D: speed of the mallet (m/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// D: how much the place varies from stroke to stroke (share of half the length)
    pub vary: f64,
    /// C: how the head stiffens as it is pressed in (exponent; 1.5 would be Hertz's ball, which sounds too hard at the first moment)
    pub alpha: f64,
    /// C: the thump of the stroke, as a multiple of what the plate alone would send out (docs/BELL_PLATE.md §8)
    pub thump: f64,
    /// D: loss in the mallet's head (s/m)
    pub lambda: f64,
    /// level only: output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self { Params { cord: 8.7, base: 0.06, hand: 150.0, hand_f: 0.3, hand_t: 0.05, speed: 3.5, speed_e: 1.6, vary: 0.02, alpha: 2.3, thump: 2.5, lambda: 0.25, gain: 0.0141 } }
}

/// Young's modulus of a mallet's head (Pa): 0.1 MPa (hardness 0: foam under cloth) .. 100 GPa (1: brass)
fn modulus(hardness: f64) -> f64 { 1e5 * 10f64.powf(6.0 * hardness.clamp(0.0, 1.0)) }

/// The sound of the plate moved to and fro as a whole: pressure (Pa at 1 m) from its velocity. Air gets round the edges of a slow
/// plate, so below w0 it rises with the square of the frequency, above it is level. Fitted to the calculation for a hanging plate
/// (analysis/bp_modes.py, `hanging`; docs/BELL_PLATE.md §3), the same for all sizes when frequency times length is the same.
struct Thump { a1: f64, a2: f64, b: f64, x: [f64; 2], y: [f64; 2] }
impl Thump {
    /// w0 L / c, the resonance's Q, and Pa per m/s at 1 m for a plate 1 m long, far above w0
    const FIT: (f64, f64, f64) = (5.9, 1.17, 271.0);
    fn new(length: f64, sr: f64, gain: f64) -> Self {
        let (s, c) = (Self::FIT.0 * 343.2 / length / sr).sin_cos(); let al = s / (2.0 * Self::FIT.1); let a0 = 1.0 + al;
        Thump { a1: -2.0 * c / a0, a2: (1.0 - al) / a0, b: 0.5 * (1.0 + c) / a0 * Self::FIT.2 * length * gain, x: [0.0; 2], y: [0.0; 2] }
    }
    fn tick(&mut self, v: f64) -> f64 {
        let o = self.b * (v - 2.0 * self.x[0] + self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        self.x = [v, self.x[0]]; self.y = [o, self.y[0]]; o
    }
    fn is_over(&self) -> bool { self.y.iter().all(|y| y.abs() < 1e-8) }
    fn clear(&mut self) { self.x = [0.0; 2]; self.y = [0.0; 2]; }
}

/// one plate and the mallet on it
struct Voice {
    plate: &'static Plate, n: usize,
    /// while it rings: velocity and frequency times displacement of each mode; turn and loss in one sample; its sound
    re: Vec<f32>, im: Vec<f32>, cr: Vec<f32>, ci: Vec<f32>, out: Vec<f32>, turned: Vec<f32>,
    /// the plate as a whole; it keeps the speed of the last stroke (it swings slowly on its cords, which makes no sound)
    thump: Thump, drift: f64,
    /// the modes that still count are the first `live`
    live: usize,
    w: Vec<f64>, loss: Vec<f64>, hand: Vec<f64>,
    /// while the mallet is on it: displacement, velocity, one step's turn; the shape at the struck place
    q: Vec<f64>, v: Vec<f64>, hc: Vec<f64>, hs: Vec<f64>, fade: Vec<f64>, phi: Vec<f64>,
    touching: bool, silent: bool, x: f64, vx: f64, m: f64, kc: f64, alpha: f64, comp: f64, d_prev: f64, force: f64, age: u32, off: u32, count: u32, pressed: f64,
}

impl Voice {
    fn new(plate: &'static Plate, sr: f64, h: f64, p: &Params) -> Self {
        let tau = std::f64::consts::TAU;
        // (in order of frequency)
        let n = plate.modes.iter().filter(|m| (m.0 as f64) < 0.46 * sr).count(); let md = &plate.modes[..n];
        let w: Vec<f64> = md.iter().map(|m| tau * m.0 as f64).collect(); let mass = plate.mass as f64;
        // the shapes have the rms 1 over the plate: every mode's mass is the plate's
        let loss = md.iter().zip(&CORD).map(|(m, &c)| m.1 as f64 + p.base + 0.5 * p.cord * c as f64 / mass).collect();
        let hand = md.iter().map(|m| 0.5 * p.hand * (m.0 as f64 / 100.0).powf(p.hand_f) / mass).collect();
        let z = || vec![0.0f32; n]; let y = || vec![0.0f64; n + WHOLE];
        let mut t = Voice { plate, n, re: z(), im: z(), cr: z(), ci: z(), out: md.iter().map(|m| (m.2 as f64 * p.gain) as f32).collect(), turned: md.iter().map(|m| (-m.3 as f64 * p.gain) as f32).collect(), thump: Thump::new(plate.size[0] as f64, sr, p.gain * p.thump), drift: 0.0, live: 0, hc: w.iter().map(|w| (w * h).cos()).collect(), hs: w.iter().map(|w| (w * h).sin()).collect(),
            w, loss, hand, q: y(), v: y(), fade: vec![1.0; n], phi: y(), touching: false, silent: true, x: 0.0, vx: 0.0, m: 1.0, kc: 0.0, alpha: 1.5, comp: 0.0, d_prev: 0.0, force: 0.0, age: 0, off: 0, count: 0, pressed: 0.0 };
        t.set_hand(0.0, sr); t
    }
    /// each mode's turn and loss in one sample, with the hand as it is
    fn set_hand(&mut self, x: f64, sr: f64) {
        self.pressed = x;
        for k in 0..self.n { let d = (-(self.loss[k] + x * self.hand[k]) / sr).exp(); let (s, c) = (self.w[k] / sr).sin_cos(); self.fade[k] = d; self.cr[k] = (d * c) as f32; self.ci[k] = (d * s) as f32; }
    }

    /// `y`: place between the middle (0) and the lower edge (1)
    fn hit(&mut self, b: &Beater, y: f64, speed: f64, h: f64, alpha: f64) {
        if self.touching { self.part(); }
        let at = y.clamp(0.0, 1.0) * (PLACES - 1) as f64; let i = (at as usize).min(PLACES - 2); let a = (at - i as f64) as f32;
        // aluminium: 71 GPa / (1 - 0.33²)
        let e = 1.0 / (0.85 / modulus(b.hardness) + 1.0 / 80e9); let r = (b.radius_mm * 1e-3).clamp(5e-4, 0.3);
        self.m = (b.mass_g * 1e-3).max(1e-3); self.alpha = alpha;
        self.kc = 4.0 / 3.0 * e * r.sqrt() * (0.1 * r).powf(1.5 - alpha);
        // The head touches a round patch, not a point: waves shorter than that hardly feel it. Its radius when the head is pressed in most
        // (the mallet's energy in the contact), and the mean of a wave over such a patch.
        let deep = ((alpha + 1.0) * 0.5 * self.m * speed * speed / self.kc).powf(1.0 / (alpha + 1.0)); let patch2 = r * deep;
        let bend = 5350.0 / 12f64.sqrt() * self.plate.size[2] as f64;
        for k in 0..self.n { self.phi[k] = (SHAPE[k][i] * (1.0 - a) + SHAPE[k][i + 1] * a) as f64 * (-0.125 * patch2 * self.w[k] / bend).exp(); }
        let n = self.n; let r3 = 3f64.sqrt(); (self.phi[n], self.phi[n + 1], self.phi[n + 2]) = (1.0, r3 * y, r3 * beside(y));
        for k in 0..n { self.q[k] = if k < self.live { self.im[k] as f64 / self.w[k] } else { 0.0 }; self.v[k] = if k < self.live { self.re[k] as f64 } else { 0.0 }; }
        self.q[n..].fill(0.0); self.v[n..].fill(0.0);
        // displacement at the end of one step per newton during it, of both together
        let mass = self.plate.mass as f64;
        self.comp = 0.5 * h * h / self.m + (0..n).map(|k| self.phi[k].powi(2) * (1.0 - self.hc[k]) / self.w[k].powi(2)).sum::<f64>() / mass + (n..n + WHOLE).map(|k| self.phi[k].powi(2)).sum::<f64>() * 0.5 * h * h / mass;
        self.x = (0..n).map(|k| self.phi[k] * self.q[k]).sum(); self.vx = speed;
        self.d_prev = 0.0; self.force = 0.0; self.age = 0; self.off = 0; self.touching = true; self.silent = false; self.live = n;
    }
    /// the mallet has left
    fn part(&mut self) {
        self.touching = false; self.count = 0; self.drift += self.v[self.n];
        for k in 0..self.n { self.re[k] = self.v[k] as f32; self.im[k] = (self.q[k] * self.w[k]) as f32; }
    }
    /// one step of a few microseconds with the mallet on (or just off) the plate
    fn meet(&mut self, h: f64, lambda: f64) {
        let n = self.n; let mut here = 0.0;
        {
            let (q, v, c, s, w, phi) = (&mut self.q[..n], &mut self.v[..n], &self.hc[..n], &self.hs[..n], &self.w[..n], &self.phi[..n]);
            for k in 0..n { let (a, b) = (q[k], v[k]); q[k] = c[k] * a + s[k] * b / w[k]; v[k] = c[k] * b - s[k] * w[k] * a; here += phi[k] * q[k]; }
        }
        for k in n..n + WHOLE { self.q[k] += h * self.v[k]; here += self.phi[k] * self.q[k]; }
        self.x += self.vx * h;
        let d = self.x - here;
        let f = contact_force(d, self.comp, self.kc, self.alpha, lambda, self.d_prev, h, self.force);
        self.d_prev = (d - self.comp * f).max(0.0); self.force = f;
        if f <= 0.0 { self.off += 1; return; }
        self.off = 0;
        let g = f / self.plate.mass as f64;
        let (q, v, c, s, w, phi) = (&mut self.q[..], &mut self.v[..], &self.hc[..n], &self.hs[..n], &self.w[..n], &self.phi[..]);
        for k in 0..n { q[k] += g * phi[k] * (1.0 - c[k]) / (w[k] * w[k]); v[k] += g * phi[k] * s[k] / w[k]; }
        for k in n..n + WHOLE { q[k] += g * phi[k] * 0.5 * h * h; v[k] += g * phi[k] * h; }
        self.vx -= f * h / self.m; self.x -= 0.5 * f * h * h / self.m;
    }
    fn quiet(&mut self) { self.re.fill(0.0); self.im.fill(0.0); self.q.fill(0.0); self.v.fill(0.0); self.live = 0; self.touching = false; self.silent = true; self.thump.clear(); self.drift = 0.0; }

    fn tick(&mut self, sr: f64, over: usize, p: &Params, hand: f64) -> f64 {
        if self.touching {
            if self.pressed != hand { self.set_hand(hand, sr); }
            for _ in 0..over { self.meet(1.0 / sr / over as f64, p.lambda); }
            // The part of the sound a quarter turn behind goes with the acceleration. While the mallet pushes, that is not the displacement: a plate
            // merely held bent makes no sound.
            let push = self.force / self.plate.mass as f64; let mut y = 0.0;
            for k in 0..self.n { self.q[k] *= self.fade[k]; self.v[k] *= self.fade[k]; y += self.out[k] as f64 * self.v[k] + self.turned[k] as f64 * (self.q[k] * self.w[k] - push * self.phi[k] / self.w[k]); }
            y += self.thump.tick(self.drift + self.v[self.n]);
            self.age += 1;
            // away for 2 ms: the hand has taken it back; at the latest after 60 ms
            if self.off as usize > (2e-3 * sr) as usize * over || self.age as f64 > 0.06 * sr { self.part(); }
            return y;
        }
        if self.count == 0 {
            if self.pressed != hand { self.set_hand(hand, sr); }
            // the high modes die first; -140 dB
            while self.live > 0 { let k = self.live - 1; if (self.out[k] * self.out[k] + self.turned[k] * self.turned[k]) * (self.re[k] * self.re[k] + self.im[k] * self.im[k]) > 1e-16 { break; } self.re[k] = 0.0; self.im[k] = 0.0; self.live = k; }
            if self.live == 0 { self.quiet(); return 0.0; }
            self.count = STEP;
        }
        self.count -= 1;
        let thump = if self.thump.is_over() { 0.0 } else { self.thump.tick(self.drift) };
        let bulk = self.live.div_ceil(4) * 4;
        thump + if bulk <= self.n { self.ring::<F4>(0, bulk) } else { self.ring::<F4>(0, bulk - 4) + self.ring::<f32>(bulk - 4, self.live) }
    }
    #[inline(always)]
    fn ring<L: Lanes>(&mut self, from: usize, to: usize) -> f64 {
        let (re, im, cr, ci, out, turned) = (&mut self.re[..to], &mut self.im[..to], &self.cr[..to], &self.ci[..to], &self.out[..to], &self.turned[..to]);
        let mut y = L::splat(0.0); let mut k = from;
        while k < to {
            // v' = v c - w q s, w q' = w q c + v s
            let (a, b, c, s) = (L::load(re, k), L::load(im, k), L::load(cr, k), L::load(ci, k)); let v = a * c - b * s;
            let u = b * c + a * s; v.store(re, k); u.store(im, k); y += L::load(out, k) * v + L::load(turned, k) * u; k += L::N;
        }
        y.sum()
    }
}

pub struct BellPlates { p: Params, sr: f64, over: usize, voices: Vec<Voice>, pick: usize, press: f64, want: f64, count: u32, rng: u64 }

/// For the screen: the length and width (cm) and the thickness (mm) of the plate on a key
pub fn plate(key: usize) -> [f32; 3] { let [l, w, h] = PLATE[key.min(PLATES - 1)].size; [l * 100.0, w * 100.0, h * 1000.0] }

impl BellPlates {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self {
        let over = (192000.0 / sr).round().max(1.0) as usize; let h = 1.0 / sr / over as f64;
        BellPlates { voices: PLATE.iter().map(|q| Voice::new(q, sr, h, &p)).collect(), p, sr, over, pick: 0, press: 0.0, want: 0.0, count: 0, rng: 0x9E37_79B9_7F4A_7C15 }
    }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
}

impl Model for BellPlates {
    fn pick(&mut self, note: u8) { self.pick = (note as usize).min(PLATES - 1); }
    fn strike(&mut self, s: Stroke) {
        let speed = self.p.speed * s.vel.clamp(0.0, 1.0).powf(self.p.speed_e); if speed <= 0.0 { return; }
        // 0 the middle, 0.5 the usual place, a little below it, 1 the lower edge
        let pos = s.position.clamp(0.0, 1.0); let y = if pos < 0.5 { 2.0 * USUAL * pos } else { USUAL + (1.0 - USUAL) * (2.0 * pos - 1.0) } + self.p.vary * self.rnd();
        let h = 1.0 / self.sr / self.over as f64; self.voices[self.pick].hit(&s.beater, y.abs(), speed, h, self.p.alpha);
    }
    fn press(&mut self, x: f64) { self.want = x * x; }
    fn damp(&mut self) { self.want = 1.0; }
    fn silence(&mut self) { for v in &mut self.voices { v.quiet(); } self.press = self.want; }
    fn is_silent(&self) -> bool { self.voices.iter().all(|v| v.silent) }
    fn tick(&mut self) -> f64 {
        if self.count == 0 {
            if self.is_silent() { self.press = self.want; return 0.0; }
            if self.press != self.want {
                self.press += (1.0 - (-(STEP as f64) / (self.p.hand_t * self.sr)).exp()) * (self.want - self.press); if (self.press - self.want).abs() < 1e-4 { self.press = self.want; }
            }
            self.count = STEP;
        }
        self.count -= 1;
        let (sr, over, press, p) = (self.sr, self.over, self.press, self.p);
        self.voices.iter_mut().filter(|v| !v.silent).map(|v| v.tick(sr, over, &p, press)).sum()
    }
}
/// C: the usual place, between the middle (0) and the lower edge (1)
const USUAL: f64 = 0.15;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bell_plate_table::LOW;
    use crate::keymap::Art;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn plain() -> Params { Params { vary: 0.0, ..Params::default() } }
    fn st(vel: f64, b: usize) -> Stroke { Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::BellPlates.beaters()[b], muffle: false, hand: false } }
    fn run(t: &mut BellPlates, sr: f64, secs: f64) -> Vec<f64> { (0..(secs * sr) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }
    fn slope(x: &[f64]) -> f64 { rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(x) }
    /// strength of one frequency
    fn line(x: &[f64], f: f64) -> f64 {
        let n = x.len() as f64; let w = std::f64::consts::TAU * f / SR;
        let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let h = v * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos()); (a + h * (w * i as f64).cos(), b + h * (w * i as f64).sin()) });
        (a * a + b * b).sqrt() / n
    }

    #[test]
    fn stays_finite_and_below_full_scale() {
        for sr in [44100.0, 96000.0] { for b in 0..4 { for pos in [0.0, 0.5, 1.0] { for note in (0..PLATES as u8).step_by(2) {
            let mut t = BellPlates::new(sr); t.pick(note); let mut p = 0f64;
            for i in 0..(0.5 * sr) as usize {
                if i % (sr as usize / 6) == 0 { t.strike(Stroke { position: pos, ..st(1.0, b) }); }
                let x = t.tick(); assert!(x.is_finite()); p = p.max(x.abs());
            }
            assert!(p > 0.01 && p < 1.5, "{sr} beater {b} place {pos} plate {note}: {p}");
        } } } }
    }
    /// every key sounds its own note: the plate's lowest mode that is heard is the note's pitch
    #[test]
    fn the_key_is_the_pitch() {
        for note in 0..PLATES as u8 {
            let mut t = BellPlates::with(SR, plain()); t.pick(note); t.strike(st(0.6, 0)); run(&mut t, SR, 0.1); let x = run(&mut t, SR, 1.0);
            let f = 440.0 * 2f64.powf((note as f64 + LOW as f64 - 69.0) / 12.0);
            assert!(line(&x, f) > 5.0 * line(&x, f * 1.03).max(line(&x, f * 0.97)), "plate {note}, {f} Hz");
        }
    }
    #[test]
    fn louder_and_brighter_with_velocity() {
        let mut last = (0.0, 0.0);
        for v in [0.1, 0.3, 0.6, 1.0] {
            let mut t = BellPlates::with(SR, plain()); t.pick(5); t.strike(st(v, 1)); let x = run(&mut t, SR, 0.3); let now = (rms(&x), slope(&x));
            assert!(now.0 > 1.3 * last.0 && now.1 > last.1, "{v}: {now:?} {last:?}"); last = now;
        }
    }
    /// the covered disc is the dullest, the hard hammer the brightest
    #[test]
    fn the_mallet_sets_the_brightness() {
        let s = |b| { let mut t = BellPlates::with(SR, plain()); t.pick(5); t.strike(st(0.7, b)); slope(&run(&mut t, SR, 0.2)) };
        assert!(s(1) < 0.95 * s(0) && s(0) < 0.7 * s(2), "{} {} {}", s(1), s(0), s(2));
    }
    /// The stroke gives the plate no more than the mallet brings, at any sample rate the same.
    #[test]
    fn energy_and_sample_rate() {
        for b in 0..4 {
            let left = |sr: f64| {
                let p = plain(); let mut t = BellPlates::with(sr, p); t.pick(9); t.strike(st(1.0, b)); let mut x = vec![];
                while t.voices[9].touching { x.push(t.tick()); }
                let v = &t.voices[9]; let e = 0.5 * v.plate.mass as f64 * v.re.iter().zip(&v.im).map(|(a, b)| (*a as f64).powi(2) + (*b as f64).powi(2)).sum::<f64>();
                let brought = 0.5 * st(1.0, b).beater.mass_g * 1e-3 * p.speed * p.speed; (e / brought, rms(&run(&mut t, sr, 0.3)))
            };
            let (a, c) = (left(48000.0), left(96000.0));
            assert!(a.0 > 0.01 && a.0 < 1.0, "beater {b}: {a:?}");
            assert!((a.1 / c.1 - 1.0).abs() < 0.05, "beater {b}: {a:?} {c:?}");
        }
    }
    /// The plate is pushed as a whole while the mallet is on it: the low notes start with a thump, which is over at once.
    #[test]
    fn starts_with_a_thump() {
        let first = |thump: bool| { let mut t = BellPlates::with(SR, plain()); if !thump { t.voices[5].thump.b = 0.0; } t.pick(5); t.strike(st(0.7, 0)); let x = run(&mut t, SR, 0.3); (rms(&x[..480]), rms(&x[9600..])) };
        let (a, b) = (first(true), first(false));
        assert!(a.0 > 1.1 * b.0 && (a.1 / b.1 - 1.0).abs() < 0.01, "{a:?} {b:?}");
    }
    /// No plate's stroke jumps out beside its neighbours' (owner 2026-12-25: G#2 with the disc did, while the push itself made a sound).
    #[test]
    fn strokes_are_alike_from_key_to_key() {
        for b in 0..4 {
            let peak: Vec<f64> = (0..PLATES as u8).map(|n| {
                let mut t = BellPlates::with(SR, plain()); t.pick(n); t.strike(st(0.7, b)); let x = run(&mut t, SR, 0.5);
                20.0 * (x[..1440].iter().fold(0.0, |m: f64, v| m.max(v.abs())) / rms(&x[9600..])).log10()
            }).collect();
            for (n, w) in peak.windows(2).enumerate() { assert!((w[1] - w[0]).abs() < 3.5, "beater {b}, plates {n} and {}: {w:.1?} dB", n + 1); }
        }
    }
    /// plates ring on under each other, and the struck one alone is changed by the stroke
    #[test]
    fn plates_ring_together() {
        let mut one = BellPlates::with(SR, plain()); one.pick(0); one.strike(st(0.7, 0)); run(&mut one, SR, 0.3); let a = run(&mut one, SR, 0.5);
        let mut two = BellPlates::with(SR, plain()); two.pick(0); two.strike(st(0.7, 0)); run(&mut two, SR, 0.1); two.pick(7); two.strike(st(0.7, 0)); run(&mut two, SR, 0.2); let b = run(&mut two, SR, 0.5);
        let f = 65.406; assert!((line(&b, f) / line(&a, f) - 1.0).abs() < 0.02); assert!(line(&b, 97.999) > 20.0 * line(&a, 97.999));
    }
    /// the harder the hands the sooner it is quiet
    #[test]
    fn hands_stop_it() {
        let left = |x: f64| { let mut t = BellPlates::with(SR, plain()); t.pick(5); t.strike(st(0.7, 0)); run(&mut t, SR, 0.3); t.press(x); run(&mut t, SR, 0.8); rms(&run(&mut t, SR, 0.1)) };
        let l: Vec<f64> = [0.0, 0.3, 0.6, 1.0].iter().map(|&x| left(x)).collect();
        assert!(l.windows(2).all(|w| w[1] < 0.9 * w[0]) && l[3] < 0.01 * l[0], "{l:?}");
    }
    #[test]
    fn falls_silent_and_wakes() {
        let mut t = BellPlates::new(SR); assert!(t.is_silent());
        t.pick(11); t.press(1.0); t.strike(st(0.5, 0)); assert!(!t.is_silent()); run(&mut t, SR, 6.0); assert!(t.is_silent());
        t.press(0.0); run(&mut t, SR, 0.01); t.strike(st(0.5, 0)); run(&mut t, SR, 0.5); assert!(rms(&run(&mut t, SR, 0.1)) > 1e-4);
        t.silence(); assert!(run(&mut t, SR, 0.01).iter().all(|x| *x == 0.0));
    }
}
