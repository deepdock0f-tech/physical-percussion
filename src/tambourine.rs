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
/// more nodal diameters than any mode has
const TURNS: usize = 9;
const LANES: usize = MODES.next_multiple_of(8);
/// samples between two steps of the shell, and on average between two looks at a pair of jingles (at 48 kHz). The looks come unevenly: at an even
/// 16 kHz the contacts would always see the same side of a mode near 8 kHz, which then rang 12 dB too long.
const STEP: usize = 3;
const G: f64 = 9.81;
/// blow speeds of the contact table (m/s, a factor of 2 apart)
const SPEEDS: usize = 8;
const SPEED0: f64 = 0.01;
/// the shell moves slower than this (m/s) where a pair of jingles lies still
const STILL: f64 = 0.015;
const CALM: f64 = 0.02;
/// slower contacts than this (m/s) ring nothing
const QUIET: f64 = 0.004;

/// What the sizes differ in: pairs of jingles, rows, radius of the pins' circle (m), weight of shell and head (kg), pitch of the jingles against the table's,
/// pitch of the head's lowest mode against the table's; the shell's lowest two bending modes, 2 and 3 nodal diameters (Hz; docs/TAMBOURINE.md §3).
struct Body { pairs: usize, rows: usize, radius: f64, mass: f64, pitch: f64, low: f64, bends: [f64; 2] }
const BODIES: [Body; 3] = [
    Body { pairs: 18, rows: 2, radius: 0.127, mass: 0.30, pitch: 1.0, low: 1.05, bends: [350.0, 1370.0] },
    Body { pairs: 9, rows: 1, radius: 0.127, mass: 0.27, pitch: 1.0, low: 1.055, bends: [350.0, 1370.0] },
    Body { pairs: 12, rows: 1, radius: 0.152, mass: 0.36, pitch: 0.965, low: 1.095, bends: [240.0, 950.0] },
];

/// Values that do not come from the shape of the instrument.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D: how far a pair of jingles can move along its pin (m); the second row's or every other slot is shallower by the share `slots`
    pub play: f64, pub slots: f64,
    /// share of the speed given back: jingle on jingle, jingle on wood
    pub back: f64, pub back_wood: f64,
    /// D: a jingle pressed against the other or the wood stops as a whole, without ringing: at once below this speed (m/s), otherwise in this time (s)
    pub slow: f64, pub press_s: f64,
    /// D: loss of a jingle's own movement (1/s): air pressed out between the pair, friction on the pin
    pub drag: f64,

    /// contact time of a blow at 1 m/s (s), metal on metal and metal on wood
    pub touch: f64, pub touch_wood: f64,
    /// loss of the jingles' ringing (1/s, amplitude), more of it per kHz, and while a jingle lies on another or on the wood
    pub loss: f64, pub loss_khz: f64, pub lying: f64,
    /// the two jingles of a pair are not alike: their pitch, ± this share; and the spread from one to the next
    pub apart: f64, pub spread: f64,
    /// the air between the pair: pitch (Hz), loss (1/s), level
    pub air: f64, pub air_loss: f64, pub air_level: f64,
    /// D: a hard clap presses out less than its share: the speed (m/s) at which half of it is lost in the narrow gap
    pub choke: f64,
    /// level of the jingles against the computed one (dB), and of each of their modes
    pub jingles: f64, pub level: [f64; MODES],
    /// level of the head against the computed one (dB); loss of its ringing: 1/s, and per rad/s
    pub head: f64, pub head_loss: f64, pub head_damp: f64,
    /// the hand that holds the shell: spring (1/s), damping (share of critical), its part of the moving mass (kg)
    pub hold: f64, pub hold_damp: f64, pub hand: f64,
    /// angle between the head and the floor when struck (degrees)
    pub lean: f64,
    /// D: the flesh stiffens as it is pressed: the depth (m) at which it reaches half its stiffness, for the softest beater
    pub pad: f64,
    /// speed of the fingertips at the highest velocity (m/s), exponent; their weight comes from the beater
    pub speed: f64, pub soft: f64,
    /// shake: angle to each side (rad) at the highest velocity; how far the axis passes from the middle (m); what the wrist and the
    /// elbow add a quarter of the way ahead: a turn across it (share), a way (m a rad);
    /// exponent; how much one turn differs from the next
    pub shake: f64, pub push: f64, pub nod: f64, pub elbow: f64, pub soft_shake: f64, pub uneven: f64,
    /// thumb roll: bounces a second, their unevenness (share), force at the highest velocity (N), time of one (s), share of the force that
    /// the rubbing gives the shell directly (not by way of the head), exponent
    pub thumb: f64, pub thumb_uneven: f64, pub thumb_force: f64, pub thumb_t: f64, pub thumb_rub: f64, pub soft_thumb: f64,
    /// D: between two bounces the skin still catches and slips: the force of these smaller pushes against the bounce's
    pub slip: f64,
    /// D: the other hand strikes the hand that holds the shell: the speed this gives the held side at the highest velocity (m/s), the time of the
    /// blow at the highest velocity (s; flesh on flesh), how far behind the grip the arm turns (m: the elbow), exponent
    pub knock: f64, pub knock_t: f64, pub arm: f64, pub soft_knock: f64,
    /// the palm on the head: loss (1/s) of a mode that moves fully under it, more loss of the held shell
    pub palm: f64, pub palm_hold: f64,
    /// the shell bends out of its plane: damping (share of critical), level of the movement against the computed one
    pub bend_damp: f64, pub bend: f64,
    /// D: the jingles are not quite round, so that the modes that would hardly sound do: pressure x distance per modal velocity, at least
    pub leak: f64,
    /// C: friction on the pin, against which the turning throws the jingles outward
    pub pin: f64,
    /// D: how much the free way differs from pair to pair
    pub odd: f64,
    /// output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { play: 0.0022, slots: 0.405, back: 1.0, back_wood: 0.656, slow: 0.0297, press_s: 0.00124, drag: 2.01, touch: 0.000149, touch_wood: 0.000164, loss: 6.31, loss_khz: 0.496, lying: 1.65, apart: 0.022, spread: 0.025,
            air: 4200.0, air_loss: 2500.0, air_level: 1.3, choke: 0.0727, jingles: 0.0, level: LEVEL, head: -7.0, head_loss: 7.71, head_damp: 0.00516, hold: 42.5, hold_damp: 0.563, hand: 0.0429, lean: 45.0, speed: 8.44, soft: 1.2,
            shake: 0.75, push: 0.02, nod: 0.55, elbow: 0.0, soft_shake: 1.0, uneven: 0.15, thumb: 41.3, thumb_uneven: 0.207, thumb_force: 11.1, thumb_t: 0.0109, thumb_rub: 0.68, soft_thumb: 1.1, slip: 0.688, knock: 1.3, knock_t: 0.012, arm: 0.3, soft_knock: 1.0, palm: 165.0, palm_hold: 93.3, bend_damp: 0.0252, bend: 1.47, leak: 2.15, pin: 0.2, odd: 0.129, pad: 0.00196, gain: 0.0141 }
    }
}

/// One jingle: height of its middle along the pin, two tilts (against the shell's direction round the rim, and outward), their speeds, in the room.
#[derive(Clone, Copy, Default)]
struct Disc { z: f64, a: f64, b: f64, vz: f64, va: f64, vb: f64, lies: f64 }

/// A pair: where it sits on the rim, its free way along the pin.
#[derive(Clone, Copy, Default)]
struct Pair { cos: f64, sin: f64, play: f64, wait: u32, since: u32, /** lies still in its slot: nothing to compute until the shell moves */ still: bool, /** seconds since anything in the slot last met faster than CALM */ calm: f64, lower: Disc, upper: Disc }

/// What presses on the head: place and speed (m, m/s, into the head), weight, stiffness (N/m^1.5), damping, time left
#[derive(Clone, Copy, Default)]
struct Finger { x: f64, v: f64, m: f64, k: f64, lambda: f64, pad: f64, on: bool }

/// C: levels of the jingle's modes against the computed ones (dB)
const LEVEL: [f64; MODES] = [-20.0, 0.0, 6.0, -9.0, -14.0, -1.5, -10.0, 0.0, 6.0, -17.0, 0.0, -4.0, -24.0];
/// C: the lines of the two 10" recordings against the computed ones, where they can be told apart
const LINE: [f64; MODES] = [1.0, 0.989, 1.012, 1.018, 1.0, 0.985, 1.0, 0.97, 1.026, 1.0, 1.0, 1.012, 1.0];

pub struct Tambourine {
    p: Params, body: &'static Body, head: &'static [Head], radius: f64, sr: f64, dt: f64,
    /// the hand's own movement: turn about the axis through the grip, way along the drum's axis
    turn: Path, /** the turn across it, the way along the drum's axis: place and speed */ across: [f64; 2], way: [f64; 2], /** seconds a radian of the swing */ beat: f64, side: f64,
    /// the shell on the hand: way and two tilts (per metre of the rim), their speeds, force gathered since the last look
    sh: [f64; 3], shv: [f64; 3], force: [f64; 3], heavy: [f64; 3], /** the shell's bending, cos and sin of 2 and 3 times the angle: way, speed (m, m/s at the rim), force */ bow: [f64; 4], bowv: [f64; 4], bowf: [f64; 4], under_head: [f64; 2], lean: f64, palm: f64,
    // the head's modes: speed and place x frequency
    hq: Vec<f64>, hv: Vec<f64>, hc: Vec<f64>, hs: Vec<f64>, hg: Vec<f64>, hp: Vec<f64>, hw: Vec<f64>, under: Vec<f64>, head_on: bool,
    finger: Finger, stuck: f64,
    thumb: Option<f64>, to_thumb: f64, thumb_at: f64, slips: u32, press: f64, press_t: f64, press_f: f64, /** time left of a blow on the holding hand, its length (s), its largest acceleration (m/s²) */ knock: f64, knock_t: f64, knock_a: f64,
    pairs: [Pair; MAX_PAIRS],
    re: [[f32; LANES]; 2 * MAX_PAIRS], im: [[f32; LANES]; 2 * MAX_PAIRS], cs: [[f32; LANES]; 2 * MAX_PAIRS], sn: [[f32; LANES]; 2 * MAX_PAIRS], out: [[f32; LANES]; 2 * MAX_PAIRS], at: [[f32; LANES]; 2 * MAX_PAIRS], at_sin: [[f32; LANES]; 2 * MAX_PAIRS], at_wood: [[[f32; LANES]; 2]; 2 * MAX_PAIRS],
    edge: [f32; LANES], seat: [f32; LANES], hit: [[f32; LANES]; SPEEDS], hit_wood: [[f32; LANES]; SPEEDS], turns: [usize; LANES],
    /// 1 / (rad/s) of each mode; how much the edge and the seat give way to a blow by the modes it excites (1/kg), for each speed
    slow: [f32; LANES], give: [f64; SPEEDS], give_wood: [f64; SPEEDS],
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

/// cos and sin of 2 and 3 times an angle
fn around_rim(c: f64, s: f64) -> [f64; 4] { let (c2, s2) = (c * c - s * s, 2.0 * s * c); [c2, s2, c2 * c - s2 * s, s2 * c + c2 * s] }
fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }
/// about normal, standard deviation 1, never beyond 3
fn around(r: &mut u64) -> f64 { rnd(r) + rnd(r) + rnd(r) }
/// row of the contact table for a speed (m/s)
fn speed(u: f64) -> usize { ((u / SPEED0).log2().round().max(0.0) as usize).min(SPEEDS - 1) }
/// pushes of the thumb for each bounce
const SLIPS: u32 = 3;
/// spectrum of a half-sine blow of length t (1 at 0 Hz)
fn blow(f: f64, t: f64) -> f64 { let x = 2.0 * f * t; if (x - 1.0).abs() < 1e-3 { std::f64::consts::FRAC_PI_4 } else { ((std::f64::consts::FRAC_PI_2 * x).cos() / (1.0 - x * x)).abs() } }

impl Tambourine {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        let i = (size as usize).min(BODIES.len() - 1); let body = &BODIES[i]; let (radius, head) = (HEADS[i].0, HEADS[i].1);
        let mut r = 0x7A3B_0E11_5C4D_9D21u64 + i as u64; let step = ((STEP as f64 * sr / 48000.0).round() as usize).max(1);
        let z = [[0f32; LANES]; 2 * MAX_PAIRS]; let (mut cs, mut sn, mut out, mut at, mut at_sin) = (z, z, z, z, z);
        for d in 0..2 * body.pairs {
            // C: the jingles of a pair are not alike (the recording's lines come in twos), nor are the pairs
            let all = body.pitch * (1.0 + p.apart * if d & 1 == 0 { -1.0 } else { 1.0 } + p.spread * around(&mut r));
            for (k, m) in JINGLE.iter().enumerate() {
                let f = m.f as f64 * LINE[k] * all * (1.0 + 0.004 * around(&mut r)); let turned = m.n as f64 * rnd(&mut r) * std::f64::consts::PI; (at[d][k], at_sin[d][k]) = (turned.cos() as f32, turned.sin() as f32); if f > 0.46 * sr { continue; }
                let g = p.loss + p.loss_khz * f / 1000.0 + m.g as f64; let (s, c) = (std::f64::consts::TAU * f / sr).sin_cos(); let q = (-g / sr).exp();
                cs[d][k] = (q * c) as f32; sn[d][k] = (q * s) as f32;
                // one of the two patterns cos and sin stands for both
                out[d][k] = (p.gain * (m.p as f64).hypot(p.leak) * 10f64.powf((p.jingles + p.level[k]) / 20.0) * if m.n > 0 { std::f64::consts::SQRT_2 } else { 1.0 }) as f32;
            }
        }
        let table = |t: f64| -> [[f32; LANES]; SPEEDS] { std::array::from_fn(|s| { let t = t * (SPEED0 * 2f64.powi(s as i32)).powf(-0.2); std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| blow(m.f as f64 * body.pitch, t) as f32)) }) };
        let n = body.pairs / body.rows; let gap = 0.68;
        let pairs = std::array::from_fn(|j| {
            // the hand holds the shell where there is no jingle (angle 0)
            let a = gap + (std::f64::consts::TAU - 2.0 * gap) * (j % n) as f64 / (n - 1) as f64; let deep = (j % n + j / n) % 2 == 0;
            Pair { cos: a.cos(), sin: a.sin(), play: p.play * if deep { 1.0 } else { 1.0 - p.slots } * (1.0 + p.odd * around(&mut r)).max(0.3), ..Default::default() }
        });
        let (hit, hit_wood) = (table(p.touch), table(p.touch_wood)); let audible = |k: usize| if JINGLE[k].f as f64 * body.pitch < 0.44 * sr { 1.0 } else { 0.0 };
        let give = |h: &[[f32; LANES]; SPEEDS], w: fn(&crate::tambourine_table::Mode) -> f32| -> [f64; SPEEDS] { std::array::from_fn(|s| (0..MODES).map(|k| audible(k) * (h[s][k] * w(&JINGLE[k])).powi(2) as f64).sum()) };
        let (give, give_wood) = (give(&hit, |m| m.edge), give(&hit_wood, |m| m.seat));
        let nm = head.len(); let mut t = Tambourine {
            p, body, head, radius, sr, dt: step as f64 / sr, turn: Path::default(), across: [0.0; 2], way: [0.0; 2], beat: 0.0, side: 1.0, sh: [0.0; 3], shv: [0.0; 3], force: [0.0; 3], heavy: [1.0; 3], bow: [0.0; 4], bowv: [0.0; 4], bowf: [0.0; 4], under_head: [0.0; 2], lean: 1.0, palm: 0.0,
            hq: vec![0.0; nm], hv: vec![0.0; nm], hc: vec![0.0; nm], hs: vec![0.0; nm], hg: vec![1.0; nm], hp: vec![0.0; nm], hw: vec![0.0; nm], under: vec![0.0; nm], head_on: false,
            finger: Finger::default(), stuck: 0.0, thumb: None, to_thumb: 0.0, thumb_at: 0.0, slips: 0, press: 0.0, press_t: 1.0, press_f: 0.0, knock: 0.0, knock_t: 1.0, knock_a: 0.0,
            pairs, re: z, im: z, cs, sn, out, at, at_sin, at_wood: [[[0.0; LANES]; 2]; 2 * MAX_PAIRS], edge: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| m.edge)), seat: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| m.seat)),
            hit, hit_wood, turns: std::array::from_fn(|k| JINGLE.get(k).map_or(0, |m| m.n as usize)), slow: std::array::from_fn(|k| JINGLE.get(k).map_or(0.0, |m| 1.0 / (std::f32::consts::TAU * m.f * body.pitch as f32))), give, give_wood,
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
        // way: the whole weight; tilts: a ring about the grip, for a force at the rim (moment of inertia / radius)
        let m = body.mass + 2.0 * body.pairs as f64 * JINGLE_MASS * 0.3 + p.hand; let r = body.radius; t.heavy = [m, 0.75 * m * r, 0.5 * m * r];
        for d in 0..2 * body.pairs { t.at_wood[d] = [t.pattern(d, 1.0, 0.0), t.pattern(d, -1.0, 0.0)]; }
        t.lean = p.lean.to_radians().cos(); t.rest(); t.losses(); t
    }
    /// the head's losses with the palm on it or not
    fn losses(&mut self) {
        for (k, h) in self.head.iter().enumerate() { let g = self.p.head_loss + self.p.head_damp * std::f64::consts::PI * h.f as f64 + h.g as f64 + self.palm * self.p.palm * self.under[k]; self.hg[k] = (-g / self.sr).exp(); }
    }
    /// the shell at a pair: height and speed along the axis
    fn shell(&self, c: f64, s: f64) -> (f64, f64) {
        let r = self.body.radius; let b = around_rim(c, s); let (mut x, mut v) = (0.0, 0.0); for k in 0..4 { x += self.bow[k] * b[k]; v += self.bowv[k] * b[k]; }
        // the shake turns the shell about the axis through the grip and the middle
        (self.sh[0] + r * ((self.sh[1] + self.across[0]) * c + (self.sh[2] + self.turn.x) * s) + self.way[0] + x, self.shv[0] + r * ((self.shv[1] + self.across[1]) * c + (self.shv[2] + self.turn.v) * s) + self.way[1] + v)
    }
    /// where a pair lies along its pin: on the slot's lower side, or on the head's side when the head faces down
    fn home(&self, j: usize) -> f64 { if self.lean < 0.0 { self.pairs[j].play } else { 0.0 } }
    fn rest(&mut self) {
        for j in 0..self.body.pairs { let (z, _) = self.shell(self.pairs[j].cos, self.pairs[j].sin); let z = z + self.home(j); let d = Disc { z, lies: 1.0, ..Default::default() }; self.pairs[j].lower = d; self.pairs[j].upper = d; }
    }
    /// rings jingle d: impulse (N s) at the edge or at the seat, at an angle, at a speed
    fn ring(&mut self, d: usize, j: f64, at: &[f32; LANES], s: usize, wood: bool) {
        self.awake[d] = true;
        let (h, w) = if wood { (&self.hit_wood[s], &self.seat) } else { (&self.hit[s], &self.edge) }; let j = j as f32;
        for k in 0..LANES { self.re[d][k] += j * h[k] * w[k] * at[k]; }
    }
    /// each mode's pattern at a place on the edge, given by the cosine and sine of its angle
    fn pattern(&self, d: usize, c: f32, s: f32) -> [f32; LANES] {
        let (mut cn, mut sn) = ([1f32; TURNS], [0f32; TURNS]); for n in 1..TURNS { cn[n] = cn[n - 1] * c - sn[n - 1] * s; sn[n] = sn[n - 1] * c + cn[n - 1] * s; }
        let (x, y) = (&self.at[d], &self.at_sin[d]); std::array::from_fn(|k| { let n = self.turns[k]; cn[n] * x[k] + sn[n] * y[k] })
    }
    /// how fast (m/s) and how far (m) the ringing moves disc d where a blow falls: at the edge, or at the seat on the wood
    fn ringing(&self, d: usize, at: &[f32; LANES], row: usize, wood: bool) -> (f64, f64) {
        if !self.awake[d] { return (0.0, 0.0); }
        // (weighed as the blow excites it: otherwise the blows would make energy)
        let (h, w) = if wood { (&self.hit_wood[row], &self.seat) } else { (&self.hit[row], &self.edge) };
        let (re, im, slow) = (&self.re[d], &self.im[d], &self.slow); let (mut v, mut x) = ([0f32; 8], [0f32; 8]);
        for k in 0..LANES { let c = h[k] * w[k] * at[k]; v[k % 8] += c * re[k]; x[k % 8] += c * im[k] * slow[k]; }
        (v.iter().sum::<f32>() as f64, x.iter().sum::<f32>() as f64)
    }
    /// a jingle's push on the shell (N, over one look)
    fn push(&mut self, f: f64, c: f64, s: f64) { self.force[0] -= f; self.force[1] -= f * c; self.force[2] -= f * s; for (x, b) in self.bowf.iter_mut().zip(around_rim(c, s)) { *x -= f * b; } }
    /// one look at one pair
    fn pair(&mut self, i: usize) {
        let p = self.p; let mut q = self.pairs[i]; let dt = q.since as f64 / self.sr; q.since = 0; q.calm += dt;
        q.wait = 1 + ((rnd(&mut self.rng) * 0.5 + 0.5) * (2 * self.step - 1) as f64) as u32;
        let (z0, v0) = self.shell(q.cos, q.sin); let z0 = z0 + v0 * (self.step - self.n) as f64 / self.sr;
        const M: f64 = JINGLE_MASS; let inertia = M * JINGLE_R * JINGLE_R / 4.0;
        let drag = 1.0 - p.drag * dt; let turned = self.turn.x.sin(); let fall = G * (self.lean + turned) * dt;
        // the shake turns the slot with the shell: how it leans along the rim and outward, and how fast
        let (la, lb) = (self.turn.x * q.cos - self.across[0] * q.sin, self.turn.x * q.sin + self.across[0] * q.cos); let (wa, wb) = (self.turn.v * q.cos - self.across[1] * q.sin, self.turn.v * q.sin + self.across[1] * q.cos);
        // and throws the jingles away from its axis against the pin, where they rub
        let grip = p.pin * self.turn.v * self.turn.v * self.body.radius * q.sin.abs() * dt;
        for d in [&mut q.lower, &mut q.upper] {
            let u = (d.vz - v0) * drag; d.vz = v0 + u - u.clamp(-grip, grip) - fall; d.va = wa + (d.va - wa) * drag; d.vb = wb + (d.vb - wb) * drag; d.z += d.vz * dt; d.a += d.va * dt; d.b += d.vb * dt; d.lies *= 1.0 - 60.0 * dt;
        }
        let fallen = [q.lower.z, q.upper.z];
        // jingle on jingle: the edges meet where the tilts bring them closest
        let (da, db) = (q.upper.a - q.lower.a, q.upper.b - q.lower.b); let t = (da * da + db * db).sqrt(); let gap = q.upper.z - q.lower.z - JINGLE_R * t;
        // the discs are thin: where they meet, the edge gives way and swings, and the ringing edges rattle against each other while the pair is
        // nearly closed. So the ringing takes part in the blow, both its speed and how much the edge yields.
        let near = gap < 1.0e-4; let mut ats = [[0f32; LANES]; 2]; let rigid = gap; let (mut c, mut s, mut u, mut gap, mut row) = (1.0, 0.0, 0.0, gap, 0);
        if near {
            (c, s) = if t > 1e-6 { (-da / t, -db / t) } else { let a = rnd(&mut self.rng) * std::f64::consts::PI; (a.cos(), a.sin()) };
            (ats[0], ats[1]) = (self.pattern(2 * i, c as f32, s as f32), self.pattern(2 * i + 1, c as f32, s as f32)); u = -((q.upper.vz - q.lower.vz) + JINGLE_R * ((q.upper.va - q.lower.va) * c + (q.upper.vb - q.lower.vb) * s)); row = speed(u); if gap < 0.0 && u > CALM { q.calm = 0.0; }
            let (l, h) = (self.ringing(2 * i, &ats[0], row, false), self.ringing(2 * i + 1, &ats[1], row, false)); u -= h.0 - l.0; gap += h.1 - l.1;
        }
        if gap < 0.0 {
            // moved apart, the middles as much as the tilts give
            let inv = 1.0 / M + JINGLE_R * JINGLE_R / inertia; let push = (-rigid).max(0.0) * 0.3 / (2.0 * inv);
            for (d, g) in [(&mut q.upper, 1.0), (&mut q.lower, -1.0)] { d.z += g * push / M; d.a += g * push * JINGLE_R * c / inertia; d.b += g * push * JINGLE_R * s / inertia; }
            if u > 0.0 {
                let back = if u > 0.02 { p.back } else { 0.0 }; let j = (1.0 + back) * u / (2.0 * (inv + self.give[row]));
                for (d, g) in [(&mut q.upper, 1.0), (&mut q.lower, -1.0)] { d.vz += g * j / M; d.va += g * j * JINGLE_R * c / inertia; d.vb += g * j * JINGLE_R * s / inertia; }
                if u > QUIET {
                    self.blows += 1; self.ring(2 * i, -j, &ats[0], row, false); self.ring(2 * i + 1, j, &ats[1], row, false);
                    let v = 2.0 * j / M; self.squeeze += (v / (1.0 + v / p.choke)) as f32;
                }
            }
            // what is left of the approach of the discs as a whole: a slow push does not make the edges swing, it just stops them
            let u = -((q.upper.vz - q.lower.vz) + JINGLE_R * ((q.upper.va - q.lower.va) * c + (q.upper.vb - q.lower.vb) * s));
            if u > 0.0 && rigid < 0.0 {
                let j = u / (2.0 * inv) * if u < p.slow { 1.0 } else { (dt / p.press_s).min(1.0) };
                for (d, g) in [(&mut q.upper, 1.0), (&mut q.lower, -1.0)] { d.vz += g * j / M; d.va += g * j * JINGLE_R * c / inertia; d.vb += g * j * JINGLE_R * s / inertia; }
            }
            q.upper.lies = 1.0; q.lower.lies = 1.0;
        }
        let mut calm = q.calm;
        // jingle on the wood, along the slot on both sides of the pin
        for (top, d) in [(false, &mut q.lower), (true, &mut q.upper)] {
            let g = if top { -1.0 } else { 1.0 }; let wall = z0 + if top { q.play } else { 0.0 };
            for side in [1.0, -1.0] { for out in [0.004, -0.004] {
                let x = side * SEAT; let (wall, v0) = (wall + x * la + out * lb, v0 + x * wa + out * wb); let depth = -g * (d.z + x * d.a + out * d.b - wall); if depth <= 0.0 { continue; }
                let inv = 1.0 / M + (x * x + out * out) / inertia; let push = 0.8 * depth / inv; d.z += g * push / M; d.a += g * push * x / inertia; d.b += g * push * out / inertia;
                let at = self.at_wood[2 * i + top as usize][(side < 0.0) as usize]; let u = -g * (d.vz + x * d.va + out * d.vb - v0); let row = speed(u); if u > CALM { calm = 0.0; }
                let u = u - g * self.ringing(2 * i + top as usize, &at, row, true).0;
                if u > 0.0 {
                let back = if u > 0.02 { p.back_wood } else { 0.0 }; let j = (1.0 + back) * u / (inv + self.give_wood[row]);
                let f = g * j / self.dt * self.step as f64; self.push(f, q.cos, q.sin);
                d.vz += g * j / M; d.va += g * j * x / inertia; d.vb += g * j * out / inertia;
                if u > QUIET { self.blows += 1; self.ring(2 * i + top as usize, g * j, &at, row, true); }
                }
                let u = -g * (d.vz + x * d.va + out * d.vb - v0);
                if u > 0.0 { let j = u / inv * if u < p.slow { 1.0 } else { (dt / p.press_s).min(1.0) }; d.vz += g * j / M; d.va += g * j * x / inertia; d.vb += g * j * out / inertia; let f = g * j / self.dt * self.step as f64; self.push(f, q.cos, q.sin); }
            } }
        }
        q.calm = calm;
        // moving the discs out of each other lifts them; that work comes out of their ringing, or the rattling would keep itself alive
        for (d, up) in [(2 * i, q.lower.z - fallen[0]), (2 * i + 1, q.upper.z - fallen[1])] {
            if up > 0.0 && self.awake[d] {
                let (re, im) = (&mut self.re[d], &mut self.im[d]); let mut e = [0f32; 8]; for k in 0..LANES { e[k % 8] += 0.5 * (re[k] * re[k] + im[k] * im[k]); }
                // (1 - x/2 for its root: x is small, or the ringing is nearly gone)
                let g = (1.0 - 0.5 * (M * G * self.lean * up) as f32 / e.iter().sum::<f32>().max(1e-20)).max(0.0); for k in 0..LANES { re[k] *= g; im[k] *= g; }
            }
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
        self.hq.fill(0.0); self.hv.fill(0.0); self.head_on = false; self.finger.on = false; self.press_f = 0.0; self.press = 0.0; self.knock = 0.0; self.sh = [0.0; 3]; self.shv = [0.0; 3]; self.force = [0.0; 3]; self.bow = [0.0; 4]; self.bowv = [0.0; 4]; self.bowf = [0.0; 4]; self.under_head = [0.0; 2]; self.rest();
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
        if s.art == Art::Extra(2) {
            // the head faces sideways; the other hand taps the holding hand near the wrist, at the root of the thumb. The thumb lies on the head's
            // side of the rim, so the blow goes along the drum's axis. The head is not touched
            self.lean = 0.25; self.knock_t = p.knock_t * v.powf(-0.2) * (1.0 + 0.03 * around(&mut self.rng)); self.knock = self.knock_t;
            self.knock_a = p.knock * v.powf(p.soft_knock) * (1.0 + 0.03 * around(&mut self.rng)) * std::f64::consts::PI / (2.0 * self.knock_t); return;
        }
        if s.in_roll || s.roll_interval > 0.0 {
            // the shake: the head upright, turned to and fro about the forearm like a door knob
            self.lean = 0.25; let len = s.roll_interval.clamp(0.02, 0.4); let far = v.powf(p.soft_shake) * (len * 16.7).min(1.6); self.side = -self.side; self.beat = len / std::f64::consts::PI;
            self.turn.swing(self.side * p.shake * far * (1.0 + p.uneven * around(&mut self.rng)).max(0.3), len, 0.12); return;
        }
        self.lean = p.lean.to_radians().cos(); self.press = 0.0;
        let b = s.beater; let at = (0.25 + 0.6 * s.position.clamp(0.0, 1.0)).max(0.0);
        self.place(at, b.radius_mm / 1000.0); self.stuck = at * self.radius / self.body.radius;
        // the fingertips are flesh: soft, and lossy; harder beaters stiffer
        self.finger = Finger { x: 0.0, v: p.speed * v.powf(p.soft) * (1.0 + 0.03 * around(&mut self.rng)), m: b.mass_g / 1000.0, k: 10f64.powf(5.0 + 3.5 * b.hardness), lambda: 0.6 * (1.0 - 0.8 * b.hardness), pad: p.pad * (1.0 - b.hardness).powi(4), on: true };
        let y: f64 = self.hq.iter().zip(&self.hw).zip(self.head).map(|((q, w), h)| q * w / (std::f64::consts::TAU * h.f as f64)).sum(); self.finger.x = -y;
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            Some(h) if h.level > 0.0 => { if self.thumb.is_none() { self.to_thumb = 0.0; self.wake(); } self.lean = 0.7; self.palm = 0.0; self.losses(); self.thumb = Some(h.level.min(1.0)); }
            _ => self.thumb = None,
        }
    }
    fn damp(&mut self) { self.palm = 1.0; self.losses(); }
    fn silence(&mut self) { self.turn = Path::default(); self.across = [0.0; 2]; self.way = [0.0; 2]; self.thumb = None; self.quiet(); }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        let p = self.p;
        // the thumb skips over the head: short presses, one after the other, round the edge
        if let Some(l) = self.thumb {
            self.to_thumb -= 1.0;
            if self.to_thumb <= 0.0 {
                self.slips = (self.slips + 1) % SLIPS; self.to_thumb += self.sr / (p.thumb * SLIPS as f64) * (1.0 + p.thumb_uneven * around(&mut self.rng)).max(0.3); self.thumb_at += 0.03 / SLIPS as f64;
                if self.press <= 0.0 && !self.finger.on { let part = if self.slips == 0 { 1.0 } else { p.slip }; let at = 0.86 + 0.03 * rnd(&mut self.rng); self.place(at, 0.009); self.stuck = at * self.thumb_at.cos();
                    self.press_f = part * p.thumb_force * l.powf(p.soft_thumb) * (1.0 + 0.25 * around(&mut self.rng)).max(0.2); self.press_t = p.thumb_t * (1.0 + 0.2 * rnd(&mut self.rng)); self.press = self.press_t; }
            }
        }
        if self.press > 0.0 { let f = self.press_f * (std::f64::consts::PI * self.press / self.press_t).sin(); self.press -= 1.0 / self.sr; self.head_force(f); let g = f * p.thumb_rub; self.force[0] -= g; self.force[2] -= g * self.thumb_at.sin(); self.force[1] -= g * self.thumb_at.cos(); }
        if self.knock > 0.0 {
            // hand and shell go down together, turning about the elbow: the far side goes farther than the grip
            let a = self.knock_a * (std::f64::consts::PI * self.knock / self.knock_t).sin(); self.knock -= 1.0 / self.sr; let r = self.body.radius;
            let f = self.heavy[0] * a * (1.0 + r / p.arm); self.force[0] -= f; self.force[1] += self.heavy[1] * a / p.arm;
            // the shell is pushed at the grip alone, so it bends
            for (x, b) in self.bowf.iter_mut().zip(around_rim(1.0, 0.0)) { *x -= f * b; }
        }
        if self.finger.on {
            let mut y = 0.0; let mut vy = 0.0; for k in 0..self.hq.len() { vy -= self.hv[k] * self.hw[k]; y -= self.hq[k] * self.hw[k] / (std::f64::consts::TAU * self.head[k].f as f64); }
            let f = &mut self.finger; let d = f.x - y;
            if d > 0.0 {
                // the force that holds at the end of this sample (Newton; a hard stick on the light head would run away otherwise)
                let h = 1.0 / self.sr; let k = f.k * (1.0 + f.lambda * (f.v - vy)).max(0.0) * d / (d + f.pad); let c = (1.0 / f.m + self.hw.iter().map(|w| w * w).sum::<f64>()) * h * h * k;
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
                if h.m == 2 || h.m == 3 { self.bowf[2 * (h.m as usize - 2)] += h.pull as f64 * p.bend * self.hq[k] / (std::f64::consts::TAU * h.f as f64); }
            }
            self.force[0] -= push; self.force[1] -= tilt / self.body.radius;
        }
        if self.n == 0 {
            self.n = self.step; let dt = self.dt; self.turn.step(dt); let (t, b) = (self.turn, self.beat);
            // the wrist nods and the elbow pushes a quarter of the way ahead of the turn: the arm goes round a little instead of straight to and fro
            self.across = [p.nod * b * t.v, p.nod * b * t.a]; self.way = [p.push * t.x + p.elbow * b * t.v, p.push * t.v + p.elbow * b * t.a];
            let (w, z) = (p.hold, p.hold_damp + self.palm * p.palm_hold / p.hold);
            let was = (self.shv[0], self.shv[1]);
            for k in 0..3 { let a = self.force[k] / self.step as f64 / self.heavy[k] - w * w * self.sh[k] - 2.0 * z * w * self.shv[k]; self.shv[k] += a * dt; self.sh[k] += self.shv[k] * dt; self.force[k] = 0.0; }
            for k in 0..4 {
                let w = std::f64::consts::TAU * self.body.bends[k / 2]; let a = self.bowf[k] / self.step as f64 / (0.375 * self.body.mass) - w * w * self.bow[k] - 2.0 * p.bend_damp * w * self.bowv[k];
                self.bowv[k] += a * dt; self.bow[k] += self.bowv[k] * dt; self.bowf[k] = 0.0;
            }
            // the head stays behind when the shell under it moves
            let (dz, dt1) = (self.shv[0] - was.0, (self.shv[1] - was.1) * self.body.radius);
            // (spread over the samples until the next look: all at once would sound at the looks' own rate, 16 kHz)
            let n = self.step as f64; self.under_head = [dz / n, dt1 / self.radius / n]; if dz.abs() > 1e-6 { self.head_on = true; }
            self.flow = self.squeeze / self.step as f32; self.squeeze = 0.0;
            self.count += 1;
            if self.count & 31 == 0 {
                let t = 32.0 * dt;
                for i in 0..self.body.pairs {
                    let q = self.pairs[i]; let (z0, v0) = self.shell(q.cos, q.sin);
                    if q.still { if v0.abs() > 2.0 * STILL { let d = Disc { z: z0 + self.home(i), vz: v0, lies: 1.0, ..Default::default() }; let q = &mut self.pairs[i]; q.lower = d; q.upper = d; q.still = false; q.since = 0; } continue; }
                    let slow = |d: &Disc| (d.vz - v0).abs().max(JINGLE_R * d.va.abs()).max(JINGLE_R * d.vb.abs()) < 0.03;
                    self.pairs[i].still = v0.abs() < STILL && slow(&q.lower) && slow(&q.upper) && (q.upper.z - z0 - self.home(i)).abs() < 1.0e-4 && (q.lower.z - z0 - self.home(i)).abs() < 1.0e-4 && q.calm > 0.03;
                }
                for d in 0..2 * self.body.pairs { if self.awake[d] {
                    let q = &self.pairs[d / 2]; let l = if d & 1 == 0 { q.lower.lies } else { q.upper.lies }; let g = (-p.lying * l * t).exp() as f32; let mut e = 0f32;
                    for k in 0..LANES { let (x, z) = (self.re[d][k] * g, self.im[d][k] * g); self.re[d][k] = x; self.im[d][k] = z; e += (x * x + z * z) * self.out[d][k] * self.out[d][k]; }
                    if e < 1e-13 { self.awake[d] = false; self.re[d] = [0.0; LANES]; self.im[d] = [0.0; LANES]; }
                } }
                if self.head_on { let e: f64 = self.hq.iter().zip(&self.hv).zip(&self.hp).map(|((q, v), p)| (q * q + v * v) * p * p).sum(); if e < 1e-13 && !self.finger.on && self.press <= 0.0 { self.head_on = false; self.hq.fill(0.0); self.hv.fill(0.0); } }
                let moves = self.turn.moving();
                let loud = std::mem::take(&mut self.loudest) > 6e-6;
                if loud || moves || self.finger.on || self.thumb.is_some() || self.press > 0.0 || self.knock > 0.0 { self.still = 0; } else { self.still += 1; if self.still > 24 { self.quiet(); return 0.0; } }
            }
        }
        for i in 0..self.body.pairs { let q = &mut self.pairs[i]; q.since += 1; if !q.still && q.since >= q.wait { self.pair(i); } }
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
    fn shake(vel: f64) -> Stroke { Stroke { in_roll: true, roll_interval: 1.0 / 16.7, ..st(Art::Hit, vel, 0) } }
    fn run(t: &mut Tambourine, secs: f64) -> Vec<f64> { (0..(secs * t.sr) as usize).map(|_| t.tick()).collect() }
    fn db(x: &[f64], sr: f64) -> f64 { 10.0 * (x.iter().map(|x| x * x).sum::<f64>() / sr + 1e-20).log10() }

    /// Strokes, shake and thumb roll grow with the strength, for every size, and the instrument sleeps afterwards.
    #[test]
    fn grows_with_velocity_and_sleeps() {
        for size in 0..3 { for way in 0..5 {
            let l: Vec<f64> = [0.15, 0.4, 0.7, 1.0].iter().map(|&v| {
                let mut t = Tambourine::new(size, SR); let mut o = vec![];
                match way {
                    3 => for _ in 0..12 { t.strike(shake(v)); o.extend(run(&mut t, 1.0 / 16.7)); },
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
    /// A blow on the holding hand: the jingles sound nearly as loud as when the head is struck, the head hardly at all.
    #[test]
    fn the_holding_hand_rings_the_jingles_alone() {
        for size in 0..3 {
            let l = |art, v, p: Params| { let mut t = Tambourine::with(size, SR, p); let mut o = vec![]; for _ in 0..4 { t.strike(st(art, v, 0)); o.extend(run(&mut t, 0.3)); } run(&mut t, 3.0); assert!(t.is_silent()); db(&o, SR) };
            let (head, jingles) = (Params { jingles: -200.0, air_level: 0.0, ..Params::default() }, Params { head: -200.0, ..Params::default() });
            let (c, a) = (Art::Hit, Art::Extra(2)); assert!(l(c, 0.8, head) > l(a, 0.8, head) + 12.0, "{size}"); assert!((l(c, 0.8, jingles) - l(a, 0.8, jingles)).abs() < 9.0, "{size}");
            let v: Vec<f64> = [0.15, 0.4, 0.7, 1.0].iter().map(|&v| l(a, v, Params::default())).collect(); assert!(v.windows(2).all(|w| w[1] > w[0] + 0.5) && v[3] > v[0] + 6.0, "{size} {v:?}");
        }
    }
    /// The palm on the head shortens its ringing.
    #[test]
    fn palm_stops_the_head() {
        let tail = |art| { let mut t = Tambourine::with(1, SR, Params { jingles: -200.0, air_level: 0.0, ..Params::default() }); t.strike(st(art, 0.7, 0)); let o = run(&mut t, 0.2); db(&o[4800..], SR) };
        let (open, palm) = (tail(Art::Hit), tail(Art::Muted)); assert!(open > palm + 10.0, "{open} {palm}");
    }
}
