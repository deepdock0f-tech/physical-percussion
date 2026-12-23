//! Suspended cymbal: a physical model. docs/SUSP_CYMBAL.md has the reasoning, the sources and the class of every value.
//!
//! - Every natural mode of a tapered bronze shell up to 19 kHz (`cymbal_table`, from analysis/cym_modes.py), with its
//!   radiation in free air. Hammering makes the shell slightly uneven: a pair's two modes ring at slightly different
//!   pitches, and a mode that would radiate badly borrows some of its neighbours' radiation.
//! - A beater with a mass and a contact law meets the edge (or the cup); the force follows from both.
//! - Large bending couples the modes: energy flows from the strong low modes to the higher ones, faster the stronger the
//!   vibration (wave turbulence). Solving that mode by mode costs thousands of times real time; here the energy density
//!   over frequency follows the diffusion law known for vibrating plates, a few hundred times a second, and each mode
//!   gives away its share and receives its share as a push of random sign (`cascade`).
//!
//! `new` allocates; everything else does not.

use crate::cymbal_table::{Mode, M16, M18, M20, RADII};
use crate::gran_cassa::{hertz_filter, vel_to_speed};
use crate::keymap::Art;
use crate::kind::Beater;
use crate::modal::contact_force;
use crate::model::{Model, Stroke};

/// modes per SIMD chunk; chunk 0 holds the rigid motions
const CH: usize = 16;
/// samples between two steps of the energy flow
const STEP: usize = 32;
const NB: usize = 48;
const HANDS: usize = 3;

/// Values that do not come from the shell's geometry (docs/SUSP_CYMBAL.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D (fitted to the recordings' last seconds): loss without the air at 1 kHz (1/s) and its growth with frequency
    pub loss: f64, pub loss_exp: f64,
    /// C/D: relative pitch difference of a pair's two modes (standard deviation)
    pub split: f64,
    /// D: share of the radiation that a mode takes from its neighbours in frequency
    pub mix: f64,
    /// D: how far the neighbours reach (ratio of frequencies)
    pub wide: f64,
    /// D (fitted to the decay above 8 kHz): most radiation loss of one mode (1/s). A flat smooth disc 1.4 mm thick would radiate
    /// its waves away within 0.1 s above 12 kHz (coincidence); the recordings ring there for a second
    pub g_max: f64,
    /// D (fitted to the swell of the roll): strength of the three-wave coupling (`plan`) and its growth with the frequencies
    pub flow: f64, pub flow_f: f64,
    /// D: a mode passes on its energy at most this many times per period
    pub flow_max: f64,
    /// D (fitted to the choked strokes): a hand closed around the edge (kg/s), growing with frequency by 1 + f / 5 kHz
    pub hand: f64,
    /// D: what is heard falls off above this (Hz, 24 dB/octave): all the recordings, also the one that reaches 20 kHz, do
    pub top_hz: f64,
    /// level only
    pub gain: f64,
    /// C: the second hand's place around the edge (rad): not exactly opposite, the cymbal would rock
    pub hands_apart: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { loss: 0.55, loss_exp: 0.66, split: 0.002, mix: 0.8, wide: 1.4, g_max: 0.31, flow: 2.7e5, flow_f: -0.52, flow_max: 0.72, hand: 3.0, top_hz: 13500.0, gain: 0.021, hands_apart: 2.4 }
    }
}

/// Contact of a beater with the thin edge: exponent 3 (soft felt) .. 1.5 (Hertz, wood and metal), force at 3 mm (N).
fn contact(b: &Beater) -> (f64, f64, f64) {
    let h = b.hardness.clamp(0.0, 1.0);
    let alpha = (3.0 - 1.67 * h).max(1.5);
    let f3 = 10f64.powf(0.7 + 2.0 * h + 3.8 * (h - 0.45).max(0.0));
    (f3 / 3e-3f64.powf(alpha), alpha, (b.mass_g * 1e-3).max(1e-3))
}

/// Two bands i, j that feed the bands k, k + 1 (shares b, a).
#[derive(Clone, Copy)]
struct Triad { i: u8, j: u8, k: u8, a: f64, b: f64, w: f64, fi: f64, fj: f64, fs: f64, li: f64, lj: f64 }

struct Hand { on: bool, phi: Vec<f32>, x: f64, v: f64, k: f64, alpha: f64, m: f64, c: f64, d_prev: f64, f: f64, age: u32, off: u32 }

/// A beater drawn across the grooves (articulation G): small knocks, one per groove, while it moves outward.
#[derive(Clone, Copy, Default)]
struct Scrape { left: u32, next: f64, every: f64, r: f64, dr: f64, imp: f64 }

pub struct Cymbal {
    p: Params, sr: f64, dt: f64, a: f64, n: usize, // n: modes, a multiple of CH
    md: &'static [Mode], src: Vec<u32>,            // table entry of each mode (u32::MAX: rigid or empty)
    y: Vec<f32>, v: Vec<f32>, // ω × displacement, velocity (unit modal mass)
    c: Vec<f32>, s: Vec<f32>, // the turn of one sample, without the loss
    rate: Vec<f32>,           // loss per sample (the empty places at the ends: at once)
    cd: Vec<f32>, sd: Vec<f32>, // the turn with the losses of this step
    out: Vec<f32>, iw: Vec<f32>, nd: Vec<u16>, c0: Vec<f32>, s0: Vec<f32>, w: Vec<f64>, edge2: Vec<f32>,
    // bands of the energy flow: chunks [b0[i], b0[i+1])
    nb: usize, b0: [usize; NB + 1], fc: [f64; NB], df: [f64; NB],
    per: [f64; NB], triads: Vec<Triad>,
    dy: Vec<f32>, dv: Vec<f32>, hann: [f32; STEP], soft: usize, // modes below 4 kHz (chunks) take their pushes spread over the step, turning with them
    loud: Vec<f32>, // per chunk: the largest squared level of a mode
    rho: Vec<f32>, // per chunk: loss of amplitude per sample to the flow
    top: usize, tick: usize, hands: [Hand; HANDS], turn: usize, scrape: Scrape, scr: Vec<f32>,
    hand_on: bool, silent: bool, flowing: bool, rng: u64,
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

impl Cymbal {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        let (mass, a, md) = match size { 0 => M16, 1 => M18, _ => M20 };
        let (mass, a, dt) = (mass as f64, a as f64, 1.0 / sr);
        let mut rng = 0x9E37_79B9_7F4A_7C15u64 ^ ((size as u64 + 1) << 32);
        // (table entry, f, cos n phi0, sin n phi0)
        let mut l: Vec<(u32, f64, f64, f64)> = vec![];
        for (i, m) in md.iter().enumerate() {
            let f = m.f as f64;
            if m.n == 0 { l.push((i as u32, f, 1.0, 0.0)); continue; }
            let g = (0..4).map(|_| rnd(&mut rng)).sum::<f64>() * 0.866; // near-normal, variance 1
            let t = rnd(&mut rng) * std::f64::consts::PI;
            l.push((i as u32, f * (1.0 + 0.5 * p.split * g), t.cos(), t.sin()));
            l.push((i as u32, f * (1.0 - 0.5 * p.split * g), -t.sin(), t.cos()));
        }
        l.retain(|m| m.1 < 0.46 * sr);
        l.sort_by(|a, b| a.1.total_cmp(&b.1));
        let n = CH + l.len().div_ceil(CH) * CH;
        // a mode's loss to the air and its sound, both within the limit
        let rad = |e: u32| { let m = &md[e as usize]; let (g, o) = (m.g as f64, (m.p as f64).powi(2)); let k = (p.g_max / g.max(1e-9)).min(1.0); (g * k, o * k) };
        let edge = |e: u32| { let m = &md[e as usize]; let w = m.w[RADII.len() - 1] as f64; w * w * if m.n == 0 { 1.0 } else { 0.5 } };
        // radiation (and the motion of the edge) averaged over the neighbours
        let (mut p2, mut g2, mut w2) = (vec![0.0; l.len()], vec![0.0; l.len()], vec![0.0; l.len()]);
        for i in 0..l.len() {
            let (lo, hi) = (l.partition_point(|m| m.1 < l[i].1 / p.wide), l.partition_point(|m| m.1 < l[i].1 * p.wide));
            let k = (hi - lo) as f64;
            p2[i] = l[lo..hi].iter().map(|m| rad(m.0).1).sum::<f64>() / k;
            w2[i] = l[lo..hi].iter().map(|m| edge(m.0)).sum::<f64>() / k;
            g2[i] = l[lo..hi].iter().map(|m| rad(m.0).0).sum::<f64>() / k;
        }
        let tau = std::f64::consts::TAU;
        let z = || vec![0f32; n];
        let mut q = Cymbal {
            p, sr, dt, a, n, md, src: vec![u32::MAX; n], y: z(), v: z(), c: vec![1.0; n], s: z(), rate: vec![0.7; n], cd: z(), sd: z(), out: z(), iw: z(),
            nd: vec![0; n], c0: z(), s0: z(), w: vec![1.0; n], edge2: z(), nb: 0, b0: [0; NB + 1], fc: [0.0; NB], df: [0.0; NB],
            per: [0.0; NB], triads: vec![], dy: vec![], dv: vec![], soft: 0, hann: std::array::from_fn(|i| 1.0 - (tau * (i as f64 + 0.5) / STEP as f64).cos() as f32), loud: vec![], rho: vec![0.0; n / CH], top: 0, tick: 0,
            hands: std::array::from_fn(|_| Hand { on: false, phi: z(), x: 0.0, v: 0.0, k: 0.0, alpha: 1.5, m: 0.05, c: 0.0, d_prev: 0.0, f: 0.0, age: 0, off: 0 }),
            turn: 0, scrape: Scrape::default(), scr: z(), hand_on: false, silent: true, flowing: false, rng,
        };
        // the cymbal as a whole on its felts: up and down, and tilting about two axes
        for (k, (f, nd, c0, s0)) in [(2.5, 0u16, 1.0, 0.0), (1.2, 1, 1.0, 0.0), (1.3, 1, 0.0, 1.0)].into_iter().enumerate() {
            q.set(k, tau * f, 3.0, 0.0, nd, c0, s0); q.edge2[k] = ((if nd == 0 { 1.0 } else { 2.0 }) / mass) as f32;
            q.w[k] = tau * f; q.src[k] = u32::MAX - 1 - nd as u32;
        }
        for (i, &(e, f, c0, s0)) in l.iter().enumerate() {
            let k = CH + i; let m = &md[e as usize];
            let g = (1.0 - p.mix) * rad(e).0 + p.mix * g2[i] + p.loss * (f / 1000.0).max(0.2).powf(p.loss_exp); // the felts keep the slowest modes from ringing longer
            let o = ((1.0 - p.mix) * rad(e).1 + p.mix * p2[i]).sqrt() * if m.p < 0.0 { -1.0 } else { 1.0 };
            q.src[k] = e; q.set(k, tau * f, g, o, m.n, c0, s0);
            q.edge2[k] = ((1.0 - p.mix) * edge(e) + p.mix * w2[i]) as f32 * (1.0 + f as f32 / 5000.0);
        }
        // bands: about a tenth of an octave wide, whole chunks
        let nc = n / CH; let f_of = |c: usize| q.w[(c * CH).min(n - 1)].max(tau * 20.0) / tau;
        let mut b = vec![1usize]; 
        for c in 2..nc { if b.len() < NB - 1 && f_of(c) > 1.13 * f_of(*b.last().unwrap()) { b.push(c); } }
        b.push(nc);
        q.nb = b.len() - 1;
        for i in 0..q.nb {
            let (f0, f1) = (f_of(b[i]), if i + 1 == q.nb { l.last().unwrap().1 } else { f_of(b[i + 1]) });
            q.b0[i] = b[i]; q.b0[i + 1] = b[i + 1]; q.fc[i] = 0.5 * (f0 + f1); q.df[i] = f1 - f0;
        }
        q.soft = (0..q.nb).find(|&i| q.fc[i] > 4000.0).map_or(nc, |i| q.b0[i]);
        q.dy = vec![0.0; q.soft * CH]; q.dv = vec![0.0; q.soft * CH];
        q.loud = q.out.chunks(CH).map(|c| c.iter().fold(0f32, |m, x| m.max(x * x))).collect();
        q.plan(); q.turns();
        q
    }
    fn set(&mut self, k: usize, w: f64, g: f64, o: f64, n: u16, c0: f64, s0: f64) {
        self.w[k] = w; self.c[k] = (w * self.dt).cos() as f32; self.s[k] = (w * self.dt).sin() as f32; self.rate[k] = (g * self.dt) as f32;
        self.out[k] = (o * self.p.gain / (1.0 + (w / (std::f64::consts::TAU * self.p.top_hz)).powi(8)).sqrt()) as f32; self.iw[k] = (1.0 / w) as f32; self.nd[k] = n; self.c0[k] = c0 as f32; self.s0[k] = s0 as f32;
    }

    /// each mode's displacement at (r / a, angle), for a contact of radius `rc` (m), into `into`
    fn shape(&self, r: f64, ang: f64, rc: f64, into: &mut [f32]) {
        let i = RADII.partition_point(|&x| (x as f64) <= r).clamp(1, RADII.len() - 1);
        let t = ((r - RADII[i - 1] as f64) / (RADII[i] - RADII[i - 1]) as f64).clamp(0.0, 1.0) as f32;
        let mut cs = [(0f32, 0f32); 256];
        for (n, c) in cs.iter_mut().enumerate() { let x = n as f64 * ang; *c = (x.cos() as f32, x.sin() as f32); }
        let m0 = (self.edge2[0] as f64).sqrt() as f32;
        for k in 0..self.n {
            let e = self.src[k];
            let w = if e == u32::MAX { 0.0 } else if e == u32::MAX - 1 { m0 } else if e == u32::MAX - 2 { 2.0 * m0 * r as f32 } else {
                // bending waves shorter than the contact push less
                let kb = (self.w[k] * 0.92 / 0.9e-3 * 1e-3).sqrt();
                let m = &self.md[e as usize]; (m.w[i - 1] + t * (m.w[i] - m.w[i - 1])) * hertz_filter(kb * rc) as f32
            };
            let (c, s) = cs[self.nd[k] as usize];
            into[k] = w * (c * self.c0[k] + s * self.s0[k]);
        }
    }

    /// 0 = the cup's shoulder, 0.5 = the usual spot just inside the edge, 1 = the very edge
    fn radius(p: f64) -> f64 { let p = p.clamp(0.0, 1.0); if p < 0.5 { 0.3 + 1.36 * p } else { 0.98 + 0.04 * (p - 0.5) } }

    fn wake(&mut self) { self.silent = false; self.top = self.n / CH; }

    fn turns(&mut self) {
        let hand = if self.hand_on { (0.5 * self.p.hand * self.dt) as f32 } else { 0.0 };
        for c in 0..self.top {
            let r = self.rho[c];
            for k in c * CH..(c + 1) * CH {
                let l = self.rate[k] + hand * self.edge2[k] + r;
                let g = 1.0 - l * (1.0 - 0.5 * l); // e^-l for a small l
                self.cd[k] = self.c[k] * g; self.sd[k] = self.s[k] * g;
            }
        }
    }

    /// One step of the energy flow: the kinetic equation of three-wave coupling. A curved shell couples its modes
    /// quadratically: two waves f_i, f_j feed a third at f_i + f_j, and it can fall apart into them again. With n = energy
    /// per mode / f, every triad moves W (n_i n_j - n_k (n_i + n_j)); the energy is kept, and equal energy in all modes
    /// is at rest. The gains and losses are then given to the modes: a loss of amplitude and pushes of random sign.
    fn cascade(&mut self) {
        let nb = self.nb; let mut e = [0f64; NB]; let mut last = 0; let mut sum = 0.0; let mut heard = 0.0;
        for i in 0..nb {
            let (k0, k1) = (self.b0[i] * CH, (self.b0[i + 1].min(self.top) * CH).max(self.b0[i] * CH));
            let mut s = [0f32; CH];
            for (y, v) in self.y[k0..k1].chunks_exact(CH).zip(self.v[k0..k1].chunks_exact(CH)) { for l in 0..CH { s[l] += y[l] * y[l] + v[l] * v[l]; } }
            e[i] = 0.5 * s.iter().map(|&x| x as f64).sum::<f64>(); let h = e[i] * self.loud[self.b0[i]] as f64; heard += h; if h > 1e-13 { last = i; } sum += e[i];
        }
        let busy = self.hands.iter().any(|h| h.on) || self.scrape.left > 0;
        if heard < 1e-12 && !busy {
            self.y.fill(0.0); self.v.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); self.flowing = false; self.silent = true; return;
        }
        if !busy {
            // whole chunks at rest: far below hearing, and before their numbers become too small to compute quickly
            for ((y, v), &o) in self.y.chunks_exact_mut(CH).zip(self.v.chunks_exact_mut(CH)).zip(&self.loud) {
                let mut s = 0f32;
                for (y, v) in y.iter_mut().zip(v.iter_mut()) { if y.abs() + v.abs() < 1e-12 { *y = 0.0; *v = 0.0; } s += *y * *y + *v * *v; }
                if s > 0.0 && (s < 1e-18 || s < 1e-7 && s * o < 1e-16) { y.fill(0.0); v.fill(0.0); }
            }
        }
        let (mut n, mut lo, mut ga) = ([0f64; NB + 1], [0f64; NB + 1], [0f64; NB + 1]);
        for i in 0..nb { n[i] = e[i] * self.per[i]; }
        for t in &self.triads {
            let (i, j, k) = (t.i as usize, t.j as usize, t.k as usize);
            let nk = t.b * n[k] + t.a * n[k + 1];
            let up = t.w * n[i] * n[j]; let dn = t.w * (n[i] + n[j]);
            lo[i] += t.li * n[j]; lo[j] += t.lj * n[i];
            ga[k] += t.b * t.fs * up; ga[k + 1] += t.a * t.fs * up;
            lo[k] += t.b * t.fs * dn; lo[k + 1] += t.a * t.fs * dn;
            ga[i] += t.fi * dn * nk; ga[j] += t.fj * dn * nk;
        }
        let dt = STEP as f64 * self.dt; let mut most = 0f64; let (mut kept, mut gain, mut lost) = (0.0, 0.0, 0.0);
        // beyond the last band: gone (the loss there is fast)
        lost += ga[nb];
        for i in 0..nb {
            // the loss coefficients of t.b / t.a above are per n: turn them into rates of the energy
            let l = lo[i] * self.per[i]; let q = 1.0 / (1.0 + l / (self.p.flow_max * self.fc[i] * dt).min(0.5)); // and at most a third of it per step
            lo[i] = l * q; ga[i] *= q; most = most.max(lo[i]);
            kept += e[i] / (1.0 + lo[i]); gain += ga[i] / (1.0 + lo[i]);
        }
        // While a beater is at the cymbal the flow waits: pushes would move the cymbal against it and the contact would turn
        // that into energy from nowhere. (The contact is short against the flow.)
        if most < 1e-6 || self.hands.iter().any(|h| h.on) {
            if self.flowing { self.flowing = false; self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); }
            let keep = self.b0[(last + 1).min(nb)]; if !busy && keep < self.top { for k in keep * CH..self.top * CH { self.y[k] = 0.0; self.v[k] = 0.0; } self.top = keep; }
            self.turns(); return;
        }
        let fix = if gain > 0.0 { ((sum - kept - lost.min(0.5 * (sum - kept))) / gain).clamp(0.0, 4.0) } else { 0.0 };
        self.top = self.n / CH; self.flowing = true;
        for i in 0..nb {
            let d = 1.0 + lo[i]; let inflow = fix * ga[i];
            let (k0, k1) = (self.b0[i] * CH, self.b0[i + 1] * CH);
            // a push of the displacement: the heard velocity stays continuous. Uniform numbers: variance 1/3
            let amp = (6.0 * inflow / (k1 - k0) as f64).sqrt() as f32 * (1.0 / 2147483648.0);
            let mut x = self.rng; let mut after = 0f32; // twice the band's energy with the pushes
            let mut num = || { x = x.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F); ((x >> 32) as u32 as i32) as f32 };
            if self.b0[i + 1] <= self.soft {
                let a = amp * std::f32::consts::FRAC_1_SQRT_2;
                for (((dy, dv), y), v) in self.dy[k0..k1].iter_mut().zip(&mut self.dv[k0..k1]).zip(&self.y[k0..k1]).zip(&self.v[k0..k1]) {
                    let (p, q) = (a * num(), a * num()); *dy = p; *dv = q; after += (y + p) * (y + p) + (v + q) * (v + q);
                }
            } else { for (y, v) in self.y[k0..k1].iter_mut().zip(&self.v[k0..k1]) { *y += amp * num(); after += *y * *y + *v * *v; } }
            // the loss that leaves the band with exactly its share (the pushes may by chance help or hinder the motion)
            let want = 2.0 * (e[i] + inflow) / d;
            let r = if want > 1e-20 && after > 1e-20 { (0.5 * (after as f64 / want).ln() / STEP as f64) as f32 } else { 0.0 };
            for c in self.b0[i]..self.b0[i + 1] { self.rho[c] = r; }
            if self.b0[i + 1] <= self.soft {
                // spread over the step they meet only half of its loss: the other half is taken here
                let st = (-0.5 * r * STEP as f32).exp() / STEP as f32;
                for p in self.dy[k0..k1].iter_mut().chain(&mut self.dv[k0..k1]) { *p *= st; }
            }
            self.rng = x | 1;
        }
        self.turns();
    }
    /// All triads of bands with their coefficients (once, in `with`).
    fn plan(&mut self) {
        let (nb, dt) = (self.nb, STEP as f64 * self.dt);
        let m = |i: usize| ((self.b0[i + 1] - self.b0[i]) * CH) as f64;
        for i in 0..nb { self.per[i] = 1.0 / (m(i) * self.fc[i]); }
        let mut t = vec![];
        for i in 0..nb { for j in i..nb {
            let (fi, fj) = (self.fc[i], self.fc[j]); let fs = fi + fj;
            let k = self.fc[..nb].partition_point(|&f| f <= fs) - 1; // >= j
            let a = if k + 1 < nb { (fs - self.fc[k]) / (self.fc[k + 1] - self.fc[k]) } else if fs > self.fc[nb - 1] + 0.5 * self.df[nb - 1] { 1.0 } else { 0.0 };
            // 1 MJ/Hz^2 sets the unit of `flow`
            let w = dt * self.p.flow * (fi * fj * fs / 1e9).powf(self.p.flow_f) * m(i) * m(j) * if i == j { 0.5 } else { 1.0 };
            t.push(Triad { i: i as u8, j: j as u8, k: k as u8, a, b: 1.0 - a, w, fi, fj, fs, li: w * fi, lj: w * fj });
        } }
        self.triads = t;
    }

    fn hit(&mut self, r: f64, ang: f64, speed: f64, b: &Beater) {
        self.wake(); self.flowing = false; self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0);
        let h = self.hands.iter().position(|h| !h.on).unwrap_or_else(|| (0..HANDS).max_by_key(|&i| self.hands[i].age).unwrap());
        let mut phi = std::mem::take(&mut self.hands[h].phi);
        self.shape(r, ang, 0.35 * b.radius_mm * 1e-3, &mut phi);
        let (k, alpha, m) = contact(b);
        let x0: f64 = phi.iter().zip(&self.y).zip(&self.iw).map(|((p, y), w)| (p * y * w) as f64).sum();
        let c: f64 = phi.iter().zip(&self.s).zip(&self.iw).map(|((p, s), w)| (p * p * s * w) as f64).sum::<f64>() * self.dt;
        self.hands[h] = Hand { on: true, phi, x: x0, v: speed, k, alpha, m, c: c + self.dt * self.dt / m, d_prev: 0.0, f: 0.0, age: 0, off: 0 };
        self.turns();
    }

    fn knock(&mut self) {
        let mut s = std::mem::take(&mut self.scr); let r = self.scrape.r;
        self.shape(r, 0.3, 0.3e-3, &mut s); self.scr = s;
    }
}

impl Model for Cymbal {
    fn strike(&mut self, s: Stroke) {
        let speed = vel_to_speed(s.vel);
        self.hand_on = s.art == Art::Muted || s.hand;
        match s.art {
            Art::Extra(1) => {
                // along the grooves (about 0.8 mm apart) from the middle of the bow to the edge
                self.wake();
                let v = 0.25 + 0.08 * speed; let (r0, r1) = (0.45, 0.96);
                let every = 0.8e-3 / v * self.sr;
                let steps = ((r1 - r0) * self.a / 0.8e-3) as u32;
                self.scrape = Scrape { left: steps, next: 0.0, every, r: r0, dr: (r1 - r0) / steps as f64, imp: 0.12e-3 * speed };
                self.knock(); self.turns();
            }
            Art::Extra(_) => { let j = 0.4 * rnd(&mut self.rng); self.hit(0.27, j, speed, &s.beater); }
            _ => {
                self.turn ^= 1;
                let side = if s.in_roll || s.roll_interval > 0.0 { self.turn as f64 * self.p.hands_apart } else { 0.0 };
                let (dr, da) = (0.008 * rnd(&mut self.rng), 0.06 * rnd(&mut self.rng));
                self.hit((Self::radius(s.position) + dr).min(1.0), side + da, speed, &s.beater);
            }
        }
    }
    fn damp(&mut self) { self.hand_on = true; self.scrape.left = 0; self.turns(); }
    fn silence(&mut self) {
        self.y.fill(0.0); self.v.fill(0.0); self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); self.flowing = false; self.silent = true; self.scrape.left = 0; self.tick = 0;
        for h in &mut self.hands { h.on = false; }
    }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        if self.tick == 0 { self.cascade(); if self.silent { return 0.0; } }
        let n = self.top * CH;
        let mut acc = [0f32; CH];
        if self.flowing {
            let m = self.soft * CH;
            let h = self.hann[self.tick]; // the pushes swell and fade: no corner that would sound at high frequencies
            let (dy, dv, y, v, c, s) = (&mut self.dy[..m], &mut self.dv[..m], &mut self.y[..m], &mut self.v[..m], &self.c[..m], &self.s[..m]);
            for k in 0..m { let (a, b) = (dy[k], dv[k]); y[k] += h * a; v[k] += h * b; dy[k] = c[k] * a + s[k] * b; dv[k] = c[k] * b - s[k] * a; }
        }
        {
            let (y, v, c, s, o) = (&mut self.y[..n], &mut self.v[..n], &self.cd[..n], &self.sd[..n], &self.out[..n]);
            for ((((y, v), c), s), o) in y.chunks_exact_mut(CH).zip(v.chunks_exact_mut(CH)).zip(c.chunks_exact(CH)).zip(s.chunks_exact(CH)).zip(o.chunks_exact(CH)) {
                let y: &mut [f32; CH] = y.try_into().unwrap(); let v: &mut [f32; CH] = v.try_into().unwrap();
                let (c, s, o): (&[f32; CH], &[f32; CH], &[f32; CH]) = (c.try_into().unwrap(), s.try_into().unwrap(), o.try_into().unwrap());
                for l in 0..CH {
                    let (a, b) = (y[l], v[l]);
                    let vn = c[l] * b - s[l] * a;
                    y[l] = c[l] * a + s[l] * b; v[l] = vn; acc[l] += o[l] * vn;
                }
            }
        }
        self.tick = (self.tick + 1) % STEP;
        let mut sum: f64 = acc.iter().map(|&x| x as f64).sum();
        if self.scrape.left > 0 {
            self.scrape.next -= 1.0;
            if self.scrape.next <= 0.0 {
                self.scrape.next += self.scrape.every * (1.0 + 0.15 * rnd(&mut self.rng));
                self.scrape.left -= 1; self.scrape.r += self.scrape.dr;
                if self.scrape.left % 8 == 0 { self.knock(); }
                let imp = (self.scrape.imp * (1.0 + 0.6 * rnd(&mut self.rng))) as f32;
                for (v, p) in self.v.iter_mut().zip(&self.scr) { *v += imp * p; }
            }
        }
        for h in 0..HANDS {
            if !self.hands[h].on { continue; }
            let hd = &mut self.hands[h];
            let mut part = [0f32; CH];
            for ((p, y), w) in hd.phi.chunks_exact(CH).zip(self.y.chunks_exact(CH)).zip(self.iw.chunks_exact(CH)) {
                for l in 0..CH { part[l] += p[l] * y[l] * w[l]; }
            }
            let at: f64 = part.iter().map(|&x| x as f64).sum();
            hd.x += hd.v * self.dt;
            let free = hd.x - at;
            let f = contact_force(free, hd.c, hd.k, hd.alpha, 0.3, hd.d_prev, self.dt, hd.f);
            hd.d_prev = free - hd.c * f; hd.f = f; hd.age += 1;
            if f > 0.0 {
                hd.off = 0;
                hd.v -= f * self.dt / hd.m; hd.x -= f * self.dt * self.dt / hd.m;
                let j = (f * self.dt) as f32; let mut add = [0f32; CH];
                for (((((p, y), v), s), c), o) in hd.phi.chunks_exact(CH).zip(self.y.chunks_exact_mut(CH)).zip(self.v.chunks_exact_mut(CH)).zip(self.s.chunks_exact(CH)).zip(self.c.chunks_exact(CH)).zip(self.out.chunks_exact(CH)) {
                    for l in 0..CH { let q = p[l] * j; y[l] += s[l] * q; let dv = c[l] * q; v[l] += dv; add[l] += o[l] * dv; }
                }
                sum += add.iter().map(|&x| x as f64).sum::<f64>();
            } else { hd.off += 1; }
            // the player lifts the beater
            if hd.off > (0.003 * self.sr) as u32 || hd.age > (0.03 * self.sr) as u32 { hd.on = false; }
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    fn st(art: Art, vel: f64, b: usize, roll: f64) -> Stroke { Stroke { art, vel, in_roll: roll > 0.0, roll_interval: roll, position: 0.5, beater: Kind::SuspCymbal.beaters()[b], muffle: false, hand: false } }
    fn energy(c: &Cymbal) -> f64 { 0.5 * c.y.iter().zip(&c.v).map(|(y, v)| (y * y + v * v) as f64).sum::<f64>() }

    #[test]
    fn stays_finite_and_below_full_scale() {
        for size in 0..3 { for b in 0..Kind::SuspCymbal.beaters().len() {
            let mut c = Cymbal::new(size, 48000.0); let mut p = 0f64;
            for i in 0..48000 { if i % 3428 == 0 { c.strike(st(Art::Hit, 1.0, b, 1.0 / 14.0)); } let x = c.tick(); assert!(x.is_finite()); p = p.max(x.abs()); }
            assert!(p > 0.05 && p < 0.89, "size {size} beater {b}: {p}");
        } }
    }
    #[test]
    fn the_flow_adds_no_energy() {
        // no losses, no beater: the triads only move energy about
        let mut c = Cymbal::with(1, 48000.0, Params { loss: 0.0, ..Default::default() });
        c.rate.fill(0.0); c.wake();
        for k in 3 * CH..6 * CH { c.v[k] = 0.1; }
        let hi = |c: &Cymbal| c.v[10 * CH..].iter().map(|v| (v * v) as f64).sum::<f64>();
        let (e0, h0) = (energy(&c), hi(&c));
        for _ in 0..4800 { c.tick(); }
        let (e, h) = (energy(&c), hi(&c));
        assert!(h > h0 + 0.01 * e0, "nothing moved: {h}");
        assert!(e < 1.1 * e0 && e > 0.8 * e0, "{e0} -> {e}");
    }
    #[test]
    fn a_stroke_brings_no_more_than_the_beater_has() {
        for size in 0..3 { for b in [0, 1, 4] {
            let mut c = Cymbal::new(size, 48000.0); let m = Kind::SuspCymbal.beaters()[b].mass_g * 1e-3;
            let each = 0.5 * m * vel_to_speed(1.0).powi(2);
            let mut before = 0.0;
            for i in 0..96000 {
                if i % 3428 == 0 { before = energy(&c); c.strike(st(Art::Hit, 1.0, b, 1.0 / 14.0)); }
                c.tick();
                // the moving cymbal can also throw the beater back faster or slower: a margin
                if i % 3428 == 3000 { let e = energy(&c); assert!(e < before + 2.0 * each, "size {size} beater {b}: {before} -> {e}, the beater has {each}"); }
            }
        } }
    }
    #[test]
    fn louder_is_brighter_later_and_the_hand_stops_it() {
        // share of the energy above 3 kHz 0.3 s after a timpani mallet's stroke
        let share = |vel: f64| { let mut c = Cymbal::new(1, 48000.0); c.strike(st(Art::Hit, vel, 4, 0.0)); for _ in 0..14400 { c.tick(); }
            let k = c.w.iter().position(|&w| w > 18850.0).unwrap(); let hi: f32 = c.v[k..].iter().map(|v| v * v).sum(); hi as f64 / energy(&c) };
        assert!(share(0.8) > 30.0 * share(0.2));
        let mut c = Cymbal::new(1, 48000.0); c.strike(st(Art::Hit, 0.8, 1, 0.0));
        for _ in 0..9600 { c.tick(); } let a = energy(&c); c.damp(); for _ in 0..24000 { c.tick(); }
        assert!(energy(&c) < 1e-3 * a, "{} {}", a, energy(&c));
        for _ in 0..48000 * 8 { c.tick(); } assert!(c.is_silent());
    }
    #[test]
    fn no_hum_is_left_when_the_ring_dies_away() {
        // after a swell on the 16" (timpani mallets) the owner heard a low hum: the high frequencies had died too fast and a few
        // modes near 400 and 480 Hz stood alone. Level of 300-520 Hz against 1.5-6 kHz 4 s after the last stroke: then +2.6 dB
        let mut c = Cymbal::new(0, 48000.0);
        for i in 0..96000 { if i % 3692 == 0 { c.strike(st(Art::Hit, 0.04 + 0.85 * (i as f64 / 96000.0).powi(2), 4, 1.0 / 13.0)); } c.tick(); }
        for _ in 0..192000 { c.tick(); }
        let heard = |a: f64, b: f64| { let t = std::f64::consts::TAU; (0..c.n).filter(|&k| c.w[k] > a * t && c.w[k] < b * t).map(|k| ((c.y[k] * c.y[k] + c.v[k] * c.v[k]) * c.out[k] * c.out[k]) as f64).sum::<f64>() };
        let d = 10.0 * (heard(300.0, 520.0) / heard(1500.0, 6000.0)).log10();
        assert!(d < 0.0, "{d:.1} dB");
    }
    #[test]
    fn rings_out_to_silence() {
        let mut c = Cymbal::new(0, 48000.0); c.strike(st(Art::Hit, 0.3, 0, 0.0));
        let mut n = 0; while !c.is_silent() && n < 48000 * 90 { c.tick(); n += 1; }
        assert!(c.is_silent(), "still sounding"); assert_eq!(c.tick(), 0.0);
        println!("silent after {:.1} s", n as f64 / 48000.0);
    }
}
