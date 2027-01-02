//! Gran Cassa: physical model by modal synthesis. Every equation and value is explained, with its source and class
//! (A physical / A' numerical / B from a physical model / C owner's ear / D provisional), in docs/GRAN_CASSA.md.
//!
//! - Low modes (m <= M_MAX): the coupled modes of batter head + carry head + the air inside the shell and outside,
//!   from the zero-fit model analysis/gc_modes.py (table `gran_cassa_table`). Frequencies, radiation losses and the
//!   shapes on both heads come from there.
//! - Higher modes: the batter head alone, ideal membrane modes with the evanescent air mass on both sides.
//! - Strike: implicit Hunt–Crossley contact with a Hertz contact filter (as physical-timpani), a mallet pool for rolls.
//! - Tension modulation (Berger) per head, diagonal in the modes.
//! - Output: far-field pressure of the two heads (Rayleigh integral at the listener's angle), the carry head delayed.
//!
//! `build` (new) allocates; `strike` / `damp` / `tick` never allocate or lock.

use crate::bessel;
use crate::gran_cassa_table::{self as tab, TabSize, NB};
use crate::keymap::Art;
use crate::kind::{Beater, Kind};
use crate::modal::{self, contact_force, dot32, push, Coeffs, Runs, CHUNK};
use crate::model::{Model, Stroke};
use std::f64::consts::PI;

/// modes each neighbour lends (docs/TOMTOM.md §10)
const SY: usize = 4;

pub(crate) const NR: usize = 256;
pub const MAX_MALLETS: usize = 24;
/// F/F#: the knock's local modes of the hoop (Hz; from the owner's second recording, D)
/// bending modes per Rute twig
const TW_MODES: usize = 20;
/// in-plane bending modes of the hoop (n = 2 ..= HOOP_MODES + 1)
const HOOP_MODES: usize = 14;
/// A': a mode whose own sound is below this level (1 = full scale, −150 dB) and whose motion is below this many metres
/// is taken to be at rest until the next blow; looked at every `LOOK` samples
pub(crate) const REST_LEVEL: f64 = 3.0e-8;
pub(crate) const REST_M: f64 = 1.0e-10;
/// A delayed beater is put in its place above the head this many samples before it lands
const PLACE: u32 = 4;
pub(crate) const LOOK: u32 = 64;
/// A': the tension of the stretched heads is left out while it moves no mode's pitch by more than this fraction
const TENSION_MIN: f64 = 1.0e-8;
const RHO_AIR: f64 = 1.2;
const C_AIR: f64 = 343.0;
const DELAY_LEN: usize = 128;
/// Listener distances (m) at which each mode's near field is computed (docs/SPEC.md §4g); between them, linear.
const NEAR_D: [f64; 9] = [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
/// the distance the sound was fitted at (the owner's close recordings, played at 1 m): its near field is the reference
const NEAR_FIT: usize = 0;
/// near field only for modes up to this k_eff·a
/// The far set is scaled to the 1 m gains' weight of the modes below this (Hz).
const FAR_NORM_HZ: f64 = 500.0;
const NEAR_KA_MAX: f64 = 30.0;

/// What makes one two-headed drum differ from another in the table-driven part: the table of coupled modes (one entry
/// per size preset) and the head's material. The Gran Cassa and the Tomtom (src/tomtom.rs) share this engine.
pub struct Spec {
    pub kind: Kind,
    pub sizes: &'static [TabSize],
    /// head: mass per area (kg/m²) and thickness (m)
    pub sigma: f64,
    pub h_head: f64,
    /// highest m in the table
    pub m_max: usize,
}

pub const GRAN_CASSA: Spec = Spec { kind: Kind::GranCassa, sizes: &tab::SIZES, sigma: tab::SIGMA, h_head: tab::H_HEAD, m_max: tab::M_MAX };

/// Values that are not part of the table. Classes as in docs/GRAN_CASSA.md §8.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// A': higher batter modes up to this Bessel zero (100: a wood stick rings the edge of a lower one, docs §7.43)
    pub j_max: f64,
    /// A': highest angular order of the higher batter modes
    pub m_hi: usize,
    /// A': the batter modes above `j_max` felt by the beater as a spring at the contact (their static compliance, docs
    /// GRAN_CASSA.md §7.42). Without it a hard beater meets a head that is too stiff there and starts with a spike.
    /// Only for a beater as small as `small_x` says (the others keep the contact they had before, §7.44).
    pub residual: bool,
    /// A': the higher batter modes below this Bessel zero come first in the list, the rest up to `j_max` after them
    /// (the Gran Cassa's j_max until 2027-01-02, docs §7.43). The two groups are not mixed with each other (§6.4), and
    /// only a small beater (`small_x`) sets the second group ringing and feels it: the others sound, and cost, as
    /// with j_max = j_first (§7.44)
    pub j_first: f64,
    /// A': a beater is small when its contact radius × j_first / a is below this (the patch's Hertz weight at the first
    /// mode of the second group still ≳ 0.65): the wood stick (0.8–1.0); felt, hard felt and the Rute's twigs are ≥ 3.7
    pub small_x: f64,
    /// D (physical-timpani's fit to a timpani head): internal loss γ_int + γ_f (f/1 kHz)^p, 1/s
    pub gamma_int: f64,
    pub gamma_int_f: f64,
    pub gamma_int_exp: f64,
    /// only the table's modes up to this m (a neighbour needs m = 0 only: docs/TOMTOM.md §10)
    pub table_m_max: usize,
    /// extra loss (1/s) of the table's axisymmetric modes (m = 0), which push the whole drum: lost to its mount (0 = off)
    pub gamma_m0: f64,
    /// D (fitted, docs §7.39): effective in-plane stiffness of the mounted head for the tension modulation (Mylar alone ≈ 4.5e9)
    pub e_mod: f64,
    pub poisson: f64,
    /// D: listener direction, angle from the batter head's axis and azimuth (rad)
    pub listener_theta: f64,
    pub listener_phi: f64,
    /// D: listener distance from the batter head's centre (m); 0 = far field. At a finite distance the two heads are
    /// at different distances, so their pressures get different 1/R (the dipole's near field, docs §6)
    pub listener_r: f64,
    /// D: the hand on the batter head (muted strokes): two discs at r/a, θ = π ± dθ, radius, mass per area, damping per area
    pub mute_r: f64,
    pub mute_dth: f64,
    pub mute_radius: f64,
    pub mute_rho: f64,
    pub mute_c: f64,
    /// D: stiffness per area of the hand (the hand holds the head back: raises the modes it touches)
    pub mute_k: f64,
    /// Rute: radiated sound of the twigs' own bending vibration (class D gain; the modes are from beam theory)
    pub twig_gain: f64,
    /// the same, for the twigs on the rim (D: fitted separately; on the head the twigs' high band is kept where the
    /// owner judged it not metallic)
    pub twig_gain_rim: f64,
    /// Rute: loss factor of the twigs (birch)
    pub twig_eta: f64,
    /// Rute: time over which the twigs land (s)
    pub twig_spread_s: f64,
    /// the same on the rim (s, D)
    pub rim_twig_spread_s: f64,
    /// Rute: below the twig's coincidence frequency its bending modes radiate poorly (acoustic short circuit between
    /// neighbouring antinodes); radiation efficiency σ ≈ (f/fc)^exp up to fc (Wallace 1972, baffled beam), D
    pub twig_sigma_exp: f64,
    /// Rute: later light impacts of single twigs (twigs that land late, bounce, or slap each other): number,
    /// mean time after the stroke (s, exponential), and speed relative to the stroke (D, fitted to the owner's
    /// recording: a train of separate clicks over ~70 ms, −12..−25 dB under the first)
    pub twig_bounces: usize,
    /// Rute on the head: hardness (0..1) and contact radius (mm) of one twig group's contact. The radius is the
    /// footprint over which a group of twigs lands (pressure filter, as for the mallets): 50 mm puts the head's low
    /// modes over its 300–500 Hz modes as in the owner's recording (D)
    pub twig_hardness: f64,
    pub twig_radius_mm: f64,
    pub twig_bounce_s: f64,
    /// Rute: after the stroke the twigs slap each other (a Poisson train of small impulses into the twigs'
    /// modes, `rattle_rate` per second, size ∝ stroke speed × `rattle_rim` / `rattle_head`, decaying with
    /// `rattle_tau` s). D: fitted to the owner's recordings (a noise-like tail over ~0.4 s, not separate clicks)
    pub rattle_rate: f64,
    pub rattle_tau: f64,
    pub rattle_rim: f64,
    pub rattle_head: f64,
    /// F/F#: most twigs reach the hoop within the first ~10 ms: a dense burst of the same impulses, `rim_burst` ×
    /// the rattle's size at the start, decaying with `rim_burst_tau` s (D)
    pub rim_burst: f64,
    pub rim_burst_tau: f64,
    pub twig_bounce_v: f64,
    /// Rute on the rim: the late impacts' speed falls with this time constant (s); on the head they keep their
    /// speed (D: fitted to the owner's recordings, which show the rim's high band fading smoothly)
    pub rim_bounce_tau: f64,
    /// Rute: number of separate contacts (groups of twigs)
    pub twigs: usize,
    /// Rute: level of the whole stroke (amplitude ×; D: owner's choice, a Rute at f about 6 dB below hard felt at f)
    pub rute_level: f64,
    /// F/F# with a beater (not the Rute): level of the whole stroke (amplitude ×; D: as loud as the Rute at f)
    pub rim_stick_level: f64,
    /// F/F# (the hoop), every beater: × this on top of rute_level / rim_stick_level. The Rute on the hoop is very
    /// peaky (crest 25.6 dB, the recordings 22.6–24.5): at the RMS the owner chose (§7.24) its 127 stroke peaked at
    /// +13.7 dBFS where a felt hit is −2.8. −15.5 dB keeps every key at 127 under 0 dBFS (owner 2026-12-19: no
    /// clipping); the stick on the hoop keeps its level against the Rute on the hoop. D.
    pub rim_level: f64,
    /// F/F# (rim): fraction of the force on the hoop that reaches the head at its edge (D)
    pub rim_couple: f64,
    /// Radius (fraction of the head's) at which the hoop's force reaches the head.
    pub rim_couple_r: f64,
    /// A blow on the hoop also moves the head's whole edge (hoop, shell and head move together): the axisymmetric
    /// modes are driven by their mean over the head, times this (0 = off).
    pub rim_piston: f64,
    /// F/F# with the Rute: effective mass of a twig's tip on the hoop (kg; ≈ 0.24 × 1.1 g twig)
    pub rim_tip_mass: f64,
    /// F/F# with the Rute: hardness (0..1) of a twig's tip on the hoop (D)
    pub rim_twig_hardness: f64,
    /// F/F#: the wooden hoop's in-plane bending modes (ring, n = 2..): radiated gain (D) and loss factor
    pub hoop_gain: f64,
    pub hoop_eta: f64,
    /// hoop's radial thickness (m, D) and the power of ω in its radiated pressure (3 = like the twigs)
    pub hoop_h: f64,
    /// the tension rods and the head hold the hoop: an elastic foundation (Winkler) that lifts the low bending
    /// modes to about this frequency (Hz; D)
    pub hoop_found_hz: f64,
    /// radiated pressure ∝ ω^hoop_rad_exp · q (D)
    pub hoop_rad_exp: f64,
    /// the hoop's material and axial width: Young's modulus (Pa), density (kg/m³), width (m). The Gran Cassa's wooden
    /// hoop: maple 12 GPa, 700 kg/m³, 50 mm (D)
    pub hoop_e: f64,
    pub hoop_rho: f64,
    pub hoop_b: f64,
    /// The shell (a wooden cylinder between the two bearing edges), struck from the side (Tomtom's G/G#): its modes
    /// from Donnell's shell theory with simply supported ends (the bearing edges under the heads), the first axial half
    /// wave, n = 2.. around: Young's modulus around the shell (Pa), density, wall thickness (m), Poisson's ratio, loss
    /// factor; radiated gain (0 = no shell, as the Gran Cassa) and the power of ω in its radiated pressure
    pub shell_gain: f64,
    pub shell_e: f64,
    pub shell_rho: f64,
    pub shell_h: f64,
    pub shell_nu: f64,
    pub shell_eta: f64,
    pub shell_rad_exp: f64,
    /// a blow on the shell: fraction of its force that reaches the heads' edges (D)
    pub shell_couple: f64,
    /// F/F#: the ring of the wood where the hoop is struck: six modes at the lines of the owner's single rim stroke
    /// that the hoop's own modes do not give (`knock_hz`; 149 Hz and its multiples ring for ~0.4 s, so the source is
    /// probably more than the struck spot: guess), loss factor and radiated gain (D)
    pub knock_eta: f64,
    pub knock_gain: f64,
    pub knock_hz: [f64; 6],
    /// Muffle (a cloth or felt pad left on the batter head, per-slot switch): disc at r/a, θ = π, radius (m),
    /// mass per area, damping per area; and the same on the carry head as a fraction (0 = batter only)
    pub muffle: bool,
    pub muff_r: f64,
    pub muff_radius: f64,
    pub muff_rho: f64,
    pub muff_c: f64,
    pub muff_carry: f64,
    /// D: the same patch on the carry head (the knee or the other hand), as a fraction of the batter's
    pub mute_carry: f64,
    /// D: the damp (both hands, both heads)
    pub damp_radius: f64,
    pub damp_c: f64,
    /// D: splitting of each degenerate pair (cos/sin, m >= 1) by non-uniform tension: relative spread, 0 = ideal head
    pub pair_split: f64,
    /// D: mode mixing by non-uniform tension (relative rms of the tension's irregular part). Each mode borrows the
    /// shapes of its neighbours in frequency (first-order perturbation, c_nm = δ·u_nm·ω_n² / (ω_n² − ω_m²), |c| ≤ 0.7),
    /// so modes that the strike or the radiation would miss on an ideal head are heard. 0 = ideal head. docs §6.4
    pub mix: f64,
    /// D: the irregularity is smooth (correlation length ℓ), so modes much finer than ℓ average it out: the mixing is
    /// weighted by 1 / (1 + (f / mix_fc)²), mix_fc = c_membrane / (2π ℓ). 0 = no limit
    pub mix_fc: f64,
    /// D: largest |c_nm| (near-degenerate modes, where first-order perturbation fails, mix at most this much)
    pub mix_cap: f64,
    /// D: r/a of the usual strike spot (strike position 0.5)
    pub r_usual: f64,
    /// D: the two hands strike at θ = ±hand_dth (rolls alternate them)
    pub hand_dth: f64,
    /// D: stroke-to-stroke scatter of the strike point (± r/a, ± 2.5× this in θ)
    pub strike_jitter: f64,
    /// D (fitted to recordings, docs §7.4): the mass that takes part in the impact / the beater preset's mass
    pub beater_mass_scale: f64,
    /// C (fitted to roll.wav, §7.31): in a roll (2nd stroke on) the contact does not see the head's motion below this
    /// frequency (Hz): the hand carries the beater along with the slow swing of the head instead of the beater landing
    /// on it as a free mass. 0 = off.
    pub roll_follow_hz: f64,
    /// In a roll the beater cannot come down faster than the player's lift allows at the roll's rate (as
    /// physical-timpani's roll_lift_m): about 2 × lift × rate, 2 × 0.15 m × 14 /s ≈ 4.2 m/s (the speed of velocity
    /// ≈ 113). Without it a 127 roll struck at the 9.45 m/s of a single fff stroke 14 times a second and built up to
    /// +28 dBFS (owner 2026-12-19: clipped below velocity 100). Class D (the lift is a guess).
    pub roll_max_speed: f64,
    /// Roll strokes (2nd on) at this × the speed of a single stroke at the same velocity. The head rings long, so a roll
    /// builds up: at the same speed its peak was ~15 dB over a single stroke's. 0.25 brings the loudest roll (CC11 127)
    /// to ~3 dB over the loudest single stroke, as the owner chose (2026-12-20, "単打より少し大きい程度に"; the timpani's
    /// roll and hit are about equal). roll.wav (§7.31, fitted at velocity 70 before) now matches CC11 ≈ 111. D.
    pub roll_speed_scale: f64,
    /// The fff stroke's speed (m/s); between ff (110) and fff (120) the speed rises to this. physical-timpani's table reaches 9.45 m/s at velocity 120 (fitted to
    /// timpani fff takes, a light mallet); on this head with a heavy beater that bent the pitch of the lowest mode down by
    /// 44 % (38.5 → 26.7 Hz, 36") after the stroke (owner 2026-12-20: "変な高いポヨーン"). D: A/B candidates.
    pub max_speed: f64,
    /// Tomtom F (rimshot): the stick lands on the head at r/a `rimshot_r` and on the hoop at once; `rimshot_share` of
    /// its effective mass is behind the head contact, the rest behind the hoop's (D). The hoop part's level (× on the
    /// stroke, as `rim_stick_level`) and the shell stroke's (Tomtom G) level (D)
    pub rimshot_r: f64,
    pub rimshot_share: f64,
    pub rimshot_hoop_level: f64,
    pub shell_level: f64,
    /// A wooden stick's own bending vibration (the "click" of the stick, Tomtom with the Stick): a free–free rod of
    /// length `stick_len`, diameter `stick_d`, Young's modulus `stick_e`, density `stick_rho`, loss factor `stick_eta`
    /// (hickory: Wood Handbook), struck at its tip; radiated like the Rute's twigs with gain `stick_gain` (0 = off, D)
    pub stick_gain: f64,
    pub stick_len: f64,
    pub stick_d: f64,
    pub stick_e: f64,
    pub stick_rho: f64,
    pub stick_eta: f64,
    /// the stick's modes above this (Hz) are left out
    pub stick_f_max: f64,
    /// level only
    pub out_gain: f64,
    pub berger: bool,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            j_max: 100.0, m_hi: 40, residual: true, j_first: 70.0, small_x: 2.0,
            // N4 (owner's choice 2026-12-18, docs §7.8): losses, strike spot, two hands, listener, mode mixing
            gamma_int: 0.7, gamma_int_f: 6.0, gamma_int_exp: 0.8, table_m_max: usize::MAX, gamma_m0: 0.0,
            e_mod: 1.5e9, poisson: 0.38,
            listener_theta: 30f64.to_radians(), listener_phi: 1.0, listener_r: 1.0,
            mute_r: 0.7, mute_dth: 0.5, mute_radius: 0.08, mute_rho: 1.0, mute_c: 100.0, mute_k: 3.0e5, mute_carry: 0.0,
            twig_gain: 3.0e-11, twig_gain_rim: 6.0e-11, twig_eta: 0.02, twig_spread_s: 0.001, rim_twig_spread_s: 0.004, twig_sigma_exp: 2.0, twigs: 6, rute_level: 3.69, rim_stick_level: 0.081, rim_level: 0.168, rim_couple: 0.05, rim_couple_r: 0.97, rim_piston: 2.0, muffle: false, muff_r: 0.6, muff_radius: 0.2, muff_rho: 0.2, muff_c: 80.0, muff_carry: 0.0, rim_tip_mass: 3.0e-5, rim_twig_hardness: 1.0, hoop_gain: 1.0, hoop_eta: 0.004, hoop_h: 0.017, hoop_found_hz: 285.0, hoop_rad_exp: 1.0, hoop_e: 12.0e9, hoop_rho: 700.0, hoop_b: 0.05, shell_gain: 0.0, shell_e: 6.5e9, shell_rho: 700.0, shell_h: 0.006, shell_nu: 0.3, shell_eta: 0.015, shell_rad_exp: 1.0, shell_couple: 0.0, knock_eta: 0.01, knock_gain: 1.0e-4, knock_hz: [149.0, 450.0, 474.0, 600.0, 1152.0, 1268.0], twig_bounces: 18, twig_hardness: 1.0, twig_radius_mm: 50.0, twig_bounce_s: 0.05, rattle_rate: 3000.0, rattle_tau: 0.09, rattle_rim: 0.03, rattle_head: 0.0, rim_burst: 10.0, rim_burst_tau: 0.025, twig_bounce_v: 0.3, rim_bounce_tau: 0.1,
            damp_radius: 0.10, damp_c: 300.0,
            pair_split: 0.012, mix: 0.02, mix_fc: 0.0, mix_cap: 0.4, r_usual: 0.3, hand_dth: 0.35, strike_jitter: 0.02, beater_mass_scale: 1.0, roll_follow_hz: 40.0, roll_max_speed: 4.2, roll_speed_scale: 0.25, max_speed: 6.0, rimshot_r: 0.93, rimshot_share: 0.5, rimshot_hoop_level: 1.0, shell_level: 1.0, stick_gain: 0.0, stick_len: 0.41, stick_d: 0.0145, stick_e: 15.0e9, stick_rho: 820.0, stick_eta: 0.01, stick_f_max: 16000.0, out_gain: 4.44e-2, berger: true,
        }
    }
}

/// The contact law of a beater (docs/GRAN_CASSA.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Contact { pub mass: f64, pub k_c: f64, pub alpha: f64, pub lambda: f64, pub r_c: f64 }

impl Contact {
    /// From a beater preset (hardness 0..1, mass, contact radius). Class D mapping: exponent 3.0 (soft felt) .. 1.5
    /// (Hertz, hard), force at 3 mm compression 5 N (h = 0) .. 500 N (h = 1).
    pub fn from_beater(b: &Beater) -> Contact {
        let h = b.hardness.clamp(0.0, 1.0);
        let alpha = 3.0 - 1.5 * h;
        let f3 = 10f64.powf(0.7 + 2.0 * h);
        Contact { mass: (b.mass_g * 1e-3).max(1e-3), k_c: f3 / (3e-3f64).powf(alpha), alpha, lambda: 0.5, r_c: (b.radius_mm * 1e-3).max(1e-4) }
    }
}

/// Stroke speed (m/s) from velocity 0..1: physical-timpani's curve (fitted there to timpani recordings, 40/70/90/110/120
/// → 0.90/1.24/3.09/4.39/9.45 m/s, log-linear between; above 120 held). Below 40 it goes on with the 40–70 slope in
/// log-log, as physical-timpani's `vel_to_speed_at` (before 2026-12-20 it went on log-linear in velocity, so velocity 1
/// was still 0.59 m/s and the softest stroke only 10 dB under velocity 76; the timpani's is 53 dB). Class D here.
pub fn vel_to_speed(vel: f64) -> f64 {
    const P: [(f64, f64); 5] = [(40.0, 0.90), (70.0, 1.24), (90.0, 3.09), (110.0, 4.39), (120.0, 9.45)];
    let x = vel.clamp(0.0, 1.0) * 127.0;
    if x >= P[4].0 { return P[4].1; }
    if x <= P[0].0 {
        let b = (P[1].1 / P[0].1).ln() / (P[1].0 / P[0].0).ln();
        return (P[0].1 * (x.max(0.127) / P[0].0).powf(b)).max(0.05);
    }
    let k = (0..4).find(|&k| x <= P[k + 1].0).unwrap();
    let (x0, y0) = P[k]; let (x1, y1) = P[k + 1];
    (y0.ln() + (y1.ln() - y0.ln()) * (x - x0) / (x1 - x0)).exp().max(0.05)
}

/// Strike position 0 (centre) .. 0.5 (the usual spot, r/a = `r_usual`) .. 1 (near the rim, r/a 0.9) → r/a.
pub fn position_to_r(p: f64, r_usual: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    if p <= 0.5 { 2.0 * p * r_usual } else { r_usual + (0.9 - r_usual) * 2.0 * (p - 0.5) }
}

/// The Hertz contact filter: Fourier–Bessel transform of a pressure ∝ sqrt(1 − ρ²/r_c²) (physical-timpani §6.1).
pub fn hertz_filter(x: f64) -> f64 {
    if x < 1e-3 { return 1.0; }
    3.0 * (x.sin() - x * x.cos()) / (x * x * x)
}

#[derive(Clone)]
struct Mallet {
    active: bool,
    c: Contact,
    w: Vec<f32>,
    g_w: f64,
    /// the residual compliance at this mallet's contact (m/N)
    g_res: f64,
    /// the modes it meets: w[nw..] are 0 (all for a small beater, else those of the first group, docs §7.44)
    nw: usize,
    y: f64,
    y_prev: f64,
    delta_prev: f64,
    touched: bool,
    age: u32,
    land_at: u32,
    free_for: u32,
    /// a Rute twig: its bending modes ring (bank of this slot)
    twig: bool,
    /// on the rim (a rigid hoop): the contact does not see the head
    rigid: bool,
    /// level: the force reaches the head, hoop and knock × g, and the contact sees the head's motion ÷ g
    /// (the stroke's sound is scaled by g and keeps its shape; `rute_level`, `rim_stick_level`)
    g: f64,
    /// place of the stroke: r/a, and its angle (also for the hoop's modes); `ready`: `w` and `g_w` are those of this place
    r: f64,
    th: f64,
    ready: bool,
    /// on the shell (with `rigid`): the force drives the shell's modes instead of the hoop's
    shell: bool,
    /// a roll stroke: the contact ignores the head's modes below `roll_follow_hz`
    follow: bool,
    /// the contact force in the last sample (N)
    f: f64,
}

/// How much of each mode a beater meets (`w`, by mode), worked out before its stroke, a little in every sample: for a
/// Tomtom that is 0.6 ms of work, a quarter of a block of 128 samples, that would all fall into the moment of the blow.
/// The next stroke is taken to be like the last one, with the spot that the player's scatter gives it; if it is another
/// one after all, this is thrown away and worked out in the stroke, with the same result.
struct Ahead {
    /// r/a and θ of the spot, the beater's contact radius; None: nothing to do
    key: Option<Spot>,
    /// the modes' own values at the spot, the same in the order of frequency (what `mix_row` reads), the mixed values
    own: Vec<f64>, by_f: Vec<f32>, w: Vec<f64>,
    /// the steps done: modes looked up, then rows mixed
    own_done: usize, mixed: usize,
}
#[derive(Clone, Copy, PartialEq)]
struct Spot { r: f64, th: f64, r_c: f64 }
/// Samples between a stroke and the work on the next one (its own contact is over by then), and the work done per sample
const AHEAD_AFTER: u32 = 480;
const AHEAD_MODES: usize = 32;
const AHEAD_COEFS: usize = 1024;

pub struct GranCassa {
    /// for the next stroke: a rimshot needs two spots. `ahead_in`: samples until the work on them goes on
    ahead: [Ahead; 2], ahead_in: u32,
    pub p: Params,
    /// which drum (Gran Cassa or Tomtom): the instrument-specific keys F / G
    kind: Kind,
    sr: f64,
    dt: f64,
    radius: f64,
    depth: f64,
    // per mode (structure of arrays)
    m: Vec<u16>,
    is_sin: Vec<bool>,
    w0: Vec<f64>,        // angular frequency at rest (unit modal mass: stiffness = w0²)
    gamma0: Vec<f64>,    // radiation + internal loss, 1/s
    kb: Vec<f64>,        // Σ k_j² c_bj² (Berger, batter)
    kc: Vec<f64>,
    keff: Vec<f64>,      // rms wavenumber of the batter part (contact filter)
    radial: Vec<f64>,    // batter radial shape, NR per mode
    pist: Vec<f64>,      // batter shape's mean over the head (0 unless m = 0): how a moving edge drives the mode
    gb: Vec<f64>,        // far-field pressure per unit acceleration, batter / carry
    share_b: Vec<f64>,   // the batter's part of each mode (1 for the higher modes, which are the batter's alone)
    // mode mixing (empty when mix = 0): own weight, and per mode a row over its neighbours. These lie within ±12 % in
    // frequency, so in the order of frequency (`by_f`: the modes in that order) a row is one unbroken run from
    // `mix_from`, its weights mix_c[mix_start[i]..mix_start[i + 1]]; `mixed` is scratch, the values in that order (f32: the
    // table is megabytes, and this work comes all at once with a stroke)
    mix_start: Vec<usize>, mix_from: Vec<usize>, by_f: Vec<u32>, mix_c: Vec<f32>, mix_d: Vec<f64>, mixed: Vec<f32>,
    wtmp: Vec<f64>,
    // the listener's distance: radiation gains before mixing at the far field (gb_far, gc_far), each mode's near-field
    // factor at NEAR_D (near: n × NEAR_D.len()), the distance now
    gb_far: Vec<f64>, gc_far: Vec<f64>, near: Vec<f64>, gtmp: Vec<f64>, dist: f64,
    // far away the hall carries what each mode radiates in all directions (physical-timpani's Distance): the gains for
    // that, from the radiated power over the half space (pb_far, pc_far), scaled by far_norm to the same weight of the
    // low modes as the gains at 1 m; k0 = the lowest mode's wavenumber (the crossfade, as physical-timpani)
    pb_far: Vec<f64>, pc_far: Vec<f64>, far_norm: f64, k0: f64, eff1: Vec<f64>,
    gc: Vec<f64>,
    mute_p: Vec<f64>,
    muff_p: Vec<f64>,    // ∫ over the mute patch of Φ_b²
    damp_p: Vec<f64>,    // ∫ over the damp patches of Φ_b² + Φ_c²
    // state
    // the state in single precision (`modal::Coeffs`): displacement, and its change in the last sample
    q: Vec<f32>,
    v: Vec<f32>,
    cf: Coeffs,
    // what a change of the coefficients adds to the sound's sums (`update_coeffs`)
    jump: (f64, f64),
    a1: Vec<f64>,
    a2: Vec<f64>,
    b: Vec<f64>,
    bkb: Vec<f64>,
    bkc: Vec<f64>,
    /// largest stable tension term per mode (A')
    cmax: Vec<f64>,
    /// the modes below this index have a part on the carry head; the modes that still sound; per mode 1/(4 sin²(ω dt/2))
    /// and the squared amplitude below which it is taken to be at rest (`Runs::cull`)
    nk: usize, runs: Runs, inv_w2: Vec<f64>,
    /// max bkb / cmax, max bkc / cmax (below 1 in total the cap does nothing); max kb / w0², max kc / w0²
    cap_b: f64, cap_c: f64, pitch_b: f64, pitch_c: f64,
    /// the tension term is on (off once it moves no mode's pitch by more than `TENSION_MIN`); samples since the last look
    ten: bool, since: u32,
    /// the modes below `roll_follow_hz`
    low: Vec<u32>,
    /// the contact filter of the beater used last (its radius), per mode
    hf: Vec<f64>, hf_rc: f64,
    /// the residual compliance (m/N) for the contact radius `res_rc` and the batter tension
    res_c: f64, res_rc: f64, t_batter: f64,
    /// the modes before the second group of higher batter modes (`Params::j_first`, docs §7.44)
    n_first: usize,
    c_nl: f64,
    eb: f64,
    ec: f64,
    mallets: Vec<Mallet>,
    mute: bool,
    damped: bool,
    hand: bool,
    delay: Vec<f64>,
    delay_pos: usize,
    delay_samples: f64,
    /// the carry head's pressure relative to the batter's: R_b / R_c (1 in the far field)
    carry_amp: f64,
    // the lowest SY axisymmetric modes (the ones a uniform pressure pushes): what this drum lends as a neighbour
    sy_i: [usize; SY], sy_on: bool,
    // neighbours (docs/TOMTOM.md §10): other drums' lowest axisymmetric modes, rung by the sound of this drum's heads
    // (not its hoop, shell or stick: their clicks would ring the neighbours loudly where the heads hardly sound).
    // Per mode: a1, a2, drive, radiation; state q, q1; the radiation sum and this drum's last output
    nb_a1: Vec<f64>, nb_a2: Vec<f64>, nb_bf: Vec<f64>, nb_g: Vec<f64>, nb_q: Vec<f64>, nb_q1: Vec<f64>, nb_s: f64, nb_y: f64, nb_gain: f64,
    rng: u64,
    sleeping: bool,
    quiet_count: u32,
    pub last_force: f64,
    pub max_contact_samples: u32,
    // Rute twigs' bending modes, MAX_MALLETS × TW_MODES (one bank per mallet slot)
    tw_a1: Vec<f64>, tw_a2: Vec<f64>, tw_b: Vec<f64>, tw_q: Vec<f64>, tw_q1: Vec<f64>, tw_q2: Vec<f64>, tw_g: Vec<f64>, tw_c: Vec<f64>,
    tw_on: bool,
    /// the slots whose bank rings (bits)
    tw_slots: u32,
    tw_hp: [f64; 5], tw_hz: [f64; 4], // 2nd-order high-pass on the twigs' sound (coefficients b0 b1 b2 a1 a2; state)
    /// Rute: twigs slapping each other after the stroke (impulse size now, its decay per sample, twig slots in use)
    rattle: f64,
    rattle_decay: f64,
    rattle_slots: u32,
    burst: f64,
    burst_decay: f64,
    hp_a1: [f64; HOOP_MODES], hp_a2: [f64; HOOP_MODES], hp_b: [f64; HOOP_MODES], hp_q: [f64; HOOP_MODES], hp_q1: [f64; HOOP_MODES], hp_g: [f64; HOOP_MODES], hp_n: [f64; HOOP_MODES],
    hp_on: bool,
    sh_a1: [f64; HOOP_MODES], sh_a2: [f64; HOOP_MODES], sh_b: [f64; HOOP_MODES], sh_q: [f64; HOOP_MODES], sh_q1: [f64; HOOP_MODES], sh_g: [f64; HOOP_MODES], sh_n: [f64; HOOP_MODES],
    kn_a1: [f64; 6], kn_a2: [f64; 6], kn_b: [f64; 6], kn_q: [f64; 6], kn_q1: [f64; 6], kn_q2: [f64; 6], kn_w2: [f64; 6],
    contact_samples: u32,
}

pub(crate) fn norm(m: usize, z: f64, a: f64) -> f64 {
    let lam = if m == 0 { 2.0 * PI } else { PI };
    1.0 / (lam * a * a / 2.0 * bessel::jn(m + 1, z).powi(2)).sqrt()
}

/// Near-field factors of a mode at the listener distances NEAR_D in the listener's direction: |∫ φ e^{−ikR}/R dS| · d
/// over the same integral's far-field limit (→ 1 far away). The head lies in z = 0, the listener at d·(sinϑ cosφ,
/// sinϑ sinφ, cosϑ). Grid: 48 radii × 64 angles (B: the Rayleigh integral, as the far field in `hankel`); only for
/// modes with k_eff·a ≤ NEAR_KA_MAX (finer shapes would need a finer grid; they keep 1). Clamped to 0.05..20 (a mode
/// with almost no far field in this direction).
/// RMS over all directions of a mode's far field from both heads (the radiated power's amplitude): the carry head
/// faces the other way and its sound reaches the front L cosϑ later, as the listener's model has it (and the back
/// alike): √(∫_0^{π/2} c_m |Ĥ_b + Ĥ_c e^{−ikL cosϑ}|² sinϑ dϑ), Ĥ at k sinϑ, c_m = 1 for m = 0, ½ for m > 0.
fn power_pair(rb: &[f64], rc: Option<&[f64]>, m: usize, k: f64, a: f64, l: f64) -> f64 {
    const NT: usize = 24;
    let cm = if m == 0 { 1.0 } else { 0.5 };
    let mut s = 0.0;
    for it in 0..NT {
        let th = (it as f64 + 0.5) / NT as f64 * 0.5 * PI;
        let hb = hankel(rb, m, k * th.sin(), a);
        let hc = rc.map_or(0.0, |rc| hankel(rc, m, k * th.sin(), a));
        // front and back alike: |H_b + H_c e^{−ikL cosϑ}|²
        s += cm * (hb * hb + hc * hc + 2.0 * hb * hc * (k * l * th.cos()).cos()) * th.sin();
    }
    (s.max(0.0) * 0.5 * PI / NT as f64).sqrt()
}

fn near_field(rad: &[f64], m: usize, is_sin: bool, a: f64, k: f64, p: &Params, out: &mut [f64; NEAR_D.len()]) {
    const NRG: usize = 48; const NTH: usize = 64;
    let (st, ct) = (p.listener_theta.sin(), p.listener_theta.cos());
    let (ex, ey, ez) = (st * p.listener_phi.cos(), st * p.listener_phi.sin(), ct);
    let (mut fr, mut fi) = (0.0, 0.0);
    let mut nr = [0.0; NEAR_D.len()]; let mut ni = [0.0; NEAR_D.len()];
    for ir in 0..NRG {
        let rho = (ir as f64 + 0.5) / NRG as f64;
        let r = rho * a;
        let phi_r = interp(rad, rho) * r * (a / NRG as f64) * (2.0 * PI / NTH as f64);
        for it in 0..NTH {
            let th = (it as f64 + 0.5) * 2.0 * PI / NTH as f64;
            let ang = if m == 0 { 1.0 } else if is_sin { (m as f64 * th).sin() } else { (m as f64 * th).cos() };
            let (x, y) = (r * th.cos(), r * th.sin());
            let v = phi_r * ang;
            // far field: R − d → −(x, y)·ê
            let (sf, cf) = (-k * (x * ex + y * ey)).sin_cos();
            fr += v * cf; fi -= v * sf;
            for (kd, &d) in NEAR_D.iter().enumerate() {
                let rr = ((d * ex - x).powi(2) + (d * ey - y).powi(2) + (d * ez).powi(2)).sqrt();
                let (sn, cs) = (k * (rr - d)).sin_cos();
                nr[kd] += v * cs / rr * d; ni[kd] -= v * sn / rr * d;
            }
        }
    }
    let far = (fr * fr + fi * fi).sqrt();
    if far < 1e-30 { return; }
    for kd in 0..NEAR_D.len() { out[kd] = ((nr[kd] * nr[kd] + ni[kd] * ni[kd]).sqrt() / far).clamp(0.05, 20.0); }
}

/// 2nd-order Butterworth high-pass (bilinear): [b0, b1, b2, a1, a2].
pub(crate) fn hp2(fc: f64, sr: f64) -> [f64; 5] {
    let k = (PI * fc / sr).tan();
    let n = 1.0 / (1.0 + std::f64::consts::SQRT_2 * k + k * k);
    [n, -2.0 * n, n, 2.0 * (k * k - 1.0) * n, (1.0 - std::f64::consts::SQRT_2 * k + k * k) * n]
}

/// Scale that turns the second difference of q into −ω²q at the mode's own frequency (1/dt² · ω²dt² / (4 sin²(ωdt/2))).
fn accel_scale(w: f64, dt: f64) -> f64 {
    let s = (0.5 * w * dt).sin();
    w * w / (4.0 * s * s)
}

/// Mean of R over the disc: 2 ∫_0^1 R(ρ) ρ dρ on the radial table (trapezoid).
fn disc_mean(rad: &[f64]) -> f64 {
    let d = 1.0 / (NR - 1) as f64;
    let mut s = 0.0;
    for k in 0..NR { let wgt = if k == 0 || k == NR - 1 { 0.5 } else { 1.0 }; s += wgt * rad[k] * k as f64 * d; }
    2.0 * s * d
}

/// ∫_0^a R(r) J_m(κ r) r dr on the radial table (trapezoid).
pub(crate) fn hankel(rad: &[f64], m: usize, kappa: f64, a: f64) -> f64 {
    let dr = a / (NR - 1) as f64;
    let mut s = 0.0;
    for k in 0..NR {
        let r = k as f64 * dr;
        let wgt = if k == 0 || k == NR - 1 { 0.5 } else { 1.0 };
        s += wgt * rad[k] * bessel::jn(m, kappa * r) * r;
    }
    s * dr
}

/// ∫ over discs (centre r0·a, θ0 ± dθ, radius rp) of (R(r) trig(mθ))², by a polar grid in each disc.
pub(crate) fn patch_integral(rad: &[f64], m: usize, is_sin: bool, a: f64, r0: f64, th0: f64, dth: &[f64], rp: f64) -> f64 {
    const NRING: usize = 5; const NANG: usize = 12;
    let mut s = 0.0;
    for &d in dth {
        let (cx, cy) = (r0 * a * (th0 + d).cos(), r0 * a * (th0 + d).sin());
        for i in 0..NRING {
            let rr = (i as f64 + 0.5) / NRING as f64 * rp;
            let da = 2.0 * PI * rr * (rp / NRING as f64) / NANG as f64;
            for j in 0..NANG {
                let ang = 2.0 * PI * j as f64 / NANG as f64;
                let (x, y) = (cx + rr * ang.cos(), cy + rr * ang.sin());
                let r = (x * x + y * y).sqrt() / a;
                if r >= 1.0 { continue; }
                let th = y.atan2(x);
                let v = interp(rad, r) * if is_sin { (m as f64 * th).sin() } else { (m as f64 * th).cos() };
                s += v * v * da;
            }
        }
    }
    s
}

pub(crate) fn interp(rad: &[f64], r: f64) -> f64 {
    let x = r.clamp(0.0, 1.0) * (NR - 1) as f64;
    let i = (x as usize).min(NR - 2);
    let f = x - i as f64;
    rad[i] * (1.0 - f) + rad[i + 1] * f
}

impl GranCassa {
    /// `size` = index into the slot's size presets (32", 36", 40"). Allocates.
    pub fn new(size: u8, sr: f64) -> Self { Self::with_params(size, sr, Params::default()) }

    pub fn with_params(size: u8, sr: f64, p: Params) -> Self { Self::with_spec(&GRAN_CASSA, size, sr, p) }

    /// Any two-headed drum of the table form (`Spec`). Allocates.
    pub fn with_spec(spec: &Spec, size: u8, sr: f64, p: Params) -> Self {
        let ts: &TabSize = &spec.sizes[(size as usize).min(spec.sizes.len() - 1)];
        let a = ts.radius;
        let l = ts.depth;
        let (sth, cth) = (p.listener_theta.sin(), p.listener_theta.cos());
        // carry head: its extra path and, at a finite distance, its larger distance (point-source approximation per head)
        let (extra, carry_amp) = if p.listener_r > 0.0 {
            let rc = (p.listener_r * p.listener_r + l * l + 2.0 * p.listener_r * l * cth).sqrt();
            (rc - p.listener_r, p.listener_r / rc)
        } else { (l * cth, 1.0) };
        let mut gc = GranCassa {
            ahead: std::array::from_fn(|_| Ahead { key: None, own: vec![], by_f: vec![], w: vec![], own_done: 0, mixed: 0 }), ahead_in: 0,
            p, kind: spec.kind, sr, dt: 1.0 / sr, radius: a, depth: l,
            m: vec![], is_sin: vec![], w0: vec![], gamma0: vec![], kb: vec![], kc: vec![], keff: vec![], radial: vec![], pist: vec![],
            gb: vec![], gc: vec![], mute_p: vec![], muff_p: vec![], damp_p: vec![], share_b: vec![], mix_start: vec![], mix_from: vec![], by_f: vec![], mixed: vec![], mix_c: vec![], mix_d: vec![], wtmp: vec![], gb_far: vec![], gc_far: vec![], near: vec![], gtmp: vec![], dist: f64::NAN, pb_far: vec![], pc_far: vec![], far_norm: 1.0, k0: 0.0, eff1: vec![],
            q: vec![], v: vec![], cf: Coeffs::default(), jump: (0.0, 0.0), a1: vec![], a2: vec![], b: vec![], bkb: vec![], bkc: vec![], cmax: vec![], nk: 0, runs: Runs::new(0), inv_w2: vec![], cap_b: 0.0, cap_c: 0.0, pitch_b: 0.0, pitch_c: 0.0, ten: true, since: 0, low: vec![], hf: vec![], hf_rc: f64::NAN, res_c: 0.0, res_rc: f64::NAN, t_batter: ts.t_batter, n_first: 0,
            c_nl: p.e_mod * spec.h_head / (2.0 * (1.0 - p.poisson * p.poisson)) / (PI * a * a), eb: 0.0, ec: 0.0,
            mallets: vec![], mute: false, damped: false, hand: false,
            delay: vec![0.0; DELAY_LEN], delay_pos: 0, carry_amp, delay_samples: (extra / C_AIR * sr).clamp(0.0, (DELAY_LEN - 2) as f64), sy_i: [0; SY], sy_on: false, nb_a1: vec![], nb_a2: vec![], nb_bf: vec![], nb_g: vec![], nb_q: vec![], nb_q1: vec![], nb_s: 0.0, nb_y: 0.0, nb_gain: 0.0,
            rng: 0x2545F4914F6CDD1D, sleeping: true, quiet_count: 0, last_force: 0.0, max_contact_samples: 0, contact_samples: 0,
            tw_a1: vec![], tw_a2: vec![], tw_b: vec![], tw_q: vec![], tw_q1: vec![], tw_q2: vec![], tw_g: vec![], tw_c: vec![], tw_hp: hp2(150.0, sr), tw_hz: [0.0; 4], tw_on: false, tw_slots: 0, rattle: 0.0, rattle_decay: 0.0, rattle_slots: 0, burst: 0.0, burst_decay: 0.0,
            hp_a1: [0.0; HOOP_MODES], hp_a2: [0.0; HOOP_MODES], hp_b: [0.0; HOOP_MODES], hp_q: [0.0; HOOP_MODES], hp_q1: [0.0; HOOP_MODES], hp_g: [0.0; HOOP_MODES], hp_n: [0.0; HOOP_MODES], hp_on: false, sh_a1: [0.0; HOOP_MODES], sh_a2: [0.0; HOOP_MODES], sh_b: [0.0; HOOP_MODES], sh_q: [0.0; HOOP_MODES], sh_q1: [0.0; HOOP_MODES], sh_g: [0.0; HOOP_MODES], sh_n: [0.0; HOOP_MODES], kn_a1: [0.0; 6], kn_a2: [0.0; 6], kn_b: [0.0; 6], kn_q: [0.0; 6], kn_q1: [0.0; 6], kn_q2: [0.0; 6], kn_w2: [0.0; 6],
        };
        let zeros: Vec<Vec<f64>> = (0..=p.m_hi).map(|m| bessel::zeros(m, p.j_max.max(60.0) + 1.0)).collect();
        let r_at = |k: usize| k as f64 / (NR - 1) as f64;
        let add = |gc: &mut GranCassa, m: usize, f: f64, gamma_rad: f64, rb: Vec<f64>, rc: Option<Vec<f64>>, kb: f64, kc: f64, keff: f64, share: f64| {
            for &is_sin in if m == 0 { &[false][..] } else { &[false, true][..] } {
                // non-uniform tension splits the pair: cos down, sin up, by a fixed pseudo-random amount per mode
                let f = if m > 0 && p.pair_split > 0.0 {
                    let mut hsh = (m as u64 * 0x9E3779B97F4A7C15) ^ (f.to_bits().wrapping_mul(0xBF58476D1CE4E5B9));
                    hsh ^= hsh >> 31; hsh = hsh.wrapping_mul(0x94D049BB133111EB); hsh ^= hsh >> 29;
                    let u = (hsh >> 11) as f64 / (1u64 << 53) as f64;
                    f * (1.0 + if is_sin { 0.5 } else { -0.5 } * p.pair_split * (0.5 + u))
                } else { f };
                let w = 2.0 * PI * f;
                if w * gc.dt > 0.95 * PI { continue; }
                let gamma = gamma_rad + p.gamma_int + p.gamma_int_f * (f / 1000.0).powf(p.gamma_int_exp) + if m == 0 { p.gamma_m0 } else { 0.0 };
                // far field: p = ρ/r · trig(mφ) · Ĥ(k sinϑ) · acceleration (Rayleigh integral; i^m dropped, docs §6)
                let kap = w / C_AIR * sth;
                let trig = if is_sin { (m as f64 * p.listener_phi).sin() } else { (m as f64 * p.listener_phi).cos() };
                let m0 = if m == 0 { 0.5 } else { 1.0 };
                let gbv = RHO_AIR * m0 * trig * hankel(&rb, m, kap, a);
                let gcv = rc.as_ref().map_or(0.0, |rc| RHO_AIR * m0 * trig * hankel(rc, m, kap, a));
                let dths = [-p.mute_dth, p.mute_dth];
                let mut mute = patch_integral(&rb, m, is_sin, a, p.mute_r, PI, &dths, p.mute_radius);
                if let Some(rc) = rc.as_ref() { mute += p.mute_carry * patch_integral(rc, m, is_sin, a, p.mute_r, PI, &dths, p.mute_radius); }
                let mut muff = patch_integral(&rb, m, is_sin, a, p.muff_r, PI, &[0.0], p.muff_radius);
                if let Some(rc) = rc.as_ref() { muff += p.muff_carry * patch_integral(rc, m, is_sin, a, p.muff_r, PI, &[0.0], p.muff_radius); }
                let mut damp = patch_integral(&rb, m, is_sin, a, 0.6, PI, &dths, p.damp_radius);
                if let Some(rc) = rc.as_ref() { damp += patch_integral(rc, m, is_sin, a, 0.6, PI, &dths, p.damp_radius); }
                gc.m.push(m as u16); gc.is_sin.push(is_sin); gc.w0.push(w); gc.gamma0.push(gamma);
                gc.kb.push(kb); gc.kc.push(kc); gc.keff.push(keff); gc.radial.extend_from_slice(&rb);
                gc.pist.push(if m == 0 { disc_mean(&rb) } else { 0.0 });
                let mut nf = [1.0; NEAR_D.len()];
                if keff * a <= NEAR_KA_MAX { near_field(&rb, m, is_sin, a, w / C_AIR, &p, &mut nf); }
                gc.near.extend_from_slice(&nf);
                // the far set: both heads together (the carry head's sound reaches the front ~L cos ϑ later, as at the
                // listener), so a mode whose heads cancel stays weak far away too; NaN: the same as at 1 m (set below)
                let (mut pbv, mut pcv) = (f64::NAN, f64::NAN);
                let kw = w / C_AIR;
                // the mode's gain at the listener (1 m) with the carry head's delay, for the normalisation
                let rc1 = (1.0 + l * l + 2.0 * l * cth).sqrt();
                let eff = (gbv * gbv + (gcv / rc1).powi(2) + 2.0 * gbv * gcv / rc1 * (kw * (rc1 - 1.0)).cos()).max(0.0).sqrt();
                if keff * a <= NEAR_KA_MAX {
                    let sg = if gbv + gcv * (kw * l * cth).cos() < 0.0 { -1.0 } else { 1.0 };
                    pbv = sg * RHO_AIR * m0 * power_pair(&rb, rc.as_deref(), m, kw, a, l);
                    pcv = 0.0;
                }
                gc.pb_far.push(pbv); gc.pc_far.push(pcv); gc.eff1.push(eff);
                gc.gb.push(gbv); gc.gc.push(gcv); gc.share_b.push(share); gc.mute_p.push(mute); gc.muff_p.push(muff); gc.damp_p.push(damp);
            }
        };
        // 1) the coupled low modes from the table
        let mut covered = vec![0usize; spec.m_max + 1];
        let mut last_gamma = vec![0.0f64; spec.m_max + 1];
        for md in ts.modes {
            let m = md.m as usize;
            if m > p.table_m_max { continue; }
            let z = &zeros[m];
            let nb = NB.min(z.len());
            let (mut rb, mut rc) = (vec![0.0; NR], vec![0.0; NR]);
            let (mut kb, mut kc, mut eb) = (0.0, 0.0, 0.0);
            for j in 0..nb {
                let nj = norm(m, z[j], a);
                let kj = z[j] / a;
                kb += kj * kj * md.cb[j] * md.cb[j]; kc += kj * kj * md.cc[j] * md.cc[j]; eb += md.cb[j] * md.cb[j];
                for k in 0..NR {
                    let phi = nj * bessel::jn(m, z[j] * r_at(k));
                    rb[k] += md.cb[j] * phi; rc[k] += md.cc[j] * phi;
                }
            }
            let keff = (kb / eb.max(1e-30)).sqrt();
            if md.share_b > 0.5 { covered[m] += 1; last_gamma[m] = md.gamma_rad; }
            add(&mut gc, m, md.f, md.gamma_rad, rb, Some(rc), kb, kc, keff, md.share_b);
        }
        // 2) higher batter modes: ideal membrane with the evanescent air mass ρ/k outside and ρ coth(kL)/k inside
        // in two passes, z < j_first and then the rest up to j_max, so that the modes of the first pass keep their
        // places in the list (the mixing's pseudo-random coefficients go by place; docs §7.43)
        for pass in 0..2 {
        if pass == 1 { gc.n_first = gc.m.len(); }
        for m in 0..=p.m_hi {
            for (n, &z) in zeros[m].iter().enumerate() {
                if z >= p.j_max { break; }
                if (pass == 0) != (z < p.j_first) { continue; }
                if m <= spec.m_max && n < covered[m] { continue; }
                let k = z / a;
                let mass = spec.sigma + RHO_AIR / k + RHO_AIR / ((k * l).tanh() * k);
                let f = (ts.t_batter * k * k / mass).sqrt() / (2.0 * PI);
                let c = 1.0 / mass.sqrt();
                let nj = norm(m, z, a);
                let rb: Vec<f64> = (0..NR).map(|kk| c * nj * bessel::jn(m, z * r_at(kk))).collect();
                let g = if m <= spec.m_max { last_gamma[m] } else { 0.0 };
                add(&mut gc, m, f, g, rb, None, k * k * c * c, 0.0, k, 1.0);
            }
        }
        }
        let n = gc.m.len();
        gc.gb_far = gc.gb.clone(); gc.gc_far = gc.gc.clone(); gc.gtmp = vec![0.0; n];
        let (mut sn, mut sf) = (0.0, 0.0);
        for i in 0..n { if gc.w0[i] < 2.0 * PI * FAR_NORM_HZ && !gc.pb_far[i].is_nan() { sn += gc.eff1[i].powi(2); sf += gc.pb_far[i].powi(2); } }
        gc.far_norm = if sf > 1e-30 { (sn / sf).sqrt() } else { 1.0 };
        gc.k0 = gc.keff.iter().cloned().fold(f64::INFINITY, f64::min);
        for i in 0..n { if gc.pb_far[i].is_nan() { gc.pb_far[i] = gc.gb_far[i] / gc.far_norm; gc.pc_far[i] = gc.gc_far[i] / gc.far_norm; } }
        if p.mix > 0.0 { gc.build_mixing(); }
        gc.wtmp = vec![0.0; n];
        gc.q = vec![0.0; n]; gc.v = vec![0.0; n]; gc.cf.resize(n); gc.a1 = vec![0.0; n]; gc.a2 = vec![0.0; n]; gc.b = vec![0.0; n];
        gc.bkb = vec![0.0; n]; gc.bkc = vec![0.0; n]; gc.cmax = vec![0.0; n];
        gc.nk = (0..n).rev().find(|&i| gc.kc[i] != 0.0).map_or(0, |i| (i + CHUNK) / CHUNK * CHUNK).min(n);
        gc.runs = Runs::new(n); gc.runs.wake_only(gc.n_first); gc.inv_w2 = vec![0.0; n]; gc.hf = vec![0.0; n];
        let wc = 2.0 * PI * p.roll_follow_hz;
        gc.low = (0..n).filter(|&i| gc.w0[i] < wc).map(|i| i as u32).collect();
        let c0 = Contact::from_beater(&spec.kind.beaters()[0]);
        gc.mallets = (0..MAX_MALLETS).map(|_| Mallet { active: false, c: c0, w: vec![0.0; n], g_w: 0.0, g_res: 0.0, nw: n, y: 0.0, y_prev: 0.0, delta_prev: 0.0, touched: false, age: 0, land_at: 0, free_for: 0, twig: false, rigid: false, r: 0.0, th: 0.0, ready: true, shell: false, g: 1.0, follow: false, f: 0.0 }).collect();
        gc.build_hoop();
        gc.build_shell();
        gc.tw_a1 = vec![0.0; MAX_MALLETS * TW_MODES]; gc.tw_a2 = gc.tw_a1.clone(); gc.tw_b = gc.tw_a1.clone();
        gc.tw_q = gc.tw_a1.clone(); gc.tw_q1 = gc.tw_a1.clone(); gc.tw_q2 = gc.tw_a1.clone(); gc.tw_g = gc.tw_a1.clone(); gc.tw_c = gc.tw_a1.clone();
        gc.update_coeffs(false);
        // the lowest SY axisymmetric modes (those a uniform pressure can push) for the sympathetic bank
        let mut idx: Vec<usize> = (0..n).filter(|&i| gc.pist[i] != 0.0).collect();
        idx.sort_by(|&x, &y| gc.w0[x].partial_cmp(&gc.w0[y]).unwrap());
        for (k, &i) in idx.iter().take(SY).enumerate() { gc.sy_i[k] = i; }
        gc.sy_on = idx.len() >= SY;
        // the first stroke: a plain one with the first beater
        for a in &mut gc.ahead { a.own = vec![0.0; n]; a.by_f = vec![0.0; n]; a.w = vec![0.0; n]; }
        gc.expect(&Stroke { art: Art::Hit, vel: 0.5, in_roll: false, roll_interval: 0.0, position: spec.kind.default_position(), beater: spec.kind.beaters()[0], muffle: false, hand: false });
        while gc.work_ahead() {}
        gc
    }

    pub fn n_modes(&self) -> usize { self.m.len() }
    /// (m, f Hz, T60 s) of each mode at rest (tests, measurement)
    pub fn mode_info(&self, i: usize) -> (u16, f64, f64) { (self.m[i], self.w0[i] / (2.0 * PI), 6.91 / self.gamma0[i]) }

    /// Resonator coefficients from the mute / damp state. With `keep_state`, q^{n−1} is rewritten so that each mode
    /// keeps its displacement and velocity across the change (otherwise the change of coefficients is a click).
    fn update_coeffs(&mut self, keep_state: bool) {
        let mute = if self.mute { 1.0 } else { 0.0 };
        let damp = if self.damped { 1.0 } else { 0.0 };
        let dt = self.dt;
        for i in 0..self.m.len() {
            // the present motion as displacement x and velocity v (from the old coefficients)
            let old = if keep_state && self.a2[i] > 0.0 {
                let r = self.a2[i].sqrt();
                let th = (self.a1[i] / (2.0 * r)).clamp(-1.0, 1.0).acos();
                let (g, wd) = (-r.ln() / dt, th / dt);
                let x = self.q[i] as f64;
                let y = (r * (x - self.v[i] as f64) - x * th.cos()) / th.sin().max(1e-12);
                Some((x, -g * x - wd * y))
            } else { None };
            let mf = if self.p.muffle { 1.0 } else { 0.0 };
            let mass = 1.0 + mute * self.p.mute_rho * self.mute_p[i] + mf * self.p.muff_rho * self.muff_p[i];
            let gamma = self.gamma0[i] + (mute * self.p.mute_c * self.mute_p[i] + mf * self.p.muff_c * self.muff_p[i] + damp * self.p.damp_c * self.damp_p[i]) / (2.0 * mass);
            let w2 = (self.w0[i] * self.w0[i] + mute * self.p.mute_k * self.mute_p[i]) / mass;
            let wd = (w2 - gamma * gamma).max(1e-6).sqrt();
            let r = (-gamma * self.dt).exp();
            self.a1[i] = 2.0 * r * (wd * self.dt).cos();
            self.a2[i] = r * r;
            self.b[i] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            self.bkb[i] = self.b[i] * self.kb[i];
            self.bkc[i] = self.b[i] * self.kc[i];
            self.cmax[i] = self.a1[i] + 0.98 * (1.0 + self.a2[i]);
            if let Some((x, v)) = old {
                let th = wd * dt;
                let y = -(v + gamma * x) / wd;
                let v = x - (x * th.cos() + y * th.sin()) / r;
                self.jump.0 += self.gb[i] * (v - self.v[i] as f64); self.jump.1 += self.gc[i] * (v - self.v[i] as f64);
                self.v[i] = v as f32;
            }
            self.cf.set(i, self.a1[i], self.a2[i], self.b[i], self.kb[i], self.kc[i], self.cmax[i]);
            self.inv_w2[i] = 0.25 / (0.5 * wd * dt).sin().powi(2);
        }
        // the tension: where its cap can matter, and how much it moves a pitch
        let top = |k: &[f64], d: &dyn Fn(usize) -> f64| k.iter().enumerate().map(|(i, k)| k / d(i)).fold(0.0f64, f64::max);
        let cap = |i: usize| self.cmax[i].max(1e-30);
        (self.cap_b, self.cap_c) = (top(&self.bkb, &cap), top(&self.bkc, &cap));
        let w2 = |i: usize| self.w0[i] * self.w0[i];
        (self.pitch_b, self.pitch_c) = (top(&self.kb, &w2), top(&self.kc, &w2));
        self.update_limits();
    }

    /// The amplitude below which a mode is taken to be at rest: its sound below `REST_LEVEL` and the head's motion below
    /// `REST_M`. After a change of the coefficients or of the radiation gains.
    fn update_limits(&mut self) {
        for i in 0..self.m.len() {
            let sound = self.p.out_gain * (self.gb[i].abs() + self.carry_amp * self.gc[i].abs()) * self.sr * self.sr / self.inv_w2[i];
            self.cf.hear(i, self.gb[i], self.gc[i], self.inv_w2[i], (REST_LEVEL / sound.max(1e-30)).min(REST_M).powi(2));
        }
    }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Mode mixing by the irregular part of the tension (docs §6.4): sparse c_nm between modes of the same head that are
    /// within ±12 % in frequency, then the radiation gains are mixed here and the strike's weights in `launch`.
    fn build_mixing(&mut self) {
        let n = self.m.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&i, &j| self.w0[i].partial_cmp(&self.w0[j]).unwrap());
        let mut rows: Vec<Vec<(u32, f64)>> = vec![vec![]; n];
        for (oi, &i) in order.iter().enumerate() {
            for &j in order[oi + 1..].iter() {
                if self.w0[j] > 1.12 * self.w0[i] { break; }
                let (wi2, wj2) = (self.w0[i] * self.w0[i], self.w0[j] * self.w0[j]);
                if (wj2 - wi2).abs() < 1e-9 * wi2 { continue; }
                // the second group of higher modes only among themselves (docs §7.44)
                if (i < self.n_first) != (j < self.n_first) { continue; }
                // the same irregular tension acts on each head: weight by how much of each mode lives on it
                let (si, sj) = (self.share_b[i], self.share_b[j]);
                let head = (si * sj).sqrt() + ((1.0 - si) * (1.0 - sj)).sqrt();
                let (a, b) = (i.min(j) as u64, i.max(j) as u64);
                let mut h = (a.wrapping_mul(0x9E3779B97F4A7C15)) ^ b.wrapping_mul(0xC2B2AE3D27D4EB4F);
                h ^= h >> 31; h = h.wrapping_mul(0x94D049BB133111EB); h ^= h >> 29;
                let u = ((h >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) * 3f64.sqrt();
                let fc = self.p.mix_fc * 2.0 * PI;
                let lp = if fc > 0.0 { 1.0 / (1.0 + self.w0[i] * self.w0[j] / (fc * fc)) } else { 1.0 };
                let d = self.p.mix * u * head * lp;
                let cij = (d * wi2 / (wi2 - wj2)).clamp(-self.p.mix_cap, self.p.mix_cap);   // mode i borrows j
                let cji = (d * wj2 / (wj2 - wi2)).clamp(-self.p.mix_cap, self.p.mix_cap);   // mode j borrows i
                if cij.abs() > 1e-4 { rows[i].push((j as u32, cij)); }
                if cji.abs() > 1e-4 { rows[j].push((i as u32, cji)); }
            }
        }
        // each mixed shape normalised (Φ_n + Σ c Φ_m) / √(1 + Σ c²), so a mode with many neighbours (high, dense) does not
        // gain weight from the mixing, it only spreads its shape
        let mut rank = vec![0usize; n];
        for (k, &i) in order.iter().enumerate() { rank[i] = k; }
        self.by_f = order.iter().map(|&i| i as u32).collect();
        self.mixed = vec![0.0; n];
        self.mix_start.push(0);
        for r in &rows {
            let s = 1.0 / (1.0 + r.iter().map(|&(_, c)| c * c).sum::<f64>()).sqrt();
            self.mix_d.push(s);
            let ks = || r.iter().map(|&(j, _)| rank[j as usize]);
            let (a, b) = (ks().min().unwrap_or(0), ks().max().map_or(0, |k| k + 1));
            let at = self.mix_c.len();
            self.mix_c.resize(at + b - a, 0.0);
            for &(j, c) in r { self.mix_c[at + rank[j as usize] - a] = (s * c) as f32; }
            self.mix_from.push(a);
            self.mix_start.push(self.mix_c.len());
        }
        let (gb0, gc0) = (self.gb.clone(), self.gc.clone());
        for i in 0..n {
            self.gb[i] *= self.mix_d[i]; self.gc[i] *= self.mix_d[i];
            for (j, k) in self.mix_row(i) {
                self.gb[i] += self.mix_c[k] as f64 * gb0[j];
                self.gc[i] += self.mix_c[k] as f64 * gc0[j];
            }
        }
        // a mode that borrows another's radiation also loses energy by it: the radiation loss is mixed with the same
        // weights (Σ of the squared coefficients is 1), the internal loss stays the mode's own (docs §7.41)
        let gint = |w: f64| self.p.gamma_int + self.p.gamma_int_f * (w / (2.0 * PI * 1000.0)).powf(self.p.gamma_int_exp);
        let grad: Vec<f64> = (0..n).map(|i| (self.gamma0[i] - gint(self.w0[i])).max(0.0)).collect();
        for i in 0..n {
            let mut g = self.mix_d[i] * self.mix_d[i] * grad[i];
            for (j, k) in self.mix_row(i) { g += (self.mix_c[k] as f64).powi(2) * grad[j]; }
            self.gamma0[i] = gint(self.w0[i]) + g;
        }
    }

    /// The neighbours of mode i: (mode, index in mix_c). (Slow; `mix` for the audio thread.)
    fn mix_row(&self, i: usize) -> Vec<(usize, usize)> {
        (self.mix_start[i]..self.mix_start[i + 1]).enumerate().map(|(o, k)| (self.by_f[self.mix_from[i] + o] as usize, k)).collect()
    }

    /// out = the mixed values of x (own weight and neighbours')
    fn mix(x: &[f64], out: &mut [f64], by_f: &[u32], tmp: &mut [f32], start: &[usize], from: &[usize], c: &[f32], d: &[f64]) {
        for (t, &i) in tmp.iter_mut().zip(by_f) { *t = x[i as usize] as f32; }
        for i in 0..x.len() {
            let row = &c[start[i]..start[i + 1]];
            out[i] = d[i] * x[i] + modal::dot32(row, &tmp[from[i]..from[i] + row.len()]);
        }
    }

    /// The listener's distance (m, 1..10): each mode's radiation is scaled by its near field there against the near
    /// field at the fitted 1 m (close: the modes with much near field are strong; far: only the radiating part
    /// remains), and the carry head's extra path and 1/R follow the distance. No allocation.
    pub fn set_listener_distance(&mut self, d: f64) {
        let d = d.clamp(NEAR_D[0], NEAR_D[NEAR_D.len() - 1]);
        if d == self.dist { return; }
        self.dist = d;
        let nd = NEAR_D.len();
        let k = (0..nd - 1).find(|&k| d <= NEAR_D[k + 1]).unwrap_or(nd - 2);
        let t = (d - NEAR_D[k]) / (NEAR_D[k + 1] - NEAR_D[k]);
        let n = self.m.len();
        for i in 0..n {
            let row = &self.near[i * nd..(i + 1) * nd];
            let s = ((1.0 - t) * row[k] + t * row[k + 1]) / row[NEAR_FIT];
            // physical-timpani: e = exp(−(k − k_lowest)(d − d0)) of the sound at the fitted distance, the rest from the
            // power radiated over all directions
            let e = (-(self.keff[i] - self.k0).max(0.0) * (d - NEAR_D[NEAR_FIT])).exp();
            let fe = self.far_norm * (1.0 - e);
            self.wtmp[i] = self.gb_far[i] * s * e + self.pb_far[i] * fe;
            self.gtmp[i] = self.gc_far[i] * s * e + self.pc_far[i] * fe;
        }
        if self.mix_c.is_empty() {
            self.gb.copy_from_slice(&self.wtmp); self.gc.copy_from_slice(&self.gtmp);
        } else {
            Self::mix(&self.wtmp, &mut self.gb, &self.by_f, &mut self.mixed, &self.mix_start, &self.mix_from, &self.mix_c, &self.mix_d);
            Self::mix(&self.gtmp, &mut self.gc, &self.by_f, &mut self.mixed, &self.mix_start, &self.mix_from, &self.mix_c, &self.mix_d);
        }
        // the carry head: its extra path and larger distance (point source per head), as in `with_params`
        let l = self.depth;
        let rc = (d * d + l * l + 2.0 * d * l * self.p.listener_theta.cos()).sqrt();
        self.carry_amp = d / rc;
        self.delay_samples = ((rc - d) / C_AIR * self.sr).clamp(0.0, (DELAY_LEN - 2) as f64);
        self.update_limits();
    }

    /// A Rute twig in mallet slot `slot`: a birch rod clamped in the bundle, struck at its free end (cantilever).
    /// f_n = (β_n L)² / (2π L²) · (d/4) · √(E/ρ), E 13 GPa, ρ 650 kg/m³ (birch, Wood Handbook), length 0.28–0.40 m,
    /// diameter 2–3 mm (D). Tip force F excites each mode by φ_n(L)·F/m with φ_n(L) = 2 (mass-normalised shapes).
    /// Radiation of a thin rod (ka ≪ 1, dipole): pressure ∝ ω · acceleration.
    fn set_twig(&mut self, slot: usize) {
        self.tw_on = true;
        self.tw_slots |= 1 << slot;
        let (u1, u2) = (self.rand(), self.rand());
        let (l, d) = (0.28 + 0.12 * u1, 0.002 + 0.001 * u2);
        let c = (d / 4.0) * (13.0e9f64 / 650.0).sqrt();
        let mass = 650.0 * PI * d * d / 4.0 * l;
        let gain = if self.mallets[slot].rigid { self.p.twig_gain_rim } else { self.p.twig_gain };
        for k in 0..TW_MODES {
            let bl = match k { 0 => 1.8751, 1 => 4.6941, 2 => 7.8548, 3 => 10.9955, _ => (2 * k + 1) as f64 * PI / 2.0 };
            let w = bl * bl / (l * l) * c;
            let i = slot * TW_MODES + k;
            self.tw_q[i] = 0.0; self.tw_q1[i] = 0.0; self.tw_q2[i] = 0.0;
            if w > 2.0 * PI * 12000.0 || w * self.dt > 0.9 * PI { self.tw_a1[i] = 0.0; self.tw_a2[i] = 0.0; self.tw_b[i] = 0.0; self.tw_g[i] = 0.0; self.tw_c[i] = 0.0; continue; }
            let g = 0.5 * self.p.twig_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.tw_a1[i] = 2.0 * r * (wd * self.dt).cos();
            self.tw_a2[i] = r * r;
            self.tw_b[i] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            let fc_w = C_AIR * C_AIR / c; // coincidence (rad/s): bending wave speed √(ω c) = c_air
            self.tw_g[i] = gain * w * w * w * (w / fc_w).min(1.0).powf(0.5 * self.p.twig_sigma_exp);
            self.tw_c[i] = self.mallets[slot].g * self.tw_g[i] / (w * w) * accel_scale(w, self.dt); // the stroke's level (set_gain first)
        }
    }

    /// The stick in mallet slot `slot` as a free–free rod struck at its end (`stick_*` in Params):
    /// f_n = (β_n L)² / (2π L²) · (d/4) · √(E/ρ), β_n L = 4.730, 7.853, 10.996, 14.137, (2n+3)π/2; the end's mass-normalised
    /// amplitude is 2, as the twig's (the contact then sees the tip's deflection 2·Σq). Radiation as `set_twig`.
    /// Neighbouring drums of a set (docs/TOMTOM.md §10): each lends its lowest SY axisymmetric modes, which this drum's
    /// own sound rings with strength `gain` (sympathetic resonance; allocates). The neighbours are only read.
    pub fn add_neighbours(&mut self, others: &[GranCassa], gain: f64) {
        for o in others {
            if !o.sy_on { continue; }
            for &i in &o.sy_i {
                self.nb_a1.push(o.a1[i]); self.nb_a2.push(o.a2[i]);
                self.nb_bf.push(o.b[i] * o.pist[i] * PI * o.radius * o.radius);
                self.nb_g.push((o.gb[i] + o.carry_amp * o.gc[i]) * o.p.out_gain * o.sr * o.sr);
                self.nb_q.push(0.0); self.nb_q1.push(0.0);
            }
        }
        self.nb_gain = gain;
    }

    fn set_stick(&mut self, slot: usize) {
        self.tw_on = true;
        self.tw_slots |= 1 << slot;
        let (l, d) = (self.p.stick_len, self.p.stick_d);
        let c = (d / 4.0) * (self.p.stick_e / self.p.stick_rho).sqrt();
        let mass = self.p.stick_rho * PI * d * d / 4.0 * l;
        for k in 0..TW_MODES {
            let bl = match k { 0 => 4.7300, 1 => 7.8532, 2 => 10.9956, 3 => 14.1372, _ => (2 * k + 3) as f64 * PI / 2.0 };
            let w = bl * bl / (l * l) * c;
            let i = slot * TW_MODES + k;
            self.tw_q[i] = 0.0; self.tw_q1[i] = 0.0; self.tw_q2[i] = 0.0;
            if w > 2.0 * PI * self.p.stick_f_max || w * self.dt > 0.9 * PI { self.tw_a1[i] = 0.0; self.tw_a2[i] = 0.0; self.tw_b[i] = 0.0; self.tw_g[i] = 0.0; self.tw_c[i] = 0.0; continue; }
            let g = 0.5 * self.p.stick_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.tw_a1[i] = 2.0 * r * (wd * self.dt).cos();
            self.tw_a2[i] = r * r;
            self.tw_b[i] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            let fc_w = C_AIR * C_AIR / c;
            self.tw_g[i] = self.p.stick_gain * w * w * w * (w / fc_w).min(1.0).powf(0.5 * self.p.twig_sigma_exp);
            self.tw_c[i] = self.mallets[slot].g * self.tw_g[i] / (w * w) * accel_scale(w, self.dt);
        }
    }

    /// The batter hoop: a wooden ring of radius a + 2 cm, section `hoop_h` (radial) × 50 mm, maple E 12 GPa, ρ 700 kg/m³,
    /// on an elastic foundation (the tension rods and the head) that lifts the low modes to about `hoop_found_hz`
    /// (D: dimensions of a typical wooden bass-drum hoop). In-plane bending of a thin ring (Rayleigh):
    /// ω_n = n(n²−1)/√(n²+1) · √(EI/(ρA)) / R², modal mass ρA·πR (cos nθ). Radiated ∝ ω^hoop_rad_exp · q.
    fn build_hoop(&mut self) {
        let (e, rho, h, b): (f64, f64, f64, f64) = (self.p.hoop_e, self.p.hoop_rho, self.p.hoop_h, self.p.hoop_b);
        let rr = self.radius + 0.02;
        let c = (e * h * h / (12.0 * rho)).sqrt() / (rr * rr);
        let mass = rho * h * b * PI * rr;
        for k in 0..HOOP_MODES {
            let n = (k + 2) as f64;
            let wb = n * (n * n - 1.0) / (n * n + 1.0).sqrt() * c;
            let wf = 2.0 * PI * self.p.hoop_found_hz;
            let w = (wb * wb + wf * wf).sqrt();
            self.hp_n[k] = n;
            if w * self.dt > 0.9 * PI { continue; }
            let g = 0.5 * self.p.hoop_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.hp_a1[k] = 2.0 * r * (wd * self.dt).cos();
            self.hp_a2[k] = r * r;
            self.hp_b[k] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            self.hp_g[k] = w.powf(self.p.hoop_rad_exp);
        }
        for (k, &f) in self.p.knock_hz.iter().enumerate() {
            let w = 2.0 * PI * f;
            let g = 0.5 * self.p.knock_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.kn_a1[k] = 2.0 * r * (wd * self.dt).cos();
            self.kn_a2[k] = r * r;
            self.kn_b[k] = r * self.dt * (wd * self.dt).sin() / (wd * 0.05);
            self.kn_w2[k] = accel_scale(w, self.dt);
        }
    }

    /// The shell's modes (`shell_*` in Params): Donnell's thin cylindrical shell, radius a, length L (the shell's depth),
    /// simply supported at both ends, first axial half wave (λ = π a / L), n = 2.. waves around:
    /// ω² = E / (ρ a² (1 − ν²)) · [ λ⁴ / (λ² + n²)² + h² / (12 a²) · (λ² + n²)² ]   (Leissa, Vibration of Shells, 1973, §2.3).
    /// Modal mass ρ h · π a L / 2 (cos nθ · sin(πx/L)); the blow at mid-height. Radiated ∝ ω^shell_rad_exp · q.
    fn build_shell(&mut self) {
        if self.p.shell_gain <= 0.0 { return; }
        let (e, rho, h, nu) = (self.p.shell_e, self.p.shell_rho, self.p.shell_h, self.p.shell_nu);
        let (a, l) = (self.radius, self.depth);
        let lam = PI * a / l;
        let k0 = e / (rho * a * a * (1.0 - nu * nu));
        let mass = rho * h * PI * a * l / 2.0;
        for k in 0..HOOP_MODES {
            let n = (k + 2) as f64;
            let s = lam * lam + n * n;
            let w = (k0 * (lam.powi(4) / (s * s) + h * h / (12.0 * a * a) * s * s)).sqrt();
            self.sh_n[k] = n;
            if w * self.dt > 0.9 * PI { continue; }
            let g = 0.5 * self.p.shell_eta * w;
            let r = (-g * self.dt).exp();
            let wd = (w * w - g * g).max(1e-6).sqrt();
            self.sh_a1[k] = 2.0 * r * (wd * self.dt).cos();
            self.sh_a2[k] = r * r;
            self.sh_b[k] = r * self.dt * (wd * self.dt).sin() / (wd * mass);
            self.sh_g[k] = w.powf(self.p.shell_rad_exp);
        }
    }

    /// Set a just-launched mallet's level g (see `Mallet::g`), keeping its distance to the head.
    fn set_gain(&mut self, slot: usize, g: f64) {
        let m = &mut self.mallets[slot];
        let wh: f64 = if m.rigid || !m.ready { 0.0 } else { dot32(&m.w, &self.q) };
        let shift = wh / g - wh;
        m.y += shift; m.y_prev += shift;
        m.g = g;
    }

    /// A stroke on the hoop: rigid contact; `rim_couple` of the force reaches the head at its edge.
    fn launch_rim(&mut self, c: Contact, th: f64, v: f64, delay: f64) -> usize {
        let slot = self.launch(c, self.p.rim_couple_r, th, v, delay);
        // on the hard hoop the contact is short and set by the twig's tip alone: about a quarter of a twig's mass
        // (first cantilever mode's effective tip mass 0.24 m); the twig's modes are driven by that force (not coupled back)
        if self.mallets[slot].ready { self.to_rim(slot); }
        let m = &mut self.mallets[slot];
        m.rigid = true;
        self.hp_on = true;
        m.y = -(2.0 + delay) * v * self.dt; m.y_prev = m.y - v * self.dt; m.delta_prev = m.y;
        slot
    }

    /// A stroke on the shell (Tomtom G/G#): rigid contact; the force drives the shell's modes, and `shell_couple` of it
    /// reaches the heads' edges as a blow on the hoop does (the shell carries both bearing edges).
    fn launch_shell(&mut self, c: Contact, th: f64, v: f64) -> usize {
        let slot = self.launch(c, self.p.rim_couple_r, th, v, 0.0);
        let k = self.p.shell_couple;
        let m = &mut self.mallets[slot];
        for w in m.w.iter_mut() { *w *= k as f32; }
        m.rigid = true; m.shell = true;
        self.hp_on = true;
        m.y = -2.0 * v * self.dt; m.y_prev = m.y - v * self.dt; m.delta_prev = m.y;
        slot
    }

    fn launch(&mut self, c: Contact, r: f64, th: f64, v: f64, delay: f64) -> usize {
        let slot = match self.mallets.iter().position(|m| !m.active) {
            Some(i) => i,
            None => (0..MAX_MALLETS).max_by_key(|&i| self.mallets[i].age).unwrap(),
        };
        // a delayed landing: how the head sees the beater is worked out when it lands (a Rute's bounces come one by one
        // over 0.1 s; all of them at the stroke would be milliseconds of work at once)
        let ready = delay as u32 <= PLACE;
        let w = std::mem::take(&mut self.mallets[slot].w);
        self.mallets[slot] = Mallet { active: true, c, w, g_w: 0.0, g_res: 0.0, nw: 0, y: 0.0, y_prev: 0.0, delta_prev: 0.0, touched: false, age: 0, land_at: delay as u32, free_for: 0, twig: false, rigid: false, r, th, ready, shell: false, g: 1.0, follow: false, f: 0.0 };
        let wh = if ready { self.weigh(slot) } else { 0.0 };
        let y = wh - (2.0 + delay) * v * self.dt;
        let m = &mut self.mallets[slot];
        m.y = y; m.y_prev = y - v * self.dt; m.delta_prev = y - wh;
        self.sleeping = false;
        self.quiet_count = 0;
        slot
    }

    /// How much of each mode the beater in `slot` meets at its place, and the head's give there; returns the head's
    /// displacement there.
    fn weigh(&mut self, slot: usize) -> f64 {
        let spot = Spot { r: self.mallets[slot].r, th: self.mallets[slot].th, r_c: self.mallets[slot].c.r_c };
        let k = self.ahead.iter().position(|a| a.key == Some(spot)).unwrap_or_else(|| { self.aim(0, spot); 0 });
        while self.prepare(k, usize::MAX, usize::MAX) {}
        let mut w = std::mem::take(&mut self.mallets[slot].w);
        let r_c = self.mallets[slot].c.r_c;
        let nw = self.meets(r_c);
        let (mut wh, mut g_w) = (0.0, 0.0);
        for (i, &x) in self.ahead[k].w[..nw].iter().enumerate() {
            w[i] = x as f32;
            wh += x * self.q[i] as f64;
            g_w += self.b[i] * x * x;
        }
        for x in &mut w[nw..] { *x = 0.0; }
        let g_res = if nw < self.m.len() { 0.0 } else {
            if self.res_rc != r_c { self.res_c = self.residual_compliance(r_c); self.res_rc = r_c; }
            self.res_c
        };
        let m = &mut self.mallets[slot];
        m.w = w; m.g_w = g_w; m.g_res = g_res; m.nw = nw; m.ready = true;
        if m.rigid && !m.shell { self.to_rim(slot); }
        wh
    }

    /// How many modes (from the first) a beater of contact radius `r_c` meets: all for a small one, else those before the
    /// second group of higher batter modes (docs §7.44).
    fn meets(&self, r_c: f64) -> usize {
        if r_c * self.p.j_first / self.radius < self.p.small_x { self.m.len() } else { self.n_first }
    }

    /// Static compliance of the batter modes above `j_max` under a Hertz pressure patch of radius r_c (docs §7.42):
    /// an ideal membrane of tension T, in wavenumbers, gives the patch's mean displacement per force
    /// (1 / 2πT) ∫ P(k r_c)² dk / k; the modes up to k_c = j_max / a are in the model, the rest is this spring.
    /// No allocation; a few thousand sines, only when the contact radius changes.
    fn residual_compliance(&self, r_c: f64) -> f64 {
        if !self.p.residual || self.p.j_max <= 0.0 || self.t_batter <= 0.0 { return 0.0; }
        let x0 = self.p.j_max / self.radius * r_c;
        let (n, span) = (4000, 400.0);
        let h = span / n as f64;
        let mut sum = 0.0;
        for i in 0..n {
            let x = x0 + (i as f64 + 0.5) * h;
            let pf = hertz_filter(x);
            sum += pf * pf / x * h;
        }
        sum / (2.0 * PI * self.t_batter)
    }

    fn aim(&mut self, k: usize, spot: Spot) { let a = &mut self.ahead[k]; a.key = Some(spot); a.own_done = 0; a.mixed = 0; }

    /// Goes on with `ahead[k]`: at most about so many modes looked up, or so many coefficients of the mixing used; false when done.
    fn prepare(&mut self, k: usize, modes: usize, coefs: usize) -> bool {
        let Some(Spot { r_c, .. }) = self.ahead[k].key else { return false };
        let (n, nall) = (self.meets(r_c), self.m.len());
        let a = &mut self.ahead[k];
        let Some(Spot { r, th, r_c }) = a.key else { return false };
        if a.own_done < n {
            if self.hf_rc != r_c {
                for (h, k) in self.hf.iter_mut().zip(&self.keff) { *h = hertz_filter(k * r_c); }
                self.hf_rc = r_c;
            }
            // neighbours in the list mostly share the angular order
            let (mut mm, mut sc) = (u16::MAX, (0.0, 0.0));
            let to = n.min(a.own_done.saturating_add(modes));
            for i in a.own_done..to {
                let rv = interp(&self.radial[i * NR..(i + 1) * NR], r);
                if self.m[i] != mm { mm = self.m[i]; sc = (mm as f64 * th).sin_cos(); }
                a.own[i] = rv * if self.is_sin[i] { sc.0 } else { sc.1 } * self.hf[i];
            }
            a.own_done = to;
            if to == n { for x in &mut a.own[n..nall] { *x = 0.0; } }
            if to == n { if self.mix_c.is_empty() { a.w.copy_from_slice(&a.own); a.mixed = n; } else { for (t, &i) in a.by_f.iter_mut().zip(&self.by_f) { *t = a.own[i as usize] as f32; } } }
            return a.mixed < n;
        }
        let mut left = coefs;
        while a.mixed < n && left > 0 {
            let i = a.mixed;
            let row = &self.mix_c[self.mix_start[i]..self.mix_start[i + 1]];
            a.w[i] = self.mix_d[i] * a.own[i] + dot32(row, &a.by_f[self.mix_from[i]..self.mix_from[i] + row.len()]);
            a.mixed += 1;
            left = left.saturating_sub(row.len().max(1));
        }
        a.mixed < n
    }
    fn work_ahead(&mut self) -> bool { (0..2).any(|k| self.prepare(k, AHEAD_MODES, AHEAD_COEFS)) }

    /// The spot (r/a, θ) of a stroke, by the hand that plays it and its scatter.
    fn spot(&self, position: f64, hand: bool, (j1, j2): (f64, f64)) -> (f64, f64) {
        ((position_to_r(position, self.p.r_usual) + 2.0 * self.p.strike_jitter * j1).clamp(0.0, 0.95),
            if hand { self.p.hand_dth } else { -self.p.hand_dth } + 5.0 * self.p.strike_jitter * j2)
    }
    /// The next stroke will probably be like `s`: sets its spots as the work to do ahead.
    fn expect(&mut self, s: &Stroke) {
        for a in &mut self.ahead { a.key = None; }
        self.ahead_in = AHEAD_AFTER;
        // a Rute's twigs fall where they like, most of them later than the stroke
        if s.beater.name == "Rute" { return; }
        let rng = self.rng;
        let j = (self.rand() - 0.5, self.rand() - 0.5);
        self.rng = rng;
        let (r, th) = self.spot(s.position, !self.hand, j);
        let r_c = Contact::from_beater(&s.beater).r_c;
        let edge = Spot { r: self.p.rim_couple_r, th, r_c };
        match (self.kind == Kind::Tomtom, s.art) {
            (true, Art::Extra(0)) => { self.aim(0, Spot { r: self.p.rimshot_r, th, r_c }); self.aim(1, edge); }
            (true, Art::Extra(1)) | (false, Art::Extra(0)) => self.aim(0, edge),
            _ => self.aim(0, Spot { r, th, r_c }),
        }
    }

    /// The part of a blow on the hoop that reaches the head at its edge.
    fn to_rim(&mut self, slot: usize) {
        let (k, g) = (self.p.rim_couple, self.p.rim_piston);
        let nw = self.mallets[slot].nw;
        for (w, p) in self.mallets[slot].w[..nw].iter_mut().zip(&self.pist) { *w = (*w as f64 * k + g * p) as f32; }
    }

    /// Plays a stroke. The caller then sets the work for the next one (`expect`).
    fn play(&mut self, s: Stroke) {
        // articulation: the hand on the head stays for muted strokes, leaves for the others; a strike ends a damp
        let mute = s.art == Art::Muted || s.hand;
        if mute != self.mute || s.muffle != self.p.muffle || self.damped {
            self.mute = mute; self.p.muffle = s.muffle; self.damped = false; self.update_coeffs(true);
        }
        self.hand = !self.hand;
        let j = (self.rand() - 0.5, self.rand() - 0.5);
        let (r, th) = self.spot(s.position, self.hand, j);
        let v = vel_to_speed(s.vel);
        // above ff (4.39 m/s, velocity 110) the table's rise to its fff speed is scaled down to end at max_speed, so
        // 110..120 still gets louder
        let v = if v > 4.39 && self.p.max_speed < 9.45 { 4.39 * (v / 4.39).powf((self.p.max_speed / 4.39).ln() / (9.45f64 / 4.39).ln()) } else { v };
        let v = if s.in_roll { (v * self.p.roll_speed_scale).min(self.p.roll_max_speed) } else { v };
        if self.kind == Kind::Tomtom && matches!(s.art, Art::Extra(0) | Art::Extra(1)) {
            let mut c = Contact::from_beater(&s.beater);
            c.mass *= self.p.beater_mass_scale;
            if s.art == Art::Extra(0) {
                // rimshot: the stick across the hoop and the head near it at the same time
                let ch = Contact { mass: c.mass * self.p.rimshot_share, ..c };
                let cr = Contact { mass: c.mass * (1.0 - self.p.rimshot_share), ..c };
                let slot = self.launch(ch, self.p.rimshot_r, th, v, 0.0);
                self.mallets[slot].twig = false;
                let stick = self.p.stick_gain > 0.0 && s.beater.name == "Stick";
                if stick { self.mallets[slot].twig = true; self.set_stick(slot); }
                let slot = self.launch_rim(cr, th, v, 0.0);
                self.mallets[slot].twig = false;
                // one stick: its own vibration is that of the stroke on the head (a second bank on the hoop's contact
                // counted the stick twice and raised the rimshot's peak by ≈ 7 dB)
                self.set_gain(slot, self.p.rimshot_hoop_level);
            } else {
                let slot = self.launch_shell(c, th, v);
                self.mallets[slot].twig = false;
                self.set_gain(slot, self.p.shell_level);
                if self.p.stick_gain > 0.0 && s.beater.name == "Stick" { self.mallets[slot].twig = true; self.set_stick(slot); }
            }
            return;
        }
        let rim = s.art == Art::Extra(0);
        if s.beater.name == "Rute" {
            // a bundle of thin rods: several small contacts spread over the brush's footprint, landing within
            // `twig_spread_s`; each twig's own bending modes ring (set_twig)
            let twigs = self.p.twigs.min(MAX_MALLETS);
            self.rattle_slots = 0;
            let tw = Beater { name: "twig", hardness: self.p.twig_hardness, mass_g: s.beater.mass_g / twigs as f64, radius_mm: self.p.twig_radius_mm };
            let mut c = Contact::from_beater(&tw);
            c.mass *= self.p.beater_mass_scale;
            let spread = s.beater.radius_mm * 1e-3 / self.radius;
            for _ in 0..twigs {
                let (u1, u2, u3, u4) = (self.rand(), self.rand(), self.rand(), self.rand());
                let rr = (r + spread * (u1 - 0.5)).clamp(0.0, 0.95);
                let tt = th + spread * (u2 - 0.5) / rr.max(0.1);
                let (vv, dl) = (v * (0.85 + 0.3 * u3), u4 * if rim { self.p.rim_twig_spread_s } else { self.p.twig_spread_s } * self.sr);
                let slot = if rim {
                    let ct = Contact { mass: self.p.rim_tip_mass, ..Contact::from_beater(&Beater { hardness: self.p.rim_twig_hardness, ..tw }) };
                    self.launch_rim(ct, tt, vv, dl)
                } else { self.launch(c, rr, tt, vv, dl) };
                self.mallets[slot].twig = true;
                self.set_gain(slot, self.p.rute_level * if rim { self.p.rim_level } else { 1.0 });
                self.set_twig(slot);
                self.rattle_slots |= 1 << slot;
            }
            self.rattle = v * if rim { self.p.rattle_rim } else { self.p.rattle_head };
            self.rattle_decay = (-self.dt / self.p.rattle_tau.max(1e-4)).exp();
            self.burst = if rim { self.rattle * self.p.rim_burst } else { 0.0 };
            self.burst_decay = (-self.dt / self.p.rim_burst_tau.max(1e-4)).exp();
            for _ in 0..self.p.twig_bounces.min(MAX_MALLETS - twigs) {
                let (u1, u2, u3, u4) = (self.rand(), self.rand(), self.rand(), self.rand());
                let rr = (r + spread * (u1 - 0.5)).clamp(0.0, 0.95);
                let tt = th + spread * (u2 - 0.5) / rr.max(0.1);
                let tb = (-(1.0 - u4).max(1e-6).ln() * self.p.twig_bounce_s).min(0.1);
                let vv = v * self.p.twig_bounce_v * (0.3 + 1.4 * u3) * if rim { (-tb / self.p.rim_bounce_tau).exp() } else { 1.0 };
                let dl = tb * self.sr;
                let slot = if rim {
                    let ct = Contact { mass: self.p.rim_tip_mass, ..Contact::from_beater(&Beater { hardness: self.p.rim_twig_hardness, ..tw }) };
                    self.launch_rim(ct, tt, vv, dl)
                } else { self.launch(c, rr, tt, vv, dl) };
                self.mallets[slot].twig = true;
                self.set_gain(slot, self.p.rute_level * if rim { self.p.rim_level } else { 1.0 });
                self.set_twig(slot);
            }
        } else {
            let mut c = Contact::from_beater(&s.beater);
            c.mass *= self.p.beater_mass_scale;
            let slot = if rim { self.launch_rim(c, th, v, 0.0) } else { self.launch(c, r, th, v, 0.0) };
            self.mallets[slot].twig = false;
            if self.p.stick_gain > 0.0 && s.beater.name == "Stick" { self.mallets[slot].twig = true; self.set_stick(slot); }
            if s.in_roll && !rim && self.p.roll_follow_hz > 0.0 {
                // the beater starts above the head as the contact will see it (without the slow modes)
                let wc = 2.0 * PI * self.p.roll_follow_hz;
                let ms = &mut self.mallets[slot];
                let low: f64 = (0..self.m.len()).filter(|&i| self.w0[i] < wc).map(|i| ms.w[i] as f64 * self.q[i] as f64).sum();
                ms.y -= low; ms.y_prev -= low; ms.follow = true;
                // and the head's give it sees (the implicit contact solve) without them too
                ms.g_w = (0..self.m.len()).filter(|&i| self.w0[i] >= wc).map(|i| self.b[i] * (ms.w[i] as f64).powi(2)).sum();
            }
            if rim { self.set_gain(slot, self.p.rim_stick_level * self.p.rim_level); }
        }
    }
}

impl Model for GranCassa {
    fn set_distance(&mut self, d: f64) { self.set_listener_distance(d); }
    fn strike(&mut self, s: Stroke) { self.play(s); self.expect(&s); }

    fn damp(&mut self) {
        if !self.damped { self.damped = true; self.update_coeffs(true); }
    }

    fn silence(&mut self) {
        self.q.fill(0.0); self.v.fill(0.0); self.jump = (0.0, 0.0); self.delay.fill(0.0);
        for m in self.mallets.iter_mut() { m.active = false; }
        for x in self.tw_q.iter_mut().chain(self.tw_q1.iter_mut()).chain(self.tw_q2.iter_mut()) { *x = 0.0; }
        self.rattle = 0.0; self.burst = 0.0;
        for x in self.nb_q.iter_mut().chain(self.nb_q1.iter_mut()) { *x = 0.0; }
        self.nb_s = 0.0; self.nb_y = 0.0;
        self.tw_on = false; self.tw_slots = 0; self.tw_hz = [0.0; 4];
        self.hp_q = [0.0; HOOP_MODES]; self.hp_q1 = [0.0; HOOP_MODES]; self.sh_q = [0.0; HOOP_MODES]; self.sh_q1 = [0.0; HOOP_MODES]; self.hp_on = false; self.kn_q = [0.0; 6]; self.kn_q1 = [0.0; 6]; self.kn_q2 = [0.0; 6];
        self.eb = 0.0; self.ec = 0.0; self.ten = true; self.since = 0; self.runs.wake_only(self.n_first); self.sleeping = true;
    }

    fn is_silent(&self) -> bool { self.sleeping }

    fn tick(&mut self) -> f64 {
        if self.sleeping { return 0.0; }
        if self.ahead_in > 0 { self.ahead_in -= 1; } else { self.work_ahead(); }
        let dt = self.dt;
        // 1) resonators with the Berger tension of each head (explicit: the strain energies were summed from q^n in the
        //    previous sample's output loop). A': the explicit tension term may not take a mode past the scheme's
        //    stability limit (|a1 − c| < 1 + a2): a hard stick on a small head raised the tension enough to blow up its
        //    highest modes (6", ff)
        let (dtb, dtc) = if self.p.berger && self.ten { (self.c_nl * self.eb, self.c_nl * self.ec) } else { (0.0, 0.0) };
        let ten = self.p.berger && self.ten;
        let cap = dtb * self.cap_b + dtc * self.cap_c >= 1.0;
        let any = self.mallets.iter().any(|m| m.active);
        let mut sums = modal::step(&self.runs, self.nk, &mut self.q, &mut self.v, &self.cf, dtb, dtc, ten, cap);
        let look = self.since + 1 >= LOOK;
        self.since = if look { 0 } else { self.since + 1 };
        // 1a) Rute: twigs slapping each other
        if (self.rattle > 1e-9 || self.burst > 1e-9) && self.rattle_slots != 0 {
            let (u1, u2, u3) = (self.rand(), self.rand(), self.rand());
            if u1 < self.p.rattle_rate * dt {
                let n = self.rattle_slots.count_ones();
                let mut pick = ((u2 * n as f64) as u32).min(n - 1);
                let mut slot = 0;
                for sl in 0..MAX_MALLETS { if self.rattle_slots & (1 << sl) != 0 { if pick == 0 { slot = sl; break; } pick -= 1; } }
                let f = (self.rattle + self.burst) * (0.3 + 1.4 * u3);
                for k in slot * TW_MODES..(slot + 1) * TW_MODES { self.tw_q[k] += 2.0 * self.tw_b[k] * f; }
                self.tw_on = true; self.tw_slots |= 1 << slot;
        self.tw_slots |= 1 << slot;
            }
            self.rattle *= self.rattle_decay;
            self.burst *= self.burst_decay;
        }
        // 1b) Rute twigs' bending modes (free step); the tip deflection 2·Σq enters the contact below
        if self.tw_on {
            for slot in 0..MAX_MALLETS {
                if self.tw_slots & (1 << slot) == 0 { continue; }
                let r = slot * TW_MODES..(slot + 1) * TW_MODES;
                let (q, q1, q2, a1, a2) = (&mut self.tw_q[r.clone()], &mut self.tw_q1[r.clone()], &mut self.tw_q2[r.clone()], &self.tw_a1[r.clone()], &self.tw_a2[r.clone()]);
                for k in 0..TW_MODES {
                    let qn = a1[k] * q[k] - a2[k] * q1[k];
                    q2[k] = q1[k]; q1[k] = q[k]; q[k] = qn;
                }
                // a bank that has died away rests until its next blow
                if look && !(self.mallets[slot].active && self.mallets[slot].twig) && r.clone().all(|k| (self.tw_g[k] * self.tw_q[k]).abs() < 1e-9 && (self.tw_g[k] * self.tw_q1[k]).abs() < 1e-9) {
                    self.tw_q[r.clone()].fill(0.0); self.tw_q1[r.clone()].fill(0.0); self.tw_q2[r].fill(0.0);
                    self.tw_slots &= !(1 << slot);
                }
            }
            if self.tw_slots == 0 { self.tw_on = false; }
        }
        // 1c) the hoop
        if self.hp_on {
            for k in 0..6 {
                let qn = self.kn_a1[k] * self.kn_q[k] - self.kn_a2[k] * self.kn_q1[k];
                self.kn_q2[k] = self.kn_q1[k]; self.kn_q1[k] = self.kn_q[k]; self.kn_q[k] = qn;
            }
            let mut e = 0.0f64;
            for k in 0..HOOP_MODES {
                let qn = self.hp_a1[k] * self.hp_q[k] - self.hp_a2[k] * self.hp_q1[k];
                self.hp_q1[k] = self.hp_q[k]; self.hp_q[k] = qn;
                e = e.max((self.hp_g[k] * qn).abs());
            }
            let mut es = 0.0f64;
            if self.p.shell_gain > 0.0 {
                for k in 0..HOOP_MODES {
                    let qn = self.sh_a1[k] * self.sh_q[k] - self.sh_a2[k] * self.sh_q1[k];
                    self.sh_q1[k] = self.sh_q[k]; self.sh_q[k] = qn;
                    es = es.max((self.sh_g[k] * qn).abs());
                }
            }
            if e * self.p.hoop_gain < 1e-9 && es * self.p.shell_gain < 1e-9 && !self.mallets.iter().any(|m| m.active && m.rigid) { self.hp_on = false; }
        }
        // 2) mallets: implicit Hunt–Crossley contact (δ^{n+1} = δ_free − C F, C = dt²/m + Σ b w²; F by bisection)
        self.last_force = 0.0;
        let retire = (0.005 * self.sr) as u32;
        for slot in 0..MAX_MALLETS {
            let m = &self.mallets[slot];
            if m.active && !m.ready && m.age + 1 + PLACE >= m.land_at { self.weigh(slot); }
        }
        for (slot, ms) in self.mallets.iter_mut().enumerate().filter(|(_, m)| m.active) {
            ms.age += 1;
            let k0 = slot * TW_MODES;
            // far above the head (before landing): no need to look at the head yet
            let near = ms.touched || ms.age + PLACE >= ms.land_at;
            let (tip, gt) = if near && ms.twig && !ms.rigid { (2.0 * self.tw_q[k0..k0 + TW_MODES].iter().sum::<f64>(), 4.0 * self.tw_b[k0..k0 + TW_MODES].iter().sum::<f64>()) } else { (0.0, 0.0) };
            let head = if ms.rigid || !near { 0.0 } else {
                let low = if ms.follow { self.low.iter().map(|&i| ms.w[i as usize] as f64 * self.q[i as usize] as f64).sum::<f64>() } else { 0.0 };
                (dot32(&ms.w[..ms.nw], &self.q[..ms.nw]) - low) / ms.g
            };
            // a delayed landing (Rute twigs and their bounces, up to 0.1 s): the head has moved since the launch, so the
            // beater is put back a few samples above where the head is now, with its speed. Placed at launch only, it
            // could find the head already far past it (a roll swings the head by millimetres) and land with one huge
            // force sample (+22 dBFS spikes in Rute rolls, 2026-12-19).
            if !ms.touched && ms.land_at > PLACE && ms.age + PLACE == ms.land_at {
                let vs = ms.y - ms.y_prev;
                ms.y = head + tip - 6.0 * vs; ms.y_prev = ms.y - vs;
            }
            let yfree = 2.0 * ms.y - ms.y_prev;
            let dfree = if near { yfree - tip - head } else { -1.0 };
            let mut force = 0.0;
            if dfree > 0.0 {
                let c = dt * dt / ms.c.mass + if ms.rigid { 0.0 } else { ms.g_w + ms.g_res } + gt;
                force = contact_force(dfree, c, ms.c.k_c, ms.c.alpha, ms.c.lambda, ms.delta_prev, dt, ms.f);
            }
            ms.f = force;
            let delta = dfree - (dt * dt / ms.c.mass + if force > 0.0 { (if ms.rigid { 0.0 } else { ms.g_w + ms.g_res }) + gt } else { 0.0 }) * force;
            ms.y_prev = ms.y;
            ms.y = yfree - dt * dt * force / ms.c.mass;
            ms.delta_prev = delta;
            if force > 0.0 {
                ms.touched = true;
                ms.free_for = 0;
                let fg = force * ms.g;
                let nw = ms.nw;
                let (sb, sc) = push(&mut self.q[..nw], &mut self.v[..nw], &self.cf, &ms.w[..nw], fg);
                sums.ab += sb; sums.ac += sc;
                self.runs.wake_to(nw); self.ten = true;
                self.last_force += force;
                if ms.twig { for k in k0..k0 + TW_MODES { self.tw_q[k] += 2.0 * self.tw_b[k] * force; } }
                if ms.rigid && ms.shell {
                    for k in 0..HOOP_MODES { self.sh_q[k] += self.sh_b[k] * (self.sh_n[k] * ms.th).cos() * fg; }
                } else if ms.rigid {
                    for k in 0..HOOP_MODES { self.hp_q[k] += self.hp_b[k] * (self.hp_n[k] * ms.th).cos() * fg; }
                    for k in 0..6 { self.kn_q[k] += self.kn_b[k] * fg; }
                }
            } else if ms.touched { ms.free_for += 1; }
            // the player lifts the beater: 5 ms after it left the head (a stroke that never landed: after 0.5 s)
            if ms.free_for > retire || ms.age as f64 > 0.5 * self.sr { ms.active = false; }
        }
        if self.last_force > 0.0 { self.contact_samples += 1; self.max_contact_samples = self.max_contact_samples.max(self.contact_samples); }
        else { self.contact_samples = 0; }
        // 3) far-field pressure: d/dt of Σ g · velocity (summed in the step and with each blow), the carry head's part
        //    delayed by L cosϑ / c; and the strain energies of q^{n+1} for the next sample's tension
        if self.ten {
            if self.last_force > 0.0 { (sums.eb, sums.ec) = modal::strain(&self.runs, self.nk, &self.q, &self.cf); }
            self.eb = sums.eb; self.ec = sums.ec;
        }
        let mut big = 0.0f64;
        let (ab, ac) = (sums.ab + self.jump.0, sums.ac + self.jump.1);
        self.jump = (0.0, 0.0);
        self.delay[self.delay_pos] = ac;
        let x = self.delay_samples;
        let i0 = x as usize; let fr = x - i0 as f64;
        let rd = |k: usize| self.delay[(self.delay_pos + DELAY_LEN - k) % DELAY_LEN];
        let acd = rd(i0) * (1.0 - fr) + rd(i0 + 1) * fr;
        self.delay_pos = (self.delay_pos + 1) % DELAY_LEN;
        let mut y = self.p.out_gain * (ab + self.carry_amp * acd) * self.sr * self.sr;
        let y_heads = y;
        // Rute twigs ring on (even after the twig left the head): radiated ∝ ω · acceleration
        if self.hp_on {
            let mut ph = 0.0;
            for k in 0..HOOP_MODES { ph -= self.hp_g[k] * self.hp_q[k]; }
            y += self.p.hoop_gain * ph;
            let mut pk = 0.0;
            // acceleration as the second difference of q (−ω²q alone would also radiate the slow contact force itself)
            for k in 0..6 { pk += self.kn_w2[k] * (self.kn_q[k] - 2.0 * self.kn_q1[k] + self.kn_q2[k]); }
            y += self.p.knock_gain * pk;
            if self.p.shell_gain > 0.0 {
                let mut ps = 0.0;
                for k in 0..HOOP_MODES { ps -= self.sh_g[k] * self.sh_q[k]; }
                y += self.p.shell_gain * ps;
            }
        }
        if self.tw_on {
            let mut pt = 0.0;
            for slot in (0..MAX_MALLETS).filter(|sl| self.tw_slots & (1 << sl) != 0) {
                let r = slot * TW_MODES..(slot + 1) * TW_MODES;
                let (c, q, q1, q2) = (&self.tw_c[r.clone()], &self.tw_q[r.clone()], &self.tw_q1[r.clone()], &self.tw_q2[r]);
                let mut a = [0.0; TW_MODES];
                for k in 0..TW_MODES { a[k] = c[k] * (q[k] - 2.0 * q1[k] + q2[k]); }
                for k in (0..TW_MODES).step_by(4) { pt += (a[k] + a[k + 1]) + (a[k + 2] + a[k + 3]); }
            }
            // each mode's radiation weight holds at its own frequency; the slow part of the force (the train of
            // twig slaps is all one sign) would leak through the highest modes, but a thin rod (dipole, ka ≪ 1)
            // hardly radiates below ~150 Hz (∝ ω³): a 2nd-order high-pass there (B)
            let [b0, b1, b2, a1, a2] = self.tw_hp;
            let [x1, x2, y1, y2] = self.tw_hz;
            let yo = b0 * pt + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
            self.tw_hz = [pt, x1, yo, y1];
            y += yo;
        }
        // neighbours rung by this drum's heads' sound of the previous sample
        if !self.nb_q.is_empty() {
            let d = self.nb_gain * self.nb_y;
            let mut sn = 0.0;
            for k in 0..self.nb_q.len() {
                let qn = self.nb_a1[k] * self.nb_q[k] - self.nb_a2[k] * self.nb_q1[k] + self.nb_bf[k] * d;
                sn += self.nb_g[k] * (qn - self.nb_q[k]);
                big = big.max(qn * qn);
                self.nb_q1[k] = self.nb_q[k]; self.nb_q[k] = qn;
            }
            self.nb_y = y_heads;
            y += sn - self.nb_s;
            self.nb_s = sn;
        }
        if look && !any {
            self.runs.cull32(0, &mut self.q, &mut self.v, &self.cf);
            if 0.5 * self.c_nl * (self.eb * self.pitch_b + self.ec * self.pitch_c) < TENSION_MIN { self.ten = false; }
        }
        // sleep when silent (saves the loops of an idle slot)
        if !any && self.runs.is_empty() && big < 1e-20 && !self.tw_on && !self.hp_on { self.quiet_count += 1; if self.quiet_count > 4096 { self.silence(); } } else { self.quiet_count = 0; }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48000.0;
    fn stroke(vel: f64, b: usize, pos: f64, art: Art) -> Stroke {
        Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: pos, beater: Kind::GranCassa.beaters()[b], muffle: false, hand: false }
    }
    fn run(gc: &mut GranCassa, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| gc.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt() }

    #[test]
    fn louder_strokes_are_louder_and_stay_finite() {
        let mut last = 0.0;
        for (b, v) in [(0, 0.3), (0, 0.6), (0, 0.95), (2, 0.95), (3, 0.95)] {
            let mut gc = GranCassa::new(2, SR);
            gc.strike(stroke(v, b, 0.5, Art::Hit));
            let x = run(&mut gc, 2.0);
            assert!(x.iter().all(|v| v.is_finite()));
            let r = rms(&x[..(0.5 * SR) as usize]);
            if b == 0 { assert!(r > last, "felt velocity {v}: rms {r} not above {last}"); last = r; }
            // it rings and decays
            assert!(rms(&x[(1.5 * SR) as usize..]) < r);
        }
    }

    /// A repeated stroke finds its work done ahead, and the sound is the same to the bit when nothing was done ahead.
    #[test]
    fn work_done_ahead_changes_nothing() {
        for tom in [false, true] {
            let new = || if tom { crate::tomtom::new(2, SR) } else { GranCassa::new(2, SR) };
            let beaters = if tom { Kind::Tomtom.beaters() } else { Kind::GranCassa.beaters() };
            let (mut a, mut b) = (new(), new());
            let plain = |a: &GranCassa| a.ahead[0].key.is_some() && a.ahead.iter().all(|x| x.key.map_or(true, |k| x.mixed == a.meets(k.r_c)));
            assert!(plain(&a));
            // three alike, another art, another beater and spot, and one too soon for the work to be done
            for (k, (beater, pos, art, gap)) in [(0, 0.5, Art::Hit, 3000), (0, 0.5, Art::Hit, 3000), (0, 0.5, Art::Hit, 3000), (0, 0.5, Art::Extra(0), 3000),
                (0, 0.5, Art::Extra(0), 3000), (2, 0.5, Art::Hit, 3000), (0, 0.5, Art::Hit, 3000), (1, 0.8, Art::Hit, 700), (1, 0.8, Art::Hit, 3000)].into_iter().enumerate() {
                let s = Stroke { beater: beaters[beater], ..stroke(0.5 + 0.05 * k as f64, 0, pos, art) };
                for x in &mut b.ahead { x.key = None; }
                a.strike(s); b.strike(s);
                for i in 0..gap { b.ahead_in = u32::MAX; let (x, y) = (a.tick(), b.tick()); assert!(x == y, "tom {tom}, stroke {k}, sample {i}: {x} {y}"); }
                assert!(gap < 3000 || plain(&a), "tom {tom}, stroke {k}: not done");
            }
            // the spot was guessed right
            let next = a.ahead[0].key;
            a.strike(Stroke { beater: beaters[1], ..stroke(0.9, 0, 0.8, Art::Hit) });
            let m = a.mallets.iter().find(|m| m.active && next == Some(Spot { r: m.r, th: m.th, r_c: m.c.r_c }));
            assert!(m.is_some());
        }
    }

    #[test]
    fn damp_and_mute_shorten_the_sound() {
        let tail = |art: Art, damp_at: Option<f64>| {
            let mut gc = GranCassa::new(2, SR);
            gc.strike(stroke(0.7, 0, 0.5, art));
            let mut x = run(&mut gc, damp_at.unwrap_or(0.0));
            if damp_at.is_some() { gc.damp(); }
            x.extend(run(&mut gc, 1.5 - damp_at.unwrap_or(0.0)));
            rms(&x[(1.0 * SR) as usize..]) / rms(&x[..(0.2 * SR) as usize])
        };
        let free = tail(Art::Hit, None);
        // the hand mute, fitted to the owner's recording (docs §7.12), leaves a short low tail
        assert!(tail(Art::Muted, None) < 0.5 * free, "muted {} free {}", tail(Art::Muted, None), free);
        let mut gc = GranCassa::new(2, SR);
        gc.strike(Stroke { muffle: true, ..stroke(0.7, 0, 0.5, Art::Hit) });
        let x = run(&mut gc, 1.5);
        assert!(rms(&x[(1.0 * SR) as usize..]) / rms(&x[..(0.2 * SR) as usize]) < 0.5 * free);
        assert!(tail(Art::Hit, Some(0.3)) < 0.1 * free);
    }

    #[test]
    fn centre_strike_excites_only_axisymmetric_modes() {
        // an ideal head (no mixing by uneven tension) and one exact strike point
        let mut gc = GranCassa::with_params(2, SR, Params { mix: 0.0, strike_jitter: 0.0, ..Params::default() });
        gc.strike(stroke(0.7, 0, 0.0, Art::Hit));
        run(&mut gc, 0.1);
        let e = |pred: &dyn Fn(u16) -> bool| (0..gc.n_modes()).filter(|&i| pred(gc.m[i])).map(|i| (gc.q[i] as f64).powi(2)).sum::<f64>();
        assert!(e(&|m| m > 0) < 1e-9 * e(&|m| m == 0));
    }

    #[test]
    fn mode_mixing_is_built_and_stays_finite() {
        let mut gc = GranCassa::with_params(0, SR, Params { mix: 0.01, ..Params::default() });
        assert!(!gc.mix_c.is_empty() && gc.mix_c.iter().all(|c| c.abs() <= 0.7));
        gc.strike(stroke(1.0, 1, 0.5, Art::Hit));
        let x = run(&mut gc, 1.0);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 4.0) && rms(&x) > 1e-4);
        assert!(GranCassa::with_params(0, SR, Params { mix: 0.0, ..Params::default() }).mix_c.is_empty());
    }

    #[test]
    fn bigger_drum_is_lower() {
        let lowest = |s: u8| { let gc = GranCassa::new(s, SR); (0..gc.n_modes()).map(|i| gc.mode_info(i).1).fold(f64::MAX, f64::min) };
        assert!((1..tab::SIZES.len() as u8).all(|s| lowest(s - 1) > lowest(s)));
    }

    #[test]
    fn coupled_table_has_translation_below_breathing() {
        // m = 0: the lowest coupled mode moves both heads the same way along the axis (outward displacements of opposite
        // sign, no change of the enclosed volume); docs/GRAN_CASSA.md §2.3
        for ts in tab::SIZES.iter() {
            let m0: Vec<&tab::TabMode> = ts.modes.iter().filter(|md| md.m == 0).collect();
            assert!(m0[0].cb[0] * m0[0].cc[0] < 0.0);
            assert!(m0[0].share_b > 0.2 && m0[0].share_b < 0.8);
            assert!(m0[1..].iter().all(|md| md.f > m0[0].f));
        }
    }

    #[test]
    fn roll_with_rute_and_many_strokes_is_stable() {
        let mut gc = GranCassa::new(2, SR);
        let mut x = vec![];
        for k in 0..40 {
            gc.strike(stroke(0.8, 3, 0.8, Art::Hit));
            x.extend(run(&mut gc, 1.0 / 20.0));
            if k == 20 { assert!(gc.mallets.iter().filter(|m| m.active).count() <= MAX_MALLETS); }
        }
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 10.0));
    }

    #[test]
    fn speed_curve_is_monotonic() {
        let mut last = 0.0;
        for k in 1..=127 { let v = vel_to_speed(k as f64 / 127.0); assert!(v >= last); last = v; }
    }
}
