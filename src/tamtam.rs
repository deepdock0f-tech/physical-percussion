//! Tam-tam: the plate of `cymbal` with the modes of a slightly domed disc and its turned-back rim (`tamtam_table`, from
//! analysis/tam_modes.py), struck on the face by heavy beaters. docs/TAMTAM.md has the reasoning, the sources and the class of every value.
//!
//! `new` allocates; everything else does not.

use crate::cymbal::{Cymbal, Params};
use crate::keymap::Art;
use crate::model::{Hold, Model, Stroke};
use crate::tamtam_table::{RADII, T28, T32, T38};

/// Values of the tam-tam (class: docs/TAMTAM.md §6).
pub fn params() -> Params {
    Params {
        radii: &RADII, thick: 2.35e-3, cup: false, spot: Some([0.05, 0.47, 0.95]), speed: Some([3.3, 1.0]),
        loss: 0.037, loss_exp: 0.484, split: 0.04, split_even: 1.0, split_first: 0.125, uneven: 0.8, mix: 0.979, mix_low: 0.25, wide: 2.19, g_max: 3.98,
        flow: 1380.0, flow_f: -0.105, flow4: 12.7, flow_max: 0.14,
        hand: 1000.0, hand_f: 0.8, hand_mix: 0.52, hand_min: 0.23, hand_w: 0.31,
        top_hz: 15000.0, gain: 0.013, hands_apart: 2.4,
        scrape_from: 0.286, scrape_to: 0.95, scrape_in: 0.05, scrape_fade: 0.1, scrape_step: 3.0e-5, scrape_v: 0.165,
        scrape_imp: 2.0e-4, scrape_t: 4.0e-5, scrape_give: 7.9e-4,
        ..Params::default()
    }
}

pub struct Tamtam { plate: Cymbal }

impl Tamtam {
    pub fn new(size: u8, sr: f64) -> Self { Self::with(size, sr, params()) }
    pub fn with(size: u8, sr: f64, p: Params) -> Self {
        let table = match size { 0 => T28, 1 => T32, _ => T38 };
        let mut plate = Cymbal::plate(table, 16 + size, 1.0, sr, p); plate.stand_alone();
        Tamtam { plate }
    }
}

impl Model for Tamtam {
    fn strike(&mut self, s: Stroke) {
        // the scratch is number 1 (G) here as on the cymbal; there is no cup and no edge stroke
        if matches!(s.art, Art::Extra(i) if i != 1) { return; }
        // the hand's pressure is `press`'s, the same before and after a stroke
        self.plate.now();
        self.plate.strike(Stroke { art: if s.art == Art::Muted { Art::Hit } else { s.art }, hand: false, ..s });
    }
    /// by the square: the upper half of the way fades the sound slowly, the lower end stops it
    fn press(&mut self, x: f64) { self.plate.lay(x * x); }
    fn hold(&mut self, _: Option<Hold>) {}
    fn lift(&mut self) { self.plate.now(); self.plate.lift(); }
    fn damp(&mut self) { self.plate.lay(1.0); }
    fn silence(&mut self) { self.plate.silence(); }
    fn is_silent(&self) -> bool { self.plate.is_silent() }
    fn tick(&mut self) -> f64 { self.plate.tick() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn st(art: Art, vel: f64, b: usize, roll: f64) -> Stroke { Stroke { art, vel, in_roll: roll > 0.0, roll_interval: roll, position: 0.5, beater: Kind::Tamtam.beaters()[b], muffle: false, hand: false } }
    fn run(t: &mut Tamtam, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }
    /// what is left above about 2 kHz (four differences in a row)
    fn high(x: &[f64]) -> f64 { let mut y = x.to_vec(); for _ in 0..4 { y = y.windows(2).map(|w| w[1] - w[0]).collect(); } rms(&y) }

    #[test]
    fn stays_finite_and_below_full_scale() {
        for size in 0..3 { for b in 0..Kind::Tamtam.beaters().len() {
            let mut t = Tamtam::new(size, SR); let mut p = 0f64;
            for i in 0..(3.0 * SR) as usize { if i % 3428 == 0 { t.strike(st(Art::Hit, 1.0, b, 1.0 / 14.0)); } let x = t.tick(); assert!(x.is_finite()); p = p.max(x.abs()); }
            assert!(p > 0.03 && p < 0.89, "size {size} beater {b}: {p}");
        } }
    }
    /// `stand_alone` only saves work: against a plate that goes sample by sample, with everything arriving in the middle of a step
    #[test]
    fn running_ahead_changes_nothing() {
        for b in [0, 3] {
            let mut fast = Tamtam::new(0, SR); let mut plain = Tamtam { plate: Cymbal::plate(T28, 16, 1.0, SR, params()) };
            let (mut diff, mut all) = (0.0, 0.0);
            for i in 0..(1.5 * SR) as usize {
                for t in [&mut fast, &mut plain] {
                    match i {
                        5 | 9_617 | 9_700 => t.strike(st(Art::Hit, 0.8, b, 0.0)),
                        20_011 => t.strike(st(Art::Extra(1), 0.7, b, 0.0)),
                        30_003 => t.lift(),
                        40_021 => t.strike(st(Art::Hit, 0.5, b, 0.0)),
                        50_007 => t.press(0.8),
                        60_013 => t.press(0.0),
                        _ => {}
                    }
                }
                let (x, y) = (fast.tick(), plain.tick()); diff += (x - y) * (x - y); all += y * y;
            }
            let off = (diff / all).sqrt(); assert!(off < 1e-4, "beater {b}: {off:e}");
        }
    }
    #[test]
    fn a_strong_stroke_brightens_after_the_attack_a_soft_one_hardly() {
        let grow = |v: f64| { let mut t = Tamtam::new(1, SR); t.strike(st(Art::Hit, v, 0, 0.0)); let x = run(&mut t, 1.6); high(&x[4800..9600]).recip() * high(&x[62400..76800]) };
        let (soft, loud) = (grow(0.3), grow(0.8));
        assert!(loud > 3.0 && loud > 2.0 * soft, "{soft} {loud}");
    }
    #[test]
    fn louder_with_velocity() {
        let mut last = 0.0;
        for v in [0.1, 0.3, 0.5, 0.7, 0.85, 1.0] { let mut t = Tamtam::new(1, SR); t.strike(st(Art::Hit, v, 0, 0.0)); let r = rms(&run(&mut t, 1.0)); assert!(r > 1.2 * last, "{v}: {r} {last}"); last = r; }
    }
    /// the harder it is pressed the faster it fades, and even a firm hand at one place does not stop the whole at once
    #[test]
    fn a_hand_fades_it_by_its_pressure() {
        let left = |x: f64| { let mut t = Tamtam::new(1, SR); t.strike(st(Art::Hit, 0.6, 0, 0.0)); run(&mut t, 1.0); t.press(x); run(&mut t, 1.5); rms(&run(&mut t, 0.5)) };
        let l: Vec<f64> = [0.0, 0.25, 0.5, 0.75, 1.0].iter().map(|&x| left(x)).collect();
        assert!(l.windows(2).all(|w| w[1] < 0.9 * w[0]), "{l:?}");
        assert!(l[4] < 0.2 * l[0] && l[4] > 0.01 * l[0], "{l:?}");
    }
    #[test]
    fn the_scratch_is_short_and_lifts_with_the_key() {
        // quick above 5 kHz while the metal is drawn, over soon after the key is released
        let mut t = Tamtam::new(1, SR); t.strike(st(Art::Extra(1), 0.5, 0, 0.0)); let x = run(&mut t, 2.0);
        assert!(high(&x[72000..]) < 0.2 * high(&x[9600..19200]));
        let mut t = Tamtam::new(1, SR); t.strike(st(Art::Extra(1), 0.5, 0, 0.0)); run(&mut t, 0.2); t.lift(); let y = run(&mut t, 1.8);
        assert!(high(&y[9600..19200]) < 0.5 * high(&x[19200..28800]), "{} {}", high(&y[9600..19200]), high(&x[19200..28800]));
    }
    #[test]
    fn the_other_keys_are_silent() {
        let mut t = Tamtam::new(1, SR);
        for i in [0, 2, 3, 4] { t.strike(st(Art::Extra(i), 1.0, 0, 0.0)); }
        assert!(run(&mut t, 0.1).iter().all(|x| *x == 0.0));
    }
}
