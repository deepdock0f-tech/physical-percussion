//! Sleigh bells: a physical model. docs/SLEIGH_BELLS.md has the reasoning, the sources and the class of every value.
//!
//! - 25 round steel bells on a stick, a loose steel ball in each. The bells' vibrations and how the wall takes a blow are worked out
//!   beforehand (`sleigh_table`, from analysis/sb_modes.py).
//! - The keys move the stick (a slap on the hand that holds it, a twist, a swing down). Each ball flies, bounces and rolls inside its moving
//!   bell by itself, under gravity; every blow against the wall rings that bell at the place it hits. Nothing else makes the density,
//!   the swell or the dying away of the jingling.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::model::{Model, Stroke};
use crate::sleigh_table::{AT, BACK, BALL, BALL_MASS, BELL, BELL_MASS, CUT, HALF_SLIT, MODES, NPH, NTH, ROOM, WALL};

/// four rows of six and one on the tip
pub const BELLS: usize = 25;
/// groups of vibrations that share a level (`Params::level`)
const GROUPS: usize = 11;
/// (the last three: the air in the bell)
const GROUP: [usize; MODES] = [0, 0, 1, 1, 2, 3, 3, 3, 4, 5, 6, 6, 6, 7, 7, 7, 7, 8, 9, 10];
/// samples between two looks at a ball (at 48 kHz)
const STEP: usize = 4;
/// MODES filled up to whole SIMD registers; the rest stays zero
const LANES: usize = MODES.next_multiple_of(8);
const G: f64 = 9.81;
type V3 = [f64; 3];
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn add(a: V3, b: V3, k: f64) -> V3 { [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]] }

/// Values that do not come from the shape of the bells.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// A: from the stick's axis to the middle of a bell (m)
    pub arm: f64,
    /// D: from the wrist's axis of turning to the stick's (m)
    pub off: f64,
    /// the slap on the hand: way (m) and time (s) down at the highest velocity, time back
    pub slap: f64, pub slap_t: f64, pub slap_back: f64,
    /// the snap: angle (rad) at the highest velocity, time there and time back
    pub snap: f64, pub snap_t: f64, pub snap_back: f64,
    /// the swing down: way (m) and time (s) at the highest velocity
    pub swing: f64, pub swing_t: f64,
    /// D: the arm springs back after the stop (share of the way)
    pub recoil: f64,
    /// the rolls: angle to each side (rad) at the highest velocity, hanging (C#) and upright (F#)
    pub roll: f64, pub roll_up: f64,
    /// D: in a roll the hand also shakes the stick a little sideways, out of step with the turns (m)
    pub sway: f64,
    /// C: how much one turn of a roll differs from the next (standard deviation, share of the angle)
    pub uneven: f64,
    /// D: a hand is never quite still after a stroke: how far it stirs at first (m), and what is left of it from one stirring to the next
    pub stir: f64, pub stir_left: f64,
    /// C: held loosely and hanging down, the stick goes on swaying long after the stroke: how far (m), and what is left from one stirring to the next
    pub hang: f64, pub hang_left: f64,
    /// D: a quicker roll turns less far (exponent of the time between two turns; as far as said above at 10.8 a second)
    pub narrow: f64,
    /// D: how suddenly a single stroke sets off (acceleration at the start, in way / time²)
    pub sudden: f64,
    /// how much weaker velocities move the stick less: exponent for single strokes and for rolls
    pub soft: f64, pub soft_roll: f64,
    /// D: a weaker single stroke is also slower: how much longer it takes, per unit of velocity below 100 (the times above are for 100)
    pub slow: f64,
    /// D: a bell nods on its leather strap: how often (1/s, on average) and how much that differs, damping (share of critical)
    pub strap: f64, pub strap_sd: f64, pub strap_damp: f64,
    /// loss of the bells' ringing through the strap and in the steel (1/s, amplitude), and more of it per kHz
    pub loss: f64, pub loss_khz: f64,
    /// friction between ball and wall; loss of a rolling ball's speed (1/s)
    pub rub: f64, pub rolling: f64,
    /// share of the speed given back, against the computed one
    pub back: f64,
    /// levels of the groups of vibrations against the computed ones (dB)
    pub level: [f64; GROUPS],
    /// output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { arm: 0.037, off: 0.10, slap: 0.026, slap_t: 0.030, slap_back: 0.15, snap: 1.8, snap_t: 0.10, snap_back: 0.14, swing: 0.55, swing_t: 0.13, recoil: 0.12,
            roll: 0.52, roll_up: 0.55, sway: 0.008, uneven: 0.1, stir: 0.006, stir_left: 0.89, hang: 0.003, hang_left: 0.975, narrow: 1.8, sudden: 9.0, soft: 1.1, soft_roll: 1.0, slow: 0.35, strap: 45.0, strap_sd: 0.35, strap_damp: 0.15,
            loss: 12.0, loss_khz: 0.5, rub: 0.2, rolling: 3.0, back: 1.0, level: [11.0, 20.0, -27.0, 8.5, 9.0, 3.0, 4.0, -7.0, 5.0, 10.0, 6.0], gain: 0.0141 }
    }
}

/// A movement along one line: pieces of fifth order (no jump in speed or force), one after the other.
#[derive(Clone, Copy, Default)]
pub(crate) struct Path { c: [f64; 6], t: f64, len: f64, next: [(f64, f64); 2], pub(crate) x: f64, pub(crate) v: f64, pub(crate) a: f64, end: f64 }
impl Path {
    fn go(&mut self, to: f64, len: f64) { self.go_on(to, len, 0.0); }
    /// ... to a place where it turns round with an acceleration `end`
    fn go_on(&mut self, to: f64, len: f64, end: f64) {
        let (x, v, a, t) = (self.x, self.v, self.a, len); let d = to - x - v * t - 0.5 * a * t * t; let e = -v - a * t; let g = end - a; self.end = end;
        self.c = [x, v, 0.5 * a, (10.0 * d - 4.0 * e * t + 0.5 * g * t * t) / t.powi(3), (-15.0 * d + 7.0 * e * t - g * t * t) / t.powi(4), (6.0 * d - 3.0 * e * t + 0.5 * g * t * t) / t.powi(5)];
        self.t = 0.0; self.len = len;
    }
    /// now to a place in a time, then on to up to two more (time 0 = none)
    pub(crate) fn play(&mut self, first: (f64, f64), next: [(f64, f64); 2], jerk: f64) { self.a += jerk * (first.0 - self.x) / first.1.powi(2); self.go(first.0, first.1); self.next = next; }
    /// to the far side of a swing in a time, as a pendulum goes: the pull back is strongest where it turns round. Then, if no other swing comes, to rest.
    pub(crate) fn swing(&mut self, to: f64, len: f64, rest: f64) { self.go_on(to, len, -to * (std::f64::consts::PI / len).powi(2)); self.next = [(0.0, rest), (0.0, 0.0)]; }
    pub(crate) fn step(&mut self, dt: f64) {
        if self.len == 0.0 { return; }
        self.t += dt;
        if self.t >= self.len {
            self.x = self.c.iter().rev().fold(0.0, |s, c| s * self.len + c); self.v = 0.0; self.a = self.end; let n = self.next[0]; self.next = [self.next[1], (0.0, 0.0)];
            if n.1 > 0.0 { self.go(n.0, n.1); } else { self.len = 0.0; }
            return;
        }
        let (c, t) = (&self.c, self.t); self.x = c.iter().rev().fold(0.0, |s, c| s * t + c);
        self.v = c[1] + t * (2.0 * c[2] + t * (3.0 * c[3] + t * (4.0 * c[4] + t * 5.0 * c[5]))); self.a = 2.0 * c[2] + t * (6.0 * c[3] + t * (12.0 * c[4] + t * 20.0 * c[5]));
    }
    pub(crate) fn moving(&self) -> bool { self.len > 0.0 }
    /// on the last way back to rest (after `swing`)
    pub(crate) fn resting(&self) -> bool { self.next[0].1 == 0.0 }
}

/// One ball in its bell. Place and speed against the resting room, from the middle of the bell.
#[derive(Clone, Copy)]
struct Ball {
    /// the bell's middle on the stick (stick's frame), the way its slit points, two directions across it
    at: V3, out: V3, e1: V3, e2: V3,
    /// the bell on its strap: place against where the stick would have it, speed in the room; stiffness and damping (1/s², 1/s)
    d: V3, bv: V3, k: f64, c: f64,
    /// from the bell's middle as it was at the last look; speed; spin
    x: V3, v: V3, spin: V3,
    /// the bell's middle at the last look
    mid: V3,
    /// lay on the wall at the last look, above which leaf (4 = below the slits' ends)
    on: bool, leaf: u8,
}

pub struct Sleigh {
    p: Params, dt: f64, turn: Path, fall: Path, sway: Path, stir: f64, hang: f64,
    balls: [Ball; BELLS],
    /// the bells' vibrations, bell by bell: speed and its partner
    re: [[f32; LANES]; BELLS], im: [[f32; LANES]; BELLS], cs: [[f32; LANES]; BELLS], sn: [[f32; LANES]; BELLS], out: [[f32; LANES]; BELLS],
    hit: [f32; LANES],
    awake: [bool; BELLS], silent: bool, step: usize, n: usize, count: u32, still: u32, side: f64, rest: f64, rng: u64,
    /// blows so far (tests, measurements)
    pub blows: u64,
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
/// about normal, standard deviation 1, never beyond 3
fn around(r: &mut u64) -> f64 { rnd(r) + rnd(r) + rnd(r) }

impl Sleigh {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self {
        let mut r = 0x51E1_64BE_115A_2511u64; let step = ((STEP as f64 * sr / 48000.0).round() as usize).max(1);
        let z = [[0f32; LANES]; BELLS]; let (mut cs, mut sn, mut out) = (z, z, z);
        for b in 0..BELLS {
            // C: the bells are not alike: walls of slightly different thickness; three stand out in the recording, about 3 % higher
            let all = 1.0 + 0.007 * around(&mut r) + if b % 8 == 3 { 0.030 } else { 0.0 };
            for (i, m) in BELL.iter().enumerate() {
                // C: the lowest strong pair is spread wider
                let f = m.f * all * (1.0 + if GROUP[i] == 1 { 0.014 } else { 0.0035 } * around(&mut r)); if f > 0.46 * sr { continue; }
                let g = p.loss + p.loss_khz * f / 1000.0 + m.g; let (s, c) = (std::f64::consts::TAU * f / sr).sin_cos(); let d = (-g / sr).exp();
                cs[b][i] = (d * c) as f32; sn[b][i] = (d * s) as f32; out[b][i] = (p.gain * m.p * 10f64.powf(p.level[GROUP[i]] / 20.0)) as f32;
            }
        }
        let balls = std::array::from_fn(|b| {
            let (out, at) = if b == 24 { ([0.0, 0.0, -1.0], [0.0, 0.0, -0.115]) } else {
                let a = (b / 6) as f64 * std::f64::consts::FRAC_PI_2; let o = [a.cos(), a.sin(), 0.0]; (o, [p.arm * o[0], p.arm * o[1], -0.09 + 0.031 * (b % 6) as f64]) };
            // the crossed slits stand at any angle (the photograph)
            let a = rnd(&mut r) * 3.0; let u = if b == 24 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] }; let w = cross(out, u); let (s, c) = a.sin_cos();
            let e1 = add([c * u[0], c * u[1], c * u[2]], w, s); let e2 = cross(out, e1); let a = 0.06 * rnd(&mut r); let w = std::f64::consts::TAU * p.strap * (p.strap_sd * around(&mut r)).exp();
            Ball { at, out, e1, e2, d: [0.0; 3], bv: [0.0; 3], k: w * w, c: 2.0 * p.strap_damp * w, x: [ROOM * a.sin(), 0.0, -ROOM * a.cos()], v: [0.0; 3], spin: [0.0; 3], mid: at, on: true, leaf: 4 }
        });
        let mut s = Sleigh { p, dt: step as f64 / sr, turn: Path::default(), fall: Path::default(), sway: Path::default(), stir: 0.0, hang: 0.0, balls, re: z, im: z, cs, sn, out, hit: std::array::from_fn(|i| BELL.get(i).map_or(0.0, |m| m.h as f32)),
            awake: [false; BELLS], silent: true, step, n: 0, count: 0, still: 0, side: 1.0, rest: 0.0, rng: r, blows: 0 };
        for b in 0..BELLS { let m = s.middle(b, 1.0, 0.0).0; s.balls[b].mid = m; }
        s
    }
    /// middle of bell b in the room, with the stick turned
    fn middle(&self, b: usize, c: f64, s: f64) -> (V3, V3) { let a = self.balls[b].at; let (x, y) = (a[0] + self.p.off, a[1]); let m = [c * x - s * y, s * x + c * y, a[2] + self.fall.x]; let u = [-m[1] * self.turn.v + self.sway.v, m[0] * self.turn.v, self.fall.v]; ([m[0] + self.sway.x, m[1], m[2]], u) }

    /// one look at one ball
    fn ball(&mut self, b: usize, c: f64, s: f64) {
        let dt = self.dt; let w = self.turn.v; let (stick, sv) = self.middle(b, c, s); let mut q = self.balls[b];
        // the bell follows the stick on its strap
        let pull = add([-q.k * q.d[0], -q.k * q.d[1], -q.k * q.d[2]], add(q.bv, sv, -1.0), -q.c); q.bv = add(q.bv, pull, dt); q.d = add(q.d, add(q.bv, sv, -1.0), dt); let mid = add(stick, q.d, 1.0);
        q.v[2] -= G * dt; let mut x = add(add(add(q.x, q.mid, 1.0), q.v, dt), mid, -1.0); q.mid = mid;
        let r = dot(x, x).sqrt();
        if r < ROOM { q.on = false; q.x = x; self.balls[b] = q; return; }
        let n = [x[0] / r, x[1] / r, x[2] / r]; x = [n[0] * ROOM, n[1] * ROOM, n[2] * ROOM]; q.x = x;
        // speed of the wall where they meet
        let wall = add(q.bv, [-n[1] * w, n[0] * w, 0.0], WALL); let u = dot(add(q.v, wall, -1.0), n);
        // where on the bell
        let t = |v: V3| [c * v[0] + s * v[1], -s * v[0] + c * v[1], v[2]]; let nb = t(n); let th = dot(nb, q.out).clamp(-1.0, 1.0).acos();
        let ph = dot(nb, q.e2).atan2(dot(nb, q.e1)).rem_euclid(std::f64::consts::TAU); let leaf = if th < CUT { (ph / std::f64::consts::FRAC_PI_2) as u8 & 3 } else { 4 };
        let (i, k) = (((th / std::f64::consts::PI * NTH as f64) as usize).min(NTH - 1), ((ph / std::f64::consts::TAU * NPH as f64) as usize).min(NPH - 1));
        let mut blow = 0.0;
        if u > 0.0 {
            let back = if u > 0.01 { (BACK[i] * self.p.back).min(0.95) } else { 0.0 }; q.v = add(q.v, n, -(1.0 + back) * u); q.bv = add(q.bv, n, (1.0 + back) * u * BALL_MASS / BELL_MASS);
            if u > 0.004 { blow = (1.0 + back) * u; }
            // friction, until the ball rolls
            let mut sl = add(add(q.v, wall, -1.0), cross(q.spin, n), BALL); sl = add(sl, n, -dot(sl, n)); let sp = dot(sl, sl).sqrt();
            if sp > 1e-9 { let j = (self.p.rub * (1.0 + back) * u).min(sp * 2.0 / 7.0) / sp; q.v = add(q.v, sl, -j); q.spin = add(q.spin, cross(n, sl), -j * 2.5 / BALL); }
        }
        // rolling: the wall's own speed is what it comes to rest against
        let mut along = add(q.v, wall, -1.0); along = add(along, n, -dot(along, n)); q.v = add(q.v, along, -(self.p.rolling * dt).min(1.0));
        // over a slit: it sinks in a little and strikes the other edge
        if q.on && leaf != q.leaf && leaf < 4 && q.leaf < 4 {
            // (the opening is wider where the slits cross); too slow to climb out, it stays there
            let dip = HALF_SLIT / BALL * if th < 0.2 { 1.9 } else { 1.0 }; let sp = dot(along, along).sqrt(); blow += sp * (2.0 * dip).sin();
            q.v = add(q.v, along, if sp < dip * (G * BALL).sqrt() { -1.0 } else { (2.0 * dip).cos() - 1.0 });
        }
        q.on = true; q.leaf = leaf; self.balls[b] = q;
        if blow > 0.004 {
            self.blows += 1; self.awake[b] = true; let j = (blow * BALL_MASS) as f32; let (at, h) = (&AT[i][k], &self.hit);
            for ((z, a), h) in self.re[b].iter_mut().zip(at).zip(h) { *z += j * a * h; }
        }
    }
    fn quiet(&mut self) {
        for z in self.re.iter_mut().chain(self.im.iter_mut()) { *z = [0.0; LANES]; } self.awake = [false; BELLS]; self.silent = true; self.still = 0;
        for b in &mut self.balls { b.v = [0.0; 3]; b.spin = [0.0; 3]; b.bv = [0.0; 3]; b.d = [0.0; 3]; }
        let (s, c) = self.turn.x.sin_cos(); for b in 0..BELLS { self.balls[b].mid = self.middle(b, c, s).0; }
    }
}

impl Model for Sleigh {
    fn strike(&mut self, s: Stroke) {
        let p = self.p; let v = s.vel.clamp(0.0, 1.0); let rolling = s.in_roll || s.roll_interval > 0.0;
        self.silent = false; self.still = 0; let hanging = s.art != Art::Extra(0);
        // held upright or hanging: the slit of the bell on the tip points up or down (the others point sideways either way)
        let z = if matches!(s.art, Art::Extra(0)) { 1.0 } else { -1.0 }; let t = &mut self.balls[24]; if t.out[2] != z { t.out[2] = z; t.e2 = [-t.e2[0], -t.e2[1], -t.e2[2]]; }
        let k = v.powf(if rolling { p.soft_roll } else { p.soft }); if k <= 0.0 { return; } // (hanging and struck, the hand gives way as a whole and stirs less)
        self.stir = p.stir * k * match s.art { Art::Extra(0) => 1.0, Art::Extra(1) => 0.4, _ => 0.25 };
        self.hang = if hanging { p.hang * k } else { 0.0 };
        if rolling {
            // each stroke of the roll turns the stick over to the other side
            let a = if hanging { p.roll } else { p.roll_up } * k * (1.0 + p.uneven * around(&mut self.rng)).max(0.3); self.side = -self.side;
            // no more strokes: back to the middle, slowly
            let len = s.roll_interval.clamp(0.02, 0.4); let to = self.side * a * (len * 10.8).powf(p.narrow).min(2.0);
            let (w, t) = (p.sway * k * around(&mut self.rng), len * (0.75 + 0.2 * rnd(&mut self.rng))); self.sway.play((w, t), [(0.0, 0.1), (0.0, 0.0)], 0.0);
            self.turn.play((to, len), [(0.5 * to, 0.15), (0.0, 0.25)], 0.0); return;
        }
        let k = k * (1.0 + 0.03 * around(&mut self.rng)); let t = (1.0 + 0.05 * rnd(&mut self.rng)) * (1.0 + p.slow * (100.0 / 127.0 - v));
        match s.art {
            Art::Extra(0) => { self.side = -self.side; self.turn.play((self.side * p.snap * k, p.snap_t * t), [(-0.25 * self.side * p.snap * k, p.snap_back * t), (0.0, 0.15)], p.sudden); }
            Art::Extra(1) => {
                // the stick stays where the swing ends
                self.rest -= p.swing * k; self.fall.play((self.rest, p.swing_t * t), [(self.rest + p.recoil * p.swing * k, 0.06), (self.rest, 0.10)], p.sudden);
            }
            _ => self.fall.play((self.rest - p.slap * k, p.slap_t * t), [(self.rest, p.slap_back * t), (0.0, 0.0)], p.sudden),
        }
    }
    // no hand reaches all 25 bells
    fn damp(&mut self) {}
    fn silence(&mut self) { self.turn = Path::default(); self.fall = Path::default(); self.sway = Path::default(); self.stir = 0.0; self.hang = 0.0; self.rest = 0.0; self.quiet(); }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        if self.n == 0 {
            self.n = self.step; self.turn.step(self.dt); self.fall.step(self.dt); self.sway.step(self.dt);
            if self.stir.max(self.hang) > 0.0 && !self.sway.moving() {
                let (x, t) = (self.stir.max(self.hang) * around(&mut self.rng).clamp(-1.5, 1.5), 0.07 * (1.0 + 0.4 * rnd(&mut self.rng))); self.stir *= self.p.stir_left; if self.stir < 2e-4 { self.stir = 0.0; }
                self.hang *= self.p.hang_left; if self.hang < 0.3 * self.p.hang { self.hang = 0.0; }
                self.sway.play((x, t), [(0.0, 0.0), (0.0, 0.0)], 0.0);
            }
            let (s, c) = self.turn.x.sin_cos();
            for b in 0..BELLS { self.ball(b, c, s); }
            self.count += 1;
            if self.count & 63 == 0 {
                let mut any = false;
                for b in 0..BELLS { if self.awake[b] {
                    // −130 dB
                    let e: f32 = self.re[b].iter().zip(&self.im[b]).zip(&self.out[b]).map(|((x, y), p)| (x * x + y * y) * p * p).sum(); if e < 1e-13 { self.awake[b] = false; self.re[b] = [0.0; LANES]; self.im[b] = [0.0; LANES]; } else { any = true; }
                } }
                if any || self.turn.moving() || self.fall.moving() || self.sway.moving() || self.stir.max(self.hang) > 0.0 { self.still = 0; } else { self.still += 1; if self.still > 8 { self.quiet(); return 0.0; } }
            }
        }
        self.n -= 1;
        let mut y = [0f32; 8];
        for b in 0..BELLS { if self.awake[b] {
            let (re, im, cs, sn, out) = (&mut self.re[b], &mut self.im[b], &self.cs[b], &self.sn[b], &self.out[b]);
            for k in 0..LANES { let (x, z) = (re[k], im[k]); re[k] = x * cs[k] - z * sn[k]; im[k] = x * sn[k] + z * cs[k]; }
            for k in 0..LANES { y[k % 8] += re[k] * out[k]; }
        } }
        y.iter().sum::<f32>() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(art: Art, vel: f64) -> Stroke { Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::SleighBells.beaters()[0], muffle: false, hand: false } }
    fn run(t: &mut Sleigh, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn energy(x: &[f64]) -> f64 { x.iter().map(|x| x * x).sum() }

    /// Louder with the velocity, already audible when soft, and asleep afterwards.
    #[test]
    fn grows_with_velocity_and_sleeps() {
        for art in [Art::Hit, Art::Extra(0), Art::Extra(1)] {
            let l: Vec<f64> = [0.1, 0.3, 0.6, 1.0].iter().map(|&v| { let mut t = Sleigh::new(SR); let mut e = 0.0;
                for _ in 0..10 { t.strike(st(art, v)); e += energy(&run(&mut t, 0.6)); } run(&mut t, 6.0); assert!(t.is_silent(), "{art:?} {v}"); assert_eq!(t.tick(), 0.0); 10.0 * e.log10() }).collect();
            // (a slap in the middle range only lets the balls drop back: it grows with the height, not with the speed; docs/SLEIGH_BELLS.md §6)
            assert!(l.windows(2).all(|w| w[1] > w[0] + 0.5), "{art:?} {l:?}"); assert!(l[3] - l[0] > 15.0 && l[3] - l[0] < 60.0, "{art:?} {l:?}");
        }
    }
    /// The balls never leave their bells, however wild the playing, and the sound stays finite.
    #[test]
    fn balls_stay_inside() {
        let mut t = Sleigh::new(SR);
        for i in 0..200 {
            let art = [Art::Hit, Art::Extra(0), Art::Extra(1), Art::Hit][i % 4]; t.strike(st(art, 1.0)); if i % 3 == 0 { t.strike(Stroke { in_roll: true, roll_interval: 0.03, ..st(Art::Hit, 1.0) }); }
            for x in run(&mut t, 0.017 + 0.001 * (i % 13) as f64) { assert!(x.is_finite() && x.abs() < 6.0, "{x}"); }
            for b in &t.balls { assert!(dot(b.x, b.x).sqrt() < ROOM * 1.0001); }
        }
    }
    /// The same playing is about as loud at other sample rates.
    #[test]
    fn sample_rates_agree() {
        let l = |sr: f64| { let mut t = Sleigh::new(sr); (0..6).map(|_| { t.strike(st(Art::Hit, 0.8)); (0..(0.4 * sr) as usize).map(|_| t.tick().powi(2)).sum::<f64>() / sr }).sum::<f64>() };
        let a = l(48000.0); for sr in [44100.0, 96000.0, 192000.0] { let d = 10.0 * (l(sr) / a).log10(); assert!(d.abs() < 2.5, "{sr}: {d:.1} dB"); }
    }
    /// A path ends where it should, without a jump.
    #[test]
    fn path_is_smooth() {
        let mut p = Path::default(); p.play((1.0, 0.1), [(0.0, 0.1), (0.0, 0.0)], 9.0); let (mut x, mut top) = (0.0, 0f64);
        for i in 0..3000 { if i == 700 { p.play((-1.0, 0.05), [(0.0, 0.05), (0.0, 0.0)], 0.0); } p.step(1e-4); assert!((p.x - x).abs() < 0.02); x = p.x; top = top.max(x); }
        assert!(!p.moving() && x.abs() < 1e-9 && top > 0.9);
    }
}
