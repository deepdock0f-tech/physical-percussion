//! Thunder sheet: a physical model. docs/THUNDER_SHEET.md has the reasoning, the sources and the class of every value.
//!
//! - The player's hands push and pull the sheet through arms that give way (`Arm`); velocity and CC11 set how hard they work, not
//!   how loud it is. The whole sheet follows as a hanging, slightly stiff band (`Band`): waves run along it.
//! - Where it bends fast, folds form and snap over. Each snap takes the energy which the bending lost there, and shakes the plate.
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
    /// the sharp points of the folds: how strongly a snap shakes the waves shorter than the fold, against the long ones (power),
    /// where it is strongly bent; a gently bent sheet has no such points
    pub crack: f64,
    /// bend that is always there (1/m); share of the full stiffening by a bend that a sheet with free edges gets
    pub rest: f64, pub curl: f64,
    /// how much a strong bend gathers in narrow folds: the bend there against the smooth one, per 1/m
    pub focus: f64,
    /// how long a fold stays when the band swings back through flat (s): it wanders over the sheet before it opens
    pub stay: f64,
    /// how much the folds wander under a mode meanwhile (share of the bend, standard deviation; within about 1/30 s)
    pub wander: f64,
    /// strength of the four-wave coupling, and of the three-wave coupling that a bend adds
    pub flow4: f64, pub flow3: f64,
    /// loss in the steel and its edges: 1/s at 0 Hz, and per Hz (amplitude)
    pub loss: f64, pub loss_f: f64,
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
        reach: 0.266, reach_p: 0.8, rate: 2.2, rate_up: 1.2,
        arm_k: 545.0, arm_d: 40.0, arm_m: 3.0, rise: 0.25, fall: 0.15, uneven: 0.269, start: 0.75, jerk: 1.4, once: 1.6,
        fold: 0.045, share: 0.078, snap: 1.3e-4, size: 0.029, spread: 0.309, crack: 3e-4, rest: 0.277, curl: 0.874, focus: 1.11, stay: 0.293, wander: 0.15,
        flow4: 1.5e9, flow3: 58.0, loss: 1.07, loss_f: 5.7e-3, drag: 0.988, leak: 2.85, top_hz: 6040.0, gain: 1.0,
    };
    if size == 0 { large } else {
        Params { width: 0.6, length: 1.4, thick: 0.45e-3, bar: 0.0, grip: 0.275, reach: 0.069, rate: 3.0, rate_up: 1.6, arm_k: 386.0, arm_m: 1.5, ..large }
    }
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

/// The player: the hands' wanted way, one shake after the other.
#[derive(Clone, Copy, Default)]
struct Arm { work: f64, want: f64, held: bool, single: bool, phase: f64, amp: f64, speed: f64, out: f64 }

/// The sheet as a hanging band: way sideways and speed at N + 1 places from the top down.
#[derive(Clone, Copy)]
struct Band { u: [f64; N + 1], v: [f64; N + 1], bend: [f64; N + 1], store: [f64; N + 1], next: [f64; N + 1], folds: [[f64; N + 1]; 2] }

pub struct Thunder {
    p: Params, sr: f64, n: usize, nz: usize,
    dz: f64, rs: f64, d: f64, drive: usize,
    arm: Arm, band: Band,
    // the modes: ω × displacement and velocity (unit modal mass), at the start of the next block
    y: Vec<f32>, v: Vec<f32>,
    w: Vec<f32>, o: Vec<f32>, // pitch (rad/s) and loudness as they are now
    w02: Vec<f32>, cross: Vec<f32>, ik: Vec<f32>, edge: Vec<f32>, loss: Vec<f32>, near: Vec<u8>, sharp: Vec<f32>, own: Vec<f32>, late: Vec<f32>, stray: Vec<f32>, kick: Vec<f32>, snap: Vec<f32>, seed: Vec<u32>,
    nb: usize, b0: [usize; MAX_BANDS + 1], fc: [f64; MAX_BANDS], real: [f64; MAX_BANDS], per_hz: f64,
    ramp: [f32; STEP], buf: [f64; STEP], at: usize,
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
        let fmax = (0.44 * sr).min(11000.0);
        let kmax = (tau * fmax / cb).sqrt();
        // every mode up to `full` Hz; above, one in `x` stands for its neighbours, with their energy
        let full = 260.0; let area = p.width * p.length; let per_hz = area / (2.0 * cb);
        let spare = 1300.0; let per_ln = spare / (fmax / full).ln();
        let mut l: Vec<(f64, f64, f64, f64)> = vec![]; // f, k, cross, stands for
        for m in 0..=(kmax * p.width / pi) as usize { for n in 0..=(kmax * p.length / pi) as usize {
            if m == 0 && n < 4 { continue; } // the band's own motion
            if m + n < 2 { continue; }
            let (kx, kz) = (pi * m as f64 / p.width, pi * n as f64 / p.length); let k2 = kx * kx + kz * kz; let f = cb * k2 / tau;
            if f > fmax { continue; }
            let x = (per_hz * f / per_ln).max(1.0); if f > full && (0.5 + 0.5 * rnd(&mut rng)) * x > 1.0 { continue; }
            let x = if f > full { x } else { 1.0 };
            // hammer marks and dents: no pitch is exact
            l.push((f * (1.0 + 0.01 * rnd(&mut rng)), k2.sqrt(), (kx * kx / k2).powi(2), x));
        } }
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = l.len().div_ceil(CH) * CH; let z = || vec![0f32; n];
        let nz = ((p.length / 0.12).round() as usize).clamp(4, N);
        let mut q = Thunder {
            p, sr, n, nz, dz: p.length / nz as f64, rs, d, drive: ((p.grip * nz as f64).round() as usize).clamp(1, nz),
            arm: Arm::default(), band: Band { u: [0.0; N + 1], v: [0.0; N + 1], bend: [0.0; N + 1], store: [0.0; N + 1], next: [1.0; N + 1], folds: [[0.0; N + 1]; 2] },
            y: z(), v: z(), w: vec![1.0; n], o: z(), w02: vec![1.0; n], cross: z(), ik: z(), edge: z(), loss: vec![100.0; n], near: vec![0; n], sharp: z(), own: z(), late: z(), stray: z(), kick: z(), snap: z(), seed: vec![1; n],
            nb: 0, b0: [0; MAX_BANDS + 1], fc: [0.0; MAX_BANDS], real: [0.0; MAX_BANDS], per_hz,
            ramp: std::array::from_fn(|i| 0.5 - 0.5 * (pi * (i as f64 + 0.5) / STEP as f64).cos() as f32), buf: [0.0; STEP], at: STEP,
            rng, silent: true, hand: 0.0, human: 1.0,
        };
        let mut total = [0f64; N + 1];
        for (i, &(f, k, cross, x)) in l.iter().enumerate() {
            q.w02[i] = (tau * f).powi(2) as f32; q.w[i] = (tau * f) as f32; q.cross[i] = cross as f32; q.ik[i] = (1.0 / k) as f32;
            q.edge[i] = (p.leak * 2.0 * (p.width + p.length) / (pi * k * area)) as f32;
            q.loss[i] = (p.loss + p.loss_f * f) as f32;
            let j = ((0.5 + 0.5 * rnd(&mut q.rng)) * nz as f64) as usize + 1; let j = j.min(nz); q.near[i] = j as u8;
            // no two modes lie on the same folds: how strongly bent it is where this one is, and whether it stays on folds that open soon or late
            q.own[i] = (0.5 * (1.0 - (0.5 + 0.5 * rnd(&mut q.rng)).max(0.05).ln())) as f32; q.late[i] = (0.5 + 0.5 * rnd(&mut q.rng)) as f32;
            q.sharp[i] = -(0.5 + 0.5 * rnd(&mut q.rng)).max(0.05).ln() as f32;
            let e = x * (-(k * p.size).powi(2)).exp(); q.snap[i] = (x * p.crack) as f32; q.kick[i] = e as f32; total[j] += e;
            q.seed[i] = (rnd(&mut q.rng) * 2e9) as i64 as u32 | 1;
        }
        // what a snap at a place gives to the modes at home there; the spread along the sheet is in `strike_plate`
        for i in 0..l.len() { let t = total[q.near[i] as usize]; for x in [&mut q.kick[i], &mut q.snap[i]] { *x = (2.0 * 3.0 * *x as f64 / t).sqrt() as f32; } } // uniform numbers: variance 1/3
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

    /// One step of the hands: the force on the sheet where they hold it (N).
    fn hands(&mut self, dt: f64) -> f64 {
        let p = &self.p; let a = &mut self.arm; let uneven = p.uneven * self.human;
        let want = if a.held || a.single { a.want } else { 0.0 };
        a.work += (want - a.work) * dt / if want > a.work { p.rise } else { p.fall };
        if a.held || a.single {
            let rate = (p.rate + p.rate_up * a.work) * a.speed;
            let before = a.phase; a.phase += rate * dt;
            if (before * 2.0).floor() != (a.phase * 2.0).floor() {
                // a new half shake: never quite like the last one
                let (x, y) = (rnd(&mut self.rng), rnd(&mut self.rng));
                a.amp = 1.0 + uneven * x; a.speed = 1.0 + 0.6 * uneven * y;
            }
            if a.single && a.phase >= 1.0 { a.single = false; }
        }
        let way = if a.held || a.single { p.reach * if a.single { p.once } else { 1.0 } * a.work.max(0.0).powf(p.reach_p) * a.amp * (std::f64::consts::TAU * a.phase).sin() } else { 0.0 };
        let before = a.out; a.out += (way - a.out) * (dt / 0.02).min(1.0); let speed = (a.out - before) / dt;
        let j = self.drive;
        p.arm_k * (a.out - self.band.u[j]) + p.arm_d * (speed - self.band.v[j])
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
            b.store[j] += p.share * c * turn * turn * p.width * dz * dt;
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

    /// One block: the hands and the band move on, folds snap, the energy flows, and the modes ring for `STEP` samples.
    fn block(&mut self) {
        let dt = STEP as f64 / self.sr; let p = self.p;
        for _ in 0..4 { self.swing(0.25 * dt); }
        // folds that have stored enough snap
        let (mut hit, mut points) = ([0f64; N + 1], [0f64; N + 1]); let mut any = false;
        let n = self.nz;
        for j in 1..n {
            if self.band.store[j] > self.band.next[j] * p.snap * (self.band.bend[j].powi(2) + p.rest * p.rest) {
                let e = self.band.store[j]; self.band.store[j] = 0.0; any = true;
                self.band.next[j] = (-(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-4).ln()).powf(1.5);
                let r = p.spread / self.dz; let sum: f64 = (1..=n).map(|i| (-((i as f64 - j as f64) / r).powi(2)).exp()).sum();
                let sharp = (p.focus * self.band.bend[j]).powi(4); let sharp = sharp / (1.0 + sharp);
                for i in 1..=n { let e = e * (-((i as f64 - j as f64) / r).powi(2)).exp() / sum; hit[i] += e; points[i] += e * sharp; }
            }
        }
        let [hit, points]: [[f32; N + 1]; 2] = [hit, points].map(|x| x.map(|e| e.sqrt() as f32));
        let c2 = p.curl * p.curl * 200e9 / 7850.0; let mut k2 = [[0f32; N + 1]; 2];
        for (t, stay) in [0.4 * p.stay, 1.6 * p.stay].into_iter().enumerate() {
            let open = (-dt / stay).exp(); let (f, bend) = (&mut self.band.folds[t], &self.band.bend);
            for j in 1..n { f[j] = (f[j] * open).max(bend[j] * bend[j]); }
            for j in 0..=N { let i = j.clamp(1, n - 1); k2[t][j] = (c2 * (0.25 * f[i - 1] + 0.5 * f[i] + 0.25 * f[i + 1] + p.rest * p.rest)) as f32; }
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
            self.band.u = [0.0; N + 1]; self.band.v = [0.0; N + 1]; self.arm = Arm::default(); return;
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
        let limit = (1.5 * self.sr) as f32; let cut = (1.0 / (std::f64::consts::TAU * p.top_hz)) as f32;
        let (hold, area) = (14.0 * self.hand as f32, p.width as f32 * 0.25);
        let (rad, heard) = ((AIR.0 / self.rs) as f32, (AIR.0 / (std::f64::consts::TAU * self.rs).sqrt() * p.gain * PER_PA) as f32);
        for i in 0..nb {
            let give = (1.0 - lo[i].min(0.5)).sqrt() as f32;
            let k = (self.b0[i + 1] - self.b0[i]) * CH;
            let push = ((3.0 * ga[i] / k as f64).sqrt()) as f32 * (1.0 / 2147483648.0);
            for c in self.b0[i]..self.b0[i + 1] {
                let near: &[u8; CH] = self.near[c * CH..(c + 1) * CH].try_into().unwrap();
                let mut kk = [0f32; CH]; let (mut hh, mut pp) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH { let j = near[l] as usize; let i = c * CH + l; let k = k2[0][j] + (k2[1][j] - k2[0][j]) * self.late[i]; kk[l] = k * (self.own[i] + k * tight * self.sharp[i]) * (1.0 + self.stray[i]).max(0.1); } if any { for l in 0..CH { let j = near[l] as usize; hh[l] = hit[j] * (1.0 / 2147483648.0); pp[l] = points[j] * (1.0 / 2147483648.0); } }
                let (w02, cross, ik, edge, loss, kick, snap) = (lanes(&self.w02, c), lanes(&self.cross, c), lanes(&self.ik, c), lanes(&self.edge, c), lanes(&self.loss, c), lanes(&self.kick, c), lanes(&self.snap, c));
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
                    let pu = push + (kick[l] * hh[l] + snap[l] * pp[l]) * std::f32::consts::FRAC_1_SQRT_2;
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
        }
        self.at = 0;
    }
    /// energy of the plate's modes (J) and the band's root mean square bend (1/m), for the measurements
    pub fn state(&self) -> (f64, f64, f64) {
        (0.5 * self.y.iter().chain(&self.v).map(|&x| (x * x) as f64).sum::<f64>(), (self.band.bend.iter().map(|b| b * b).sum::<f64>() / self.nz as f64).sqrt(), self.band.u[self.drive])
    }
    pub fn modes(&self) -> usize { self.n }
}

/// cos and sin up to about 1.6 (11 kHz at 44.1 kHz)
#[inline(always)]
fn turn(t: f32) -> (f32, f32) {
    let x = t * t;
    (1.0 - x * (0.5 - x * (1.0 / 24.0 - x * (1.0 / 720.0 - x * (1.0 / 40320.0 - x / 3628800.0)))),
     t * (1.0 - x * (1.0 / 6.0 - x * (1.0 / 120.0 - x * (1.0 / 5040.0 - x / 362880.0)))))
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
        self.y.fill(0.0); self.v.fill(0.0); self.buf = [0.0; STEP]; self.at = STEP; self.silent = true; self.hand = 0.0; self.arm = Arm::default();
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
        self.arm = Arm { want: level, work: self.arm.work.max(if single { 1.0 } else { self.p.start } * level), phase: 0.0, amp: 1.0, speed: self.p.jerk, out: self.arm.out, ..Arm::default() };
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
    /// what is left above about 2 kHz (four differences in a row)
    fn high(x: &[f64]) -> f64 { let mut y = x.to_vec(); for _ in 0..4 { y = y.windows(2).map(|w| w[1] - w[0]).collect(); } db(&y) }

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
            let l: Vec<(f64, f64)> = [0.15, 0.4, 0.7, 1.0].iter().map(|&v| { let mut t = Thunder::new(size, SR); shake(&mut t, v); run(&mut t, 1.0); let x = run(&mut t, 2.0); (db(&x), high(&x) - db(&x)) }).collect();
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
            assert!(high(&x[2400..7200]) - db(&x[2400..7200]) < high(&x[48000..]) - later - 3.0, "{size}");
        }
    }
    /// a jump of CC11 is a change of the arms' work, not of the level
    #[test]
    fn a_jump_of_the_strength_is_followed_smoothly() {
        for size in 0..2 {
            let mut t = Thunder::new(size, SR); shake(&mut t, 0.25); run(&mut t, 2.0); let before = db(&run(&mut t, 0.5));
            shake(&mut t, 1.0); let x = run(&mut t, 2.0); let (at_once, later) = (db(&x[..1440]), db(&x[48000..]));
            assert!(later > before + 10.0, "{size}: {before} {later}"); assert!(at_once < later - 6.0, "{size}: {before} {at_once} {later}");
            shake(&mut t, 0.25); let x = run(&mut t, 3.0); assert!(db(&x[96000..]) < later - 8.0);
        }
    }
    #[test]
    fn released_it_rings_out_and_a_hand_stops_it() {
        for size in 0..2 {
            let mut left = vec![];
            for hand in [false, true] {
                let mut t = Thunder::new(size, SR); shake(&mut t, 0.8); let loud = db(&run(&mut t, 2.0)); t.hold(None); if hand { t.damp(); }
                left.push(db(&run(&mut t, 0.7)[24000..]) - loud);
                let mut n = 0; while !t.is_silent() { t.tick(); n += 1; assert!(n < (40.0 * SR) as usize, "never silent"); }
            }
            assert!(left[0] < -5.0 && left[1] < left[0] - 8.0, "{size} {left:?}");
        }
    }
    #[test]
    fn a_single_shake_is_over_by_itself() {
        for size in 0..2 { let mut t = Thunder::new(size, SR); hit(&mut t, 0.8); let x = run(&mut t, 4.0); assert!(db(&x[..24000]) > db(&x[144000..]) + 25.0, "{size}"); }
    }
    #[test]
    fn the_sample_rate_changes_little() {
        for size in 0..2 {
            let l = |sr: f64| { let mut t = Thunder::new(size, sr); shake(&mut t, 0.8); let x: Vec<f64> = (0..(5.0 * sr) as usize).map(|_| t.tick()).collect(); db(&x[sr as usize..]) }; let a = l(48000.0);
            for sr in [44100.0, 96000.0] { let b = l(sr); assert!((a - b).abs() < 3.0, "{size} {sr}: {a} {b}"); }
        }
    }
}
