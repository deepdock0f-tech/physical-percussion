//! The slapstick (whip, frusta): a physical model. docs/SLAPSTICK.md has the reasoning, the sources and the class of every value.
//!
//! - Two boards of birch plywood, hinged at one end, are clapped together. What they do alike (towards or away from each other) sets the gap,
//!   the air and the contact, as if each had a wall there. They differ a little, so that closed they also bend together. The vibrations are
//!   in `slapstick_table` (from analysis/slap_modes.py). A swung board is slightly bent, so the faces meet within a short time, not at once.
//! - The air between them has to get out, along both long edges, at the tip and through the hole in each board. It is worked out
//!   cell by cell with its mass, its friction and its springiness; it brakes the board, bends it and is blown out ever faster.
//! - The boards then touch, cell by cell (they are not quite flat), part a little and settle.
//! - What is heard: the outer face as it moves, and the air that comes out at the edges and the hole, each with the time its sound
//!   takes from there. The two nearly cancel at low frequencies: hence a crack without a thud.
//!
//! Nothing here allocates or locks.

use crate::model::{Model, Stroke};
use crate::simd::{Lanes, F4};
use crate::slapstick_table::{Mode, EVEN, FINE, LENGTH, MODES, NX, NY, WIDTH};

const N: usize = MODES.len();
const CELLS: usize = NX * NY;
const HALF: usize = CELLS / 2;
/// places that the outer face sends out sound from
const OUT: usize = CELLS * FINE;
/// air: density (kg/m³), speed of sound (m/s), pressure (Pa), viscosity (Pa s)
const RHO: f64 = 1.204;
const C: f64 = 343.0;
const P0: f64 = 101325.0;
const MU: f64 = 1.8e-5;
/// of a cell (m)
const DX: f64 = LENGTH / NX as f64;
const DY: f64 = WIDTH / NY as f64;
/// the hole in each board: diameter, and the way through it with the air that moves along at both ends (m)
const HOLE: f64 = 0.038;
/// Where the holes are: the two boards have them at different places. The one board that is worked out has half of each.
const HOLES: [usize; 2] = [NX * 3 / 4, NX * 13 / 16];
/// The other board closes a hole at the bottom, so it is a short pipe: how much air it holds (its depth, m), what of that moves as one
/// piece (a third), and the air that moves along outside (0.85 of the radius), where the sound leaves.
const HOLE_DEEP: f64 = 0.012;
const HOLE_WAY: f64 = HOLE_DEEP / 3.0;
const HOLE_END: f64 = 0.85 * HOLE / 2.0;
/// stiffest a touching cell gets (N/m), and most it loses (N s/m)
const STIFF: f64 = 6e7;
const LOSSY: f64 = 150.0;
/// a slow board starts at least this far open (rad): well outside the rough faces, or it would begin with a jolt
const START: f64 = 0.006;
/// the hands hold the boards shut at least this hard (N), or they would spring open and close again after a soft slap
const REST: f64 = 25.0;
/// Even the lowest velocity closes the boards as if this much of the highest had been played: slower, the air would stop them for a while.
const SOFTEST: f64 = 0.11;
/// how far a cell is pressed in at the force `Params::k` (m)
const NEAR: f64 = 1e-5;
/// longest way across a board (samples at 192 kHz, with room to spare)
const LATER: usize = 1024;

/// Values that do not come from the shape of the boards (docs/SLAPSTICK.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// C: how fast each board turns about the hinge (rad/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// the sound starts this long before the boards would meet (s)
    pub start: f64,
    /// C: the hands press the boards together after the highest velocity (N); with the square of the speed below, as the force that brings the
    /// boards to it over the same way
    pub press: f64,
    /// C: the hands at the handles take up motion (N s/m); loss of the plywood
    pub hand: f64, pub loss: f64,
    /// D: force where a cell is pressed in by `NEAR` (N), and the exponent of its growth; C: loss there (s/m)
    pub k: f64, pub k_e: f64, pub k_loss: f64,
    /// C: half the mean gap that is left when the boards lie on each other (m): they are not quite flat
    pub rough: f64,
    /// C: how the gap differs from place to place (m): one long edge first, both long edges (negative: the middle first), and by chance at every stroke, smooth over the whole board
    pub twist: f64, pub cup: f64, pub uneven: f64,
    /// C: how far the tip of a swung board is ahead of its middle when the boards meet, as the
    /// hands at the handles slow down before it does (m, at the highest velocity), and the exponent of the speed for it below
    pub bend: f64, pub bend_e: f64,
    /// 1: with the hole
    pub vent: f64,
    /// C: friction of the turbulent air on the wood (Fanning's factor: smooth walls 0.005 to 0.01, rough ones 0.01 to 0.02)
    pub drag: f64,
    /// C: where the listener is, seen from the board: 0, 0 straight above its face; towards the long edge, towards the tip (shares of the distance)
    pub side: f64, pub up: f64,
    /// C: how much the two boards differ: the one is this much thicker (so heavier and stiffer) than their mean, the other thinner, and each of
    /// their vibrations is off by up to as much again, as the plywood differs (share)
    pub odd: f64,
    /// how much one stroke differs from the next, 0 = not at all
    pub vary: f64,
    /// level only: output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { speed: 14.0, speed_e: 1.09, start: 0.0015, press: 300.0, hand: 121.0, loss: 0.01, k: 0.0252, k_e: 7.4, k_loss: 0.035, rough: 0.256e-3, twist: 0.0, cup: 0.041e-3, uneven: 0.05e-3, bend: 3.2e-3, bend_e: 0.72, vent: 1.0, drag: 0.0188, side: -0.05, up: 0.40, odd: 0.03, vary: 1.0, gain: 0.0141 }
    }
}

impl Params {
    /// a value by its name, for the measuring program
    pub fn named(&mut self, k: &str) -> Option<&mut f64> {
        Some(match k { "speed" => &mut self.speed, "speed_e" => &mut self.speed_e, "start" => &mut self.start, "press" => &mut self.press, "hand" => &mut self.hand, "loss" => &mut self.loss, "k" => &mut self.k, "k_e" => &mut self.k_e, "k_loss" => &mut self.k_loss, "rough" => &mut self.rough, "twist" => &mut self.twist, "cup" => &mut self.cup, "uneven" => &mut self.uneven, "bend" => &mut self.bend, "bend_e" => &mut self.bend_e, "vent" => &mut self.vent, "drag" => &mut self.drag, "side" => &mut self.side, "up" => &mut self.up, "odd" => &mut self.odd, "vary" => &mut self.vary, "gain" => &mut self.gain, _ => return None })
    }
}

pub struct Slapstick {
    p: Params, sr: f64, h: f64, over: usize, rng: u64,
    /// of one step: what is left of a vibration's displacement and speed, and what each gives the other
    turn: [[[f32; 4]; N]; 2],
    /// the vibrations of each board: displacement (away from the other), speed; what a force does to the board by its weight
    q: [[f32; N]; 2], v: [[f32; N]; 2], light: [f32; 2],
    /// speed of the outer face by which the closed boards move together (the one out, the other in), one sample ago; the same after the sound
    /// has got round the edges
    both: [f64; OUT], round: [f64; OUT],
    /// the cells of the board: where each touches, displacement, speed
    bump: [f64; CELLS], z: [f64; CELLS], vel: [f64; CELLS],
    /// the air in the cells: mass (kg/m²), pressure (Pa); its speed (m/s) between them across and along the board and in the hole
    mass: [f64; CELLS], pr: [f64; CELLS], uy: [f64; NX * (NY + 1)], ux: [f64; (NX + 1) * NY], uh: [f64; CELLS],
    /// speed of the air that moves along outside the holes (m/s); what the holes add to the height of the air over each cell (m)
    ue: [f64; CELLS], deep: [f64; CELLS],
    /// share of the hole's cross-section over each cell (m²)
    hole: [f64; CELLS],
    /// the depth at which a touching cell reaches `STIFF` (m)
    firm: f64,
    /// speed of the outer face one sample ago
    was: [f64; OUT],
    /// the time the sound takes from each place (samples, share of the next)
    face: [(usize, f64); OUT], holes: [(usize, f64); CELLS], front: [(usize, f64); NX], back: [(usize, f64); NX], tip: [(usize, f64); NY],
    /// what comes out there (m²/s; m³/s from the hole)
    qf: [f64; NX], qb: [f64; NX], qt: [f64; NY], qh: [f64; CELLS],
    later: [f64; LATER], at: usize, quiet: u32, silent: bool, hit: bool, ease: f64, peak: f64, press: f64,
    /// what a hand on the boards leaves of the sound, and per sample
    left: f64, hold: f64,
}

/// Flow of air out of the gap `g` whose walls near each other at `v`, by the potential `phi` (improved in place): faces across, along.
fn spread(g: &[f64; CELLS], v: &[f64; CELLS], phi: &mut [f64; CELLS]) -> ([f64; NX * (NY + 1)], [f64; (NX + 1) * NY]) {
    let end = |g: f64, d: f64| 0.5 * d + 1.2 * g;
    for _ in 0..40 { for c in 0..CELLS {
        let (i, j) = (c / NY, c % NY); let (mut a, mut b) = (0.0, v[c]);
        let mut add = |w: f64, x: f64| { a += w; b += w * x; };
        if j > 0 { add(0.5 * (g[c] + g[c - 1]) / (DY * DY), phi[c - 1]); } else { add(g[c] / (DY * end(g[c], DY)), 0.0); }
        if j < NY - 1 { add(0.5 * (g[c] + g[c + 1]) / (DY * DY), phi[c + 1]); } else { add(g[c] / (DY * end(g[c], DY)), 0.0); }
        if i > 0 { add(0.5 * (g[c] + g[c - NY]) / (DX * DX), phi[c - NY]); }
        if i < NX - 1 { add(0.5 * (g[c] + g[c + NY]) / (DX * DX), phi[c + NY]); } else { add(g[c] / (DX * end(g[c], DX)), 0.0); }
        phi[c] += 1.5 * (b / a - phi[c]);
    } }
    let uy = std::array::from_fn(|k| { let (i, j) = (k / (NY + 1), k % (NY + 1)); let c = i * NY + j; if j == 0 { -phi[c] / end(g[c], DY) } else if j == NY { phi[c - 1] / end(g[c - 1], DY) } else { (phi[c - 1] - phi[c]) / DY } });
    let ux = std::array::from_fn(|c| if c < NY { 0.0 } else if c >= CELLS { phi[c - NY] / end(g[c - NY], DX) } else { (phi[c - NY] - phi[c]) / DX });
    (uy, ux)
}

impl Slapstick {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self {
        let over = (96000.0 / sr).ceil().max(1.0) as usize; let h = 1.0 / sr / over as f64;
        let d = |x: f64, y: f64| { let t = (0.7 * LENGTH + 0.4 * WIDTH - (x - 0.5 * LENGTH) * p.up - (y - 0.5 * WIDTH) * p.side) / C * sr; (t as usize, t.fract()) };
        let mid = |i: usize, s: f64| (i as f64 + 0.5) * s;
        let hole: [f64; CELLS] = std::array::from_fn(|c| if HOLES.contains(&(c / NY)) && (c % NY == NY / 2 || c % NY == NY / 2 - 1) { p.vent * std::f64::consts::PI * HOLE * HOLE / 16.0 } else { 0.0 });
        Slapstick { p, sr, h, over, rng: 0x9E37_79B9_7F4A_7C15,
            turn: [1.0, -1.0].map(|side| { let mut seed = 0x2545_F491_4F6C_DD1Du64; std::array::from_fn(|i| {
                seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; let off = (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
                let m = &MODES[i]; let w = std::f64::consts::TAU * m.f * (1.0 + side * p.odd * (1.0 + off)); let g = m.g + 0.5 * p.loss * w + 0.5 * p.hand * m.hand * m.hand; let r = (-g * h).exp(); let (s, c) = (w * h).sin_cos();
                if w == 0.0 { [1.0, h as f32, 0.0, r as f32] } else { [(r * c) as f32, (r * s / w) as f32, (-r * s * w) as f32, (r * c) as f32] }
            }) }),
            q: [[0.0; N]; 2], v: [[0.0; N]; 2], light: [1.0, -1.0].map(|side| (1.0 / (1.0 + side * p.odd)) as f32), both: [0.0; OUT], round: [0.0; OUT], bump: [0.0; CELLS], z: [0.0; CELLS], vel: [0.0; CELLS], was: [0.0; OUT], mass: [0.0; CELLS], pr: [0.0; CELLS], uy: [0.0; NX * (NY + 1)], ux: [0.0; (NX + 1) * NY], uh: [0.0; CELLS], ue: [0.0; CELLS], deep: std::array::from_fn(|c| hole[c] / (DX * DY) * HOLE_DEEP),
            hole,
            firm: NEAR * (STIFF * NEAR / p.k_e / p.k).powf(1.0 / (p.k_e - 1.0)),
            face: std::array::from_fn(|c| d(mid(c / NY, DX / FINE as f64), mid(c % NY, DY))), holes: std::array::from_fn(|c| d(mid(c / NY, DX), mid(c % NY, DY))), front: std::array::from_fn(|i| d(mid(i, DX), WIDTH)), back: std::array::from_fn(|i| d(mid(i, DX), 0.0)), tip: std::array::from_fn(|j| d(LENGTH, mid(j, DY))),
            qf: [0.0; NX], qb: [0.0; NX], qt: [0.0; NY], qh: [0.0; CELLS], later: [0.0; LATER], at: 0, quiet: 0, silent: true, hit: false, ease: 0.0, peak: 0.0, press: 0.0, left: 1.0, hold: 1.0 }
    }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; self.p.vary * ((*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) }
    fn send(later: &mut [f64; LATER], at: usize, d: (usize, f64), x: f64) { let i = at + d.0; later[i % LATER] += x * (1.0 - d.1); later[(i + 1) % LATER] += x * d.1; }
    /// what the boards do alike (each away from the other): displacement, or speed
    fn mean(&self, speed: bool) -> [f32; N] { let x = if speed { &self.v } else { &self.q }; std::array::from_fn(|i| 0.5 * (x[0][i] + x[1][i])) }
    /// speed of the places of the outer face as the boards move together
    fn together(&self) -> [f64; OUT] { Self::places::<{ OUT / 2 }, { OUT / 8 }, OUT>(&std::array::from_fn(|i| 0.5 * (self.v[0][i] - self.v[1][i])), |m| &m.out) }
    /// the board's shape from its vibrations: the even ones and the twisting ones each on half the cells, then both halves
    fn shape(q: &[f32; N]) -> [f64; CELLS] { Self::places::<HALF, { HALF / 4 }, CELLS>(q, |m| &m.w) }
    /// speed of the places of the outer face; what all of a cell's do together is that of the cell, from which the air's flow was worked out
    fn outer(&self) -> [f64; OUT] {
        let mut x = Self::places::<{ OUT / 2 }, { OUT / 8 }, OUT>(&self.mean(true), |m| &m.out);
        for c in 0..CELLS { let at = |k: usize| (c / NY * FINE + k) * NY + c % NY; let d = self.vel[c] - (0..FINE).map(|k| x[at(k)]).sum::<f64>() / FINE as f64; for k in 0..FINE { x[at(k)] += d; } }
        x
    }
    fn places<const H: usize, const L: usize, const A: usize>(q: &[f32; N], w: impl Fn(&Mode) -> &[f32; H]) -> [f64; A] {
        let half = |m: std::ops::Range<usize>| {
            let mut x = [0f32; H]; let mut l = [F4::splat(0.0); L];
            for i in m { let (w, q) = (w(&MODES[i]), F4::splat(q[i])); for (k, l) in l.iter_mut().enumerate() { *l += F4::load(w, 4 * k) * q; } }
            for (k, l) in l.iter().enumerate() { l.store(&mut x, 4 * k); } x
        };
        let (e, o) = (half(0..EVEN), half(EVEN..N));
        let mut z = [0.0; A];
        for i in 0..A / NY { for j in 0..NY / 2 { let c = i * NY / 2 + j; z[i * NY + j] = (e[c] + o[c]) as f64; z[i * NY + NY - 1 - j] = (e[c] - o[c]) as f64; } }
        z
    }
    /// the boards are clapped together at `omega` (rad/s, each)
    fn slap(&mut self, omega: f64) {
        let p = self.p; let m0 = MODES[0].w[HALF - 1] as f64 / (LENGTH - 0.5 * DX); // turning by 1 rad = 1 / m0 of the mode
        self.press = (p.press * (omega / p.speed).powi(2)).max(REST);
        self.q = [[0.0; N]; 2]; self.v = [[0.0; N]; 2];
        for b in 0..2 { self.v[b][0] = (-omega / m0) as f32; self.q[b][0] = ((omega * p.start).max(START) / m0) as f32; }
        // bent in the shape of its slowest vibration
        let bend = p.bend * (omega / p.speed).powf(p.bend_e) * (1.0 + 0.05 * self.rnd());
        for q in &mut self.q { q[1] = (-bend / MODES[1].w[HALF - 1] as f64) as f32; q[0] += (bend.abs() / m0 / LENGTH) as f32; }
        self.both = [0.0; OUT]; self.round = [0.0; OUT];
        let twist = p.twist * (1.0 + 0.5 * self.rnd());
        // the boards are stiff and flat: they meet a little askew and warped, never bumpy
        let (tilt, lift, turn, bow) = (self.rnd(), self.rnd(), self.rnd(), self.rnd());
        for i in 0..NX { for j in 0..NY {
            let (x, y) = ((i as f64 + 0.5) / NX as f64, (j as f64 + 0.5) / NY as f64 * 2.0 - 1.0);
            self.bump[i * NY + j] = twist * x * 0.5 * (1.0 + y) + p.cup * y * y + p.uneven * (0.5 * (tilt * y + turn * y * (2.0 * x - 1.0) + bow * (2.0 * x - 1.0).powi(2)) + 0.25 * lift * (2.0 * x - 1.0));
        } }
        let top = self.bump.iter().fold(f64::MIN, |a, b| a.max(*b)); for b in &mut self.bump { *b -= top; }
        self.z = Self::shape(&self.mean(false)); self.vel = Self::shape(&self.mean(true)); self.was = self.outer(); self.pr = [0.0; CELLS];
        // the air already flows out (without weight on it there would be a jolt at the start)
        let g: [f64; CELLS] = std::array::from_fn(|c| self.z[c] - self.bump[c] + p.rough);
        let (uy, ux) = spread(&g, &std::array::from_fn(|c| -self.vel[c]), &mut self.pr); self.uy = uy; self.ux = ux;
        // and is held back by its own mass as the gap closes: the flow at a gap smaller by a step gives the pressure
        let dt = 1e-7; let g2: [f64; CELLS] = std::array::from_fn(|c| g[c] + self.vel[c] * dt); let mut phi = self.pr;
        let old = phi; spread(&g2, &std::array::from_fn(|c| -self.vel[c]), &mut phi);
        for c in 0..CELLS { self.pr[c] = RHO * (phi[c] - old[c]) / dt; self.mass[c] = RHO * (g[c] + self.deep[c]) * (1.0 + self.pr[c] / P0).max(0.1).powf(1.0 / 1.4); }
        for i in 0..NX { self.qb[i] = -self.uy[i * (NY + 1)] * g[i * NY]; self.qf[i] = self.uy[i * (NY + 1) + NY] * g[i * NY + NY - 1]; }
        for j in 0..NY { self.qt[j] = self.ux[NX * NY + j] * g[(NX - 1) * NY + j]; }
        self.qh = [0.0; CELLS]; self.uh = [0.0; CELLS]; self.ue = [0.0; CELLS]; self.hit = false; self.ease = 0.0; self.peak = 0.0; self.quiet = 0; self.silent = false; self.left = 1.0; self.hold = 1.0;
    }
    /// one step of the air between the boards
    fn air(&mut self) {
        let (h, p) = (self.h, self.p);
        let mut g = [0.0; CELLS]; let mut r = [0.0; CELLS]; let mut a = [0.0; CELLS];
        for c in 0..CELLS {
            // (where the boards touch too, by the little that the wood gives way: the pressure works on the board there as well)
            g[c] = (self.z[c] - self.bump[c] + p.rough).max(0.1 * p.rough); r[c] = 1.0 / g[c]; let all = 1.0 / (g[c] + self.deep[c]);
            // P0 ((1 + x)^1.4 - 1)
            let x = (self.mass[c] * all * (1.0 / RHO) - 1.0).clamp(-0.9, 2.0); self.pr[c] = P0 * x * (1.4 + x * (0.28 - 0.056 * x));
            // what lies between the boards and can flow along them, without what is in the hole
            a[c] = self.mass[c] * g[c] * all;
        }
        // friction on the two walls: laminar, turbulent; q: 1 / half the gap
        let (lam, tur) = (h * 3.0 * MU / RHO, 0.5 * h * p.drag);
        let inner = |u: f64, push: f64, dp: f64, q: f64| (u - push * dp) / (1.0 + lam * q * q + tur * u.abs() * q);
        // where the air comes out into the open: its own mass just outside, and what the jet does not give back
        let mouth = |u: f64, d: f64, dp: f64, g: f64, q: f64| { let l = 1.0 / (0.5 * d + 1.2 * g); (u - h / RHO * l * dp) / (1.0 + lam * q * q + (tur * q + 0.5 * h * l) * u.abs()) };
        let (px, py) = (h / RHO / DX, h / RHO / DY); let pr = &self.pr;
        for ((c, r), uy) in (0..CELLS).step_by(NY).zip(r.chunks_exact(NY)).zip(self.uy.chunks_exact_mut(NY + 1)) {
            let (g, pr) = (&g[c..c + NY], &pr[c..c + NY]);
            uy[0] = mouth(uy[0], DY, pr[0], g[0], r[0]); uy[NY] = mouth(uy[NY], DY, -pr[NY - 1], g[NY - 1], r[NY - 1]);
            for j in 1..NY { uy[j] = inner(uy[j], py, pr[j] - pr[j - 1], 0.5 * (r[j] + r[j - 1])); }
        }
        for c in NY..CELLS { self.ux[c] = inner(self.ux[c], px, pr[c] - pr[c - NY], 0.5 * (r[c] + r[c - NY])); }
        for c in CELLS - NY..CELLS { let u = &mut self.ux[c + NY]; *u = mouth(*u, DX, -pr[c], g[c], r[c]); }
        // what flows takes the air of the cell it comes from
        let (hx, hy) = (h / DX, h / DY);
        for i in 0..NX {
            let c = i * NY; let u: &[f64; NY + 1] = self.uy[i * (NY + 1)..][..NY + 1].try_into().unwrap(); let (a, m) = (&a[c..c + NY], &mut self.mass[c..c + NY]);
            let f = u[0] * if u[0] > 0.0 { RHO * g[c] } else { a[0] }; m[0] += f * hy; self.qb[i] = -f / RHO;
            let f = u[NY] * if u[NY] > 0.0 { a[NY - 1] } else { RHO * g[c + NY - 1] }; m[NY - 1] -= f * hy; self.qf[i] = f / RHO;
            for j in 1..NY { let f = u[j] * if u[j] > 0.0 { a[j - 1] } else { a[j] }; m[j - 1] -= f * hy; m[j] += f * hy; }
        }
        for c in NY..CELLS { let u = self.ux[c]; let f = u * if u > 0.0 { a[c - NY] } else { a[c] } * hx; self.mass[c - NY] -= f; self.mass[c] += f; }
        for j in 0..NY { let c = CELLS - NY + j; let u = self.ux[c + NY]; let f = u * if u > 0.0 { a[c] } else { RHO * g[c] }; self.mass[c] -= f * hx; self.qt[j] = f / RHO; }
        for i in HOLES { for c in i * NY + NY / 2 - 1..i * NY + NY / 2 + 1 {
            // outside, the sound takes what the air there does not follow (a resistance beside a mass)
            let l = h / HOLE_WAY; let u = (self.uh[c] + l * (self.pr[c] / RHO + C * self.ue[c])) / (1.0 + l * (C + 0.75 * self.uh[c].abs())); self.uh[c] = u;
            self.ue[c] += h * C / HOLE_END * (u - self.ue[c]);
            let f = u * self.hole[c]; self.mass[c] = (self.mass[c] - RHO * f * h / (DX * DY)).max(0.01 * RHO * (g[c] + self.deep[c])); self.qh[c] = f;
        } }
    }
    /// one step of everything
    fn step(&mut self) {
        let (h, p) = (self.h, self.p);
        for b in 0..2 { for ((q, v), t) in self.q[b].iter_mut().zip(&mut self.v[b]).zip(&self.turn[b]) { (*q, *v) = (*q * t[0] + *v * t[1], *q * t[2] + *v * t[3]); } }
        let z = Self::shape(&self.mean(false)); for c in 0..CELLS { self.vel[c] = (z[c] - self.z[c]) / h; } self.z = z; self.air();
        let mut f = [0.0; CELLS]; self.ease = (self.ease + h / 0.0005).min(1.0); let a = DX * DY * self.ease * self.ease * (3.0 - 2.0 * self.ease);
        for c in 0..CELLS {
            f[c] = self.pr[c] * a; let d = self.bump[c] - self.z[c]; if d <= 0.0 { continue; } self.hit = true;
            // rough faces: ever stiffer the deeper they are pressed in, up to what a step can follow (and so the loss)
            let n = p.k * (d.min(self.firm) / NEAR).powf(p.k_e) + STIFF * (d - self.firm).max(0.0);
            f[c] += (n - (p.k_loss * n).min(LOSSY) * self.vel[c]).max(0.0);
        }
        let (mut e, mut o) = ([0f32; HALF], [0f32; HALF]);
        for i in 0..NX { for j in 0..NY / 2 { let c = i * NY / 2 + j; let (l, r) = (f[i * NY + j], f[i * NY + NY - 1 - j]); e[c] = (l + r) as f32; o[c] = (l - r) as f32; } }
        let press = if self.hit { self.press as f32 } else { 0.0 }; let h = h as f32;
        let [va, vb] = &mut self.v; let light = self.light;
        for (i, (m, (va, vb))) in MODES.iter().zip(va.iter_mut().zip(vb)).enumerate() {
            let f = if i < EVEN { &e } else { &o }; let mut l = F4::splat(0.0); for k in 0..HALF / 4 { l += F4::load(&m.w, 4 * k) * F4::load(f, 4 * k); }
            let f = h * (l.sum() as f32 - press * m.hand as f32); *va += f * light[0]; *vb += f * light[1];
        }
    }
    /// one sample: what the faces and the openings send out goes into `later`
    fn out(&mut self) {
        // a small source on a wall, in Pa at 1 m per m³/s²
        let u = RHO / std::f64::consts::TAU * self.p.gain * self.sr; let at = self.at; let old = (self.qf, self.qb, self.qt, self.qh);
        for _ in 0..self.over { self.step(); }
        let now = self.outer(); let l = &mut self.later;
        for c in 0..OUT { Self::send(l, at, self.face[c], u * DX * DY / FINE as f64 * (now[c] - self.was[c])); }
        for i in HOLES { for c in i * NY + NY / 2 - 1..i * NY + NY / 2 + 1 { Self::send(l, at, self.holes[c], u * (self.qh[c] - old.3[c])); } }
        for i in 0..NX { Self::send(l, at, self.front[i], u * DX * (self.qf[i] - old.0[i])); Self::send(l, at, self.back[i], u * DX * (self.qb[i] - old.1[i])); }
        for j in 0..NY { Self::send(l, at, self.tip[j], u * DY * (self.qt[j] - old.2[j])); }
        self.was = now;
        // Closed, the boards also bend together: one face goes out as the other comes in. Of that the listener hears what does not get
        // round the edges, half the width away.
        let now = self.together(); let l = &mut self.later; let k = 1.0 / (1.0 + C / (0.5 * WIDTH) / self.sr);
        for c in 0..OUT { let y = k * (self.round[c] + now[c] - self.both[c]); Self::send(l, at, self.face[c], u * DX * DY / FINE as f64 * (y - self.round[c])); self.round[c] = y; }
        self.both = now;
    }
}

/// share of the hardest swing for a velocity
fn swing(vel: f64) -> f64 { SOFTEST + (1.0 - SOFTEST) * vel.clamp(0.0, 1.0) }

impl Model for Slapstick {
    fn strike(&mut self, s: Stroke) {
        let w = self.p.speed * swing(s.vel).powf(self.p.speed_e) * (1.0 + 0.02 * self.rnd());
        if s.vel > 0.0 { self.slap(w); }
    }
    /// 60 dB in 10 ms
    fn damp(&mut self) { self.hold = 0.001f64.powf(100.0 / self.sr); }
    fn silence(&mut self) { self.later = [0.0; LATER]; self.silent = true; }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        self.out(); self.left *= self.hold; let y = self.left * std::mem::take(&mut self.later[self.at]); self.at = (self.at + 1) % LATER;
        // 100 dB below the loudest for 4 ms: over
        self.peak = self.peak.max(y.abs()); if self.hit && y.abs() < 1e-5 * self.peak { self.quiet += 1; } else { self.quiet = 0; }
        if self.quiet as f64 > 0.004 * self.sr { self.silence(); }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Art;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(vel: f64) -> Stroke { Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Slapstick.beaters()[0], muffle: false, hand: false } }
    fn still() -> Params { Params { vary: 0.0, ..Params::default() } }
    fn slap(p: Params, sr: f64, s: Stroke) -> Vec<f64> { let mut t = Slapstick::with(sr, p); t.strike(s); (0..(0.15 * sr) as usize).map(|_| t.tick()).collect() }
    fn energy(x: &[f64]) -> f64 { x.iter().map(|v| v * v).sum() }
    /// dB of what lies between two frequencies, in the first 6 ms
    fn band(x: &[f64], lo: f64, hi: f64) -> f64 {
        let n = 288; let mut e = 0.0; let mut f = lo;
        while f < hi { let w = std::f64::consts::TAU * f / SR; let (a, b) = x[..n].iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| (a + v * (w * i as f64).cos(), b + v * (w * i as f64).sin())); e += a * a + b * b; f += 80.0; }
        10.0 * e.log10()
    }

    /// strongest between 1.5 and 4.3 kHz, weak below 600 Hz, as in the owner's recording (docs/SLAPSTICK.md §6)
    #[test]
    fn a_crack_without_a_thud() {
        for vel in [0.3, 0.57, 0.9] {
            let x = slap(still(), SR, st(vel)); let m = band(&x, 1500.0, 4300.0);
            assert!(band(&x, 200.0, 600.0) < m - 12.0 && band(&x, 8500.0, 12000.0) < m - 4.0, "{vel}: {} {m} {}", band(&x, 200.0, 600.0), band(&x, 8500.0, 12000.0));
        }
    }
    /// Louder with the velocity and a little brighter, but the same instrument: the balance of low and middle stays (owner 2026-12-25:
    /// soft slaps sounded like a smaller one)
    #[test]
    fn louder_and_brighter_with_velocity() {
        let x: Vec<Vec<f64>> = [0.05, 0.2, 0.5, 1.0].iter().map(|&v| slap(still(), SR, st(v))).collect();
        assert!(x.windows(2).all(|w| energy(&w[1]) > 3.0 * energy(&w[0])));
        let bright = |vel: f64| { let mut t = Slapstick::new(SR); (0..8).map(|_| { t.strike(st(vel)); let x: Vec<f64> = (0..4800).map(|_| t.tick()).collect(); band(&x, 8500.0, 12000.0) - band(&x, 1500.0, 4300.0) }).sum::<f64>() / 8.0 };
        assert!(bright(1.0) > bright(0.1) + 2.0, "{} {}", bright(0.1), bright(1.0));
        let low = |vel: f64| { let mut t = Slapstick::new(SR); (0..8).map(|_| { t.strike(st(vel)); let x: Vec<f64> = (0..4800).map(|_| t.tick()).collect(); band(&x, 300.0, 1000.0) - band(&x, 1500.0, 4300.0) }).sum::<f64>() / 8.0 };
        assert!((low(1.0) - low(0.25)).abs() < 3.0, "{} {}", low(0.25), low(1.0));
    }
    /// no more sound than the boards bring: half a sphere around each, both boards
    #[test]
    fn radiates_less_than_the_boards_bring() {
        for vel in [0.2, 0.6, 1.0] {
            let p = still(); let x = slap(p, SR, st(vel)); let w = p.speed * swing(vel).powf(p.speed_e);
            let out = std::f64::consts::TAU * energy(&x) / (p.gain * p.gain) / SR / 413.0;
            // unit modal mass: turning by 1 rad = LENGTH / w at the tip
            let v = w * (LENGTH - 0.5 * DX) / MODES[0].w[HALF - 1] as f64; assert!(out < 0.5 * v * v, "{vel}: {out} of {} J", 0.5 * v * v);
        }
    }
    /// the faces meet as faces, soft or hard, not at a few high spots (owner 2026-12-25): cells that touch in the first ms
    #[test]
    fn meets_with_the_whole_face() {
        for vel in [0.3, 0.6, 1.0] {
            let mut n = 0.0;
            let mut t = Slapstick::new(SR); for _ in 0..8 {
                t.strike(st(vel)); let mut on = [false; CELLS]; let mut left = 0;
                for _ in 0..4800 { t.tick(); if t.hit && left < 48 { left += 1; for c in 0..CELLS { on[c] |= t.bump[c] > t.z[c]; } } }
                n += on.iter().filter(|x| **x).count() as f64 / CELLS as f64 / 8.0;
            }
            assert!(n > 0.8, "{vel}: {n}");
        }
    }
    #[test]
    fn stays_finite_and_falls_silent() {
        for sr in [44100.0, 48000.0, 96000.0, 192000.0] {
            let mut t = Slapstick::new(sr); let every = (sr / 30.0) as usize;
            for i in 0..(0.5 * sr) as usize { if i % every == 0 { t.strike(st(1.0)); } let y = t.tick(); assert!(y.is_finite() && y.abs() < 8.0, "{sr}: {y}"); }
            for _ in 0..(0.2 * sr) as usize { t.tick(); } assert!(t.is_silent(), "{sr}");
        }
    }
    /// The air and the contact give nothing back that was not put in: the sound dies away, without chance and with little loss too.
    /// (Loosely held boards may close softly once more, so it need not get weaker at every moment.)
    #[test]
    fn dies_away() {
        for p in [still(), Params { loss: 0.002, ..still() }, Params { hand: 200.0, ..still() }] { for vel in [0.1, 0.6, 1.0] {
            let x = slap(p, SR, st(vel)); let l: Vec<f64> = (0..7).map(|i| energy(&x[i * 960..(i + 1) * 960])).collect();
            assert!(l[2..].iter().all(|e| *e < 0.01 * l[0]) && l[6] < 1e-4 * l[0], "{vel}: {l:?}");
        } }
    }
    #[test]
    fn hardly_depends_on_the_sample_rate() {
        let e = |sr: f64| 10.0 * (energy(&slap(still(), sr, st(0.6))) / sr).log10();
        for sr in [44100.0, 96000.0] { assert!((e(sr) - e(48000.0)).abs() < 1.0, "{sr}: {} {}", e(sr), e(48000.0)); }
    }
    /// a hand on the boards (CC64) ends the sound at once
    #[test]
    fn a_hand_stops_it() {
        let mut t = Slapstick::with(SR, still()); t.strike(st(0.8)); for _ in 0..300 { t.tick(); } t.damp(); for _ in 0..960 { t.tick(); } assert!(t.is_silent());
    }
}
