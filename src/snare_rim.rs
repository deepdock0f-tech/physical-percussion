//! The Snare Drum's strokes with the hoop: rimshot, the hoop alone (sul cerchio), closed rimshot
//! and cross stick with two sticks (docs/SNARE.md §10).
//!
//! One stick (a free–free rod: two rigid-body motions and its bending modes) can touch two things at once: the batter
//! head at one point and the hoop at another, each through its own one-sided Hertz contact. The strokes differ
//! only in where along the stick the two points lie, where the hand holds it and how it moves:
//! - rimshot: the tip on the head and the shaft on the hoop in the same moment, the stick turning about the hand;
//! - hoop alone: the shoulder of the stick on the hoop, no contact with the head;
//! - closed rimshot (`Art::Extra(3)`; "cross stick" in English): the tip rests on the head under the hand, the stick
//!   turns about it and its butt half meets the hoop;
//! - cross stick with two sticks (`Art::Extra(4)`; "stick shot"): one stick rests with its tip on the head and its shaft on
//!   the hoop, the other strikes it. No hand on the head.
//!
//! The hoop is a ring of die-cast zinc held by the tension rods (an elastic foundation); what the rods take moves the
//! shell, and the shell's edge moves both heads. Everything here works on the audio thread: no allocation, no lock.

use crate::keymap::Art;
use std::f64::consts::PI;

const RHO_AIR: f64 = 1.2;
const C_AIR: f64 = 343.0;
pub const RODS: usize = 4;
/// bending modes of the stick
pub const NB_ROD: usize = 10;
/// the stick's modes: two rigid-body motions, then the bending modes
const NM: usize = NB_ROD + 2;
/// the hoop's circumferential orders 0 ..= HOOP_N
const HOOP_N: usize = 14;
/// orders >= 1 twice (cos and sin)
const HM: usize = 2 * HOOP_N + 1;

/// Classes as in docs/SNARE.md §10.5 (A physical, B computed, D provisional, F fitted to recordings)
#[derive(Clone, Copy, Debug)]
pub struct RimParams {
    /// false = these strokes sound as a plain stroke (as before)
    pub on: bool,
    /// false = these strokes with the snares off (for measurements against drums without them)
    pub wires: bool,
    // the stick (A: hickory, 5B size)
    pub len: f64, pub d: f64, pub e: f64, pub rho: f64,
    /// F: the wood's loss factor; the hand's damping (N s/m) where it holds the stick, for a held stick and for the
    /// cross stick (the palm)
    pub eta: f64, pub hand_c: f64, pub hand_c_cross: f64,
    /// A/D: Hertz stiffness (N/m^1.5) of the shaft on the hoop's edge and its Hunt–Crossley damping (s/m)
    pub k_hoop: f64, pub lambda_hoop: f64,
    /// where the hand holds the stick (m from the tip): rimshot and hoop alone
    pub x_hand: f64,
    /// hoop alone: the contact on the stick (m from the tip); its speed × the plain stroke's
    pub x_rim: f64, pub v_rim: f64,
    /// rimshot: the tip's r/a at the usual position; the head comes first by this much (m, scatter ± the same); speed ×
    pub r_shot: f64, pub shot_gap: f64, pub v_shot: f64,
    /// cross stick: the tip's r/a (beyond the centre), the contact and the palm (m from the tip), how
    /// long the stick is followed on the hoop (s), speed at the hoop × the plain stroke's; the palm lies on the head: this
    /// share of the D key's hand and the E key's together. The palm's steady weight makes no sound and is left out
    pub r_cross: f64, pub x_cross: f64, pub x_palm: f64, pub t_palm: f64, pub v_cross: f64, pub palm: f64,
    /// two sticks: the resting stick's tip (r/a), where the other strikes it and where its hand holds it (m from its tip),
    /// the contact on the striking stick (m from its tip), speed × the plain stroke's, the resting hand's damping (N s/m)
    pub r_two: f64, pub x_hit: f64, pub x_hold: f64, pub x_two: f64, pub v_two: f64, pub hand_c_two: f64,
    /// A/D: Hertz stiffness (N/m^1.5) of one stick across the other
    pub k_wood: f64,
    // the hoop (A/D: die-cast zinc, 14"): density, Young's and shear modulus, section (m²), second moment for bending
    // out of its plane (m⁴), torsion constant (m⁴)
    pub h_rho: f64, pub h_e: f64, pub h_g: f64, pub h_area: f64, pub h_i: f64, pub h_j: f64,
    /// F: the hoop's frequency on the tension rods without bending (Hz); its loss factor
    pub h_rods_hz: f64, pub h_eta: f64,
    /// D: the effective section of air the hoop moves (m²), for its radiation
    pub h_air: f64,
    /// A/D: the drum without the hoop's own motion: mass (kg), its frequency on the stand (Hz)
    pub shell_mass: f64, pub stand_hz: f64,
    /// the direction in which the stick pushes the head in the drum's modes: −1 inwards (the tables count outwards), +1 as
    /// the plain stroke does (docs/SNARE.md §10.7)
    pub push: f64,
    /// levels, 1 = as computed (B). The stick's is ×2 (F: the recordings of the hoop alone and of the cross stick both
    /// ask for it; the computed value is a bare rod's in free air)
    pub g_stick: f64, pub g_hoop: f64, pub g_shell: f64,
}

impl Default for RimParams {
    fn default() -> Self {
        RimParams {
            on: true, wires: true,
            len: 0.406, d: 0.015, e: 15.6e9, rho: 750.0,
            eta: 0.012, hand_c: 1.0, hand_c_cross: 30.0,
            k_hoop: 1.5e8, lambda_hoop: 0.12,
            x_hand: 0.26,
            x_rim: 0.05, v_rim: 0.8,
            r_shot: 0.45, shot_gap: 3.0e-4, v_shot: 1.8,
            r_cross: 0.45, x_cross: 0.31, x_palm: 0.05, t_palm: 0.12, v_cross: 1.0, palm: 0.05,
            r_two: 0.1, x_hit: 0.14, x_hold: 0.34, x_two: 0.05, v_two: 1.1, hand_c_two: 5.0, k_wood: 1.0e8,
            h_rho: 6600.0, h_e: 85.5e9, h_g: 32.0e9, h_area: 1.9e-4, h_i: 1.3e-8, h_j: 2.2e-9,
            h_rods_hz: 2400.0, h_eta: 0.004, h_air: 3.5e-4,
            shell_mass: 4.0, stand_hz: 15.0,
            push: -1.0,
            g_stick: 2.0, g_hoop: 1.0, g_shell: 1.0,
        }
    }
}

#[derive(Clone)]
struct Rod {
    /// modes ring / contacts are computed
    on: bool, touch: bool,
    head: bool, hoop: bool, cross: bool,
    w: Vec<f64>, g_w: f64,
    q: [f64; NM], q1: [f64; NM], q2: [f64; NM], a1: [f64; NM], a2: [f64; NM], b: [f64; NM],
    p_head: [f64; NM], p_hoop: [f64; NM], p_hand: [f64; NM],
    gap_hoop: f64, d_head: f64, d_hoop: f64,
    k: f64, alpha: f64, lambda: f64,
    hand_c: f64, hand_v: f64,
    age: u32, free_for: u32, hold: u32, struck: bool,
    acc: f64,
    /// the second stick, which strikes this one at `p_hit`
    two: bool,
    s: [f64; NM], s1: [f64; NM], s2: [f64; NM], sa1: [f64; NM], sa2: [f64; NM], sb: [f64; NM],
    p_hit: [f64; NM], p_s: [f64; NM], d_hit: f64, s_touch: bool,
}

pub struct Rim {
    p: RimParams,
    sr: f64, dt: f64,
    rods: Vec<Rod>,
    any: bool,
    // hoop
    h_a1: [f64; HM], h_a2: [f64; HM], h_b: [f64; HM], h_q: [f64; HM], h_q1: [f64; HM], h_q2: [f64; HM], h_rad: [f64; HM], h_at: [f64; HM],
    h_on: bool,
    // shell: axial displacement and tilt (as edge displacement), positive downwards
    x: [f64; 2], x1: [f64; 2], k_rods: f64, inertia: f64, r_hoop: f64,
    /// per mode of the drum: the force on it per metre the shell's edge goes down (m = 0 and the cos part of m = 1)
    edge: Vec<f64>, edge_idx: Vec<(u32, u8)>,
    // radiation of the stick's bending modes and its rigid motion
    s_rad: [f64; NM], lp: f64, lp_k: f64,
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

/// the same for a ring of radius r moving along its axis with cos nφ
fn ring_rms(k: f64, r: f64, n: usize) -> f64 {
    let nt = 60;
    let mut s = 0.0;
    for it in 0..nt {
        let mu = (it as f64 + 0.5) / nt as f64;
        let i = 2.0 * PI * r * crate::bessel::jn(n, k * r * (1.0 - mu * mu).sqrt());
        s += i * i * mu * mu * if n == 0 { 1.0 } else { 0.5 };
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
    pub fn new(p: RimParams, radius: f64, depth: f64, sr: f64, n: usize, edge: Vec<(u32, u8, f64)>) -> Self {
        let dt = 1.0 / sr;
        let r = radius + 0.009;
        let rod = Rod { on: false, touch: false, head: false, hoop: false, cross: false, w: vec![0.0; n], g_w: 0.0, q: [0.0; NM], q1: [0.0; NM], q2: [0.0; NM], a1: [0.0; NM], a2: [0.0; NM], b: [0.0; NM], p_head: [0.0; NM], p_hoop: [0.0; NM], p_hand: [0.0; NM], gap_hoop: 0.0, d_head: 0.0, d_hoop: 0.0, k: 0.0, alpha: 1.5, lambda: 0.0, hand_c: 0.0, hand_v: 0.0, age: 0, free_for: 0, hold: 0, struck: false, acc: 0.0, two: false, s: [0.0; NM], s1: [0.0; NM], s2: [0.0; NM], sa1: [0.0; NM], sa2: [0.0; NM], sb: [0.0; NM], p_hit: [0.0; NM], p_s: [0.0; NM], d_hit: 0.0, s_touch: false };
        let mut s = Rim { p, sr, dt, rods: vec![rod; RODS], any: false, h_a1: [0.0; HM], h_a2: [0.0; HM], h_b: [0.0; HM], h_q: [0.0; HM], h_q1: [0.0; HM], h_q2: [0.0; HM], h_rad: [0.0; HM], h_at: [0.0; HM], h_on: false,
            x: [0.0; 2], x1: [0.0; 2], k_rods: 0.0, inertia: p.shell_mass * (radius * radius / 2.0 + depth * depth / 12.0), r_hoop: r,
            edge: edge.iter().map(|e| e.2).collect(), edge_idx: edge.iter().map(|e| (e.0, e.1)).collect(), s_rad: [0.0; NM], lp: 0.0, lp_k: 0.0 };
        // the hoop: bending out of its plane with twist, on the rods' foundation
        let ra = p.h_rho * p.h_area;
        let wf = 2.0 * PI * p.h_rods_hz;
        let mass = ra * 2.0 * PI * r;
        s.k_rods = mass * wf * wf;
        let mut i = 0;
        for n in 0..=HOOP_N { for sin in 0..if n == 0 { 1 } else { 2 } {
            let nn = (n * n) as f64;
            let wb2 = if n < 2 { 0.0 } else { p.h_e * p.h_i / (ra * r.powi(4)) * nn * (nn - 1.0) * (nn - 1.0) / (nn + p.h_e * p.h_i / (p.h_g * p.h_j)) };
            // the rods stand at ten points and the casting is not even: the pairs split by about ±1 % (D)
            let w = (wb2 + wf * wf).sqrt() * (1.0 + if n == 0 { 0.0 } else if sin == 1 { 0.011 } else { -0.009 });
            if w * dt < 0.9 * PI {
                let (a1, a2, b) = pole(w, 0.5 * p.h_eta * w, dt);
                s.h_a1[i] = a1; s.h_a2[i] = a2; s.h_b[i] = b / (mass * if n == 0 { 1.0 } else { 0.5 });
                s.h_rad[i] = RHO_AIR * p.h_air * w / (4.0 * PI * C_AIR) * ring_rms(w / C_AIR, r, n) * second(w, dt);
                // the player's side of the hoop lies at a general angle to the pairs' axes
                let th = 0.6 * n as f64;
                s.h_at[i] = if sin == 1 { th.sin() } else { th.cos() };
            }
            i += 1;
        } }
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

    pub fn active(&self) -> bool { self.any || self.h_on }

    pub fn reset(&mut self) {
        for r in self.rods.iter_mut() { r.on = false; r.touch = false; }
        self.any = false; self.h_on = false; self.lp = 0.0;
        self.h_q = [0.0; HM]; self.h_q1 = [0.0; HM]; self.h_q2 = [0.0; HM]; self.x = [0.0; 2]; self.x1 = [0.0; 2];
    }

    /// r/a of the tip on the head for this stroke, and the angle (the stick lies along a diameter through the player's side)
    pub fn tip(&self, art: Art, r_shot: f64) -> (f64, f64) {
        if art == Art::Extra(3) { (self.p.r_cross, PI) } else if art == Art::Extra(4) { (self.p.r_two, 0.0) } else { (r_shot, 0.0) }
    }

    /// Starts a stroke. `fill(w)` writes the head's shape at the tip and returns (compliance, displacement inwards) there.
    /// `v`: the plain stroke's speed (m/s); (`k`, `alpha`, `lambda`): the tip's contact on the head; `u`: a random −1..1
    pub fn strike(&mut self, art: Art, v: f64, r_tip: f64, radius: f64, k: f64, alpha: f64, lambda: f64, u: f64, fill: &mut dyn FnMut(&mut [f64]) -> (f64, f64)) {
        let p = self.p;
        let slot = self.rods.iter().position(|r| !r.on).unwrap_or_else(|| (0..RODS).max_by_key(|&i| self.rods[i].age).unwrap());
        let (cross, shot, two) = (art == Art::Extra(3), art == Art::Extra(0), art == Art::Extra(4));
        let x_tip = 0.004;
        let (x_hoop, x_hand, hc) = if cross { (p.x_cross, p.x_palm, p.hand_c_cross) }
            else if two { (x_tip + (self.r_hoop - r_tip * radius).max(0.03), p.x_hold, p.hand_c_two) }
            else if shot { (x_tip + (self.r_hoop - r_tip * radius).max(0.03), p.x_hand, p.hand_c) } else { (p.x_rim, p.x_hand, p.hand_c) };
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
        // the stick turns about the hand (held) or about its tip (cross stick): speed u(x) = vm (x − x0) / (x1 − x0)
        let (x0, x1, vm) = if two { (0.0, 1.0, 0.0) } else if cross { (x_tip, x_hoop, v * p.v_cross) } else if shot { (x_hand, x_tip, v * p.v_shot) } else { (x_hand, x_hoop, v * p.v_rim) };
        let slope = vm / (x1 - x0) * p.len;             // per ξ
        let v0 = slope * (0.5 - x0 / p.len);
        let v1 = slope / 12f64.sqrt();
        // start two samples of travel short of the first contact
        r.q[0] = head; r.q1[0] = head;
        let back = 2.0 * dt;
        if !cross { r.q[0] -= v0 * back; r.q[1] = -v1 * back; } else { r.q[0] -= v0 * back; r.q[1] = -v1 * back; }
        r.q1[0] = r.q[0] - v0 * dt; r.q1[1] = r.q[1] - v1 * dt;
        r.q2[0] = r.q1[0]; r.q2[1] = r.q1[1];
        // the hoop's surface where the shaft would be with the tip at the head, further by the gap of a rimshot
        r.gap_hoop = head + if shot { p.shot_gap * (1.0 + u) } else { 0.0 };
        r.g_w = g_w; r.k = k; r.alpha = alpha; r.lambda = lambda;
        r.d_head = -1.0; r.d_hoop = -1.0;
        r.hand_c = hc; r.hand_v = slope * (x_hand - x0) / p.len;
        r.on = true; r.touch = true; r.head = cross || shot || two; r.hoop = true; r.cross = cross || two;
        r.age = 0; r.free_for = 0; r.struck = false; r.acc = 0.0;
        r.hold = if cross || two { (p.t_palm * self.sr) as u32 } else { 0 };
        self.any = true;
    }

    /// One sample. `q`, `b`: the drum's modes (after their free step) and their force input. Returns the stick's force on
    /// the head (N) and the pressure (Pa at 1 m) of the stick and the hoop.
    pub fn tick(&mut self, q: &mut [f64], b: &[f64]) -> (f64, f64) {
        let dt = self.dt;
        let mut out = 0.0;
        let mut f_head = 0.0;
        // hoop: free step
        let mut hoop_u = 0.0;
        let mut hoop_c = 0.0;
        for i in 0..HM {
            let n = self.h_a1[i] * self.h_q[i] - self.h_a2[i] * self.h_q1[i];
            self.h_q2[i] = self.h_q1[i]; self.h_q1[i] = self.h_q[i]; self.h_q[i] = n;
            hoop_u += self.h_at[i] * n; hoop_c += self.h_at[i] * self.h_at[i] * self.h_b[i];
        }
        let mut f_hoop_all = 0.0;
        let mut acc = 0.0;
        let mut any = false;
        for r in self.rods.iter_mut().filter(|r| r.on) {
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
                // the hand: carries the stick on until it lands, then stops; the palm presses (cross stick)
                let vh = (r.p_hand[0] * (r.q1[0] - r.q2[0]) + r.p_hand[1] * (r.q1[1] - r.q2[1])) / dt;
                let fh = -r.hand_c * (vh - if r.struck { 0.0 } else { r.hand_v });
                for i in 0..2 { r.q[i] += r.b[i] * r.p_hand[i] * fh; }
                let (mut yt, mut yh, mut c11, mut c12, mut c22) = (0.0, 0.0, r.g_w, 0.0, hoop_c);
                for i in 0..NM {
                    yt += r.p_head[i] * r.q[i]; yh += r.p_hoop[i] * r.q[i];
                    c11 += r.b[i] * r.p_head[i] * r.p_head[i]; c12 += r.b[i] * r.p_head[i] * r.p_hoop[i]; c22 += r.b[i] * r.p_hoop[i] * r.p_hoop[i];
                }
                // the head's outward displacement is positive in the drum's modes; the stick pushes it inwards
                let mut d1 = if r.head { yt - self.p.push * q.iter().zip(&r.w).map(|(a, b)| a * b).sum::<f64>() } else { -1.0 };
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
                        f3 = if r.s_touch { hertz(d3 + c13 * f1 + c23 * f2, c33, self.p.k_wood, 1.5, self.p.lambda_hoop, r.d_hit, dt) } else { 0.0 };
                        f1 = hertz(d1 - c12 * f2 + c13 * f3, c11, r.k, r.alpha, r.lambda, r.d_head, dt);
                        f2 = hertz(d2 - c12 * f1 + c23 * f3, c22, self.p.k_hoop, 1.5, self.p.lambda_hoop, r.d_hoop, dt);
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
                        f1 = if r.head { hertz(d1 - c12 * f2, c11, r.k, r.alpha, r.lambda, r.d_head, dt) } else { 0.0 };
                        f2 = hertz(d2 - c12 * f1, c22, self.p.k_hoop, 1.5, self.p.lambda_hoop, r.d_hoop, dt);
                        if (f1 - o.0).abs() + (f2 - o.1).abs() < 1e-6 { break; }
                    }
                }
                r.d_head = d1 - c12 * f2 - c11 * f1;
                r.d_hoop = d2 - c12 * f1 - c22 * f2;
                if f1 > 0.0 || f2 > 0.0 {
                    for i in 0..NM { r.q[i] -= r.b[i] * (r.p_head[i] * f1 + r.p_hoop[i] * f2); }
                    if f1 > 0.0 { for ((qi, bi), wi) in q.iter_mut().zip(b).zip(&r.w) { *qi += self.p.push * bi * wi * f1; } }
                    f_head += f1; f_hoop_all += f2;
                    if f2 > 0.0 || !r.cross { r.struck = true; }
                    r.free_for = 0;
                } else if r.struck { r.free_for += 1; }
                acc -= (f1 + f2) * r.b[0] / (dt * dt);
                // the hand takes the stick away after the rebound; the cross stick stays until the palm lifts
                if (!r.cross && r.free_for as f64 > 0.004 * self.sr) || (r.cross && r.age > r.hold) || r.age as f64 > 0.5 * self.sr { r.touch = false; }
            }
            let mut e = 0.0f64;
            for i in 2..NM {
                let v = self.s_rad[i] * (r.q[i] - 2.0 * r.q1[i] + r.q2[i]);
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
        // the hoop
        if f_hoop_all > 0.0 { self.h_on = true; for i in 0..HM { self.h_q[i] += self.h_b[i] * self.h_at[i] * f_hoop_all; } }
        if self.h_on {
            let mut e = 0.0f64;
            for i in 0..HM { let v = self.h_rad[i] * (self.h_q[i] - 2.0 * self.h_q1[i] + self.h_q2[i]); out += self.p.g_hoop * v; e = e.max(v.abs()); }
            // the rods pull the shell after the hoop: along the axis (order 0) and as a tilt (order 1, towards the player)
            let ws = 2.0 * PI * self.p.stand_hz;
            let tilt = self.h_at[1] * self.h_q[1] + self.h_at[2] * self.h_q[2];
            let a0 = self.k_rods * self.h_q[0] / self.p.shell_mass;
            let a1 = self.k_rods * 0.5 * tilt * self.r_hoop * self.r_hoop / self.inertia;
            for (j, a) in [a0, a1].into_iter().enumerate() {
                let n = 2.0 * self.x[j] - self.x1[j] + dt * dt * (a - ws * ws * self.x[j]) - ws * dt * (self.x[j] - self.x1[j]);
                self.x1[j] = self.x[j]; self.x[j] = n;
            }
            let g = self.p.g_shell;
            for (&(i, m), &f) in self.edge_idx.iter().zip(&self.edge) { q[i as usize] += self.p.push * g * b[i as usize] * f * self.x[(m & 1) as usize]; }
            if e < 1e-7 && !any && self.x.iter().all(|x| x.abs() < 1e-10) { self.h_on = false; self.h_q = [0.0; HM]; self.h_q1 = [0.0; HM]; self.h_q2 = [0.0; HM]; self.x = [0.0; 2]; self.x1 = [0.0; 2]; }
        }
        (f_head, out)
    }
}

/// second difference → acceleration at the frequency w
fn second(w: f64, dt: f64) -> f64 { let s = (0.5 * w * dt).sin(); w * w / (4.0 * s * s) }

/// F of a one-sided contact F = k d^α (1 + λ ḋ), d = free − c F: Newton's method kept inside a bracket (the left side
/// rises with F and the right side falls, so there is one root)
fn hertz(free: f64, c: f64, k: f64, alpha: f64, lambda: f64, d_prev: f64, dt: f64) -> f64 {
    if free <= 0.0 || c <= 0.0 { return 0.0; }
    let dp = d_prev.max(0.0);
    let (mut lo, mut hi) = (0.0, free / c);
    let mut f = 0.5 * hi;
    for _ in 0..40 {
        let d = free - c * f;
        let (mut phi, mut slope) = (0.0, 0.0);
        if d > 0.0 {
            let rate = 1.0 + lambda * (d - dp) / dt;
            if rate > 0.0 {
                let e = k * d.powf(alpha);
                phi = e * rate;
                slope = c * e * (alpha * rate / d + lambda / dt);
            }
        }
        if f < phi { lo = f } else { hi = f }
        let mut next = f - (f - phi) / (1.0 + slope);
        if !(next > lo && next < hi) { next = 0.5 * (lo + hi); }
        let step = (next - f).abs();
        f = next;
        if step <= 1e-10 * f { break; }
    }
    f
}
