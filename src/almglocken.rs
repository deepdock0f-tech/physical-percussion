//! Almglocken: twelve cow bells with their clappers, one on each key; a physical model. docs/ALMGLOCKEN.md has the reasoning, the sources and the class of every value.
//!
//! - Twelve bells of bent sheet steel. The sheet, the air inside and outside and the sound are worked out together beforehand
//!   (`almglocken_table`, from analysis/alm_modes.py).
//! - Each bell hangs from a strap, and in it hangs an iron clapper. A key throws the clapper of its bell against the sheet once; the blow follows
//!   from both (Hertz). Bell and clapper then swing out under gravity, and where they meet again the bell sounds again, faintly.
//! - A herd is written in the score or the sequencer: many bells, irregularly (owner 2026-12-25).
//!
//! `new` allocates; everything else does not.

use crate::almglocken_table::{Bell, BELLS};
use crate::modal::contact_force;
use crate::model::{Model, Stroke};

/// places on a bell in the table
const SPOTS: usize = 6;
/// samples between two looks at the swinging (at 48 kHz)
const STEP: usize = 8;
const G: f64 = 9.81;

/// Values that do not come from the bells' geometry.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// C: loss in the steel and the strap (1/s, amplitude), and more of it per kHz
    pub loss: f64, pub loss_khz: f64,
    /// D: the clapper's mass (share of the bell's), its length (share of the bell's height)
    pub clapper: f64, pub length: f64,
    /// D: radius of the clapper's face against that of a ball of its mass; loss in the contact (s/m)
    pub face: f64, pub lambda: f64,
    /// A: how stiff the contact is (Hertz's E*, Pa): iron on steel; a mallet for comparisons with the recording
    pub hard: f64,
    /// D: from the bell's top to where the strap turns (m); damping of the bell's and of the clapper's swinging (1/s)
    pub strap: f64, pub sway_loss: f64, pub clapper_loss: f64,
    /// D: speed of the clapper at the highest velocity (m/s), and the exponent below
    pub speed: f64, pub speed_e: f64,
    /// output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { loss: 0.35, loss_khz: 0.6, clapper: 0.08, length: 0.80, face: 1.0, lambda: 0.1, hard: 1.12e11, strap: 0.04, sway_loss: 1.5, clapper_loss: 0.6, speed: 1.6, speed_e: 1.5, gain: 0.0141 }
    }
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
/// The bell on key `i` of the octave: width of its mouth (cm) and its lowest strong tone (Hz)
pub fn bell(i: usize) -> (f64, f64) {
    let b = &BELLS[i.min(BELLS.len() - 1)];
    let low = b.poles.iter().filter(|q| q.p.0.hypot(q.p.1) * q.w[0].0.hypot(q.w[0].1) > 0.05).map(|q| q.f).fold(f32::MAX, f32::min);
    (b.width * 100.0, low as f64)
}

/// the clapper on the sheet
#[derive(Clone, Copy, Default)]
struct Touch { on: bool, axis: usize, side: f64, x: f64, v: f64, d: f64, f: f64, comp: f64, age: u32,
    /// the bell as a whole, thrown back
    bx: f64, bv: f64,
    /// sound that the table's vibrations leave for a force that hardly changes (value and slope at 0 Hz): taken off
    c0: f64, c1: f64 }

struct Ring {
    bell: &'static Bell, n: usize, active: usize, h: f64, over: usize,
    re: Vec<f32>, im: Vec<f32>, cr: Vec<f32>, ci: Vec<f32>, pr: Vec<f32>, pi: Vec<f32>, hr: Vec<f32>, hi: Vec<f32>, br: Vec<f32>, bi: Vec<f32>, wr: Vec<f32>, wi: Vec<f32>,
    // the clapper: mass, stiffness and loss of its contact, length; the bell's swinging: length, and from the strap's turning point to the clapper's
    m: f64, kc: f64, lambda: f64, lc: f64, lb: f64, d0: f64,
    /// angles and their speeds, towards the narrow side and the broad face: the bell, the clapper
    th: [f64; 2], dth: [f64; 2], ph: [f64; 2], dph: [f64; 2],
    t: Touch, still: u32,
    pub blows: u64,
}

impl Ring {
    fn new(bell: &'static Bell, sr: f64, p: &Params) -> Ring {
        let poles = bell.poles; let n = poles.iter().filter(|q| (q.f as f64) < 0.46 * sr).count(); let len = n.next_multiple_of(8);
        let over = (384000.0 / sr).round().max(1.0) as usize; let h = 1.0 / sr / over as f64; let tau = std::f64::consts::TAU; let z = || vec![0f32; len];
        let (mut cr, mut ci, mut hr, mut hi, mut br, mut bi, mut pr, mut pi) = (z(), z(), z(), z(), z(), z(), z(), z());
        for (k, q) in poles[..n].iter().enumerate() {
            let (w, g) = (tau * q.f as f64, q.g as f64 + p.loss + p.loss_khz * q.f as f64 * 1e-3);
            let turn = |t: f64| { let r = (-g * t).exp(); (r * (w * t).cos(), r * (w * t).sin()) };
            let (a, b) = turn(1.0 / sr); cr[k] = a as f32; ci[k] = b as f32; let (a, b) = turn(h); hr[k] = a as f32; hi[k] = b as f32;
            // (e^{s h} - 1) / s with s = -g + i w
            let d = g * g + w * w; br[k] = (((a - 1.0) * -g + b * w) / d) as f32; bi[k] = ((b * -g - (a - 1.0) * w) / d) as f32;
            pr[k] = (2.0 * p.gain * q.p.0 as f64) as f32; pi[k] = (2.0 * p.gain * q.p.1 as f64) as f32;
        }
        let m = p.clapper * bell.mass; let r = (3.0 * m / (4.0 * std::f64::consts::PI * 7850.0)).cbrt();
        let kc = 4.0 / 3.0 * p.hard * (r * p.face).sqrt();
        Ring { bell, n, active: 0, h, over, re: z(), im: z(), cr, ci, pr, pi, hr, hi, br, bi, wr: z(), wi: z(), m, kc, lambda: p.lambda, lc: p.length * bell.height, lb: p.strap + 0.65 * bell.height, d0: p.strap + 0.05 * bell.height,
            th: [0.0; 2], dth: [0.0; 2], ph: [0.0; 2], dph: [0.0; 2], t: Touch::default(), still: 0, blows: 0 }
    }
    /// how far the clapper can go: the sheet less its own radius
    fn room(&self, axis: usize) -> f64 { self.bell.room[axis] - (3.0 * self.m / (4.0 * std::f64::consts::PI * 7850.0)).cbrt() }
    /// place and speed of the clapper against the bell
    fn at(&self, i: usize) -> (f64, f64) { (self.lc * (self.ph[i] - self.th[i]), self.lc * (self.dph[i] - self.dth[i])) }

    /// one look at the bell and the clapper on their way; true: they meet
    fn swing(&mut self, dt: f64, p: &Params) -> bool {
        for i in 0..2 {
            let ddt = -G * self.th[i].sin() / self.lb - p.sway_loss * self.dth[i];
            let ddp = -(G * self.ph[i].sin() + self.d0 * ddt) / self.lc - p.clapper_loss * (self.dph[i] - self.dth[i]);
            self.dth[i] += ddt * dt; self.th[i] += self.dth[i] * dt; self.dph[i] += ddp * dt; self.ph[i] += self.dph[i] * dt;
        }
        // the section is about a rounded rectangle: the clapper meets the face it is nearer to
        let (sx, sy) = (self.at(0), self.at(1)); let (gx, gy) = (self.room(0), self.room(1)); let (ax, ay) = ((sx.0 / gx).abs(), (sy.0 / gy).abs());
        if ax.max(ay) < 1.0 { return false; }
        let (i, s, g) = if ay >= ax { (1, sy, gy) } else { (0, sx, gx) }; let side = s.0.signum(); let v = s.1 * side;
        self.ph[i] = self.th[i] + side * g / self.lc;
        if v <= 0.0 { return false; }
        if v < 0.012 { self.dph[i] = self.dth[i]; return false; } // it lies on the sheet
        self.meet(i, side, v); true
    }
    fn meet(&mut self, axis: usize, side: f64, v: f64) {
        let o = 1 - axis; let (other, _) = self.at(o); let u = (other / self.bell.room[o]).clamp(-1.0, 1.0); let sgn = [if axis == 0 { side } else { u.signum() }, if axis == 1 { side } else { u.signum() }];
        // the place on the face, between two of the table
        let (lo, x) = if axis == 1 { let y = (u.abs() * 4.0).min(2.999); (y as usize, y.fract()) } else { (4, (u.abs() * 2.0).min(1.0)) };
        debug_assert!(lo + 1 < SPOTS); let x = x as f32; let (mut a, mut n, mut c0, mut c1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (k, q) in self.bell.poles[..self.n].iter().enumerate() {
            let s = (if q.odd.0 && sgn[0] < 0.0 { -1f32 } else { 1.0 }) * if q.odd.1 && sgn[1] < 0.0 { -1.0 } else { 1.0 }; let (b, c) = (q.w[lo], q.w[lo + 1]);
            let (r, i) = (s * (b.0 + x * (c.0 - b.0)), s * (b.1 + x * (c.1 - b.1))); self.wr[k] = r; self.wi[k] = i;
            a += (2.0 * r * i * self.br[k] + (r * r - i * i) * self.bi[k]) as f64; n += (r * self.im[k] + i * self.re[k]) as f64;
            let (w, g, r, i) = (std::f64::consts::TAU * q.f as f64, q.g as f64, r as f64, i as f64); let e = w * w + g * g; let (pr, pi) = (self.pr[k] as f64, self.pi[k] as f64);
            let (r, i) = (r * pr - i * pi, r * pi + i * pr); let (r, i) = ((r * w + i * g) / e, (i * w - r * g) / e); c0 += r; c1 += (i * w - r * g) / e; // share / W, share / W²; W = w + i g
        }
        let half = 0.5 * self.h * self.h;
        self.t = Touch { on: true, axis, side, x: -2.0 * n, v, d: 0.0, f: 0.0, comp: half / self.m + half / self.bell.mass - 2.0 * a + self.bell.rest, age: 0, bx: 0.0, bv: 0.0, c0, c1 };
        self.active = self.n; self.still = 0; self.blows += 1;
    }
    /// one sample with the clapper on the sheet
    fn touch(&mut self, sr: f64) -> f64 {
        let len = self.re.len(); let before = self.t.f; let mut sum = 0.0;
        for _ in 0..self.over {
            let (re, im, hr, hi, wr, wi) = (&mut self.re[..len], &mut self.im[..len], &self.hr[..len], &self.hi[..len], &self.wr[..len], &self.wi[..len]);
            let mut a = [0f32; 8];
            for k in 0..len { let (x, y) = (re[k], im[k]); re[k] = x * hr[k] - y * hi[k]; im[k] = x * hi[k] + y * hr[k]; }
            for (((r, i), w), z) in re.chunks_exact(8).zip(im.chunks_exact(8)).zip(wr.chunks_exact(8)).zip(wi.chunks_exact(8)) { for l in 0..8 { a[l] += w[l] * i[l] + z[l] * r[l]; } }
            let t = &mut self.t; if !t.on { t.f = 0.0; continue; }
            t.x += t.v * self.h; t.bx += t.bv * self.h; let d = t.x - t.bx + 2.0 * a.iter().sum::<f32>() as f64;
            let f = contact_force(d, t.comp, self.kc, 1.5, self.lambda, t.d, self.h, t.f); t.d = (d - t.comp * f).max(0.0); t.f = f; sum += f;
            if f > 0.0 {
                let (dv, db, g) = (f * self.h / self.m, f * self.h / self.bell.mass, f as f32); t.v -= dv; t.x -= 0.5 * dv * self.h; t.bv += db; t.bx += 0.5 * db * self.h;
                let (br, bi) = (&self.br[..len], &self.bi[..len]);
                for k in 0..len { let (r, i) = (wr[k] * g, wi[k] * g); re[k] += r * br[k] - i * bi[k]; im[k] += r * bi[k] + i * br[k]; }
            } else if t.v <= t.bv { t.on = false; }
        }
        let t = &mut self.t; t.age += 1; if t.age as f64 > 0.02 * sr { t.on = false; }
        if !t.on {
            // the clapper swings back, the bell is thrown a little the other way
            let i = t.axis; self.dth[i] += t.side * t.bv / self.lb; self.dph[i] = self.dth[i] + t.side * (t.v - t.bv).min(0.0) / self.lc; self.dph[1 - i] = self.dth[1 - i] + 0.9 * (self.dph[1 - i] - self.dth[1 - i]);
        }
        t.c0 * sum / self.over as f64 + t.c1 * (t.f - before) * sr + self.sound()
    }
    fn sound(&self) -> f64 { let mut y = [0f32; 8]; for (((r, i), p), q) in self.re.chunks_exact(8).zip(self.im.chunks_exact(8)).zip(self.pr.chunks_exact(8)).zip(self.pi.chunks_exact(8)) { for l in 0..8 { y[l] -= p[l] * i[l] + q[l] * r[l]; } } y.iter().sum::<f32>() as f64 }
    fn free(&mut self) -> f32 {
        let n = self.active.next_multiple_of(8); let mut y = [0f32; 8];
        for (((((r, i), c), s), p), q) in self.re[..n].chunks_exact_mut(8).zip(self.im[..n].chunks_exact_mut(8)).zip(self.cr[..n].chunks_exact(8)).zip(self.ci[..n].chunks_exact(8)).zip(self.pr[..n].chunks_exact(8)).zip(self.pi[..n].chunks_exact(8)) {
            for l in 0..8 { let (a, b) = (r[l], i[l]); r[l] = a * c[l] - b * s[l]; i[l] = a * s[l] + b * c[l]; y[l] -= p[l] * i[l] + q[l] * r[l]; }
        }
        y.iter().sum()
    }
    /// leaves out the highest vibrations once they have died away (-120 dB)
    fn trim(&mut self) {
        while self.active > 0 {
            let k = self.active - 1; if (self.pr[k].powi(2) + self.pi[k].powi(2)) * (self.re[k].powi(2) + self.im[k].powi(2)) > 1e-12 { break; }
            self.re[k] = 0.0; self.im[k] = 0.0; self.active = k;
        }
    }
    fn moves(&self) -> bool {
        (0..2).any(|i| { let (s, v) = self.at(i); self.th[i].abs() > 0.004 || self.lb * self.dth[i].abs() > 0.008 || s.abs() > 0.05 * self.bell.room[1] || v.abs() > 0.02 })
    }
    fn rest(&mut self) { self.th = [0.0; 2]; self.dth = [0.0; 2]; self.ph = [0.0; 2]; self.dph = [0.0; 2]; }
}

pub struct Almglocken { p: Params, sr: f64, dt: f64, step: usize, n: usize, rings: Vec<Ring>, key: usize, silent: bool, rng: u64 }

impl Almglocken {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self {
        let step = ((STEP as f64 * sr / 48000.0).round() as usize).max(1);
        Almglocken { p, sr, dt: step as f64 / sr, step, n: 0, rings: BELLS.iter().map(|b| Ring::new(b, sr, &p)).collect(), key: 0, silent: true, rng: 0xA1B2_0C0B_E115_77E1 }
    }
    pub fn blows(&self) -> u64 { self.rings.iter().map(|r| r.blows).sum() }
    /// the bell `i` (0 = the largest): its clapper thrown against the sheet from close by, as a jerk of the strap does
    pub fn single(&mut self, i: usize, v: f64) {
        let side = if rnd(&mut self.rng) > 0.0 { 1.0 } else { -1.0 }; let x = 0.35 * rnd(&mut self.rng); let r = &mut self.rings[i]; if r.t.on { return; }
        let g = r.room(1); r.ph[1] = r.th[1] + side * 0.995 * g / r.lc; r.dph[1] = r.dth[1] + side * v / r.lc; r.ph[0] = r.th[0] + x * r.room(0) / r.lc;
        self.silent = false; self.n = 0;
    }
}

impl Model for Almglocken {
    fn pick(&mut self, note: u8) { self.key = (note as usize).min(self.rings.len() - 1); }
    fn strike(&mut self, s: Stroke) {
        let v = self.p.speed * s.vel.clamp(0.0, 1.0).powf(self.p.speed_e); if v > 0.0 { self.single(self.key, v); }
    }
    // no hand reaches all the bells
    fn damp(&mut self) {}
    fn silence(&mut self) { self.silent = true; for r in &mut self.rings { r.rest(); r.t.on = false; r.re.fill(0.0); r.im.fill(0.0); r.active = 0; } }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        if self.n == 0 {
            self.n = self.step; let mut any = false;
            for r in &mut self.rings {
                if r.t.on { any = true; continue; }
                r.still += 1; if r.still & 7 == 0 { r.trim(); }
                if r.moves() { r.swing(self.dt, &self.p); any = true; } else { r.rest(); }
                any |= r.active > 0;
            }
            if !any { self.silence(); return 0.0; }
        }
        self.n -= 1;
        let mut y = 0.0;
        for r in &mut self.rings { if r.t.on { y += r.touch(self.sr); } else if r.active > 0 { y += r.free() as f64; } }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Art;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(vel: f64) -> Stroke { Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Almglocken.beaters()[0], muffle: false, hand: false } }
    fn run(t: &mut Almglocken, secs: f64) -> Vec<f64> { (0..(secs * t.sr) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt() }

    /// a stroke sounds at once, louder with the velocity
    #[test]
    fn single_bell() {
        for i in [0, 5, 11] {
            let l: Vec<f64> = [0.4, 0.8, 1.6].iter().map(|&v| { let mut t = Almglocken::new(SR); t.single(i, v); let x = run(&mut t, 0.02); assert!(t.blows() >= 1); rms(&x) }).collect();
            assert!(l[0] > 1e-5 && l[1] > 1.4 * l[0] && l[2] > 1.4 * l[1], "{i}: {l:?}");
        }
    }
    /// the bell of the photograph marked F sounds its fundamental and the next two about where the owner's recording has them (352, 737, 952 Hz)
    #[test]
    fn partials_of_the_f_bell() {
        for (f, tol) in [(352.0, 0.03), (737.0, 0.06), (952.0, 0.09)] {
            assert!(BELLS[2].poles.iter().any(|q| (q.f - f).abs() < tol * f && q.g < 8.0), "{f}");
        }
    }
    /// each key has its own bell, higher from key to key; struck, it comes to rest and sleeps
    #[test]
    fn a_bell_per_key() {
        for k in 1..12 { assert!(bell(k).0 < bell(k - 1).0 && bell(k).1 > bell(k - 1).1, "{:?} {:?}", bell(k - 1), bell(k)); }
        let mut t = Almglocken::new(SR);
        for k in 0..12u8 {
            t.pick(k); t.strike(st(1.0)); let x = run(&mut t, 0.1); assert!(rms(&x) > 1e-4 && x.iter().all(|x| x.abs() < 1.0)); assert!(t.rings.iter().enumerate().all(|(i, r)| (r.blows > 0) == (i <= k as usize)));
        }
        for _ in 0..90 { if !t.is_silent() { run(&mut t, 1.0); } } assert!(t.is_silent()); assert_eq!(t.tick(), 0.0); t.strike(st(0.5)); assert!(!t.is_silent());
    }
    /// energy is not made up: struck again and again, a clapper stays in its bell
    #[test]
    fn clapper_stays_inside() {
        let mut t = Almglocken::new(SR);
        for n in 0..(20.0 * SR) as usize {
            if n % 2400 == 0 { t.pick(((n / 2400) * 5 % 12) as u8); t.strike(st(1.0)); }
            t.tick(); for r in &t.rings { for i in 0..2 { assert!(r.at(i).0.abs() < 1.05 * r.room(i), "{} {}", r.at(i).0, r.room(i)); assert!(r.at(i).1.abs() < 8.0); } }
        }
    }
    /// about as loud at other sample rates
    #[test]
    fn sample_rates_agree() {
        let l = |sr: f64| { let mut t = Almglocken::new(sr); t.single(3, 1.0); 20.0 * rms(&run(&mut t, 0.15)).log10() }; let a = l(48000.0);
        for sr in [44100.0, 96000.0, 192000.0] { assert!((l(sr) - a).abs() < 1.5, "{sr}: {:.1} dB", l(sr) - a); }
    }
}
