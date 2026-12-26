//! Thunder sheet: a physical model. docs/THUNDER_SHEET.md has the reasoning, the sources and the class of every value.
//!
//! - The player holds the bar (at the top of the small sheet, at the bottom of the large one, which hangs high) with both hands and shakes it, through arms that give way (`Arm`); velocity and CC11 set
//!   how hard they work, not how loud it is. The hands do not go quite together, so the sheet hangs as two stiff bands (`Band`)
//!   side by side: waves run down each of them, and it twists.
//! - Where it bends fast, folds form and snap over, and the facets between them buckle to the other side. Both give their energy to
//!   slow waves only: the edges that move are round.
//! - The plate's own modes (flat steel, thousands of them) take that up. Large bending couples them: the energy climbs to higher and
//!   higher ones (wave turbulence, as in `cymbal`), which takes time: the sound swells and brightens. All highs come from this.
//! - The small sheet's facets are small enough to be heard by themselves for a moment as they buckle (`Pop`): it crackles.
//! - A bent sheet is a stiffer sheet, and sends slow waves out better: the sound comes in lumps as the waves run down.
//!
//! The sheet's values were fitted to a recording of a 1.0 x 1.2 m sheet played with soft mallets, the hands' to what the owner
//! said of the version before (rarer, bigger bolts for the large one, a higher crackle for the small one; docs/THUNDER_SHEET.md §4b, §4c). The owner has
//! accepted the large one, and not judged this small one yet.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::model::{Hold, Model, Stroke, MIXTURES};

/// samples worked out at a time; hands, band and flow move on once per block
const STEP: usize = 64;
/// modes per chunk, chunks never share a band of the flow
const CH: usize = 16;
const MAX_BANDS: usize = 48;
/// most places along the sheet (one every 12 cm or so: finer ones would need shorter steps)
const N: usize = 32;
/// air: rho c, c
const AIR: (f64, f64) = (413.0, 343.0);
/// the law of the loss is not measured for the slowest modes; without this they would swing for minutes, unheard (1/s)
const SLOW: f64 = 0.7;
/// length of the wires that the bar hangs by (m)
const WIRE: f64 = 0.15;
/// what one pascal at 1 m is at the output (docs/LEVELS.md)
const PER_PA: f64 = 0.0141;

/// Values that do not follow from the sheet's measures (docs/THUNDER_SHEET.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// the sheet (m): width, length, thickness; mass of the bar that the hands hold (kg), and where it is:
    /// at the top (0), or at the bottom (1) of a sheet that hangs too high to reach
    pub width: f64, pub length: f64, pub thick: f64, pub bar: f64, pub grip: f64,
    /// way of the hands at full strength (m, amplitude), its growth with the strength, and shakes a second at the softest and the strongest
    pub reach: f64, pub reach_p: f64, pub rate: f64, pub rate_up: f64,
    /// the arms: stiffness (N/m), loss (kg/s), mass (kg); how long they take to work harder and to let go (s); unevenness of the shakes
    pub arm_k: f64, pub arm_d: f64, pub arm_m: f64, pub rise: f64, pub fall: f64, pub uneven: f64,
    /// done shaking, the hands slow the sheet down: so many times the loss of the arms
    pub brake: f64,
    /// how far one hand may be ahead of the other (share of a shake)
    pub twist: f64,
    /// the first shake: how much of the wanted work is there at once, and how much quicker than the others it is (a single one twice that)
    pub start: f64, pub jerk: f64,
    /// way of a single shake against one of many: the arms put all into it
    pub once: f64,
    /// how much of the bending is lost in folds (N m s per 1/m of bend), and what share of that shakes the plate
    pub fold: f64, pub share: f64,
    /// energy of a usual snap (J), size of the fold that moves (m), how far along the sheet it is felt at once (m)
    pub snap: f64, pub size: f64, pub spread: f64,
    /// facets between the folds buckle over to the other side, with a bang: the bend it usually takes (1/m), how soon
    /// that changes as the sheet bends to and fro (per `yield_at` of bending), what share of the stretching
    /// energy of a facet is heard as sound, how long one goes on crackling (s), how round the edges that move are (m)
    pub yield_at: f64, pub shift: f64, pub bang: f64, pub rattle: f64, pub edge: f64,
    /// how unlike the facets are (0: all buckle at the same bend; 1: exponential), over how many decades the energies of the bangs lie
    pub unlike: f64, pub decades: f64,
    /// a facet that buckles pulls its neighbours along: what is left of their hold, and how long it takes to get there (s)
    /// how often it pulls two
    pub chain: f64, pub delay: f64, pub fork: f64,
    /// what a facet holds even so (share of `yield_at`): below it the sheet only rumbles
    pub least: f64,
    /// a small facet between creases also rings by itself, until its energy has run off into the sheet, and is heard at once:
    /// how loud (Pa at 1 m per root of a joule; 0: not worked out), its lowest pitch (Hz), how long that rings (s)
    pub pop: f64, pub pitch: f64, pub dry: f64,
    /// bend that is always there (1/m); share of the full stiffening by a bend that a sheet with free edges gets
    pub rest: f64, pub curl: f64,
    /// dents and creases: each place has a bend of its own (1/m, standard deviation), so that no two flatten at the same moment
    pub dent: f64,
    /// size of a bent patch (m, as 1 / wave number): a longer wave lies over bends of both signs and is not stiffened by them
    pub patch: f64,
    /// a bent sheet sends slow waves out better than a flat one: how much more power at a bend of 1 per m
    pub glow: f64,
    /// a mode lies on so much of the sheet and feels the mean bend there (m, standard deviation); how unlike the modes are in that (0: all alike)
    pub broad: f64, pub apart: f64,
    /// how long a fold stays when the band swings back through flat (s): it wanders over the sheet before it opens
    pub stay: f64,
    /// how much the folds wander under a mode meanwhile (share of the bend, standard deviation; within about 1/30 s)
    pub wander: f64,
    /// strength of the four-wave coupling, and of the three-wave coupling that a bend adds
    pub flow4: f64, pub flow3: f64,
    /// the slower waves together scatter the quicker ones: strength at 1 kHz, and how it falls with the frequency (power)
    pub flow2: f64, pub far: f64,
    /// loss in the steel and its edges (amplitude): 1/s at 1 kHz, rising with the 0.6th power of the frequency (Humbert et al. 2013)
    pub loss: f64,
    /// loss of the sheet's swinging as a whole (1/s)
    pub drag: f64,
    /// sound that a wave slower than sound gives off at the edges
    pub leak: f64,
    /// below this the air slips round the edges of a sheet of 1.2 m2 from the front to the back (Hz; it goes with 1 over the root of the area): the sound falls by 12 dB per octave
    pub low_hz: f64,
    /// what is heard falls off above this (Hz)
    pub top_hz: f64,
    pub gain: f64,
}

/// The steel is the same for both sizes, and was fitted to one recording. The owner has accepted the large one (2026-12-26): leave it as it is.
pub fn params(size: u8) -> Params {
    let large = Params {
        width: 1.0, length: 3.0, thick: 0.5e-3, bar: 0.8, grip: 1.0,
        reach: 0.34, reach_p: 0.6, rate: 0.4, rate_up: 0.35,
        arm_k: 552.0, arm_d: 40.0, arm_m: 3.0, rise: 0.5, fall: 0.15, uneven: 0.571, brake: 14.0, twist: 0.281, start: 0.969, jerk: 1.4, once: 0.8,
        fold: 0.0498, share: 0.06, snap: 5.33e-5, size: 0.0492, spread: 0.454, yield_at: 1.6, shift: 0.0975, bang: 5.0, rattle: 0.0173, edge: 0.0265, unlike: 0.832, decades: 0.964, chain: 0.0816, least: 0.591, delay: 0.035, fork: 0.852, pop: 0.0, pitch: 1500.0, dry: 0.004, rest: 0.63, curl: 0.1, dent: 0.307, patch: 0.02, glow: 2.51, broad: 0.128, apart: 0.116, stay: 0.0205, wander: 0.0279,
        flow4: 1.1e7, flow3: 0.05, flow2: 21400.0, far: 0.684, loss: 2.4, drag: 1.54, leak: 19.0, low_hz: 395.0, top_hz: 12000.0, gain: 0.3,
    };
    if size == 0 { large } else {
        Params {
            width: 0.5, length: 1.1, thick: 0.35e-3, bar: 0.0, grip: 0.0, arm_k: 458.0, arm_m: 1.5, once: 1.2, gain: 0.2,
            reach: 0.16, reach_p: 0.55, rate: 0.85, rate_up: 0.5, uneven: 0.939, drag: 1.99, brake: 9.65, glow: 1.26,
            share: 0.0585, yield_at: 1.4, shift: 0.108, bang: 1.43, rattle: 0.00755, edge: 0.00895, unlike: 0.451, decades: 0.933, chain: 0.05, delay: 0.022, fork: 1.0,
            pop: 127.0, pitch: 1500.0, dry: 0.00397, ..large
        }
    }
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

/// The player: the hands' wanted way, one shake after the other.
#[derive(Clone, Copy, Default)]
struct Arm { work: f64, want: f64, held: bool, single: bool, once: f64, phase: f64, amp: f64, speed: f64, out: [f64; 2], late: [f64; 2], to: [f64; 2] }

/// A part of the sheet between folds: buckled to one side or the other, or (0) still flat.
#[derive(Clone, Copy)]
struct Facet { side: f64, holds: f64, left: f64, due: f64 }

/// The ringing of a facet that has just buckled: its lowest three modes, each a turning pair that dies away.
#[derive(Clone, Copy, Default)]
struct Pop { lane: usize, left: u32, y: [[f32; 2]; 3], turn: [[f32; 2]; 3] }
/// most that ring at a time
const POPS: usize = 16;

/// facets across the width
const ACROSS: usize = 4;
/// places on both halves: the left one's come first
const ALL: usize = 2 * (N + 1);
type Places = [[f64; N + 1]; 2];
const NIL: Places = [[0.0; N + 1]; 2];

/// The sheet as two hanging bands side by side, one below each hand: way sideways and speed at N + 1 places from the top down.
#[derive(Clone, Copy)]
struct Band { u: Places, v: Places, bend: Places, store: Places, next: Places, folds: [Places; 2] }
impl Band { const FLAT: Band = Band { u: NIL, v: NIL, bend: NIL, store: NIL, next: [[1.0; N + 1]; 2], folds: [NIL; 2] }; }

pub struct Thunder {
    p: Params, sr: f64, n: usize, nz: usize, held: usize,
    dz: f64, rs: f64, d: f64,
    arm: Arm, band: Band, facets: [[Facet; ACROSS]; N + 1],
    // the modes: ω × displacement and velocity (unit modal mass), at the start of the next block
    y: Vec<f32>, v: Vec<f32>,
    w: Vec<f32>, o: Vec<f32>, // pitch (rad/s) and loudness as they are now
    w02: Vec<f32>, cross: Vec<f32>, ik: Vec<f32>, edge: Vec<f32>, loss: Vec<f32>, near: Vec<u8>, own: Vec<f32>, late: Vec<f32>, stray: Vec<f32>, kick: Vec<f32>, bang: Vec<f32>, seed: Vec<u32>,
    nb: usize, b0: [usize; MAX_BANDS + 1], fc: [f64; MAX_BANDS], real: [f64; MAX_BANDS], per_hz: f64,
    ramp: [f32; STEP], buf: [f64; STEP], parts: [[f32; 8]; STEP], at: usize,
    shape: [f64; N + 1], // how much a mode feels the bend so many places away
    pops: [Pop; POPS],
    dents: Places,
    rng: u64, silent: bool, hand: f64, human: f64,
}

#[inline(always)]
fn lanes(x: &[f32], i: usize) -> &[f32; CH] { x[i * CH..(i + 1) * CH].try_into().unwrap() }
#[inline(always)]
fn lanes_mut(x: &mut [f32], i: usize) -> &mut [f32; CH] { (&mut x[i * CH..(i + 1) * CH]).try_into().unwrap() }

impl Thunder {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(sr, params(size), size) }
    pub fn with(sr: f64, p: Params, seed: u8) -> Self {
        let pi = std::f64::consts::PI; let tau = 2.0 * pi;
        // steel: 200 GPa, 7850 kg/m3, 0.3
        let (e, rho, nu) = (200e9, 7850.0, 0.3);
        let rs = rho * p.thick; let d = e * p.thick.powi(3) / (12.0 * (1.0 - nu * nu)); let cb = (d / rs).sqrt();
        let mut rng = 0x9E37_79B9_7F4A_7C15u64 ^ ((seed as u64 + 1) << 32);
        let fmax = (0.36 * sr).min(16500.0);
        let kmax = (tau * fmax / cb).sqrt();
        // every mode up to `full` Hz; above, one in `x` stands for its neighbours, with their energy
        let full = 260.0; let area = p.width * p.length; let per_hz = area / (2.0 * cb);
        let apart = 6.0; // no further apart than this (Hz), or a bang has a pitch
        let spare = 1300.0; let per_ln = spare / (fmax / full).ln();
        let mut l: Vec<(f64, f64, f64, f64)> = vec![]; // f, k, cross, stands for (1 as yet)
        for m in 0..=(kmax * p.width / pi) as usize { for n in 0..=(kmax * p.length / pi) as usize {
            if m == 0 && n < 4 { continue; } // the band's own motion
            if m + n < 2 { continue; }
            let (kx, kz) = (pi * m as f64 / p.width, pi * n as f64 / p.length); let k2 = kx * kx + kz * kz; let f = cb * k2 / tau;
            if f > fmax { continue; }
            // hammer marks and dents: no pitch is exact
            l.push((f * (1.0 + 0.01 * rnd(&mut rng)), k2.sqrt(), (kx * kx / k2).powi(2), 1.0));
        } }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        // those that stay lie nearly evenly: left to chance, crowds and gaps would colour the noise
        let mut due = 0.5;
        l.retain_mut(|m| {
            if m.0 <= full { return true; }
            let x = (per_hz * (m.0 / per_ln).min(apart)).max(1.0); due += 1.0 / x;
            let stays = due + 0.3 * rnd(&mut rng) >= 1.0; if stays { due -= 1.0; m.3 = x; } stays
        });
        let n = l.len().div_ceil(CH) * CH; let z = || vec![0f32; n];
        let nz = ((p.length / 0.12).round() as usize).clamp(4, N);
        let mut q = Thunder {
            p, sr, n, nz, held: if p.grip > 0.5 { nz } else { 0 }, dz: p.length / nz as f64, rs, d, 
            arm: Arm::default(), band: Band::FLAT, facets: [[Facet { side: 1.0, holds: 1.0, left: 0.0, due: 0.0 }; ACROSS]; N + 1],
            y: z(), v: z(), w: vec![1.0; n], o: z(), w02: vec![1.0; n], cross: z(), ik: z(), edge: z(), loss: vec![100.0; n], near: vec![0; n], own: z(), late: z(), stray: z(), kick: z(), bang: z(), seed: vec![1; n],
            nb: 0, b0: [0; MAX_BANDS + 1], fc: [0.0; MAX_BANDS], real: [0.0; MAX_BANDS], per_hz,
            ramp: std::array::from_fn(|i| 0.5 - 0.5 * (pi * (i as f64 + 0.5) / STEP as f64).cos() as f32), buf: [0.0; STEP], parts: [[0.0; 8]; STEP], at: STEP,
            shape: std::array::from_fn(|i| (-0.5 * (i as f64 * p.length / nz as f64 / p.broad).powi(2)).exp() + 1e-9),
            dents: NIL, pops: [Pop::default(); POPS], rng, silent: true, hand: 0.0, human: 1.0,
        };
        let (mut total, mut wide) = ([0f64; ALL], [0f64; ALL]);
        for (i, &(f, k, cross, x)) in l.iter().enumerate() {
            q.w02[i] = (tau * f).powi(2) as f32; q.w[i] = (tau * f) as f32; q.cross[i] = { let x = (k * p.patch).powi(4); (cross * x / (1.0 + x)) as f32 }; q.ik[i] = (1.0 / k) as f32;
            q.edge[i] = (p.leak * 2.0 * (p.width + p.length) / (pi * k * area)) as f32;
            q.loss[i] = (p.loss * (f / 1000.0).powf(0.6)).max(SLOW) as f32;
            let j = ((0.5 + 0.5 * rnd(&mut q.rng)) * nz as f64) as usize + 1; let j = j.min(nz) + if rnd(&mut q.rng) < 0.0 { 0 } else { N + 1 }; q.near[i] = j as u8;
            // no two modes lie on the same folds: how strongly bent it is where this one is, and whether it stays on folds that open soon or late
            q.own[i] = (1.0 - 0.5 * p.apart * (1.0 + (0.5 + 0.5 * rnd(&mut q.rng)).max(0.05).ln())) as f32; q.late[i] = (0.5 + 0.5 * rnd(&mut q.rng)) as f32;
            let e = x * (-(k * p.size).powi(2)).exp();
            // a patch with rounded edges that starts to move at once
            let e2 = x * (1.0 + (k * p.edge).powi(2)).powi(-3); q.bang[i] = e2 as f32; wide[j] += e2; q.kick[i] = e as f32; total[j] += e;
            q.seed[i] = (rnd(&mut q.rng) * 2e9) as i64 as u32 | 1;
        }
        // what a snap at a place gives to the modes at home there; the spread along the sheet is in `strike_plate`
        for i in 0..l.len() { let t = total[q.near[i] as usize]; q.kick[i] = (2.0 * 3.0 * q.kick[i] as f64 / t).sqrt() as f32; let j = q.near[i] as usize; q.bang[i] = (6.0 * q.bang[i] as f64 / wide[j]).sqrt() as f32; }
        for d in q.dents.iter_mut().flatten() { *d = p.dent * (0..3).map(|_| rnd(&mut q.rng)).sum::<f64>(); }
        q.settle(); // uniform numbers: variance 1/3
        let nc = n / CH; let f_of = |c: usize| l[(c * CH).min(l.len() - 1)].0;
        let mut b = vec![0usize]; for c in 1..nc { if b.len() < MAX_BANDS && f_of(c) > 1.14 * f_of(*b.last().unwrap()) { b.push(c); } } b.push(nc);
        q.nb = b.len() - 1;
        for i in 0..q.nb {
            q.b0[i] = b[i]; q.b0[i + 1] = b[i + 1];
            let r = b[i] * CH..(b[i + 1] * CH).min(l.len());
            q.fc[i] = 0.5 * (l[r.start].0 + l[r.end - 1].0); q.real[i] = l[r].iter().map(|m| m.3).sum();
        }
        q
    }

    /// how much bend the next buckling takes: no two alike, a few hold on for long
    fn barrier(&mut self) -> f64 { self.p.yield_at * (1.0 - self.p.unlike - self.p.unlike * (0.5 + 0.5 * rnd(&mut self.rng)).max(1e-3).ln()) }
    /// a sheet at rest is flat: no facets yet
    fn settle(&mut self) {
        for j in 0..=N { for c in 0..ACROSS { self.facets[j][c] = Facet { side: 0.0, holds: self.barrier(), left: 0.0, due: 0.0 }; } }
    }
    /// One step of the hands: the force on the sheet where they hold it (N).
    fn hands(&mut self, dt: f64) -> [f64; 2] {
        let p = &self.p; let a = &mut self.arm; let uneven = p.uneven * self.human;
        let want = if a.held || a.single { a.want } else { 0.0 };
        a.work += (want - a.work) * dt / if want > a.work { p.rise } else { p.fall };
        // let go, the arms swing on while the strength leaves them; stopping dead would jerk the sheet
        if a.held || a.single || a.work > 1e-3 {
            let rate = (p.rate + p.rate_up * a.work) * a.speed;
            let before = a.phase; a.phase += rate * dt;
            if (before * 2.0).floor() != (a.phase * 2.0).floor() {
                // a new half shake: never quite like the last one
                let (x, y) = (rnd(&mut self.rng), rnd(&mut self.rng));
                a.amp = (1.0 + 0.5 * uneven * x).max(0.4); a.speed = (1.0 + 0.6 * uneven * y).max(0.4);
                // nor do the two hands go quite together
                a.to = [p.twist * self.human * rnd(&mut self.rng), p.twist * self.human * rnd(&mut self.rng)];
            }
            if a.single && a.phase >= 1.0 { a.single = false; }
        }
        let way = p.reach * a.once * a.work.max(0.0).powf(p.reach_p) * (a.work / 0.05).min(1.0) * a.amp;
        // done with shaking, they keep hold and slow the sheet down
        let brake = if a.held || a.single { 1.0 } else { p.brake };
        std::array::from_fn(|h| {
            a.late[h] += (a.to[h] - a.late[h]) * dt / 0.25;
            let before = a.out[h]; a.out[h] += (way * (std::f64::consts::TAU * (a.phase + a.late[h])).sin() - before) * (dt / 0.02).min(1.0); let speed = (a.out[h] - before) / dt;
            0.5 * (p.arm_k * (a.out[h] - self.band.u[h][self.held]) + p.arm_d * brake * (speed - self.band.v[h][self.held]))
        })
    }

    /// One step of the band under its weight, its stiffness, the air and the hands. What its folds lose is stored for the snaps.
    fn swing(&mut self, dt: f64) {
        let f = self.hands(dt); let p = self.p; let b = &mut self.band; let dz = self.dz; let wide = 0.5 * p.width;
        let g = 9.81; let per = self.rs * wide * dz; // kg between two places
        let held = self.held; let hung = if held > 0 { 0.5 * p.bar } else { 0.0 }; // the bar at the bottom pulls the sheet straight
        let n = self.nz; let most = 0.35 * self.rs * dz.powi(4) / (16.0 * dt); // more would need shorter steps
        // twisting the sheet: the force between the halves for a way apart of one (N/m), 2 D (1 - nu) dz / (width / 2)^2 a place and slope
        let shear = 2.0 * self.d * 0.7 * wide / (wide * wide * dz);
        let apart: [f64; N + 1] = std::array::from_fn(|j| b.u[1][j] - b.u[0][j]);
        for h in 0..2 {
            let (u, v, bend, store) = (&mut b.u[h], &mut b.v[h], &mut b.bend[h], &mut b.store[h]);
            let mut m = [0f64; N + 1]; let old = *bend;
            for j in 1..n {
                bend[j] = (u[j + 1] - 2.0 * u[j] + u[j - 1]) / (dz * dz);
                let turn = (bend[j] - old[j]) / dt; let c = (p.fold * (bend[j].abs() + p.rest)).min(most);
                m[j] = wide * (self.d * bend[j] + c * turn);
                // where the facets buckle, the work goes into them instead
                let taken = (bend[j] / (p.least * p.yield_at)).powi(2);
                store[j] += p.share / (1.0 + taken * taken) * c * turn * turn * wide * dz * dt;
            }
            let mut a = [0f64; N + 1]; let side = if h == 0 { 1.0 } else { -1.0 };
            for j in 0..=n {
                let below = (n - j) as f64 * per + 0.5 * per + hung;
                // the bar hangs by two short wires
                let up = if j > 0 { below * g * (u[j - 1] - u[j]) / dz } else { -(below + 0.5 * p.bar - hung) * g * u[0] / WIRE };
                let down = if j < n { (below - per).max(0.0) * g * (u[j + 1] - u[j]) / dz } else { 0.0 };
                let stiff = -(if j > 0 { m[j - 1] } else { 0.0 } - 2.0 * m[j] + if j < n { m[j + 1] } else { 0.0 }) / dz;
                let twist = side * shear * (apart[j] - 0.5 * (apart[j.saturating_sub(1)] + apart[(j + 1).min(n)]));
                let air = -0.9 * wide * dz * v[j].abs() * v[j] - per * v[j] * (p.drag + 6.0 * self.hand);
                let mass = if j > 0 && j < n { per } else { 0.5 * per } + if j == held { 0.5 * (p.bar + p.arm_m) } else { 0.0 };
                a[j] = (up + down + stiff + twist + air + if j == held { f[h] } else { 0.0 }) / mass;
            }
            for j in 0..=n { v[j] += a[j] * dt; u[j] += v[j] * dt; }
        }
    }

    /// One block: the hands and the band move on, folds snap, the energy flows, and the modes ring for `STEP` samples.
    fn block(&mut self) {
        let dt = STEP as f64 / self.sr; let p = self.p;
        let was = self.band.bend; for _ in 0..4 { self.swing(0.25 * dt); }
        // folds that have stored enough snap
        let mut hit = NIL; let mut any = false;
        let n = self.nz;
        for h in 0..2 { for j in 1..n {
            if self.band.store[h][j] > self.band.next[h][j] * p.snap * (self.band.bend[h][j].powi(2) + p.rest * p.rest) {
                let e = self.band.store[h][j]; self.band.store[h][j] = 0.0; any = true;
                self.band.next[h][j] = (-(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-4).ln()).powf(1.5);
                let r = p.spread / self.dz; let sum: f64 = 2.0 * (1..=n).map(|i| (-((i as f64 - j as f64) / r).powi(2)).exp()).sum::<f64>();
                for i in 1..=n { let part = e * (-((i as f64 - j as f64) / r).powi(2)).exp() / sum; hit[0][i] += part; hit[1][i] += part; }
            }
        } }
        // facets that buckle, and those that still crackle
        let mut bangs = NIL; let across = p.width / ACROSS as f64;
        // about as long as they are wide
        let along = (across / self.dz).round().max(1.0) as usize;
        for j in (1..n).step_by(along) { for c in 0..ACROSS {
            let h = 2 * c / ACROSS; let bend = self.band.bend[h][j];
            // the more the sheet works, the sooner the folds that hold a facet have moved elsewhere
            if 0.5 + 0.5 * rnd(&mut self.rng) < p.shift * (bend - was[h][j]).abs() / p.yield_at { self.facets[j][c].holds = self.barrier(); }
            let mut f = self.facets[j][c];
            // pulled along by a neighbour: it goes now or not at all
            if f.due > 0.0 { f.due -= dt; self.facets[j][c].due = f.due; if f.due <= 0.0 { f.holds *= p.chain; } }
            // the first bend makes the facet, quietly; it can buckle when the sheet swings back
            if f.side == 0.0 { if bend.abs() > 0.5 * f.holds { self.facets[j][c].side = bend.signum(); } }
            else if -f.side * bend > f.holds {
                // the clicks of a crumpled sheet: energies spread evenly over the decades (E^-1)
                let part = 10f64.powf(0.5 * p.decades * (rnd(&mut self.rng) - 1.0));
                // bent this far a facet is stretched as well: that energy grows with the fourth power of the bend, and
                // with the size of the facet against the thickness
                let e = p.bang * 0.5 * self.d * bend * bend * (0.024 * bend * across * across / p.thick).powi(2) * across * across * part;
                self.facets[j][c] = Facet { side: -f.side, holds: self.barrier(), left: f.left + e, due: 0.0 };
                if p.pop > 0.0 { self.pop(e, part); }
                // the crease runs on: of the neighbours bent far enough one is pulled along, sometimes two
                let mut next = [(0usize, 0usize); 8]; let mut many = 0;
                for a in [j.wrapping_sub(along), j, j + along] { for b in c.saturating_sub(1)..=(c + 1).min(ACROSS - 1) {
                    if a >= 1 && a < n && (a, b) != (j, c) { let q = self.facets[a][b]; if q.due <= 0.0 && -q.side * self.band.bend[2 * b / ACROSS][a] > p.chain * q.holds { next[many] = (a, b); many += 1; } }
                } }
                for go in [1.0, p.fork] { if many > 0 && 0.5 + 0.5 * rnd(&mut self.rng) < go {
                    let i = ((0.5 + 0.5 * rnd(&mut self.rng)) * many as f64) as usize % many; let (a, b) = next[i]; many -= 1; next[i] = next[many];
                    self.facets[a][b].due = p.delay * (1.0 + 0.6 * rnd(&mut self.rng));
                } }
            }
            // one bang is many small ones close together
            let left = self.facets[j][c].left;
            if left > 1e-12 && 0.5 + 0.5 * rnd(&mut self.rng) < 3.0 * dt / p.rattle {
                let part = left * (0.33 + 0.33 * rnd(&mut self.rng)); self.facets[j][c].left -= part; any = true;
                let r = 0.15 / self.dz; let sum: f64 = (1..=n).map(|i| (-((i as f64 - j as f64) / r).powi(2)).exp()).sum();
                for i in 1..=n { bangs[h][i] += part * (-((i as f64 - j as f64) / r).powi(2)).exp() / sum; }
            } else if left <= 1e-12 { self.facets[j][c].left = 0.0; }
        } }
        let [hit, bangs]: [[f32; ALL]; 2] = [hit, bangs].map(|x| std::array::from_fn(|i| x[i / (N + 1)][i % (N + 1)].sqrt() as f32));
        let c2 = p.curl * p.curl * 200e9 / 7850.0; let mut k2 = [[0f32; ALL]; 2];
        for (t, stay) in [0.4 * p.stay, 1.6 * p.stay].into_iter().enumerate() {
            let open = (-dt / stay).exp();
            for h in 0..2 {
                let (f, bend) = (&mut self.band.folds[t][h], &self.band.bend[h]);
                for j in 1..n { f[j] = (f[j] * open).max((bend[j] + self.dents[h][j]).powi(2)); }
                for j in 0..=n {
                    let (mut sum, mut all) = (0.0, 0.0);
                    for i in 1..n { let w = self.shape[i.abs_diff(j)]; sum += w * f[i]; all += w; }
                    k2[t][h * (N + 1) + j] = (c2 * (sum / all + p.rest * p.rest)) as f32;
                }
            }
        }
        let (back, far) = ((-30.0 * std::f64::consts::TAU * dt).exp(), p.wander * 3f64.sqrt() / 2147483648.0); let far = (far * (1.0 - back * back).sqrt()) as f32; let back = back as f32;
        let glow = (p.glow / c2) as f32;
        // the flow
        let nb = self.nb; let mut e = [0f64; MAX_BANDS];
        for i in 0..nb {
            let r = self.b0[i] * CH..self.b0[i + 1] * CH; let mut s = [0f32; CH];
            for (y, v) in self.y[r.clone()].chunks_exact(CH).zip(self.v[r].chunks_exact(CH)) { for l in 0..CH { s[l] += y[l] * y[l] + v[l] * v[l]; } }
            e[i] = 0.5 * s.iter().map(|&x| x as f64).sum::<f64>();
        }
        let all: f64 = e.iter().sum();
        let still = !self.arm.held && !self.arm.single && self.arm.work < 1e-3 && self.band.v.iter().chain(&self.band.u).flatten().all(|x| x.abs() < 2e-4);
        if all < 1e-11 && still && !any {
            self.y.fill(0.0); self.v.fill(0.0); self.buf = [0.0; STEP]; self.parts = [[0.0; 8]; STEP]; self.at = 0; self.silent = true;
            self.band = Band::FLAT; self.arm = Arm::default(); self.settle(); return;
        }
        let bend = self.band.folds[1].iter().map(|f| f[1..n].iter().sum::<f64>()).sum::<f64>() / (2 * (n - 1)) as f64;
        let (mut lo, mut ga) = ([0f64; MAX_BANDS], [0f64; MAX_BANDS]); let mut slow = 0.0;
        for i in 0..nb - 1 {
            let (a, b) = (1e3 * e[i] / self.real[i], 1e3 * e[i + 1] / self.real[i + 1]); let (f0, f1) = (self.fc[i], self.fc[i + 1]); // mJ
            slow += a * (f1 - f0);
            let c = p.flow4 * (a * a + a * b + b * b) / 3.0 + p.flow3 * bend * 0.5 * (a + b) + p.flow2 * (slow * 1e-3).powi(2) * (1000.0 / f1).powf(p.far);
            let w = c * self.per_hz * dt * 0.5 * (f0 + f1) / (f1 - f0) * 1e2;
            let x = 1e-3 * w.min((150.0 * dt).min(0.25) * self.real[i].min(self.real[i + 1])) * (a - b);
            let (from, to) = if x > 0.0 { (i, i + 1) } else { (i + 1, i) };
            if e[from] > 1e-30 { lo[from] += x.abs() / e[from]; ga[to] += x.abs(); }
        }
        // the modes
        let dt1 = 1.0 / self.sr as f32; let (mut qa, mut qb) = ([[0f32; 8]; STEP], [[0f32; 8]; STEP]);
        let limit = (2.4 * self.sr) as f32; let cut = (1.0 / (std::f64::consts::TAU * p.top_hz)) as f32;
        let (hold, area) = (14.0 * self.hand as f32, 1.0 / (std::f64::consts::TAU * p.low_hz * (1.2 / (p.width * p.length)).sqrt() / AIR.1) as f32);
        let (rad, heard) = ((AIR.0 / self.rs) as f32, (AIR.0 / (std::f64::consts::TAU * self.rs).sqrt() * p.gain * PER_PA) as f32);
        for i in 0..nb {
            let give = (1.0 - lo[i].min(0.5)).sqrt() as f32;
            let k = (self.b0[i + 1] - self.b0[i]) * CH;
            let push = ((3.0 * ga[i] / k as f64).sqrt()) as f32 * (1.0 / 2147483648.0);
            for c in self.b0[i]..self.b0[i + 1] {
                let near: &[u8; CH] = self.near[c * CH..(c + 1) * CH].try_into().unwrap();
                let (mut kk, mut out) = ([0f32; CH], [0f32; CH]); let (mut hh, mut bb) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH { let j = near[l] as usize; let i = c * CH + l; let k = k2[0][j] + (k2[1][j] - k2[0][j]) * self.late[i]; out[l] = 1.0 + k * glow; kk[l] = k * self.own[i] * (1.0 + self.stray[i]).max(0.1); } if any { for l in 0..CH { let j = near[l] as usize; hh[l] = hit[j] * (1.0 / 2147483648.0); bb[l] = bangs[j] * (1.0 / 2147483648.0); } }
                let (w02, cross, ik, edge, loss, kick, bang) = (lanes(&self.w02, c), lanes(&self.cross, c), lanes(&self.ik, c), lanes(&self.edge, c), lanes(&self.loss, c), lanes(&self.kick, c), lanes(&self.bang, c));
                let (y, v) = (lanes_mut(&mut self.y, c), lanes_mut(&mut self.v, c));
                let (w, o) = (lanes_mut(&mut self.w, c), lanes_mut(&mut self.o, c));
                let sd: &mut [u32; CH] = (&mut self.seed[c * CH..(c + 1) * CH]).try_into().unwrap();
                // as it goes on without any of the changes
                let (mut a0, mut a1, mut ak) = ([0f32; CH], [0f32; CH], [0f32; CH]);
                for l in 0..CH { let t = w[l] * dt1; let (co, si) = turn(t); a0[l] = o[l] * v[l]; a1[l] = o[l] * (co * v[l] - si * y[l]); ak[l] = 2.0 * co; }
                // the changes: pitch, loudness, losses, pushes
                let (mut r1, mut r2) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH { sd[l] = sd[l].wrapping_mul(1664525).wrapping_add(1013904223); r1[l] = sd[l] as i32 as f32; }
                for l in 0..CH { sd[l] = sd[l].wrapping_mul(1664525).wrapping_add(1013904223); r2[l] = sd[l] as i32 as f32; }
                let stray = lanes_mut(&mut self.stray, c); for l in 0..CH { stray[l] = back * stray[l] + far * r1[l]; }
                let (mut b0, mut b1, mut bk) = ([0f32; CH], [0f32; CH], [0f32; CH]); let (mut cc, mut ss) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH {
                    let wn = (w02[l] + cross[l] * kk[l]).sqrt().min(limit);
                    let k0 = wn * (1.0 / AIR.1 as f32); let r = k0 * ik[l]; let r = r * r; let r8 = r * r * r * r; let t = r8 / (1.0 + r8);
                    let x = k0 * area; let x = x * x; let x = x * x;
                    let sig = (t + (1.0 - t) * edge[l] * r * out[l]).min(1.0) * x / (1.0 + x);
                    let g = (loss[l] + hold + rad * sig) * dt1 * STEP as f32; let g = give / (1.0 + g + 0.5 * g * g);
                    let pu = push + (kick[l] * hh[l] + bang[l] * bb[l]) * std::f32::consts::FRAC_1_SQRT_2;
                    y[l] = y[l] * g * wn / w[l] + pu * r1[l]; v[l] = v[l] * g + pu * r2[l];
                    w[l] = wn; o[l] = { let z = wn * cut; let z = z * z; heard * (sig / (1.0 + z * z)).sqrt() };
                    let (co, si) = turn(wn * dt1);
                    b0[l] = o[l] * v[l]; b1[l] = o[l] * (co * v[l] - si * y[l]); bk[l] = 2.0 * co; cc[l] = co; ss[l] = si;
                }
                // eight at a time: what the inner loop needs then stays in the registers
                for h in [0, 8] {
                    let part = |x: &[f32; CH]| -> [f32; 8] { x[h..h + 8].try_into().unwrap() };
                    let (mut x0, mut x1, k) = (part(&a0), part(&a1), part(&ak));
                    for q in &mut qa { let mut n = [0f32; 8]; for l in 0..8 { q[l] += x0[l]; } for l in 0..8 { n[l] = k[l] * x1[l] - x0[l]; } x0 = x1; x1 = n; }
                    let (mut x0, mut x1, k) = (part(&b0), part(&b1), part(&bk));
                    for q in &mut qb { let mut n = [0f32; 8]; for l in 0..8 { q[l] += x0[l]; } for l in 0..8 { n[l] = k[l] * x1[l] - x0[l]; } x0 = x1; x1 = n; }
                }
                // the state after these samples: the turn of one, doubled five times
                for _ in 0..STEP.trailing_zeros() { for l in 0..CH { let (a, b) = (cc[l], ss[l]); cc[l] = 1.0 - 2.0 * b * b; ss[l] = 2.0 * a * b; } }
                for l in 0..CH { let (a, b) = (y[l], v[l]); y[l] = cc[l] * a + ss[l] * b; v[l] = cc[l] * b - ss[l] * a; }
            }
        }
        for t in 0..STEP {
            let (a, b): (f32, f32) = (qa[t].iter().sum(), qb[t].iter().sum()); let r = self.ramp[t];
            self.buf[t] = (a * (1.0 - r) + b * r) as f64;
            for l in 0..8 { self.parts[t][l] = qa[t][l] * (1.0 - r) + qb[t][l] * r; }
        }
        for q in &mut self.pops { if q.left > 0 {
            q.left -= 1;
            for t in 0..STEP {
                let mut x = 0.0;
                for (y, c) in q.y.iter_mut().zip(&q.turn) { x += y[1]; *y = [c[0] * y[0] - c[1] * y[1], c[1] * y[0] + c[0] * y[1]]; }
                self.buf[t] += x as f64; self.parts[t][q.lane] += x;
            }
        } }
        self.at = 0;
    }
    /// A facet with this much energy (J) buckles and rings; `part` is its size among the facets (energy, up to 1): small ones ring higher.
    fn pop(&mut self, energy: f64, part: f64) {
        let p = self.p; let mut any = || 0.5 + 0.5 * rnd(&mut self.rng);
        let low = p.pitch * part.powf(-0.12) * 2f64.powf(any() - 0.5); let loud = p.pop * energy.sqrt() * p.gain * PER_PA;
        let mut q = Pop { lane: (8.0 * any()) as usize % 8, ..Pop::default() }; let mut longest = 0f64;
        // a curved plate with uneven edges: its modes are in no simple ratio
        for (i, ratio) in [1.0, 1.45 + 0.4 * any(), 2.2 + 0.8 * any()].into_iter().enumerate() {
            let f = low * ratio; if f > 0.4 * self.sr { continue; }
            let dies = p.dry / ratio.sqrt(); longest = longest.max(dies);
            let (si, co) = (std::f64::consts::TAU * f / self.sr).sin_cos(); let g = (-1.0 / (dies * self.sr)).exp();
            q.turn[i] = [(g * co) as f32, (g * si) as f32]; q.y[i] = [(loud * (0.6 + 0.8 * any()) / ratio.sqrt()) as f32, 0.0];
        }
        q.left = (9.0 * longest * self.sr / STEP as f64).ceil() as u32;
        // the one nearest its end gives way
        if let Some(old) = self.pops.iter_mut().min_by_key(|q| q.left) { *old = q; }
    }
    /// One stroke of a soft mallet with this energy (J): it gives only to the slow modes. For the measurements (docs/THUNDER_SHEET.md §4).
    pub fn mallet(&mut self, energy: f64) {
        if self.silent { self.silent = false; self.at = STEP; }
        let w: Vec<f64> = self.w02.iter().zip(&self.kick).map(|(&w, &k)| if k > 0.0 { (-(w as f64) / (std::f64::consts::TAU * 150.0).powi(2)).exp() } else { 0.0 }).collect();
        let sum: f64 = w.iter().sum();
        for (v, w) in self.v.iter_mut().zip(&w) { *v += (6.0 * energy * w / sum).sqrt() as f32 * rnd(&mut self.rng) as f32; }
    }
    /// energy of the plate's modes (J) and the band's root mean square bend (1/m), for the measurements
    pub fn state(&self) -> (f64, f64, f64) {
        (0.5 * self.y.iter().chain(&self.v).map(|&x| (x * x) as f64).sum::<f64>(), (self.band.bend.iter().flatten().map(|b| b * b).sum::<f64>() / (2 * self.nz) as f64).sqrt(), self.band.u[0][self.held])
    }
    pub fn modes(&self) -> usize { self.n }
}

/// cos and sin up to about 2.4 (16 kHz at 44.1 kHz)
#[inline(always)]
fn turn(t: f32) -> (f32, f32) {
    let x = t * t;
    (1.0 - x * (0.5 - x * (1.0 / 24.0 - x * (1.0 / 720.0 - x * (1.0 / 40320.0 - x * (1.0 / 3628800.0 - x * (1.0 / 479001600.0 - x / 8.71782912e10)))))),
     t * (1.0 - x * (1.0 / 6.0 - x * (1.0 / 120.0 - x * (1.0 / 5040.0 - x * (1.0 / 362880.0 - x * (1.0 / 39916800.0 - x / 6227020800.0)))))))
}

impl Model for Thunder {
    /// one shake, to and fro
    fn strike(&mut self, s: Stroke) {
        if matches!(s.art, Art::Extra(_)) { return; }
        self.hand = 0.0; 
        // in the middle of the shaking: a harder jerk, after which the arms go back to what they did
        if self.arm.held { self.arm.work = self.arm.work.max(s.vel); return; }
        self.begin(s.vel, true); self.arm.single = true;
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            Some(h) if self.arm.held => self.arm.want = h.level,
            Some(h) => { self.hand = 0.0; self.begin(h.level, false); self.arm.held = true; self.arm.single = false; }
            None => self.arm.held = false,
        }
    }
    /// the usual setting (0.3) is what was fitted
    fn set_humanize(&mut self, x: f64) { self.human = (x / 0.3).clamp(0.0, 2.0); }
    fn damp(&mut self) { self.hand = 1.0; self.arm.held = false; self.arm.single = false; }
    fn silence(&mut self) {
        self.y.fill(0.0); self.v.fill(0.0); self.buf = [0.0; STEP]; self.parts = [[0.0; 8]; STEP]; self.at = STEP; self.silent = true; self.hand = 0.0; self.arm = Arm::default(); self.pops = [Pop::default(); POPS]; self.settle();
        self.band = Band::FLAT;
    }
    /// every eighth mode goes together; the mixtures add the eight with the signs of the Walsh functions, all of which are
    /// orthogonal to each other and to the plain sum
    fn mixtures(&self) -> [f64; MIXTURES] {
        if self.silent { return [0.0; MIXTURES]; }
        let x = &self.parts[self.at.clamp(1, STEP) - 1];
        std::array::from_fn(|q| x.iter().enumerate().map(|(l, x)| if (l & (q + 1)).count_ones() % 2 == 0 { *x } else { -*x }).sum::<f32>() as f64)
    }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        if self.at >= STEP { self.block(); if self.silent { return 0.0; } }
        self.at += 1; self.buf[self.at - 1]
    }
}
impl Thunder {
    fn begin(&mut self, level: f64, single: bool) {
        if self.silent { self.silent = false; self.at = STEP; }
        self.arm = Arm { once: if single { self.p.once } else { 1.0 }, want: level, work: self.arm.work.max(if single { 1.0 } else { self.p.start } * level), phase: 0.0, amp: 1.0, speed: self.p.jerk * if single { 2.0 } else { 1.0 }, out: self.arm.out, ..Arm::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn hit(t: &mut Thunder, vel: f64) { t.strike(Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::ThunderSheet.beaters()[0], muffle: false, hand: false }); }
    fn shake(t: &mut Thunder, level: f64) { t.hold(Some(Hold { art: Hold::ROLL, level })); }
    fn run(t: &mut Thunder, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn db(x: &[f64]) -> f64 { 10.0 * (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64 + 1e-20).log10() }
    /// about 2 to 6 kHz: two differences in a row, and two averages over 4 samples
    fn high(x: &[f64]) -> f64 {
        let mut y = x.to_vec(); for _ in 0..2 { y = y.windows(2).map(|w| w[1] - w[0]).collect(); y = y.windows(4).map(|w| 0.25 * w.iter().sum::<f64>()).collect(); } db(&y)
    }

    #[test]
    fn stays_finite_and_below_full_scale() {
        let gain = 10f64.powf(Kind::ThunderSheet.balance_db() / 20.0);
        for sr in [44100.0, 48000.0, 96000.0] { for size in 0..2 {
            let mut t = Thunder::new(size, sr); shake(&mut t, 1.0); let mut p = 0f64;
            for i in 0..(4.0 * sr) as usize { if i % (sr as usize / 2) == 0 { hit(&mut t, 1.0); } let x = t.tick() * gain; assert!(x.is_finite()); p = p.max(x.abs()); }
            assert!(p > 0.03 && p < 1.0, "size {size} at {sr}: {p}");
        } }
    }
    /// velocity and CC11 are the arms' work: more of it is louder and brighter, by a usable range
    #[test]
    fn louder_and_brighter_with_the_work() {
        for size in 0..2 {
            let l: Vec<(f64, f64)> = [0.15, 0.4, 0.7, 1.0].iter().map(|&v| { let mut t = Thunder::new(size, SR); shake(&mut t, v); run(&mut t, 1.0); let x = run(&mut t, 8.0); (db(&x), high(&x) - db(&x)) }).collect();
            assert!(l.windows(2).all(|w| w[1].0 > w[0].0 + 2.0), "{size} {l:?}"); // the recording brightens by 2.8 dB over this range (docs/THUNDER_SHEET.md §4); below it by much more
            assert!(l[3].1 > l[0].1 + 2.0, "{size} {l:?}");
            assert!(l[3].0 - l[0].0 > 15.0 && l[3].0 - l[0].0 < 60.0, "{size} {l:?}");
        }
    }
    /// even at the highest velocity it swells: the first 50 ms are far below what follows, and the highs come later still
    #[test]
    fn it_swells_even_when_shaken_hard() {
        for size in 0..2 {
            let mut t = Thunder::new(size, SR); shake(&mut t, 1.0); let x = run(&mut t, 2.0);
            let (first, soon, later) = (db(&x[..2400]), db(&x[4800..9600]), db(&x[48000..]));
            assert!(first < later - 15.0 && soon < later, "{size}: {first} {soon} {later}");
            // a facet may well buckle in the first shake, and that one bang is not the swell: the middle one of five sheets
            let mut late: Vec<f64> = (10..15).map(|seed| {
                let mut t = Thunder::with(SR, params(size), seed); shake(&mut t, 1.0); let x = run(&mut t, 2.0);
                (high(&x[48000..]) - db(&x[48000..])) - (high(&x[2400..7200]) - db(&x[2400..7200]))
            }).collect();
            late.sort_by(f64::total_cmp); assert!(late[2] > 3.0, "{size}: {late:?}");
        }
    }
    /// shaken hard it rolls: the low part comes in lumps, at no regular times (docs/THUNDER_SHEET.md §5)
    #[test]
    fn it_rolls_at_no_regular_times() {
        for size in 0..2 {
            let mut t = Thunder::new(size, SR); shake(&mut t, 0.9); run(&mut t, 1.5); let mut y = run(&mut t, 30.0); // about one lump a second is meant (docs/THUNDER_SHEET.md §5)
            for _ in 0..2 { let mut a = 0.0; for v in &mut y { a += 0.12 * (*v - a); *v = a; } } // up to about 900 Hz
            let l: Vec<f64> = y.chunks(480).map(|c| c.iter().map(|v| v * v).sum()).collect(); // every 10 ms
            let l: Vec<f64> = (4..l.len() - 4).map(|i| 10.0 * (l[i - 4..=i + 4].iter().sum::<f64>() / 9.0).log10()).collect();
            let mut at: Vec<usize> = vec![];
            for i in 25..l.len() - 25 {
                let low = |r: std::ops::Range<usize>| l[r].iter().fold(f64::MAX, |m, x| m.min(*x));
                if l[i - 5..=i + 5].iter().all(|x| *x <= l[i]) && l[i] > low(i - 25..i) + 3.0 && l[i] > low(i..i + 25) + 3.0 { at.push(i); }
            }
            assert!(at.len() >= 6 && at.len() <= 60, "{size}: {}", at.len());
            let gap: Vec<f64> = at.windows(2).map(|w| (w[1] - w[0]) as f64).collect(); let mean = gap.iter().sum::<f64>() / gap.len() as f64;
            let spread = (gap.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gap.len() as f64).sqrt() / mean; assert!(spread > 0.25, "{size}: {spread}");
        }
    }
    /// the small sheet crackles: facets buckle one soon after the other, each with a sudden rise of the upper middle; the large one rolls
    #[test]
    fn the_small_sheet_crackles_and_the_large_one_does_not() {
        let rises = [0u8, 1].map(|size| (0..3u8).map(|seed| {
            let mut t = Thunder::with(SR, params(size), 30 + seed); shake(&mut t, 0.85); run(&mut t, 1.0); let x = run(&mut t, 10.0);
            let l: Vec<f64> = x.chunks(144).map(high).collect(); // every 3 ms
            let (mut n, mut i) = (0, 5);
            while i < l.len() { if l[i] > l[i - 5..i - 1].iter().sum::<f64>() / 4.0 + 6.0 { n += 1; i += 3; } else { i += 1; } }
            n
        }).sum::<usize>());
        assert!(rises[1] >= 60 && rises[1] > 2 * rises[0], "{rises:?}"); // in 30 s
    }
    /// the sheet alone, stroked by soft mallets: a harder roll is brighter, and the highs come after the lows (docs/THUNDER_SHEET.md §4)
    #[test]
    fn the_energy_climbs_from_the_lows_to_the_highs() {
        for size in 0..2 {
            let roll = |e: f64| { let mut t = Thunder::new(size, SR); let mut x = vec![]; for _ in 0..16 { t.mallet(e); x.extend(run(&mut t, 0.1)); } x };
            let (soft, hard) = (roll(0.003), roll(0.3));
            assert!(high(&hard[48000..]) - db(&hard[48000..]) > high(&soft[48000..]) - db(&soft[48000..]) + 6.0, "{size}");
            let early = high(&hard[..4800]) - db(&hard[..4800]); let late = high(&hard[48000..]) - db(&hard[48000..]); assert!(late > early + 6.0, "{size}: {early} {late}");
        }
    }
    /// a jump of CC11 is a change of the arms' work, not of the level
    #[test]
    fn a_jump_of_the_strength_is_followed_smoothly() {
        for size in 0..2 {
            let mut t = Thunder::new(size, SR); shake(&mut t, 0.25); run(&mut t, 1.5); let before = db(&run(&mut t, 4.0));
            shake(&mut t, 1.0); let x = run(&mut t, 5.0); let (at_once, later) = (db(&x[..1440]), db(&x[48000..]));
            assert!(later > before + 10.0, "{size}: {before} {later}"); assert!(at_once < later - 6.0, "{size}: {before} {at_once} {later}");
            shake(&mut t, 0.25); let x = run(&mut t, 3.0); assert!(db(&x[96000..]) < later - 8.0);
        }
    }
    #[test]
    fn released_it_rings_out_and_a_hand_stops_it() {
        for size in 0..2 {
            let mut left = vec![];
            for hand in [false, true] {
                let mut t = Thunder::new(size, SR); shake(&mut t, 0.8); run(&mut t, 1.0); let loud = db(&run(&mut t, 2.0)); t.hold(None); if hand { t.damp(); }
                // the sheet swings on for about a second
                left.push(db(&run(&mut t, 1.7)[67200..]) - loud);
                let mut n = 0; while !t.is_silent() { t.tick(); n += 1; assert!(n < (40.0 * SR) as usize, "never silent"); }
            }
            assert!(left[0] < -5.0 && left[1] < left[0] - 8.0, "{size} {left:?}");
        }
    }
    #[test]
    fn a_single_shake_is_over_by_itself() {
        for size in 0..2 { let mut t = Thunder::new(size, SR); hit(&mut t, 0.8); let x = run(&mut t, 5.0); assert!(db(&x[..96000]) > db(&x[192000..]) + 25.0, "{size}"); }
    }
    #[test]
    fn the_sample_rate_changes_little() {
        // single bangs weigh much and fall otherwise at every rate (3.5 dB from one large sheet to the next): the mean of 24 sheets
        const SHEETS: u8 = 24;
        let level = |size: u8, sr: f64| (20..20 + SHEETS).map(|seed| {
            let mut t = Thunder::with(sr, params(size), seed); shake(&mut t, 0.8);
            let x: Vec<f64> = (0..(4.0 * sr) as usize).map(|_| t.tick()).collect(); db(&x[sr as usize..])
        }).sum::<f64>() / SHEETS as f64;
        for size in 0..2 {
            let l = std::thread::scope(|s| [48000.0, 44100.0, 96000.0].map(|sr| s.spawn(move || level(size, sr))).map(|h| h.join().unwrap()));
            assert!(l[1..].iter().all(|b| (l[0] - b).abs() < 3.0), "{size}: {l:?}");
        }
    }
}
