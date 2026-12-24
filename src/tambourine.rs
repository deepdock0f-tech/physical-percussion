//! Tambourine: a physical model. docs/TAMBOURINE.md has the reasoning, the sources and the class of every value.
//!
//! - A calf head on a light wooden shell held in one hand, and pairs of thin brass discs (jingles) loose on pins in the shell's slots.
//!   The vibrations of a disc and of the head are worked out beforehand (`tambourine_table`, from analysis/tamb_modes.py).
//! - The keys move the hand that holds the shell (shake) or press on the head (fingertips, fist, thumb). What the head and the hand do moves the
//!   shell; the discs fly, tilt and clap in their slots by themselves, and every blow rings the discs that meet, at the place where they meet.
//!   Nothing else makes the density, the delay or the dying away of the jingling.
//!
//! `new` allocates; everything else does not.

use crate::keymap::Art;
use crate::model::{Hold, Model, Stroke};
use crate::sleigh::Path;
use crate::tambourine_table::{Head, HEADS, JINGLE, JINGLE_MASS, JINGLE_R, MODES, SEAT};

/// most pairs of jingles any size has
const MAX_PAIRS: usize = 18;
const LANES: usize = MODES.next_multiple_of(8);
/// samples between two looks at the jingles (at 48 kHz)
const STEP: usize = 3;
const G: f64 = 9.81;
/// blow speeds of the contact table (m/s, a factor of 2 apart)
const SPEEDS: usize = 8;
const SPEED0: f64 = 0.01;

/// What the sizes differ in: pairs of jingles, rows, radius of the pins' circle (m), weight of shell and head (kg), pitch of the jingles against the table's,
/// pitch of the head's lowest mode against the table's.
struct Body { pairs: usize, rows: usize, radius: f64, mass: f64, pitch: f64, low: f64 }
const BODIES: [Body; 3] = [
    Body { pairs: 18, rows: 2, radius: 0.127, mass: 0.30, pitch: 1.0, low: 1.05 },
    Body { pairs: 9, rows: 1, radius: 0.127, mass: 0.27, pitch: 1.0, low: 1.055 },
    Body { pairs: 12, rows: 1, radius: 0.152, mass: 0.36, pitch: 0.965, low: 1.095 },
];

/// Values that do not come from the shape of the instrument.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D: how far a pair of jingles can move along its pin (m); the second row's or every other slot is shallower by the share `slots`
    pub play: f64, pub slots: f64,
    /// share of the speed given back: jingle on jingle, jingle on wood
    pub back: f64, pub back_wood: f64,
    /// D: loss of a jingle's own movement (1/s): air pressed out between the pair, friction on the pin
    pub drag: f64,
    /// D: the jingles' push on the shell against the computed one (their blows sideways on the pins are not computed)
    pub react: f64,
    /// contact time of a blow at 1 m/s (s), metal on metal and metal on wood
    pub touch: f64, pub touch_wood: f64,
    /// loss of the jingles' ringing (1/s, amplitude), more of it per kHz, and while a jingle lies on another or on the wood
    pub loss: f64, pub loss_khz: f64, pub lying: f64,
    /// the two jingles of a pair are not alike: their pitch, ± this share; and the spread from one to the next
    pub apart: f64, pub spread: f64,
    /// the air between the pair: pitch (Hz), loss (1/s), level
    pub air: f64, pub air_loss: f64, pub air_level: f64,
    /// level of the jingles against the computed one (dB), and of each of their modes
    pub jingles: f64, pub level: [f64; MODES],
    /// level of the head against the computed one (dB); loss of its ringing: 1/s, and per rad/s
    pub head: f64, pub head_loss: f64, pub head_damp: f64,
    /// the hand that holds the shell: spring (1/s), damping (share of critical), its part of the moving mass (kg)
    pub hold: f64, pub hold_damp: f64, pub hand: f64,
    /// angle between the head and the floor when struck (degrees)
    pub lean: f64,
    /// speed of the fingertips at the highest velocity (m/s), exponent; their weight comes from the beater
    pub speed: f64, pub soft: f64,
    /// shake: angle to each side (rad) and way (m) at the highest velocity, exponent; how much one turn differs from the next
    pub shake: f64, pub push: f64, pub nod: f64, pub soft_shake: f64, pub uneven: f64,
    /// D: the shell is not one with the hand: it jerks against it at each turn (N at the highest velocity, s)
    pub grip: f64, pub grip_t: f64,
    /// thumb roll: bounces a second, their unevenness (share), force at the highest velocity (N), time of one (s), share of the force that
    /// the rubbing gives the shell directly (not by way of the head), exponent
    pub thumb: f64, pub thumb_uneven: f64, pub thumb_force: f64, pub thumb_t: f64, pub thumb_rub: f64, pub soft_thumb: f64,
    /// the palm on the head: loss (1/s) of a mode that moves fully under it, more loss of the held shell
    pub palm: f64, pub palm_hold: f64,
    /// output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { play: 0.0042, slots: 0.54, back: 0.70, back_wood: 0.63, drag: 2.0, react: 3.2, touch: 4.5e-5, touch_wood: 1.24e-4, loss: 8.5, loss_khz: 0.54, lying: 5.5, apart: 0.022, spread: 0.009,
            air: 4200.0, air_loss: 2500.0, air_level: 1.0, jingles: 0.0, level: LEVEL, head: -4.5, head_loss: 8.6, head_damp: 0.0028, hold: 77.0, hold_damp: 0.31, hand: 0.163, lean: 45.0, speed: 6.0, soft: 1.2,
            shake: 0.128, push: 0.0108, nod: 0.96, soft_shake: 1.0, uneven: 0.12, grip: 19.0, grip_t: 0.0021, thumb: 43.0, thumb_uneven: 0.09, thumb_force: 18.0, thumb_t: 0.0064, thumb_rub: 0.87, soft_thumb: 1.0, palm: 112.0, palm_hold: 58.0, gain: 0.0141 }
    }
}

/// One jingle: height of its middle along the pin, two tilts (against the shell's direction round the rim, and outward), their speeds, in the room.
#[derive(Clone, Copy, Default)]
struct Disc { z: f64, a: f64, b: f64, vz: f64, va: f64, vb: f64, lies: f64 }

/// A pair: where it sits on the rim, its free way along the pin.
#[derive(Clone, Copy, Default)]
struct Pair { cos: f64, sin: f64, play: f64, lower: Disc, upper: Disc }

/// What presses on the head: place and speed (m, m/s, into the head), weight, stiffness (N/m^1.5), damping, time left
#[derive(Clone, Copy, Default)]
struct Finger { x: f64, v: f64, m: f64, k: f64, lambda: f64, on: bool }

/// C: levels of the jingle's modes against the computed ones (dB), from the shake's lines in the two 10" recordings; above 16 kHz the recordings say
/// nothing (they were stored with loss) and the level of the lines below is kept
const LEVEL: [f64; MODES] = [-22.0, -21.0, -9.5, -15.5, -15.5, -14.5, -14.5, -31.0, -31.0, -31.0, -31.0, -31.0, -31.0];
/// C: the lowest mode (the dish going flat and back) depends on the dish's depth more than the others: computed 3.27 kHz, measured 2.8 kHz
const LOW_LINE: f64 = 0.855;

pub struct Tambourine {
    p: Params, body: &'static Body, head: &'static [Head], radius: f64, sr: f64, dt: f64,
    /// the hand's own movement: turn about the axis through the grip, way along the drum's axis
    turn: Path, other: Path, way: Path, side: f64,
    /// the shell on the hand: way and two tilts (per metre of the rim), their speeds, force gathered since the last look
    sh: [f64; 3], shv: [f64; 3], force: [f64; 3], heavy: [f64; 3], under_head: [f64; 2], lean: f64, palm: f64,
    // the head's modes: speed and place x frequency
    hq: Vec<f64>, hv: Vec<f64>, hc: Vec<f64>, hs: Vec<f64>, hg: Vec<f64>, hp: Vec<f64>, hw: Vec<f64>, under: Vec<f64>, head_on: bool,
    finger: Finger, stuck: f64,
    thumb: Option<f64>, to_thumb: f64, thumb_at: f64, press: f64, press_t: f64, press_f: f64,
    /// the shell jerks in the hand at each turn of the shake: time left (s), force (N)
    jerk: f64, jerk_f: f64,
    pairs: [Pair; MAX_PAIRS],
    re: [[f32; LANES]; 2 * MAX_PAIRS], im: [[f32; LANES]; 2 * MAX_PAIRS], cs: [[f32; LANES]; 2 * MAX_PAIRS], sn: [[f32; LANES]; 2 * MAX_PAIRS], out: [[f32; LANES]; 2 * MAX_PAIRS], at: [[f32; LANES]; 2 * MAX_PAIRS],
    edge: [f32; LANES], seat: [f32; LANES], hit: [[f32; LANES]; SPEEDS], hit_wood: [[f32; LANES]; SPEEDS], nod: [f32; LANES],
    awake: [bool; 2 * MAX_PAIRS],
    ar: f32, ai: f32, ac: f32, asn: f32, air: f32,
    /// what the blows since the last look press out from between the pairs, and its share for each sample until the next
    squeeze: f32, flow: f32,
    /// the largest output since the last look whether anything sounds
    loudest: f64,
    silent: bool, step: usize, n: usize, count: u32, still: u32, rng: u64,
    /// blows so far (tests, measurements)
    pub blows: u64,
}

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
/// about normal, standard deviation 1, never beyond 3
fn around(r: &mut u64) -> f64 { rnd(r) + rnd(r) + rnd(r) }
/// spectrum of a half-sine blow of length t (1 at 0 Hz)
fn blow(f: f64, t: f64) -> f64 { let x = 2.0 * f * t; if (x - 1.0).abs() < 1e-3 { std::f64::consts::FRAC_PI_4 } else { ((std::f64::consts::FRAC_PI_2 * x).cos() / (1.0 - x * x)).abs() } }

impl Tambourine {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        let i = (size as usize).min(BODIES.len() - 1); let body = &BODIES[i]; let (radius, head) = (HEADS[i].0, HEADS[i].1);
        let mut r = 0x7A3B_0E11_5C4D_9D21u64 + i as u64; let step = ((STEP as f64 * sr / 48000.0).round() as usize).max(1);
        let z = [[0f32; LANES]; 2 * MAX_PAIRS]; let (mut cs, mut sn, mut out, mut at) = (z, z, z, z);
        for d in 0..2 * body.pairs {
            // C: the jingles of a pair are not alike (the recording's lines come in twos), nor are the pairs
            let all = body.pitch * (1.0 + p.apart * if d & 1 == 0 { -1.0 } else { 1.0 } + p.spread * around(&mut r));
            for (k, m) in JINGLE.iter().enumerate() {
                let f = m.f as f64 * if k == 0 { LOW_LINE } else { 1.0 } * all * (1.0 + 0.004 * around(&mut r)); at[d][k] = (rnd(&mut r) * std::f64::consts::PI) as f32; if f > 0.46 * sr { continue; }
                let g = p.loss + p.loss_khz * f / 1000.0 + m.g as f64; let (s, c) = (std::f64::consts::TAU * f / sr).sin_cos(); let q = (-g / sr).exp();
                cs[d][k] = (q * c) as f32; sn[d][k] = (q * s) as f32;
                // one of the two patterns cos and sin stands for both
                out[d][k] = (p.gain * m.p as f64 * 10f64.powf((p.jingles + p.level[k]) / 20.0) * if m.n > 0 { std::f64::consts::SQRT_2 } else { 1.0 }) as f32;
            }
        }
        let table = |t: f64| -> [[f32; LANES]; SPEEDS] { std::array::from_fn(|s| { let t = t * (SPEED0 * 2f64.powi(s as i32)).powf(-0.2); std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| blow(m.f as f64 * body.pitch, t) as f32)) }) };
        let n = body.pairs / body.rows; let gap = 0.68;
        let pairs = std::array::from_fn(|j| {
            // the hand holds the shell where there is no jingle (angle 0)
            let a = gap + (std::f64::consts::TAU - 2.0 * gap) * (j % n) as f64 / (n - 1) as f64; let deep = (j % n + j / n) % 2 == 0;
            Pair { cos: a.cos(), sin: a.sin(), play: p.play * if deep { 1.0 } else { 1.0 - p.slots }, ..Default::default() }
        });
        let nm = head.len(); let mut t = Tambourine {
            p, body, head, radius, sr, dt: step as f64 / sr, turn: Path::default(), other: Path::default(), way: Path::default(), side: 1.0, sh: [0.0; 3], shv: [0.0; 3], force: [0.0; 3], heavy: [1.0; 3], under_head: [0.0; 2], lean: 1.0, palm: 0.0,
            hq: vec![0.0; nm], hv: vec![0.0; nm], hc: vec![0.0; nm], hs: vec![0.0; nm], hg: vec![1.0; nm], hp: vec![0.0; nm], hw: vec![0.0; nm], under: vec![0.0; nm], head_on: false,
            finger: Finger::default(), stuck: 0.0, thumb: None, to_thumb: 0.0, thumb_at: 0.0, press: 0.0, press_t: 1.0, press_f: 0.0, jerk: 0.0, jerk_f: 0.0,
            pairs, re: z, im: z, cs, sn, out, at, edge: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| m.edge)), seat: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| m.seat)),
            hit: table(p.touch), hit_wood: table(p.touch_wood), nod: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| m.n as f32)),
            awake: [false; 2 * MAX_PAIRS], ar: 0.0, ai: 0.0, ac: 0.0, asn: 0.0, air: 0.0, squeeze: 0.0, flow: 0.0, loudest: 0.0, silent: true, step, n: 0, count: 0, still: 0, rng: r, blows: 0 };
        for (k, h) in head.iter().enumerate() {
            let f = h.f as f64 * if h.m == 0 && h.k as f64 * radius < 3.0 { body.low } else { 1.0 };
            t.hp[k] = p.gain * h.p as f64 * 10f64.powf(p.head / 20.0); (t.hs[k], t.hc[k]) = (std::f64::consts::TAU * f / sr).sin_cos();
            // mean of the squared movement under a palm (radius 45 mm) on the middle
            let q = h.k as f64 * 0.045; t.under[k] = if h.m == 0 { crate::bessel::jn(0, q).powi(2) + crate::bessel::jn(1, q).powi(2) } else { (crate::bessel::jn(h.m as usize, q).powi(2)).min(1.0) };
        }
        let (s, c) = (std::f64::consts::TAU * p.air * body.pitch / sr).sin_cos(); let q = (-p.air_loss / sr).exp(); t.ac = (q * c) as f32; t.asn = (q * s) as f32;
        // the pair's edge sends out what is squeezed from between the jingles: a source of flow, area x speed
        t.air = (p.gain * p.air_level * 1.2 * std::f64::consts::PI * JINGLE_R.powi(2) * std::f64::consts::TAU * p.air / (2.0 * std::f64::consts::TAU)) as f32;
        // way: the whole weight; tilts: a ring about the grip
        let m = body.mass + 2.0 * body.pairs as f64 * JINGLE_MASS * 0.3 + p.hand; t.heavy = [m, 0.75 * m, 0.5 * m];
        t.rest(); t.losses(); t
    }
    /// the head's losses with the palm on it or not
    fn losses(&mut self) {
        for (k, h) in self.head.iter().enumerate() { let g = self.p.head_loss + self.p.head_damp * std::f64::consts::PI * h.f as f64 + h.g as f64 + self.palm * self.p.palm * self.under[k]; self.hg[k] = (-g / self.sr).exp(); }
    }
    /// the shell at a pair: height and speed along the axis
    fn shell(&self, c: f64, s: f64) -> (f64, f64) {
        let r = self.body.radius;
        // the shake turns the shell about the axis through the grip and the middle
        (self.sh[0] + r * ((self.sh[1] + self.other.x) * c + (self.sh[2] + self.turn.x) * s) + self.way.x, self.shv[0] + r * ((self.shv[1] + self.other.v) * c + (self.shv[2] + self.turn.v) * s) + self.way.v)
    }
    fn rest(&mut self) {
        for j in 0..self.body.pairs { let (z, _) = self.shell(self.pairs[j].cos, self.pairs[j].sin); let d = Disc { z, lies: 1.0, ..Default::default() }; self.pairs[j].lower = d; self.pairs[j].upper = d; }
    }
    /// rings jingle d: impulse (N s) at the edge or at the seat, at an angle, at a speed
    fn ring(&mut self, d: usize, j: f64, angle: f64, u: f64, wood: bool) {
        self.awake[d] = true; let s = ((u / SPEED0).log2().round().max(0.0) as usize).min(SPEEDS - 1);
        let (h, w) = if wood { (&self.hit_wood[s], &self.seat) } else { (&self.hit[s], &self.edge) }; let (j, a) = (j as f32, angle as f32);
        for k in 0..MODES { self.re[d][k] += j * h[k] * w[k] * (self.nod[k] * (a - self.at[d][k])).cos(); }
    }
    /// one look at one pair
    fn pair(&mut self, i: usize) {
        let (dt, p) = (self.dt, self.p); let mut q = self.pairs[i]; let (z0, v0) = self.shell(q.cos, q.sin);
        const M: f64 = JINGLE_MASS; let inertia = M * JINGLE_R * JINGLE_R / 4.0;
        let drag = 1.0 - p.drag * dt; let fall = G * self.lean * dt;
        for d in [&mut q.lower, &mut q.upper] {
            d.vz = v0 + (d.vz - v0) * drag - fall; d.va *= drag; d.vb *= drag; d.z += d.vz * dt; d.a += d.va * dt; d.b += d.vb * dt; d.lies *= 1.0 - 60.0 * dt;
        }
        // jingle on jingle: the edges meet where the tilts bring them closest
        let (da, db) = (q.upper.a - q.lower.a, q.upper.b - q.lower.b); let t = (da * da + db * db).sqrt(); let gap = q.upper.z - q.lower.z - JINGLE_R * t;
        if gap < 0.0 {
            let (c, s) = if t > 1e-6 { (-da / t, -db / t) } else { let a = rnd(&mut self.rng) * std::f64::consts::PI; (a.cos(), a.sin()) };
            let u = -((q.upper.vz - q.lower.vz) + JINGLE_R * ((q.upper.va - q.lower.va) * c + (q.upper.vb - q.lower.vb) * s));
            // moved apart, the middles as much as the tilts give
            let inv = 1.0 / M + JINGLE_R * JINGLE_R / inertia; let push = -gap * 0.8 / (2.0 * inv);
            for (d, g) in [(&mut q.upper, 1.0), (&mut q.lower, -1.0)] { d.z += g * push / M; d.a += g * push * JINGLE_R * c / inertia; d.b += g * push * JINGLE_R * s / inertia; }
            if u > 0.0 {
                let back = if u > 0.02 { p.back } else { 0.0 }; let j = (1.0 + back) * u / (2.0 * inv);
                for (d, g) in [(&mut q.upper, 1.0), (&mut q.lower, -1.0)] { d.vz += g * j / M; d.va += g * j * JINGLE_R * c / inertia; d.vb += g * j * JINGLE_R * s / inertia; }
                if u > 0.006 {
                    self.blows += 1; let a = s.atan2(c); self.ring(2 * i, -j, a, u, false); self.ring(2 * i + 1, j, a, u, false);
                    self.squeeze += (2.0 * j / M) as f32;
                }
            }
            q.upper.lies = 1.0; q.lower.lies = 1.0;
        }
        // jingle on the wood, along the slot on both sides of the pin
        for (top, d) in [(false, &mut q.lower), (true, &mut q.upper)] {
            let g = if top { -1.0 } else { 1.0 }; let wall = z0 + if top { q.play } else { 0.0 };
            for side in [1.0, -1.0] { for out in [0.004, -0.004] {
                let x = side * SEAT; let depth = -g * (d.z + x * d.a + out * d.b - wall); if depth <= 0.0 { continue; }
                let inv = 1.0 / M + (x * x + out * out) / inertia; let push = 0.8 * depth / inv; d.z += g * push / M; d.a += g * push * x / inertia; d.b += g * push * out / inertia;
                let u = -g * (d.vz + x * d.va + out * d.vb - v0); if u <= 0.0 { continue; }
                let back = if u > 0.02 { p.back_wood } else { 0.0 }; let j = (1.0 + back) * u / inv;
                let f = p.react * g * j / dt * self.step as f64; self.force[0] -= f; self.force[1] -= f * q.cos; self.force[2] -= f * q.sin;
                d.vz += g * j / M; d.va += g * j * x / inertia; d.vb += g * j * out / inertia;
                if u > 0.006 { self.blows += 1; let a = if side > 0.0 { 0.0 } else { std::f64::consts::PI }; self.ring(2 * i + top as usize, g * j, a, u, true); }
            } }
        }
        self.pairs[i] = q;
    }
    /// displacement of the head's modes at r / a
    fn place(&mut self, at: f64, patch: f64) {
        let x = at.clamp(0.0, 0.97) * 10.0; let i = (x as usize).min(9); let t = x - i as f64;
        for (k, h) in self.head.iter().enumerate() { let q = h.k as f64 * patch; self.hw[k] = ((1.0 - t) * h.w[i] as f64 + t * h.w[i + 1] as f64) * if q > 1e-3 { 2.0 * crate::bessel::jn(1, q) / q } else { 1.0 }; }
    }
    fn quiet(&mut self) {
        for z in self.re.iter_mut().chain(self.im.iter_mut()) { *z = [0.0; LANES]; } self.awake = [false; 2 * MAX_PAIRS]; self.silent = true; self.still = 0; self.ar = 0.0; self.ai = 0.0; self.flow = 0.0; self.squeeze = 0.0;
        self.hq.fill(0.0); self.hv.fill(0.0); self.head_on = false; self.finger.on = false; self.press_f = 0.0; self.press = 0.0; self.jerk = 0.0; self.sh = [0.0; 3]; self.shv = [0.0; 3]; self.force = [0.0; 3]; self.under_head = [0.0; 2]; self.rest();
    }
    fn wake(&mut self) { self.silent = false; self.still = 0; }
    /// a force on the head (N): at first the head takes it up by its own weight, the shell gets the rest
    fn head_force(&mut self, f: f64) {
        let (mut push, mut tilt) = (0.0, 0.0);
        for ((v, w), h) in self.hv.iter_mut().zip(&self.hw).zip(self.head) { *v -= f * w / self.sr; push += h.push as f64 * w; tilt += h.tilt as f64 * w; }
        self.head_on = true; self.force[0] -= f * (1.0 - push); self.force[1] -= f * (self.stuck - tilt / self.body.radius);
    }
}

impl Model for Tambourine {
    fn strike(&mut self, s: Stroke) {
        let p = self.p; let v = s.vel.clamp(0.0, 1.0); if v <= 0.0 { return; } self.wake();
        let palm = if s.art == Art::Muted { 1.0 } else { 0.0 }; if palm != self.palm { self.palm = palm; self.losses(); }
        if s.in_roll || s.roll_interval > 0.0 {
            // the shake: the head upright, turned to and fro about the grip like a door knob, with a little push of the elbow
            self.lean = 0.25; let k = v.powf(p.soft_shake); let len = s.roll_interval.clamp(0.02, 0.4); let far = (len * 17.6).min(1.6);
            let a = p.shake * k * far * (1.0 + p.uneven * around(&mut self.rng)).max(0.3); self.side = -self.side;
            self.turn.play((self.side * a, len), [(0.0, 0.12), (0.0, 0.0)], 0.0);
            let w = p.push * k * far * (1.0 + p.uneven * around(&mut self.rng)); self.way.play((self.side * w, 0.5 * len), [(-self.side * w, len), (0.0, 0.12)], 0.0);
            // the wrist does not turn about one axis alone: it nods too, a quarter of the way behind
            let b = p.nod * p.shake * k * far * (1.0 + p.uneven * around(&mut self.rng)); self.other.play((self.side * b, 0.5 * len), [(-self.side * b, len), (0.0, 0.12)], 0.0);
            self.jerk = p.grip_t; self.jerk_f = self.side * p.grip * k * (1.0 + 0.3 * around(&mut self.rng)); return;
        }
        self.lean = p.lean.to_radians().cos(); self.press = 0.0;
        let b = s.beater; let at = (0.25 + 0.6 * s.position.clamp(0.0, 1.0)).max(0.0);
        self.place(at, b.radius_mm / 1000.0); self.stuck = at * self.radius / self.body.radius;
        // the fingertips are flesh: soft, and lossy; harder beaters stiffer
        self.finger = Finger { x: 0.0, v: p.speed * v.powf(p.soft) * (1.0 + 0.03 * around(&mut self.rng)), m: b.mass_g / 1000.0, k: 10f64.powf(5.0 + 3.5 * b.hardness), lambda: 0.6 * (1.0 - 0.8 * b.hardness), on: true };
        let y: f64 = self.hq.iter().zip(&self.hw).zip(self.head).map(|((q, w), h)| q * w / (std::f64::consts::TAU * h.f as f64)).sum(); self.finger.x = -y;
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            Some(h) if h.level > 0.0 => { if self.thumb.is_none() { self.to_thumb = 0.0; self.wake(); } self.lean = 0.7; self.palm = 0.0; self.losses(); self.thumb = Some(h.level.min(1.0)); }
            _ => self.thumb = None,
        }
    }
    fn damp(&mut self) { self.palm = 1.0; self.losses(); }
    fn silence(&mut self) { self.turn = Path::default(); self.other = Path::default(); self.way = Path::default(); self.thumb = None; self.quiet(); }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        let p = self.p;
        // the thumb skips over the head: short presses, one after the other, round the edge
        if let Some(l) = self.thumb {
            self.to_thumb -= 1.0;
            if self.to_thumb <= 0.0 {
                self.to_thumb += self.sr / p.thumb * (1.0 + p.thumb_uneven * around(&mut self.rng)).max(0.3); self.thumb_at += 0.03;
                if self.press <= 0.0 && !self.finger.on { let at = 0.86 + 0.03 * rnd(&mut self.rng); self.place(at, 0.009); self.stuck = at * self.thumb_at.cos();
                    self.press_f = p.thumb_force * l.powf(p.soft_thumb) * (1.0 + 0.25 * around(&mut self.rng)).max(0.2); self.press_t = p.thumb_t * (1.0 + 0.2 * rnd(&mut self.rng)); self.press = self.press_t; }
            }
        }
        if self.press > 0.0 { let f = self.press_f * (std::f64::consts::PI * self.press / self.press_t).sin(); self.press -= 1.0 / self.sr; self.head_force(f); let g = f * p.thumb_rub; self.force[0] -= g; self.force[2] -= g * self.thumb_at.sin(); self.force[1] -= g * self.thumb_at.cos(); }
        if self.jerk > 0.0 { let f = self.jerk_f * (std::f64::consts::PI * self.jerk / p.grip_t).sin(); self.jerk -= 1.0 / self.sr; self.force[0] += f; self.force[1] += 0.5 * f; }
        if self.finger.on {
            let mut y = 0.0; let mut vy = 0.0; for k in 0..self.hq.len() { vy -= self.hv[k] * self.hw[k]; y -= self.hq[k] * self.hw[k] / (std::f64::consts::TAU * self.head[k].f as f64); }
            let f = &mut self.finger; let d = f.x - y;
if d > 0.0 {
                // the force that holds at the end of this sample (Newton; a hard stick on the light head would run away otherwise)
                let h = 1.0 / self.sr; let k = f.k * (1.0 + f.lambda * (f.v - vy)).max(0.0); let c = (1.0 / f.m + self.hw.iter().map(|w| w * w).sum::<f64>()) * h * h * k;
                let far = d + ((f.v - vy) * h).max(-d); let mut x = far; for _ in 0..6 { x = (x - (x + c * x * x.sqrt() - far) / (1.0 + 1.5 * c * x.sqrt())).max(0.0); }
                let e = k * x * x.sqrt(); f.v -= e / f.m * h; f.x += f.v * h; self.head_force(e);
            }
            else if f.v < 0.0 && d < -0.002 { f.on = false; } else { f.x += f.v / self.sr; } // the head can catch up with it once more
        }
        let mut y = 0.0;
        if self.head_on {
            let (mut push, mut tilt) = (0.0, 0.0); let [way, lean] = self.under_head;
            for k in 0..self.hq.len() {
                let h = &self.head[k]; let (v, q) = (self.hv[k] - h.push as f64 * way - h.tilt as f64 * lean, self.hq[k]); let g = self.hg[k]; self.hv[k] = g * (v * self.hc[k] - q * self.hs[k]); self.hq[k] = g * (q * self.hc[k] + v * self.hs[k]);
                y += self.hv[k] * self.hp[k]; let a = -q * std::f64::consts::TAU * h.f as f64; push += h.push as f64 * a; tilt += h.tilt as f64 * a;
            }
            self.force[0] -= push; self.force[1] -= tilt / self.body.radius;
        }
        if self.n == 0 {
            self.n = self.step; let dt = self.dt; self.turn.step(dt); self.other.step(dt); self.way.step(dt);
            let (w, z) = (p.hold, p.hold_damp + self.palm * p.palm_hold / p.hold);
            let was = (self.shv[0], self.shv[1]);
            for k in 0..3 { let a = self.force[k] / self.step as f64 / self.heavy[k] - w * w * self.sh[k] - 2.0 * z * w * self.shv[k]; self.shv[k] += a * dt; self.sh[k] += self.shv[k] * dt; self.force[k] = 0.0; }
            // the head stays behind when the shell under it moves
            let (dz, dt1) = (self.shv[0] - was.0, (self.shv[1] - was.1) * self.body.radius);
// (spread over the samples until the next look: all at once would sound at the looks' own rate, 16 kHz)
            let n = self.step as f64; self.under_head = [dz / n, dt1 / self.radius / n]; if dz.abs() > 1e-6 { self.head_on = true; }
            for i in 0..self.body.pairs { self.pair(i); }
            self.flow = self.squeeze / self.step as f32; self.squeeze = 0.0;
            self.count += 1;
            if self.count & 31 == 0 {
                let t = 32.0 * dt;
                for d in 0..2 * self.body.pairs { if self.awake[d] {
                    let q = &self.pairs[d / 2]; let l = if d & 1 == 0 { q.lower.lies } else { q.upper.lies }; let g = (-p.lying * l * t).exp() as f32; let mut e = 0f32;
                    for k in 0..LANES { let (x, z) = (self.re[d][k] * g, self.im[d][k] * g); self.re[d][k] = x; self.im[d][k] = z; e += (x * x + z * z) * self.out[d][k] * self.out[d][k]; }
                    if e < 1e-13 { self.awake[d] = false; self.re[d] = [0.0; LANES]; self.im[d] = [0.0; LANES]; }
                } }
                if self.head_on { let e: f64 = self.hq.iter().zip(&self.hv).zip(&self.hp).map(|((q, v), p)| (q * q + v * v) * p * p).sum(); if e < 1e-13 && !self.finger.on && self.press <= 0.0 { self.head_on = false; self.hq.fill(0.0); self.hv.fill(0.0); } }
                let moves = self.turn.moving() || self.other.moving() || self.way.moving();
                let loud = std::mem::take(&mut self.loudest) > 6e-6;
                if loud || moves || self.finger.on || self.thumb.is_some() || self.press > 0.0 { self.still = 0; } else { self.still += 1; if self.still > 24 { self.quiet(); return 0.0; } }
            }
        }
        self.n -= 1;
        let (x, z) = (self.ar + self.flow, self.ai); self.ar = x * self.ac - z * self.asn; self.ai = x * self.asn + z * self.ac; let air = self.ar * self.air;
        let mut s = [0f32; 8];
        for d in 0..2 * self.body.pairs { if self.awake[d] {
            let (re, im, cs, sn, out) = (&mut self.re[d], &mut self.im[d], &self.cs[d], &self.sn[d], &self.out[d]);
            for k in 0..LANES { let (x, z) = (re[k], im[k]); re[k] = x * cs[k] - z * sn[k]; im[k] = x * sn[k] + z * cs[k]; }
            for k in 0..LANES { s[k % 8] += re[k] * out[k]; }
        } }
        let y = y + (s.iter().sum::<f32>() + air) as f64; self.loudest = self.loudest.max(y.abs()); y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(art: Art, vel: f64, beater: usize) -> Stroke { Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Tambourine.beaters()[beater], muffle: false, hand: false } }
    fn shake(vel: f64) -> Stroke { Stroke { in_roll: true, roll_interval: 1.0 / 17.6, ..st(Art::Hit, vel, 0) } }
    fn run(t: &mut Tambourine, secs: f64) -> Vec<f64> { (0..(secs * t.sr) as usize).map(|_| t.tick()).collect() }
    fn db(x: &[f64], sr: f64) -> f64 { 10.0 * (x.iter().map(|x| x * x).sum::<f64>() / sr + 1e-20).log10() }

    /// Strokes, shake and thumb roll grow with the strength, for every size, and the instrument sleeps afterwards.
    #[test]
    fn grows_with_velocity_and_sleeps() {
        for size in 0..3 { for way in 0..5 {
            let l: Vec<f64> = [0.15, 0.4, 0.7, 1.0].iter().map(|&v| {
                let mut t = Tambourine::new(size, SR); let mut o = vec![];
                match way {
                    3 => for _ in 0..12 { t.strike(shake(v)); o.extend(run(&mut t, 1.0 / 17.6)); },
                    4 => { t.hold(Some(Hold { art: 0, level: v })); o.extend(run(&mut t, 0.8)); t.hold(None); }
                    b => for _ in 0..3 { t.strike(st(Art::Hit, v, b)); o.extend(run(&mut t, 0.3)); },
                }
                run(&mut t, 4.0); assert!(t.is_silent(), "{size} {way} {v}"); assert_eq!(t.tick(), 0.0); db(&o, SR)
            }).collect();
            assert!(l.windows(2).all(|w| w[1] > w[0] + 0.5), "{size} {way} {l:?}"); assert!(l[3] - l[0] > 6.0, "{size} {way} {l:?}");
        } }
    }
    /// However wild the playing, the sound stays finite and the jingles stay in their slots.
    #[test]
    fn jingles_stay_in_their_slots() {
        for size in 0..3 {
            let mut t = Tambourine::new(size, SR);
            for i in 0..150 {
                match i % 5 { 0 => t.strike(st(Art::Hit, 1.0, i % 3)), 1 => t.hold(Some(Hold { art: 0, level: 1.0 })), 2 => t.strike(Stroke { roll_interval: 0.033, ..shake(1.0) }), 3 => t.strike(st(Art::Muted, 1.0, 1)), _ => t.hold(None) }
                for x in run(&mut t, 0.017 + 0.001 * (i % 13) as f64) { assert!(x.is_finite() && x.abs() < 2.0, "{x}"); }
                for q in &t.pairs[..t.body.pairs] { let z = t.shell(q.cos, q.sin).0; for d in [q.lower, q.upper] { assert!((d.z - z - 0.5 * q.play).abs() < 0.5 * q.play + 0.002, "{} {}", d.z - z, q.play); } }
            }
        }
    }
    /// The same playing is about as loud at other sample rates.
    #[test]
    fn sample_rates_agree() {
        for b in 0..4 {
            let l = |sr: f64| { let mut t = Tambourine::new(1, sr); let mut o = vec![]; for _ in 0..12 { t.strike(if b == 3 { shake(0.8) } else { st(Art::Hit, 0.8, b) }); o.extend(run(&mut t, if b == 3 { 0.057 } else { 0.25 })); } db(&o, sr) };
            let a = l(48000.0); for sr in [44100.0, 96000.0, 192000.0] { let d = l(sr) - a; assert!(d.abs() < 2.5, "{b} at {sr}: {d:.1} dB"); }
        }
    }
    /// The palm on the head shortens its ringing.
    #[test]
    fn palm_stops_the_head() {
        let tail = |art| { let mut t = Tambourine::with(1, SR, Params { jingles: -200.0, air_level: 0.0, ..Params::default() }); t.strike(st(art, 0.7, 0)); let o = run(&mut t, 0.2); db(&o[4800..], SR) };
        let (open, palm) = (tail(Art::Hit), tail(Art::Muted)); assert!(open > palm + 10.0, "{open} {palm}");
    }
}
