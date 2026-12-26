//! Mahler's hammer (Symphony No. 6): a physical model. docs/HAMMER.md has the reasoning, the sources and the class of every value.
//!
//! - A wooden mallet of 9 or 5 kg comes down on a thick wooden block fastened to a plywood box, or straight on a larger box.
//!   How box and block vibrate and how that is heard is worked out beforehand (`hammer_table`, from analysis/ham_modes.py).
//! - The mallet meets the wood as a slightly crowned face does (Hertz, with loss), is thrown back, and falls again under its weight and
//!   the hands, until they catch it. Block and top are joined in twelve places by stiff springs with loss.
//! - The mallet's face comes down all but level and bears in four quarters: a soft blow meets the wood with the whole face as a hard one does.
//!   The air under the face is driven out and stops when the face is down.
//! - What the wood radiates is summed over the surface, each part with the time its sound takes, in one steep direction (`Mode::heard`).
//! - The box stands on the hollow floor of a stage, which vibrates and sounds as well.
//!
//! `new` allocates; everything else does not.

use crate::hammer_table::{BLOCK, BOX, DECK, LARGE, SEATS, SPOTS, TIMES};
use crate::kind::Beater;
use crate::modal::{add32, dot32};
use crate::model::{Model, Stroke};

/// One vibration of box or block, for a modal mass of 1 kg (z upwards).
pub struct Mode {
    pub f: f64,
    /// sound pressure (Pa at 1 m) per unit acceleration, mean over all directions: in phase with it, a quarter turn ahead of it. For the loss alone
    pub p: [f64; 2],
    /// motion at the struck places (`SPOTS`), where block and top touch, of the lower edge
    /// (four places under the mallet's face each: left, right, back, front)
    pub struck: [[f64; 4]; 4],
    pub seat: [f64; SEATS],
    pub base: f64,
    /// what is heard (Pa at 1 m per unit acceleration) of the parts of the surface whose sound arrives at each of `TIMES`
    pub heard: [f64; TIMES.len()],
}

const RHO: f64 = 1.204;
const G: f64 = 9.81;
/// After `LATE` (s) only the modes below `LOW` (Hz) go on: the others have fallen by 80 dB and more.
const LOW: f64 = 1500.0;
const LATE: f64 = 0.05;

#[derive(Clone, Copy, PartialEq)]
enum Part { Box, Block, Deck }

/// Values that do not come from the geometry (docs/HAMMER.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D: speed of the head (m/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// D: how much the struck place varies from blow to blow (share of half the block)
    pub vary: f64,
    /// D: how far from level the face lands (degrees): along the handle, across it; the direction changes from blow to blow with `vary`
    pub pitch: f64, pub roll: f64,
    /// D: radius of the crown of the worn face (m)
    pub crown: f64,
    /// D: stiffness of the struck surface (E', Pa): wood across the grain under a hard thin sheet
    pub wood: f64,
    /// C: loss in the contact, wood that is crushed (s/m)
    pub lambda: f64,
    /// D: force of the hands downwards at the blow (N); the way back (m) after which they hold the mallet off the block
    pub hands: f64, pub catch: f64,
    /// C: stiffness of each place where block and top are joined (N/m), and its loss (N s/m per N/m)
    pub seat_k: f64, pub seat_loss: f64,
    /// D: loss factors of the box (with its joints) and of the block
    pub eta_box: f64, pub eta_block: f64,
    /// C: how the box's loss factor falls with frequency (exponent; `eta_box` is its value at 500 Hz): joints take more at low frequencies
    pub eta_fall: f64,
    /// D: stiffness between the box's lower edge and the floor (N/m), its loss (N s/m per N/m), loss factor of the floor
    pub edge_k: f64, pub edge_loss: f64, pub eta_deck: f64,
    /// C: how much stronger the high sound is in a hall than in the one direction that is computed (it leaves at steep angles and comes back
    /// from walls and ceiling): amplitude far above `lift_f` (Hz), first order
    pub lift: f64, pub lift_f: f64,
    /// C: the air driven out from under the face at the first touch, 1 as computed without the rush through the narrowing gap; and how long it takes to stop (s), about radius / speed of sound
    pub slap: f64, pub slap_t: f64,
    /// D: loss under a hand (1/s)
    pub hand: f64,
    /// level only: output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { speed: 9.0, speed_e: 1.2, vary: 0.04, pitch: 0.02, roll: 0.02, crown: 100.0, wood: 4.0e9, lambda: 0.2, hands: 60.0, catch: 0.01, seat_k: 8.0e6, seat_loss: 5.0e-4,
            eta_box: 0.03, eta_block: 0.04, eta_fall: 0.0, edge_k: 5.0e7, edge_loss: 8e-4, eta_deck: 0.2, lift: 2.2, lift_f: 1500.0, slap: 1.5, slap_t: 1.0e-4, hand: 60.0, gain: 0.0141 }
    }
}

/// Sound on its way: what leaves the surface now is heard at `TIMES`. Filled with volume velocity (Pa s), read as its change.
struct Way { line: Vec<f64>, at: usize, steps: Vec<(usize, f64)>, middle: usize, last: f64, fly: f64, low: f64 }
impl Way {
    fn new(sr: f64) -> Self {
        let first = TIMES.iter().copied().fold(0.0, f64::min); let at = |t: f64| { let x = (t - first) * 1e-3 * sr; (x as usize, x.fract()) };
        let steps: Vec<_> = TIMES.iter().map(|&t| at(t)).collect(); let middle = at(0.0).0;
        Way { line: vec![0.0; steps.iter().map(|s| s.0).max().unwrap_or(0) + 3], at: 0, steps, middle, last: 0.0, fly: 0.0, low: 0.0 }
    }
    fn add(&mut self, late: usize, x: f64) { let n = self.line.len(); let mut i = self.at + late; if i >= n { i -= n; } self.line[i] += x; }
    fn tick(&mut self) -> f64 { let x = std::mem::take(&mut self.line[self.at]); self.at = (self.at + 1) % self.line.len(); let d = x - self.last; self.last = x; d }
    fn quiet(&mut self) { self.line.fill(0.0); self.last = 0.0; self.fly = 0.0; self.low = 0.0; }
}

/// The turn of all modes over one step.
struct Turn { qq: Vec<f32>, qv: Vec<f32>, vq: Vec<f32>, vv: Vec<f32> }

pub struct Hammer {
    way: Way, heard: Vec<Vec<f32>>, low: usize, live: usize,
    p: Params, sr: f64, over: usize, h: f64,
    /// one step while the mallet is near, a longer one (two steps) after it
    fine: Turn, coarse: Turn,
    q: Vec<f32>, v: Vec<f32>,
    // rows: the places where block and top are joined (box − block), the lower edge (box − floor), the struck places, the struck place now
    seat: Vec<Vec<f32>>, base: Vec<f32>, spots: Vec<[Vec<f32>; 4]>, struck: [Vec<f32>; 4],
    seat_d: [f64; SEATS],
    // mallet: height, speed, mass, first length vibration of the head
    x: f64, u: f64, m: f64, kc: f64, d0: [f64; 4],
    /// its angles across and along the handle, their speeds, 1 / inertia, half the width of the face's quarters
    ang: [f64; 2], spin: [f64; 2], inv: [f64; 2], arm: f64, ring: (f64, f64), air: [f64; 2], landed: bool, stop: f64, dc: f64, area: f64, rw: f64, rg: f64, rs: f64,
    blow: f64, present: bool, silent: bool, age: f64, held: f64, holding: bool, count: u32, since: u32, rng: u64,
}

impl Hammer {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        // the block: spruce across the grain, softer than birch plywood
        let p = if size == 0 { Params { wood: 0.36 * p.wood, ..p } } else { p };
        let (a, b): (&[Mode], &[Mode]) = if size == 0 { (&BOX, &BLOCK) } else { (&LARGE, &[]) };
        let lim = 0.45 * sr;
        let mut all: Vec<(&Mode, Part)> = a.iter().map(|m| (m, Part::Box)).chain(b.iter().map(|m| (m, Part::Block))).chain(DECK.iter().map(|m| (m, Part::Deck))).filter(|m| m.0.f < lim).collect();
        // by frequency: the high ones are over first, and are then left out
        all.sort_by(|a, b| a.0.f.total_cmp(&b.0.f));
        // whole chunks of 16 for the single precision loops
        let n = all.len().div_ceil(16) * 16;
        let low = (all.iter().filter(|m| m.0.f < LOW).count().div_ceil(16) * 16).min(n);
        let over = (176400.0 / sr).round().max(1.0) as usize; let over = over.div_ceil(2) * 2; let h = 1.0 / sr / over as f64;
        let row = |f: &dyn Fn(&Mode, Part) -> f64| -> Vec<f32> { (0..n).map(|k| all.get(k).map_or(0.0, |m| f(m.0, m.1) as f32)).collect() };
        let w = |m: &Mode| std::f64::consts::TAU * m.f;
        // loss: in the wood, and what the sound carries off
        let loss = |m: &Mode, part: Part| 0.5 * w(m) * match part { Part::Box => (p.eta_box * (m.f.max(50.0) / 500.0).powf(-p.eta_fall)).min(0.3), Part::Block => p.eta_block, Part::Deck => p.eta_deck } + std::f64::consts::PI * (m.p[0].powi(2) + m.p[1].powi(2)) * w(m).powi(2) / 413.0;
        let turn = |h: f64| {
            let e = |i: usize| row(&|m, b| {
                let g = loss(m, b); let w0 = w(m); if w0 == 0.0 { return [1.0, h, 0.0, 1.0][i]; }
                let wd = (w0 * w0 - g * g).max(1e-6).sqrt(); let (r, c, s) = ((-g * h).exp(), (wd * h).cos(), (wd * h).sin() / wd);
                [r * (c + g * s), r * s, -r * w0 * w0 * s, r * (c - g * s)][i]
            });
            Turn { qq: e(0), qv: e(1), vq: e(2), vv: e(3) }
        };
        let heard: Vec<Vec<f32>> = (0..TIMES.len()).map(|c| { let mut r = row(&|m, _| m.heard[c]); let used = r.iter().rposition(|x| *x != 0.0).map_or(0, |k| k + 1); r.truncate(used.div_ceil(16) * 16); r }).collect();
        let seat: Vec<Vec<f32>> = if b.is_empty() { vec![] } else { (0..SEATS).map(|c| row(&|m, part| if part == Part::Block { -m.seat[c] } else { m.seat[c] })).collect() };
        let base = row(&|m, part| if part == Part::Deck { -m.base } else { m.base });
        let spots: Vec<[Vec<f32>; 4]> = (0..SPOTS.len()).map(|c| std::array::from_fn(|q| row(&|m, _| m.struck[c][q]))).collect();
        Hammer {
            way: Way::new(sr), heard, low, live: n, fine: turn(h), coarse: turn(2.0 * h), q: vec![0.0; n], v: vec![0.0; n],
            struck: spots[0].clone(), seat, base, spots,
            seat_d: [0.0; SEATS], x: 0.0, u: 0.0, m: 1.0, kc: 0.0, d0: [0.0; 4], ang: [0.0; 2], spin: [0.0; 2], inv: [0.0; 2], arm: 0.05, ring: (0.0, 0.0), air: [0.0; 2], landed: true, stop: 1.0, dc: 1.0, area: 0.0, rw: 1.0, rg: 0.0, rs: 0.0,
            blow: 0.0, present: false, silent: true, age: 0.0, held: 1.0, holding: false, count: 0, since: 0, rng: 0x9E37_79B9_7F4A_7C15, p, sr, over, h,
        }
    }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

    fn hit(&mut self, b: &Beater, place: f64, speed: f64) {
        let s = place.clamp(0.0, 1.0) * (SPOTS.len() - 1) as f64; let i = (s as usize).min(SPOTS.len() - 2); let a = (s - i as f64) as f32;
        for q in 0..4 {
            for k in 0..self.struck[q].len() { self.struck[q][k] = (1.0 - a) * self.spots[i][q][k] + a * self.spots[i + 1][q][k]; }
        }
        self.m = (b.mass_g * 1e-3).max(0.05);
        // the head's face in series with the struck wood; hardness 1: end grain, 0.5: leather and felt, 100 times softer
        let face = 1.3e10 * 10f64.powf(-6.0 * (1.0 - b.hardness.clamp(0.0, 1.0)));
        self.kc = 4.0 / 3.0 / (1.0 / face + 1.0 / self.p.wood) * (self.p.crown * b.radius_mm / 72.5).max(1e-3).sqrt();
        // up to this depth only the middle of the crown touches; beyond it the whole face does, and it is as stiff as a flat one
        self.dc = (b.radius_mm * 1e-3).powi(2) / (self.p.crown * b.radius_mm / 72.5).max(1e-3);
        // the air under the face leaves at the speed of the mallet until the face is down
        self.area = std::f64::consts::PI * (b.radius_mm * 1e-3).powi(2); self.air = [self.area * speed; 2]; self.landed = false;
        // leather and felt give way and let the air out more slowly
        self.stop = self.p.slap_t * 10f64.powf(2.0 * (1.0 - b.hardness.clamp(0.0, 1.0)));
        // the head as a rod: hornbeam 4050 m/s along the grain, length 3.86 radii; its ends move sqrt(2 / m) for a modal mass of 1
        self.rw = std::f64::consts::PI * 4050.0 / (3.86 * b.radius_mm.max(10.0) * 1e-3); self.rg = 0.01 * self.rw; self.rs = (2.0 / self.m).sqrt();
        // the head turns easily about the handle, hardly at all along it (a handle of 1 m and 0.8 kg goes with it)
        let r = b.radius_mm * 1e-3; let head = self.m * (0.25 * r * r + (3.86 * r).powi(2) / 12.0);
        self.arm = 0.69 * r; self.inv = [1.0 / head, 1.0 / (head + 0.8 / 3.0)]; self.spin = [0.0; 2];
        let v = self.p.vary * 10.0; let (e, f) = (1.0 + v * self.rnd(), 1.0 + v * self.rnd()); self.ang = [(self.p.roll * e).to_radians(), (self.p.pitch * f).to_radians()];
        // the lowest quarter is just touching
        self.x = (0..4).map(|q| dot32(&self.struck[q], &self.q) - self.lean(q)).fold(f64::MIN, f64::max); self.u = -speed; self.d0 = [0.0; 4]; self.ring = (0.0, 0.0);
        self.present = true; self.silent = false; self.live = self.q.len(); self.age = 0.0; self.since = 0; self.held = 1.0; self.holding = false; self.count = 0;
    }

    /// height of one quarter of the face above its middle
    fn lean(&self, q: usize) -> f64 { self.arm * match q { 0 => -self.ang[0], 1 => self.ang[0], 2 => -self.ang[1], _ => self.ang[1] } }

    /// one step; returns the sound that does not come from the modes (Pa at 1 m)
    fn step(&mut self, long: bool) -> f64 {
        let (t, h) = if long { (&self.coarse, 2.0 * self.h) } else { (&self.fine, self.h) }; let n = self.live;
        {
            let (q, v, a, b, c, d) = (&mut self.q[..n], &mut self.v[..n], &t.qq[..n], &t.qv[..n], &t.vq[..n], &t.vv[..n]);
            for k in 0..n { let (x, y) = (q[k], v[k]); q[k] = a[k] * x + b[k] * y; v[k] = c[k] * x + d[k] * y; }
        }
        let mut direct = 0.0;
        // the forces from the places after the turn, all at once
        let mut f = [0.0f64; SEATS];
        for (c, r) in self.seat.iter().enumerate() {
            let d = dot32(&r[..n], &self.q[..n]); let rate = (d - self.seat_d[c]) / h; self.seat_d[c] = d;
            f[c] = self.p.seat_k * (d + self.p.seat_loss * rate);
        }
        // the box rests on the floor and stays on it: with its own weight alone it would hop and land again 0.1 s later, which the recording does not show (docs/HAMMER.md §10)
        let floor = -self.p.edge_k * (dot32(&self.base[..n], &self.q[..n]) + self.p.edge_loss * dot32(&self.base[..n], &self.v[..n]));
        let (mut blow, mut hits) = (0.0, [0.0f64; 4]);
        if self.present {
            let (rx, rv) = self.ring; let end = self.x - self.rs * rx;
            for q in 0..4 {
                let d = dot32(&self.struck[q], &self.q) - end - self.lean(q);
                if d > 0.0 { hits[q] = (0.25 * self.kc * (if d < self.dc { d * d.sqrt() } else { self.dc.sqrt() * (1.5 * d - 0.5 * self.dc) }) * (1.0 + self.p.lambda * (d - self.d0[q]) / h)).max(0.0); }
                self.d0[q] = d;
            }
            blow = hits.iter().sum();
            let open = if self.landed { 0.0 } else { hits.iter().filter(|f| **f == 0.0).count() as f64 / 4.0 }; self.landed |= open == 0.0;
            let out = self.area * open * (-self.u).max(0.0); let a = h / self.stop;
            self.air[0] += a * (out - self.air[0]); self.air[1] += a * (self.air[0] - self.air[1]);
            direct += self.p.slap * RHO / std::f64::consts::TAU * (self.air[0] - self.air[1]) / self.stop;
            for (k, l, r) in [(0, 0, 1), (1, 2, 3)] { self.spin[k] += self.inv[k] * self.arm * (hits[r] - hits[l]) * h; self.ang[k] += self.spin[k] * h; }
            // the weight and the hands that still follow
            let down = self.m * G + self.p.hands;
            self.u += (blow - down) * h / self.m; self.x += self.u * h;
            let rv = (rv - (self.rw * self.rw * rx + self.rs * blow) * h) * (-2.0 * self.rg * h).exp(); self.ring = (rx + rv * h, rv);
            // the far end of the head pushes air: a piston much wider than the waves (7 kHz), so in the mean over the half space
            // rho c v sqrt(area / 2 pi); of its movement only the ringing counts, hence v from the displacement
            let area = std::f64::consts::PI * 0.0725f64.powi(2) * (self.m / 5.0).powf(2.0 / 3.0);
            direct += RHO * 343.0 * (area / std::f64::consts::TAU).sqrt() * self.rs * self.rw * rx;
            self.age += h;
            // thrown back this far it stays in the hands (docs/HAMMER.md §4)
            if self.top_gap() < -self.p.catch || self.age > 0.3 { self.present = false; }
        }
        for (c, r) in self.seat.iter().enumerate() { if f[c] != 0.0 { add32(&mut self.v[..n], &r[..n], (-f[c] * h) as f32, false); } }
        add32(&mut self.v[..n], &self.base[..n], (floor * h) as f32, false);
        for q in 0..4 { if hits[q] > 0.0 { add32(&mut self.v, &self.struck[q], (-hits[q] * h) as f32, false); } }
        self.blow = blow;
        direct
    }
    /// for the measurement: force of the mallet (N), its speed (m/s, upwards), mean gap under the block (m)
    pub fn look(&self) -> (f64, f64, f64) { (self.blow, self.u, -self.seat_d.iter().sum::<f64>() / SEATS as f64) }
    /// how deep the deepest quarter of the face is in the wood (negative: how far off)
    fn top_gap(&self) -> f64 { self.d0.iter().copied().fold(f64::MIN, f64::max) }
    fn quiet(&mut self) { self.way.quiet(); self.q.fill(0.0); self.v.fill(0.0); self.seat_d = [0.0; SEATS]; self.present = false; self.silent = true; self.held = 1.0; self.holding = false; }
}

impl Model for Hammer {
    fn strike(&mut self, s: Stroke) {
        let speed = self.p.speed * s.vel.clamp(0.0, 1.0).powf(self.p.speed_e); if speed <= 0.0 { return; }
        // 0 the middle, 0.5 the usual place, about half way out, 1 near a corner
        let place = (1.0 - (1.0 - s.position.clamp(0.0, 1.0)).powf(2.6)) + self.p.vary * self.rnd(); self.hit(&s.beater, place, speed);
    }
    fn damp(&mut self) { self.holding = true; }
    fn silence(&mut self) { self.quiet(); }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        let long = !self.present || self.age > 0.02 && self.top_gap() < -1e-4;
        let n = if long { self.over / 2 } else { self.over };
        let mut y = 0.0; for _ in 0..n { y += self.step(long); }
        self.count += 1; self.since = self.since.saturating_add(1);
        if !self.present && self.live > self.low && self.since as f64 > LATE * self.sr { self.q[self.low..].fill(0.0); self.v[self.low..].fill(0.0); self.live = self.low; }
        if self.count >= 256 {
            self.count = 0;
            // about −90 dB against a full blow (kinetic energy); what is left is the floor's slowest motion
            if !self.present && self.v.iter().map(|v| v * v).sum::<f32>() < 1e-7 { self.quiet(); return 0.0; }
        }
        if self.holding { self.held *= (-self.p.hand / self.sr).exp(); if self.held < 1e-6 { self.quiet(); return 0.0; } }
        let y = y / n as f64;
        for (c, r) in self.heard.iter().enumerate() {
            let k = r.len().min(self.live); let x = dot32(&r[..k], &self.v[..k]); let (i, a) = self.way.steps[c]; self.way.add(i, (1.0 - a) * x); self.way.add(i + 1, a * x);
        }
        let m = self.way.middle; self.way.fly += y / self.sr; let f = self.way.fly; self.way.add(m, f);
        let x = self.way.tick() * self.sr; self.way.low += (1.0 - (-std::f64::consts::TAU * self.p.lift_f / self.sr).exp()) * (x - self.way.low);
        self.p.gain * self.held * (x + (self.p.lift - 1.0) * (x - self.way.low))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Art;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(vel: f64, b: usize, pos: f64) -> Stroke { Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: pos, beater: Kind::Hammer.beaters()[b], muffle: false, hand: false } }
    /// no variation from blow to blow
    fn still() -> Params { Params { vary: 0.0, ..Params::default() } }
    fn run(t: &mut Hammer, secs: f64) -> Vec<f64> { (0..(secs * t.sr) as usize).map(|_| t.tick()).collect() }
    fn energy(x: &[f64]) -> f64 { x.iter().map(|v| v * v).sum() }
    /// energy between two frequencies, by lines 1 / length apart
    fn band(x: &[f64], lo: f64, hi: f64) -> f64 {
        let step = SR / x.len() as f64;
        ((lo / step) as usize..(hi / step) as usize).map(|i| {
            let w = std::f64::consts::TAU * i as f64 / x.len() as f64;
            let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (n, v)| (a + v * (w * n as f64).cos(), b + v * (w * n as f64).sin())); a * a + b * b
        }).sum()
    }

    /// the balance of the bands against the reverberation of the owner's recording (docs/HAMMER.md §6), 400 Hz to 5 kHz, within 7 dB
    #[test]
    fn balance_of_the_recording() {
        let mut t = Hammer::with(0, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.1);
        let l: Vec<f64> = [(355.0, 710.0, 5.3), (710.0, 1420.0, 4.5), (1420.0, 2840.0, 0.2), (2840.0, 5680.0, -9.1)].iter().map(|&(a, b, r)| 10.0 * band(&x, a, b).log10() - r).collect();
        let m = l.iter().sum::<f64>() / 4.0; assert!(l.iter().all(|v| (v - m).abs() < 7.0), "{:?}", l.iter().map(|v| v - m).collect::<Vec<_>>());
    }
    /// the large box against the owner's four recordings without other sounds: octaves 125 Hz to 4 kHz, within 6 dB (docs/HAMMER.md §11)
    #[test]
    fn body_of_the_large_box() {
        let mut t = Hammer::with(1, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.2);
        let l: Vec<f64> = [(125.0, 9.6), (250.0, 4.6), (500.0, 4.3), (1000.0, 5.5), (2000.0, 5.1), (4000.0, 1.1)].iter().map(|&(f, r): &(f64, f64)| 10.0 * band(&x, f / 1.414, f * 1.414).log10() - r).collect();
        let m = l.iter().sum::<f64>() / l.len() as f64; assert!(l.iter().all(|v| (v - m).abs() < 6.0), "{:?}", l.iter().map(|v| v - m).collect::<Vec<_>>());
    }
    #[test]
    fn stays_finite_falls_silent_and_starts_again() {
        for sr in [44100.0, 48000.0, 96000.0] { for size in 0..2 { for b in 0..3 { for pos in [0.0, 0.5, 1.0] {
            let mut t = Hammer::new(size, sr); assert!(t.is_silent());
            // struck again while it still sounds
            for _ in 0..4 { t.strike(st(1.0, b, pos)); assert!(run(&mut t, 0.03).iter().all(|x| x.is_finite() && x.abs() < 50.0)); }
            assert!(!t.is_silent()); run(&mut t, 4.0); assert!(t.is_silent(), "{sr} {size} {b} {pos}"); assert_eq!(t.tick(), 0.0);
        } } } }
    }
    /// the sound carries a small part of what the mallet brings (well under 15 %)
    #[test]
    fn radiates_less_than_the_mallet_brings() {
        for size in 0..2 { for b in 0..3 { for vel in [0.4, 1.0] {
            let p = still(); let mut t = Hammer::with(size, SR, p); t.strike(st(vel, b, 0.5));
            let out = std::f64::consts::TAU * energy(&run(&mut t, 1.0)) / p.gain.powi(2) / SR / 413.0;
            let brought = 0.5 * Kind::Hammer.beaters()[b].mass_g * 1e-3 * (p.speed * vel.powf(p.speed_e)).powi(2);
            assert!(out < 0.15 * brought, "size {size} beater {b}: {out} of {brought} J");
        } } }
    }
    #[test]
    fn does_not_depend_on_the_sample_rate() {
        let e = |sr: f64| { let mut t = Hammer::with(0, sr, still()); t.strike(st(1.0, 0, 0.5)); energy(&run(&mut t, 0.3)) / sr };
        let (a, b, c) = (e(44100.0), e(48000.0), e(96000.0)); assert!((a / c - 1.0).abs() < 0.1 && (b / c - 1.0).abs() < 0.1, "{a} {b} {c}");
    }
    #[test]
    fn louder_with_velocity_and_duller_with_the_padded_hammer() {
        let x = |v, b| { let mut t = Hammer::with(0, SR, still()); t.strike(st(v, b, 0.5)); run(&mut t, 0.1) };
        let l: Vec<f64> = [0.2, 0.4, 0.7, 1.0].iter().map(|&v| energy(&x(v, 0))).collect(); assert!(l.windows(2).all(|w| w[1] > 1.5 * w[0]), "{l:?}");
        let high = |b| { let x = x(1.0, b); band(&x, 1500.0, 5000.0) / band(&x, 100.0, 1500.0) }; assert!(high(1) < 0.5 * high(0), "{} {}", high(1), high(0));
    }
    /// box and floor go on after the crack: a blow that is over at once has no weight (the owner's first audition, docs/HAMMER.md §9)
    #[test]
    fn rings_on_below_1_khz() {
        for size in 0..2 {
            let mut t = Hammer::with(size, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.1);
            let l = 10.0 * (band(&x[960..2880], 50.0, 1000.0) / band(&x[..960], 50.0, 1000.0)).log10(); assert!(l > -14.0, "size {size}: {l:.1} dB");
        }
    }
    /// one blow is one sound: no second landing of the box (the owner's second audition, docs/HAMMER.md §9)
    #[test]
    fn does_not_strike_twice() {
        for size in 0..2 { for b in 0..3 {
            let mut t = Hammer::with(size, SR, still()); t.strike(st(1.0, b, 0.5)); let x = run(&mut t, 0.4);
            let l: Vec<f64> = x.chunks(960).map(|c| c.iter().fold(0.0f64, |a, v| a.max(v.abs()))).collect();
            assert!(l[2..].windows(2).all(|w| w[1] <= 1.4 * w[0]), "size {size} beater {b}: {l:?}");
        } }
    }
    /// the crack stays within reach of the body (the clean recordings: 11 to 16 dB, in a hall; without a hall more)
    #[test]
    fn the_crack_does_not_cover_the_body() {
        for (size, most) in [(0, 24.0), (1, 20.0)] {
            let mut t = Hammer::with(size, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.1);
            let top = x.iter().fold(0.0f64, |a, v| a.max(v.abs())); let crest = 20.0 * (top / (energy(&x) / x.len() as f64).sqrt()).log10();
            assert!(crest < most, "size {size}: {crest:.1} dB");
        }
    }
    /// it has weight without any reverberation: 20 to 40 ms after the blow the sound is less than 7 dB below the mean of the first 100 ms
    /// (9 dB in the version that sounded like a light stick, docs/HAMMER.md §15)
    #[test]
    fn has_weight_without_a_hall() {
        let mut t = Hammer::with(1, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.1);
        let l = 10.0 * (energy(&x[960..1920]) / 0.02 / (energy(&x) / 0.1)).log10(); assert!(l > -7.0, "{l:.1} dB");
    }
    #[test]
    fn keeps_sounding_after_the_blow() {
        // 400 Hz to 1.5 kHz, 15 to 30 ms after the blow against its first 15 ms: a body, not a click (docs/HAMMER.md §16)
        let mut t = Hammer::with(1, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.03);
        let n = x.len() / 2; let l = 10.0 * (band(&x[n..], 400.0, 1500.0) / band(&x[..n], 400.0, 1500.0)).log10();
        println!("{l:.1} dB"); assert!(l > -8.0, "{l:.1} dB");
    }
    /// no line stands out of the sound that is left after the blow: that is what made it sound like metal (docs/HAMMER.md §13)
    #[test]
    fn no_ringing_line() {
        let mut t = Hammer::with(1, SR, still()); t.strike(st(1.0, 0, 0.5)); let x = run(&mut t, 0.06);
        let l: Vec<f64> = (0..48).map(|i| { let f = 2000.0 * 2f64.powf(i as f64 / 24.0); 10.0 * (band(&x, f * 0.9857, f * 1.0145) / (f * 0.0288)).log10() }).collect();
        for i in 6..42 { let m = l[i - 6..=i + 6].iter().sum::<f64>() / 13.0; assert!(l[i] - m < 10.0, "{:.0} Hz: {:.1} dB", 2000.0 * 2f64.powf(i as f64 / 24.0), l[i] - m); }
    }
    /// a soft blow meets the wood with the same face: it is softer, not thinner (the owner's seventh audition, docs/HAMMER.md §14)
    #[test]
    fn a_soft_blow_keeps_its_slap() {
        for size in 0..2 {
            let l = |vel| { let mut t = Hammer::with(size, SR, still()); t.strike(st(vel, 0, 0.5)); let x = run(&mut t, 0.05); 10.0 * (band(&x, 3000.0, 10000.0) / band(&x, 100.0, 1000.0)).log10() };
            let d = l(1.0) - l(35.0 / 127.0); assert!(d < 5.0, "size {size}: {d:.1} dB");
        }
    }
    #[test]
    fn a_hand_stops_it() {
        let left = |hand: bool| { let mut t = Hammer::with(1, SR, still()); t.strike(st(1.0, 0, 0.5)); run(&mut t, 0.03); if hand { t.damp(); } run(&mut t, 0.05); energy(&run(&mut t, 0.02)) };
        assert!(left(true) < 0.05 * left(false));
        let mut t = Hammer::new(0, SR); t.strike(st(1.0, 0, 0.5)); run(&mut t, 0.01); t.silence(); assert_eq!(t.tick(), 0.0);
    }
}
