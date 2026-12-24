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

use crate::cymbal_table::{Mode, M14, M16, M18, M20, RADII};
use crate::gran_cassa::{hertz_filter, vel_to_speed};
use crate::keymap::Art;
use crate::kind::Beater;
use crate::modal::contact_force;
use crate::model::{Hold, Model, Stroke};

/// modes per SIMD chunk; chunk 0 holds the rigid motions
const CH: usize = 16;
/// samples between two steps of the energy flow
const STEP: usize = 32;
const NB: usize = 48;
const HANDS: usize = 3;

/// Values that do not come from the shell's geometry (docs/SUSP_CYMBAL.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// the plate the table is for: radii of `Mode::w` (r / a), its thickness (m), and whether it has a cup (the Tamtam has none)
    pub radii: &'static [f32; 19], pub thick: f64, pub cup: bool,
    /// the usual spot (r / a) and the ends of the range at the strike positions 0 and 1; None: the cymbal's own (`Cymbal::radius`)
    pub spot: Option<[f64; 3]>,
    /// C: the beater's speed (m/s) at the highest velocity, and the exponent of its fall below; None: as on the other instruments
    pub speed: Option<[f64; 2]>,
    /// the way of the scratch (r / a), how its press sets in (s) and lets go (exponent; 0: as strong to the end)
    pub scrape_from: f64, pub scrape_to: f64, pub scrape_in: f64, pub scrape_fade: f64,
    /// D (fitted to the recordings' last seconds): loss without the air at 1 kHz (1/s) and its growth with frequency
    pub loss: f64, pub loss_exp: f64,
    /// C/D: relative pitch difference of a pair's two modes (standard deviation)
    pub split: f64,
    /// C: 0: the pairs' differences are spread about 0 (many beat slowly); 1: none is smaller than half of `split`
    pub split_even: f64,
    /// C: the same difference for the lowest pair with one nodal diameter, if not 0
    pub split_first: f64,
    /// C: how unevenly the modes are heard at one place in a room (0: as their mean over all places; 1: Rayleigh, a full reverberant field)
    pub uneven: f64,
    /// D: share of the radiation that a mode takes from its neighbours in frequency
    pub mix: f64,
    /// C: below 150 Hz a mode keeps its own radiation and borrows only this share of its neighbours' (power); 0: as above
    pub mix_low: f64,
    /// C: the cup's own modes (their motion is in the cup, which is stiff and turned smooth) keep their computed radiation, times this,
    /// and their pairs are further apart
    pub cup_g: f64, pub cup_p: f64, pub cup_split: f64,
    /// where the cup is struck (r / a)
    pub cup_r: f64,
    /// D: shares of a cup stroke's push that move the cup's own modes, and that get past its rim into the modes of the whole cymbal
    pub cup_in: f64, pub cup_out: f64,
    /// C: speed of a stroke on the cup beside one on the bow
    pub cup_speed: f64,
    /// D: how far the neighbours reach (ratio of frequencies)
    pub wide: f64,
    /// D (fitted to the decay above 8 kHz): most radiation loss of one mode (1/s). A flat smooth disc 1.4 mm thick would radiate
    /// its waves away within 0.1 s above 12 kHz (coincidence); the recordings ring there for a second
    pub g_max: f64,
    /// D (fitted to the swell of the roll): strength of the three-wave coupling (`plan`) and its growth with the frequencies
    pub flow: f64, pub flow_f: f64,
    /// C: strength of the four-wave coupling of a nearly flat plate (`drift`), 0 on a cymbal, whose curvature couples three waves
    pub flow4: f64,
    /// D: a mode passes on its energy at most this many times per period
    pub flow_max: f64,
    /// D (fitted to the strokes held by hand): a hand closed around the edge (kg/s), and how it grows with frequency (exponent)
    pub hand: f64, pub hand_f: f64,
    /// C: the hand covers this angle of the rim (rad): a pair's mode with a node under it rings on
    pub hand_min: f64, pub hand_w: f64, pub hand_mix: f64,
    /// C (fitted to the strokes held by hand): the hand that only lies on the rim while the cymbal is struck: at 1 kHz (kg/s), growth with frequency
    pub mute: f64, pub mute_f: f64,
    /// D: what is heard falls off above this (Hz, 24 dB/octave): all the recordings, also the one that reaches 20 kHz, do
    pub top_hz: f64,
    /// level only
    pub gain: f64,
    /// C: the second hand's place around the edge (rad): not exactly opposite, the cymbal would rock
    pub hands_apart: f64,
    /// the bow (A#) and the rubber ball (G#; of `Friction` it uses only place, size, `rest`, `rise`, `wander` and `steady`, the rest is in `ball_*`)
    pub bow: Friction, pub ball: Friction,
    /// the fingers that steady the edge under the bow (kg/s), and the pitch they are set for (Hz)
    /// the rubber ball (`roll_on`): effective mass (kg), handle and rubber (N/m), loss (kg/s); friction at rest and sliding; the weight of the hand (N)
    pub ball_m: f64, pub ball_k: f64, pub ball_d: f64, pub ball_high: f64, pub ball_low: f64, pub ball_n: f64,
    /// speed of the hand (m/s) at full strength; how much the ball digs in as it is pulled; how uneven the catches are
    pub ball_v: f64, pub ball_sway: f64, pub ball_dig: f64, pub ball_rough: f64,
    /// time the rubber takes to give (s); level of its push on the metal, and of the cymbal moving as a whole
    pub ball_soft: f64, pub ball_push: f64, pub ball_thud: f64,
    pub finger: f64,
    /// C: the hand that closes on the edge when the bow has left it (kg/s)
    pub bow_off: f64, pub bow_hz: f64,
    /// D: the bowed figure (a wave running round the rim, slower than sound) is heard less than `mix` gives it
    pub bow_heard: f64,
    /// C/D: the edge as part of the whole cymbal under the bow: effective mass (kg), frequency (Hz) and loss (share of critical) of its tilting on the felts of the stand
    pub tilt_m: f64, pub tilt_hz: f64, pub tilt_d: f64,
    /// the stick of the stroke on the edge (D): its own bending vibration, level only
    pub stick_gain: f64,
    /// D: loss of its bending in the hand and the wood (loss factor); C: where it is struck (share of its length)
    pub stick_eta: f64, pub stick_at: f64,
    /// D: speed of the stroke on the edge against a plain stroke: a light one, with a short movement
    /// C: and hardness of its contact: the side of the shoulder gives more than the tip
    pub edge_speed: f64, pub edge_h: f64,
    /// C: 1 = the edge stroke is heard with each mode's own computed radiation, 0 = with the averaged one of `mix`
    pub edge_pure: f64,
    /// what the shoulder weighs there with the hand behind it (g), and the radius of the contact (mm)
    pub edge_m: f64, pub edge_rc: f64,
    /// D: from this speed of the stick on (m/s) the thin rim bites into the wood and the contact gets no stiffer: a harder blow
    /// lasts as long as this one (stiffness ~ speed^((1 - alpha) x this): 1 = the elastic part alone, 2 = with the damping, which grows with the speed; 0 = no bite)
    pub edge_bite: f64, pub edge_wood: f64,
    /// C: how long the shaft leans on the rim after the blow (s), and its loss against the turning of the rim there (kg m2/s)
    pub edge_stay: f64, pub edge_rub: f64,
    /// C: share of that blow across the plate (the stick meets the rim from the side, nearly in its plane, where it does not yield);
    /// half the thickness of the edge (m): the lever by which the blow in the plane bends the rim
    pub edge_tilt: f64, pub edge_half: f64,
    /// C/D: where the hand holds the stick (share of its length from the butt) and its loss there (kg/s)
    pub grip_at: f64, pub grip: f64,
    /// the scratch (G): speed of the tip at the softest stroke (m/s; the strongest is four times as fast), push of one groove at 1 m/s (N s, level only), unevenness of the grooves
    pub scrape_v: f64, pub scrape_imp: f64, pub scrape_rough: f64,
    /// C: distance of the bumps (m)
    pub scrape_step: f64,
    /// how long one push lasts (s)
    pub scrape_t: f64,
    /// C: pushes slower than this move the beater in the hand instead of the metal (s)
    pub scrape_give: f64,
}

/// Something drawn over the metal: dry friction that falls with the sliding speed, mu(v) = low + (high - low) e^(-fall |v|),
/// so that it sticks and slips (docs/SUSP_CYMBAL.md §4.1).
#[derive(Clone, Copy, Debug)]
pub struct Friction {
    pub high: f64, pub low: f64, pub fall: f64,
    /// the friction follows the sliding speed with this delay (s): it depends on the heat of the contact
    pub lag: f64,
    /// unevenness of the friction (rosin on the hair, dust on the ball), changing within about 0.3 ms
    pub rough: f64,
    /// pressure (N) and speed (m/s) at full strength
    pub press: f64, pub speed: f64,
    /// contact radius (mm), place (r / a) and the way it travels from there and back
    pub rc: f64, pub r: f64, pub travel: f64,
    /// share of the motion and the force across the plate (the bow moves across it, the ball along it, leaning)
    pub lean: f64,
    /// what gives way between the hand and the contact (kg, N/m, kg/s)
    pub m: f64, pub k: f64, pub d: f64,
    /// loss where it rests on the metal (kg/s); time the hand takes to full strength (s); unsteadiness of the hand (standard deviation, within about 0.1 s)
    pub rest: f64, pub rise: f64, pub wander: f64,
    /// C: the free hand that steadies the rim meanwhile, as a share of `hand`
    pub steady: f64,
    /// level only: louder than it is beside the strokes (pressure and speed times this, `fall` divided: the same motion)
    pub loud: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { radii: &RADII, thick: 0.9e-3, cup: true, spot: None, speed: None, scrape_from: 0.30, scrape_to: 0.95, scrape_in: 0.07, scrape_fade: 0.7, loss: 0.55, loss_exp: 0.66, split: 0.002, split_even: 0.0, split_first: 0.0, uneven: 0.0, mix: 0.8, mix_low: 0.0, cup_g: 1.4, cup_p: 1.4, cup_split: 0.013, cup_r: 0.25, cup_in: 0.057, cup_out: 0.067, cup_speed: 0.82, wide: 1.4, g_max: 0.31, flow: 2.7e5, flow_f: -0.52, flow4: 0.0, flow_max: 0.72, hand: 14.0, hand_f: 0.0, hand_w: 0.35, hand_mix: 0.6, hand_min: 0.5, mute: 5.0, mute_f: 0.2, top_hz: 13500.0, gain: 0.021, hands_apart: 2.4, stick_gain: 0.286, stick_eta: 0.009, stick_at: 0.754, edge_speed: 1.57, edge_h: 0.849, edge_pure: 1.0, edge_bite: 1.71, edge_wood: 2.0, edge_m: 18.0, edge_rc: 23.3, edge_stay: 0.1, edge_rub: 2.94e-4, edge_tilt: 0.0, edge_half: 2.5e-3, grip_at: 0.39, grip: 27.0, scrape_v: 0.16, scrape_step: 0.03e-3, scrape_imp: 1.8e-4, scrape_rough: 1.0, scrape_t: 9.0e-5, scrape_give: 1.2e-4, ball_m: 0.03, ball_k: 3.0e4, ball_d: 14.0, ball_high: 1.5, ball_low: 0.735, ball_n: 6.0, ball_v: 0.0485, ball_sway: 0.13, ball_dig: 0.29, ball_rough: 0.054, ball_soft: 8.0e-5, ball_push: 77.0, ball_thud: 0.0,
            finger: 30.0, bow_off: 1.5, bow_hz: 760.0, bow_heard: 0.0069, tilt_m: 0.33, tilt_hz: 4.0, tilt_d: 0.3,
            bow: Friction { high: 1.18, low: 0.29, fall: 3.0, lag: 1.5e-5, rough: 0.12, press: 3.6, speed: 0.8, rc: 8.0, r: 1.0, travel: 0.0, lean: 1.0, m: 0.01, k: 1.0e5, d: 20.0, rest: 0.0, rise: 0.7, wander: 0.6, steady: 0.0, loud: 2.5 },
            ball: Friction { high: 0.0, low: 0.0, fall: 0.0, lag: 1.0, rough: 0.0, press: 1.0, speed: 1.0, rc: 12.0, r: 0.69, travel: 0.18, lean: 1.0, m: 1.0, k: 0.0, d: 0.0, rest: 2.45, rise: 0.12, wander: 0.08, steady: 0.05, loud: 1.0 } }
    }
}

/// Contact of a beater with the thin edge: exponent 3 (soft felt) .. 1.5 (Hertz, wood and metal), force at 3 mm (N).
fn contact(b: &Beater) -> (f64, f64, f64) {
    let h = b.hardness.clamp(0.0, 1.0);
    let alpha = (3.0 - 1.67 * h).max(1.5);
    let f3 = 10f64.powf(0.7 + 2.0 * h + 3.8 * (h - 0.45).max(0.0));
    (f3 / 3e-3f64.powf(alpha), alpha, (b.mass_g * 1e-3).max(1e-3))
}

/// Two bands i, j that feed the bands k, k + 1 (shares b, a). With the strength w of the coupling: p = b w fs, q = a w fs (what
/// k and k + 1 gain), u = w fi, v = w fj (what i and j get back).
#[derive(Clone, Copy)]
struct Triad { i: u8, j: u8, k: u8, a: f64, b: f64, p: f64, q: f64, u: f64, v: f64 }

struct Hand { on: bool, phi: Vec<f32>, x: f64, v: f64, k: f64, alpha: f64, m: f64, c: f64, d_prev: f64, f: f64, age: u32, off: u32 }
impl Hand {
    /// no memory is taken
    fn empty() -> Self { Hand { on: false, phi: Vec::new(), x: 0.0, v: 0.0, k: 0.0, alpha: 1.5, m: 0.05, c: 0.0, d_prev: 0.0, f: 0.0, age: 0, off: 0 } }
    fn touch(&self) -> Touch { Touch { x: self.x, v: self.v, d_prev: self.d_prev, f: self.f, age: self.age, off: self.off } }
    fn put(&mut self, t: Touch) { self.on = true; self.x = t.x; self.v = t.v; self.d_prev = t.d_prev; self.f = t.f; self.age = t.age; self.off = t.off; }
}

/// A metal tip drawn across the grooves (articulation G): a push and a pull per groove, while it moves outward.
/// `t`: time since the start, `up`: the key was released, `lift`: 1 on the metal .. 0 off it.
#[derive(Clone, Copy, Default)]
struct Scrape { left: u32, all: u32, next: f64, every: f64, r: f64, dr: f64, imp: f64, push: f32, slow: f32, t: f64, up: bool, lift: f64 }

/// The stick's own bending vibration in the stroke on the edge: a hickory rod free at both ends (as in the Snare Drum and the
/// Tomtom), which touches the cymbal with its shoulder. Heard as a short click.
#[derive(Clone, Copy)]
struct Rod { on: u32, hand: usize, y: [f64; 5], v: [f64; 5], c: [f64; 5], s: [f64; 5], w: [f64; 5], phi: [f64; 5], out: [f64; 5] }
impl Rod {
    fn new(p: &Params, sr: f64) -> Rod {
        let (l, d, e, rho) = (0.372, 0.0163, 16.5e9f64, 820.0f64); // the length without the tapered tip, m, Pa, kg/m3 (hickory: Wood Handbook)
        let mass = rho * std::f64::consts::PI * d * d / 4.0 * l;
        let mut q = Rod { on: 0, hand: 0, y: [0.0; 5], v: [0.0; 5], c: [0.0; 5], s: [0.0; 5], w: [0.0; 5], phi: [0.0; 5], out: [0.0; 5] };
        for (i, b) in [4.7300f64, 7.8532, 10.9956, 14.1372, 17.2788].into_iter().enumerate() {
            // a thick rod also shears: Timoshenko's correction, shear modulus of the wood about E / 18
            let w = (b / l).powi(2) * d / 4.0 * (e / rho).sqrt() / (1.0 + (b * d / 4.0 / l).powi(2) * (1.0 + 18.0 / 0.85)).sqrt();
            let g = (b.cosh() - b.cos()) / (b.sinh() - b.sin());
            let shape = |at: f64| { let x = b * at; (x.cosh() + x.cos() - g * (x.sinh() + x.sin())) / mass.sqrt() };
            let a = (-0.5 * (p.stick_eta * w + p.grip * shape(p.grip_at).powi(2)) / sr).exp();
            q.w[i] = w; q.c[i] = a * (w / sr).cos(); q.s[i] = a * (w / sr).sin();
            q.phi[i] = shape(p.stick_at);
            // a thin rod radiates as a dipole: pressure grows with the square of the frequency
            q.out[i] = p.stick_gain * (w / 1e4).powi(2) * if i % 2 == 0 { 1.0 } else { -1.0 };
        }
        q
    }
}

/// The bow or the ball at work.
struct Rub { on: bool, held: bool, art: u8, f: Friction, want: f64, level: f64, lift: f64, phi: Vec<f32>, cv: f64, ang: f64, way: f64, u: f64, x: f64, slow: f64, dust: f64, sway: f64, tilt: (f64, f64), stuck: bool, grip: f64, n1: f64, n2: f64, n0: f64, count: u32 }

/// the plate at the start of a step that was run ahead (`run_ahead`)
#[derive(Default)]
struct Back { y: Vec<f32>, v: Vec<f32>, dy: Vec<f32>, dv: Vec<f32>, scr: Vec<f32>, scrape: Scrape, rng: u64, flowing: bool, top: usize, hand: Option<(usize, Touch)> }
/// what changes in a `Hand` from sample to sample
#[derive(Clone, Copy, Default)]
struct Touch { x: f64, v: f64, d_prev: f64, f: f64, age: u32, off: u32 }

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
    per: [f64; NB], triads: Vec<Triad>, losses: Vec<[f64; 64]>, // losses[j][i]: what the band i loses per n of the band j
    dy: Vec<f32>, dv: Vec<f32>, hann: [f32; STEP], soft: usize, // modes below 4 kHz (chunks) take their pushes spread over the step, turning with them
    loud: Vec<f32>, // per chunk: the largest squared level of a mode
    rho: Vec<f32>, // per chunk: loss of amplitude per sample to the flow
    top: usize, tick: usize, hands: [Hand; HANDS], turn: usize, scrape: Scrape, scr: Vec<f32>, rub: Rub, fing: Vec<f32>,
    light: bool, edge3: Vec<f32>, // the hand only lies on the rim (a muted stroke); its hold on each mode
    own: Vec<f32>, // 1: takes part in the flow, 0: a mode of the cup (stiff and strongly curved: it hardly meets the plate's waves)
    press: (f64, f64), // a hand or mallet pressed on the rim: how hard now, and where it is heading (0..1; the Tamtam's CC64)
    steadied: bool, // the free hand on the rim beside the ball: until the next stroke
    sung: Vec<(usize, f32)>, // the modes the bow makes sing, and how loud they are heard otherwise
    pure: Vec<f32>, // each mode's computed sound / the averaged one in `out`
    leans: u32, bent: Vec<f32>, // samples for which the stick still leans on the edge, and the squared slope of each mode there
    bowed: bool, // the bow has left the edge and the hand has closed on it: until the next stroke
    pub(crate) met: bool, // the other plate of a pair touches this one (`piatti`)
    fingers: bool, // the fingers on the edge for the bow: until the next stroke
    thin: f64, // the bow's and the ball's sound is louder than its motion (`Friction::loud`): the flow follows the motion
    tmp: Vec<f32>, rod: Rod,
    hand_on: bool, silent: bool, flowing: bool, rng: u64,
    /// the flow was found negligible and nothing has struck the plate since: energies only fall, so it stays negligible
    calm: bool,
    /// the sound of the modes above 4 kHz (chunks `soft`..`top`) is worked out `STEP` samples ahead (`foresee`); their `y` and `v`
    /// then stand where they were at the start of these samples
    foresight: bool, ahead: bool, next: [f32; STEP],
    widths: [(f64, Vec<f32>); 2], // `keep_width`: contact radius (m), the modes' share
    alone: bool, ran: bool, low: [f64; STEP], back: Back, // `run_ahead`: allowed, done for this step, its sound, the way back
}

/// the lanes of chunk `i` (as arrays, so that the compiler sees whole chunks)
#[inline(always)]
fn lanes(x: &[f32], i: usize) -> &[f32; CH] { x[i * CH..(i + 1) * CH].try_into().unwrap() }
#[inline(always)]
fn lanes_mut(x: &mut [f32], i: usize) -> &mut [f32; CH] { (&mut x[i * CH..(i + 1) * CH]).try_into().unwrap() }

fn rnd(r: &mut u64) -> f64 { *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; (*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }

impl Cymbal {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, Params::default()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        Self::plate(match size { 0 => M16, 1 => M18, 2 => M20, _ => M14 }, size, 1.0, sr, p)
    }
    /// Any plate from a table of modes, all its pitches times `tune` (the Piatti's two plates; `size` also seeds the unevenness).
    pub(crate) fn plate(table: (f32, f32, &'static [Mode]), size: u8, tune: f64, sr: f64, p: Params) -> Self {
        let (mass, a, md) = table;
        let (mass, a, dt) = (mass as f64, a as f64, 1.0 / sr);
        let mut rng = 0x9E37_79B9_7F4A_7C15u64 ^ ((size as u64 + 1) << 32);
        // (table entry, f, cos n phi0, sin n phi0)
        let mut l: Vec<(u32, f64, f64, f64)> = vec![];
        let in_cup = |e: u32| { let m = &md[e as usize]; p.cup && m.f > 1000.0 && m.w[0].abs() > 1.7 * m.w[RADII.len() - 1].abs() };
        for (i, m) in md.iter().enumerate() {
            let f = m.f as f64 * tune; let split = if in_cup(i as u32) { p.cup_split } else { p.split };
            if m.n == 0 { l.push((i as u32, f, 1.0, 0.0)); continue; }
            let g = (0..4).map(|_| rnd(&mut rng)).sum::<f64>() * 0.866; // near-normal, variance 1
            let g = if p.split_even > 0.0 { g + p.split_even * ((0.5 + 0.5 * g.abs()).copysign(g) - g) } else { g };
            let (split, g) = if p.split_first > 0.0 && m.n == 1 && !md[..i].iter().any(|m| m.n == 1) { (p.split_first, 1.0) } else { (split, g) };
            let t = rnd(&mut rng) * std::f64::consts::PI;
            l.push((i as u32, f * (1.0 + 0.5 * split * g), t.cos(), t.sin()));
            l.push((i as u32, f * (1.0 - 0.5 * split * g), -t.sin(), t.cos()));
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
            nd: vec![0; n], c0: z(), s0: z(), w: vec![1.0; n], edge2: z(), fing: z(), light: false, press: (0.0, 0.0), edge3: z(), own: vec![1.0; n], met: false, fingers: false, pure: z(), leans: 0, bent: z(), bowed: false, sung: vec![], steadied: false, thin: 1.0, tmp: z(), rod: Rod::new(&p, sr), nb: 0, b0: [0; NB + 1], fc: [0.0; NB], df: [0.0; NB],
            per: [0.0; NB], triads: vec![], losses: vec![], dy: vec![], dv: vec![], soft: 0, hann: std::array::from_fn(|i| 1.0 - (tau * (i as f64 + 0.5) / STEP as f64).cos() as f32), loud: vec![], rho: vec![0.0; n / CH], top: 0, tick: 0,
            hands: std::array::from_fn(|_| Hand { on: false, phi: z(), x: 0.0, v: 0.0, k: 0.0, alpha: 1.5, m: 0.05, c: 0.0, d_prev: 0.0, f: 0.0, age: 0, off: 0 }),
            turn: 0, scrape: Scrape::default(), scr: z(),
            rub: Rub { on: false, held: false, art: 0, f: p.bow, want: 0.0, level: 0.0, lift: 0.0, phi: z(), cv: 0.0, ang: 0.0, way: 0.0, u: 0.0, x: 0.0, slow: 0.0, dust: 0.0, sway: 0.0, tilt: (0.0, 0.0), stuck: true, grip: 1.0, n1: 0.0, n2: 0.0, n0: 0.0, count: 0 }, hand_on: false, silent: true, flowing: false, rng, calm: false, foresight: false, ahead: false, next: [0.0; STEP], widths: [(-1.0, vec![]), (-1.0, vec![])], alone: false, ran: false, low: [0.0; STEP], back: Back::default(),
        };
        // the cymbal as a whole on its felts: up and down, and tilting about two axes
        for (k, (f, nd, c0, s0)) in [(2.5, 0u16, 1.0, 0.0), (1.2, 1, 1.0, 0.0), (1.3, 1, 0.0, 1.0)].into_iter().enumerate() {
            q.set(k, tau * f, 3.0, 0.0, nd, c0, s0); q.edge2[k] = ((if nd == 0 { 1.0 } else { 2.0 }) / mass) as f32;
            q.w[k] = tau * f; q.src[k] = u32::MAX - 1 - nd as u32;
        }
        for (i, &(e, f, c0, s0)) in l.iter().enumerate() {
            let k = CH + i; let m = &md[e as usize];
            let g = (1.0 - p.mix) * rad(e).0 + p.mix * g2[i] + p.loss * (f / 1000.0).max(0.2).powf(p.loss_exp); // the felts keep the slowest modes from ringing longer
            let heard = if p.mix_low > 0.0 && f < 150.0 { rad(e).1 + p.mix_low * p2[i] } else { (1.0 - p.mix) * rad(e).1 + p.mix * p2[i] };
            let o = heard.sqrt() * if m.p < 0.0 { -1.0 } else { 1.0 };
            let (g, o) = if in_cup(e) { (p.cup_g * m.g as f64 + p.loss * (f / 1000.0).powf(p.loss_exp), p.cup_p * m.p as f64) } else { (g, o) };
            if in_cup(e) { q.own[k] = 0.0; }
            // what is heard of a mode at one place: its direct sound and the room's reflections, each with its own phase
            let o = if p.uneven > 0.0 { let x = (-(0.5 + 0.5 * rnd(&mut rng)).max(1e-3).ln()).sqrt(); o * (1.0 + p.uneven * ((f - 150.0) / 300.0).clamp(0.0, 1.0) * (x - 1.0)) } else { o };
            q.src[k] = e; q.set(k, tau * f, g, o, m.n, c0, s0); q.pure[k] = (rad(e).1.sqrt() / o.abs().max(1e-12)) as f32;
            let here = 1.0 + { let x = m.n as f64 * p.hand_w; if m.n == 0 { 0.0 } else { x.sin() / x } } * { let x = c0.atan2(s0); (2.0 * x).cos() };
            q.fing[k] = ((0.9 * edge(e) + 0.1 * w2[i]) * here) as f32; // finger tips: small, on the very rim
            let here = here.max(p.hand_min); // the soft hand has no sharp border
            q.edge3[k] = (((1.0 - p.hand_mix) * edge(e) + p.hand_mix * w2[i]) * here) as f32 * (f / 1000.0).max(0.2).powf(p.mute_f) as f32;
            q.edge2[k] = (((1.0 - p.hand_mix) * edge(e) + p.hand_mix * w2[i]) * here) as f32 * (f / 1000.0).max(0.2).powf(p.hand_f) as f32;
        }
        // on the 14" the figure near 760 Hz sounds mostly at its third partial (2.3 kHz): the fingers are set for the next one
        let bow_hz = if size == 3 { 1.25 * p.bow_hz } else { p.bow_hz };
        // Fingers at two places of the edge where the wanted figure has a node stop the others (as when a plate is bowed)
        let rim = l.iter().filter(|m| md[m.0 as usize].n > 0).map(|m| (edge(m.0), (m.1 / bow_hz).ln().abs(), md[m.0 as usize].n)).filter(|m| m.1 < 0.12);
        let nb = rim.fold((0.0, 1), |b, m| { let v = m.0 * (1.0 - m.1 * 4.0); if v > b.0 { (v, m.2) } else { b } }).1 as f64;
        for k in CH..n { if q.src[k] == u32::MAX { continue; } let x = q.nd[k] as f64 * std::f64::consts::PI / nb; q.fing[k] *= ((5.5 * x).cos().powi(2) + (3.5 * x).cos().powi(2) + 0.002) as f32; // + a little: a finger is no point
            if q.nd[k] as f64 == nb && (q.w[k] / tau / bow_hz).ln().abs() < 0.12 && edge(q.src[k]) > 0.8 * l.iter().filter(|m| md[m.0 as usize].n as f64 == nb).map(|m| edge(m.0)).fold(0.0, f64::max) { q.sung.push((k, q.out[k])); }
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

    /// bending waves shorter than the contact push less
    fn width(&self, k: usize, rc: f64) -> f32 { let kb = (self.w[k] * 0.92 / self.p.thick * 1e-3).sqrt(); hertz_filter(kb * rc) as f32 }
    /// keeps `width` of all modes for this contact (0: the beater's, 1: the scratch's) until another one comes (only where there is room: `stand_alone`)
    fn keep_width(&mut self, i: usize, rc: f64) {
        if self.widths[i].1.is_empty() || self.widths[i].0 == rc { return; }
        let mut q = std::mem::take(&mut self.widths[i].1);
        for (k, x) in q.iter_mut().enumerate() { *x = self.width(k, rc); }
        self.widths[i] = (rc, q);
    }

    /// each mode's displacement at (r / a, angle), for a contact of radius `rc` (m), into `into`
    fn shape(&self, r: f64, ang: f64, rc: f64, into: &mut [f32]) {
        let radii = self.p.radii;
        let i = radii.partition_point(|&x| (x as f64) <= r).clamp(1, RADII.len() - 1);
        let t = ((r - radii[i - 1] as f64) / (radii[i] - radii[i - 1]) as f64).clamp(0.0, 1.0) as f32;
        let mut cs = [(0f32, 0f32); 256];
        for (n, c) in cs.iter_mut().enumerate() { let x = n as f64 * ang; *c = (x.cos() as f32, x.sin() as f32); }
        let m0 = (self.edge2[0] as f64).sqrt() as f32;
        let known = self.widths.iter().find(|w| w.0 == rc).map(|w| &w.1);
        for k in 0..self.n {
            let e = self.src[k];
            let w = if e == u32::MAX { 0.0 } else if e == u32::MAX - 1 { m0 } else if e == u32::MAX - 2 { 2.0 * m0 * r as f32 } else {
                let m = &self.md[e as usize]; (m.w[i - 1] + t * (m.w[i] - m.w[i - 1])) * if let Some(q) = known { q[k] } else { self.width(k, rc) }
            };
            let (c, s) = cs[self.nd[k] as usize];
            into[k] = w * (c * self.c0[k] + s * self.s0[k]);
        }
    }

    /// 0 = the cup's shoulder, 0.5 = the usual spot just inside the edge, 1 = the very edge
    fn radius(&self, p: f64) -> f64 { let p = p.clamp(0.0, 1.0);
        if let Some([a, b, c]) = self.p.spot { return if p < 0.5 { a + (b - a) * 2.0 * p } else { b + (c - b) * (2.0 * p - 1.0) }; }
        if p < 0.5 { 0.3 + 1.36 * p } else { 0.98 + 0.04 * (p - 0.5) } }

    fn wake(&mut self) { self.silent = false; self.calm = false; self.top = self.n / CH; }

    fn turns(&mut self) {
        let hand = if self.hand_on && !self.light { (0.5 * self.p.hand * self.dt) as f32 } else { 0.0 };
        let mute = if self.hand_on && self.light { (0.5 * self.p.mute * self.dt) as f32 } else { 0.0 };
        let finger = if self.fingers { (self.p.finger * self.dt) as f32 } else { 0.0 };
        let mute = mute + if self.bowed { (0.5 * self.p.bow_off * self.dt) as f32 } else { 0.0 };
        let hand = hand + (0.5 * self.p.hand * self.press.0 * self.dt) as f32;
        let hand = hand + if self.steadied { (0.5 * self.p.hand * self.rub.f.steady * self.dt) as f32 } else { 0.0 };
        let rest = if self.rub.on { (0.5 * self.rub.f.rest * self.dt) as f32 } else { 0.0 };
        let lean = if self.leans > 0 { (self.p.edge_rub * self.dt) as f32 } else { 0.0 };
        for c in 0..self.top {
            let r = self.rho[c];
            let (rate, edge2, edge3, fing, phi, bent, own) = (lanes(&self.rate, c), lanes(&self.edge2, c), lanes(&self.edge3, c), lanes(&self.fing, c), lanes(&self.rub.phi, c), lanes(&self.bent, c), lanes(&self.own, c));
            let mut g = [0f32; CH];
            for k in 0..CH {
                let l = rate[k] + hand * edge2[k] + mute * edge3[k] + finger * fing[k] + rest * phi[k] * phi[k] + lean * bent[k] + r * own[k];
                g[k] = 1.0 - l * (1.0 - 0.5 * l); // e^-l for a small l
            }
            let (co, si) = (lanes(&self.c, c), lanes(&self.s, c));
            let cd = lanes_mut(&mut self.cd, c); for k in 0..CH { cd[k] = co[k] * g[k]; }
            let sd = lanes_mut(&mut self.sd, c); for k in 0..CH { sd[k] = si[k] * g[k]; }
        }
    }

    /// One step of the energy flow: the kinetic equation of three-wave coupling. A curved shell couples its modes
    /// quadratically: two waves f_i, f_j feed a third at f_i + f_j, and it can fall apart into them again. With n = energy
    /// per mode / f, every triad moves W (n_i n_j - n_k (n_i + n_j)); the energy is kept, and equal energy in all modes
    /// is at rest. The gains and losses are then given to the modes: a loss of amplitude and pushes of random sign.
    fn cascade(&mut self) {
        // another plate touches this one: the flow waits (see below), and neither the losses nor the modes that sound change
        if self.met && !self.flowing { return; }
        let nb = self.nb; let mut e = [0f64; NB]; let mut last = 0; let mut sum = 0.0; let mut heard = 0.0;
        for i in 0..nb {
            let (k0, k1) = (self.b0[i] * CH, (self.b0[i + 1].min(self.top) * CH).max(self.b0[i] * CH));
            let (mut s, mut all) = ([0f32; CH], [0f32; CH]);
            for ((y, v), w) in self.y[k0..k1].chunks_exact(CH).zip(self.v[k0..k1].chunks_exact(CH)).zip(self.own[k0..k1].chunks_exact(CH)) { for l in 0..CH { let x = y[l] * y[l] + v[l] * v[l]; all[l] += x; s[l] += w[l] * x; } }
            e[i] = 0.5 * s.iter().map(|&x| x as f64).sum::<f64>(); let h = 0.5 * all.iter().map(|&x| x as f64).sum::<f64>() * self.loud[self.b0[i]] as f64; heard += h; if h > 1e-13 { last = i; } sum += e[i];
        }
        let busy = self.hands.iter().any(|h| h.on) || self.scrape.left > 0 || self.rub.on || self.met;
        if heard < 1e-12 && !busy {
            self.y.fill(0.0); self.v.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); self.flowing = false; self.silent = true; return;
        }
        if !busy {
            // whole chunks at rest: far below hearing, and before their numbers become too small to compute quickly
            for ((y, v), &o) in self.y.chunks_exact_mut(CH).zip(self.v.chunks_exact_mut(CH)).zip(&self.loud) {
                let (y, v): (&mut [f32; CH], &mut [f32; CH]) = (y.try_into().unwrap(), v.try_into().unwrap());
                let mut e = [0f32; CH];
                for l in 0..CH { let keep = if y[l].abs() + v[l].abs() < 1e-12 { 0.0 } else { 1.0 }; y[l] *= keep; v[l] *= keep; e[l] = y[l] * y[l] + v[l] * v[l]; }
                let s: f32 = e.iter().sum();
                if s > 0.0 && (s < 1e-18 || s < 1e-7 && s * o < 1e-16) { y.fill(0.0); v.fill(0.0); }
            }
        }
        let (mut n, mut lo, mut ga) = ([0f64; 64], [0f64; 64], [0f64; 64]);
        for i in 0..nb { n[i] = e[i] * self.per[i]; }
        let calm = self.calm && !busy;
        if !calm {
            // the losses are linear in n: one matrix
            for (j, col) in self.losses.iter().enumerate().take(nb) { let x = n[j]; for l in 0..64 { lo[l] += col[l] * x; } }
            // `& 63`: always true, and the compiler then knows that the index is in range
            for t in &self.triads {
                let (i, j, k) = (t.i as usize & 63, t.j as usize & 63, t.k as usize & 63); let k1 = (k + 1) & 63;
                let (x, y) = (n[i], n[j]);
                let up = x * y; let dn = (x + y) * (t.b * n[k] + t.a * n[k1]);
                ga[k] += t.p * up; ga[k1] += t.q * up;
                ga[i] += t.u * dn; ga[j] += t.v * dn;
            }
        }
        let (l4, g4) = if self.p.flow4 > 0.0 && !calm { self.drift(&e) } else { ([0f64; NB], [0f64; NB]) };
        for i in 0..nb { ga[i] += g4[i]; }
        if self.thin < 1.0 { for x in lo.iter_mut().chain(&mut ga) { *x *= self.thin; } }
        let dt = STEP as f64 * self.dt; let mut most = 0f64; let (mut kept, mut gain, mut lost) = (0.0, 0.0, 0.0);
        // beyond the last band: gone (the loss there is fast)
        lost += ga[nb];
        for i in 0..nb {
            // the loss coefficients of t.b / t.a above are per n: turn them into rates of the energy
            let l = lo[i] * self.per[i] + l4[i]; let q = 1.0 / (1.0 + l / (self.p.flow_max * self.fc[i] * dt).min(0.5)); // and at most a third of it per step
            lo[i] = l * q; ga[i] *= q; most = most.max(lo[i]);
            kept += e[i] / (1.0 + lo[i]); gain += ga[i] / (1.0 + lo[i]);
        }
        // While a beater is at the cymbal the flow waits: pushes would move the cymbal against it and the contact would turn
        // that into energy from nowhere. (The contact is short against the flow.)
        // Under the bow, the ball and in their ring it waits too: the motion is regular, and pushes of random sign would only blur the pitch.
        if most < 1e-6 || self.met || self.fingers || self.steadied || self.hand_on || self.hands.iter().any(|h| h.on) {
            if self.flowing { self.flowing = false; self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); }
            let keep = self.b0[(last + 1).min(nb)]; if !busy && keep < self.top { for k in keep * CH..self.top * CH { self.y[k] = 0.0; self.v[k] = 0.0; } self.top = keep; }
            self.calm = most < 1e-6 && !busy;
            if !calm { self.turns(); } return;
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
                for ((((dy, dv), y), v), w) in self.dy[k0..k1].iter_mut().zip(&mut self.dv[k0..k1]).zip(&self.y[k0..k1]).zip(&self.v[k0..k1]).zip(&self.own[k0..k1]) {
                    let (p, q) = (w * a * num(), w * a * num()); *dy = p; *dv = q; after += w * ((y + p) * (y + p) + (v + q) * (v + q));
                }
            } else { for ((y, v), w) in self.y[k0..k1].iter_mut().zip(&self.v[k0..k1]).zip(&self.own[k0..k1]) { *y += w * amp * num(); after += w * (*y * *y + *v * *v); } }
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
    /// Four-wave coupling (a flat plate stretches when it bends: Foeppl-von Karman): energy per mode E drifts from band to band as
    /// dE/dt = d/df (f E^2 dE/df) (Humbert, Josserand, Touze, Cadot 2016), steeply falling at its upper end, a front that climbs.
    /// Returns for one step the share each band gives away and the energy it receives.
    fn drift(&self, e: &[f64; NB]) -> ([f64; NB], [f64; NB]) {
        let (mut l, mut g) = ([0f64; NB], [0f64; NB]); let dt = STEP as f64 * self.dt;
        let m = |i: usize| ((self.b0[i + 1] - self.b0[i]) * CH) as f64;
        for i in 0..self.nb - 1 {
            let (a, b) = (e[i] / m(i), e[i + 1] / m(i + 1)); let (f0, f1) = (self.fc[i], self.fc[i + 1]);
            // per mode in mJ; never past equal energies
            let w = self.p.flow4 * dt * 0.5 * (f0 + f1) / (f1 - f0) * (a * a + a * b + b * b) / 3.0 * 1e6;
            let x = w.min(0.2 * m(i).min(m(i + 1))) * (a - b);
            let (from, to) = if x > 0.0 { (i, i + 1) } else { (i + 1, i) };
            if e[from] > 1e-30 { l[from] += x.abs() / e[from]; g[to] += x.abs(); }
        }
        (l, g)
    }
    /// One sample of the scratch: its push, and whether the tip has moved on so far that its shape (`knock`) must follow first.
    fn scratch(&mut self) -> (f32, bool) {
        let mut on = false;
        self.scrape.next -= 1.0; self.scrape.t += self.dt;
        // the key was released: the tip leaves the metal within 30 ms, but no hand scratches for less than a tenth of a second
        if self.scrape.up && self.scrape.t > 0.1 { self.scrape.lift -= self.dt / 0.03; if self.scrape.lift <= 0.0 { self.scrape.left = 1; self.scrape.lift = 0.0; } }
        if self.scrape.next <= 0.0 {
            self.scrape.next += self.scrape.every * -(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-3).ln();
            self.scrape.left -= 1; self.scrape.r += self.scrape.dr;
            on = self.scrape.left % 128 == 0;
            // the hand presses at once and lets go little by little on the way out
            let x = 1.0 - (self.scrape.left as f64 + 0.5) / self.scrape.all as f64;
            let press = (self.scrape.t / self.p.scrape_in).min(1.0) * (1.0 - x).powf(self.p.scrape_fade) * self.scrape.lift;
            let side = if self.scrape.left & 1 == 0 { 1.0 } else { -1.0 };
            let imp = (side * self.scrape.imp * press * -(0.5 + 0.5 * rnd(&mut self.rng)).max(1e-3).ln() * self.p.scrape_rough) as f32;
            self.scrape.push += imp;
        }
        // one push lasts as long as the metal tip needs to give and spring back
        let a = (-self.dt / self.p.scrape_t).exp() as f32;
        let j = (1.0 - a) * self.scrape.push; self.scrape.push *= a;
        // the light beater floats in the hand: it gives way to what changes slowly
        self.scrape.slow += (j - self.scrape.slow) * (self.dt / self.p.scrape_give).min(1.0) as f32; let j = j - self.scrape.slow;
        (j, on)
    }

    /// The next `STEP` samples of a plate that nothing touches but the scratch, whose push does not depend on the plate: the same
    /// arithmetic as sample by sample in `tick`, but mode by mode, so that the numbers stay in the registers.
    /// `now` brings the plate back to the sample that is being heard.
    fn run_ahead(&mut self) {
        let n = self.top * CH; let b = &mut self.back;
        for (to, from) in [(&mut b.y, &self.y), (&mut b.v, &self.v)] { to[..n].copy_from_slice(&from[..n]); }
        if self.flowing { b.dy.copy_from_slice(&self.dy); b.dv.copy_from_slice(&self.dv); }
        if self.scrape.left > 0 { b.scr.copy_from_slice(&self.scr); }
        b.scrape = self.scrape; b.rng = self.rng; b.flowing = self.flowing; b.top = self.top;
        b.hand = self.hands.iter().position(|h| h.on).map(|i| (i, self.hands[i].touch()));
        self.run(STEP); self.ran = true;
    }
    /// `until` samples from the start of the step into `low`
    fn run(&mut self, until: usize) {
        let mut q = [[0f32; CH]; STEP];
        let soft = self.soft.min(self.top);
        if let Some(h) = self.hands.iter().position(|h| h.on) { self.struck(h, until); return; }
        if self.scrape.left > 0 {
            let mut j = [0f32; STEP]; let mut from = 0;
            for t in 0..until {
                if self.scrape.left == 0 { continue; }
                let (push, on) = self.scratch();
                if on { self.pass(soft, from..t, &j, &mut q); from = t; self.knock(); }
                j[t] = push;
            }
            self.pass(soft, from..until, &j, &mut q);
        } else {
            let y = 0..soft;
            if self.flowing { self.modes::<true, false>(y, 0..until, &[0.0; STEP], &mut q) } else { self.modes::<false, false>(y, 0..until, &[0.0; STEP], &mut q) }
        }
        for (n, q) in self.low.iter_mut().zip(&q) { *n = q.iter().map(|&x| x as f64).sum(); }
    }
    fn pass(&mut self, soft: usize, t: std::ops::Range<usize>, j: &[f32; STEP], q: &mut [[f32; CH]; STEP]) {
        if t.is_empty() { return; }
        if self.flowing { self.modes::<true, true>(0..soft, t.clone(), j, q) } else { self.modes::<false, true>(0..soft, t.clone(), j, q) }
        self.modes::<false, true>(soft..self.top, t, j, q);
    }
    fn modes<const FLOW: bool, const PUSH: bool>(&mut self, chunks: std::ops::Range<usize>, t: std::ops::Range<usize>, j: &[f32; STEP], q: &mut [[f32; CH]; STEP]) {
        const H: usize = CH / 2;
        fn half(x: &[f32], i: usize) -> [f32; H] { x[i..i + H].try_into().unwrap() }
        for i in chunks.start * 2..chunks.end * 2 {
            let (i, side) = (i * H, (i & 1) * H);
            let (mut y, mut v, c, s, o) = (half(&self.y, i), half(&self.v, i), half(&self.cd, i), half(&self.sd, i), half(&self.out, i));
            let (mut a, mut b, co, si) = if FLOW { (half(&self.dy, i), half(&self.dv, i), half(&self.c, i), half(&self.s, i)) } else { ([0.0; H], [0.0; H], c, s) };
            let p = if PUSH { half(&self.scr, i) } else { c };
            for t in t.clone() {
                if FLOW {
                    let h = self.hann[t]; let (mut an, mut bn) = ([0f32; H], [0f32; H]);
                    for l in 0..H { y[l] += h * a[l]; } for l in 0..H { v[l] += h * b[l]; }
                    for l in 0..H { an[l] = co[l] * a[l] + si[l] * b[l]; } for l in 0..H { bn[l] = co[l] * b[l] - si[l] * a[l]; }
                    a = an; b = bn;
                }
                let (mut yn, mut vn) = ([0f32; H], [0f32; H]);
                for l in 0..H { vn[l] = c[l] * v[l] - s[l] * y[l]; } for l in 0..H { yn[l] = c[l] * y[l] + s[l] * v[l]; }
                let q: &mut [f32; H] = (&mut q[t][side..side + H]).try_into().unwrap();
                for l in 0..H { q[l] += o[l] * vn[l]; }
                if PUSH { for l in 0..H { vn[l] += j[t] * p[l]; } }
                y = yn; v = vn;
            }
            self.y[i..i + H].copy_from_slice(&y); self.v[i..i + H].copy_from_slice(&v);
            if FLOW { self.dy[i..i + H].copy_from_slice(&a); self.dv[i..i + H].copy_from_slice(&b); }
        }
    }
    /// The step while one beater touches: every sample needs all modes, but one pass does it all (the push of the sample before,
    /// the turn, the sound, where the metal under the beater is). The flow waits meanwhile, and nobody scratches.
    fn struck(&mut self, h: usize, until: usize) {
        let mut hd = std::mem::replace(&mut self.hands[h], Hand::empty());
        let n = self.top * CH; let mut push = 0f32; // N s, still to be given to the modes
        let dt = self.dt;
        // the sound of a unit push in the sample in which it acts
        let click: f64 = hd.phi[..n].iter().zip(&self.c).zip(&self.out).map(|((p, c), o)| (p * c * o) as f64).sum();
        for low in &mut self.low[..until] {
            let (mut acc, mut part) = ([0f32; CH], [0f32; CH]);
            for i in 0..n / CH {
                let (mut a, mut b, p, co, si, cd, sd, o, w) = (*lanes(&self.y, i), *lanes(&self.v, i), lanes(&hd.phi, i), lanes(&self.c, i), lanes(&self.s, i), lanes(&self.cd, i), lanes(&self.sd, i), lanes(&self.out, i), lanes(&self.iw, i));
                let (mut yn, mut vn) = ([0f32; CH], [0f32; CH]);
                if push != 0.0 { for l in 0..CH { a[l] += si[l] * (p[l] * push); } for l in 0..CH { b[l] += co[l] * (p[l] * push); } }
                for l in 0..CH { vn[l] = cd[l] * b[l] - sd[l] * a[l]; } for l in 0..CH { yn[l] = cd[l] * a[l] + sd[l] * b[l]; }
                for l in 0..CH { acc[l] += o[l] * vn[l]; }
                if hd.on { for l in 0..CH { part[l] += p[l] * yn[l] * w[l]; } }
                *lanes_mut(&mut self.y, i) = yn; *lanes_mut(&mut self.v, i) = vn;
            }
            push = 0.0;
            let mut sum: f64 = acc.iter().map(|&x| x as f64).sum();
            if hd.on {
                hd.x += hd.v * dt;
                let free = hd.x - part.iter().map(|&x| x as f64).sum::<f64>();
                let f = contact_force(free, hd.c, hd.k, hd.alpha, 0.3, hd.d_prev, dt, hd.f);
                hd.d_prev = free - hd.c * f; hd.f = f; hd.age += 1;
                if f > 0.0 { hd.off = 0; hd.v -= f * dt / hd.m; hd.x -= f * dt * dt / hd.m; push = (f * dt) as f32; sum += push as f64 * click; } else { hd.off += 1; }
                if hd.off > (0.003 * self.sr) as u32 || hd.age > (0.03 * self.sr) as u32 { hd.on = false; }
            }
            *low = sum;
        }
        if push != 0.0 {
            for i in 0..n / CH {
                let (p, co, si) = (lanes(&hd.phi, i), lanes(&self.c, i), lanes(&self.s, i));
                let y = lanes_mut(&mut self.y, i); for l in 0..CH { y[l] += si[l] * (p[l] * push); }
                let v = lanes_mut(&mut self.v, i); for l in 0..CH { v[l] += co[l] * (p[l] * push); }
            }
        }
        self.hands[h] = hd;
    }
    /// undoes `run_ahead` and goes only as far as what was heard
    fn run_back(&mut self) {
        self.ran = false; if self.tick == 0 { return; }
        let b = std::mem::take(&mut self.back); let n = b.top * CH;
        self.y[..n].copy_from_slice(&b.y[..n]); self.v[..n].copy_from_slice(&b.v[..n]);
        if b.flowing { self.dy.copy_from_slice(&b.dy); self.dv.copy_from_slice(&b.dv); }
        if b.scrape.left > 0 { self.scr.copy_from_slice(&b.scr); }
        self.scrape = Scrape { up: self.scrape.up, ..b.scrape }; self.rng = b.rng; self.back = b;
        if let Some((i, t)) = self.back.hand { self.hands[i].put(t); }
        self.run(self.tick);
    }
    /// The next `STEP` samples of the sound of the modes above 4 kHz, which nothing disturbs meanwhile: v(n+1) = 2 C v(n) - G v(n-1),
    /// half the work of turning y and v. (Below 4 kHz single precision would show in this form.) Chunks far below hearing are left out.
    fn foresee(&mut self) {
        let mut sum = [[0f32; 8]; STEP];
        for i in self.soft..self.top {
            let r = i * CH..(i + 1) * CH;
            let (y, v, c, s, o): (&[f32; CH], &[f32; CH], &[f32; CH], &[f32; CH], &[f32; CH]) = (self.y[r.clone()].try_into().unwrap(), self.v[r.clone()].try_into().unwrap(), self.cd[r.clone()].try_into().unwrap(), self.sd[r.clone()].try_into().unwrap(), self.out[r].try_into().unwrap());
            let mut e = 0f32; for l in 0..CH { e += y[l] * y[l] + v[l] * v[l]; }
            if e * self.loud[i] < 1e-17 { continue; }
            // eight at a time: what the inner loop needs then stays in the registers
            for h in [0, 8] {
                let (mut a, mut b, mut k, mut g) = ([0f32; 8], [0f32; 8], [0f32; 8], [0f32; 8]);
                for m in 0..8 {
                    let l = h + m; let (y1, v1) = (c[l] * y[l] + s[l] * v[l], c[l] * v[l] - s[l] * y[l]);
                    a[m] = o[l] * v1; b[m] = o[l] * (c[l] * v1 - s[l] * y1); k[m] = 2.0 * c[l]; g[m] = c[l] * c[l] + s[l] * s[l];
                }
                for q in &mut sum {
                    let mut n = [0f32; 8];
                    for l in 0..8 { q[l] += a[l]; } for l in 0..8 { n[l] = k[l] * b[l] - g[l] * a[l]; }
                    a = b; b = n;
                }
            }
        }
        for (n, q) in self.next.iter_mut().zip(&sum) { *n = q.iter().sum(); }
        self.ahead = true;
    }
    /// brings the modes that were left behind by `foresee` up to `n` samples after its start
    fn advance(&mut self, n: u32) {
        self.ahead = false;
        let r = self.soft * CH..self.top * CH;
        for (((y, v), c), s) in self.y[r.clone()].chunks_exact_mut(CH).zip(self.v[r.clone()].chunks_exact_mut(CH)).zip(self.cd[r.clone()].chunks_exact(CH)).zip(self.sd[r].chunks_exact(CH)) {
            let (mut c, mut s): ([f32; CH], [f32; CH]) = (c.try_into().unwrap(), s.try_into().unwrap());
            let mut m = n;
            while m > 0 {
                if m & 1 == 1 { for l in 0..CH { let (a, b) = (y[l], v[l]); y[l] = c[l] * a + s[l] * b; v[l] = c[l] * b - s[l] * a; } }
                m >>= 1; for l in 0..CH { let (a, b) = (c[l], s[l]); c[l] = a * a - b * b; s[l] = 2.0 * a * b; }
            }
        }
    }
    /// The sound of the high modes may be worked out ahead (a plate of the Piatti). `now` must then be called before anything
    /// but `tick` touches the plate.
    pub(crate) fn look_ahead(&mut self) { self.foresight = true; }
    /// Nobody looks at the motion between two samples either (the Tamtam): all modes may run ahead. Allocates.
    pub(crate) fn stand_alone(&mut self) {
        let (n, m) = (self.n, self.dy.len()); self.foresight = true; self.alone = true;
        self.back = Back { y: vec![0.0; n], v: vec![0.0; n], dy: vec![0.0; m], dv: vec![0.0; m], scr: vec![0.0; n], ..Back::default() };
        self.widths = std::array::from_fn(|_| (-1.0, vec![0.0; n])); self.keep_width(1, 1.0e-3);
    }
    /// all modes at this very sample
    pub(crate) fn now(&mut self) { if self.ran { self.run_back(); } if self.ahead { let n = if self.tick == 0 { STEP } else { self.tick }; self.advance(n as u32); } }
    /// All triads of bands with their coefficients (once, in `with`).
    fn plan(&mut self) {
        let (nb, dt) = (self.nb, STEP as f64 * self.dt);
        let m = |i: usize| ((self.b0[i + 1] - self.b0[i]) * CH) as f64;
        for i in 0..nb { self.per[i] = 1.0 / (m(i) * self.fc[i]); }
        let mut t = vec![]; let mut loss = vec![[0.0; 64]; nb];
        for i in 0..nb { for j in i..nb {
            let (fi, fj) = (self.fc[i], self.fc[j]); let fs = fi + fj;
            let k = self.fc[..nb].partition_point(|&f| f <= fs) - 1; // >= j
            let a = if k + 1 < nb { (fs - self.fc[k]) / (self.fc[k + 1] - self.fc[k]) } else if fs > self.fc[nb - 1] + 0.5 * self.df[nb - 1] { 1.0 } else { 0.0 };
            // 1 MJ/Hz^2 sets the unit of `flow`
            let w = dt * self.p.flow * (fi * fj * fs / 1e9).powf(self.p.flow_f) * m(i) * m(j) * if i == j { 0.5 } else { 1.0 };
            let b = 1.0 - a;
            loss[j][i] += w * fi; loss[i][j] += w * fj;
            for from in [i, j] { loss[from][k] += b * fs * w; loss[from][k + 1] += a * fs * w; }
            t.push(Triad { i: i as u8, j: j as u8, k: k as u8, a, b, p: b * w * fs, q: a * w * fs, u: w * fi, v: w * fj });
        } }
        if self.p.flow == 0.0 { t.clear(); loss.clear(); }
        self.triads = t; self.losses = loss;
    }

    fn hit(&mut self, r: f64, ang: f64, speed: f64, b: &Beater) -> usize {
        self.leans = 0; self.wake(); self.flowing = false; self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0);
        let h = self.hands.iter().position(|h| !h.on).unwrap_or_else(|| (0..HANDS).max_by_key(|&i| self.hands[i].age).unwrap());
        let mut phi = std::mem::take(&mut self.hands[h].phi);
        self.keep_width(0, 0.35 * b.radius_mm * 1e-3); self.shape(r, ang, 0.35 * b.radius_mm * 1e-3, &mut phi);
        let (k, alpha, m) = contact(b);
        let x0: f64 = phi.iter().zip(&self.y).zip(&self.iw).map(|((p, y), w)| (p * y * w) as f64).sum();
        let c: f64 = phi.iter().zip(&self.s).zip(&self.iw).map(|((p, s), w)| (p * p * s * w) as f64).sum::<f64>() * self.dt;
        self.hands[h] = Hand { on: true, phi, x: x0, v: speed, k, alpha, m, c: c + self.dt * self.dt / m, d_prev: 0.0, f: 0.0, age: 0, off: 0 };
        self.turns(); h
    }

    /// Bowed, the fundamental is heard more softly than its radiation alone would say (`bow_heard`); in every stroke as it is.
    fn sing(&mut self, bow: bool) {
        let top = self.p.bow_heard as f32;
        for &(k, o) in &self.sung { self.out[k] = if bow { o.clamp(-top, top) } else { o }; }
    }
    /// after a change of a hand's shape: where the metal under it is, and how far a push moves it in one sample
    fn settle(&mut self, h: usize) {
        let hd = &mut self.hands[h];
        hd.x = hd.phi.iter().zip(&self.y).zip(&self.iw).map(|((p, y), w)| (p * y * w) as f64).sum();
        hd.c = hd.phi.iter().zip(&self.s).zip(&self.iw).map(|((p, s), w)| (p * p * s * w) as f64).sum::<f64>() * self.dt + self.dt * self.dt / hd.m;
    }

    /// the place of the bow or the ball: its shape, and how far a push moves the metal there (m/s per N in one sample)
    fn place_rub(&mut self) {
        let mut phi = std::mem::take(&mut self.rub.phi); let f = self.rub.f;
        // there and back
        let r = f.r + f.travel * (0.5 - 0.5 * (std::f64::consts::TAU * self.rub.way).cos());
        self.shape(r, self.rub.ang, f.rc * 1e-3, &mut phi);
        phi[..CH].fill(0.0); // a hand holds the cymbal: it does not follow as a whole
        self.rub.cv = phi.iter().map(|p| (p * p) as f64).sum::<f64>() * self.dt;
        self.rub.phi = phi;
    }
    /// One sample of the bow or the ball; returns what it adds to the sound.
    fn draw(&mut self) -> f64 {
        let dt = self.dt;
        if self.rub.count == 0 {
            if self.rub.f.travel != 0.0 && self.rub.f.rest > 0.0 { self.turns(); }
            self.rub.count = 1024;
            let a = (-1024.0 * dt / 0.1).exp(); let z = rnd(&mut self.rng); self.rub.sway = a * self.rub.sway + (1.0 - a * a).sqrt() * 1.73 * z;
        }
        // in small steps: a jump of the place would click
        if self.rub.f.travel != 0.0 && self.rub.count % 128 == 0 { self.rub.way += 128.0 * dt * 0.25 * self.rub.level.max(0.1); self.place_rub(); }
        let noise = rnd(&mut self.rng); let b = &mut self.rub; b.count -= 1;
        // the hand presses and moves faster smoothly (a bow set in motion at once slides instead of catching the metal); at the end it lifts off quickly while it still moves
        if b.held { b.level += (b.want * (1.0 + b.f.wander * b.sway).max(0.1) - b.level) * dt / b.f.rise.min(if b.level > 0.7 * b.want { 0.1 } else { 9.0 }); } else { b.lift -= dt / if b.art == 1 { 0.06 } else { 0.02 }; }
        if b.lift <= 0.0 { b.on = false; self.bowed = b.art == 2; self.turns(); return 0.0; }
        let (f, n) = (b.f, b.f.press * b.level.powf(0.8) * b.lift);
        if b.art == 1 {
            // The ball sticks to the metal while the hand pulls the springy handle on; it digs in, tears loose, slides a few
            // millimetres and sticks again, 60 to 90 times a second. Each time its push on the metal swells and drops.
            let p = &self.p; let v = p.ball_v * b.level * (1.0 + p.ball_sway * b.sway);
            let n0 = p.ball_n * b.level;
            b.x += (v - b.u) * dt;
            let pull = p.ball_k * b.x + p.ball_d * (v - b.u);
            let push = (n0 + p.ball_dig * pull / p.ball_high).max(0.0);
            if b.stuck { if pull > p.ball_high * b.grip * push{ b.stuck = false; } }
            else {
                b.u += dt * (pull - p.ball_low * push) / p.ball_m;
                if b.u <= 0.0 { b.u = 0.0; b.stuck = true; b.grip = 1.0 + p.ball_rough * noise; }
            }
            // only what swells and drops is heard; lifted off, it fades
            let push = (push - n0) * b.lift;
            let a = (-dt / p.ball_soft).exp();
            b.n1 = push + (b.n1 - push) * a; b.n2 = b.n1 + (b.n2 - b.n1) * a; b.n0 += (b.n2 - b.n0) * dt * 100.0;
            let j = ((b.n2 - b.n0) * b.lift * p.ball_push * dt) as f32; let mut add = [0f32; CH];
            for ((p, v), o) in b.phi.chunks_exact(CH).zip(self.v.chunks_exact_mut(CH)).zip(self.out.chunks_exact(CH)) { for l in 0..CH { let d = p[l] * j; v[l] += d; add[l] += o[l] * d; } }
            return add.iter().map(|&x| x as f64).sum::<f64>() + p.ball_thud * 1e-3 * (b.n2 - b.n0) * b.lift;
        }
        let mut part = [0f32; CH];
        for (p, v) in b.phi.chunks_exact(CH).zip(self.v.chunks_exact(CH)) { for l in 0..CH { part[l] += p[l] * v[l]; } }
        let mut w: f64 = part.iter().map(|&x| x as f64).sum();
        // The bow also lifts (or lowers) the edge of the whole cymbal; the stand pushes it back
        let wt = std::f64::consts::TAU * self.p.tilt_hz; let (tx, tv) = b.tilt;
        let tv = (tv - dt * wt * wt * tx) / (1.0 + 2.0 * self.p.tilt_d * wt * dt);
        w += tv;
        // what is between the hand and the contact, without the friction
        let q = 1.0 / (1.0 + dt * (f.d + dt * f.k) / f.m);
        let u0 = q * (b.u - dt * f.k * b.x / f.m);
        let c = f.lean * f.lean * (b.cv + dt / self.p.tilt_m) + q * dt / f.m;
        let free = f.speed * b.level.powf(0.6) + u0 - f.lean * w;
        let (a, sign) = (free.abs(), free.signum());
        let a1 = (-dt / 3.0e-4).exp(); b.dust = a1 * b.dust + (1.0 - a1 * a1).sqrt() * 1.7 * noise; // standard deviation 1
        let grip = c * n * (f.low + (f.high - f.low) * (-f.fall * b.slow).exp()) * (1.0 + f.rough * b.dust).max(0.0);
        let slide = (a - grip).max(0.0);
        b.slow += (slide - b.slow) * (1.0 - (-dt / f.lag).exp());
        let force = sign * a.min(grip) / c;
        let tv = tv + force * f.lean * dt / self.p.tilt_m; b.tilt = (tx + dt * tv, tv);
        b.u = u0 - q * dt / f.m * force; b.x += b.u * dt;
        let j = (force * f.lean * dt) as f32; let mut add = [0f32; CH];
        for ((p, v), o) in b.phi.chunks_exact(CH).zip(self.v.chunks_exact_mut(CH)).zip(self.out.chunks_exact(CH)) {
            for l in 0..CH { let d = p[l] * j; v[l] += d; add[l] += o[l] * d; }
        }
        add.iter().map(|&x| x as f64).sum()
    }

    // ---- for a pair of plates (`piatti`) ----
    /// the shape at a place, without the motions of the whole plate (the hands' business)
    pub(crate) fn place(&self, r: f64, ang: f64, rc: f64) -> Vec<f32> { let mut v = vec![0.0; self.n]; self.shape(r, ang, rc, &mut v); v[..CH].fill(0.0); v }
    /// a hand held against the metal all the time (loss kg/s) at r / a: it takes most from the modes that move there
    pub(crate) fn rest_hand(&mut self, r: f64, loss: f64) {
        for m in CH..self.n { let e = self.src[m]; if e == u32::MAX { continue; }
            let md = &self.md[e as usize]; let i = RADII.partition_point(|&x| (x as f64) <= r).clamp(1, RADII.len() - 1);
            let t = ((r - RADII[i - 1] as f64) / (RADII[i] - RADII[i - 1]) as f64).clamp(0.0, 1.0); let w = md.w[i - 1] as f64 * (1.0 - t) + md.w[i] as f64 * t;
            self.rate[m] += (0.5 * loss * w * w * if md.n == 0 { 1.0 } else { 0.5 } * self.dt) as f32; }
        self.turns();
    }
    /// more loss for the slow modes: `loss` (1/s) at 250 Hz, falling with the fourth power of the frequency
    pub(crate) fn slow_loss(&mut self, loss: f64) {
        for m in CH..self.n { if self.src[m] == u32::MAX { continue; } let f = self.w[m] / std::f64::consts::TAU; self.rate[m] += (loss * (250.0 / f.max(200.0)).powi(4) * self.dt) as f32; }
        self.turns();
    }
    /// how far a push of 1 N during one sample moves the metal there (m)
    pub(crate) fn give(&self, phi: &[f32]) -> f64 { phi.iter().zip(&self.s).zip(&self.iw).map(|((p, s), w)| (p * p * s * w) as f64).sum::<f64>() * self.dt }
    /// each mode's displacement (m, unit modal mass) of this sample, for `modal::dot32` with the shapes of any number of places
    #[inline]
    pub(crate) fn moved(&self, into: &mut [f32]) {
        for ((q, y), w) in into.chunks_exact_mut(CH).zip(self.y.chunks_exact(CH)).zip(self.iw.chunks_exact(CH)) { for l in 0..CH { q[l] = y[l] * w[l]; } }
    }
    /// how far a push of 1 N during one sample at `a` moves the metal at `b` (m)
    pub(crate) fn across(&self, a: &[f32], b: &[f32]) -> f64 { a.iter().zip(b).zip(&self.s).zip(&self.iw).map(|(((a, b), s), w)| (a * b * s * w) as f64).sum::<f64>() * self.dt }
    /// what a push of 1 N s there adds to the sound of its sample
    pub(crate) fn heard(&self, phi: &[f32]) -> f64 { phi.iter().zip(&self.c).zip(&self.out).map(|((p, c), o)| (p * c * o) as f64).sum() }
    /// all pushes of one sample together: `q` = the sum of (shape x push in N s) over the places
    pub(crate) fn kick(&mut self, q: &[f32]) {
        for i in 0..self.n / CH {
            let (q, c, s) = (lanes(q, i), lanes(&self.c, i), lanes(&self.s, i));
            let y = lanes_mut(&mut self.y, i); for l in 0..CH { y[l] += s[l] * q[l]; }
            let v = lanes_mut(&mut self.v, i); for l in 0..CH { v[l] += c[l] * q[l]; }
        }
    }
    /// One sample while the other plate is near (instead of `tick`): the pushes `q` of the sample before (`kick`; None: there were none),
    /// the turn, and each mode's displacement after it into `moved`, in one pass. Returns the sound.
    pub(crate) fn turn_with(&mut self, q: Option<&[f32]>, moved: &mut [f32]) -> f64 {
        debug_assert!(self.met && !self.flowing && !self.ahead && self.top == self.n / CH);
        self.tick = (self.tick + 1) % STEP;
        let mut acc = [0f32; CH];
        for i in 0..self.n / CH {
            let (mut y, mut v) = (*lanes(&self.y, i), *lanes(&self.v, i));
            if let Some(q) = q {
                let (q, c, s) = (lanes(q, i), lanes(&self.c, i), lanes(&self.s, i));
                for l in 0..CH { y[l] += s[l] * q[l]; } for l in 0..CH { v[l] += c[l] * q[l]; }
            }
            let (c, s, o, w) = (lanes(&self.cd, i), lanes(&self.sd, i), lanes(&self.out, i), lanes(&self.iw, i));
            let (mut yn, mut vn, mut d) = ([0f32; CH], [0f32; CH], [0f32; CH]);
            for l in 0..CH { vn[l] = c[l] * v[l] - s[l] * y[l]; } for l in 0..CH { yn[l] = c[l] * y[l] + s[l] * v[l]; }
            for l in 0..CH { acc[l] += o[l] * vn[l]; } for l in 0..CH { d[l] = yn[l] * w[l]; }
            *lanes_mut(&mut self.y, i) = yn; *lanes_mut(&mut self.v, i) = vn; *lanes_mut(moved, i) = d;
        }
        acc.iter().map(|&x| x as f64).sum()
    }
    /// the other plate comes near (true) or is gone
    pub(crate) fn meet(&mut self, on: bool) { self.met = on; if on { self.sing(false); self.hand_on = false; self.wake(); self.flowing = false; self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); self.turns(); } }
    /// how hard a hand or a mallet is pressed on the rim (0..1), from now on, struck or not
    pub(crate) fn lay(&mut self, x: f64) { self.now(); self.press.1 = x; if self.silent { self.press.0 = x; } }
    pub(crate) fn energy(&self) -> f64 { 0.5 * self.y.iter().zip(&self.v).map(|(y, v)| (y * y + v * v) as f64).sum::<f64>() }

    fn knock(&mut self) {
        let mut s = std::mem::take(&mut self.scr); let r = self.scrape.r;
        self.shape(r, 0.3, 1.0e-3, &mut s); self.scr = s;
    }
}

impl Model for Cymbal {
    fn strike(&mut self, s: Stroke) {
        let speed = self.p.speed.map_or_else(|| vel_to_speed(s.vel), |[top, x]| (top * s.vel.clamp(0.0, 1.0).powf(x)).max(0.03));
        if !self.rub.on { self.sing(false); self.thin = 1.0; self.fingers = false; self.bowed = false; self.steadied = false; }
        self.hand_on = s.art == Art::Muted || s.hand; self.light = true;
        match s.art {
            Art::Extra(1) => {
                // The tip is drawn outward over the bow. It rides on the fine unevenness of the turned surface and is thrown up and down
                // by one bump after another: the sound lasts as long as the way takes at the hand's speed.
                self.wake();
                // a soft one is slow and long, a strong one quick and short
                let v = self.p.scrape_v * 4f64.powf(s.vel); let (r0, r1) = (self.p.scrape_from, self.p.scrape_to);
                let every = self.p.scrape_step / v * self.sr;
                let steps = ((r1 - r0) * self.a / self.p.scrape_step) as u32;
                self.scrape = Scrape { left: steps, all: steps, next: 0.0, every, r: r0, dr: (r1 - r0) / steps as f64, imp: self.p.scrape_imp * speed, push: 0.0, slow: 0.0, t: 0.0, up: false, lift: 1.0 };
                self.knock(); self.turns();
            }
            Art::Extra(4) => {
                // the shoulder of a stick (whatever the slot's beater is) across the very edge
                let j = 0.06 * rnd(&mut self.rng) + if s.in_roll { self.turn ^= 1; self.turn as f64 * self.p.hands_apart } else { 0.0 };
                let b = Beater { name: "Stick", hardness: self.p.edge_h, mass_g: self.p.edge_m, radius_mm: self.p.edge_rc };
                let h = self.hit(1.0, j, self.p.edge_speed * speed, &b);
                if speed > self.p.edge_bite { let hd = &mut self.hands[h]; hd.k *= (speed / self.p.edge_bite).powf((1.0 - hd.alpha) * self.p.edge_wood); }
                {
                    // the lever turns the rim: it takes hold of each mode by its slope across the rim
                    let mut inner = std::mem::take(&mut self.tmp); let dr = 0.02;
                    self.shape(1.0 - dr, j, 0.35 * b.radius_mm * 1e-3, &mut inner);
                    let (t, l) = (self.p.edge_tilt as f32, (self.p.edge_half / (dr * self.a)) as f32); let hd = &mut self.hands[h];
                    let turn = (1.0 / (dr * self.a)) as f32;
                    for ((x, i), b) in hd.phi.iter_mut().zip(&inner).zip(&mut self.bent) { let d = *x - i; *b = (d * turn) * (d * turn); *x = t * *x + l * d; }
                    let e = self.p.edge_pure as f32; for (x, q) in hd.phi.iter_mut().zip(&self.pure) { *x *= 1.0 + e * (q - 1.0); }
                    self.leans = (self.p.edge_stay * self.sr) as u32;
                    self.tmp = inner;
                    self.settle(h);
                }
                let d: f64 = (0..5).map(|i| self.rod.phi[i].powi(2) * self.rod.s[i] / self.rod.w[i]).sum::<f64>() * self.dt;
                self.hands[h].c += d;
                self.rod.on = (0.4 * self.sr) as u32; self.rod.hand = h; self.rod.y = [0.0; 5]; self.rod.v = [0.0; 5]; self.turns();
            }
            Art::Extra(_) => {
                let j = 0.4 * rnd(&mut self.rng); let h = self.hit(self.p.cup_r, j, self.p.cup_speed * speed, &s.beater);
                let (i, o) = (self.p.cup_in as f32, self.p.cup_out as f32); let hd = &mut self.hands[h];
                for (x, own) in hd.phi.iter_mut().zip(&self.own).skip(CH) { *x *= if *own != 0.0 { o } else { i }; }
                self.settle(h);
            }
            _ => {
                self.turn ^= 1;
                let side = if s.in_roll || s.roll_interval > 0.0 { self.turn as f64 * self.p.hands_apart } else { 0.0 };
                let (dr, da) = (0.008 * rnd(&mut self.rng), 0.06 * rnd(&mut self.rng));
                // the hand lies on the rim, so the stick plays further in, on the bow
                let place = if s.art == Art::Muted { 0.5 * s.position } else { s.position };
                self.hit((self.radius(place) + dr).min(1.0), side + da, speed, &s.beater);
            }
        }
    }
    fn damp(&mut self) { self.hand_on = true; self.light = false; self.scrape.left = 0; self.rub.held = false; self.turns(); }
    fn silence(&mut self) {
        self.y.fill(0.0); self.v.fill(0.0); self.rho.fill(0.0); self.dy.fill(0.0); self.dv.fill(0.0); self.flowing = false; self.silent = true; self.ahead = false; self.scrape.left = 0; self.tick = 0;
        for h in &mut self.hands { h.on = false; }
        self.rub.on = false; self.rub.held = false; self.rod.on = 0; self.fingers = false; self.bowed = false; self.steadied = false;
    }
    fn hold(&mut self, h: Option<Hold>) {
        let Some(h) = h else { self.rub.held = false; self.turns(); return; };
        self.rub.want = 0.1 + 0.9 * h.level.clamp(0.0, 1.0); // even the softest still sticks and slips
        if self.rub.held && self.rub.art == h.art { return; }
        self.rub.art = h.art;
        self.wake(); self.hand_on = false;
        self.rub.held = true; self.rub.on = true; self.rub.count = 1024; self.rub.slow = 0.0; self.rub.level = 0.0; self.rub.lift = 1.0; self.rub.u = 0.0; self.rub.x = 0.0; self.rub.stuck = true; self.rub.grip = 1.0; self.rub.n1 = 0.0; self.rub.n2 = 0.0; self.rub.n0 = 0.0; self.rub.tilt = (0.0, 0.0); self.rub.way = 0.0;
        self.rub.f = if h.art == 2 { self.p.bow } else { self.p.ball };
        self.sing(h.art == 2);
        let f = &mut self.rub.f; self.thin = f.loud.powi(-2); self.fingers = h.art == 2; self.bowed = false; self.steadied = f.steady > 0.0;
        f.press *= (1.0 / self.edge2[0] as f64 / M18.0 as f64).max(1.0).sqrt(); // a heavier cymbal takes more pressure to catch
        f.press *= f.loud; f.speed *= f.loud; f.fall /= f.loud;
        self.rub.ang = 0.5 * rnd(&mut self.rng);
        self.place_rub(); self.turns();
    }
    fn lift(&mut self) { self.scrape.up = true; }
    fn is_silent(&self) -> bool { self.silent }
    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        if self.tick == 0 {
            if self.ahead { self.advance(STEP as u32); }
            if self.press.0 != self.press.1 {
                // the hand settles within about a third of a second
                let d = self.press.1 - self.press.0; self.press.0 = if d.abs() < 1e-4 { self.press.1 } else { self.press.0 + d * (STEP as f64 * self.dt / 0.1) }; self.turns();
            }
            self.cascade(); if self.silent { return 0.0; }
            self.ran = false;
            let touching = self.hands.iter().filter(|h| h.on).count();
            let free = !self.met && !self.rub.on && self.leans == 0 && self.rod.on == 0 && (touching == 0 || touching == 1 && self.scrape.left == 0 && !self.flowing);
            if self.foresight && self.top > self.soft && if self.alone { free && self.scrape.left == 0 && touching == 0 } else { !self.met } { self.foresee(); }
            if self.alone && free { self.run_ahead(); }
        }
        if self.ran {
            let at = self.tick; self.tick = (self.tick + 1) % STEP;
            return if self.ahead { self.low[at] + self.next[at] as f64 } else { self.low[at] };
        }
        // the modes stepped here one sample at a time
        let n = if self.ahead { self.soft } else { self.top } * CH;
        let mut acc = [0f32; CH];
        if self.flowing {
            let m = self.soft * CH;
            let h = self.hann[self.tick]; // the pushes swell and fade: no corner that would sound at high frequencies
            let (dy, dv, y, v, c, s) = (&mut self.dy[..m], &mut self.dv[..m], &mut self.y[..m], &mut self.v[..m], &self.c[..m], &self.s[..m]);
            for i in 0..m / CH {
                let (a, b, mut yn, mut vn, c, s) = (*lanes(dy, i), *lanes(dv, i), *lanes(y, i), *lanes(v, i), lanes(c, i), lanes(s, i));
                let (mut an, mut bn) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH { yn[l] += h * a[l]; } for l in 0..CH { vn[l] += h * b[l]; }
                for l in 0..CH { an[l] = c[l] * a[l] + s[l] * b[l]; } for l in 0..CH { bn[l] = c[l] * b[l] - s[l] * a[l]; }
                *lanes_mut(y, i) = yn; *lanes_mut(v, i) = vn; *lanes_mut(dy, i) = an; *lanes_mut(dv, i) = bn;
            }
        }
        {
            let (y, v, c, s, o) = (&mut self.y[..n], &mut self.v[..n], &self.cd[..n], &self.sd[..n], &self.out[..n]);
            for i in 0..n / CH {
                let (a, b, c, s, o) = (*lanes(y, i), *lanes(v, i), lanes(c, i), lanes(s, i), lanes(o, i));
                let (mut yn, mut vn) = ([0f32; CH], [0f32; CH]);
                for l in 0..CH { vn[l] = c[l] * b[l] - s[l] * a[l]; } for l in 0..CH { yn[l] = c[l] * a[l] + s[l] * b[l]; }
                for l in 0..CH { acc[l] += o[l] * vn[l]; }
                *lanes_mut(y, i) = yn; *lanes_mut(v, i) = vn;
            }
        }
        let at = self.tick; self.tick = (self.tick + 1) % STEP;
        let mut sum: f64 = acc.iter().map(|&x| x as f64).sum();
        if self.ahead { sum += self.next[at] as f64; }
        if self.scrape.left > 0 {
            let (j, on) = self.scratch(); if on { self.knock(); }
            for (v, p) in self.v.iter_mut().zip(&self.scr) { *v += j * p; }
        }
        if self.rub.on { sum += self.draw(); }
        if self.leans > 0 { self.leans -= 1; if self.leans == 0 { self.turns(); } }
        if self.rod.on > 0 {
            let q = &mut self.rod; q.on -= 1;
            for i in 0..5 { let (a, b) = (q.y[i], q.v[i]); q.y[i] = q.c[i] * a + q.s[i] * b; q.v[i] = q.c[i] * b - q.s[i] * a; sum += q.out[i] * q.v[i]; }
        }
        for h in 0..HANDS {
            if !self.hands[h].on { continue; }
            let bend = if self.rod.on > 0 && self.rod.hand == h { let q = &self.rod; (0..5).map(|i| q.phi[i] * q.y[i] / q.w[i]).sum::<f64>() } else { 0.0 };
            let hd = &mut self.hands[h];
            let mut part = [0f32; CH];
            for ((p, y), w) in hd.phi.chunks_exact(CH).zip(self.y.chunks_exact(CH)).zip(self.iw.chunks_exact(CH)) {
                for l in 0..CH { part[l] += p[l] * y[l] * w[l]; }
            }
            let at: f64 = part.iter().map(|&x| x as f64).sum();
            hd.x += hd.v * self.dt;
            let free = hd.x + bend - at;
            let f = contact_force(free, hd.c, hd.k, hd.alpha, 0.3, hd.d_prev, self.dt, hd.f);
            hd.d_prev = free - hd.c * f; hd.f = f; hd.age += 1;
            if f > 0.0 {
                hd.off = 0;
                if self.rod.on > 0 && self.rod.hand == h { let q = &mut self.rod; for i in 0..5 { q.v[i] -= f * self.dt * q.phi[i]; } }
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
        for size in 0..4 { for b in 0..Kind::SuspCymbal.beaters().len() {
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
        for size in 0..4 { for b in [0, 1, 4] {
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
        for size in [0, 3] {
            let mut c = Cymbal::new(size, 48000.0);
            for i in 0..96000 { if i % 3692 == 0 { c.strike(st(Art::Hit, 0.04 + 0.85 * (i as f64 / 96000.0).powi(2), 4, 1.0 / 13.0)); } c.tick(); }
            for _ in 0..192000 { c.tick(); }
            let heard = |a: f64, b: f64| { let t = std::f64::consts::TAU; (0..c.n).filter(|&k| c.w[k] > a * t && c.w[k] < b * t).map(|k| ((c.y[k] * c.y[k] + c.v[k] * c.v[k]) * c.out[k] * c.out[k]) as f64).sum::<f64>() };
            let d = 10.0 * (heard(300.0, 520.0) / heard(1500.0, 6000.0)).log10();
            assert!(d < 0.0, "size {size}: {d:.1} dB");
        }
    }
    /// Sound of `secs` s: the bow or the ball held for `held` s, or a stroke of articulation `art` at 0.
    fn sound(size: u8, sr: f64, art: u8, level: f64, held: f64, secs: f64) -> (Cymbal, Vec<f64>) {
        let mut c = Cymbal::new(size, sr); let mut o = vec![];
        if held > 0.0 { c.hold(Some(Hold { art, level })); } else { c.strike(st(Art::Extra(art), level, 1, 0.0)); }
        for i in 0..(secs * sr) as usize { if held > 0.0 && i == (held * sr) as usize { c.hold(None); } o.push(c.tick()); }
        (c, o)
    }
    /// share of the power of `x` within a few Hz of the multiples of `f`
    fn share_at(x: &[f64], f: f64, sr: f64, times: usize) -> f64 {
        let n = x.len() as f64; let all: f64 = x.iter().map(|v| v * v).sum::<f64>() / n;
        (1..=times).map(|h| { let (mut a, mut b) = (0.0, 0.0); for (i, v) in x.iter().enumerate() { let t = std::f64::consts::TAU * f * h as f64 * i as f64 / sr; a += v * t.cos(); b += v * t.sin(); } 2.0 * (a * a + b * b) / (n * n) }).sum::<f64>() / all
    }
    #[test]
    fn the_cup_rings_in_its_own_modes() {
        // the owner: a stroke on the cup may not ring like the whole cymbal. Most of its sound is between 2.4 and 4.8 kHz
        // and has fallen by 10 dB after half a second
        let (mut c, _) = sound(1, 48000.0, 0, 0.6, 0.0, 0.02);
        let heard = |c: &Cymbal, a: f64, b: f64| { let t = std::f64::consts::TAU; (0..c.n).filter(|&k| c.w[k] > a * t && c.w[k] < b * t).map(|k| ((c.y[k] * c.y[k] + c.v[k] * c.v[k]) * c.out[k] * c.out[k]) as f64).sum::<f64>() };
        let (mid, low) = (heard(&c, 2400.0, 4800.0), heard(&c, 150.0, 1200.0));
        assert!(mid > 4.0 * low, "{mid} {low}");
        for _ in 0..24000 { c.tick(); }
        assert!(heard(&c, 2400.0, 4800.0) < 0.1 * mid);
    }
    #[test]
    fn the_bow_settles_on_one_pitch() {
        for (size, sr) in [(0, 48000.0), (1, 48000.0), (2, 48000.0), (3, 48000.0), (1, 44100.0), (1, 96000.0)] { for level in [0.3, 0.8] {
            let (_, o) = sound(size, sr, 2, level, 2.0, 1.6); let x = &o[(1.3 * sr) as usize..];
            let best = (0..1100).map(|i| share_at(x, (700.0 + 0.12 * i as f64) * if size == 3 { 1.3 } else { 1.0 }, sr, 5)).fold(0.0, f64::max);
            assert!(best > 0.2, "size {size} rate {sr} level {level}: {best}");
        } }
    }
    #[test]
    fn the_ball_stutters_60_to_100_times_a_second() {
        for sr in [44100.0, 48000.0, 96000.0] { for level in [0.3, 1.0] {
            let mut c = Cymbal::new(1, sr); c.hold(Some(Hold { art: 1, level })); let mut n = 0; let mut was = true;
            for i in 0..(2.0 * sr) as usize { c.tick(); if i > sr as usize { if was && !c.rub.stuck { n += 1; } was = c.rub.stuck; } }
            assert!((60..=100).contains(&n), "{sr} {level}: {n}");
        } }
    }
    #[test]
    fn a_hand_on_the_rim_lets_it_ring_but_not_grow() {
        // the owner: held by hand the sound is not dead, only its growth is missing
        let level = |art: Art, t: f64| { let mut c = Cymbal::new(1, 48000.0); c.strike(st(art, 0.7, 1, 0.0)); for _ in 0..(t * 48000.0) as usize { c.tick(); } energy(&c) };
        let d = 10.0 * (level(Art::Muted, 0.3) / level(Art::Muted, 0.03)).log10();
        assert!(d > -20.0 && d < -6.0, "{d}");
    }
    #[test]
    fn held_sounds_last_and_ring_out() {
        for art in [1, 2] { for size in 0..4 { for level in [0.05, 1.0] {
            let (mut c, o) = sound(size, 48000.0, art, level, 4.0, 5.0);
            let rms = |a: f64, b: f64| { let x = &o[(a * 48000.0) as usize..(b * 48000.0) as usize]; (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() };
            let top = o.iter().fold(0f64, |m, x| m.max(x.abs()));
            assert!(top.is_finite() && top < 0.89, "{art} {size} {level}: {top}");
            assert!(rms(3.0, 4.0) > 1e-4, "{art} {size} {level}: too weak");
            assert!(rms(4.7, 5.0) < 1.2 * rms(3.7, 4.0), "{art} {size} {level}: grew after the end");
            // the hand stops it, also while the key is held
            c.hold(Some(Hold { art, level })); for _ in 0..24000 { c.tick(); } c.damp(); for _ in 0..48000 * 4 { c.tick(); }
            assert!(c.is_silent(), "{art} {size} {level}: still sounding");
        } } }
    }
    #[test]
    fn edge_and_scratch() {
        for size in 0..4 { for level in [0.1, 1.0] { for art in [1, 4] {
            let (_, o) = sound(size, 48000.0, art, level, 0.0, 1.0);
            let top = o.iter().fold(0f64, |m, x| m.max(x.abs())); assert!(top > 1e-4 && top < 0.89, "{art} {size} {level}: {top}");
            let e = |a: f64, b: f64| { let x = &o[(a * 48000.0) as usize..(b * 48000.0) as usize]; x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64 };
            if art == 4 {
                // the stroke on the edge: a click, then a weak ring
                assert!(e(0.0, 0.02) > 10.0 * e(0.3, 1.0), "{size} {level}");
            } else {
                // the scratch: no blow at the start (the owner heard one), a rubbing that lasts, then the ring
                let top = e(0.2, 0.3);
                assert!(e(0.0, 0.02) < 0.05 * top && e(0.1, 0.2) > 0.1 * top && e(0.3, 0.32) > 0.1 * top, "{size} {level}: {} {} {top}", e(0.0, 0.02), e(0.1, 0.2));
            }
        } } }
    }
    #[test]
    fn the_scratch_ends_with_its_way_or_its_key() {
        // time until the tip has left the metal; `off`: when the key is released (s)
        let len = |size: u8, sr: f64, vel: f64, off: f64| { let mut c = Cymbal::new(size, sr); c.strike(st(Art::Extra(1), vel, 0, 0.0)); let mut n = 0;
            while c.scrape.left > 0 && n < (5.0 * sr) as usize { if n == (off * sr) as usize { c.lift(); } c.tick(); n += 1; } n as f64 / sr };
        for size in 0..4 { for sr in [44100.0, 48000.0, 96000.0] {
            let (soft, mid, loud) = (len(size, sr, 0.1, 9.0), len(size, sr, 0.6, 9.0), len(size, sr, 1.0, 9.0));
            assert!(soft > 1.4 * mid && mid > 1.4 * loud && loud > 0.17 && soft < 2.0, "{size} {sr}: {soft} {mid} {loud}");
            let early = len(size, sr, 0.1, 0.3); assert!((early - 0.33).abs() < 0.01, "{early}");
            let tap = len(size, sr, 0.6, 0.01); assert!((tap - 0.13).abs() < 0.01, "{tap}");
        } }
    }
    #[test]
    fn rings_out_to_silence() {
        let mut c = Cymbal::new(0, 48000.0); c.strike(st(Art::Hit, 0.3, 0, 0.0));
        let mut n = 0; while !c.is_silent() && n < 48000 * 90 { c.tick(); n += 1; }
        assert!(c.is_silent(), "still sounding"); assert_eq!(c.tick(), 0.0);
        println!("silent after {:.1} s", n as f64 / 48000.0);
    }
}
