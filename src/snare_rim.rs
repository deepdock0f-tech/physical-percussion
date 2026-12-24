//! The Snare Drum's strokes with the hoop: rimshot, the hoop alone (sul cerchio), closed rimshot
//! and stick on stick (docs/SNARE.md §10).
//!
//! One stick (a free–free rod: two rigid-body motions and its bending modes) can touch two things at once: the batter
//! head at one point and the hoop at another, each through its own one-sided Hertz contact. The strokes differ
//! only in where along the stick the two points lie, where the hand holds it and how it moves:
//! - rimshot: the tip on the head and the shaft on the hoop in the same moment, the stick turning about the hand;
//! - hoop alone: the shoulder of the stick on the hoop, no contact with the head;
//! - closed rimshot (`Art::Extra(1)`; "cross stick" in English): the tip rests on the head under the hand, the stick
//!   turns about it and its butt half meets the hoop;
//! - stick on stick (`Art::Extra(2)`; also "stick shot"): one stick rests with its tip on the head and its shaft on
//!   the hoop, the other strikes it. No hand on the head.
//!
//! The hoop belongs to the drum's body: both hoops, the tension rods, the lugs and the maple shell vibrate as one structure
//! (its modes: src/snare_rim_table.rs, from analysis/sd_rim.py). The hoop alone is struck with the bead of the stick on
//! hoops of pressed steel, the other strokes with the shaft on die-cast ones (docs/SNARE.md §10.3). The shell's motion as a
//! whole takes the edges of both heads along.
//!
//! Everything here works on the audio thread: no allocation, no lock.

use crate::gran_cassa::LOOK;
use crate::keymap::Art;
use crate::modal::{contact_force, dot32, push, Coeffs, Runs, CHUNK};
use crate::snare_rim_table::{BodyMode, STICK, STICK_MODES};
use std::f64::consts::PI;

const RHO_AIR: f64 = 1.2;
const C_AIR: f64 = 343.0;
pub const RODS: usize = 4;
/// bending modes of the stick
pub const NB_ROD: usize = 10;
/// the contact of the bead (m from the tip), as in analysis/sd_rim.py
const X_BEAD: f64 = 0.007;
/// the stick's modes: two rigid-body motions, then the bending modes
const NM: usize = NB_ROD + 2;
/// Classes as in docs/SNARE.md §10.5 (A physical, B computed, D provisional, F fitted to recordings)
#[derive(Clone, Copy, Debug)]
pub struct RimParams {
    /// false = these strokes sound as a plain stroke (as before)
    pub on: bool,
    // the stick (A: hickory, 5B size)
    pub len: f64, pub d: f64, pub e: f64, pub rho: f64,
    /// F: the wood's loss factor; the hand's damping (N s/m) where it holds the stick, for a held stick and for the
    /// closed rimshot (the palm)
    pub eta: f64, pub hand_c: f64, pub hand_c_cross: f64,
    /// A/D: Hertz stiffness (N/m^1.5) of the shaft on the hoop's edge and its Hunt–Crossley damping (s/m)
    pub k_hoop: f64, pub lambda_hoop: f64,
    /// where the hand holds the stick (m from the tip): rimshot and hoop alone
    pub x_hand: f64,
    /// hoop alone: the speed of the bead × the plain stroke's
    pub v_rim: f64,
    /// rimshot: the tip's r/a at the usual position; the head comes first by this much (m, scatter ± the same); speed ×
    pub r_shot: f64, pub shot_gap: f64, pub v_shot: f64,
    /// closed rimshot: the tip's r/a (beyond the centre), the contact and the palm (m from the tip), how
    /// long the stick is followed on the hoop (s), speed at the hoop × the plain stroke's; the palm lies on the head: this
    /// share of the muting hand and of the damping one together (CC64). The palm's steady weight makes no sound and is left out
    pub r_cross: f64, pub x_cross: f64, pub x_palm: f64, pub t_palm: f64, pub v_cross: f64, pub palm: f64,
    /// stick on stick: the resting stick's tip (r/a), where the other strikes it and where its hand holds it (m from its tip),
    /// the contact on the striking stick (m from its tip), speed × the plain stroke's, the resting hand's damping (N s/m)
    pub r_two: f64, pub x_hit: f64, pub x_hold: f64, pub x_two: f64, pub v_two: f64, pub hand_c_two: f64,
    /// A/D: Hertz stiffness (N/m^1.5) of one stick across the other
    pub k_wood: f64,
    /// F: as `k_hoop` for the closed rimshot, whose thick butt half lies across the hoop
    pub k_cross: f64,
    /// A/D: as `k_hoop` for the bead of the stick on the edge of a pressed hoop
    pub k_bead: f64,
    /// the head heard with these strokes (all but the closed rimshot): B: its modes' radiation loss from the drum in free
    /// air (as `Params::free_loss`); D: the direction it is heard from, from the head's axis (rad). docs/SNARE.md §10.4
    pub free_loss: bool, pub theta: f64,
    /// the drum's body (modes from analysis/sd_rim.py): F: the loss factor of its metal (hoops, rods and their joints);
    /// A/D: of the maple shell. A mode has both in the shares of its stiffness
    pub h_eta: f64, pub s_eta: f64,
    /// A/D: with pressed hoops, the loss factors of the rods with their threads and washers and of the head's collar under
    /// the hoop, of the stick's wood in shear; and the modes also lose what they radiate
    pub j_eta: f64, pub c_eta: f64, pub shear_eta: f64, pub rad_loss: f64,
    /// A: with pressed hoops, of the maple shell: 0.0083 along the grain (Ono and Norimoto's relation, docs/SNARE.md §10.3),
    /// with a little for the plies across it
    pub ply_eta: f64,
    /// the direction in which the stick pushes the head in the drum's modes: −1 inwards (the tables count outwards), +1 as
    /// the plain stroke does (docs/SNARE.md §10.7)
    pub push: f64,
    /// levels, 1 = as computed (B): the stick, the hoops, the shell
    pub g_stick: f64, pub g_hoop: f64, pub g_shell: f64,
}

impl Default for RimParams {
    fn default() -> Self {
        RimParams {
            on: true,
            len: 0.406, d: 0.015, e: 15.6e9, rho: 750.0,
            eta: 0.012, hand_c: 20.0, hand_c_cross: 30.0,
            k_hoop: 3.0e8, lambda_hoop: 0.12,
            x_hand: 0.26,
            v_rim: 1.2,
            r_shot: 0.55, shot_gap: 1.0e-3, v_shot: 1.8,
            r_cross: 0.45, x_cross: 0.31, x_palm: 0.05, t_palm: 0.12, v_cross: 1.0, palm: 0.05,
            r_two: 0.2, x_hit: 0.12, x_hold: 0.34, x_two: 0.05, v_two: 1.1, hand_c_two: 5.0, k_wood: 1.0e8, k_cross: 1.0e8, k_bead: 7e7, free_loss: true, theta: 50f64.to_radians(),
            h_eta: 0.002, s_eta: 0.016, j_eta: 0.02, c_eta: 0.02, shear_eta: 0.03, rad_loss: 1.0, ply_eta: 0.011,
            push: -1.0,
            g_stick: 1.0, g_hoop: 1.0, g_shell: 1.0,
        }
    }
}

#[derive(Clone)]
struct Rod {
    /// modes ring / contacts are computed
    on: bool, touch: bool,
    head: bool, hoop: bool, cross: bool,
    w: Vec<f32>, g_w: f64,
    q: [f64; NM], q1: [f64; NM], q2: [f64; NM], a1: [f64; NM], a2: [f64; NM], b: [f64; NM],
    p_head: [f64; NM], p_hoop: [f64; NM], p_hand: [f64; NM],
    gap_hoop: f64, d_head: f64, d_hoop: f64,
    k: f64, alpha: f64, lambda: f64, k_hoop: f64,
    hand_c: f64, hand_v: f64,
    age: u32, free_for: u32, hold: u32, struck: bool,
    acc: f64,
    /// the body it strikes: 0 with die-cast hoops, 1 with pressed hoops
    body: usize,
    /// the second stick, which strikes this one at `p_hit`
    two: bool,
    s: [f64; NM], s1: [f64; NM], s2: [f64; NM], sa1: [f64; NM], sa2: [f64; NM], sb: [f64; NM],
    rad: [f64; NM],
    p_hit: [f64; NM], p_s: [f64; NM], d_hit: f64, s_touch: bool,
}

pub struct Rim {
    p: RimParams,
    sr: f64, dt: f64,
    rods: Vec<Rod>,
    any: bool,
    /// the drum with die-cast hoops, and with pressed ones (the hoop alone)
    bodies: [Body; 2],
    r_hoop: f64,
    /// per mode of the drum: the force on it per metre the shell's edge goes down (m = 0 and the cos part of m = 1)
    edge: Vec<f64>, edge_idx: Vec<(u32, u8)>,
    // radiation of the stick's bending modes and its rigid motion
    s_rad: [f64; NM], lp: f64, lp_k: f64,
}

/// Modes of a structure struck at one place (mass-normalised): recursion, force input, state, and what is read from
/// them each sample: the motion at the place struck, the sound, the motion of the whole along the axis and as a tilt.
/// A force adds its share to each reading (`now`), so one pass over the modes per sample is enough.
struct Bank { a1: Vec<f64>, a2: Vec<f64>, b_at: Vec<f64>, at: Vec<f64>, rad: Vec<f64>, axial: Vec<f64>, tilt: Vec<f64>, q: Vec<f64>, q1: Vec<f64>,
    /// per newton in this sample: motion at the place struck (its compliance), sound, axial, tilt
    now: Read, runs: Runs, inv_w2: Vec<f64>, lim2: Vec<f64> }
#[derive(Clone, Copy, Default)]
struct Read { u: f64, y: f64, x0: f64, x1: f64 }
/// A': a mode of the body is taken to be at rest when its sound is below this (Pa at 1 m; ×0.02 = full scale) and its
/// motion below this (m)
const REST_PA: f64 = 1.0e-7;
const REST_M: f64 = 1.0e-9;
/// The drum's body: its modes; whether it sounds, the readings of this sample, the force on it, samples since the last look.
struct Body { bank: Bank, on: bool, now: Read, force: f64, since: u32 }

impl Bank {
    /// `modes`: (f, decay rate (1/s), radiation, at, axial, tilt)
    fn new(modes: impl Iterator<Item = (f64, f64, f64, f64, f64, f64)>, dt: f64) -> Self {
        let mut s = Bank { a1: vec![], a2: vec![], b_at: vec![], at: vec![], rad: vec![], axial: vec![], tilt: vec![], q: vec![], q1: vec![], now: Read::default(), runs: Runs::new(0), inv_w2: vec![], lim2: vec![] };
        for (f, g, rad, at, axial, tilt) in modes {
            let w = 2.0 * PI * f;
            // (above the sampled range: no motion)
            if w * dt >= 0.9 * PI { continue; }
            let (a1, a2, b) = pole(w, g, dt);
            let rad = rad * second(w, dt);
            let iw = 0.25 / (0.5 * w * dt).sin().powi(2);
            s.a1.push(a1); s.a2.push(a2); s.b_at.push(b * at); s.rad.push(rad); s.at.push(at); s.axial.push(axial); s.tilt.push(tilt);
            s.now.u += at * b * at; s.now.y += rad * b * at; s.now.x0 += axial * b * at; s.now.x1 += tilt * b * at;
            let place = at.abs().max(axial.abs()).max(tilt.abs());
            s.inv_w2.push(iw); s.lim2.push((REST_PA * iw / rad.abs().max(1e-30)).min(REST_M / place.max(1e-30)).powi(2));
        }
        let n = s.a1.len();
        s.q = vec![0.0; n]; s.q1 = vec![0.0; n]; s.runs = Runs::new(n);
        s
    }
    /// The free step and the readings after it.
    fn step(&mut self) -> Read {
        const L: usize = CHUNK;
        let mut t = Read::default();
        let mut s = [[0.0f64; L]; 4];
        for &(a, e) in self.runs.get() {
            let (q, q1) = (&mut self.q[a..e], &mut self.q1[a..e]);
            let (a1, a2, at, rad, ax, ti) = (&self.a1[a..e], &self.a2[a..e], &self.at[a..e], &self.rad[a..e], &self.axial[a..e], &self.tilt[a..e]);
            let n = q.len();
            let mut i = 0;
            while i + L <= n {
                let q: &mut [f64; L] = (&mut q[i..i + L]).try_into().unwrap();
                let q1: &mut [f64; L] = (&mut q1[i..i + L]).try_into().unwrap();
                macro_rules! c { ($v:ident) => { <&[f64; L]>::try_from(&$v[i..i + L]).unwrap() } }
                let (a1, a2, at, rad, ax, ti) = (c!(a1), c!(a2), c!(at), c!(rad), c!(ax), c!(ti));
                let mut qn = [0.0; L];
                for l in 0..L { qn[l] = a1[l] * q[l] - a2[l] * q1[l]; }
                for l in 0..L { s[0][l] += at[l] * qn[l]; s[1][l] += rad[l] * (qn[l] - 2.0 * q[l] + q1[l]); }
                for l in 0..L { s[2][l] += ax[l] * qn[l]; s[3][l] += ti[l] * qn[l]; }
                *q1 = *q; *q = qn;
                i += L;
            }
            while i < n {
                let qn = a1[i] * q[i] - a2[i] * q1[i];
                t.u += at[i] * qn; t.y += rad[i] * (qn - 2.0 * q[i] + q1[i]); t.x0 += ax[i] * qn; t.x1 += ti[i] * qn;
                q1[i] = q[i]; q[i] = qn;
                i += 1;
            }
        }
        let [u, y, x0, x1] = s.map(|a| a.iter().sum::<f64>());
        Read { u: t.u + u, y: t.y + y, x0: t.x0 + x0, x1: t.x1 + x1 }
    }
    /// A force at the place struck, after the step; the readings follow it.
    fn push(&mut self, f: f64, r: &mut Read) {
        self.runs.wake();
        for (q, b) in self.q.iter_mut().zip(&self.b_at) { *q += b * f; }
        r.u += self.now.u * f; r.y += self.now.y * f; r.x0 += self.now.x0 * f; r.x1 += self.now.x1 * f;
    }
    /// Lets the modes that have died away rest; true when none is left.
    fn rest(&mut self) -> bool {
        self.runs.cull(0, &mut self.q, &mut self.q1, &self.inv_w2, &self.lim2);
        self.runs.is_empty()
    }
    fn reset(&mut self) { self.q.fill(0.0); self.q1.fill(0.0); self.runs.wake(); }
}

/// free–free bending: β L
fn beta(k: usize) -> f64 { match k { 0 => 4.730041, 1 => 7.853205, 2 => 10.995608, 3 => 14.137165, _ => (2 * k + 3) as f64 * PI / 2.0 } }

/// shape of the stick's mode i at ξ = x / L (mean square 1 over the length)
fn rod_shape(i: usize, xi: f64) -> f64 {
    match i {
        0 => 1.0,
        1 => 12f64.sqrt() * (xi - 0.5),
        _ => {
            let b = beta(i - 2);
            // written with decaying exponentials from both ends (cosh − σ sinh loses all digits for high modes)
            let sg = (b.cosh() - b.cos()) / (b.sinh() - b.sin());
            let grow = if b < 30.0 { (1.0 - sg) * 0.5 * (b * xi).exp() } else { 0.0 };
            0.5 * (1.0 + sg) * (-b * xi).exp() + grow + (b * xi).cos() - sg * (b * xi).sin()
        }
    }
}

/// rms over all directions of |∫ shape · e^{i k x cos α} · cos ψ dx|: a line of dipoles (ψ: from the direction of motion)
fn line_rms(k: f64, l: f64, shape: &dyn Fn(f64) -> f64) -> f64 {
    let (nt, nx) = (48, 400);
    let mut s = 0.0;
    for it in 0..nt {
        let mu = -1.0 + 2.0 * (it as f64 + 0.5) / nt as f64; // cos α along the rod
        let (mut re, mut im) = (0.0, 0.0);
        for ix in 0..nx {
            let x = (ix as f64 + 0.5) / nx as f64;
            let v = shape(x) * l / nx as f64;
            re += v * (k * l * x * mu).cos(); im += v * (k * l * x * mu).sin();
        }
        // cos²ψ averaged around the rod = (1 − μ²) / 2
        s += (re * re + im * im) * 0.5 * (1.0 - mu * mu);
    }
    (s / nt as f64).sqrt()
}

/// a decaying two-pole: (a1, a2, b) for unit mass
fn pole(w: f64, g: f64, dt: f64) -> (f64, f64, f64) {
    let r = (-g * dt).exp();
    let wd = (w * w - g * g).max(1e-6).sqrt();
    (2.0 * r * (wd * dt).cos(), r * r, r * dt * (wd * dt).sin() / wd)
}

impl Rim {
    /// `edge`: per mode (index, order m, force per metre of edge displacement outwards); `n` = number of the drum's modes
    pub fn new(p: RimParams, tabs: [&[BodyMode]; 2], radius: f64, sr: f64, n: usize, edge: Vec<(u32, u8, f64)>) -> Self {
        let dt = 1.0 / sr;
        let r = radius + 0.009;
        let rod = Rod { on: false, touch: false, head: false, hoop: false, cross: false, w: vec![0.0; n], g_w: 0.0, q: [0.0; NM], q1: [0.0; NM], q2: [0.0; NM], a1: [0.0; NM], a2: [0.0; NM], b: [0.0; NM], p_head: [0.0; NM], p_hoop: [0.0; NM], p_hand: [0.0; NM], gap_hoop: 0.0, d_head: 0.0, d_hoop: 0.0, k: 0.0, alpha: 1.5, lambda: 0.0, k_hoop: 0.0, hand_c: 0.0, hand_v: 0.0, age: 0, free_for: 0, hold: 0, struck: false, acc: 0.0, body: 0, two: false, s: [0.0; NM], s1: [0.0; NM], s2: [0.0; NM], sa1: [0.0; NM], sa2: [0.0; NM], sb: [0.0; NM], rad: [0.0; NM], p_hit: [0.0; NM], p_s: [0.0; NM], d_hit: 0.0, s_touch: false };
        // tabs: die-cast hoops, pressed hoops
        let bodies = std::array::from_fn(|k| { let tab = tabs[k]; Body {
            bank: Bank::new(tab.iter().map(|m| {
                let w = 2.0 * PI * m.f;
                let rad = (m.shell * p.g_shell).hypot(m.hoops * p.g_hoop);
                // the drum on its stand (below 60 Hz) is strongly damped
                let g = if m.f < 60.0 { 0.5 * w }
                    else if k == 1 { 0.5 * w * (m.wood * p.ply_eta + m.rods * p.j_eta + m.collar * p.c_eta + (1.0 - m.wood - m.rods - m.collar) * p.h_eta) + p.rad_loss * 2.0 * PI * (rad * w).powi(2) / (RHO_AIR * C_AIR) }
                    else { 0.5 * (m.wood * p.s_eta + (1.0 - m.wood) * p.h_eta) * w };
                (m.f, g, rad, m.at, m.axial, m.tilt)
            }), dt),
            on: false, now: Read::default(), force: 0.0, since: 0,
        } });
        let mut s = Rim { p, sr, dt, rods: vec![rod; RODS], any: false, bodies,
            r_hoop: r,
            edge: edge.iter().map(|e| e.2).collect(), edge_idx: edge.iter().map(|e| (e.0, e.1)).collect(), s_rad: [0.0; NM], lp: 0.0, lp_k: 0.0 };
        // the stick's bending modes
        let c = p.d / 4.0 * (p.e / p.rho).sqrt();
        let s_air = 2.0 * PI * p.d * p.d / 4.0;
        for k in 0..NB_ROD {
            let w = (beta(k) / p.len).powi(2) * c;
            if w * dt < 0.9 * PI { s.s_rad[k + 2] = RHO_AIR * s_air * w / (4.0 * PI * C_AIR) * line_rms(w / C_AIR, p.len, &|x| rod_shape(k + 2, x)) * second(w, dt); }
        }
        // its motion as a whole: p = ρ S L / (4π c) d(acceleration)/dt, held above the frequency where the stick is as
        // long as the sound (there the ends no longer add up)
        let wl = C_AIR / (0.5 * p.len);
        s.lp_k = (-wl * dt).exp();
        s.s_rad[0] = RHO_AIR * s_air * p.len / (4.0 * PI * C_AIR) * wl / 3f64.sqrt();
        s
    }

    pub fn active(&self) -> bool { self.any || self.bodies.iter().any(|b| b.on) }

    pub fn reset(&mut self) {
        for r in self.rods.iter_mut() { r.on = false; r.touch = false; }
        self.any = false; self.lp = 0.0;
        for b in self.bodies.iter_mut() { b.on = false; b.bank.reset(); }
    }

    /// r/a of the tip on the head for this stroke, and the angle (the stick lies along a diameter through the player's side)
    pub fn tip(&self, art: Art, r_shot: f64) -> (f64, f64) {
        if art == Art::Extra(1) { (self.p.r_cross, PI) } else if art == Art::Extra(2) { (self.p.r_two, 0.0) } else { (r_shot, 0.0) }
    }

    /// Starts a stroke. `fill(w)` writes the head's shape at the tip and returns (compliance, displacement inwards) there.
    /// `v`: the plain stroke's speed (m/s); (`k`, `alpha`, `lambda`): the tip's contact on the head; `u`: a random −1..1
    pub fn strike(&mut self, art: Art, v: f64, r_tip: f64, radius: f64, k: f64, alpha: f64, lambda: f64, u: f64, fill: &mut dyn FnMut(&mut [f32]) -> (f64, f64)) {
        let p = self.p;
        let slot = self.rods.iter().position(|r| !r.on).unwrap_or_else(|| (0..RODS).max_by_key(|&i| self.rods[i].age).unwrap());
        let (cross, shot, two) = (art == Art::Extra(1), art == Art::Extra(0), art == Art::Extra(2));
        let x_tip = 0.004;
        let (x_hoop, x_hand, hc) = if cross { (p.x_cross, p.x_palm, p.hand_c_cross) }
            else if two { (x_tip + (self.r_hoop - r_tip * radius).max(0.03), p.x_hold, p.hand_c_two) }
            else if shot { (x_tip + (self.r_hoop - r_tip * radius).max(0.03), p.x_hand, p.hand_c) } else { (X_BEAD, p.x_hand, p.hand_c) };
        let dt = self.dt;
        let r = &mut self.rods[slot];
        let (g_w, head) = if cross || shot || two { fill(&mut r.w) } else { (0.0, 0.0) };
        let mass = p.rho * PI * p.d * p.d / 4.0 * p.len;
        let c = p.d / 4.0 * (p.e / p.rho).sqrt();
        for i in 0..NM {
            let at = |x: f64| rod_shape(i, x / p.len);
            r.p_head[i] = at(x_tip); r.p_hoop[i] = at(x_hoop); r.p_hand[i] = at(x_hand);
            r.q[i] = 0.0; r.q1[i] = 0.0; r.q2[i] = 0.0;
            if i < 2 { r.a1[i] = 2.0; r.a2[i] = 1.0; r.b[i] = dt * dt / mass; continue; }
            let w = (beta(i - 2) / p.len).powi(2) * c;
            if w * dt > 0.9 * PI { r.a1[i] = 0.0; r.a2[i] = 0.0; r.b[i] = 0.0; r.p_head[i] = 0.0; r.p_hoop[i] = 0.0; continue; }
            // the palm covers some 5 cm of the stick: no mode has a node under all of it
            let grip = if cross { (0..5).map(|j| at((x_hand + 0.0125 * (j as f64 - 2.0)).max(0.0)).powi(2)).sum::<f64>() / 5.0 } else { r.p_hand[i] * r.p_hand[i] };
            let g = 0.5 * p.eta * w + hc * grip / (2.0 * mass);
            let (a1, a2, b) = pole(w, g, dt);
            r.a1[i] = a1; r.a2[i] = a2; r.b[i] = b / mass;
        }
        r.rad = self.s_rad;
        // the hoop alone is tapped with the bead of the stick: its taper makes the tip light
        let bead = art == Art::Extra(3);
        r.body = bead as usize;
        let (mut xc, mut rg) = ( 0.5 * p.len, p.len / 12f64.sqrt());
        if bead {
            let (rm, air); (rm, xc, rg, air) = STICK;
            r.p_hoop[0] = 1.0; r.p_hand[0] = 1.0; r.p_hoop[1] = (x_hoop - xc) / rg; r.p_hand[1] = (x_hand - xc) / rg;
            for i in 0..2 { r.b[i] = dt * dt / rm; }
            r.rad[0] = RHO_AIR * air / (4.0 * PI * C_AIR) * C_AIR / (0.5 * p.len) / 3f64.sqrt();
            for (j, &(f, at, hand, rad, shear)) in STICK_MODES.iter().enumerate() {
                let (i, w) = (j + 2, 2.0 * PI * f);
                if w * dt > 0.9 * PI { r.a1[i] = 0.0; r.a2[i] = 0.0; r.b[i] = 0.0; r.p_hoop[i] = 0.0; r.rad[i] = 0.0; continue; }
                (r.p_hoop[i], r.p_hand[i], r.rad[i]) = (at * rm.sqrt(), hand * rm.sqrt(), rad * rm.sqrt() * second(w, dt));
                let (a1, a2, b) = pole(w, 0.5 * (p.eta + shear * (p.shear_eta - p.eta)) * w + hc * hand * hand / 2.0, dt);
                r.a1[i] = a1; r.a2[i] = a2; r.b[i] = b / rm;
            }
        }
        r.two = two; r.s_touch = two; r.d_hit = -1.0;
        r.s = [0.0; NM]; r.s1 = [0.0; NM]; r.s2 = [0.0; NM];
        if two {
            // the striking stick: as the hoop alone's, held at x_hand and turning about it, its contact at x_two
            let sl = v * p.v_two / (p.x_two - p.x_hand) * p.len;
            for i in 0..NM {
                r.p_hit[i] = rod_shape(i, p.x_hit / p.len); r.p_s[i] = rod_shape(i, p.x_two / p.len);
                if i < 2 { r.sa1[i] = 2.0; r.sa2[i] = 1.0; r.sb[i] = dt * dt / mass; continue; }
                let w = (beta(i - 2) / p.len).powi(2) * c;
                if w * dt > 0.9 * PI { r.sa1[i] = 0.0; r.sa2[i] = 0.0; r.sb[i] = 0.0; r.p_hit[i] = 0.0; r.p_s[i] = 0.0; continue; }
                let g = 0.5 * p.eta * w + p.hand_c * rod_shape(i, p.x_hand / p.len).powi(2) / (2.0 * mass);
                let (a1, a2, b) = pole(w, g, dt);
                r.sa1[i] = a1; r.sa2[i] = a2; r.sb[i] = b / mass;
            }
            let (v0, v1) = (sl * (0.5 - p.x_hand / p.len), sl / 12f64.sqrt());
            r.s[0] = head - 2.0 * dt * v0; r.s[1] = -2.0 * dt * v1;
            r.s1[0] = r.s[0] - dt * v0; r.s1[1] = r.s[1] - dt * v1;
        }
        // the stick turns about the hand (held) or about its tip (closed rimshot): speed u(x) = vm (x − x0) / (x1 − x0)
        let (x0, x1, vm) = if two { (0.0, 1.0, 0.0) } else if cross { (x_tip, x_hoop, v * p.v_cross) } else if shot { (x_hand, x_tip, v * p.v_shot) } else { (x_hand, x_hoop, v * p.v_rim) };
        let slope = vm / (x1 - x0) * p.len;             // per ξ
        let v0 = slope * (xc - x0) / p.len;
        let v1 = slope * rg / p.len;
        // start two samples of travel short of the first contact
        r.q[0] = head; r.q1[0] = head;
        let back = 2.0 * dt;
        if !cross { r.q[0] -= v0 * back; r.q[1] = -v1 * back; } else { r.q[0] -= v0 * back; r.q[1] = -v1 * back; }
        r.q1[0] = r.q[0] - v0 * dt; r.q1[1] = r.q[1] - v1 * dt;
        r.q2[0] = r.q1[0]; r.q2[1] = r.q1[1];
        // the hoop's surface where the shaft would be with the tip at the head, further by the gap of a rimshot
        r.gap_hoop = head + if shot { p.shot_gap * (1.0 + u) } else { 0.0 };
        r.g_w = g_w; r.k = k; r.k_hoop = if cross { p.k_cross } else if bead { p.k_bead } else { p.k_hoop }; r.alpha = alpha; r.lambda = lambda;
        r.d_head = -1.0; r.d_hoop = -1.0;
        r.hand_c = hc; r.hand_v = slope * (x_hand - x0) / p.len;
        r.on = true; r.touch = true; r.head = cross || shot || two; r.hoop = true; r.cross = cross || two;
        r.age = 0; r.free_for = 0; r.struck = false; r.acc = 0.0;
        r.hold = if cross || two { (p.t_palm * self.sr) as u32 } else { 0 };
        self.any = true;
    }

    /// One sample. `q`, `v`, `c`: the drum's modes (after their free step), `modal::step`. Returns the stick's force on
    /// the head (N), the pressure (Pa at 1 m) of the stick and the hoop, and what the blows on the modes add to the two sums of
    /// the heads' sound.
    pub fn tick(&mut self, q: &mut [f32], v: &mut [f32], c: &Coeffs) -> (f64, f64, (f64, f64)) {
        let mut heard = (0.0, 0.0);
        let dt = self.dt;
        let mut out = 0.0;
        let mut f_head = 0.0;
        // the bodies: free step
        for h in self.bodies.iter_mut() {
            h.now = if h.on { h.bank.step() } else { Read::default() };
            h.force = 0.0;
        }
        let mut acc = 0.0;
        let mut any = false;
        for r in self.rods.iter_mut().filter(|r| r.on) {
            let (hoop_u, hoop_c) = (self.bodies[r.body].now.u, self.bodies[r.body].bank.now.u);
            r.age += 1;
            for i in 0..NM {
                let n = r.a1[i] * r.q[i] - r.a2[i] * r.q1[i];
                r.q2[i] = r.q1[i]; r.q1[i] = r.q[i]; r.q[i] = n;
            }
            if r.two { for i in 0..NM {
                let n = r.sa1[i] * r.s[i] - r.sa2[i] * r.s1[i];
                r.s2[i] = r.s1[i]; r.s1[i] = r.s[i]; r.s[i] = n;
            } }
            if r.touch {
                // the hand: carries the stick on until it lands, then stops; the palm presses (closed rimshot)
                let vh = (r.p_hand[0] * (r.q1[0] - r.q2[0]) + r.p_hand[1] * (r.q1[1] - r.q2[1])) / dt;
                let fh = -r.hand_c * (vh - if r.struck { 0.0 } else { r.hand_v });
                for i in 0..2 { r.q[i] += r.b[i] * r.p_hand[i] * fh; }
                let (mut yt, mut yh, mut c11, mut c12, mut c22) = (0.0, 0.0, r.g_w, 0.0, hoop_c);
                for i in 0..NM {
                    yt += r.p_head[i] * r.q[i]; yh += r.p_hoop[i] * r.q[i];
                    c11 += r.b[i] * r.p_head[i] * r.p_head[i]; c12 += r.b[i] * r.p_head[i] * r.p_hoop[i]; c22 += r.b[i] * r.p_hoop[i] * r.p_hoop[i];
                }
                // the head's outward displacement is positive in the drum's modes; the stick pushes it inwards
                let mut d1 = if r.head { yt - self.p.push * dot32(q, &r.w) } else { -1.0 };
                let mut d2 = yh - r.gap_hoop - hoop_u;
                let (mut f1, mut f2) = (0.0, 0.0);
                if r.two {
                    // the other stick's blow comes in as a third contact
                    let (mut d3, mut c33, mut c13, mut c23) = (0.0, 0.0, 0.0, 0.0);
                    for i in 0..NM {
                        d3 += r.p_s[i] * r.s[i] - r.p_hit[i] * r.q[i];
                        c33 += r.sb[i] * r.p_s[i] * r.p_s[i] + r.b[i] * r.p_hit[i] * r.p_hit[i];
                        c13 += r.b[i] * r.p_head[i] * r.p_hit[i]; c23 += r.b[i] * r.p_hoop[i] * r.p_hit[i];
                    }
                    let mut f3 = 0.0;
                    for _ in 0..20 {
                        let o = (f1, f2, f3);
                        f3 = if r.s_touch { hertz(d3 + c13 * f1 + c23 * f2, c33, self.p.k_wood, 1.5, self.p.lambda_hoop, r.d_hit, dt, f3) } else { 0.0 };
                        f1 = hertz(d1 - c12 * f2 + c13 * f3, c11, r.k, r.alpha, r.lambda, r.d_head, dt, f1);
                        f2 = hertz(d2 - c12 * f1 + c23 * f3, c22, r.k_hoop, 1.5, self.p.lambda_hoop, r.d_hoop, dt, f2);
                        if (f1 - o.0).abs() + (f2 - o.1).abs() + (f3 - o.2).abs() < 1e-6 { break; }
                    }
                    let gone = r.d_hit > 0.0 && f3 == 0.0;
                    r.d_hit = d3 + c13 * f1 + c23 * f2 - c33 * f3;
                    // it rebounds and the hand takes it away
                    if gone { r.s_touch = false; }
                    if f3 > 0.0 {
                        r.struck = true;
                        for i in 0..NM { r.q[i] += r.b[i] * r.p_hit[i] * f3; r.s[i] -= r.sb[i] * r.p_s[i] * f3; }
                        acc += f3 * (r.b[0] - r.sb[0]) / (dt * dt);
                    }
                    d1 += c13 * f3; d2 += c23 * f3;
                } else if d1 > 0.0 || d2 > 0.0 || c12 < 0.0 {
                    for _ in 0..12 {
                        let o = (f1, f2);
                        f1 = if r.head { hertz(d1 - c12 * f2, c11, r.k, r.alpha, r.lambda, r.d_head, dt, f1) } else { 0.0 };
                        f2 = hertz(d2 - c12 * f1, c22, r.k_hoop, 1.5, self.p.lambda_hoop, r.d_hoop, dt, f2);
                        if (f1 - o.0).abs() + (f2 - o.1).abs() < 1e-6 { break; }
                    }
                }
                r.d_head = d1 - c12 * f2 - c11 * f1;
                r.d_hoop = d2 - c12 * f1 - c22 * f2;
                if f1 > 0.0 || f2 > 0.0 {
                    for i in 0..NM { r.q[i] -= r.b[i] * (r.p_head[i] * f1 + r.p_hoop[i] * f2); }
                    if f1 > 0.0 { let (sb, sc) = push(q, v, c, &r.w, self.p.push * f1); heard.0 += sb; heard.1 += sc; }
                    f_head += f1; self.bodies[r.body].force += f2;
                    if f2 > 0.0 || !r.cross { r.struck = true; }
                    r.free_for = 0;
                } else if r.struck { r.free_for += 1; }
                acc -= (f1 + f2) * r.b[0] / (dt * dt);
                // the hand takes the stick away after the rebound; the closed rimshot stays until the palm lifts
                if (!r.cross && r.free_for as f64 > 0.004 * self.sr) || (r.cross && r.age > r.hold) || r.age as f64 > 0.5 * self.sr { r.touch = false; }
            }
            let mut e = 0.0f64;
            for i in 2..NM {
                let v = r.rad[i] * (r.q[i] - 2.0 * r.q1[i] + r.q2[i]);
                out += self.p.g_stick * v; e = e.max(v.abs());
                if r.two { let v = self.s_rad[i] * (r.s[i] - 2.0 * r.s1[i] + r.s2[i]); out += self.p.g_stick * v; e = e.max(v.abs()); }
            }
            if !r.touch && e < 1e-7 { r.on = false; }
            any |= r.on;
        }
        self.any = any;
        // the stick's motion as a whole
        self.lp = self.lp_k * self.lp + (1.0 - self.lp_k) * acc;
        out += self.p.g_stick * self.s_rad[0] * (acc - self.lp);
        // the bodies: hoops, rods, lugs, shell
        for h in self.bodies.iter_mut() {
            if h.force > 0.0 { h.on = true; h.bank.push(h.force, &mut h.now); }
            if !h.on { continue; }
            out += h.now.y;
            // the shell's motion as a whole takes the heads' edges along: along the axis (order 0) and as a tilt (order 1)
            for (&(i, m), &f) in self.edge_idx.iter().zip(&self.edge) {
                let i = i as usize;
                let d = (self.p.push * c.b[i] as f64 * f * if m & 1 == 0 { h.now.x0 } else { h.now.x1 }) as f32;
                q[i] += d; v[i] += d; heard.0 += (c.gb[i] * d) as f64; heard.1 += (c.gc[i] * d) as f64;
            }
            h.since += 1;
            if h.since >= LOOK && !any {
                h.since = 0;
                if h.bank.rest() { h.on = false; h.bank.reset(); }
            }
        }
        (f_head, out, heard)
    }
}

/// second difference → acceleration at the frequency w
fn second(w: f64, dt: f64) -> f64 { let s = (0.5 * w * dt).sin(); w * w / (4.0 * s * s) }

/// The contact force (`modal::contact_force`); a gap before the touch counts as no compression
#[inline]
fn hertz(free: f64, c: f64, k: f64, alpha: f64, lambda: f64, d_prev: f64, dt: f64, guess: f64) -> f64 {
    contact_force(free, c, k, alpha, lambda, d_prev.max(0.0), dt, guess)
}
