//! Thunder sheet: a physical model. docs/THUNDER_SHEET.md has the reasoning, the sources and the class of every value.
//!
//! - The player's hands push and pull the sheet through arms that give way (`Arm`); velocity and CC11 set how hard they work, not
//!   how loud it is. The whole sheet follows as a hanging, slightly stiff band (`Band`): waves run along it.
//! - Where it bends fast, folds form and snap over. Each snap takes the energy which the bending lost there, and shakes the plate.
//! - The facets between the folds buckle over to the other side when they are bent hard enough: a bang, or a burst of them, at no
//!   regular times. This is the crackle; the highs come from it, and fade before the next one.
//! - The plate's own modes (flat steel, thousands of them) take that up. Large bending couples them: the energy climbs to higher and
//!   higher ones (wave turbulence, as in `cymbal`), which takes time: the sound swells and brightens.
//! - A bent sheet is a stiffer sheet: the bend raises the pitch of the modes that run across it, and lets them radiate. Their
//!   pitches therefore move with the shaking.
//!
//! The values were fitted to one recording of a large and one of a small sheet; the owner has not judged the sound yet.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::model::{Hold, Model, Stroke};

/// samples worked out at a time; hands, band and flow move on once per block
const STEP: usize = 64;
/// modes per chunk, chunks never share a band of the flow
const CH: usize = 16;
const MAX_BANDS: usize = 48;
/// most places along the sheet (one every 12 cm or so: finer ones would need shorter steps)
const N: usize = 32;
/// air: rho c, c
const AIR: (f64, f64) = (413.0, 343.0);
/// what one pascal at 1 m is at the output (docs/LEVELS.md)
const PER_PA: f64 = 0.0141;

/// Values that do not follow from the sheet's measures (docs/THUNDER_SHEET.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// the sheet (m): width, length, thickness; mass of the bar at the lower edge (kg)
    pub width: f64, pub length: f64, pub thick: f64, pub bar: f64,
    /// where the shaking hands hold it (share of the length from the top)
    pub grip: f64,
    /// way of the hands at full strength (m, amplitude), its growth with the strength, and shakes a second at the softest and the strongest
    pub reach: f64, pub reach_p: f64, pub rate: f64, pub rate_up: f64,
    /// the arms: stiffness (N/m), loss (kg/s), mass (kg); how long they take to work harder and to let go (s); unevenness of the shakes
    pub arm_k: f64, pub arm_d: f64, pub arm_m: f64, pub rise: f64, pub fall: f64, pub uneven: f64,
    /// the first shake: how much of the wanted work is there at once, and how much quicker than the others it is
    pub start: f64, pub jerk: f64,
    /// way of a single shake against one of many: the arms put all into it
    pub once: f64,
    /// how much of the bending is lost in folds (N m s per 1/m of bend), and what share of that shakes the plate
    pub fold: f64, pub share: f64,
    /// energy of a usual snap (J), size of the fold that moves (m), how far along the sheet it is felt at once (m)
    pub snap: f64, pub size: f64, pub spread: f64,
    /// facets between the folds buckle over to the other side, with a bang: the bend it usually takes (1/m), how soon
    /// that changes as the sheet bends to and fro (per `yield_at` of bending), what share of the stretching
    /// energy of a facet is heard as sound, how long one goes on crackling (s), how sharp the edges that move are (m)
    pub yield_at: f64, pub shift: f64, pub bang: f64, pub rattle: f64, pub edge: f64,
    /// a full bang at this many times `yield_at` is half sharp; the edges of a weak one are this many times wider
    pub sharp_at: f64, pub dull: f64,
    /// how unlike the facets are (0: all buckle at the same bend; 1: exponential), over how many decades the energies of the bangs lie
    pub unlike: f64, pub decades: f64,
    /// a facet that buckles pulls its neighbours along: what is left of their hold, and how long it takes to get there (s)
    /// how often it pulls two
    pub chain: f64, pub delay: f64, pub fork: f64,
    /// what a facet holds even so (share of `yield_at`): below it the sheet only rumbles
    pub least: f64,
    /// a facet that goes over pushes the air itself, ridge by ridge: how much of the air it moves counts (share), the
    /// time the longest ridge takes when bent by 3 per m (s), how many ridges, for how long (s), how the push falls with shorter ridges (power)
    pub crack: f64, pub ridge: f64, pub ridges: f64, pub tear: f64, pub tilt: f64,
    /// bend that is always there (1/m); share of the full stiffening by a bend that a sheet with free edges gets
    pub rest: f64, pub curl: f64,
    /// how much a strong bend gathers in narrow folds: the bend there against the smooth one, per 1/m
    pub focus: f64,
    /// a mode lies on so much of the sheet and feels the mean bend there (m, standard deviation); how unlike the modes are in that (0: all alike)
    pub broad: f64, pub apart: f64,
    /// how long a fold stays when the band swings back through flat (s): it wanders over the sheet before it opens
    pub stay: f64,
    /// how much the folds wander under a mode meanwhile (share of the bend, standard deviation; within about 1/30 s)
    pub wander: f64,
    /// strength of the four-wave coupling, and of the three-wave coupling that a bend adds
    pub flow4: f64, pub flow3: f64,
    /// loss in the steel and its edges: 1/s at 0 Hz, and per Hz (amplitude)
    pub loss: f64, pub loss_f: f64,
    /// above this the loss rises no further (Hz)
    pub loss_top: f64,
    /// loss of the sheet's swinging as a whole (1/s)
    pub drag: f64,
    /// sound that a wave slower than sound gives off at the edges
    pub leak: f64,
    /// what is heard falls off above this (Hz)
    pub top_hz: f64,
    pub gain: f64,
}

/// The steel, its folds and the arms are the same for both sizes, and were fitted to one recording of each at the same time.
pub fn params(size: u8) -> Params {
    let large = Params {
        width: 1.0, length: 3.0, thick: 0.5e-3, bar: 0.8, grip: 1.0,
        reach: 0.755, reach_p: 0.85, rate: 0.5, rate_up: 0.55,
        arm_k: 552.0, arm_d: 40.0, arm_m: 3.0, rise: 0.5, fall: 0.15, uneven: 0.2, start: 0.6, jerk: 1.0, once: 1.3,
        fold: 0.0345, share: 1.0, snap: 5.33e-5, size: 0.0492, spread: 0.454, yield_at: 2.5, shift: 0.174, bang: 0.435, rattle: 0.0173, edge: 0.00538, sharp_at: 2.67, dull: 1.79, unlike: 0.714, decades: 0.386, chain: 0.112, least: 0.591, delay: 0.0445, fork: 0.118, crack: 0.000936, ridge: 0.000216, ridges: 20.0, tear: 0.0328, tilt: -0.00306, rest: 0.341, curl: 1.0, focus: 0.0, broad: 0.657, apart: 0.128, stay: 0.0205, wander: 0.03,
        flow4: 1.24e5, flow3: 0.207, loss: 1.35, loss_f: 0.00869, loss_top: 4000.0, drag: 0.988, leak: 6.74, top_hz: 11040.0, gain: 0.14,
    };
    if size == 0 { large } else {
        Params { width: 0.6, length: 1.4, thick: 0.45e-3, bar: 0.0, grip: 0.328, reach: 0.137, rate: 0.6, rate_up: 0.65, arm_k: 458.0, arm_m: 1.5, yield_at: 2.2, gain: 0.5, uneven: 0.5, crack: 0.0015, ..large }
    }
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

/// The player: the hands' wanted way, one shake after the other.
#[derive(Clone, Copy, Default)]
struct Arm { work: f64, want: f64, held: bool, single: bool, once: f64, phase: f64, amp: f64, speed: f64, out: f64 }

/// A part of the sheet between folds: buckled to one side or the other, or (0) still flat.
#[derive(Clone, Copy)]
struct Facet { side: f64, holds: f64, left: f64, due: f64, sharp: f64 }

/// facets across the width
const ACROSS: usize = 4;

/// The sheet as a hanging band: way sideways and speed at N + 1 places from the top down.
#[derive(Clone, Copy)]
struct Band { u: [f64; N + 1], v: [f64; N + 1], bend: [f64; N + 1], store: [f64; N + 1], next: [f64; N + 1], folds: [[f64; N + 1]; 2] }

pub struct Thunder {
    p: Params, sr: f64, n: usize, nz: usize,
    dz: f64, rs: f64, d: f64, drive: usize,
    arm: Arm, band: Band, facets: [[Facet; ACROSS]; N + 1],
    // the modes: ω × displacement and velocity (unit modal mass), at the start of the next block
    y: Vec<f32>, v: Vec<f32>,
    w: Vec<f32>, o: Vec<f32>, // pitch (rad/s) and loudness as they are now
    w02: Vec<f32>, cross: Vec<f32>, ik: Vec<f32>, edge: Vec<f32>, loss: Vec<f32>, near: Vec<u8>, sharp: Vec<f32>, own: Vec<f32>, late: Vec<f32>, stray: Vec<f32>, kick: Vec<f32>, bang: Vec<f32>, thud: Vec<f32>, seed: Vec<u32>,
    nb: usize, b0: [usize; MAX_BANDS + 1], fc: [f64; MAX_BANDS], real: [f64; MAX_BANDS], per_hz: f64,
    ramp: [f32; STEP], buf: [f64; STEP], at: usize,
    air: Vec<f64>, air_at: usize, // what the facets push into the air, ahead of time
    shape: [f64; N + 1], // how much a mode feels the bend so many places away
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
        let mut l: Vec<(f64, f64, f64, f64)> = vec![]; // f, k, cross, stands for
        for m in 0..=(kmax * p.width / pi) as usize { for n in 0..=(kmax * p.length / pi) as usize {
            if m == 0 && n < 4 { continue; } // the band's own motion
            if m + n < 2 { continue; }
            let (kx, kz) = (pi * m as f64 / p.width, pi * n as f64 / p.length); let k2 = kx * kx + kz * kz; let f = cb * k2 / tau;
            if f > fmax { continue; }
            let x = (per_hz * (f / per_ln).min(apart)).max(1.0); if f > full && (0.5 + 0.5 * rnd(&mut rng)) * x > 1.0 { continue; }
            let x = if f > full { x } else { 1.0 };
            // hammer marks and dents: no pitch is exact
            l.push((f * (1.0 + 0.01 * rnd(&mut rng)), k2.sqrt(), (kx * kx / k2).powi(2), x));
        } }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = l.len().div_ceil(CH) * CH; let z = || vec![0f32; n];
        let nz = ((p.length / 0.12).round() as usize).clamp(4, N);
        let mut q = Thunder {
            p, sr, n, nz, dz: p.length / nz as f64, rs, d, drive: ((p.grip * nz as f64).round() as usize).clamp(1, nz),
            arm: Arm::default(), band: Band { u: [0.0; N + 1], v: [0.0; N + 1], bend: [0.0; N + 1], store: [0.0; N + 1], next: [1.0; N + 1], folds: [[0.0; N + 1]; 2] }, facets: [[Facet { side: 1.0, holds: 1.0, left: 0.0, due: 0.0, sharp: 0.0 }; ACROSS]; N + 1],
            y: z(), v: z(), w: vec![1.0; n], o: z(), w02: vec![1.0; n], cross: z(), ik: z(), edge: z(), loss: vec![100.0; n], near: vec![0; n], sharp: z(), own: z(), late: z(), stray: z(), kick: z(), bang: z(), thud: z(), seed: vec![1; n],
            nb: 0, b0: [0; MAX_BANDS + 1], fc: [0.0; MAX_BANDS], real: [0.0; MAX_BANDS], per_hz,
            ramp: std::array::from_fn(|i| 0.5 - 0.5 * (pi * (i as f64 + 0.5) / STEP as f64).cos() as f32), buf: [0.0; STEP], at: STEP, air: vec![0.0; (sr * 0.05) as usize + 2 * STEP], air_at: 0,
            shape: std::array::from_fn(|i| (-0.5 * (i as f64 * p.length / nz as f64 / p.broad).powi(2)).exp() + 1e-9),
            rng, silent: true, hand: 0.0, human: 1.0,
        };
        let (mut total, mut wide, mut soft) = ([0f64; N + 1], [0f64; N + 1], [0f64; N + 1]);
        for (i, &(f, k, cross, x)) in l.iter().enumerate() {
            q.w02[i] = (tau * f).powi(2) as f32; q.w[i] = (tau * f) as f32; q.cross[i] = cross as f32; q.ik[i] = (1.0 / k) as f32;
            q.edge[i] = (p.leak * 2.0 * (p.width + p.length) / (pi * k * area)) as f32;
            q.loss[i] = (p.loss + p.loss_f * f / (1.0 + f / p.loss_top)) as f32;
            let j = ((0.5 + 0.5 * rnd(&mut q.rng)) * nz as f64) as usize + 1; let j = j.min(nz); q.near[i] = j as u8;
            // no two modes lie on the same folds: how strongly bent it is where this one is, and whether it stays on folds that open soon or late
            q.own[i] = (1.0 - 0.5 * p.apart * (1.0 + (0.5 + 0.5 * rnd(&mut q.rng)).max(0.05).ln())) as f32; q.late[i] = (0.5 + 0.5 * rnd(&mut q.rng)) as f32;
            q.sharp[i] = -(0.5 + 0.5 * rnd(&mut q.rng)).max(0.05).ln() as f32;
            let e = x * (-(k * p.size).powi(2)).exp();
            // a patch that starts to move at once: what it gives falls with the cube of the wave number beyond its size
            let e2 = x * (1.0 + (k * p.edge).powi(2)).powf(-1.5); q.bang[i] = e2 as f32; wide[j] += e2;
            // rounded edges: twice as steep
            let e3 = x * (1.0 + (k * p.edge * p.dull).powi(2)).powi(-3); q.thud[i] = e3 as f32; soft[j] += e3; q.kick[i] = e as f32; total[j] += e;
            q.seed[i] = (rnd(&mut q.rng) * 2e9) as i64 as u32 | 1;
        }
        // what a snap at a place gives to the modes at home there; the spread along the sheet is in `strike_plate`
        for i in 0..l.len() { let t = total[q.near[i] as usize]; q.kick[i] = (2.0 * 3.0 * q.kick[i] as f64 / t).sqrt() as f32; let j = q.near[i] as usize; q.bang[i] = (6.0 * q.bang[i] as f64 / wide[j]).sqrt() as f32; q.thud[i] = (6.0 * q.thud[i] as f64 / soft[j]).sqrt() as f32; }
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
        for j in 0..=N { for c in 0..ACROSS { self.facets[j][c] = Facet { side: 0.0, holds: self.barrier(), left: 0.0, due: 0.0, sharp: 0.0 }; } }
    }
    /// One step of the hands: the force on the sheet where they hold it (N).
    fn hands(&mut self, dt: f64) -> f64 {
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
                a.amp = 1.0 + uneven * x; a.speed = 1.0 + 0.6 * uneven * y;
            }
            if a.single && a.phase >= 1.0 { a.single = false; }
        }
        let way = p.reach * a.once * a.work.max(0.0).powf(p.reach_p) * (a.work / 0.05).min(1.0) * a.amp * (std::f64::consts::TAU * a.phase).sin();
        let before = a.out; a.out += (way - a.out) * (dt / 0.02).min(1.0); let speed = (a.out - before) / dt;
        let j = self.drive;
        // done with shaking, they keep hold and slow the sheet down
        let brake = if a.held || a.single { 1.0 } else { 3.0 };
        p.arm_k * (a.out - self.band.u[j]) + p.arm_d * brake * (speed - self.band.v[j])
    }

    /// One step of the band under its weight, its stiffness, the air and the hands. What its folds lose is stored for the snaps.
    fn swing(&mut self, dt: f64) {
        let f = self.hands(dt); let p = self.p; let b = &mut self.band; let dz = self.dz;
        let g = 9.81; let per = self.rs * p.width * dz; // kg between two places
        let n = self.nz; let most = 0.35 * self.rs * dz.powi(4) / (16.0 * dt); // more would need shorter steps
        let mut m = [0f64; N + 1]; let old = b.bend;
        for j in 1..n {
            b.bend[j] = (b.u[j + 1] - 2.0 * b.u[j] + b.u[j - 1]) / (dz * dz);
            let turn = (b.bend[j] - old[j]) / dt; let c = (p.fold * (b.bend[j].abs() + p.rest)).min(most);
            m[j] = p.width * (self.d * b.bend[j] + c * turn);
            // where the facets buckle, the work goes into them instead
            let taken = (b.bend[j] / (p.least * p.yield_at)).powi(2);
            b.store[j] += p.share / (1.0 + taken * taken) * c * turn * turn * p.width * dz * dt;
        }
        b.bend[n] = 0.0;
        let mut a = [0f64; N + 1];
        for j in 1..=n {
            let below = (n - j) as f64 * per + 0.5 * per + p.bar;
            let up = below * g * (b.u[j - 1] - b.u[j]) / dz;
            let down = if j < n { (below - per).max(0.0) * g * (b.u[j + 1] - b.u[j]) / dz } else { 0.0 };
            let stiff = -(m[j - 1] - 2.0 * m[j] + if j < n { m[j + 1] } else { 0.0 }) / dz;
            let air = -0.9 * p.width * dz * b.v[j].abs() * b.v[j] - per * b.v[j] * (p.drag + 6.0 * self.hand);
            let mass = if j < n { per } else { 0.5 * per + p.bar } + if j == self.drive { p.arm_m } else { 0.0 };
            a[j] = (up + down + stiff + air + if j == self.drive { f } else { 0.0 }) / mass;
        }
        for j in 1..=n { b.v[j] += a[j] * dt; b.u[j] += b.v[j] * dt; }
    }

    /// A facet goes over: its ridges give way one after the other, and each pushes the air on one side and pulls it on
    /// the other. The air moved per ridge falls with its length cubed, the time it takes with its length.
    fn tear(&mut self, bend: f64, across: f64, part: f64) {
        let p = self.p; let l = self.air.len();
        // stretched, a facet springs over at a speed that goes with how far it is bent, whatever its size
        // (bent too far the steel gives way instead)
        let bend = bend.abs() / (1.0 + (bend / 4.0).powi(2)).sqrt();
        let whole = p.ridge * (3.0 / bend.max(0.3)).min(4.0);
        // the facet stands out by bend a² / 8, a third of that on average over its area
        let moved = bend * across.powi(4) / 24.0 * part.sqrt();
        let push = p.crack * AIR.0 / std::f64::consts::TAU * moved / (whole * whole) * p.gain * PER_PA;
        let mut at = 0.0;
        for _ in 0..p.ridges as usize {
            at += p.tear / p.ridges * -(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-3).ln();
            let u = 10f64.powf(0.5 * (rnd(&mut self.rng) - 1.0)); let s = (whole * u).max(2.0 / self.sr);
            let a = push * u.powf(p.tilt) * rnd(&mut self.rng).signum();
            let mid = (at + 4.0 * s) * self.sr; let w = 4.0 * s * self.sr;
            for i in (mid - w).ceil() as usize..=((mid + w) as usize).min(l - STEP - 1) {
                let x = (i as f64 - mid) / (s * self.sr); let x = x * x;
                self.air[(self.air_at + i) % l] += a * (1.0 - x) * (-0.5 * x).exp();
            }
        }
    }

    /// One block: the hands and the band move on, folds snap, the energy flows, and the modes ring for `STEP` samples.
    fn block(&mut self) {
        let dt = STEP as f64 / self.sr; let p = self.p;
        let was = self.band.bend; for _ in 0..4 { self.swing(0.25 * dt); }
        // folds that have stored enough snap
        let mut hit = [0f64; N + 1]; let mut any = false;
        let n = self.nz;
        for j in 1..n {
            if self.band.store[j] > self.band.next[j] * p.snap * (self.band.bend[j].powi(2) + p.rest * p.rest) {
                let e = self.band.store[j]; self.band.store[j] = 0.0; any = true;
                self.band.next[j] = (-(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-4).ln()).powf(1.5);
                let r = p.spread / self.dz; let sum: f64 = (1..=n).map(|i| (-((i as f64 - j as f64) / r).powi(2)).exp()).sum();
                for i in 1..=n { hit[i] += e * (-((i as f64 - j as f64) / r).powi(2)).exp() / sum; }
            }
        }
        // facets that buckle, and those that still crackle
        let (mut bangs, mut thuds) = ([0f64; N + 1], [0f64; N + 1]); let across = p.width / ACROSS as f64;
        // about as long as they are wide
        let along = (across / self.dz).round().max(1.0) as usize;
        for j in (1..n).step_by(along) { for c in 0..ACROSS {
            let bend = self.band.bend[j];
            // the more the sheet works, the sooner the folds that hold a facet have moved elsewhere
            if 0.5 + 0.5 * rnd(&mut self.rng) < p.shift * (bend - was[j]).abs() / p.yield_at { self.facets[j][c].holds = self.barrier(); }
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
                // the harder it goes over, the sharper the edges that move
                let sharp = (part * (bend / (p.sharp_at * p.yield_at)).powi(2)).powi(2); let sharp = sharp / (1.0 + sharp);
                self.facets[j][c] = Facet { side: -f.side, holds: self.barrier(), left: f.left + e, due: 0.0, sharp };
                self.tear(bend, across, part);
                // the crease runs on: of the neighbours bent far enough one is pulled along, sometimes two
                let mut next = [(0usize, 0usize); 8]; let mut many = 0;
                for a in [j.wrapping_sub(along), j, j + along] { for b in c.saturating_sub(1)..=(c + 1).min(ACROSS - 1) {
                    if a >= 1 && a < n && (a, b) != (j, c) { let q = self.facets[a][b]; if q.due <= 0.0 && -q.side * self.band.bend[a] > p.chain * q.holds { next[many] = (a, b); many += 1; } }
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
                let sharp = self.facets[j][c].sharp;
                for i in 1..=n { let e = part * (-((i as f64 - j as f64) / r).powi(2)).exp() / sum; bangs[i] += e * sharp; thuds[i] += e * (1.0 - sharp); }
            } else if left <= 1e-12 { self.facets[j][c].left = 0.0; }
        } }
        let [hit, bangs, thuds]: [[f32; N + 1]; 3] = [hit, bangs, thuds].map(|x| x.map(|e| e.sqrt() as f32));
        let c2 = p.curl * p.curl * 200e9 / 7850.0; let mut k2 = [[0f32; N + 1]; 2];
        for (t, stay) in [0.4 * p.stay, 1.6 * p.stay].into_iter().enumerate() {
            let open = (-dt / stay).exp(); let (f, bend) = (&mut self.band.folds[t], &self.band.bend);
            for j in 1..n { f[j] = (f[j] * open).max(bend[j] * bend[j]); }
            for j in 0..=n {
                let (mut sum, mut all) = (0.0, 0.0);
                for i in 1..n { let w = self.shape[i.abs_diff(j)]; sum += w * f[i]; all += w; }
                k2[t][j] = (c2 * (sum / all + p.rest * p.rest)) as f32;
            }
        }
        let (back, far) = ((-30.0 * std::f64::consts::TAU * dt).exp(), p.wander * 3f64.sqrt() / 2147483648.0); let far = (far * (1.0 - back * back).sqrt()) as f32; let back = back as f32;
        let tight = (p.focus * p.focus / c2) as f32;
        // the flow
        let nb = self.nb; let mut e = [0f64; MAX_BANDS];
        for i in 0..nb {
            let r = self.b0[i] * CH..self.b0[i + 1] * CH; let mut s = [0f32; CH];
            for (y, v) in self.y[r.clone()].chunks_exact(CH).zip(self.v[r].chunks_exact(CH)) { for l in 0..CH { s[l] += y[l] * y[l] + v[l] * v[l]; } }
            e[i] = 0.5 * s.iter().map(|&x| x as f64).sum::<f64>();
        }
        let all: f64 = e.iter().sum();
        let still = !self.arm.held && !self.arm.single && self.arm.work < 1e-3 && self.band.v.iter().chain(&self.band.u).all(|x| x.abs() < 2e-4);
        if all < 1e-13 && still && !any {
            self.y.fill(0.0); self.v.fill(0.0); self.buf = [0.0; STEP]; self.at = 0; self.silent = true;
            self.band.u = [0.0; N + 1]; self.band.v = [0.0; N + 1]; self.arm = Arm::default(); self.settle(); self.air.fill(0.0); return;
        }
        let bend = self.band.folds[1][1..n].iter().sum::<f64>() / (n - 1) as f64;
        let (mut lo, mut ga) = ([0f64; MAX_BANDS], [0f64; MAX_BANDS]);
        for i in 0..nb - 1 {
            let (a, b) = (1e3 * e[i] / self.real[i], 1e3 * e[i + 1] / self.real[i + 1]); let (f0, f1) = (self.fc[i], self.fc[i + 1]); // mJ
            let c = p.flow4 * (a * a + a * b + b * b) / 3.0 + p.flow3 * bend * 0.5 * (a + b);
            let w = c * self.per_hz * dt * 0.5 * (f0 + f1) / (f1 - f0) * 1e2;
            let x = 1e-3 * w.min((150.0 * dt).min(0.25) * self.real[i].min(self.real[i + 1])) * (a - b);
            let (from, to) = if x > 0.0 { (i, i + 1) } else { (i + 1, i) };
            if e[from] > 1e-30 { lo[from] += x.abs() / e[from]; ga[to] += x.abs(); }
        }
        // the modes
        let dt1 = 1.0 / self.sr as f32; let (mut qa, mut qb) = ([[0f32; 8]; STEP], [[0f32; 8]; STEP]);
        let limit = (2.4 * self.sr) as f32; let cut = (1.0 / (std::f64::consts::TAU * p.top_hz)) as f32;
        let (hold, area) = (14.0 * self.hand as f32, p.width as f32 * 0.25);
        let (rad, heard) = ((AIR.0 / self.rs) as f32, (AIR.0 / (std::f64::consts::TAU * self.rs).sqrt() * p.gain * PER_PA) as f32);
        for i in 0..nb {
            let give = (1.0 - lo[i].min(0.5)).sqrt() as f32;
            let k = (self.b0[i + 1] - self.b0[i]) * CH;
            let push = ((3.0 * ga[i] / k as f64).sqrt()) as f32 * (1.0 / 2147483648.0);
            for c in self.b0[i]..self.b0[i + 1] {
                let near: &[u8; CH] = self.near[c * CH..(c + 1) * CH].try_into().unwrap();
                let mut kk = [0f32; CH]; let (mut hh, mut bb, mut tt) = ([0f32; CH], [0f32; CH], [0f32; CH]);
                for l in 0..CH { let j = near[l] as usize; let i = c * CH + l; let k = k2[0][j] + (k2[1][j] - k2[0][j]) * self.late[i]; kk[l] = k * (self.own[i] + k * tight * self.sharp[i]) * (1.0 + self.stray[i]).max(0.1); } if any { for l in 0..CH { let j = near[l] as usize; hh[l] = hit[j] * (1.0 / 2147483648.0); bb[l] = bangs[j] * (1.0 / 2147483648.0); tt[l] = thuds[j] * (1.0 / 2147483648.0); } }
                let (w02, cross, ik, edge, loss, kick, bang, thud) = (lanes(&self.w02, c), lanes(&self.cross, c), lanes(&self.ik, c), lanes(&self.edge, c), lanes(&self.loss, c), lanes(&self.kick, c), lanes(&self.bang, c), lanes(&self.thud, c));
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
                    let x = k0 * area; let x = x * x;
                    let sig = (t + (1.0 - t) * edge[l] * r).min(1.0) * x / (1.0 + x);
                    let g = (loss[l] + hold + rad * sig) * dt1 * STEP as f32; let g = give / (1.0 + g + 0.5 * g * g);
                    let pu = push + (kick[l] * hh[l] + bang[l] * bb[l] + thud[l] * tt[l]) * std::f32::consts::FRAC_1_SQRT_2;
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
            let l = self.air.len(); let air = std::mem::take(&mut self.air[(self.air_at + t) % l]);
            self.buf[t] = (a * (1.0 - r) + b * r) as f64 + air;
        }
        self.air_at = (self.air_at + STEP) % self.air.len();
        self.at = 0;
    }
    /// energy of the plate's modes (J) and the band's root mean square bend (1/m), for the measurements
    pub fn state(&self) -> (f64, f64, f64) {
        (0.5 * self.y.iter().chain(&self.v).map(|&x| (x * x) as f64).sum::<f64>(), (self.band.bend.iter().map(|b| b * b).sum::<f64>() / self.nz as f64).sqrt(), self.band.u[self.drive])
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
        self.y.fill(0.0); self.v.fill(0.0); self.buf = [0.0; STEP]; self.at = STEP; self.silent = true; self.hand = 0.0; self.arm = Arm::default(); self.settle(); self.air.fill(0.0);
        self.band = Band { u: [0.0; N + 1], v: [0.0; N + 1], bend: [0.0; N + 1], store: [0.0; N + 1], next: [1.0; N + 1], folds: [[0.0; N + 1]; 2] };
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
        self.arm = Arm { once: if single { self.p.once } else { 1.0 }, want: level, work: self.arm.work.max(if single { 1.0 } else { self.p.start } * level), phase: 0.0, amp: 1.0, speed: self.p.jerk, out: self.arm.out, ..Arm::default() };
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
    /// about 2 to 6 kHz: two differences in a row, and two averages over 4 samples, which leave out the single bangs' highest part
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
            assert!(l.windows(2).all(|w| w[1].0 > w[0].0 + 2.0), "{size} {l:?}"); assert!(l[3].1 > l[0].1 + 6.0, "{size} {l:?}");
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
    /// facets buckle over with a bang, at no regular times, and louder the harder it is shaken (docs/THUNDER_SHEET.md §5)
    #[test]
    fn it_crackles_at_no_regular_times() {
        let bangs = |size: u8, level: f64| {
            let mut t = Thunder::new(size, SR); shake(&mut t, level); run(&mut t, 1.0); let mut y = run(&mut t, 12.0);
            for _ in 0..6 { y = y.windows(2).map(|w| w[1] - w[0]).collect(); } // the highs
            let l: Vec<f64> = y.chunks(96).map(db).collect(); let top = l.iter().fold(-200f64, |m, x| m.max(*x)); let mut at: Vec<usize> = vec![];
            for i in 10..l.len() - 4 {
                let (before, after) = (l[i - 10..i - 1].iter().sum::<f64>() / 9.0, l[i..i + 4].iter().sum::<f64>() / 4.0);
                if after > before + 9.0 && after > top - 35.0 && at.last().is_none_or(|a| i > a + 15) { at.push(i); }
            }
            (at, top)
        };
        for size in 0..2 {
            let ((_, soft), (hard, loud)) = (bangs(size, 0.2), bangs(size, 0.8));
            assert!(hard.len() >= 12 && loud > soft + 15.0, "{size}: {} {soft} {loud}", hard.len());
            let gap: Vec<f64> = hard.windows(2).map(|w| (w[1] - w[0]) as f64).collect(); let mean = gap.iter().sum::<f64>() / gap.len() as f64;
            let spread = (gap.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gap.len() as f64).sqrt() / mean; assert!(spread > 0.3, "{size}: {spread}");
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
        for size in 0..2 {
            // single bangs weigh much and fall otherwise at every rate: the mean of six sheets
            let l = |sr: f64| (20..26).map(|seed| { let mut t = Thunder::with(sr, params(size), seed); shake(&mut t, 0.8); let x: Vec<f64> = (0..(6.0 * sr) as usize).map(|_| t.tick()).collect(); db(&x[sr as usize..]) }).sum::<f64>() / 6.0; let a = l(48000.0);
            for sr in [44100.0, 96000.0] { let b = l(sr); assert!((a - b).abs() < 3.0, "{size} {sr}: {a} {b}"); }
        }
    }
}
