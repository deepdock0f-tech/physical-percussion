//! Triangle: a physical model. docs/TRIANGLE.md has the reasoning, the sources and the class of every value.
//!
//! - Every natural mode of a bent steel rod with one open corner (`triangle_table`, from analysis/tri_modes.py), in the plane of the
//!   triangle and out of it, each with the sound it radiates and the loss that this radiation costs it.
//! - The beater is a free steel rod with its own bending modes, held loosely near its end. It meets the triangle as two crossed
//!   cylinders do (Hertz); the force follows from both rods. This is worked out in steps of a few microseconds while they touch.
//! - The angle of the stroke decides how much goes into the modes in the plane and out of it.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::kind::Beater;
use crate::modal::contact_force;
use crate::model::{Model, Stroke};
use crate::triangle_table::{Mode, BASE, M10, M6, M8, SIDE};

/// bending modes of the beater (after its two motions as a whole)
const NR: usize = 12;
/// samples between two looks at the hand and at what still sounds
const STEP: u32 = 32;

/// Values that do not come from the rod's geometry (docs/TRIANGLE.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// C: loss besides the air: the loop it hangs from (1/s), and the steel (1/s per kHz)
    pub loop_loss: f64, pub steel: f64,
    /// C: the fingers on both sides of the top, pressed firmly (kg/s at 1 kHz), and the growth with frequency (exponent)
    pub hand: f64, pub hand_f: f64,
    /// C: share of the hand's hold that is the same for all modes (the flesh gives, and touches more of the rod than one place)
    pub hand_mix: f64,
    /// D: time the fingers take to close or let go (s)
    pub hand_t: f64,
    /// D: speed of the beater (m/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// C: angle of the stroke out of the plane (rad): the usual one and the straight one (G)
    pub angle: f64, pub flat: f64,
    /// C: the 6" as it was recorded: struck at a flatter angle (factor) and, along the side, at this much less of `position`
    pub small_angle: f64, pub small_spot: f64,
    /// D: a stroke of a roll against a single one (speed)
    pub roll: f64,
    /// C: how much the speed varies from stroke to stroke in a roll (exponent, either way)
    pub roll_vary: f64,
    /// D: how much place (share of a side) and angle (rad) vary from stroke to stroke
    pub vary: f64, pub vary_angle: f64,
    /// A: length of the beater (m); D: where it strikes and where it is held (share of the length from the tip); loss in the hand there (kg/s)
    pub rod: f64, pub at: f64, pub held: f64, pub grip: f64,
    /// level only: output per Pa at 1 m (docs/TRIANGLE.md §6)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { loop_loss: 0.23, steel: 0.12, hand: 5.9, hand_f: 0.34, hand_mix: 0.75, hand_t: 0.012, speed: 2.5, speed_e: 2.0, angle: 0.75, flat: 0.06, small_angle: 0.73, small_spot: 0.1, roll: 0.45, roll_vary: 0.9, vary: 0.008, vary_angle: 0.04,
            rod: 0.225, at: 0.14, held: 0.85, grip: 10.0, gain: 0.0141 }
    }
}

/// Where the beater meets the triangle: the bottom side, or the right side near the bottom corner (rolls), the right or left side near the top
#[derive(Clone, Copy)]
enum Place { Base(f64), Low(f64), TopRight(f64), TopLeft(f64) }

/// a free rod's motion: two motions as a whole, then bending
#[derive(Clone, Copy, Default)]
struct Rod { n: usize, q: [f64; NR + 2], v: [f64; NR + 2], phi: [f64; NR + 2], c: [f64; NR + 2], sw: [f64; NR + 2], ws: [f64; NR + 2], loss: [f64; NR + 2] }
/// value at x (0..1) of the bending shape number i of a free rod of mass 1 (shares of its length)
fn bend(i: usize, x: f64) -> (f64, f64) {
    let b = [4.7300407, 7.8532046, 10.9956078, 14.1371655].get(i).copied().unwrap_or((i as f64 + 1.5) * std::f64::consts::PI);
    let den = b.sinh() - b.sin();
    let (g, less) = ((b.cosh() - b.cos()) / den, (b.cos() - b.sin() - (-b).exp()) / den); // less = 1 - g
    (b, (b * x).cos() - g * (b * x).sin() + 0.5 * (less * (b * x).exp() + (1.0 + g) * (-b * x).exp()))
}
impl Rod {
    fn new(b: &Beater, p: &Params, h: f64) -> Rod {
        let (m, r) = ((b.mass_g * 1e-3).max(1e-3), (b.radius_mm * 1e-3).clamp(2e-4, 0.03));
        let mut q = Rod { n: 2, ..Rod::default() };
        q.phi[0] = 1.0 / m.sqrt(); q.phi[1] = 3f64.sqrt() * (1.0 - 2.0 * p.at) / m.sqrt();
        for j in 0..2 { q.c[j] = 1.0; q.sw[j] = h; }
        for i in 0..NR {
            let (bl, y) = bend(i, p.at);
            // speed of sound along steel and along hard wood are both about 5 km/s; a thick rod also shears (Timoshenko)
            let w = (bl / p.rod).powi(2) * r / 2.0 * 5050.0 / (1.0 + (bl * r / 2.0 / p.rod).powi(2) * 4.0).sqrt();
            if w > 2.0 * std::f64::consts::PI * 60000.0 { break; }
            let j = q.n; q.n += 1;
            q.phi[j] = y / m.sqrt(); q.c[j] = (w * h).cos(); q.sw[j] = (w * h).sin() / w; q.ws[j] = (w * h).sin() * w;
            q.loss[j] = (-(0.5 * p.grip * bend(i, p.held).1.powi(2) / m + 1e-3 * w) * h).exp();
        }
        q.loss[0] = 1.0; q.loss[1] = 1.0;
        q
    }
    /// swung about the hand so that the place that strikes moves at `v`
    fn swing(&mut self, v: f64, b: &Beater, p: &Params) {
        let m = (b.mass_g * 1e-3).max(1e-3); let d = p.held - p.at;
        self.q = [0.0; NR + 2]; self.v = [0.0; NR + 2];
        self.v[0] = v * (p.held - 0.5) / d * m.sqrt(); self.v[1] = v * 0.5 / d * (m / 3.0).sqrt();
    }
}

pub struct Triangle {
    p: Params, sr: f64, h: f64, over: usize, md: &'static [Mode],
    /// all modes, the heard ones first; `heard` of them ring on, the others count only while the beater touches
    n: usize, heard: usize, idx: Vec<u16>,
    q: Vec<f64>, v: Vec<f64>, c: Vec<f64>, sw: Vec<f64>, ws: Vec<f64>, // one sample
    hc: Vec<f64>, hsw: Vec<f64>, hws: Vec<f64>, // one step of the contact
    loss: Vec<f64>, decay: Vec<f64>, finger: Vec<f64>, out: Vec<f64>,
    phi: Vec<f64>, touching: bool, rod: Rod, from: Beater, kc: f64, lambda: f64, comp: f64, d_prev: f64, force: f64, age: u32, off: u32,
    press: f64, want: f64, count: u32, silent: bool, other: bool, small: bool, rng: u64,
}

impl Triangle {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, mut p: Params) -> Self {
        if size == 0 { p.angle *= p.small_angle; }
        // (modes, mass in kg)
        let (md, mass): (&'static [Mode], f64) = match size { 0 => (&M6, 0.323), 1 => (&M8, 0.439), _ => (&M10, 0.654) };
        let tau = std::f64::consts::TAU; let dt = 1.0 / sr;
        let over = (384000.0 / sr).round().max(1.0) as usize; let h = dt / over as f64;
        let sounds = |m: &Mode| m.p > 0.0 && (m.f as f64) < 0.46 * sr;
        let mut idx: Vec<u16> = (0..md.len() as u16).filter(|&i| sounds(&md[i as usize])).collect();
        let heard = idx.len();
        idx.extend((0..md.len() as u16).filter(|&i| !sounds(&md[i as usize])));
        let n = idx.len(); let z = || vec![0.0; n];
        let mut t = Triangle { p, sr, h, over, md, n, heard, idx, q: z(), v: z(), c: z(), sw: z(), ws: z(), hc: z(), hsw: z(), hws: z(), loss: z(), decay: z(), finger: z(), out: z(),
            phi: z(), touching: false, rod: Rod::default(), from: Beater { name: "", hardness: -1.0, mass_g: 0.0, radius_mm: 0.0 }, kc: 0.0, lambda: 0.0, comp: 0.0, d_prev: 0.0, force: 0.0, age: 0, off: 0,
            press: 0.0, want: 0.0, count: 0, silent: true, other: false, small: size == 0, rng: 0x9E37_79B9_7F4A_7C15 };
        for k in 0..n {
            let m = &md[t.idx[k] as usize]; let w = tau * m.f as f64;
            let turn = |x: f64| if w > 0.0 { ((w * x).cos(), (w * x).sin() / w, (w * x).sin() * w) } else { (1.0, x, 0.0) };
            (t.c[k], t.sw[k], t.ws[k]) = turn(dt); (t.hc[k], t.hsw[k], t.hws[k]) = turn(h);
            let f = m.f as f64 / 1000.0;
            t.loss[k] = m.g as f64 + p.loop_loss + p.steel * f;
            t.finger[k] = 0.5 * p.hand * ((1.0 - p.hand_mix) * m.grip as f64 + p.hand_mix / mass) * f.max(0.1).powf(p.hand_f);
            t.out[k] = m.p as f64 * p.gain;
        }
        t.fade(); t
    }
    /// each mode's loss in one sample, with the fingers as they are
    fn fade(&mut self) { for k in 0..self.n { self.decay[k] = (-(self.loss[k] + self.press * self.finger[k]) / self.sr).exp(); } }

    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

    /// how much each mode moves at a place, along the stroke
    fn aim(&mut self, at: Place, angle: f64) {
        let (l, x, o): (&[f64], f64, usize) = match at {
            Place::Base(x) => (&BASE, x, 0), Place::Low(x) => (&SIDE, x, BASE.len()),
            Place::TopRight(x) => (&SIDE, x, BASE.len() + SIDE.len()), Place::TopLeft(x) => (&SIDE, x, BASE.len() + 2 * SIDE.len()),
        };
        let x = x.clamp(l[0], l[l.len() - 1]);
        let i = l.partition_point(|&y| y <= x).clamp(1, l.len() - 1) - 1; let a = ((x - l[i]) / (l[i + 1] - l[i])) as f32;
        let (s, c) = angle.sin_cos();
        for k in 0..self.n {
            let m = &self.md[self.idx[k] as usize];
            self.phi[k] = (m.w[o + i] * (1.0 - a) + m.w[o + i + 1] * a) as f64 * if m.out == 1 { s } else { c };
        }
    }

    fn hit(&mut self, b: &Beater, at: Place, angle: f64, speed: f64) {
        if self.touching { self.part(); }
        self.aim(at, angle);
        if *b != self.from {
            self.rod = Rod::new(b, &self.p, self.h); self.from = *b;
            // two crossed cylinders: like a ball of the radius sqrt(r1 r2) on a flat; the softer material decides.
            // Stiffness of the beater's surface: 0.1 GPa (hardness 0) .. steel, 210 GPa (1); hard wood across the grain is about 0.35
            let hard = b.hardness.clamp(0.0, 1.0);
            let e = 1.0 / (0.91 / (1e8 * 2100f64.powf(hard)) + 0.916 / 207e9);
            self.kc = 4.0 / 3.0 * e * (5.5e-3 * (b.radius_mm * 1e-3).clamp(2e-4, 0.03)).sqrt().sqrt();
            self.lambda = 0.05 + 0.6 * (1.0 - hard);
        }
        self.rod.swing(speed, b, &self.p);
        // displacement at the end of one step per newton during it, of both together
        let one = |c: f64, sw: f64, ws: f64| if ws != 0.0 { (1.0 - c) * sw / ws } else { 0.5 * sw * sw };
        self.comp = (0..self.n).map(|k| self.phi[k].powi(2) * one(self.hc[k], self.hsw[k], self.hws[k])).sum::<f64>()
            + (0..self.rod.n).map(|j| self.rod.phi[j].powi(2) * one(self.rod.c[j], self.rod.sw[j], self.rod.ws[j])).sum::<f64>();
        // the beater arrives at the surface as it stands now
        let here: f64 = (0..self.n).map(|k| self.phi[k] * self.q[k]).sum();
        self.rod.q[0] = here / self.rod.phi[0];
        self.d_prev = 0.0; self.force = 0.0; self.age = 0; self.off = 0; self.touching = true; self.silent = false;
    }
    /// the beater has left
    fn part(&mut self) {
        self.touching = false;
        for k in self.heard..self.n { self.q[k] = 0.0; self.v[k] = 0.0; }
    }
    /// one step of a few microseconds with the beater on (or just off) the rod
    fn meet(&mut self) {
        let mut d = 0.0;
        for k in 0..self.n {
            let (q, v) = (self.q[k], self.v[k]);
            self.q[k] = self.hc[k] * q + self.hsw[k] * v; self.v[k] = self.hc[k] * v - self.hws[k] * q; d -= self.phi[k] * self.q[k];
        }
        let r = &mut self.rod;
        for j in 0..r.n {
            let (q, v) = (r.q[j], r.v[j]);
            r.q[j] = r.c[j] * q + r.sw[j] * v; r.v[j] = (r.c[j] * v - r.ws[j] * q) * r.loss[j]; d += r.phi[j] * r.q[j];
        }
        let f = contact_force(d, self.comp, self.kc, 1.5, self.lambda, self.d_prev, self.h, self.force);
        self.d_prev = d - self.comp * f; self.force = f;
        if f > 0.0 {
            self.off = 0;
            for k in 0..self.n {
                let g = self.phi[k] * f; let w2 = if self.hsw[k] > 0.0 || self.hws[k] > 0.0 { self.hws[k] / self.hsw[k] } else { 0.0 };
                self.q[k] += g * if w2 > 0.0 { (1.0 - self.hc[k]) / w2 } else { 0.5 * self.h * self.h }; self.v[k] += g * self.hsw[k];
            }
            let r = &mut self.rod;
            for j in 0..r.n {
                let g = -r.phi[j] * f;
                r.q[j] += g * if r.ws[j] > 0.0 { (1.0 - r.c[j]) * r.sw[j] / r.ws[j] } else { 0.5 * self.h * self.h }; r.v[j] += g * r.sw[j];
            }
        } else { self.off += 1; }
    }
}

impl Model for Triangle {
    fn strike(&mut self, s: Stroke) {
        // F: the upper side, G: straight on
        let upper = matches!(s.art, Art::Extra(0));
        let flat = matches!(s.art, Art::Extra(1));
        if matches!(s.art, Art::Extra(i) if i > 1) { return; }
        let p = self.p; let pos = s.position.clamp(0.0, 1.0);
        let shift = p.vary * self.rnd();
        let angle = if flat { p.flat } else { p.angle } + p.vary_angle * self.rnd() * if flat { 0.5 } else { 1.0 };
        let mut speed = p.speed * s.vel.clamp(0.004, 1.0).powf(p.speed_e);
        let at = if s.roll_interval > 0.0 {
            // to and fro inside a closed corner
            if s.in_roll { speed *= p.roll * (p.roll_vary * self.rnd()).exp(); self.other = !self.other; } else { self.other = false; }
            let d = 0.20 - 0.12 * pos + 3.0 * shift; // the hand wanders
            match (upper, self.other) { (false, false) => Place::Base(1.0 - d), (false, true) => Place::Low(d), (true, false) => Place::TopRight(d), (true, true) => Place::TopLeft(d) }
        } else {
            let pos = if self.small { (pos - p.small_spot * (1.0 - (2.0 * pos - 1.0).abs())).max(0.0) } else { pos }; // the ends stay where they are
            // the references: two thirds of the way from the open corner to the closed one; the upper stroke at the middle of the side
            if upper { Place::TopRight(if pos < 0.5 { 0.59 - 0.18 * pos } else { 0.50 - 0.80 * (pos - 0.5) } + shift) }
            else { Place::Base(if pos < 0.5 { 0.50 + 0.28 * pos } else { 0.64 + 0.56 * (pos - 0.5) } + shift) }
        };
        self.hit(&s.beater, at, angle, speed);
    }
    /// the fingers on the two sides at the top, 0..1
    fn press(&mut self, x: f64) { self.want = x * x; }
    fn damp(&mut self) { self.want = 1.0; }
    fn silence(&mut self) { self.q.fill(0.0); self.v.fill(0.0); self.touching = false; self.silent = true; self.press = self.want; self.fade(); }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { if self.press != self.want { self.press = self.want; self.fade(); } return 0.0; }
        if self.count == 0 {
            if self.press != self.want {
                let k = 1.0 - (-(STEP as f64) / (self.p.hand_t * self.sr)).exp();
                self.press += k * (self.want - self.press); if (self.press - self.want).abs() < 1e-4 { self.press = self.want; }
                self.fade();
            }
            // −140 dB
            if !self.touching && (0..self.heard).map(|k| (self.out[k] * self.v[k]).powi(2) + self.out[k].powi(2) * self.q[k].powi(2) * self.ws[k] / self.sw[k]).sum::<f64>() < 1e-14 {
                self.silence(); return 0.0;
            }
            self.count = STEP;
        }
        self.count -= 1;
        let mut y = 0.0;
        if self.touching {
            for _ in 0..self.over { self.meet(); }
            for k in 0..self.heard { self.q[k] *= self.decay[k]; self.v[k] *= self.decay[k]; y += self.out[k] * self.v[k]; }
            self.age += 1;
            // away for 0.5 ms: the hand has taken it back; at the latest after 5 ms
            if self.off as f64 * self.h > 5e-4 || self.age as f64 > 5e-3 * self.sr { self.part(); }
        } else {
            let n = self.heard;
            let (q, v, c, sw, ws, d, o) = (&mut self.q[..n], &mut self.v[..n], &self.c[..n], &self.sw[..n], &self.ws[..n], &self.decay[..n], &self.out[..n]);
            for k in 0..n {
                let (a, b) = (q[k], v[k]);
                q[k] = (c[k] * a + sw[k] * b) * d[k]; v[k] = (c[k] * b - ws[k] * a) * d[k]; y += o[k] * v[k];
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(art: Art, vel: f64, b: usize, roll: f64, again: bool) -> Stroke { Stroke { art, vel, in_roll: again, roll_interval: roll, position: 0.5, beater: Kind::Triangle.beaters()[b], muffle: false, hand: false } }
    fn run(t: &mut Triangle, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }
    /// strength of one frequency
    fn line(x: &[f64], f: f64) -> f64 {
        let n = x.len() as f64; let w = std::f64::consts::TAU * f / SR;
        let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let h = v * (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos()); (a + h * (w * i as f64).cos(), b + h * (w * i as f64).sin()) });
        (a * a + b * b).sqrt() / n
    }

    #[test]
    fn stays_finite_and_below_full_scale() {
        for sr in [44100.0, 96000.0] { for size in 0..3 { for b in 0..4 { for pos in [0.0, 1.0] { for art in [Art::Hit, Art::Extra(0), Art::Extra(1)] {
            let mut t = Triangle::new(size, sr); let mut p = 0f64;
            for i in 0..sr as usize {
                if i % 3000 == 0 { t.strike(Stroke { position: pos, ..st(art, 1.0, b, 1.0 / 14.0, i > 0) }); }
                let x = t.tick(); assert!(x.is_finite()); p = p.max(x.abs());
            }
            assert!(p > 0.002 && p < 0.89, "{sr} size {size} beater {b} {art:?}: {p}");
        } } } } }
    }
    /// the lines of the owner's recording of an 8" triangle (docs/TRIANGLE.md §4), within 1 %
    #[test]
    fn rings_at_the_recorded_pitches() {
        let mut t = Triangle::new(1, SR); t.strike(st(Art::Hit, 0.7, 0, 0.0, false)); run(&mut t, 0.05); let x = run(&mut t, 1.0);
        for f in [1320.2, 3677.7, 5289.2, 6907.2, 9481.4] {
            let near = |f: f64| (-20..=20).map(|i| line(&x, f * (1.0 + i as f64 * 5e-4))).fold(0.0, f64::max);
            assert!(near(f) > 5.0 * line(&x, f * 1.02).max(line(&x, f * 0.98)), "{f}");
        }
    }
    #[test]
    fn louder_and_brighter_with_velocity() {
        let mut last = (0.0, 0.0);
        for v in [0.1, 0.3, 0.6, 1.0] {
            let mut t = Triangle::with(1, SR, Params { vary: 0.0, vary_angle: 0.0, ..Params::default() }); t.strike(st(Art::Hit, v, 3, 0.0, false)); let x = run(&mut t, 0.3);
            let d: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect(); let now = (rms(&x), rms(&d) / rms(&x));
            assert!(now.0 > 1.3 * last.0 && now.1 > last.1, "{v}: {now:?} {last:?}"); last = now;
        }
    }
    /// straight on, the motion out of the plane (5289 Hz) stays small beside the one in the plane (5012 Hz)
    #[test]
    fn a_straight_stroke_leaves_out_the_modes_across_the_plane() {
        let ratio = |art| { let mut t = Triangle::with(1, SR, Params { vary_angle: 0.0, ..Params::default() }); t.strike(st(art, 0.7, 0, 0.0, false)); let x = run(&mut t, 0.5); line(&x, 5278.0) / line(&x, 5005.0) };
        assert!(ratio(Art::Extra(1)) < 0.2 * ratio(Art::Hit));
    }
    #[test]
    fn a_wooden_stick_is_duller() {
        let high = |b| { let mut t = Triangle::new(1, SR); t.strike(st(Art::Hit, 0.7, b, 0.0, false)); let x = run(&mut t, 0.1); let d: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect(); rms(&d) / rms(&x) };
        assert!(high(3) < 0.8 * high(0), "{} {}", high(3), high(0));
    }
    /// the lighter the fingers the longer it rings; firm ones stop it within a second; a hand laid on before the stroke works the same
    #[test]
    fn fingers_stop_it_by_their_pressure() {
        let left = |x: f64| { let mut t = Triangle::new(1, SR); t.strike(st(Art::Hit, 0.7, 0, 0.0, false)); run(&mut t, 0.2); t.press(x); run(&mut t, 0.6); rms(&run(&mut t, 0.1)) };
        let l: Vec<f64> = [0.0, 0.25, 0.5, 1.0].iter().map(|&x| left(x)).collect();
        assert!(l.windows(2).all(|w| w[1] < 0.9 * w[0]) && l[3] < 0.01 * l[0], "{l:?}");
        let mut t = Triangle::new(1, SR); t.press(1.0); t.strike(st(Art::Muted, 0.7, 0, 0.0, false)); let x = run(&mut t, 0.5);
        assert!(rms(&x[19200..]) < 0.02 * rms(&x[..2400]));
    }
    #[test]
    fn falls_silent_and_wakes() {
        let mut t = Triangle::new(0, SR); assert!(t.is_silent());
        t.press(1.0); t.strike(st(Art::Hit, 0.5, 0, 0.0, false)); assert!(!t.is_silent()); run(&mut t, 4.0); assert!(t.is_silent());
        t.press(0.0); t.strike(st(Art::Hit, 0.5, 0, 0.0, false)); run(&mut t, 0.5); assert!(rms(&run(&mut t, 0.1)) > 1e-4);
        t.strike(st(Art::Extra(2), 0.5, 0, 0.0, false));
        t.silence(); assert!(run(&mut t, 0.01).iter().all(|x| *x == 0.0));
    }
    /// the two modes of the 6" at 2.4 kHz beat as fast as in the owner's recording, not once a second (docs/TRIANGLE.md §4.1)
    #[test]
    fn the_small_one_beats_as_recorded() {
        let f = |out| M6.iter().filter(|m| m.out == out && (m.f - 2393.0).abs() < 15.0).map(|m| m.f).next().unwrap();
        assert!((f(0) - f(1) - 8.6).abs() < 0.5);
    }
}
