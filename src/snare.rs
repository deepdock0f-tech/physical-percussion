//! Snare drum: physical model by modal synthesis, after the Gran Cassa (src/gran_cassa.rs). Every equation and value
//! is explained, with its source and class (A physical / A' numerical / B from a physical model / C owner's ear /
//! D provisional / F fitted to a reference), in docs/SNARE.md.
//!
//! - Low modes (m <= M_MAX): the coupled modes of batter head + snare head + the air inside the shell and outside,
//!   from the zero-fit model analysis/sd_modes.py (table `snare_table`), as the Gran Cassa's.
//! - Higher modes: each head alone, ideal membrane modes with the evanescent air mass on both sides.
//! - Stick: implicit Hunt–Crossley contact with a Hertz contact filter (as the Gran Cassa).
//! - Snares: the wires are strings (a few groups of strands, each a chain of point masses under tension) pressed
//!   against the outside of the snare head. Each node meets the head through a one-sided contact (penalty, implicit
//!   per node); the head's modes up to `wire_fmax` see the contact forces. The buzz is these repeated collisions.
//! - Tension modulation (Berger) per head. Output: far-field pressure of the two heads, the snare head delayed.
//!
//! `new` allocates; `strike` / `damp` / `tick` never allocate or lock.

use crate::bessel;
use crate::gran_cassa::{hankel, hertz_filter, interp, norm, patch_integral, position_to_r, vel_to_speed, Contact, NR};
use crate::keymap::Art;
use crate::modal::{self, contact_force, dot, dot32, push, Coeffs, Runs};
use crate::model::{Model, Stroke};
use crate::snare_rim::{Rim, RimParams};
use crate::snare_table::{self as tab, TabSize, NB};
use std::f64::consts::PI;

pub const MAX_MALLETS: usize = 8;
/// bending modes of the stick (one bank per mallet slot)
const ST_MODES: usize = 20;
use crate::gran_cassa::{LOOK, REST_LEVEL, REST_M};
/// A': the batter's high bands stop once their envelopes are below this (N): −138 dB of full scale
const HI_REST: f64 = 1.0e-4;

/// Eigenvalues and eigenvectors (columns of v, row-major n×n) of a symmetric matrix, cyclic Jacobi (analysis paths only)
fn jacobi_eigen(a: &[f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut a = a.to_vec();
    let mut v = vec![0.0; n * n];
    for i in 0..n { v[i * n + i] = 1.0; }
    for _sweep in 0..60 {
        let off: f64 = (0..n).flat_map(|i| (0..n).filter(move |&j| j != i).map(move |j| (i, j))).map(|(i, j)| a[i * n + j] * a[i * n + j]).sum();
        let diag: f64 = (0..n).map(|i| a[i * n + i] * a[i * n + i]).sum();
        if off <= 1e-24 * diag { break; }
        for p in 0..n { for q in p + 1..n {
            let apq = a[p * n + q];
            if apq.abs() < 1e-300 { continue; }
            let th = (a[q * n + q] - a[p * n + p]) / (2.0 * apq);
            let t = th.signum() / (th.abs() + (th * th + 1.0).sqrt());
            let t = if th == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt(); let sn = t * c;
            for k in 0..n {
                let (akp, akq) = (a[k * n + p], a[k * n + q]);
                a[k * n + p] = c * akp - sn * akq; a[k * n + q] = sn * akp + c * akq;
            }
            for k in 0..n {
                let (apk, aqk) = (a[p * n + k], a[q * n + k]);
                a[p * n + k] = c * apk - sn * aqk; a[q * n + k] = sn * apk + c * aqk;
            }
            for k in 0..n {
                let (vkp, vkq) = (v[k * n + p], v[k * n + q]);
                v[k * n + p] = c * vkp - sn * vkq; v[k * n + q] = sn * vkp + c * vkq;
            }
        } }
    }
    ((0..n).map(|i| a[i * n + i]).collect(), v)
}

const RHO_AIR: f64 = 1.2;
const C_AIR: f64 = 343.0;
const DELAY_LEN: usize = 64;

/// Values that are not part of the table. Classes as in docs/SNARE.md.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// A': higher batter / snare-head modes up to these frequencies (Hz)
    pub batter_fmax: f64,
    pub carry_fmax: f64,
    /// A': highest angular order of the higher modes
    pub m_hi: usize,
    /// D: internal loss γ_int + γ_f (f/1 kHz)^p, 1/s (physical-timpani's form)
    pub gamma_int: f64,
    pub gamma_int_f: f64,
    pub gamma_int_exp: f64,
    /// D (fitted to the snares-off references' lowest mode, §7): real part of the mobility (s/kg) of the shell on
    /// its stand at 200 Hz. The axisymmetric modes pull the rim along the axis with the net force of both heads'
    /// tensions, F = −T_b ∮∂w_b/∂r + T_c ∮∂w_c/∂r; the shell moves and the stand takes the energy: γ = Re(Y) F² / 2
    /// per mode. A heavy shell on a soft, lossy stand: Re(Y) falls as 1/f² above the stand's resonance
    pub shell_mobility: f64,
    /// D: effective in-plane stiffness of the heads for the tension modulation
    pub e_mod: f64,
    pub poisson: f64,
    pub berger: bool,
    /// D: listener direction from the batter head's axis, azimuth (rad), distance (m)
    pub listener_theta: f64,
    pub listener_phi: f64,
    pub listener_r: f64,
    /// B: the far field of the table's modes (below `free_fmax`, Hz) as from the drum in free air (two heads on a closed
    /// shell, air going round the rim), not from baffled heads: analysis/sd_unbaffled.py, src/snare_free_table.rs (§7.13)
    pub free_field: bool,
    pub free_fmax: f64,
    /// B: the radiation loss of each table mode from the same free-air solution (radiated power over what `gamma_rad`
    /// stands for, src/snare_free_table.rs POWER), every size; off = the baffled-head loss (§7.16)
    pub free_loss: bool,
    /// per size (5", 6.5", piccolo): free_field for that size only (the owner's choice, 2026-12-21: the 5")
    pub free_by_size: [bool; 3],
    /// D: the hand on the batter head (muted strokes): a disc at r/a, θ = π, radius (m), mass, damping, stiffness per area
    pub mute_r: f64,
    pub mute_radius: f64,
    pub mute_rho: f64,
    pub mute_c: f64,
    pub mute_k: f64,
    /// D: the damp (a hand on the batter head, larger)
    pub damp_radius: f64,
    pub damp_c: f64,
    /// D: splitting of each degenerate pair (cos/sin) by non-uniform tension
    pub pair_split: f64,
    /// D: r/a of the usual strike spot (strike position 0.5); the hands at θ = ±hand_dth; scatter of the spot
    pub r_usual: f64,
    pub hand_dth: f64,
    /// D: r/a of the strike spot of buzz-roll strokes (players move towards the edge for soft rolls); 0 = r_usual
    pub roll_r: f64,
    /// D: the stroke speed (m/s) at which a buzz-roll stroke is pressed with `buzz_force`; the force follows the speed
    /// (2.14 m/s: a roll stroke at velocity 72, as auditioned, docs/SNARE.md §7.17). 0 = a fixed force
    pub buzz_v_ref: f64,
    /// D: strike spot by dynamics (owner: p at about 8–9 of 10 from the centre, f at about 3); r/a at p (velocity 49)
    /// and at f (velocity 96), linear between and held outside; r_soft 0 = off (r_usual)
    pub r_soft: f64,
    pub r_loud: f64,
    /// D: `r_soft` per size where `r_soft` is 0 (the owner's choice, 2026-12-22: 6.5" only, docs/SNARE.md §7.16)
    pub r_soft_by_size: [f64; 3],
    /// the spot of the position's Auto setting (r/a at p, at f): the owner's description of the playing (A')
    pub r_auto: (f64, f64),
    pub strike_jitter: f64,
    /// D: the mass that takes part in the impact / the stick's mass (the stick pivots in the hand)
    pub beater_mass_scale: f64,
    /// D: the stick's contact is stiffer than the Gran Cassa's beater mapping gives (wood tip on a tight head): k ×
    pub stick_k_scale: f64,
    /// D: the fff stroke's speed (m/s), as the Gran Cassa's max_speed
    pub max_speed: f64,
    /// D: roll strokes at this × a single stroke's speed, at most roll_max_speed (m/s)
    pub roll_speed_scale: f64,
    pub roll_max_speed: f64,
    /// D: the buzz (press) roll, the orchestral snare roll (docs/SNARE.md §5.5): each stroke of a roll is pressed into
    /// the head with this force (N) for `buzz_frac` of the time to the next stroke, so the stick bounces on the head
    /// several times and comes to rest; then it is lifted at `buzz_lift` (m/s). 0 = open rolls (rebound strokes)
    pub buzz_force: f64,
    pub buzz_frac: f64,
    pub buzz_lift: f64,
    /// D: while pressing, the hand also damps the stick's motion at this rate (1/s), so the bounces die away
    pub buzz_damp: f64,
    /// D: the fingers' spring on the stick while pressing (N/m): the pressing force falls as the tip goes into the head
    /// (buzz_force at the head's surface), so a light grip lets the stick bounce back quickly. 0 = a constant force
    pub buzz_grip_k: f64,
    /// D: the back fingers trap the rebound: while pressing, the stick's motion away from the head is damped at this
    /// rate (1/s); its motion towards the head is not. 0 = none
    pub buzz_trap: f64,
    /// analysis only: the table modes' radiation loss at most this (1/s); infinity = as computed
    pub gamma_rad_cap: f64,
    /// D: the snare beds: the snare head's bearing edge dips this far (m) where the wires cross it (φ = 0 and π), over
    /// ± bed_half (rad) and tapering to the full edge over bed_taper (rad) more. The head's rest shape is then the
    /// harmonic function with those edge values; the wires meet that shape. 0 = no beds (the head flat)
    pub bed_depth: f64,
    /// analysis only: 0 = the wires' forces do not drive the snare head's modes above wire_fmax
    pub zone_drive: f64,
    pub bed_half: f64,
    pub bed_taper: f64,
    /// analysis only: the stick meets a rigid, unmoving surface at the head's rest position (the head is not driven)
    pub rigid_head: bool,
    /// D: the press force of each stroke varies by up to ± this fraction (the hands are never alike)
    pub buzz_var: f64,
    /// D: a pressed (buzz) stroke's stick mass at the tip, × that of a single stroke: the stick pivots in the fingers
    /// near the tip end of the grip, so less of its mass follows the bounces
    pub buzz_mass_scale: f64,
    /// D: a pressed stroke lands at this × a roll stroke's speed: the hand starts it close to the head
    pub buzz_speed_scale: f64,
    /// D: the first stroke of a buzz roll lands at this × a single stroke's speed: it is pressed and bounces as the
    /// others, so it comes from close to the head too (1 = as a single stroke)
    pub buzz_first_scale: f64,
    /// D: per size (5", 6.5", piccolo): (buzz_force, buzz_mass_scale) in place of the common values; 0 = the common value
    pub buzz_by_size: [(f64, f64); 3],
    // --- the snares (docs/SNARE.md §5) ---
    /// number of strands (A: a common orchestral set has 20), grouped into `wire_groups` strings of `wire_nodes` nodes
    /// (A': the wire is continuous; the high band converges at about 36 nodes, §7). The head's low modes are sampled
    /// at `wire_samples` points along each string and interpolated to the nodes (their shapes are smooth there)
    pub wire_strands: usize,
    pub wire_groups: usize,
    pub wire_nodes: usize,
    pub wire_samples: usize,
    /// A/D: mass per length of one strand (kg/m) and its tension (N)
    pub wire_mu: f64,
    pub wire_tension: f64,
    /// D: the strands of a set are not all equally tight: the groups' tensions spread over ± half this fraction
    pub wire_spread: f64,
    /// D: width of the set across the head (m)
    pub wire_width: f64,
    /// D: the ends (at the snare beds) sit this far inside the head's plane (m): sets how hard the wires press
    pub wire_preload: f64,
    /// D: snares off: the ends this far outside the head's plane (m)
    pub wire_gap_off: f64,
    /// D: contact law of a node against the head: F = k δ (1 + λ δ̇) (linear: the coil gives locally)
    pub wire_k: f64,
    pub wire_lambda: f64,
    /// D: damping of the wires' own motion (1/s)
    pub wire_gamma: f64,
    /// A': the snare head's modes below this frequency see the wires (Hz)
    pub wire_fmax: f64,
    /// A'/B: the high modes are driven by zones of this many neighbouring nodes: the zone's middle node's shape, the
    /// nodes' forces summed with fixed random signs (their high-frequency parts are uncorrelated; §5.3). 1 = exact
    pub wire_zone: usize,
    /// D: extra loss of the snare head's high modes (above wire_fmax) while the snares lie on it (1/s): the wires
    /// damp them, and their motion is not fed back to the contact that would do it (§5.3)
    pub wire_hi_gamma: f64,
    /// the wires' contact solved so that it keeps energy (docs/SNARE.md §7.14): the force is the contact potential's
    /// difference over two steps (centred, after Bilbao), all nodes at once with the head's shared compliance (Newton
    /// over the sampling points; the high modes' zones on their diagonal), the high modes' displacement fed back.
    /// false = the earlier per-node implicit (backward) step, which loses energy at every contact
    pub wire_cons: bool,
    /// analysis only: the stick contact's Hunt–Crossley damping λ in place of the beater's (< 0 = the beater's)
    pub contact_lambda: f64,
    /// level only: velocity 127 peaks below −1 dBFS in every size, snares on or off (as the Gran Cassa)
    pub out_gain: f64,
    /// D/F: the wires' own rattle above what the head's modes carry (§5.4): each node's rise in contact force this
    /// sample excites noise with an envelope of time constant sizzle_tau (s), band-limited by a 2nd-order high-pass
    /// and low-pass (Hz), at this level relative to the drum's output
    pub sizzle_gain: f64,
    pub sizzle_tau: f64,
    pub sizzle_hp: f64,
    pub sizzle_lp: f64,
    /// D/F: per size (5", 6.5", piccolo): sizzle_gain in place of the common value; 0 = the common value (no rattle
    /// stays no rattle: the full model has none)
    pub sizzle_by_size: [f64; 3],
    /// D/F: per size: sizzle_tau (s) in place of the common value; 0 = the common value
    pub sizzle_tau_by_size: [f64; 3],
    /// D/F: the batter's modes above `batter_fmax` (the light default leaves them out), in two bands because the higher
    /// modes die sooner: each rise of the stick's force excites noise under an envelope of time constant hi_tau (s) in
    /// hi_hp..hi_mid (Hz, 4th-order high-/low-pass) and hi_tau2 in hi_mid..hi_lp, at hi_gain / hi_gain2 relative to the
    /// drum's output; matched to the full model (docs/SNARE.md §7.10). 0 = off
    pub hi_gain: f64,
    pub hi_tau: f64,
    pub hi_hp: f64,
    pub hi_mid: f64,
    pub hi_gain2: f64,
    pub hi_tau2: f64,
    pub hi_lp: f64,
    /// B/C: the stick's own bending vibration (its "click"), as the Gran Cassa's and Tomtom's `stick_*` (docs/SNARE.md
    /// §5.1): a free–free hickory rod of length `stick_len`, diameter `stick_d`, E `stick_e`, ρ `stick_rho` (Wood
    /// Handbook, A), loss factor `stick_eta` (the hand, C at the Tomtom), struck at its tip; its tip's motion enters the
    /// contact, and its radiation (∝ ω³ below the rod's coincidence, `stick_sigma_exp`) is added at `stick_gain`
    /// (0 = off). Modes above `stick_f_max` (Hz) are left out
    pub stick_gain: f64,
    pub stick_len: f64,
    pub stick_d: f64,
    pub stick_e: f64,
    pub stick_rho: f64,
    pub stick_eta: f64,
    pub stick_f_max: f64,
    pub stick_sigma_exp: f64,
    /// D: the snares of each drum are set by its player: per size (in the order of the size presets), the wires'
    /// tension (N) and preload (m) in place of `wire_tension` / `wire_preload` (0 = use those)
    pub wire_by_size: [(f64, f64); 3],
    /// the strokes with the hoop: rimshot, hoop alone, closed rimshot, stick on stick (docs/SNARE.md §10)
    pub rim: RimParams,
}

/// Strike position (0..1, docs/SPEC.md §4b): at or above `POSITION_AUTO` the spot follows the dynamics (Auto); the
/// manual range reaches the edge at `POSITION_EDGE` (the parameter's step below its top; CC 126 is above it too)
pub const POSITION_AUTO: f64 = 0.995;
pub const POSITION_EDGE: f64 = 0.99;

impl Params {
    /// The full physical model (docs/SNARE.md §7.7): the heads' modes to 10 / 12 kHz, the wires at about one node per
    /// coil turn, no noise rattle. Slow (about 6 times the default); the references are matched with this first, and
    /// what is learned is carried over to the light default afterwards (the owner's order of work, 2026-12-20)
    pub fn full() -> Self {
        Params {
            batter_fmax: 10000.0, carry_fmax: 12000.0, wire_groups: 4, wire_nodes: 144, wire_samples: 10, wire_fmax: 4000.0,
            sizzle_gain: 0.0, hi_gain: 0.0, hi_gain2: 0.0, out_gain: 0.02,
            // the owner's choice (2026-12-21, docs/SNARE.md §7.8): lighter, tighter wires with more spread (D), and the
            // stick's contact as the Gran Cassa's and Tomtom's (no ×30)
            wire_mu: 1.5e-3, wire_tension: 6.0, wire_preload: 5.0e-5, wire_spread: 0.6, stick_k_scale: 1.0, wire_hi_gamma: 30.0,
            // 6.5": the wires were too loud there (docs/SNARE.md §7.9): looser and pressed harder (D)
            wire_by_size: [(0.0, 0.0), (3.0, 1.5e-4), (0.0, 0.0)],
            ..Params::default()
        }
    }
}

impl Default for Params {
    fn default() -> Self {
        Params {
            batter_fmax: 4000.0, carry_fmax: 2500.0, m_hi: 30,
            gamma_int: 2.0, gamma_int_f: 1.5, gamma_int_exp: 2.0, shell_mobility: 6.0e-11,
            e_mod: 1.5e9, poisson: 0.38, berger: true,
            listener_theta: 15f64.to_radians(), listener_phi: 1.0, listener_r: 1.0, free_field: false, free_fmax: 380.0, free_loss: false, free_by_size: [true, false, false],
            mute_r: 0.7, mute_radius: 0.05, mute_rho: 1.0, mute_c: 300.0, mute_k: 3.0e5,
            damp_radius: 0.08, damp_c: 600.0,
            pair_split: 0.01, r_usual: 0.15, hand_dth: 0.25, roll_r: 0.0, buzz_v_ref: 2.14, r_soft: 0.0, r_loud: 0.3, r_soft_by_size: [0.0, 0.85, 0.0], r_auto: (0.85, 0.3), strike_jitter: 0.02,
            // roll (the owner's choice 2026-12-22, docs/SNARE.md §7.15, "roll5"): the stick flies free between bounces
            // (no grip spring, no damping, pressed for the whole stroke), struck harder
            beater_mass_scale: 0.5, stick_k_scale: 1.0, max_speed: 6.0, roll_speed_scale: 1.5, roll_max_speed: 3.0,
            buzz_force: 1.7, buzz_frac: 1.0, buzz_lift: 0.3, buzz_damp: 0.0, buzz_grip_k: 0.0, buzz_trap: 0.0, gamma_rad_cap: f64::INFINITY, bed_depth: 0.0, zone_drive: 1.0, bed_half: 0.25, bed_taper: 0.2, rigid_head: false, buzz_var: 0.5, buzz_mass_scale: 0.6, buzz_speed_scale: 1.0, buzz_first_scale: 0.65, buzz_by_size: [(0.0, 0.0); 3],
            // wires (roll4/roll5, the owner's choice 2026-12-22): four sets of unequal tension (35 N ± 90 %, D: fitted,
            // docs/SNARE.md §7.15), lightly pressed
            wire_strands: 20, wire_groups: 4, wire_nodes: 6, wire_samples: 6,
            wire_mu: 1.5e-3, wire_tension: 35.0, wire_width: 0.08, wire_spread: 1.8, wire_preload: 5.0e-5, wire_gap_off: 6.0e-3,
            wire_k: 2.0e6, wire_lambda: 0.0, wire_gamma: 30.0, wire_fmax: 2500.0, wire_zone: 3,
            wire_hi_gamma: 100.0, wire_cons: false, contact_lambda: -1.0,
            out_gain: 0.02,
            sizzle_gain: 0.05, sizzle_tau: 0.005, sizzle_hp: 2000.0, sizzle_lp: 10000.0, sizzle_by_size: [0.0, 0.0, 0.0], sizzle_tau_by_size: [0.01, 0.0, 0.0],
            hi_gain: 0.04, hi_tau: 0.015, hi_hp: 3500.0, hi_mid: 5500.0, hi_gain2: 0.06, hi_tau2: 0.003, hi_lp: 10000.0,
            stick_gain: 0.0, stick_len: 0.41, stick_d: 0.0145, stick_e: 15.0e9, stick_rho: 820.0, stick_eta: 0.1,
            stick_f_max: 16000.0, stick_sigma_exp: 2.0,
            wire_by_size: [(0.0, 0.0); 3],
            rim: RimParams::default(),
        }
    }
}

#[derive(Clone)]
struct Mallet {
    active: bool,
    c: Contact,
    w: Vec<f32>,
    g_w: f64,
    y: f64,
    y_prev: f64,
    delta_prev: f64,
    touched: bool,
    age: u32,
    free_for: u32,
    /// samples left in which the hand presses the stick into the head (buzz roll), and that force over the mass (m/s²)
    press_left: u32,
    press_acc: f64,
    /// the stick's own modes ring (bank of this slot)
    stick: bool,
    /// the contact force in the last tick (N), for analysis
    f_now: f64,
}

/// Radiation loss (1/s, amplitude) of a mode of unit modal mass radiating from one side of a baffled head (Rayleigh
/// integral): γ = (ω² ρ / 2c) · c_φ · ∫_0^{π/2} Ĥ(k sinϑ)² sinϑ dϑ, c_φ = 2π (m = 0) or π. For the modes above the table.
fn rad_gamma(rad: &[f64], m: usize, w: f64, a: f64) -> f64 {
    const NT: usize = 16;
    let k = w / C_AIR;
    let mut s = 0.0;
    for it in 0..NT {
        let th = (it as f64 + 0.5) / NT as f64 * 0.5 * PI;
        let h = hankel(rad, m, k * th.sin(), a);
        s += h * h * th.sin();
    }
    s *= 0.5 * PI / NT as f64;
    let cphi = if m == 0 { 2.0 * PI } else { PI };
    w * w * RHO_AIR / (2.0 * C_AIR) * cphi * s
}

/// The snare head's mode shapes at points that lie symmetrically about both axes of the drum (the wires' sampling
/// points, the zones' middles). Each mode is even or odd about each axis, so its value at the four mirror images of a
/// point differs only in sign: with the modes in four classes (bit 0: odd in x, bit 1: odd in y) one quarter of the
/// products gives every point (rounding aside, the same numbers).
struct Mirror {
    /// the points kept (one per set of images) and the modes
    nu: usize, n: usize,
    /// the classes' ranges in the modes
    cls: [(usize, usize); 4],
    /// the shapes at the points kept, and the same times each mode's b (row-major, nu × n)
    w: Vec<f32>, bw: Vec<f32>,
    /// `w` the other way round (n × nu)
    wt: Vec<f32>,
    /// per point: the point kept it is an image of, and its sign for each class
    of: Vec<(usize, [f64; 4])>,
    /// scratch: per class and point kept
    s: Vec<f64>,
}
impl Mirror {
    /// The class of a mode of order `m`
    fn class(m: usize, is_sin: bool) -> usize { if m % 2 == 1 { if is_sin { 2 } else { 1 } } else if is_sin { 3 } else { 0 } }
    /// `rows`: the shapes at the points, ng rows of ns points each (point-major), the modes sorted by class (`cl`).
    /// None if the points are not symmetric.
    fn new(rows: &[f64], cl: &[usize], ng: usize, ns: usize) -> Option<Mirror> {
        let n = cl.len();
        if n == 0 || ng % 2 != 0 || ns % 2 != 0 || rows.len() != ng * ns * n || cl.windows(2).any(|c| c[0] > c[1]) { return None; }
        let (hg, hs) = (ng / 2, ns / 2);
        let at = |c: usize| cl.partition_point(|&x| x < c);
        let mut mr = Mirror { nu: hg * hs, n, cls: std::array::from_fn(|c| (at(c), at(c + 1))), w: vec![], wt: vec![], bw: vec![0.0; hg * hs * n], of: vec![], s: vec![0.0; 4 * hg * hs] };
        for g in 0..hg { for k in 0..hs { mr.w.extend(rows[(g * ns + k) * n..(g * ns + k + 1) * n].iter().map(|&x| x as f32)); } }
        let top = rows.iter().fold(0.0f64, |a, x| a.max(x.abs()));
        for g in 0..ng { for k in 0..ns {
            let (mx, my) = (k >= hs, g >= hg);
            let (gu, ku) = (g.min(ng - 1 - g), k.min(ns - 1 - k));
            let (u, at_u) = (gu * hs + ku, gu * ns + ku);
            let sg: [f64; 4] = std::array::from_fn(|c| if (mx && c & 1 != 0) != (my && c & 2 != 0) { -1.0 } else { 1.0 });
            for i in 0..n { if (rows[(g * ns + k) * n + i] - sg[cl[i]] * rows[at_u * n + i]).abs() > 1e-9 * top { return None; } }
            mr.of.push((u, sg));
        } }
        mr.wt = (0..n).flat_map(|i| (0..mr.nu).map(move |u| (u, i))).map(|(u, i)| mr.w[u * n + i]).collect();
        Some(mr)
    }
    /// After a change of the modes' b.
    fn set_b(&mut self, b: &[f64]) {
        for u in 0..self.nu { for i in 0..self.n { self.bw[u * self.n + i] = (b[i] * self.w[u * self.n + i] as f64) as f32; } }
    }
    /// out[point] = Σ shape · q
    fn read(&mut self, q: &[f32], out: &mut [f64]) {
        match self.nu { 6 => self.sums::<6>(q), 2 => self.sums::<2>(q), _ => {
            for u in 0..self.nu { for (c, &(a, e)) in self.cls.iter().enumerate() { self.s[c * self.nu + u] = dot32(&self.w[u * self.n + a..u * self.n + e], &q[a..e]); } }
        } }
        for (o, (u, sg)) in out.iter_mut().zip(&self.of) {
            let s = |c: usize| self.s[c * self.nu + u];
            *o = (s(0) + sg[1] * s(1)) + (sg[2] * s(2) + sg[3] * s(3));
        }
    }
    /// The sums per class and point kept, four modes at a time (all points of a mode lie side by side in `wt`)
    fn sums<const U: usize>(&mut self, q: &[f32]) {
        for (c, &(a, e)) in self.cls.iter().enumerate() {
            let mut s = [0.0f32; U];
            let (w, q) = (&self.wt[a * U..e * U], &q[a..e]);
            let (w4, q4) = (w.chunks_exact(4 * U), q.chunks_exact(4));
            for (w, q) in w4.remainder().chunks_exact(U).zip(q4.remainder()) { for u in 0..U { s[u] += w[u] * q; } }
            for (w, q) in w4.zip(q4) {
                let (w0, w) = w.split_at(U); let (w1, w) = w.split_at(U); let (w2, w3) = w.split_at(U);
                let (w0, w1, w2, w3): (&[f32; U], &[f32; U], &[f32; U], &[f32; U]) = (w0.try_into().unwrap(), w1.try_into().unwrap(), w2.try_into().unwrap(), w3.try_into().unwrap());
                for u in 0..U { s[u] += (w0[u] * q[0] + w1[u] * q[1]) + (w2[u] * q[2] + w3[u] * q[3]); }
            }
            for u in 0..U { self.s[c * U + u] = s[u] as f64; }
        }
    }
    /// q and v −= b Σ shape · f[point] (the modes of `cf` from `at` on); returns the share in the two sums of the sound (`modal::step`)
    fn push(&mut self, q: &mut [f32], v: &mut [f32], cf: &Coeffs, at: usize, f: &[f64]) -> (f64, f64) {
        self.s.fill(0.0);
        let mut any = false;
        for (f, (u, sg)) in f.iter().zip(&self.of) {
            if *f == 0.0 { continue; }
            any = true;
            for c in 0..4 { self.s[c * self.nu + u] += sg[c] * f; }
        }
        if !any { return (0.0, 0.0); }
        let (gb, gc) = (&cf.gb[at..at + self.n], &cf.gc[at..at + self.n]);
        let (q, v) = (&mut q[at..at + self.n], &mut v[at..at + self.n]);
        match self.nu { 6 => self.add::<6>(q, v, gb, gc), 2 => self.add::<2>(q, v, gb, gc), _ => {
            let mut s = (0.0, 0.0);
            for u in 0..self.nu { for (c, &(a, e)) in self.cls.iter().enumerate() {
                let f = self.s[c * self.nu + u] as f32;
                for i in a..e { let d = self.bw[u * self.n + i] * f; q[i] -= d; v[i] -= d; s.0 -= (gb[i] * d) as f64; s.1 -= (gc[i] * d) as f64; }
            } }
            s
        } }
    }
    fn add<const U: usize>(&self, q: &mut [f32], v: &mut [f32], gb: &[f32], gc: &[f32]) -> (f64, f64) {
        let mut heard = (0.0, 0.0);
        for (c, &(a, e)) in self.cls.iter().enumerate() {
            let f = std::array::from_fn(|u| -self.s[c * U + u] as f32);
            let rows = std::array::from_fn(|u| &self.bw[u * self.n + a..u * self.n + e]);
            let (sb, sc) = modal::push_rows::<U>(&mut q[a..e], &mut v[a..e], &gb[a..e], &gc[a..e], rows, f);
            heard.0 += sb; heard.1 += sc;
        }
        heard
    }
}

pub struct Snare {
    pub p: Params,
    sr: f64,
    dt: f64,
    radius: f64,
    // per mode
    m: Vec<u16>,
    is_sin: Vec<bool>,
    w0: Vec<f64>,
    gamma0: Vec<f64>,
    kb: Vec<f64>,
    kc: Vec<f64>,
    keff: Vec<f64>,
    radial: Vec<f64>, // batter radial shape, NR per mode
    gb: Vec<f64>,
    gc: Vec<f64>,
    mute_p: Vec<f64>,
    damp_p: Vec<f64>,
    wtmp: Vec<f64>,
    // the state in single precision (`modal::Coeffs`): displacement, and its change in the last sample
    q: Vec<f32>,
    v: Vec<f32>,
    cf: Coeffs,
    // what a change of the coefficients adds to the sound's sums (`update_coeffs`)
    jump: (f64, f64),
    a1: Vec<f64>,
    a2: Vec<f64>,
    b: Vec<f64>,
    c_nl_b: f64,
    c_nl_c: f64,
    eb: f64,
    ec: f64,
    // wires: the snare head's modes they see (cidx), each node's shape values on those (phi, node-major) and its
    // implicit compliance through the head (cnode); node state u (outward from the shell, as the head), neighbours
    cidx: Vec<u32>,
    // the snare head's modes above wire_fmax: driven by each node's force, their displacement not fed back to the
    // contact (only their compliance, in cnode; docs/SNARE.md §5.3). Modes are ordered [contact | high | the rest]
    nc: usize,
    nh: usize,
    hidx: Vec<u32>,
    psi: Vec<f64>,       // node-major: psi[j * nh + k], node j's shape value on high mode k
    zf: Vec<f64>,        // each zone's force this sample
    zpsi: Vec<f64>,      // zone-major shape values on the high modes
    zbpsi: Vec<f64>,     // the same times each mode's b (update_coeffs), so the drive is one product per mode
    node_zone: Vec<usize>,
    node_sign: Vec<f64>,
    phi: Vec<f64>,
    // the same shapes folded by the wires' symmetry (None: the points are not symmetric, the plain loops are used)
    fold: Option<Mirror>,
    zfold: Option<Mirror>,
    // the modes that still sound (those that see the wires always do while the snares are on), per mode
    // 1/(4 sin²(ω dt/2)) and the squared amplitude below which it is taken to be at rest; samples since the last look,
    // Σ v² at that look
    runs: Runs, since: u32, moving: f64,
    // the envelopes' decay per sample: the rattle, the two high bands
    sz_k: f64, hi_k: f64, hi_k2: f64,
    cnode: Vec<f64>,
    fmode: Vec<f64>,
    u: Vec<f64>,
    u1: Vec<f64>,
    dprev: Vec<f64>,
    node_m: f64,
    node_kt: Vec<f64>, // tension / spacing per group
    // the sampling points of the low modes (per group: wire_samples points; phi is point-major) and, per node, the
    // sample to its left (usize::MAX = the rim) and the weight of the one to its right
    node_left: Vec<usize>,
    node_t: Vec<f64>,
    node_right: Vec<usize>,
    node_ktv: Vec<f64>,
    // per node, kept in step with cnode (update_coeffs): dt²/m · tension/spacing, the implicit compliance c = dt²/m + cnode,
    // and 1 + k c (the contact's denominator when wire_lambda = 0); the sample indices with the rim mapped to the zero slot
    node_kd: Vec<f64>,
    node_c: Vec<f64>,
    node_den: Vec<f64>,
    node_li: Vec<usize>,
    node_bed: Vec<f64>,
    node_ri: Vec<usize>,
    // the head at the sampling points, and the forces on them; one more slot at the end that stays 0 (the rim)
    wc: Vec<f64>,
    fc: Vec<f64>,
    wire_end: f64,
    snares_on: bool,
    // wire_cons: the head's compliance between sampling points (Σ b φ φ) and of each zone (diagonal), the penetration of
    // each node at the last two steps, Newton's warm start and scratch
    hlo: Vec<f64>, hz: Vec<f64>, hzf: Vec<f64>, zpc: Vec<f64>, zbpc: Vec<f64>, ylo_p: Vec<f64>, yz_p: Vec<f64>, wd0: Vec<f64>, wdm1: Vec<f64>, wire_hist: bool, rest_wd: Vec<f64>,
    ylo: Vec<f64>, yz: Vec<f64>, zd: Vec<f64>, w_s: Vec<f64>, w_f: Vec<f64>, w_k: Vec<f64>, w_x: Vec<f64>, w_uf: Vec<f64>,
    w_glo: Vec<f64>, w_gz: Vec<f64>, w_rlo: Vec<f64>, w_rz: Vec<f64>, w_a: Vec<f64>, w_j: Vec<f64>, w_wz: Vec<f64>, w_kz: Vec<f64>, w_tmp: Vec<f64>, w_d: Vec<f64>,
    pub newton_max: usize,
    pub wire_force: f64,
    // rest state with the snares on (the heads pressed by the wires), to return to on silence
    rest_q: Vec<f32>,
    rest_u: Vec<f64>,
    mallets: Vec<Mallet>,
    mute: bool,
    damped: bool,
    hand: bool,
    delay: Vec<f64>,
    delay_pos: usize,
    delay_samples: f64,
    carry_amp: f64,
    rng: u64,
    // the rattle (§5.4): each node's force last sample, the excitation this sample, the envelope, noise state, filters
    fprev: Vec<f64>,
    sz_exc: f64,
    sz_env: f64,
    sz_rng: u64,
    sz_hp: Biquad,
    sz_lp: Biquad,
    // the batter's missing high band: last sample's stick force, envelope, noise state, filters
    hi_f: f64, hi_env: f64, hi_env2: f64, hi_rng: u64, hi_hpf: [Biquad; 2], hi_lpf: [Biquad; 2], hi_hpf2: [Biquad; 2], hi_lpf2: [Biquad; 2],
    // the stick's bending modes (MAX_MALLETS × ST_MODES): recursion, force input, radiation weight, state; output high-pass
    st_a1: Vec<f64>, st_a2: Vec<f64>, st_b: Vec<f64>, st_c: Vec<f64>, st_q: Vec<f64>, st_q1: Vec<f64>, st_q2: Vec<f64>,
    st_on: bool,
    /// the palm on the head in a closed rimshot (share of the hands of D and E)
    palm: f64,
    /// the stick on the hoop (§10); `edge_f`: the force on each mode per metre its heads' edge moves outwards (m = 0, 1)
    rim: Option<Rim>,
    /// how the head is lost to the air and heard: for the plain strokes and the closed rimshot, and for the other strokes
    /// with the hoop (§10.4); `view` = the one in `gamma0`, `gb`, `gc`, `delay_samples`, `carry_amp` now
    views: [View; 2],
    view: usize,
    edge_f: Vec<f64>,
    st_hp: Biquad,
    sleeping: bool,
    quiet_count: u32,
    pub last_force: f64,
    pub max_contact_samples: u32,
    contact_samples: u32,
}

/// each mode's loss (1/s) and its radiation from each head toward the listener; the snare head's delay (samples), level
#[derive(Clone, Default)]
struct View { gamma: Vec<f64>, gb: Vec<f64>, gc: Vec<f64>, delay: f64, carry_amp: f64 }

impl Snare {
    pub fn new(size: u8, sr: f64) -> Self { Self::with_params(size, sr, Params::default()) }

    pub fn with_params(size: u8, sr: f64, mut p: Params) -> Self {
        let si = (size as usize).min(tab::SIZES.len() - 1);
        let ts: &TabSize = &tab::SIZES[si];
        if let Some(&(t, pre)) = p.wire_by_size.get(si) {
            if t > 0.0 { p.wire_tension = t; }
            if pre > 0.0 { p.wire_preload = pre; }
        }
        if let Some(&r) = p.r_soft_by_size.get(si) { if r > 0.0 && p.r_soft == 0.0 { p.r_soft = r; } }
        if let Some(&g) = p.sizzle_by_size.get(si) { if g > 0.0 && p.sizzle_gain > 0.0 { p.sizzle_gain = g; } }
        if let Some(&t) = p.sizzle_tau_by_size.get(si) { if t > 0.0 { p.sizzle_tau = t; } }
        if let Some(&(f, m)) = p.buzz_by_size.get(si) {
            if f > 0.0 && p.buzz_force > 0.0 { p.buzz_force = f; }
            if m > 0.0 { p.buzz_mass_scale = m; }
        }
        let a = ts.radius;
        let l = ts.depth;
        let sth = p.listener_theta.sin();
        // the snare head's longer way to the listener: (delay in samples, level)
        let carry = |theta: f64| {
            let cth = theta.cos();
            let (extra, amp) = if p.listener_r > 0.0 {
                let rc = (p.listener_r * p.listener_r + l * l + 2.0 * p.listener_r * l * cth).sqrt();
                (rc - p.listener_r, p.listener_r / rc)
            } else { (l * cth, 1.0) };
            ((extra / C_AIR * sr).clamp(0.0, (DELAY_LEN - 2) as f64), amp)
        };
        let (delay_samples, carry_amp) = carry(p.listener_theta);
        let (rim_delay, rim_amp) = carry(p.rim.theta);
        let c_nl = |h: f64| p.e_mod * h / (2.0 * (1.0 - p.poisson * p.poisson)) / (PI * a * a);
        let mut sd = Snare {
            p, sr, dt: 1.0 / sr, radius: a,
            m: vec![], is_sin: vec![], w0: vec![], gamma0: vec![], kb: vec![], kc: vec![], keff: vec![], radial: vec![],
            gb: vec![], gc: vec![], mute_p: vec![], damp_p: vec![], wtmp: vec![],
            q: vec![], v: vec![], cf: Coeffs::default(), jump: (0.0, 0.0), a1: vec![], a2: vec![], b: vec![],
            c_nl_b: c_nl(ts.h_b), c_nl_c: c_nl(ts.h_c), eb: 0.0, ec: 0.0,
            cidx: vec![], nc: 0, nh: 0, hidx: vec![], psi: vec![], zf: vec![], zpsi: vec![], zbpsi: vec![], node_zone: vec![], node_sign: vec![], phi: vec![], fold: None, zfold: None, runs: Runs::new(0), since: 0, moving: 0.0, sz_k: (-1.0 / sr / p.sizzle_tau).exp(), hi_k: (-1.0 / sr / p.hi_tau).exp(), hi_k2: (-1.0 / sr / p.hi_tau2).exp(), cnode: vec![], fmode: vec![], u: vec![], u1: vec![], dprev: vec![], node_m: 0.0, node_kt: vec![], node_left: vec![], node_t: vec![], node_right: vec![], node_ktv: vec![], node_kd: vec![], node_c: vec![], node_den: vec![], node_li: vec![], node_bed: vec![], node_ri: vec![], wc: vec![], fc: vec![], hlo: vec![], hz: vec![], hzf: vec![], zpc: vec![], zbpc: vec![], ylo_p: vec![], yz_p: vec![], wd0: vec![], wdm1: vec![], wire_hist: false, rest_wd: vec![], ylo: vec![], yz: vec![], zd: vec![], w_s: vec![], w_f: vec![], w_k: vec![], w_x: vec![], w_uf: vec![], w_glo: vec![], w_gz: vec![], w_rlo: vec![], w_rz: vec![], w_a: vec![], w_j: vec![], w_wz: vec![], w_kz: vec![], w_tmp: vec![], w_d: vec![], newton_max: 0,
            wire_end: -(p.wire_preload + p.bed_depth), snares_on: true, wire_force: 0.0, rest_q: vec![], rest_u: vec![],
            mallets: vec![], mute: false, damped: false, hand: false,
            delay: vec![0.0; DELAY_LEN], delay_pos: 0, carry_amp, delay_samples, views: [View::default(), View { delay: rim_delay, carry_amp: rim_amp, ..View::default() }], view: 0,
            rng: 0x2545F4914F6CDD1D, fprev: vec![], sz_exc: 0.0, sz_env: 0.0, sz_rng: 0x9E3779B97F4A7C15, sz_hp: Biquad::highpass(p.sizzle_hp, sr), sz_lp: Biquad::lowpass(p.sizzle_lp, sr), hi_f: 0.0, hi_env: 0.0, hi_env2: 0.0, hi_rng: 0xD1B54A32D192ED03, hi_hpf: [Biquad::highpass(p.hi_hp, sr); 2], hi_lpf: [Biquad::lowpass(p.hi_mid, sr); 2], hi_hpf2: [Biquad::highpass(p.hi_mid, sr); 2], hi_lpf2: [Biquad::lowpass(p.hi_lp, sr); 2], st_a1: vec![0.0; MAX_MALLETS * ST_MODES], st_a2: vec![0.0; MAX_MALLETS * ST_MODES], st_b: vec![0.0; MAX_MALLETS * ST_MODES], st_c: vec![0.0; MAX_MALLETS * ST_MODES], st_q: vec![0.0; MAX_MALLETS * ST_MODES], st_q1: vec![0.0; MAX_MALLETS * ST_MODES], st_q2: vec![0.0; MAX_MALLETS * ST_MODES], st_on: false, palm: 0.0, rim: None, edge_f: vec![], st_hp: Biquad::highpass(150.0, sr), sleeping: true, quiet_count: 0, last_force: 0.0, max_contact_samples: 0, contact_samples: 0,
        };
        let jmax = |t: f64, sig: f64, fmax: f64| 2.0 * PI * fmax / (t / sig).sqrt() * a;
        let jb_max = jmax(ts.t_batter, ts.sigma_b, p.batter_fmax);
        let jc_max = jmax(ts.t_carry, ts.sigma_c, p.carry_fmax);
        let zeros: Vec<Vec<f64>> = (0..=p.m_hi).map(|m| bessel::zeros(m, jb_max.max(jc_max) + 1.0)).collect();
        let r_at = |k: usize| k as f64 / (NR - 1) as f64;
        // wire nodes on the snare head: groups side by side across the set, nodes along the wires
        let (ng, nn, ns) = (p.wire_groups.max(1), p.wire_nodes.max(1), p.wire_samples.max(2));
        // each string spans the chord of the head at its offset y, fixed at the rim (the snare beds); nodes evenly
        // inside, the low modes' sampling points evenly inside too (the rim itself is a point where the head is still)
        let h = 2.0 * a / (nn + 1) as f64;
        let mut nodes = vec![];
        let mut samples = vec![];
        for g in 0..ng {
            let y = if ng == 1 { 0.0 } else { (g as f64 / (ng - 1) as f64 - 0.5) * p.wire_width };
            let xe = (a * a - y * y).sqrt();
            let hs = 2.0 * xe / (ns + 1) as f64;
            for k in 0..ns { samples.push((-xe + hs * (k + 1) as f64, y)); }
            let hn = 2.0 * xe / (nn + 1) as f64;
            for j in 0..nn {
                let x = -xe + hn * (j + 1) as f64;
                nodes.push((x, y));
                // position among the samples: s = (x + xe) / hs − 1 → left sample floor(s), weight frac(s)
                let sp = (x + xe) / hs - 1.0;
                if sp < 0.0 { sd.node_left.push(usize::MAX); sd.node_t.push(sp + 1.0); }
                else if sp >= (ns - 1) as f64 { sd.node_left.push(g * ns + ns - 1); sd.node_t.push(sp - (ns - 1) as f64); }
                else { sd.node_left.push(g * ns + sp as usize); sd.node_t.push(sp - sp.floor()); }
            }
        }
        sd.wc = vec![0.0; samples.len() + 1]; sd.fc = vec![0.0; samples.len() + 1];
        sd.node_right = (0..nodes.len()).map(|j| {
            let (g, l) = (j / nn, sd.node_left[j]);
            if l == usize::MAX { g * ns } else if (l + 1) % ns == 0 { usize::MAX } else { l + 1 }
        }).collect();
        let pad = samples.len();
        sd.node_li = sd.node_left.iter().map(|&l| if l == usize::MAX { pad } else { l }).collect();
        sd.node_ri = sd.node_right.iter().map(|&r| if r == usize::MAX { pad } else { r }).collect();
        // the head's rest shape over the snare beds at each node (Poisson integral of the edge's dips)
        sd.node_bed = if p.bed_depth > 0.0 {
            const NF: usize = 400;
            let edge = |ph: f64| { let d = ph.sin().atan2(ph.cos()).abs(); let d = d.min(PI - d);
                if d <= p.bed_half { -p.bed_depth } else if d < p.bed_half + p.bed_taper { -p.bed_depth * (1.0 - (d - p.bed_half) / p.bed_taper) } else { 0.0 } };
            let nq = 4096;
            let coef: Vec<f64> = (0..=NF).map(|n| { let mut c = 0.0; for i in 0..nq { let ph = 2.0 * PI * (i as f64 + 0.5) / nq as f64; c += edge(ph) * (n as f64 * ph).cos(); } c * 2.0 / nq as f64 }).collect();
            nodes.iter().map(|&(x, y)| { let r = ((x * x + y * y).sqrt() / a).min(1.0); let ph = y.atan2(x);
                let mut w = 0.5 * coef[0]; let mut rn = 1.0; for n in 1..=NF { rn *= r; if rn < 1e-12 { break; } w += coef[n] * rn * (n as f64 * ph).cos(); } w }).collect()
        } else { vec![0.0; nodes.len()] };
        let zl = p.wire_zone.max(1).min(nn);
        let zpg = (nn + zl - 1) / zl;
        sd.node_zone = (0..nodes.len()).map(|j| (j / nn) * zpg + (j % nn) / zl).collect();
        let mut hs: u64 = 0x9E3779B97F4A7C15;
        sd.node_sign = (0..nodes.len()).map(|_| { if zl == 1 { return 1.0; } hs ^= hs << 13; hs ^= hs >> 7; hs ^= hs << 17; if hs & 1 == 0 { 1.0 } else { -1.0 } }).collect();
        // each zone's middle node
        let zone_mid: Vec<usize> = (0..ng * zpg).map(|z| { let (g, k) = (z / zpg, z % zpg); g * nn + (k * zl + zl / 2).min(nn - 1) }).collect();
        sd.zf = vec![0.0; ng * zpg];
        let mut psi_rows: Vec<Vec<f64>> = vec![vec![]; nodes.len()];
        let mut phi_rows: Vec<Vec<f64>> = vec![vec![]; samples.len()];
        let add = |sd: &mut Snare, phi_rows: &mut Vec<Vec<f64>>, psi_rows: &mut Vec<Vec<f64>>, m: usize, f: f64, gamma_rad: f64, rb: &[f64], rc: Option<&[f64]>, kb: f64, kc: f64, keff: f64, rad: f64, rim: (f64, f64)| { // `rim`: loss and radiation for the strokes with the hoop
            for &is_sin in if m == 0 { &[false][..] } else { &[false, true][..] } {
                let f = if m > 0 && p.pair_split > 0.0 {
                    let mut hsh = (m as u64 * 0x9E3779B97F4A7C15) ^ (f.to_bits().wrapping_mul(0xBF58476D1CE4E5B9));
                    hsh ^= hsh >> 31; hsh = hsh.wrapping_mul(0x94D049BB133111EB); hsh ^= hsh >> 29;
                    let u = (hsh >> 11) as f64 / (1u64 << 53) as f64;
                    f * (1.0 + if is_sin { 0.5 } else { -0.5 } * p.pair_split * (0.5 + u))
                } else { f };
                let w = 2.0 * PI * f;
                if w * sd.dt > 0.95 * PI { continue; }
                let mut gamma = gamma_rad + p.gamma_int + p.gamma_int_f * (f / 1000.0).powf(p.gamma_int_exp);
                if m == 0 && p.shell_mobility > 0.0 {
                    let dr = a / (NR - 1) as f64;
                    let edge = |r: &[f64]| 2.0 * PI * a * (r[NR - 1] - r[NR - 2]) / dr;
                    let fnet = -ts.t_batter * edge(rb) + rc.map_or(0.0, |rc| ts.t_carry * edge(rc));
                    gamma += p.shell_mobility * (200.0 / f).powi(2) * fnet * fnet / 2.0;
                }
                // the edge's pull on the mode when the shell moves (reciprocal to the mode's pull on the shell), §10.4
                let dr = a / (NR - 1) as f64;
                let slope = |r: &[f64]| PI * a * (r[NR - 1] - r[NR - 2]) / dr;
                sd.edge_f.push(if m > 1 || is_sin { 0.0 } else { (if m == 0 { 2.0 } else { 1.0 }) * (-ts.t_batter * slope(rb) + rc.map_or(0.0, |rc| ts.t_carry * slope(rc) * if m == 0 { 1.0 } else { -1.0 })) });
                let kap = w / C_AIR * sth;
                let trig = |th: f64| if m == 0 { 1.0 } else if is_sin { (m as f64 * th).sin() } else { (m as f64 * th).cos() };
                let m0 = if m == 0 { 0.5 } else { 1.0 };
                let gbv = rad * RHO_AIR * m0 * trig(p.listener_phi) * hankel(rb, m, kap, a);
                let gcv = rad * rc.map_or(0.0, |rc| RHO_AIR * m0 * trig(p.listener_phi) * hankel(rc, m, kap, a));
                let kap = w / C_AIR * p.rim.theta.sin();
                let (g_rim, rad) = rim;
                sd.views[1].gamma.push(gamma - gamma_rad + g_rim);
                sd.views[1].gb.push(rad * RHO_AIR * m0 * trig(p.listener_phi) * hankel(rb, m, kap, a));
                sd.views[1].gc.push(rad * rc.map_or(0.0, |rc| RHO_AIR * m0 * trig(p.listener_phi) * hankel(rc, m, kap, a)));
                let mute = patch_integral(rb, m, is_sin, a, p.mute_r, PI, &[0.0], p.mute_radius);
                let damp = patch_integral(rb, m, is_sin, a, 0.5, PI, &[0.0], p.damp_radius);
                let idx = sd.m.len();
                if let Some(rc) = rc {
                    if f < p.wire_fmax {
                        sd.cidx.push(idx as u32);
                        for (k, &(x, y)) in samples.iter().enumerate() {
                            let r = (x * x + y * y).sqrt() / a;
                            phi_rows[k].push(interp(rc, r) * trig(y.atan2(x)));
                        }
                    } else {
                        sd.hidx.push(idx as u32);
                        for (k, &(x, y)) in nodes.iter().enumerate() {
                            let r = (x * x + y * y).sqrt() / a;
                            psi_rows[k].push(interp(rc, r) * trig(y.atan2(x)));
                        }
                    }
                }
                sd.m.push(m as u16); sd.is_sin.push(is_sin); sd.w0.push(w); sd.gamma0.push(gamma);
                sd.kb.push(kb); sd.kc.push(kc); sd.keff.push(keff); sd.radial.extend_from_slice(rb);
                sd.gb.push(gbv); sd.gc.push(gcv); sd.mute_p.push(mute); sd.damp_p.push(damp);
            }
        };
        let shape = |m: usize, z: &[f64], c: &[f64]| -> (Vec<f64>, f64) {
            let mut r = vec![0.0; NR]; let mut kk = 0.0;
            for j in 0..NB.min(z.len()) {
                let nj = norm(m, z[j], a); let kj = z[j] / a;
                kk += kj * kj * c[j] * c[j];
                for k in 0..NR { r[k] += c[j] * nj * bessel::jn(m, z[j] * r_at(k)); }
            }
            (r, kk)
        };
        // 1) coupled low modes
        let mut covered_b = vec![0usize; tab::M_MAX + 1];
        let mut covered_c = vec![0usize; tab::M_MAX + 1];
        for (im, md) in ts.modes.iter().enumerate() {
            let m = md.m as usize;
            // the drum in free air instead of baffled heads (§7.13): |free| / |baffled| toward the listener, by mode
            let rad = |theta: f64| if (p.free_field || p.free_by_size.get(si).copied().unwrap_or(false)) && md.f < p.free_fmax {
                let row = &crate::snare_free_table::FREE[si][im];
                let x = (theta.to_degrees() / crate::snare_free_table::THETA_STEP_DEG).clamp(0.0, 5.999);
                let (i0, fr) = (x as usize, x - x.floor());
                row[i0] * (1.0 - fr) + row[i0 + 1] * fr
            } else { 1.0 };
            let z = &zeros[m];
            let (rb, kb) = shape(m, z, &md.cb);
            let (rc, kc) = shape(m, z, &md.cc);
            let eb: f64 = md.cb.iter().map(|x| x * x).sum();
            let ec: f64 = md.cc.iter().map(|x| x * x).sum();
            let keff = if eb > 1e-30 { (kb / eb).sqrt() } else { (kc / ec.max(1e-30)).sqrt() };
            if md.share_b > 0.5 { covered_b[m] += 1; } else { covered_c[m] += 1; }
            let g_rad = |free: bool| (if free { md.gamma_rad * crate::snare_free_table::POWER[si][im] } else { md.gamma_rad }).min(p.gamma_rad_cap);
            add(&mut sd, &mut phi_rows, &mut psi_rows, m, md.f, g_rad(p.free_loss), &rb, Some(&rc), kb, kc, keff, rad(p.listener_theta), (g_rad(p.rim.free_loss), rad(p.rim.theta)));
        }
        // 2) higher modes of each head alone
        for m in 0..=p.m_hi {
            for (n, &z) in zeros[m].iter().enumerate() {
                let k = z / a;
                let air = RHO_AIR / k + RHO_AIR / ((k * l).tanh() * k);
                if z < jb_max && !(m <= tab::M_MAX && n < covered_b[m]) {
                    let mass = ts.sigma_b + air;
                    let f = (ts.t_batter * k * k / mass).sqrt() / (2.0 * PI);
                    let c = 1.0 / mass.sqrt();
                    let nj = norm(m, z, a);
                    let rb: Vec<f64> = (0..NR).map(|kk| c * nj * bessel::jn(m, z * r_at(kk))).collect();
                    let g = rad_gamma(&rb, m, 2.0 * PI * f, a).min(p.gamma_rad_cap);
                    add(&mut sd, &mut phi_rows, &mut psi_rows, m, f, g, &rb, None, k * k * c * c, 0.0, k, 1.0, (g, 1.0));
                }
                if z < jc_max && !(m <= tab::M_MAX && n < covered_c[m]) {
                    let mass = ts.sigma_c + air;
                    let f = (ts.t_carry * k * k / mass).sqrt() / (2.0 * PI);
                    let c = 1.0 / mass.sqrt();
                    let nj = norm(m, z, a);
                    let rc: Vec<f64> = (0..NR).map(|kk| c * nj * bessel::jn(m, z * r_at(kk))).collect();
                    let zero = vec![0.0; NR];
                    let g = rad_gamma(&rc, m, 2.0 * PI * f, a).min(p.gamma_rad_cap);
                    add(&mut sd, &mut phi_rows, &mut psi_rows, m, f, g, &zero, Some(&rc), 0.0, k * k * c * c, k, 1.0, (g, 1.0));
                }
            }
        }
        // order the modes [contact | high | the rest] so that the wire loops run over contiguous memory
        let n = sd.m.len();
        // (within the first two groups by their symmetry, `Mirror`)
        let class = |sd: &Snare, i: u32| Mirror::class(sd.m[i as usize] as usize, sd.is_sin[i as usize]);
        let by_class = |sd: &Snare, idx: &mut Vec<u32>, rows: &mut Vec<Vec<f64>>| -> Vec<usize> {
            let mut o: Vec<usize> = (0..idx.len()).collect();
            o.sort_by_key(|&k| class(sd, idx[k]));
            for row in rows.iter_mut() { let r = row.clone(); if r.len() == o.len() { *row = o.iter().map(|&k| r[k]).collect(); } }
            *idx = o.iter().map(|&k| idx[k]).collect();
            idx.iter().map(|&i| class(sd, i)).collect()
        };
        let (mut ci, mut hi) = (std::mem::take(&mut sd.cidx), std::mem::take(&mut sd.hidx));
        let (ccl, hcl) = (by_class(&sd, &mut ci, &mut phi_rows), by_class(&sd, &mut hi, &mut psi_rows));
        sd.cidx = ci; sd.hidx = hi;
        let mut perm: Vec<usize> = sd.cidx.iter().chain(sd.hidx.iter()).map(|&i| i as usize).collect();
        let mut used = vec![false; n];
        for &i in &perm { used[i] = true; }
        perm.extend((0..n).filter(|&i| !used[i]));
        fn pm<T: Copy>(v: &mut Vec<T>, perm: &[usize]) { let o = v.clone(); *v = perm.iter().map(|&i| o[i]).collect(); }
        pm(&mut sd.m, &perm); pm(&mut sd.is_sin, &perm); pm(&mut sd.w0, &perm); pm(&mut sd.gamma0, &perm);
        pm(&mut sd.kb, &perm); pm(&mut sd.kc, &perm); pm(&mut sd.keff, &perm); pm(&mut sd.gb, &perm); pm(&mut sd.gc, &perm);
        pm(&mut sd.edge_f, &perm); pm(&mut sd.mute_p, &perm); pm(&mut sd.damp_p, &perm);
        { let v = &mut sd.views[1]; pm(&mut v.gamma, &perm); pm(&mut v.gb, &perm); pm(&mut v.gc, &perm); }
        sd.views[0] = View { gamma: sd.gamma0.clone(), gb: sd.gb.clone(), gc: sd.gc.clone(), delay: sd.delay_samples, carry_amp: sd.carry_amp };
        let rad = sd.radial.clone();
        sd.radial = perm.iter().flat_map(|&i| rad[i * NR..(i + 1) * NR].iter().cloned()).collect();
        let edge = (0..n).filter(|&i| sd.edge_f[i] != 0.0).map(|i| (i as u32, sd.m[i] as u8, sd.edge_f[i])).collect();
        if p.rim.on { sd.rim = Some(Rim::new(p.rim, [crate::snare_rim_table::DIE_CAST[si], crate::snare_rim_table::PRESSED[si]], a, sr, n, edge)); }
        sd.nc = sd.cidx.len(); sd.nh = sd.hidx.len();
        sd.zpsi = zone_mid.iter().flat_map(|&j| psi_rows[j].iter().cloned()).collect();
        sd.psi = psi_rows.into_iter().flatten().collect();
        sd.runs = Runs::new(n);
        sd.zfold = Mirror::new(&sd.zpsi, &hcl, ng, zpg);
        sd.wtmp = vec![0.0; n];
        sd.q = vec![0.0; n]; sd.v = vec![0.0; n]; sd.cf.resize(n); sd.a1 = vec![0.0; n]; sd.a2 = vec![0.0; n]; sd.b = vec![0.0; n];
        sd.phi = phi_rows.into_iter().flatten().collect();
        sd.fold = Mirror::new(&sd.phi, &ccl, ng, ns);
        sd.fmode = vec![0.0; sd.cidx.len()];
        let nnodes = nodes.len();
        sd.u = vec![sd.wire_end; nnodes]; sd.u1 = sd.u.clone(); sd.dprev = vec![0.0; nnodes]; sd.fprev = vec![0.0; nnodes];
        {
            let (mlo, nz) = (sd.wc.len(), sd.zf.len());
            sd.wd0 = vec![0.0; nnodes]; sd.wdm1 = vec![0.0; nnodes]; sd.rest_wd = vec![0.0; 2 * nnodes];
            sd.w_s = vec![0.0; nnodes]; sd.w_f = vec![0.0; nnodes]; sd.w_k = vec![0.0; nnodes]; sd.w_x = vec![0.0; nnodes]; sd.w_uf = vec![0.0; nnodes];
            sd.ylo = vec![0.0; mlo]; sd.w_glo = vec![0.0; mlo]; sd.w_rlo = vec![0.0; mlo]; sd.w_tmp = vec![0.0; mlo]; sd.w_d = vec![0.0; mlo];
            sd.w_a = vec![0.0; mlo * mlo]; sd.w_j = vec![0.0; mlo * mlo]; sd.hlo = vec![0.0; mlo * mlo];
            sd.yz = vec![0.0; nz]; sd.zd = vec![0.0; nz]; sd.hz = vec![0.0; nz]; sd.w_gz = vec![0.0; nz]; sd.w_rz = vec![0.0; nz]; sd.w_kz = vec![0.0; nz];
            sd.w_wz = vec![0.0; nz * mlo]; sd.hzf = vec![0.0; nz * nz]; sd.ylo_p = vec![0.0; mlo]; sd.yz_p = vec![0.0; nz];
        }
        let strands_per = p.wire_strands as f64 / ng as f64;
        sd.node_m = p.wire_mu * strands_per * h;
        sd.node_kt = (0..ng).map(|g| {
            // the strands of a set are not all equally tight (D); the groups in a shuffled order across the set
            let gg = (g * 5 + 3) % ng;
            let spread = if ng == 1 { 0.0 } else { p.wire_spread * (gg as f64 / (ng - 1) as f64 - 0.5) };
            p.wire_tension * strands_per * (1.0 + spread) / h
        }).collect();
        sd.node_ktv = (0..nnodes).map(|j| sd.node_kt[j / nn]).collect();
        let c0 = Contact::from_beater(&crate::kind::Kind::Snare.beaters()[0]);
        sd.mallets = (0..MAX_MALLETS).map(|_| Mallet { active: false, c: c0, w: vec![0.0; n], g_w: 0.0, y: 0.0, y_prev: 0.0, delta_prev: 0.0, touched: false, age: 0, free_for: 0, press_left: 0, press_acc: 0.0, stick: false, f_now: 0.0 }).collect();
        sd.update_coeffs(false);
        // wire_cons: start the wires lying on the head's rest shape (no penetration), so the settling does not begin
        // with a hammer blow of every node at once
        if sd.p.wire_cons && sd.snares_on { for j in 0..nnodes { sd.u[j] = sd.node_bed[j]; sd.u1[j] = sd.node_bed[j]; } }
        // settle the wires against the head (static deflection), with extra damping, then keep that as the rest state
        let keep = sd.gamma0.clone();
        for g in sd.gamma0.iter_mut() { *g = g.max(300.0); }
        sd.update_coeffs(false);
        sd.sleeping = false;
        let gw = sd.p.wire_gamma; sd.p.wire_gamma = 3000.0;
        for _ in 0..(0.15 * sr) as usize { sd.tick(); }
        sd.p.wire_gamma = gw;
        sd.gamma0 = keep;
        sd.update_coeffs(false);
        sd.v.fill(0.0);
        sd.u1.copy_from_slice(&sd.u.clone());
        sd.rest_q = sd.q.clone(); sd.rest_u = sd.u.clone();
        { let nn = sd.u.len(); sd.rest_wd[..nn].copy_from_slice(&sd.wd0); sd.rest_wd[nn..].copy_from_slice(&sd.wd0); sd.wdm1.copy_from_slice(&sd.wd0); }
        sd.silence();
        sd
    }

    pub fn n_modes(&self) -> usize { self.m.len() }
    pub fn n_contact_modes(&self) -> usize { self.nc }
    /// Diagnostics (analysis only): per tenth of the wires' length, the share of nodes in contact and the summed force (N),
    /// with the node's offset from the head (m, + = clear of it) averaged
    pub fn wire_contact(&self) -> Vec<(f64, f64, f64)> {
        let nn = self.p.wire_nodes.max(1);
        let ng = if nn > 0 { self.u.len() / nn } else { 0 };
        let mut out = vec![(0.0, 0.0, 0.0); 10];
        let ns = self.wc.len().saturating_sub(1);
        for g in 0..ng { for k in 0..nn {
            let j = g * nn + k; let b = k * 10 / nn;
            let (l, r, t) = (self.node_li[j] as usize, self.node_ri[j] as usize, self.node_t[j]);
            let head = if ns > 0 { (1.0 - t) * self.wc[l] + t * self.wc[r] } else { 0.0 } + self.node_bed[j];
            if self.fprev[j] > 0.0 { out[b].0 += 1.0; }
            out[b].1 += self.fprev[j];
            out[b].2 += self.u[j] - head;
        } }
        let per = (ng * nn / 10).max(1) as f64;
        for o in out.iter_mut() { o.0 /= per; o.2 /= per; }
        out
    }
    /// Diagnostics (analysis only): the heads' modal energy below / above `f_split` (Hz), and the wires' kinetic energy (J)
    pub fn energies(&self, f_split: f64) -> (f64, f64, f64) {
        let (mut lo, mut hi) = (0.0, 0.0);
        for i in 0..self.m.len() {
            let v = self.v[i] as f64 / self.dt;
            let e = 0.5 * v * v + 0.5 * (self.w0[i] * self.q[i] as f64).powi(2);
            if self.w0[i] < 2.0 * PI * f_split { lo += e } else { hi += e }
        }
        let mut kw: f64 = self.u.iter().zip(&self.u1).map(|(a, b)| { let v = (a - b) / self.dt; 0.5 * self.node_m * v * v }).sum();
        // + the strings' potential energy (tension springs between nodes, to the fixed ends) and the contacts'
        let nn = self.p.wire_nodes.max(1);
        for j in 0..self.u.len() {
            let k = j % nn;
            let left = if k == 0 { self.wire_end } else { self.u[j - 1] };
            let d = self.u[j] - left; kw += 0.5 * self.node_ktv[j] * d * d;
            if k + 1 == nn { let d = self.wire_end - self.u[j]; kw += 0.5 * self.node_ktv[j] * d * d; }
            if self.fprev[j] > 0.0 { kw += 0.5 * self.fprev[j] * self.fprev[j] / self.p.wire_k; }
        }
        (lo, hi, kw)
    }
    /// Diagnostics (analysis only): the energy the time-stepping keeps (with no losses) at the half step: each mode's
    /// (q² − a1 q q₁ + a2 q₁²) / 2b, the wires' kinetic energy, their strings' and the contacts' energies averaged over the
    /// two steps (the contacts' as wire_cons forms its force). Splits the head's modes at f_split
    pub fn energies_scheme(&self, f_split: f64) -> (f64, f64, f64) {
        let (mut lo, mut hi) = (0.0, 0.0);
        for i in 0..self.m.len() {
            let q = self.q[i] as f64; let q1 = q - self.v[i] as f64;
            let e = (q * q - self.a1[i] * q * q1 + self.a2[i] * q1 * q1) / (2.0 * self.b[i]);
            if self.w0[i] < 2.0 * PI * f_split { lo += e } else { hi += e }
        }
        let mut kw: f64 = self.u.iter().zip(&self.u1).map(|(a, b)| { let v = (a - b) / self.dt; 0.5 * self.node_m * v * v }).sum();
        let nn = self.p.wire_nodes.max(1);
        let end = self.wire_end;
        for j in 0..self.u.len() {
            let k = j % nn;
            let (l, l1) = if k == 0 { (end, end) } else { (self.u[j - 1], self.u1[j - 1]) };
            kw += 0.5 * self.node_ktv[j] * (self.u[j] - l) * (self.u1[j] - l1);
            if k + 1 == nn { kw += 0.5 * self.node_ktv[j] * (end - self.u[j]) * (end - self.u1[j]); }
            if self.p.wire_cons && self.snares_on {
                let ph = |d: f64| if d > 0.0 { 0.5 * self.p.wire_k * d * d } else { 0.0 };
                kw += 0.5 * (ph(self.wd0[j]) + ph(self.wdm1[j]));
            } else if self.fprev[j] > 0.0 { kw += 0.5 * self.fprev[j] * self.fprev[j] / self.p.wire_k; }
        }
        (lo, hi, kw)
    }
    pub fn n_high_modes(&self) -> usize { self.nh }
    /// analysis: per mallet slot (active, tip velocity into the head m/s, contact force N)
    pub fn mallet_trace(&self) -> Vec<(bool, f64, f64)> { self.mallets.iter().map(|m| (m.active, (m.y - m.y_prev) / self.dt, m.f_now)).collect() }
    /// Diagnostics: the snare head's largest displacement at the wires' sampling points (m, low modes, rest shape included)
    pub fn carry_disp_max(&self) -> f64 { self.wc.iter().fold(0.0f64, |m, v| m.max(v.abs())) }
    /// Diagnostics: the active sticks' kinetic energy (J) and whether any is touching the head
    pub fn stick_ke(&self) -> (f64, bool) {
        let mut e = 0.0; let mut on = false;
        for m in self.mallets.iter().filter(|m| m.active) { let v = (m.y - m.y_prev) / self.dt; e += 0.5 * m.c.mass * v * v; on |= m.free_for == 0 && m.touched; }
        (e, on)
    }
    /// (m, f Hz, T60 s) of each mode at rest
    pub fn mode_info(&self, i: usize) -> (u16, f64, f64) { (self.m[i], self.w0[i] / (2.0 * PI), 6.91 / self.gamma0[i]) }
    pub fn radius(&self) -> f64 { self.radius }

    fn update_coeffs(&mut self, keep_state: bool) {
        // the palm of a closed rimshot is a share of the two hands
        let mute = if self.mute { 1.0 } else { self.palm };
        let damp = if self.damped { 1.0 } else { self.palm };
        let dt = self.dt;
        for i in 0..self.m.len() {
            let old = if keep_state && self.a2[i] > 0.0 {
                let r = self.a2[i].sqrt();
                let th = (self.a1[i] / (2.0 * r)).clamp(-1.0, 1.0).acos();
                let (g, wd) = (-r.ln() / dt, th / dt);
                let x = self.q[i] as f64;
                let y = (r * (x - self.v[i] as f64) - x * th.cos()) / th.sin().max(1e-12);
                Some((x, -g * x - wd * y))
            } else { None };
            let mass = 1.0 + mute * self.p.mute_rho * self.mute_p[i];
            let hi = if self.snares_on && i >= self.nc && i < self.nc + self.nh { self.p.wire_hi_gamma } else { 0.0 };
            let gamma = self.gamma0[i] + hi + (mute * self.p.mute_c * self.mute_p[i] + damp * self.p.damp_c * self.damp_p[i]) / (2.0 * mass);
            let w2 = (self.w0[i] * self.w0[i] + mute * self.p.mute_k * self.mute_p[i]) / mass;
            let wd = (w2 - gamma * gamma).max(1e-6).sqrt();
            let r = (-gamma * dt).exp();
            self.a1[i] = 2.0 * r * (wd * dt).cos();
            self.a2[i] = r * r;
            self.b[i] = r * dt * (wd * dt).sin() / (wd * mass);
            if let Some((x, v)) = old {
                let th = wd * dt;
                let y = -(v + gamma * x) / wd;
                let v = x - (x * th.cos() + y * th.sin()) / r;
                self.jump.0 += self.gb[i] * (v - self.v[i] as f64); self.jump.1 += self.gc[i] * (v - self.v[i] as f64);
                self.v[i] = v as f32;
            }
            // (no cap on the tension here)
            self.cf.set(i, self.a1[i], self.a2[i], self.b[i], self.kb[i], self.kc[i], 0.0);
            let inv_w2 = 0.25 / (0.5 * wd * dt).sin().powi(2);
            let sound = self.p.out_gain * (self.gb[i].abs() + self.carry_amp * self.gc[i].abs()) * self.sr * self.sr / inv_w2;
            self.cf.hear(i, self.gb[i], self.gc[i], inv_w2, (REST_LEVEL / sound.max(1e-30)).min(REST_M).powi(2));
        }
        let nc = self.nc;
        if let Some(f) = self.fold.as_mut() { f.set_b(&self.b[..nc]); }
        if let Some(f) = self.zfold.as_mut() { f.set_b(&self.b[nc..nc + self.nh]); }
        let ns = self.wc.len().saturating_sub(1);
        let cnode = std::mem::take(&mut self.cnode);
        let mut cnode = cnode;
        cnode.resize(self.u.len(), 0.0);
        for j in 0..self.u.len() { cnode[j] = {
            let (l, t) = (self.node_left[j], self.node_t[j]);
            let edge = |i: usize| i == usize::MAX || i >= ns;
            let ph = |k: usize, i: usize| if edge(i) { 0.0 } else { self.phi[i * nc + k] };
            let right = self.node_right[j];
            (0..nc).map(|k| { let v = (1.0 - t) * ph(k, l) + t * ph(k, right); self.b[k] * v * v }).sum::<f64>()
                // the high modes give way under the node too (their displacement is not fed back, their compliance is)
                + (0..self.nh).map(|k| self.b[self.nc + k] * self.psi[j * self.nh + k].powi(2)).sum::<f64>()
        }; }
        self.cnode = cnode;
        let nh = self.nh;
        self.zbpsi.resize(self.zpsi.len(), 0.0);
        for z in 0..self.zpsi.len() / nh.max(1) {
            for k in 0..nh { self.zbpsi[z * nh + k] = self.b[nc + k] * self.zpsi[z * nh + k]; }
        }
        let ddt = self.dt * self.dt / self.node_m.max(1e-30);
        let kw = self.p.wire_k;
        let nnodes = self.u.len();
        self.node_kd.resize(nnodes, 0.0); self.node_c.resize(nnodes, 0.0); self.node_den.resize(nnodes, 0.0);
        for j in 0..nnodes {
            self.node_kd[j] = ddt * self.node_ktv[j];
            let c = ddt + self.cnode[j];
            self.node_c[j] = c;
            self.node_den[j] = 1.0 + kw * c;
        }
        if self.p.wire_cons && !self.hlo.is_empty() {
            let mlo = self.wc.len();
            for i in 0..mlo { for i2 in 0..mlo {
                self.hlo[i * mlo + i2] = if i == ns || i2 == ns { 0.0 } else {
                    (0..nc).map(|k| self.b[k] * self.phi[i * nc + k] * self.phi[i2 * nc + k]).sum::<f64>() };
            } }
            let z2 = self.p.zone_drive * self.p.zone_drive;
            let nz = self.zf.len();
            // the zones' shapes made orthogonal in the head's compliance (Löwdin: Z' = D^½ G^-½ Z, G = Z B Zᵀ, D = diag G),
            // so that a zone's force does not move the others' reading within the step and the solve stays per zone
            // (the shapes stand for the zones' high-frequency motion anyway, §5.3; each keeps its own compliance)
            let mut g = vec![0.0; nz * nz];
            for z in 0..nz { for z2i in z..nz {
                let v = (0..nh).map(|k| self.b[nc + k] * self.zpsi[z * nh + k] * self.zpsi[z2i * nh + k]).sum::<f64>();
                g[z * nz + z2i] = v; g[z2i * nz + z] = v;
            } }
            let d: Vec<f64> = (0..nz).map(|z| g[z * nz + z]).collect();
            let (ev, vecs) = jacobi_eigen(&g, nz);
            let emax = ev.iter().cloned().fold(0.0f64, f64::max);
            // G^-½ = V diag(1/√λ) Vᵀ, then rows scaled by √D
            let mut t = vec![0.0; nz * nz];
            for i in 0..nz { for j in 0..nz {
                let mut v = 0.0;
                for k in 0..nz { v += vecs[i * nz + k] * vecs[j * nz + k] / ev[k].max(1e-9 * emax).sqrt(); }
                t[i * nz + j] = v * d[i].sqrt();
            } }
            self.zpc = vec![0.0; nz * nh];
            for z in 0..nz { for j in 0..nz { let c = t[z * nz + j]; if c == 0.0 { continue; }
                for k in 0..nh { self.zpc[z * nh + k] += c * self.zpsi[j * nh + k]; } } }
            self.zbpc = (0..nz * nh).map(|i| self.b[nc + i % nh.max(1)] * self.zpc[i]).collect();
            for z in 0..nz { for z2i in 0..nz {
                self.hzf[z * nz + z2i] = z2 * (0..nh).map(|k| self.b[nc + k] * self.zpc[z * nh + k] * self.zpc[z2i * nh + k]).sum::<f64>();
            } self.hz[z] = self.hzf[z * nz + z]; }
        }
    }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    fn launch(&mut self, mut c: Contact, r: f64, th: f64, v: f64) -> usize {
        if self.p.contact_lambda >= 0.0 { c.lambda = self.p.contact_lambda; }
        let slot = match self.mallets.iter().position(|m| !m.active) {
            Some(i) => i,
            None => (0..MAX_MALLETS).max_by_key(|&i| self.mallets[i].age).unwrap(),
        };
        let n = self.m.len();
        let mut w = std::mem::take(&mut self.mallets[slot].w);
        let (mut wh, mut g_w) = (0.0, 0.0);
        for i in 0..n {
            let rv = interp(&self.radial[i * NR..(i + 1) * NR], r);
            let mm = self.m[i] as f64;
            let trig = if self.is_sin[i] { (mm * th).sin() } else { (mm * th).cos() };
            let x = rv * trig * hertz_filter(self.keff[i] * c.r_c);
            w[i] = x as f32;
            wh += x * self.q[i] as f64;
            g_w += self.b[i] * x * x;
        }
        let y = wh - 2.0 * v * self.dt;
        self.mallets[slot] = Mallet { active: true, c, w, g_w, y, y_prev: y - v * self.dt, delta_prev: y - wh, touched: false, age: 0, free_for: 0, press_left: 0, press_acc: 0.0, stick: false, f_now: 0.0 };
        self.sleeping = false;
        self.moving = f64::INFINITY;
        self.quiet_count = 0;
        slot
    }

    /// A stroke with the hoop (§10): the stick's tip meets the head at r/a `r_shot` (rimshot)
    fn strike_hoop(&mut self, art: Art, v: f64, r_shot: f64, c: Contact, u: f64) {
        let Some(mut rim) = self.rim.take() else { return };
        let (r, th) = rim.tip(art, r_shot);
        let radius = self.radius;
        let mut fill = |w: &mut [f32]| {
            let (mut wh, mut g) = (0.0, 0.0);
            for i in 0..self.m.len() {
                let mm = self.m[i] as f64;
                let trig = if self.is_sin[i] { (mm * th).sin() } else { (mm * th).cos() };
                let x = interp(&self.radial[i * NR..(i + 1) * NR], r) * trig * hertz_filter(self.keff[i] * c.r_c);
                w[i] = x as f32;
                wh += x * self.q[i] as f64;
                g += self.b[i] * x * x;
            }
            (g, self.p.rim.push * wh)
        };
        rim.strike(art, v, r, radius, c.k_c, c.alpha, c.lambda, u, &mut fill);
        self.rim = Some(rim);
        self.sleeping = false;
        self.moving = f64::INFINITY;
        self.quiet_count = 0;
    }

    /// The stick's own bending modes for mallet slot `slot` (as the Gran Cassa's `set_stick`): a free–free rod struck at
    /// its tip, modal mass = the rod's mass, tip shape 2 (so the tip's deflection is 2 Σ q and a tip force F enters as 2F)
    fn set_stick(&mut self, slot: usize) {
        self.mallets[slot].stick = true;
        self.st_on = true;
        let (l, d) = (self.p.stick_len, self.p.stick_d);
        let c = (d / 4.0) * (self.p.stick_e / self.p.stick_rho).sqrt();
        let mass = self.p.stick_rho * PI * d * d / 4.0 * l;
        let fc_w = C_AIR * C_AIR / c;
        for k in 0..ST_MODES {
            let bl = match k { 0 => 4.7300, 1 => 7.8532, 2 => 10.9956, 3 => 14.1372, _ => (2 * k + 3) as f64 * PI / 2.0 };
            let w = bl * bl / (l * l) * c;
            let i = slot * ST_MODES + k;
            self.st_q[i] = 0.0; self.st_q1[i] = 0.0; self.st_q2[i] = 0.0;
            if w > 2.0 * PI * self.p.stick_f_max || w * self.dt > 0.9 * PI { self.st_a1[i] = 0.0; self.st_a2[i] = 0.0; self.st_b[i] = 0.0; self.st_c[i] = 0.0; continue; }
            let g = 0.5 * self.p.stick_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.st_a1[i] = 2.0 * r * (wd * self.dt).cos();
            self.st_a2[i] = r * r;
            self.st_b[i] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            let s = (0.5 * w * self.dt).sin();
            let accel = w * w / (4.0 * s * s);
            self.st_c[i] = self.p.stick_gain * w * w * w * (w / fc_w).min(1.0).powf(0.5 * self.p.stick_sigma_exp) / (w * w) * accel;
        }
    }

    /// One node's contact with the centred force F = (φ(x) − φ(a)) / (x − a), φ(d) = k/2 [d]₊², solved with the node's
    /// own step x = s − c F (s: the penetration with no force). Returns (x, F, dF/ds)
    fn wire_local(s: f64, a: f64, c: f64, k: f64) -> (f64, f64, f64) {
        let ck = c * k;
        if a <= 0.0 {
            if s <= 0.0 { return (s, 0.0, 0.0); }
            let p = a + s;
            let x = (p + (p * p - (2.0 + ck) * 2.0 * s * a).max(0.0).sqrt()) / (2.0 + ck);
            let gp = k * (x * x - 2.0 * a * x) / (2.0 * (x - a) * (x - a));
            (x, ((s - x) / c).max(0.0), gp / (1.0 + c * gp))
        } else {
            let x = (s - 0.5 * ck * a) / (1.0 + 0.5 * ck);
            if x > 0.0 { let gp = 0.5 * k; return (x, (s - x) / c, gp / (1.0 + c * gp)); }
            let x = (((a + s) - ((a - s) * (a - s) + 2.0 * ck * a * a).sqrt()) * 0.5).min(0.0);
            let gp = k * a * a / (2.0 * (a - x) * (a - x));
            (x, ((s - x) / c).max(0.0), gp / (1.0 + c * gp))
        }
    }

    /// The wires against the snare head, keeping energy (wire_cons). Unknown: y, the head's give at the sampling points
    /// (and per zone) under this step's wire forces; each node's force follows from y in closed form; Newton on
    /// y = H g(y), the zones eliminated (diagonal), a dense solve over the sampling points
    fn wires_cons(&mut self, dt: f64) -> (f64, f64, f64) {
        let (nc, nh) = (self.nc, self.nh);
        let nn = self.p.wire_nodes.max(1);
        let nnodes = self.u.len();
        let mlo = self.wc.len();
        let ns = mlo - 1;
        let nz = self.zf.len();
        let zeta = self.p.zone_drive;
        for i in 0..ns { self.wc[i] = modal::dot_mixed(&self.phi[i * nc..(i + 1) * nc], &self.q[..nc]); }
        self.wc[ns] = 0.0;
        for z in 0..nz { self.zd[z] = if zeta != 0.0 && nh > 0 { zeta * modal::dot_mixed(&self.zpc[z * nh..(z + 1) * nh], &self.q[nc..nc + nh]) } else { 0.0 }; }
        let damp = (1.0 - self.p.wire_gamma * dt).max(0.0);
        let (kw, end) = (self.p.wire_k, self.wire_end);
        let c = dt * dt / self.node_m;
        // the nodes' free step (the string with last step's neighbours) and the penetration with no force
        for j in 0..nnodes {
            let k = j % nn;
            let ul = if k == 0 { end } else { self.u[j - 1] };
            let ur = if k + 1 == nn { end } else { self.u[j + 1] };
            let uj = self.u[j];
            let uf = uj + damp * (uj - self.u1[j]) + self.node_kd[j] * (ul - 2.0 * uj + ur);
            self.w_uf[j] = uf;
            let (l, r, t) = (self.node_li[j], self.node_ri[j], self.node_t[j]);
            self.w_s[j] = (1.0 - t) * self.wc[l] + t * self.wc[r] + self.node_sign[j] * self.zd[self.node_zone[j]] + self.node_bed[j] - uf;
        }
        if !self.wire_hist {
            self.wd0.copy_from_slice(&self.w_s); self.wdm1.copy_from_slice(&self.w_s);
            self.wire_hist = true;
        }
        let tol = 1e-15;
        let mut iters = 0;
        let (mut prev_err, mut halvings) = (f64::INFINITY, 0);
        loop {
            // each node's force for the current y; the generalized forces; the residual
            for x in self.w_glo.iter_mut() { *x = 0.0; }
            for x in self.w_gz.iter_mut() { *x = 0.0; }
            for j in 0..nnodes {
                let (l, r, t, z, sg) = (self.node_li[j], self.node_ri[j], self.node_t[j], self.node_zone[j], self.node_sign[j]);
                let sp = self.w_s[j] - ((1.0 - t) * self.ylo[l] + t * self.ylo[r] + sg * self.yz[z]);
                let (x, f, kap) = Self::wire_local(sp, self.wdm1[j], c, kw);
                self.w_x[j] = x; self.w_f[j] = f; self.w_k[j] = kap;
                if f != 0.0 { self.w_glo[l] += (1.0 - t) * f; self.w_glo[r] += t * f; self.w_gz[z] += sg * f; }
            }
            let mut err = 0.0f64;
            for i in 0..mlo {
                let h = &self.hlo[i * mlo..(i + 1) * mlo];
                self.w_rlo[i] = self.ylo[i] - dot(h, &self.w_glo);
                err = err.max(self.w_rlo[i].abs());
            }
            for z in 0..nz {
                let h = &self.hzf[z * nz..(z + 1) * nz];
                self.w_rz[z] = self.yz[z] - dot(h, &self.w_gz);
                err = err.max(self.w_rz[z].abs());
            }
            if err < tol || iters >= 80 { break; }
            iters += 1;
            // a step that made things worse is halved (the forces are piecewise smooth: Newton can overshoot a kink)
            if err > prev_err && halvings < 30 {
                halvings += 1;
                for i in 0..mlo { self.ylo[i] = 0.5 * (self.ylo[i] + self.ylo_p[i]); }
                for z in 0..nz { self.yz[z] = 0.5 * (self.yz[z] + self.yz_p[z]); }
                continue;
            }
            halvings = 0;
            prev_err = err;
            self.ylo_p.copy_from_slice(&self.ylo); self.yz_p.copy_from_slice(&self.yz);
            // Newton: (I + H M) δ = −R, M = Σ κ e eᵀ; the zones eliminated
            for x in self.w_a.iter_mut() { *x = 0.0; }
            for x in self.w_wz.iter_mut() { *x = 0.0; }
            for x in self.w_kz.iter_mut() { *x = 0.0; }
            for j in 0..nnodes {
                let kap = self.w_k[j];
                if kap == 0.0 { continue; }
                let (l, r, t, z, sg) = (self.node_li[j], self.node_ri[j], self.node_t[j], self.node_zone[j], self.node_sign[j]);
                let (wl, wr) = (1.0 - t, t);
                self.w_a[l * mlo + l] += kap * wl * wl; self.w_a[l * mlo + r] += kap * wl * wr;
                self.w_a[r * mlo + l] += kap * wr * wl; self.w_a[r * mlo + r] += kap * wr * wr;
                self.w_wz[z * mlo + l] += kap * sg * wl; self.w_wz[z * mlo + r] += kap * sg * wr;
                self.w_kz[z] += kap;
            }
            for x in self.w_tmp.iter_mut() { *x = 0.0; }
            for z in 0..nz {
                if self.w_kz[z] == 0.0 || self.hz[z] == 0.0 { continue; }
                let dz = 1.0 + self.hz[z] * self.w_kz[z];
                let co = self.hz[z] / dz;
                let w = &self.w_wz[z * mlo..(z + 1) * mlo];
                for p in 0..mlo { if w[p] == 0.0 { continue; }
                    self.w_tmp[p] += w[p] * self.w_rz[z] / dz;
                    for q in 0..mlo { if w[q] != 0.0 { self.w_a[p * mlo + q] -= co * w[p] * w[q]; } } }
            }
            // J = I + Hlo A, rhs = −Rlo + Hlo tmp
            for i in 0..mlo {
                let h = &self.hlo[i * mlo..(i + 1) * mlo];
                self.w_d[i] = -self.w_rlo[i] + dot(h, &self.w_tmp);
                for q in 0..mlo { self.w_j[i * mlo + q] = if i == q { 1.0 } else { 0.0 }; }
            }
            for p in 0..mlo { for q in 0..mlo {
                let a = self.w_a[p * mlo + q];
                if a == 0.0 { continue; }
                for i in 0..mlo { self.w_j[i * mlo + q] += self.hlo[i * mlo + p] * a; }
            } }
            // Gaussian elimination with partial pivoting (δlo into w_d)
            {
                let (jm, d) = (&mut self.w_j, &mut self.w_d);
                for col in 0..mlo {
                    let mut piv = col;
                    for r in col + 1..mlo { if jm[r * mlo + col].abs() > jm[piv * mlo + col].abs() { piv = r; } }
                    if piv != col { for q in 0..mlo { jm.swap(col * mlo + q, piv * mlo + q); } d.swap(col, piv); }
                    let pv = jm[col * mlo + col];
                    for r in col + 1..mlo {
                        let f = jm[r * mlo + col] / pv;
                        if f == 0.0 { continue; }
                        for q in col..mlo { jm[r * mlo + q] -= f * jm[col * mlo + q]; }
                        d[r] -= f * d[col];
                    }
                }
                for col in (0..mlo).rev() {
                    let mut v = d[col];
                    for q in col + 1..mlo { v -= jm[col * mlo + q] * d[q]; }
                    d[col] = v / jm[col * mlo + col];
                }
            }
            for z in 0..nz {
                let dz = 1.0 + self.hz[z] * self.w_kz[z];
                let w = &self.w_wz[z * mlo..(z + 1) * mlo];
                self.yz[z] += (-self.w_rz[z] - self.hz[z] * dot(w, &self.w_d)) / dz;
            }
            for i in 0..mlo { self.ylo[i] += self.w_d[i]; }
        }
        self.newton_max = self.newton_max.max(iters);
        // apply
        let mut wire_motion = 0.0f64;
        let mut wire_force = 0.0;
        let mut exc = 0.0;
        for j in 0..nnodes {
            let f = self.w_f[j];
            let un = self.w_uf[j] + c * f;
            wire_motion = wire_motion.max((un - self.u[j]).abs());
            self.u1[j] = self.u[j];
            self.u[j] = un;
            self.wdm1[j] = self.wd0[j];
            self.wd0[j] = self.w_x[j];
            wire_force += f;
            exc += (f - self.fprev[j]).max(0.0);
            self.fprev[j] = f;
        }
        self.wire_force = wire_force;
        self.sz_exc = exc;
        for k in 0..nc { self.fmode[k] = 0.0; }
        for i in 0..ns {
            let f = self.w_glo[i];
            if f == 0.0 { continue; }
            let row = &self.phi[i * nc..(i + 1) * nc];
            for k in 0..nc { self.fmode[k] += row[k] * f; }
        }
        let mut heard = (0.0, 0.0);
        for k in 0..nc { self.kick(k, -self.b[k] * self.fmode[k], &mut heard); }
        if zeta != 0.0 {
            for z in 0..nz {
                let fz = self.w_gz[z] * zeta;
                if fz == 0.0 { continue; }
                for k in 0..nh { self.kick(nc + k, -self.zbpc[z * nh + k] * fz, &mut heard); }
            }
        }
        (wire_motion, heard.0, heard.1)
    }

    /// moves mode k by d (the plain loops: `Mirror::push` for the plugin's)
    fn kick(&mut self, k: usize, d: f64, heard: &mut (f64, f64)) {
        let x = d as f32;
        self.q[k] += x; self.v[k] += x; heard.0 += self.gb[k] * d; heard.1 += self.gc[k] * d;
    }

    /// takes the losses and the radiation of `views[view]` into use; the caller updates the coefficients
    fn set_view(&mut self, view: usize) {
        if view == self.view { return; }
        self.view = view;
        let v = &self.views[view];
        self.gamma0.copy_from_slice(&v.gamma); self.gb.copy_from_slice(&v.gb); self.gc.copy_from_slice(&v.gc);
        self.delay_samples = v.delay; self.carry_amp = v.carry_amp;
    }

    fn switch_snares(&mut self, on: bool) {
        if on != self.snares_on {
            self.snares_on = on;
            self.runs.wake();
            self.wire_end = if on { -(self.p.wire_preload + self.p.bed_depth) } else { self.p.wire_gap_off };
            self.update_coeffs(true);
            self.wire_hist = false;
            // the wires come back lying on the head where it is now (it may still be swinging out): its dynamic
            // displacement at the nodes, now and a sample ago
            if on && !self.rest_u.is_empty() {
                let (nc, ns) = (self.nc, self.wc.len() - 1);
                for old in [false, true] {
                    for i in 0..ns { self.wc[i] = (0..nc).map(|k| self.phi[i * nc + k] * (self.q[k] - if old { self.v[k] } else { 0.0 }) as f64).sum(); }
                    for j in 0..self.u.len() {
                        let (l, r, t) = (self.node_li[j], self.node_ri[j], self.node_t[j]);
                        let u = self.rest_u[j] + ((1.0 - t) * self.wc[l] + t * self.wc[r]).max(0.0);
                        if old { self.u1[j] = u } else { self.u[j] = u }
                    }
                }
            }
            // the head's static deflection under the wires comes and goes with them (its vibration goes on)
            let sg = if on { 1.0 } else { -1.0 };
            for i in 0..self.rest_q.len() { self.q[i] += sg * self.rest_q[i]; }
            // (left at the throw-off's gap, 6 mm, with their ends already at the head, the wires were shot into it:
            // +5 to +9 dBFS on the next stroke of any key)
            if !on {
                // the throw-off lifts the wires clear of the head (they are held by the strainer, not left to fall)
                for j in 0..self.u.len() { self.u[j] = self.wire_end; self.u1[j] = self.wire_end; }
            }
        }
    }
}

impl Model for Snare {
    fn strike(&mut self, s: Stroke) {
        let on_hoop = self.rim.is_some() && matches!(s.art, Art::Extra(_));
        let mute = s.art == Art::Muted || s.hand;
        // the palm of a closed rimshot lies on the head
        let palm = if on_hoop && s.art == Art::Extra(1) { self.p.rim.palm } else { 0.0 };
        // the other strokes with the hoop are heard, and lose their sound to the air, in their own way (§10.4)
        let view = (on_hoop && s.art != Art::Extra(1)) as usize;
        if mute != self.mute || self.damped || palm != self.palm || view != self.view {
            self.set_view(view);
            self.mute = mute; self.damped = false; self.palm = palm; self.update_coeffs(true);
        }
        self.hand = !self.hand;
        let (j1, j2) = (self.rand() - 0.5, self.rand() - 0.5);
        let buzz_roll = s.roll_interval > 0.0 && self.p.buzz_force > 0.0 && self.p.roll_r > 0.0;
        // the strike spot by dynamics: r/a `soft` at velocity 49 (p), `loud` at 96 (f), straight between, held outside
        let by_dyn = |soft: f64, loud: f64| soft + (loud - soft) * ((s.vel * 127.0 - 49.0) / (96.0 - 49.0)).clamp(0.0, 1.0);
        // the position at its top (CC 127, the parameter at 1) is Auto: the spot follows each stroke's dynamics (the
        // velocity of a single stroke, the roll's dynamics CC in a roll), in every size (docs/SPEC.md §4b). Just below
        // it is the edge, so that the edge can still be set by hand.
        let auto = s.position >= POSITION_AUTO;
        let r_usual = if buzz_roll { self.p.roll_r } else if auto { by_dyn(self.p.r_auto.0, self.p.r_auto.1) }
            else if self.p.r_soft > 0.0 { by_dyn(self.p.r_soft, self.p.r_loud) } else { self.p.r_usual };
        let pos = if auto { 0.5 } else if s.position > 0.5 { 0.5 + 0.5 * ((s.position - 0.5) / (POSITION_EDGE - 0.5)).min(1.0) } else { s.position };
        let r = (position_to_r(pos, r_usual) + 2.0 * self.p.strike_jitter * j1).clamp(0.0, 0.95);
        let th = if self.hand { self.p.hand_dth } else { -self.p.hand_dth } + 5.0 * self.p.strike_jitter * j2;
        let v = vel_to_speed(s.vel);
        let v = if v > 4.39 && self.p.max_speed < 9.45 { 4.39 * (v / 4.39).powf((self.p.max_speed / 4.39).ln() / (9.45f64 / 4.39).ln()) } else { v };
        let v = if s.in_roll { (v * self.p.roll_speed_scale).min(self.p.roll_max_speed) } else { v };
        let buzz = s.roll_interval > 0.0 && self.p.buzz_force > 0.0 && matches!(s.art, Art::Hit | Art::Muted);
        let v = if buzz && s.in_roll { v * self.p.buzz_speed_scale } else if buzz { v * self.p.buzz_first_scale } else { v };
        let mut c = Contact::from_beater(&s.beater);
        c.mass *= self.p.beater_mass_scale;
        if buzz { c.mass *= self.p.buzz_mass_scale; }
        c.k_c *= self.p.stick_k_scale;
        if on_hoop {
            let r_shot = (position_to_r(pos, self.p.rim.r_shot) + 2.0 * self.p.strike_jitter * j1).clamp(0.0, 0.85);
            self.strike_hoop(s.art, v, r_shot, c, 2.0 * j2);
            return;
        }
        let slot = self.launch(c, r, th, v);
        if buzz {
            // the player presses harder on a harder roll, so that the bounces keep about the same spacing
            // (the flight between bounces lasts 2 v / (F / m)); buzz_v_ref = 0: a fixed force
            let by_speed = if self.p.buzz_v_ref > 0.0 { v / self.p.buzz_v_ref } else { 1.0 };
            let f = self.p.buzz_force * by_speed * (1.0 + 2.0 * self.p.buzz_var * (self.rand() - 0.5));
            let m = &mut self.mallets[slot];
            m.press_left = (self.p.buzz_frac * s.roll_interval * self.sr).max(1.0) as u32;
            m.press_acc = f / m.c.mass;
        }
        if self.p.stick_gain > 0.0 && s.beater.name == "Stick" { self.set_stick(slot); }
    }

    fn set_snares(&mut self, on: bool) { self.switch_snares(on); }

    fn damp(&mut self) {
        if !self.damped { self.damped = true; self.update_coeffs(true); }
    }

    fn silence(&mut self) {
        if self.snares_on && !self.rest_q.is_empty() {
            self.q.copy_from_slice(&self.rest_q);
            self.u.copy_from_slice(&self.rest_u); self.u1.copy_from_slice(&self.rest_u);
            let nn = self.u.len(); self.wd0.copy_from_slice(&self.rest_wd[..nn]); self.wdm1.copy_from_slice(&self.rest_wd[nn..]); self.wire_hist = true;
        } else {
            self.q.fill(0.0);
            for j in 0..self.u.len() { self.u[j] = self.wire_end; self.u1[j] = self.wire_end; }
            self.wire_hist = false;
        }
        for x in self.ylo.iter_mut().chain(self.yz.iter_mut()) { *x = 0.0; }
        for x in self.delay.iter_mut().chain(self.dprev.iter_mut()) { *x = 0.0; }
        for m in self.mallets.iter_mut() { m.active = false; }
        for x in self.fprev.iter_mut() { *x = 0.0; }
        self.sz_exc = 0.0; self.sz_env = 0.0; self.sz_hp.reset(); self.sz_lp.reset();
        self.hi_f = 0.0; self.hi_env = 0.0; self.hi_env2 = 0.0; for f in self.hi_hpf.iter_mut().chain(self.hi_lpf.iter_mut()).chain(self.hi_hpf2.iter_mut()).chain(self.hi_lpf2.iter_mut()) { f.reset(); }
        for x in self.st_q.iter_mut().chain(self.st_q1.iter_mut()).chain(self.st_q2.iter_mut()) { *x = 0.0; }
        for m in self.mallets.iter_mut() { m.stick = false; }
        if let Some(r) = self.rim.as_mut() { r.reset(); }
        self.st_on = false; self.st_hp.reset();
        self.v.fill(0.0); self.jump = (0.0, 0.0);
        // the strain energies of the rest state (the static tension the wires add)
        let (mut eb, mut ec) = (0.0, 0.0);
        for i in 0..self.q.len() { let q2 = (self.q[i] as f64).powi(2); eb += self.kb[i] * q2; ec += self.kc[i] * q2; }
        self.eb = eb; self.ec = ec;
        self.runs.wake(); self.since = 0; self.moving = f64::INFINITY;
        self.sleeping = true;
    }

    fn is_silent(&self) -> bool { self.sleeping }

    fn tick(&mut self) -> f64 {
        if self.sleeping { return 0.0; }
        let dt = self.dt;
        // 1) resonators with the Berger tension of each head
        let (dtb, dtc) = if self.p.berger { (self.c_nl_b * self.eb, self.c_nl_c * self.ec) } else { (0.0, 0.0) };
        // the modes with a part on the snare head come first (see `with_params`)
        let nk = self.nc + self.nh;
        let mut sums = modal::step(&self.runs, nk, &mut self.q, &mut self.v, &self.cf, dtb, dtc, true, false);
        // 1b) the stick's own modes (free step); the tip's deflection 2 Σ q enters the contact below
        if self.st_on {
            let mut e = 0.0f64;
            for k in 0..MAX_MALLETS * ST_MODES {
                let qn = self.st_a1[k] * self.st_q[k] - self.st_a2[k] * self.st_q1[k];
                self.st_q2[k] = self.st_q1[k]; self.st_q1[k] = self.st_q[k]; self.st_q[k] = qn;
                e = e.max((self.st_c[k] * qn).abs());
            }
            if e < 1e-12 && !self.mallets.iter().any(|m| m.active && m.stick) { self.st_on = false; }
        }
        // 2) stick: implicit Hunt–Crossley contact (as the Gran Cassa)
        self.last_force = 0.0;
        let mut any = false;
        let retire = (0.005 * self.sr) as u32;
        for (slot, ms) in self.mallets.iter_mut().enumerate().filter(|(_, m)| m.active) {
            any = true;
            ms.age += 1;
            let k0 = slot * ST_MODES;
            let (tip, gt) = if ms.stick { (2.0 * self.st_q[k0..k0 + ST_MODES].iter().sum::<f64>(), 4.0 * self.st_b[k0..k0 + ST_MODES].iter().sum::<f64>()) } else { (0.0, 0.0) };
            let head = if self.p.rigid_head { 0.0 } else { dot32(&ms.w, &self.q) };
            let (g_w, gt) = if self.p.rigid_head { (0.0, 0.0) } else { (ms.g_w, gt) };
            // the hand presses (buzz roll); when it stops, it lifts the stick off the head
            let press = if ms.press_left > 0 {
                ms.press_left -= 1;
                if ms.press_left == 0 { ms.y_prev = ms.y + self.p.buzz_lift * dt; ms.touched = true; }
                let dy = ms.y - ms.y_prev;
                (ms.press_acc - self.p.buzz_grip_k / ms.c.mass * ms.y) * dt * dt - self.p.buzz_damp * dt * dy
                    - if dy < 0.0 { self.p.buzz_trap * dt * dy } else { 0.0 }
            } else { 0.0 };
            let yfree = 2.0 * ms.y - ms.y_prev + press;
            let dfree = yfree - tip - head;
            let mut force = 0.0;
            if dfree > 0.0 {
                let c = dt * dt / ms.c.mass + g_w + gt;
                force = contact_force(dfree, c, ms.c.k_c, ms.c.alpha, ms.c.lambda, ms.delta_prev, dt, ms.f_now);
            }
            let delta = dfree - (dt * dt / ms.c.mass + if force > 0.0 { g_w + gt } else { 0.0 }) * force;
            ms.f_now = force;
            ms.y_prev = ms.y;
            ms.y = yfree - dt * dt * force / ms.c.mass;
            ms.delta_prev = delta;
            if force > 0.0 {
                ms.touched = true;
                ms.free_for = 0;
                if !self.p.rigid_head { let (sb, sc) = push(&mut self.q, &mut self.v, &self.cf, &ms.w, force); sums.ab += sb; sums.ac += sc; self.runs.wake(); }
                if ms.stick { for k in k0..k0 + ST_MODES { self.st_q[k] += 2.0 * self.st_b[k] * force; } }
                self.last_force += force;
            } else if ms.touched { ms.free_for += 1; }
            if ms.press_left == 0 && (ms.free_for > retire || ms.age as f64 > 0.5 * self.sr) { ms.active = false; }
        }
        // 2b) the stick on the hoop (and the head)
        let mut hoop_out = 0.0;
        if let Some(rim) = self.rim.as_mut().filter(|r| r.active()) {
            any = true;
            self.runs.wake();
            let (f, p, (sb, sc)) = rim.tick(&mut self.q, &mut self.v, &self.cf);
            sums.ab += sb; sums.ac += sc;
            self.last_force += f;
            hoop_out = p;
        }
        if self.last_force > 0.0 { self.contact_samples += 1; self.max_contact_samples = self.max_contact_samples.max(self.contact_samples); }
        else { self.contact_samples = 0; }
        // 3) the snares: each node a point mass on a string, one-sided contact with the snare head (outward = +):
        //    penetration δ = w_head − u; F pushes the node out and the head in. Implicit per node (Jacobi over nodes).
        let (nc, nh) = (self.nc, self.nh);
        let nn = self.p.wire_nodes.max(1);
        let mut wire_motion = 0.0f64;
        self.wire_force = 0.0;
        // snares off: the strainer holds the wires clear of the head (a 6 mm gap): nothing to do
        if nc > 0 && self.snares_on && self.p.wire_cons {
            let (sb, sc);
            (wire_motion, sb, sc) = self.wires_cons(dt);
            sums.ab += sb; sums.ac += sc;
        } else if nc > 0 && self.snares_on {
            for x in self.fmode.iter_mut().chain(self.zf.iter_mut()).chain(self.fc.iter_mut()) { *x = 0.0; }
            // the head at the sampling points (low modes)
            let ns = self.wc.len() - 1;
            match self.fold.as_mut() {
                Some(f) => f.read(&self.q[..nc], &mut self.wc[..ns]),
                None => for i in 0..ns { self.wc[i] = modal::dot_mixed(&self.phi[i * nc..(i + 1) * nc], &self.q[..nc]); }
            }
            let gam = self.p.wire_gamma;
            let damp = (1.0 - gam * dt).max(0.0);
            let (kw, lw) = (self.p.wire_k, self.p.wire_lambda);
            let end = self.wire_end;
            let ddt = dt * dt / self.node_m;
            let nnodes = self.u.len();
            let ng = nnodes / nn;
            let (u, u1, dprev, fc, zf, fprev) = (&mut self.u, &mut self.u1, &mut self.dprev, &mut self.fc, &mut self.zf, &mut self.fprev);
            let mut exc = 0.0;
            let (wc, li, ri, nt, kd, cc, den, zone, sign) = (&self.wc, &self.node_li, &self.node_ri, &self.node_t, &self.node_kd, &self.node_c, &self.node_den, &self.node_zone, &self.node_sign);
            let bed = &self.node_bed;
            let mut wire_force = 0.0;
            for g in 0..ng {
                let base = g * nn;
                let mut uprev_left = end;   // u of the previous node before this step (the string uses the old values)
                for k in 0..nn {
                    let j = base + k;
                    let ul = uprev_left;
                    let ur = if k + 1 == nn { end } else { u[j + 1] };
                    let uj = u[j];
                    let ufree = uj + damp * (uj - u1[j]) + kd[j] * (ul - 2.0 * uj + ur);
                    let (l, r, t) = (li[j], ri[j], nt[j]);
                    let dfree = (1.0 - t) * wc[l] + t * wc[r] + bed[j] - ufree;
                    let mut force = 0.0;
                    if dfree > 0.0 {
                        // linear spring with Hunt–Crossley damping, solved in closed form (the damping factor from the
                        // predicted rate): d = dfree − c F, F = k h d  →  F = k h dfree / (1 + k h c)
                        let c = cc[j];
                        force = if lw == 0.0 { kw * dfree / den[j] } else {
                            let kh = kw * (1.0 + lw * (dfree - dprev[j]) / dt).max(0.0);
                            kh * dfree / (1.0 + kh * c)
                        };
                        dprev[j] = dfree - c * force;
                        fc[l] += (1.0 - t) * force;
                        fc[r] += t * force;
                        zf[zone[j]] += sign[j] * force;
                    } else { dprev[j] = 0.0; }
                    wire_force += force;
                    exc += (force - fprev[j]).max(0.0);
                    fprev[j] = force;
                    uprev_left = uj;
                    u1[j] = uj;
                    let un = ufree + ddt * force;
                    u[j] = un;
                    wire_motion = wire_motion.max((un - uj).abs());
                }
            }
            self.wire_force = wire_force;
            self.sz_exc = exc;
            let mut heard = (0.0, 0.0);
            if let Some(f) = self.fold.as_mut() { heard = f.push(&mut self.q, &mut self.v, &self.cf, 0, &self.fc[..ns]); } else {
                for i in 0..ns {
                    let f = self.fc[i];
                    if f == 0.0 { continue; }
                    let row = &self.phi[i * nc..(i + 1) * nc];
                    let fm = &mut self.fmode[..nc];
                    for k in 0..nc { fm[k] += row[k] * f; }
                }
                for k in 0..nc { self.kick(k, -self.b[k] * self.fmode[k], &mut heard); }
            }
            if let Some(f) = self.zfold.as_mut() {
                if self.p.zone_drive != 1.0 { for z in self.zf.iter_mut() { *z *= self.p.zone_drive; } }
                let (sb, sc) = f.push(&mut self.q, &mut self.v, &self.cf, nc, &self.zf);
                heard.0 += sb; heard.1 += sc;
            } else {
                for z in 0..self.zf.len() {
                    let fz = self.zf[z] * self.p.zone_drive;
                    if fz == 0.0 { continue; }
                    for k in 0..nh { self.kick(nc + k, -self.zbpsi[z * nh + k] * fz, &mut heard); }
                }
            }
            sums.ab += heard.0; sums.ac += heard.1;
        }
        // 4) far-field pressure, the snare head delayed; strain energies for the next sample's tension
        if any || (nc > 0 && self.snares_on) { (sums.eb, sums.ec) = modal::strain(&self.runs, nk, &self.q, &self.cf); }
        self.eb = sums.eb; self.ec = sums.ec;
        let (ab, ac) = (sums.ab + self.jump.0, sums.ac + self.jump.1);
        self.jump = (0.0, 0.0);
        self.delay[self.delay_pos] = ac;
        let x = self.delay_samples;
        let i0 = x as usize; let fr = x - i0 as f64;
        let rd = |k: usize| self.delay[(self.delay_pos + DELAY_LEN - k) % DELAY_LEN];
        let acd = rd(i0) * (1.0 - fr) + rd(i0 + 1) * fr;
        self.delay_pos = (self.delay_pos + 1) % DELAY_LEN;
        let mut y = self.p.out_gain * (ab + self.carry_amp * acd) * self.sr * self.sr;
        y += self.p.out_gain * hoop_out;
        if self.p.sizzle_gain > 0.0 {
            // the rattle: noise under an envelope that each slap of the wires raises (§5.4)
            self.sz_env = self.sz_env * self.sz_k + self.sz_exc;
            self.sz_exc = 0.0;
            self.sz_rng ^= self.sz_rng << 13; self.sz_rng ^= self.sz_rng >> 7; self.sz_rng ^= self.sz_rng << 17;
            let noise = (self.sz_rng >> 11) as f64 / (1u64 << 52) as f64 - 1.0;
            let z = self.sz_lp.tick(self.sz_hp.tick(noise * self.sz_env));
            y += self.p.out_gain * self.p.sizzle_gain * z;
        }
        if self.p.hi_gain > 0.0 || self.p.hi_gain2 > 0.0 {
            // the batter's high bands (§7.10): noise under envelopes raised by each rise of the stick's force
            let rise = (self.last_force - self.hi_f).max(0.0);
            self.hi_f = self.last_force;
            self.hi_env = self.hi_env * self.hi_k + rise;
            self.hi_env2 = self.hi_env2 * self.hi_k2 + rise;
            if self.hi_env > 1e-9 || self.hi_env2 > 1e-9 || rise > 0.0 {
                self.hi_rng ^= self.hi_rng << 13; self.hi_rng ^= self.hi_rng >> 7; self.hi_rng ^= self.hi_rng << 17;
                if self.hi_env > HI_REST || self.hi_env2 > HI_REST {
                    let noise = (self.hi_rng >> 11) as f64 / (1u64 << 52) as f64 - 1.0;
                    // 4th-order band edges (two 2nd-order sections each)
                    let mut a = noise * self.hi_env;
                    for f in self.hi_hpf.iter_mut().chain(self.hi_lpf.iter_mut()) { a = f.tick(a); }
                    let mut b = noise * self.hi_env2;
                    for f in self.hi_hpf2.iter_mut().chain(self.hi_lpf2.iter_mut()) { b = f.tick(b); }
                    y += self.p.out_gain * (self.p.hi_gain * a + self.p.hi_gain2 * b);
                }
            }
        }
        if self.st_on {
            // the stick's sound: −ω² q of each mode (second difference, scaled), a 2nd-order high-pass at 150 Hz (a thin
            // rod hardly radiates below it, ∝ ω³; as the Gran Cassa)
            let mut pt = 0.0;
            for k in 0..MAX_MALLETS * ST_MODES { pt += self.st_c[k] * (self.st_q[k] - 2.0 * self.st_q1[k] + self.st_q2[k]); }
            y += self.st_hp.tick(pt);
        }
        self.since += 1;
        if self.since >= LOOK {
            self.since = 0;
            // while the snares are on, the modes that see them carry the wires' static pull: they stay
            if !any { self.runs.cull32(if self.snares_on { nk } else { 0 }, &mut self.q, &mut self.v, &self.cf); }
            self.moving = self.v.iter().map(|&v| (v as f64).powi(2)).sum();
        }
        if !any && !self.st_on && !self.rest_q.is_empty() && self.moving < 1e-20 && wire_motion < 1e-11 { self.quiet_count += 1; if self.quiet_count > 4096 { self.silence(); } } else { self.quiet_count = 0; }
        y
    }
}

/// A 2nd-order (Butterworth) filter, RBJ form
#[derive(Clone, Copy)]
struct Biquad { b0: f64, b1: f64, b2: f64, a1: f64, a2: f64, x1: f64, x2: f64, y1: f64, y2: f64 }
impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Biquad { b0: b[0] / a[0], b1: b[1] / a[0], b2: b[2] / a[0], a1: a[1] / a[0], a2: a[2] / a[0], x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    fn lowpass(f: f64, sr: f64) -> Self {
        let w = 2.0 * PI * (f / sr).min(0.49); let (c, al) = (w.cos(), w.sin() / std::f64::consts::SQRT_2);
        Self::new([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn highpass(f: f64, sr: f64) -> Self {
        let w = 2.0 * PI * (f / sr).min(0.49); let (c, al) = (w.cos(), w.sin() / std::f64::consts::SQRT_2);
        Self::new([(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x; self.y2 = self.y1; self.y1 = y;
        y
    }
    fn reset(&mut self) { self.x1 = 0.0; self.x2 = 0.0; self.y1 = 0.0; self.y2 = 0.0; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn stroke(vel: f64, art: Art, in_roll: bool) -> Stroke {
        Stroke { art, vel, in_roll, roll_interval: if in_roll { 1.0 / 20.0 } else { 0.0 }, position: 0.5, beater: Kind::Snare.beaters()[0], muffle: false, hand: false }
    }
    /// a snare drum with the snares thrown off
    fn new_off(size: u8) -> Snare { let mut sd = Snare::new(size, SR); sd.set_snares(false); sd }
    fn run(sd: &mut Snare, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| sd.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt() }
    /// energy above 4 kHz relative to all (first difference as a crude high-pass)
    fn hf(x: &[f64]) -> f64 { let d: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect(); rms(&d) / rms(x).max(1e-30) }

    #[test]
    fn louder_strokes_are_louder_and_nothing_clips() {
        for size in 0..2u8 {
            let mut last = 0.0;
            for v in [0.3, 0.6, 1.0] {
                let mut sd = Snare::new(size, SR);
                sd.strike(stroke(v, Art::Hit, false));
                let x = run(&mut sd, 0.5);
                assert!(x.iter().all(|v| v.is_finite()));
                let pk = x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
                assert!(pk > last && pk < 0.95, "size {size} vel {v}: peak {pk}");
                last = pk;
            }
        }
    }

    #[test]
    fn snares_add_high_frequencies_and_shorten_the_ring() {
        let mut on = Snare::new(0, SR); on.strike(stroke(0.7, Art::Hit, false));
        let mut off = new_off(0); off.strike(stroke(0.7, Art::Hit, false));
        let (x, y) = (run(&mut on, 1.0), run(&mut off, 1.0));
        assert!(hf(&x[..4800]) > 2.0 * hf(&y[..4800]), "on {} off {}", hf(&x[..4800]), hf(&y[..4800]));
        let tail = |z: &[f64]| rms(&z[19200..28800]) / rms(&z[..4800]);
        assert!(tail(&x) < tail(&y));
    }

    /// §10: the strokes with the hoop: finite, louder with velocity, below full scale, quiet at the end, and the
    /// stick's place decides the sound: the hoop alone has little of the head's low modes, the closed rimshot rings at the
    /// stick's own bending modes near 1 kHz
    #[test]
    fn strokes_with_the_hoop() {
        let band = |x: &[f64], f0: f64, f1: f64| { // energy by a plain DFT over the first 100 ms, 20 Hz steps
            let x = &x[..4800]; let mut e = 0.0; let mut f = f0;
            while f < f1 { let (mut re, mut im) = (0.0, 0.0); for (i, v) in x.iter().enumerate() { let p = 2.0 * PI * f * i as f64 / SR; re += v * p.cos(); im += v * p.sin(); } e += re * re + im * im; f += 20.0; }
            e };
        for size in 0..2u8 {
            let mut sd = Snare::new(size, SR);
            let mut low = vec![];
            for art in [Art::Extra(0), Art::Extra(3), Art::Extra(1), Art::Extra(2)] {
                let mut last = 0.0;
                for v in [0.3, 0.6, 1.0] {
                    sd.silence();
                    sd.strike(stroke(v, art, false));
                    let x = run(&mut sd, 0.6);
                    let pk = x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
                    assert!(x.iter().all(|v| v.is_finite()) && pk > last && pk < 0.95, "size {size} {art:?} vel {v}: peak {pk}");
                    assert!(rms(&x[24000..]) < 0.05 * rms(&x[..4800]), "size {size} {art:?} vel {v}: still loud after 0.5 s");
                    last = pk;
                    if v == 0.6 { low.push((band(&x, 150.0, 600.0), band(&x, 900.0, 1200.0), band(&x, 2500.0, 6000.0))); }
                }
            }
            assert!(low[0].0 > 10.0 * low[1].0, "rimshot: the head sounds, unlike with the hoop alone");
            assert!(low[1].2 > 10.0 * low[1].0, "hoop alone: no head");
            assert!(low[2].1 / low[2].0 > 2.0 * low[0].1 / low[0].0, "closed rimshot: the stick's second mode over the head, more than in an open one");
            assert!(low[3].0 > low[1].0, "stick on stick: the head sounds more than with the hoop alone");
            // every kind of stroke right after another, and a stop
            for (i, art) in [Art::Extra(1), Art::Hit, Art::Extra(0), Art::Hit, Art::Extra(3), Art::Extra(2), Art::Extra(1), Art::Muted, Art::Extra(2), Art::Extra(3)].into_iter().cycle().take(40).enumerate() {
                // the snares go off and on in between, the hand lies on every third stroke
                sd.set_snares(i % 5 != 3);
                sd.strike(Stroke { hand: i % 3 == 0, ..stroke(1.0, art, false) });
                assert!(run(&mut sd, 0.004 + 0.003 * (i % 7) as f64).iter().all(|v| v.abs() < 2.0), "stroke {i} {art:?}");
            }
            let mut n = 0;
            while !sd.is_silent() && n < 12 * SR as usize { sd.tick(); n += 1; }
            assert!(sd.is_silent(), "goes back to sleep");
        }
    }

    /// throwing the snares off and laying them back on, with the drum at rest or ringing after any stroke, makes no blow
    /// of its own: a drum at rest stays silent; under a ringing one the output does not jump at the switch, and what follows
    /// stays near the stroke's own level. (Wires laid on the head within 20 ms of a stroke, while it swings widest, rattle
    /// harder than wires that lay there all along: up to 1.27 times the stroke's peak, 2 to 14 ms after the switch.)
    #[test]
    fn switching_the_snares_makes_no_blow() {
        let peak = |x: Vec<f64>| x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
        for size in 0..2u8 {
            let mut sd = Snare::new(size, SR);
            for on in [false, true, false, true] { sd.set_snares(on); assert!(sd.is_silent()); assert_eq!(peak(run(&mut sd, 0.05)), 0.0); }
            for art in [Art::Hit, Art::Muted, Art::Extra(0), Art::Extra(1), Art::Extra(2), Art::Extra(3)] {
                let whole = |on: bool| { let mut sd = Snare::new(size, SR); sd.set_snares(on); sd.strike(stroke(0.9, art, false)); peak(run(&mut sd, 0.2)) };
                let hit = whole(true).max(whole(false));
                let jump = |x: &[f64]| x.windows(2).fold(0.0f64, |m, w| m.max((w[1] - w[0]).abs()));
                for first in [true, false] { for after in [0.003, 0.02, 0.05, 0.4] {
                let mut sd = Snare::new(size, SR); sd.set_snares(first);
                sd.strike(stroke(0.9, art, false));
                let mut x = run(&mut sd, after);
                let n = x.len();
                sd.set_snares(!first);
                x.extend(run(&mut sd, 0.2));
                let (at, own) = (jump(&x[n - 1..n + 3]), jump(&x[..n]));
                assert!(at <= own, "size {size} {art:?} on {first}, switched after {after} s: a step of {at}, the stroke's own {own}");
                let sw = peak(x.split_off(n));
                assert!(sw <= 1.35 * hit, "size {size} {art:?} on {first}, switched after {after} s: {sw} after a stroke of {hit}");
                sd.set_snares(first);
                sd.strike(stroke(0.4, Art::Hit, false));
                let next = peak(run(&mut sd, 0.3));
                assert!(next < 0.35, "size {size} {art:?} on {first}, {after} s: the next stroke {next}");
            } } }
        }
    }

    #[test]
    fn damp_shortens_the_sound_and_silence_returns_to_rest() {
        let mut a = new_off(1); a.strike(stroke(0.8, Art::Hit, false));
        let mut b = new_off(1); b.strike(stroke(0.8, Art::Hit, false));
        run(&mut a, 0.05); run(&mut b, 0.05);
        b.damp();
        assert!(rms(&run(&mut b, 0.3)) < 0.5 * rms(&run(&mut a, 0.3)));
        b.silence();
        assert_eq!(b.tick(), 0.0);
    }

    #[test]
    fn roll_is_stable() {
        let mut sd = Snare::new(1, SR);
        let mut peak = 0.0f64;
        for k in 0..60 {
            sd.strike(stroke(1.0, Art::Hit, k > 0));
            for v in run(&mut sd, 1.0 / 20.0) { assert!(v.is_finite()); peak = peak.max(v.abs()); }
        }
        assert!(peak < 1.0, "roll peak {peak}");
    }

    /// With every loss off and the wires' contact keeping energy (wire_cons), the energy the time-stepping keeps does
    /// not change once the stick has left: snares off, on, on over snare beds, and after a buzz roll (docs/SNARE.md §7.14)
    #[test]
    fn lossless_wires_keep_energy() {
        let lossless = |bed: f64| Params { gamma_int: 0.0, gamma_int_f: 0.0, gamma_rad_cap: 0.0, wire_gamma: 0.0, wire_hi_gamma: 0.0,
            shell_mobility: 0.0, wire_cons: true, bed_depth: bed, wire_preload: if bed > 0.0 { 0.0 } else { 1.5e-4 }, ..Params::default() };
        let total = |sd: &Snare| { let (a, b, c) = sd.energies_scheme(320.0); a + b + c };
        for (name, bed, snares, roll) in [("off", 0.0, false, false), ("on", 0.0, true, false), ("beds", 1.0e-3, true, false), ("roll", 0.0, true, true)] {
            let art = Art::Hit;
            for size in 0..3u8 {
                let mut sd = Snare::with_params(size, SR, lossless(bed));
                sd.set_snares(snares);
                if roll {
                    for k in 0..8 { sd.strike(stroke(0.6, art, k > 0)); run(&mut sd, 1.0 / 20.0); }
                } else { sd.strike(stroke(0.7, art, false)); }
                run(&mut sd, 0.06);
                let e0 = total(&sd);
                let x = run(&mut sd, 0.3);
                assert!(x.iter().all(|v| v.is_finite()));
                let e1 = total(&sd);
                assert!(e0 > 0.0 && ((e1 - e0) / e0).abs() < 2e-3, "{name} size {size}: {e0:e} → {e1:e}");
            }
        }
    }

    #[test]
    fn position_top_is_auto_and_below_it_is_the_edge() {
        let hit = |size: u8, vel: f64, pos: f64| { let mut sd = new_off(size); sd.strike(Stroke { position: pos, ..stroke(vel, Art::Hit, false) }); run(&mut sd, 0.1) };
        // 6.5": the default already follows the dynamics, so Auto is the same sound
        for vel in [0.35, 0.6, 0.85] { assert_eq!(hit(1, vel, 0.5), hit(1, vel, 1.0)); }
        // 5": Auto moves the spot (a soft stroke goes to the rim side), and just below Auto is the hand-set edge
        let (normal, auto, edge) = (hit(0, 0.35, 0.5), hit(0, 0.35, 1.0), hit(0, 0.35, POSITION_EDGE));
        assert_ne!(normal, auto); assert_ne!(auto, edge);
        assert_eq!(edge, hit(0, 0.35, 126.0 / 127.0));
    }

    #[test]
    fn lowest_mode_matches_the_references() {
        // the strongest peak of each snares-off reference (docs/SNARE.md §3): 236, 222, 262 Hz
        for (size, f_ref) in [(0u8, 236.0), (1, 222.0), (2, 262.0)] {
            let sd = Snare::new(size, SR);
            let f0 = (0..sd.n_modes()).map(|i| sd.mode_info(i).1).fold(f64::INFINITY, f64::min);
            // the 13" piccolo comes out +4.3 % from its tuning alone (docs/SNARE.md §3)
            assert!((f0 / f_ref - 1.0).abs() < 0.05, "size {size}: {f0} Hz");
        }
    }
}
