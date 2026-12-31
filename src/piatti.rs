//! Piatti: two plates that meet (docs/PIATTI.md).
//!
//! - Each plate is a `cymbal::Cymbal` (thicker, from `piatti_table`), the second a little higher.
//! - Each also moves as a whole (forward and back, tilting about two axes), led by a hand that holds it by a loose strap.
//! - The concave sides face each other and the centres are offset, so a rim can touch the other plate in two ways: on its
//!   face, just inside its edge, or, where the two circles cross, rim on rim. `POINTS` places around each rim are watched;
//!   wherever the gap closes, a one-sided stiff contact pushes both plates apart. When, where and how often they touch
//!   follows from the motion; nothing of it is prescribed.
//! - The plates also slide along each other: the turned grooves pass under the contact and change the gap by micrometres.
//!
//! `new` allocates; everything else does not.

use crate::cymbal::{Cymbal, Params as Plate};
use crate::keymap::Art;
use crate::modal::{add32, contact_force, dot32};
use crate::model::{Hold, Model, Stroke};
use crate::piatti_table::{P14, P16, P18, P20};

/// places watched around each rim (about half of them lie over the other plate)
pub const POINTS: usize = 24;

/// A place whose gap is open is looked at again only when it could have closed: no two points of the plates come together
/// faster than this many times the speed at which their mean motion goes (sqrt(2 E / m)) and the plates themselves move.
const REACH: f64 = 12.0;

/// Values (class: docs/PIATTI.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub plate: Plate,
    /// D: the second plate's pitch against the first
    pub tune: f64,
    /// distance of the two centres (m): 1 to 2 inches (A, teaching material)
    pub offset: f64,
    /// height of the bow, edge to cup (m): how fast the face recedes from the rim's plane
    pub bow: f64,
    /// contact of bronze on bronze (N/m^1.5), its loss (s/m), radius of the place (m)
    pub k: f64, pub lambda: f64, pub rc: f64,
    /// closing speed (m/s) at velocity 1 and 127
    pub v0: f64, pub v1: f64,
    /// tilt between the plates when the first edges touch, for a crash that closes at 2.1 m/s (rad), and about the other axis
    pub tilt: f64, pub twist: f64,
    /// the strap and the hand: spring (N/m), loss (kg/s); for tilting as a share of a rim held at the same stiffness
    pub hand_k: f64, pub hand_d: f64, pub hand_t: f64,
    /// speed of the first touch as a share of the closing speed the hands reach while the plates roll together
    pub kiss: f64,
    /// how the hands change with the closing speed (powers of speed / 2.5 m/s): first touch, pressing time, tilt
    pub kiss_v: f64, pub dwell_v: f64, pub tilt_v: f64,
    /// the knuckles against the cup, where the strap is gripped: loss (kg/s)
    pub knuckle: f64,
    /// loss of the slow modes at 250 Hz (1/s): the whole hand and the strap move with them (a guess)
    pub strap: f64,
    /// how long the hands press on (s) after the first touch, and the speed at which they part (share of the closing speed)
    pub dwell: f64, pub part: f64,
    /// sliding speed (share of the closing speed), distance of the grooves' unevenness (m), its height (m)
    pub slide: f64, pub groove: f64, pub rough: f64,
    /// the roll (one face led along the other's rim): lean between the plates (rad), turns of the lean per second, press of the hands (N)
    /// and sliding speed (m/s) at full strength, unsteadiness of the press (standard deviation, within about 0.15 s), height of the unevenness (m)
    pub roll_lean: f64, pub roll_turn: f64, pub roll_press: f64, pub roll_slide: f64, pub roll_sway: f64, pub roll_rough: f64,
    /// how many times stronger the press and the sliding are at full strength than the line through the recorded roll's gives
    pub roll_press_max: f64, pub roll_slide_max: f64,
    /// time within which the hands even out the unsteadiness of the press (s)
    pub roll_even: f64,
    /// how soon the hands follow the strength asked for, and how long the turning takes to get going (s)
    pub roll_follow: f64, pub roll_begin: f64,
    /// how firmly the hands steer the approach (kg/s): loose ones would let the plates part and slam together again
    pub roll_hold: f64,
    /// the brush (one edge drawn once across the other plate's face): time on the metal at the softest and the strongest (s), way (m), press (N)
    /// at full strength, how firmly the hands steer (kg/s), lean (rad), distance (m) and height (m) of the unevenness it meets
    pub brush_t0: f64, pub brush_t1: f64, pub brush_way: f64, pub brush_press: f64, pub brush_hold: f64, pub brush_lean: f64, pub brush_groove: f64, pub brush_rough: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { plate: Plate { flow: 1.43e5, flow_max: 0.115, loss: 0.974, loss_exp: 0.519, g_max: 2.36, mix: 0.666, hand: 8.0, ..Plate::default() }, tune: 1.03, offset: 0.030, bow: 0.020, k: 2.0e9, lambda: 1.04, rc: 1.0e-3, v0: 0.05, v1: 3.44, tilt: 0.140, twist: 0.011, kiss: 0.423, kiss_v: 0.232, dwell_v: 0.0, tilt_v: 0.814, knuckle: 45.0, strap: 1.64,
            hand_k: 400.0, hand_d: 8.4, hand_t: 0.04, dwell: 0.0724, part: 0.34, slide: 1.10, groove: 5.8e-4, rough: 2.28e-5,
            roll_lean: 0.03, roll_turn: 2.1, roll_press: 15.0, roll_slide: 0.35, roll_sway: 1.0, roll_rough: 2.5e-5, roll_hold: 100.0, roll_press_max: 2.7, roll_slide_max: 2.9, roll_even: 0.12, roll_follow: 0.06, roll_begin: 0.5,
            brush_t0: 0.40, brush_t1: 0.23, brush_way: 0.14, brush_press: 22.5, brush_hold: 32.0, brush_lean: 0.062, brush_groove: 5.5e-4, brush_rough: 3.1e-5 }
    }
}

/// One place: the shape of each plate there, its position from the first / second centre (m), the rest gap (m)
/// `wait`: samples during which it cannot close (see `REACH`)
struct Place { wait: u32, heard: [f64; 2], phi: [Vec<f32>; 2], pos: [(f64, f64); 2], rest: f64, c: f64, d_prev: f64, f: f64, s: f64 }

/// a plate as a whole: outward position (m), tilts (rad), and their speeds
#[derive(Clone, Copy, Default)]
struct Whole { x: [f64; 3], v: [f64; 3], m: [f64; 3] }

pub struct Piatti {
    p: Params, dt: f64, a: f64,
    plates: [Cymbal; 2], whole: [Whole; 2], places: Vec<Place>,
    /// how far a push of 1 N during one sample at place `i` closes or opens the gap at place `j` by bending the plates (m): `[i * places + j]`
    cross: Vec<f64>,
    /// scratch: the modes' displacements and pushes of this sample
    moved: [Vec<f32>; 2], push: [Vec<f32>; 2],
    /// `push` holds the pushes of the last sample, which the plates have still to take (`Cymbal::turn_with`)
    owed: bool,
    /// the hands: time since the start (s; < 0: at rest), first touch, closing speed, goal of each plate, sliding speed
    t: f64, touch: f64, speed: f64, kiss: f64, dwell: f64, goal: f64, slide: f64, grooves: Vec<f32>,
    damp_at: f64, near: bool, clock: u32, fast: f64,
    /// the roll: strength (< 0: none), its smoothed value, direction of the lean, unsteadiness, random numbers
    roll: f64, level: f64, lean: f64, sway: f64, slow: f64, drift: f64, rng: u64,
    /// the constant part of the roll's sound (`tick`)
    rest: f64,
    /// the strength of the roll the key asks for: it (re)starts once a crash or a slide is over
    want: Option<f64>,
    /// the brush: time left and whole time (s; 0: none), strength
    brush: f64, brush_all: f64, strength: f64,
    /// for measurements: samples with a contact, number of separate touches, the largest force (N), largest number of places at once, last touch (s)
    pub stat: Stat,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Stat { pub samples: u32, pub touches: u32, pub force: f64, pub at_once: u32, pub first: f64, pub last: f64, pub impulse: f64 }

impl Piatti {
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        // the bow is 20 mm high, the 16" plate's 17, the 14" one's 13.5 (analysis/cym_modes.py)
        let (tab, bow) = match size { 0 => (P18, p.bow), 2 => (P16, 0.85 * p.bow), 3 => (P14, 0.675 * p.bow), _ => (P20, p.bow) };
        let (mass, a) = (tab.0 as f64, tab.1 as f64);
        let mut plates = [Cymbal::plate(tab, 1, 1.0, sr, p.plate), Cymbal::plate(tab, 2, p.tune, sr, p.plate)];
        for c in &mut plates { c.rest_hand(0.2, p.knuckle); c.slow_loss(p.strap); c.look_ahead(); }
        let dt = 1.0 / sr; let mut places = vec![];
        // centres: the first at 0, the second below it
        let centre = [(0.0, 0.0), (0.0, -p.offset)];
        for rim in 0..2 { let face = 1 - rim;
            for i in 0..POINTS {
                let ang = (i as f64 + 0.25) / POINTS as f64 * std::f64::consts::TAU;
                let q = (centre[rim].0 + a * ang.cos(), centre[rim].1 + a * ang.sin());
                let pos = [(q.0 - centre[0].0, q.1 - centre[0].1), (q.0 - centre[1].0, q.1 - centre[1].1)];
                let r = (pos[face].0.powi(2) + pos[face].1.powi(2)).sqrt() / a; if r > 1.0 { continue; }
                let mut phi = [vec![], vec![]];
                phi[rim] = plates[rim].place(1.0, ang, p.rc);
                phi[face] = plates[face].place(r, pos[face].1.atan2(pos[face].0), p.rc);
                let c = plates[0].give(&phi[0]) + plates[1].give(&phi[1]) + dt * dt * pos.iter().map(|q| (1.0 + 4.0 * (q.0 * q.0 + q.1 * q.1) / (a * a)) / mass).sum::<f64>();
                let heard = [plates[0].heard(&phi[0]), plates[1].heard(&phi[1])];
                places.push(Place { wait: 0, heard, phi, pos, rest: bow * (1.0 - r * r), c, d_prev: 0.0, f: 0.0, s: 0.0 });
            }
        }
        let cross = places.iter().flat_map(|a| places.iter().map(|b| (0..2).map(|i| plates[i].across(&a.phi[i], &b.phi[i])).sum::<f64>()).collect::<Vec<_>>()).collect();
        let z = vec![0f32; places[0].phi[0].len()]; let (moved, push) = ([z.clone(), z.clone()], [z.clone(), z]);
        // unevenness of the grooves: numbers of standard deviation 1, read with straight lines between them
        let mut x = 0x2545_F491_4F6C_DD1Du64; let mut rnd = || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 };
        let grooves = (0..4096).map(|_| ((rnd() + rnd() + rnd()) * 1.0) as f32).collect();
        for (i, q) in places.iter_mut().enumerate() { q.s = i as f64 * 0.0137; }
        let i = 0.25 * mass * a * a; // a disc about its diameter
        let whole = [Whole { m: [mass, i, i], ..Default::default() }; 2];
        Piatti { p, dt, a, plates, whole, places, cross, moved, push, owed: false, t: -1.0, touch: -1.0, speed: 0.0, kiss: p.kiss, dwell: p.dwell, goal: 0.0, slide: 0.0, grooves, damp_at: f64::MAX, near: false, clock: 0, fast: 0.0, roll: -1.0, level: 0.0, lean: 1.2, sway: 0.0, slow: 0.0, drift: 0.0, rest: 0.0, want: None, brush: 0.0, brush_all: 1.0, strength: 0.0, rng: 0x9E37_79B9_7F4A_7C15, stat: Stat::default() }
    }

    /// vel 0..1; `secco`: the plates go to the chest this long after the first touch (s)
    pub fn crash(&mut self, vel: f64, secco: Option<f64>) {
        self.now(); let p = &self.p; let v = p.v0 * (p.v1 / p.v0).powf(vel.clamp(0.0, 1.0));
        self.speed = v; self.slide = v * p.slide; self.t = 0.0; self.touch = -1.0; self.damp_at = secco.unwrap_or(f64::MAX);
        self.stat = Stat::default();
        // the top edge leads (y > 0), the other side is still open: the softer, the flatter (teaching material), so that the
        // two touches stay about as far apart in time. The first edges are half a millisecond from touching
        let q = v / 2.5; let lean = 1.19 * q.powf(p.tilt_v).min(1.7); let (kiss, dwell) = ((p.kiss * q.powf(p.kiss_v)).clamp(0.05, 1.0), (p.dwell * q.powf(p.dwell_v)).clamp(0.02, 0.15)); let (tilt, twist) = (p.tilt * lean, p.twist * lean);
        let near = self.places.iter().map(|q| q.rest + (0..2).map(|i| 0.5 * twist * q.pos[i].0 - 0.5 * tilt * q.pos[i].1).sum::<f64>()).fold(f64::MAX, f64::min);
        self.kiss = kiss; self.dwell = dwell; let open = 5e-4 * v * kiss - near; self.goal = 0.5 * open;
        for w in &mut self.whole {
            w.x = [0.5 * open, 0.5 * twist, -0.5 * tilt]; w.v = [-0.5 * v * kiss, 0.0, 0.0];
        }
        self.goal += self.clear();
        for q in &mut self.places { q.d_prev = 0.0; q.f = 0.0; q.wait = 0; } self.clock = 0;
        self.roll = -1.0; self.brush = 0.0; self.near = true; for c in &mut self.plates { c.meet(true); }
    }
    /// the roll: strength 0..1, None: the plates part and ring on
    pub fn roll(&mut self, level: Option<f64>) {
        let Some(l) = level else { if self.roll >= 0.0 { self.roll = -1.0; self.apart(); } return; };
        if self.roll < 0.0 {
            self.now();
            self.brush = 0.0; self.level = 0.0; self.damp_at = f64::MAX; self.stat = Stat::default(); self.t = 0.0;
            // the plates are held ready: the edge is a hair from the other plate, so that the sound begins with the key
            let lean = [0.5 * self.p.roll_lean * self.lean.cos(), 0.5 * self.p.roll_lean * self.lean.sin()];
            let near = self.places.iter().map(|q| q.rest + (0..2).map(|i| lean[0] * q.pos[i].0 + lean[1] * q.pos[i].1).sum::<f64>()).fold(f64::MAX, f64::min);
            for w in &mut self.whole { w.x = [0.5 * (5e-5 - near), lean[0], lean[1]]; w.v = [0.0; 3]; }
            self.clear();
            for q in &mut self.places { q.d_prev = 0.0; q.f = 0.0; q.wait = 0; } self.clock = 0;
            if !self.near { self.near = true; for c in &mut self.plates { c.meet(true); } }
        }
        self.roll = l.clamp(0.0, 1.0);
    }
    /// the brush: one edge lies lightly on the other plate's face and is drawn across it once, without a blow. vel 0..1
    pub fn brush(&mut self, vel: f64) {
        self.now(); let p = &self.p; let l = vel.clamp(0.0, 1.0);
        self.brush_all = p.brush_t0 * (p.brush_t1 / p.brush_t0).powf(l); self.brush = self.brush_all; self.strength = 0.03 * (1.0f64 / 0.03).powf(l);
        self.roll = -1.0; self.damp_at = f64::MAX; self.stat = Stat::default(); self.t = 0.0; self.touch = -1.0;
        let tilt = p.brush_lean;
        let near = self.places.iter().map(|q| q.rest - tilt * q.pos[0].1.midpoint(q.pos[1].1)).fold(f64::MAX, f64::min);
        for w in &mut self.whole { w.x = [0.5 * (5e-5 - near), 0.0, -0.5 * tilt]; w.v = [0.0; 3]; }
        self.clear();
        for q in &mut self.places { q.d_prev = 0.0; q.f = 0.0; q.wait = 0; }
        self.clock = 0; self.near = true; for c in &mut self.plates { c.meet(true); }
    }
    /// Plates that still ring are set further apart if their vibration would otherwise begin inside each other (nothing changes
    /// for plates at rest); returns how far each was moved (m).
    fn clear(&mut self) -> f64 {
        for i in 0..2 { self.plates[i].moved(&mut self.moved[i]); }
        let whole = &self.whole; let moved = &self.moved;
        let least = self.places.iter().map(|q| q.rest + (0..2).map(|i| { let (w, r) = (&whole[i].x, q.pos[i]); w[0] + w[1] * r.0 + w[2] * r.1 + dot32(&q.phi[i], &moved[i]) }).sum::<f64>()).fold(f64::MAX, f64::min);
        let by = 0.5 * (-least).max(0.0); if by > 0.0 { for w in &mut self.whole { w.x[0] += by; } }
        by
    }
    fn lead_brush(&mut self) {
        let (p, dt) = (self.p, self.dt); self.brush -= dt;
        let x = (1.0 - self.brush / self.brush_all).clamp(0.0, 1.0);
        // the press swells and fades; the hand is quickest in the middle of its way
        let swell = (std::f64::consts::PI * x).sin();
        self.slide = p.brush_way / self.brush_all * 1.57 * swell; let press = p.brush_press * self.strength * swell * swell;
        let w0 = std::f64::consts::TAU * 4.0;
        for w in &mut self.whole {
            w.v[0] = (w.v[0] - dt * press / w.m[0]) / (1.0 + dt * p.brush_hold / w.m[0]); w.x[0] += dt * w.v[0];
            let to = [0.0, -0.5 * p.brush_lean];
            for i in 0..2 { w.v[i + 1] = (w.v[i + 1] + dt * w0 * w0 * (to[i] - w.x[i + 1])) / (1.0 + dt * 1.4 * w0); w.x[i + 1] += dt * w.v[i + 1]; }
        }
        if self.brush <= 0.0 { self.brush = 0.0; self.apart(); }
    }
    /// nothing is worked out ahead any more: something is about to touch the plates
    fn now(&mut self) {
        for c in &mut self.plates { c.now(); }
        if self.owed { self.owed = false; for i in 0..2 { self.plates[i].kick(&self.push[i]); } }
    }
    /// from here on the hands take the plates apart
    fn apart(&mut self) { self.speed = 0.5; self.touch = self.t - self.dwell; self.goal = 0.5 * (self.whole[0].x[0] + self.whole[1].x[0]); }
    /// the hands of the roll: they hold the lean, turn it slowly, and press lightly
    fn lead_roll(&mut self) {
        let (p, dt) = (self.p, self.dt);
        self.rng = self.rng.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F); let z = (self.rng >> 32) as f64 / 2f64.powi(31) - 1.0;
        let b = dt / 0.15; self.sway += -b * self.sway + (2.0 * b).sqrt() * 1.73 * z;
        // no hand jerks: smoothed once more (the factor keeps the standard deviation)
        self.slow += (1.58 * self.sway - self.slow) * dt / 0.1;
        // the hands correct what goes on for longer: without this the loudness would wander over a second, and hide a crescendo
        self.drift += (self.slow - self.drift) * dt / p.roll_even; let sway = self.slow - self.drift;
        self.level += ((0.15 + 0.85 * self.roll) - self.level) * dt / p.roll_follow;
        // the turning starts slowly, so that the first touch is no blow
        self.lean += std::f64::consts::TAU * p.roll_turn * (self.t / p.roll_begin).min(1.0) * (1.0 + 0.3 * sway).max(0.0) * dt;
        // above the strength of the recorded roll (about 80 of 127) the hands press and rub harder and harder: room for a crescendo
        let more = ((self.level - 0.686) / 0.314).max(0.0).powf(1.2);
        let press = p.roll_press * p.roll_press_max.powf(more) * self.level * (1.0 + p.roll_sway * sway).max(0.05);
        self.slide = p.roll_slide * p.roll_slide_max.powf(more) * self.level;
        let to = [0.5 * p.roll_lean * self.lean.cos(), 0.5 * p.roll_lean * self.lean.sin()];
        // the wrists hold the lean firmly (about 4 Hz, well damped); toward each other the plates are only pressed
        let w0 = std::f64::consts::TAU * 4.0;
        for w in &mut self.whole {
            w.v[0] = (w.v[0] - dt * press / w.m[0]) / (1.0 + dt * p.roll_hold / w.m[0]); w.x[0] += dt * w.v[0];
            for i in 0..2 { w.v[i + 1] = (w.v[i + 1] + dt * w0 * w0 * (to[i] - w.x[i + 1])) / (1.0 + dt * 1.4 * w0); w.x[i + 1] += dt * w.v[i + 1]; }
        }
    }
    /// what the plates vibrate with (J), and what they carry as wholes
    pub fn energy(&self) -> (f64, f64) {
        (self.plates.iter().map(|c| c.energy()).sum(), self.whole.iter().map(|w| (0..3).map(|i| 0.5 * w.m[i] * w.v[i] * w.v[i]).sum::<f64>()).sum())
    }

    /// the hands of a crash: they close, press on for a moment, and part
    fn lead(&mut self) {
        let (p, dt) = (self.p, self.dt);
        let since = if self.touch < 0.0 { -1.0 } else { self.t - self.touch };
        let lead = if since < 0.0 { -0.5 * self.speed * self.kiss } else if since < self.dwell { 0.0 } else { 0.5 * self.speed.max(0.3) * p.part };
        self.goal += lead * dt;
        // while they press on, a steady push that would bring the plates to the full closing speed
        let press = if since >= 0.0 && since < self.dwell { self.goal = 0.5 * (self.whole[0].x[0] + self.whole[1].x[0]); -0.5 * self.speed * (1.0 - self.kiss) / self.dwell } else { 0.0 };
        for w in &mut self.whole {
            w.v[0] += press * dt;
            let k = [p.hand_k, p.hand_t * p.hand_k * self.a * self.a, p.hand_t * p.hand_k * self.a * self.a];
            let d = [p.hand_d, p.hand_t * p.hand_d * self.a * self.a, p.hand_t * p.hand_d * self.a * self.a];
            let to = [self.goal, 0.0, 0.0]; let vt = [lead, 0.0, 0.0];
            for i in 0..3 {
                w.v[i] = (w.v[i] + dt / w.m[i] * (k[i] * (to[i] - w.x[i]) + d[i] * vt[i])) / (1.0 + dt * d[i] / w.m[i]);
                w.x[i] += dt * w.v[i];
            }
        }
    }

    /// One sample. The steady press of a roll leaves a constant in the sound (nothing one hears, but it takes up level): it is
    /// followed (10 Hz) and taken off. Without a roll `rest` is 0 and nothing changes.
    pub fn tick(&mut self) -> f64 {
        let x = self.sound();
        if self.roll >= 0.0 { self.rest += (x - self.rest) * 62.8 * self.dt; }
        else if self.rest != 0.0 { self.rest *= 1.0 - 62.8 * self.dt; if self.rest.abs() < 1e-12 { self.rest = 0.0; } }
        x - self.rest
    }
    fn sound(&mut self) -> f64 {
        // both plates are heard alike: after the stroke they are turned toward the audience
        let mut sum = 0.0;
        for i in 0..2 { sum += if self.near { self.plates[i].turn_with(self.owed.then_some(&self.push[i][..]), &mut self.moved[i]) } else { self.plates[i].tick() }; }
        self.owed = false;
        self.t += self.dt;
        // to the chest
        if self.touch >= 0.0 && self.roll < 0.0 && self.t - self.touch > self.damp_at { self.damp_at = f64::MAX; self.near = false; for c in &mut self.plates { c.meet(false); c.now(); c.damp(); } }
        if !self.near {
            // the roll's key is down: the roll goes on once the crash is over (in the recording about 0.45 s after it)
            if self.want.is_some() && self.t > 0.4 { self.roll(self.want); }
            return sum;
        }
        let (p, dt) = (self.p, self.dt);
        let rolling = self.roll >= 0.0; let brushing = self.brush > 0.0;
        let (rough, groove) = if rolling { (p.roll_rough, p.groove) } else if brushing { (p.brush_rough, p.brush_groove) } else { (p.rough, p.groove) };
        if rolling { self.lead_roll(); } else if brushing { self.lead_brush(); } else { self.lead(); }
        let since = if self.touch < 0.0 { -1.0 } else { self.t - self.touch };
        if self.clock == 0 {
            // the fastest approach (m/s) for the next samples
            self.clock = 64; let (e, _) = self.energy();
            self.fast = 0.3 + REACH * (2.0 * e / self.whole[0].m[0]).sqrt();
            for q in &mut self.places { q.wait = q.wait.min(1); }
        }
        self.clock -= 1;
        let moving: f64 = self.whole.iter().map(|w| w.v[0].abs() + (w.v[1].abs() + w.v[2].abs()) * self.a).sum();
        let mut now = 0; let ds = self.slide * dt; let count = self.places.len();
        // the places that push in this sample, and with what (N): a push also moves the places looked at after it
        let mut pushed = [(0usize, 0f64); 2 * POINTS];
        for (at, q) in self.places.iter_mut().enumerate() {
            q.s += ds;
            if q.wait > 0 { q.wait -= 1; continue; }
            let open: f64 = q.rest + (0..2).map(|i| { let (w, r) = (&self.whole[i].x, q.pos[i]); w[0] + w[1] * r.0 + w[2] * r.1 }).sum::<f64>();
            if open > 0.012 { q.d_prev = -1e-3; q.f = 0.0; continue; } // out of reach of any vibration
            let g = q.s / groove; let (i, f) = (g as usize, g.fract()); let (g0, g1) = (self.grooves[i & 4095] as f64, self.grooves[(i + 1) & 4095] as f64);
            let bump = rough * (g0 + (g1 - g0) * f);
            let bent = dot32(&q.phi[0], &self.moved[0]) + dot32(&q.phi[1], &self.moved[1]) + pushed[..now].iter().map(|&(j, f)| f * self.cross[j * count + at]).sum::<f64>();
            let free = bump - open - bent;
            let f = contact_force(free, q.c, p.k, 1.5, p.lambda, q.d_prev, dt, q.f);
            q.d_prev = free - q.c * f;
            if free < 0.0 { q.wait = ((-free / ((self.fast + moving) * dt)) as u32).saturating_sub(1).min(64); }
            if f > 0.0 {
                if q.f == 0.0 { self.stat.touches += 1; }
                self.stat.force = self.stat.force.max(f); self.stat.impulse += f * dt;
                let j = (f * dt) as f32;
                for i in 0..2 {
                    add32(&mut self.push[i], &q.phi[i], j, now == 0);
                    sum += q.heard[i] * f * dt;
                    let w = &mut self.whole[i]; let r = q.pos[i];
                    for (l, arm) in [1.0, r.0, r.1].into_iter().enumerate() { let dv = f * dt * arm / w.m[l]; w.v[l] += dv; w.x[l] += dv * dt; }
                }
                pushed[now] = (at, f); now += 1;
            }
            q.f = f;
        }
        self.owed = now > 0;
        let now = now as u32;
        if now > 0 { self.stat.samples += 1; self.stat.at_once = self.stat.at_once.max(now); if self.touch < 0.0 { self.touch = self.t; self.stat.first = self.t; } self.stat.last = self.t; }
        if rolling || brushing { return sum; }
        // parted for good (nothing is owed: the last touch is long over)
        if since > self.dwell && self.t - self.stat.last > 0.03 { self.near = false; for c in &mut self.plates { c.meet(false); } }
        sum
    }
}

impl Model for Piatti {
    fn strike(&mut self, s: Stroke) {
        match s.art {
            Art::Hit | Art::Muted => self.crash(s.vel, None),
            Art::Extra(1) => self.brush(s.vel),
            Art::Extra(_) => {}
        }
    }
    fn hold(&mut self, h: Option<Hold>) {
        self.want = h.map(|h| h.level);
        // not into a crash or a slide that is still going on
        if self.want.is_none() || self.roll >= 0.0 || !self.near { self.roll(self.want); }
    }
    /// to the chest, but no sooner than the stroke itself is over (the hands press on and part)
    fn damp(&mut self) {
        self.want = None; self.roll(None);
        if self.brush > 0.0 { self.brush = 0.0; self.apart(); }
        self.damp_at = self.dwell + 0.04;
    }
    fn silence(&mut self) {
        for c in &mut self.plates { c.meet(false); c.silence(); }
        self.near = false; self.owed = false; self.rest = 0.0; self.want = None; self.roll = -1.0; self.brush = 0.0; self.damp_at = f64::MAX; self.touch = -1.0;
    }
    fn is_silent(&self) -> bool { !self.near && self.want.is_none() && self.plates.iter().all(|c| c.is_silent()) }
    fn tick(&mut self) -> f64 { Piatti::tick(self) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(c: &mut Piatti, secs: f64) -> Vec<f64> { (0..(secs * 48000.0) as usize).map(|_| c.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }

    #[test]
    fn the_contacts_add_no_energy() {
        // plates thrown at each other without hands, grooves or losses of their own: what they had is all there is
        for vel in [0.3, 0.7, 1.0] {
            let mut p = Params { hand_k: 0.0, hand_d: 0.0, kiss: 1.0, kiss_v: 0.0, rough: 0.0, ..Params::default() }; p.plate.loss = 0.0;
            let mut c = Piatti::with(0, 48000.0, p); c.crash(vel, None);
            let (a, b) = c.energy(); let start = a + b; let mut top = 0f64;
            for _ in 0..9600 { c.tick(); let (a, b) = c.energy(); top = top.max(a + b); }
            assert!(c.stat.touches > 0 && top < 1.001 * start, "{vel}: {start} -> {top}, {:?}", c.stat);
        }
    }
    #[test]
    fn a_crash_is_two_touches_heard_as_one() {
        for size in 0..4 { for vel in [0.1, 0.5, 1.0] {
            let mut c = Piatti::with(size, 48000.0, Params::default()); c.crash(vel, None); let o = run(&mut c, 1.0);
            let top = o.iter().fold(0f64, |m, x| m.max(x.abs())); assert!(top.is_finite() && top > 1e-4 && top < 0.89, "{size} {vel}: {top}");
            assert!(!c.near && c.stat.last - c.stat.first < 0.25, "{size} {vel}: still touching {:?}", c.stat);
        } }
    }
    #[test]
    fn to_the_chest_it_stops_and_a_roll_goes_on() {
        let mut c = Piatti::with(0, 48000.0, Params::default()); c.crash(0.9, Some(0.3)); let o = run(&mut c, 1.0);
        // half a second after the chest took it: 50 dB down (the recording: more than 50 dB)
        assert!(rms(&o[40000..]) < 3e-3 * rms(&o[4800..9600]));
        let mut c = Piatti::with(0, 48000.0, Params::default()); c.roll(Some(0.6)); let o = run(&mut c, 3.0);
        let (a, b) = (rms(&o[48000..96000]), rms(&o[96000..])); assert!(a > 1e-4 && b > 0.4 * a && b < 2.5 * a, "{a} {b}");
        c.roll(None); let o = run(&mut c, 2.0); assert!(!c.near && rms(&o[72000..]) < 0.5 * b);
    }
    #[test]
    fn a_roll_grows_from_faint_to_nearly_a_crash() {
        for size in 0..4 {
            let mut c = Piatti::with(size, 48000.0, Params::default()); let mut last = 0.0; let mut first = 0.0;
            for l in [0.01, 0.3, 0.6, 0.8, 1.0] {
                c.roll(Some(l)); run(&mut c, 2.0); let o = run(&mut c, 2.0); let now = rms(&o); let top = o.iter().fold(0f64, |m, x| m.max(x.abs()));
                assert!(now > 1.3 * last && top < 0.5, "{size} {l}: {last} -> {now}, {top}"); if last == 0.0 { first = now; } last = now;
            }
            // at least 21.6 dB. The heavy pair has the least, 24.2 dB; the contacts are chaotic, so that the last digit of the
            // arithmetic (another processor) moves it by up to 0.2 dB
            assert!(last > 12.0 * first, "{size}: {first} -> {last}");
        }
    }
    #[test]
    fn a_brush_swells_without_a_blow_and_ends() {
        let mut soft = 0.0;
        for vel in [0.2, 0.6, 1.0] {
            let mut c = Piatti::with(0, 48000.0, Params::default()); c.brush(vel); let o = run(&mut c, 1.0);
            let (start, late) = (rms(&o[..960]), rms(&o[43200..])); let top = o[..28800].chunks(2400).map(rms).fold(0.0, f64::max);
            assert!(start < 0.3 * top && late < 0.5 * top && top > soft, "{vel}: {start} {top} {late}"); soft = top;
            assert!(!c.near && c.stat.last < 0.6, "{vel}: {:?}", c.stat);
        }
    }
    #[test]
    fn waiting_places_miss_no_touch() {
        // the shortcut (a place with an open gap is not looked at) changes nothing: the same sound with every place looked at always
        for how in 0..2 {
            let (mut a, mut b) = (Piatti::with(0, 48000.0, Params::default()), Piatti::with(0, 48000.0, Params::default()));
            for c in [&mut a, &mut b] { if how == 0 { c.crash(1.0, None); } else { c.roll(Some(1.0)); } }
            for i in 0..14400 { for q in &mut b.places { q.wait = 0; } let (x, y) = (a.tick(), b.tick()); assert!(x == y, "{how}: sample {i}: {x} {y}"); }
        }
    }
}
