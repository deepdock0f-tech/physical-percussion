//! Tomtom: physical model by modal synthesis, on the Gran Cassa's two-headed drum engine (`gran_cassa`). Only the
//! table (`tomtom_table`, from analysis/tom_modes.py: the same zero-fit model of two heads + the air inside and outside,
//! at the tom's sizes and tuning) and the values below differ. Every value is explained, with its source and class
//! (A physical / A' numerical / B from a physical model / C fitted to a recording / D provisional), in docs/TOMTOM.md.
//!
//! Keys (docs/SPEC.md §3): F rimshot (the stick on the head near the hoop and on the hoop at once), G the shell.

use crate::gran_cassa::{GranCassa, Params, Spec};
use crate::kind::Kind;
use crate::tomtom_table as tab;

pub const TOMTOM: Spec = Spec { kind: Kind::Tomtom, sizes: &tab::SIZES, sigma: tab::SIGMA, h_head: tab::H_HEAD, m_max: tab::M_MAX };

/// Level only: the head's (`out_gain`), the hoop's, the shell's and the stick's output together, so that the loudest peak
/// over all keys, sizes and beaters at 127 (rolls with CC11 127), close microphone, is about −1 dBFS (docs/TOMTOM.md §9).
/// The gains above it are relative to the Gran Cassa's `out_gain`.
const LEVEL: f64 = 0.675;

/// The Tomtom's values (docs/TOMTOM.md §8). The Gran Cassa's Rute, knock and muffle values are not used here.
pub fn params() -> Params {
    Params {
        // A': higher batter modes. A stick reaches far higher than a felt mallet; j < 90 gives 6" ≈ 11 kHz, 16" ≈ 3.6 kHz
        j_max: 90.0, m_hi: 55, residual: false, j_first: 90.0,
        // C: internal loss, fitted to the owner's recording of 6–12" toms (docs/TOMTOM.md §7.1): a larger constant part
        // and a smaller rise with frequency than physical-timpani's clear timpani head (0.14 + 4.17 (f/1 kHz)^0.65 /s)
        gamma_int: 3.0, gamma_int_f: 2.5, gamma_int_exp: 0.65,
        // A: Mylar (as physical-timpani)
        e_mod: 4.5e9,
        // the hand: a smaller patch than on the bass drum (D)
        mute_r: 0.6, mute_radius: 0.045, mute_carry: 0.0,
        damp_radius: 0.06,
        // F: a steel triple-flange hoop (2.3 mm sheet; radial depth of the flanged section ≈ 8 mm, height 25 mm: D),
        // held by the tension rods (foundation, D); steel's loss is small, the head and rods add some (D). hoop_gain:
        // the hoop's radiation, set so that a rimshot is ≈ 2 LU above the plain stroke at 12", velocity 100 (D, §9)
        hoop_e: 200.0e9, hoop_rho: 7850.0, hoop_h: 0.008, hoop_b: 0.025, hoop_found_hz: 300.0, hoop_eta: 0.004, hoop_gain: 5.0 * LEVEL,
        knock_gain: 0.0,
        // the Gran Cassa's "the whole edge moves with the hoop" (fitted there to a 32\" rim recording) drove a 6\" head
        // without bound (rimshot at 127): off; the rimshot's head part is the stick on the head itself (D)
        rim_piston: 0.0,
        // G: a maple shell, 6 mm, plies crosswise (E around ≈ the mean of along / across the grain, 12 and 1 GPa: D)
        shell_gain: LEVEL, shell_e: 6.5e9, shell_rho: 700.0, shell_h: 0.006, shell_nu: 0.3, shell_eta: 0.015, shell_couple: 0.05,
        // D: a stick is held at a fulcrum ~13 cm from its butt; a 41 cm, 53 g stick (Wagner 2006) then has an effective
        // mass at its tip of ≈ 13 g = 0.27 × its mass
        beater_mass_scale: 0.27,
        // C: the stick's own vibration (hickory rod 41 cm, 14.5 mm: Params defaults), its gain and the hand's damping on it
        // fitted to the first 30 ms of the owner's recording (docs/TOMTOM.md §7.1)
        stick_gain: 3.0e-8 * LEVEL, stick_eta: 0.1,
        // C: the stick's modes only up to the recording's band (24 kHz sampling): above it nothing was fitted, and its modes
        // there raised the peak at 127 by ~7 dB (docs/TOMTOM.md §9)
        stick_f_max: 12000.0,
        // D: the shell's level, set at velocity 100 and 127 (docs/TOMTOM.md §9): a stick on the rigid shell has a crest
        // factor of ≈ 22 dB, so at 127 its peak and not its loudness is the limit (≈ 10 LU below the plain stroke)
        shell_level: 0.2,
        // D: a stick roll is rebound strokes, not a mallet carried on the head's slow swing
        roll_follow_hz: 0.0,
        // D: a roll's strokes after the first at half the speed of a single stroke of the same strength (CC11): with the
        // tom's short ring the roll at CC11 127 is then 1–2 LU above the loudest single stroke and its peak no higher
        roll_speed_scale: 0.5,
        // D: the fastest stroke ≈ 6.5 m/s (Wagner 2006's estimate of a forte stroke, matching Dahl's measurements)
        max_speed: 6.5,
        out_gain: 4.44e-2 * LEVEL,
        ..Params::default()
    }
}

/// How strongly the drum's own sound rings its neighbours (C: in the owner's recording of a set of toms the untouched
/// toms' fundamentals ring 20–33 dB under the struck one's; the neighbours here ring 25–38 dB under it: faint, as the owner
/// asked; docs/TOMTOM.md §10)
pub const NEIGHBOUR_GAIN: f64 = 3.0e2;

/// `size` = index into the Tomtom's size presets (6" .. 16"). Allocates (builds the other sizes once, for their
/// lowest modes: the neighbours of a set, docs/TOMTOM.md §10).
pub fn new(size: u8, sr: f64) -> GranCassa {
    let mut d = GranCassa::with_spec(&TOMTOM, size, sr, params());
    // only their table's axisymmetric modes are needed (m = 0, no higher modes), which keeps the build fast
    let others: Vec<GranCassa> = (0..tab::SIZES.len() as u8).filter(|&k| k != size).map(|k| GranCassa::with_spec(&TOMTOM, k, sr, Params { j_max: 0.0, m_hi: 0, table_m_max: 0, ..params() })).collect();
    d.add_neighbours(&others, NEIGHBOUR_GAIN);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Art;
    use crate::model::{Model, Stroke};

    const SR: f64 = 48000.0;
    fn stroke(vel: f64, b: usize, art: Art) -> Stroke {
        Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Tomtom.beaters()[b], muffle: false, hand: false }
    }
    fn run(gc: &mut GranCassa, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| gc.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt() }

    #[test]
    fn bigger_tom_is_lower_and_tuned_as_the_table() {
        let lowest = |s: u8| { let gc = new(s, SR); (0..gc.n_modes()).map(|i| gc.mode_info(i).1).fold(f64::MAX, f64::min) };
        assert!((1..tab::SIZES.len() as u8).all(|s| lowest(s - 1) > lowest(s)));
    }

    #[test]
    fn every_key_and_size_stays_finite_and_louder_is_louder() {
        for s in 0..tab::SIZES.len() as u8 {
            let mut last = 0.0;
            for v in [0.3, 0.6, 1.0] {
                let mut gc = new(s, SR);
                gc.strike(stroke(v, 0, Art::Hit));
                let x = run(&mut gc, 1.0);
                assert!(x.iter().all(|v| v.is_finite()), "size {s} velocity {v}");
                let r = rms(&x[..(0.3 * SR) as usize]);
                assert!(r > last, "size {s}: velocity {v} not louder"); last = r;
                assert!(rms(&x[(0.7 * SR) as usize..]) < r);
            }
            for art in [Art::Muted, Art::Extra(0), Art::Extra(1)] {
                for b in 0..Kind::Tomtom.beaters().len() {
                    let mut gc = new(s, SR);
                    gc.strike(stroke(1.0, b, art));
                    assert!(run(&mut gc, 0.5).iter().all(|v| v.is_finite() && v.abs() < 4.0), "size {s} {art:?} beater {b}");
                }
            }
        }
    }
}
