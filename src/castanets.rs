//! Concert castanets on handles: a physical model. docs/CASTANETS.md has the reasoning, the sources and the class of every value.
//!
//! - One castanet is two wooden cups that clap together. The air shut in between them rings and comes out through the gap at the rim;
//!   the width of the gap decides the pitch. Both that air and the cups' own vibrations are worked out beforehand (`castanets_table`,
//!   from analysis/cast_modes.py).
//! - A clap: the cups close with a speed, meet at the mouth (Hertz, with a loss) and part a little again, which widens the gap.
//! - A slot holds two castanets, one per hand. Keys choose one or both hands, on the thigh or in the air; CC23 how far the hands are apart.
//!
//! `new` allocates; everything else does not.

use crate::castanets_table::{Air, AIR, CUPS, GAP0, GAP_STEP, MOUTH_MASS, SPHERE};
use crate::keymap::Art;
use crate::modal::contact_force;
use crate::model::{Model, Stroke};

const N: usize = 5;
/// the vibration of the air to and fro between neck and mouth
const TIPPING: usize = 1;
const M: usize = CUPS.len();
/// samples between two looks at the gap
const STEP: u32 = 8;
/// density of the air times the speed of sound squared
const RC2: f64 = 1.204 * 343.0 * 343.0;
/// claps waiting in one hand (the hand apart, the clap on the way back)
const WAIT: usize = 8;
/// the longest the hands can be apart (s): CC23 at 127
pub const SPREAD_MAX: f64 = 0.050;
/// 20 ms: in the recording the two hands are 12 to 35 ms apart
pub const DEFAULT_SPREAD: f64 = 0.4;

/// How the cups are closed.
#[derive(Clone, Copy, Debug)]
pub struct Closing {
    /// C: mean gap left at the rim (m)
    pub gap: f64,
    /// C: Hertz stiffness where the rims meet (N/m^1.5)
    pub k: f64,
    /// C: loss there (s/m): the cups part at no more than 1 / loss
    pub loss: f64,
    /// D: how strongly they are pressed together afterwards (m/s²)
    pub press: f64,
    /// C: how much the cups tip while they close, against turning about the neck (1): drives the air to and fro between neck and mouth
    pub tilt: f64,
}

/// Values that do not come from the shape of the cups (docs/CASTANETS.md §6).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// D: speed at which the cups meet (m/s) at the highest velocity, and the exponent of its fall below
    pub speed: f64, pub speed_e: f64,
    /// D: a stroke of a roll against a single one (speed)
    pub roll: f64,
    /// C: speed of a clap in the air against one on the thigh at the same velocity (about as loud)
    pub free_speed: f64,
    /// C: speed (m/s) below which the contact gets no longer
    pub slow: f64,
    /// on the thigh; in the air; the way back (every second stroke of a roll, the second clap in the air)
    pub thigh: Closing, pub free: Closing, pub back: Closing,
    /// C: speed of the way back against the stroke before it: in a roll, in the air
    pub back_roll: f64, pub back_free: f64,
    /// D: in a soft roll the way back is weaker still (exponent of the velocity): else it would be louder than the stroke on the thigh
    pub back_e: f64,
    /// C: the second clap in the air comes this much later (s)
    pub back_after: f64,
    /// C: the other hand's castanet: its gap and speed against the first one's
    pub other_gap: f64, pub other_speed: f64,
    /// C: the cups' own vibrations: how much of the clap reaches them (they meet along a part of the rim and hold each other there), and the
    /// loss from holding each other and from the handle (1/s)
    pub cup: f64, pub cup_loss: f64,
    /// C: how much the gap and the times vary from stroke to stroke (shares), 0 = always the same
    pub vary: f64,
    /// level only: output per Pa at 1 m (docs/LEVELS.md)
    pub gain: f64,
}
impl Default for Params {
    fn default() -> Self {
        Params { speed: 3.0, speed_e: 1.6, roll: 0.6, free_speed: 0.55, slow: 0.7,
            thigh: Closing { gap: 1.07e-3, k: 1.0e7, loss: 4.4, press: 41.0, tilt: 1.8 }, free: Closing { gap: 1.43e-3, k: 3.7e8, loss: 1.0, press: 25.0, tilt: 2.5 }, back: Closing { gap: 1.40e-3, k: 4.3e8, loss: 1.0, press: 0.0, tilt: 2.95 },
            back_roll: 0.20, back_e: 0.4, back_free: 0.35, back_after: 0.015, other_gap: 0.94, other_speed: 0.95, cup: 0.19, cup_loss: 340.0, vary: 1.0, gain: 0.0141 }
    }
}

#[derive(Clone, Copy)]
struct Clap { wait: u32, speed: f64, how: Closing }

/// One castanet. The vibrations are turning pairs (re = the quantity, im = −its rate / W).
struct Castanet {
    sr: f64, over: usize, h: f64, gain: f64,
    /// the cups' motion at the mouth, per unit modal mass
    cw: [f64; M], cp: [f64; M],
    /// a small body sends out less of what is quicker than sound needs to go round it: a low-pass (share per sample, state)
    small: f64, sent: f64, slow: f64,
    air: [(f64, f64); N], cups: [(f64, f64); M],
    /// of the air, at the present gap: turn of a sample, turn of a step of the contact; the push of a unit change of speed (/ W), sound, push / W² × sound
    turn: [(f64, f64); N], fine: [(f64, f64); N], push: [f64; N], loud: [f64; N], straight: f64,
    cup_turn: [(f64, f64); M], cup_fine: [(f64, f64); M], cup_straight: f64, comp: f64,
    /// closing of the mouth beyond touching (m; negative = open), its speed, contact
    x: f64, v: f64, m: f64, how: Closing, moving: bool, d_prev: f64, force: f64, age: u32, count: u32, silent: bool,
    wait: [Option<Clap>; WAIT],
}

fn turn(f: f64, g: f64, t: f64) -> (f64, f64) { let (s, c) = (std::f64::consts::TAU * f * t).sin_cos(); let r = (-g * t).exp(); (r * c, r * s) }

/// the table's sound at 1 m holds that low-pass already: this takes it out
fn whole(f: f64) -> f64 { (1.0 + (std::f64::consts::TAU * f * SPHERE / 343.0).powi(2)).sqrt() }

impl Castanet {
    fn new(sr: f64, p: &Params) -> Self {
        let over = (192000.0 / sr).round().max(1.0) as usize; let h = 1.0 / sr / over as f64; let m = 0.5 * MOUTH_MASS;
        let w = |f: f64| std::f64::consts::TAU * f; let cw: [f64; M] = std::array::from_fn(|i| p.cup * CUPS[i].w); let cp: [f64; M] = std::array::from_fn(|i| p.gain * CUPS[i].p * whole(CUPS[i].f));
        let mut s = Castanet { sr, over, h, gain: p.gain, cw, cp, small: 1.0 - (-343.0 / SPHERE / sr).exp(), sent: 0.0, slow: p.slow, air: [(0.0, 0.0); N], cups: [(0.0, 0.0); M], turn: [(0.0, 0.0); N], fine: [(0.0, 0.0); N], push: [0.0; N], loud: [0.0; N], straight: 0.0,
            cup_turn: std::array::from_fn(|i| turn(CUPS[i].f, CUPS[i].g + p.cup_loss, 1.0 / sr)), cup_fine: std::array::from_fn(|i| turn(CUPS[i].f, CUPS[i].g + p.cup_loss, h)),
            // the part of the cups' motion that follows the force makes no sound
            cup_straight: (0..M).map(|i| cp[i] * cw[i] / w(CUPS[i].f).powi(2)).sum::<f64>(),
            // displacement at the end of one step per newton during it: the cups as a whole, and both cups bending
            comp: h * h * (0.5 / m + cw.iter().map(|u| u * u).sum::<f64>()),
            x: 0.0, v: 0.0, m, how: p.thigh, moving: false, d_prev: 0.0, force: 0.0, age: 0, count: 0, silent: true, wait: [None; WAIT] };
        s.set_gap(p.thigh.gap); s
    }
    /// the air's vibrations at a mean gap
    fn set_gap(&mut self, gap: f64) {
        let y = ((gap - GAP0) / GAP_STEP).clamp(0.0, (AIR.len() - 1) as f64); let i = (y as usize).min(AIR.len() - 2); let a = y - i as f64; self.straight = 0.0;
        for k in 0..N {
            let (l, r): (&Air, &Air) = (&AIR[i][k], &AIR[i + 1][k]); let mix = |x: f64, y: f64| x + a * (y - x);
            let (f, g) = (mix(l.f, r.f), mix(l.g, r.g)); let w = std::f64::consts::TAU * f;
            if f > 0.46 * self.sr { self.loud[k] = 0.0; continue; }
            self.turn[k] = turn(f, g, 1.0 / self.sr); self.fine[k] = turn(f, g, self.h); self.push[k] = RC2 * mix(l.c, r.c) / w * if k == TIPPING { self.how.tilt } else { 1.0 }; self.loud[k] = self.gain * mix(l.p, r.p) * whole(f); self.straight += self.push[k] / w * self.loud[k];
        }
    }
    fn later(&mut self, c: Clap) { if let Some(s) = self.wait.iter_mut().find(|s| s.is_none()) { *s = Some(c); self.silent = false; } }
    fn clap(&mut self, c: Clap) {
        self.how = c.how; self.how.k *= (self.slow / c.speed).max(1.0).sqrt(); self.x = self.bend(); self.v = c.speed; self.d_prev = 0.0; self.force = 0.0; self.age = 0; self.moving = true; self.silent = false; self.count = 0;
    }
    /// how far the two cups' mouths give way
    fn bend(&self) -> f64 { 2.0 * self.cw.iter().zip(&self.cups).map(|(u, z)| u * z.0).sum::<f64>() }
    fn spin(&mut self, fine: bool) {
        let (a, c) = if fine { (&self.fine, &self.cup_fine) } else { (&self.turn, &self.cup_turn) };
        for (z, t) in self.air.iter_mut().zip(a) { *z = (z.0 * t.0 - z.1 * t.1, z.0 * t.1 + z.1 * t.0); }
        for (z, t) in self.cups.iter_mut().zip(c) { *z = (z.0 * t.0 - z.1 * t.1, z.0 * t.1 + z.1 * t.0); }
    }
    fn quiet(&mut self) { self.air = [(0.0, 0.0); N]; self.cups = [(0.0, 0.0); M]; self.wait = [None; WAIT]; self.sent = 0.0; self.moving = false; self.silent = true; }

    fn tick(&mut self) -> f64 {
        if self.silent { return 0.0; }
        for i in 0..WAIT { if let Some(c) = &mut self.wait[i] { if c.wait == 0 { let c = *c; self.wait[i] = None; self.clap(c); } else { c.wait -= 1; } } }
        if self.count == 0 {
            self.count = STEP;
            if self.moving { let open = (self.bend() - self.x).max(0.0); self.set_gap(self.how.gap + 0.5 * open); }
            else if self.wait.iter().all(|w| w.is_none()) {
                // −140 dB
                let e: f64 = self.air.iter().zip(&self.loud).map(|(z, p)| (z.0 * z.0 + z.1 * z.1) * p * p).sum::<f64>() + self.cups.iter().zip(&self.cp).map(|(z, p)| (z.0 * z.0 + z.1 * z.1) * p * p).sum::<f64>();
                if e < 1e-14 { self.quiet(); return 0.0; }
            }
        }
        self.count -= 1;
        let (mut acc, mut f) = (0.0, 0.0);
        if self.moving {
            self.age += 1;
            if self.x - self.bend() > -1e-6 || self.v > 0.0 {
                for _ in 0..self.over { let (a, g) = self.meet(); acc += a; f += g; }
                acc /= self.over as f64; f /= self.over as f64;
            } else {
                // apart: pressed together again
                self.spin(false); let dt = 1.0 / self.sr; acc = self.how.press; self.v += acc * dt; self.x += self.v * dt; self.pushed(acc * dt);
            }
            if self.age as f64 > 0.03 * self.sr { self.moving = false; self.v = 0.0; }
        } else { self.spin(false); }
        let mut y = -self.straight * acc - self.cup_straight * f;
        for (z, p) in self.air.iter().zip(&self.loud) { y += z.0 * p; }
        for (z, p) in self.cups.iter().zip(&self.cp) { y += z.0 * p; }
        self.sent += self.small * (y - self.sent); self.sent
    }
    /// the speed of closing changes by `dv`
    fn pushed(&mut self, dv: f64) { for (z, p) in self.air.iter_mut().zip(&self.push) { z.1 -= p * dv; } }
    /// one step with the mouths close to each other: acceleration of the closing, force
    fn meet(&mut self) -> (f64, f64) {
        self.spin(true); self.v += self.how.press * self.h; self.x += self.v * self.h; let d = self.x - self.bend();
        let f = contact_force(d, self.comp, self.how.k, 1.5, self.how.loss, self.d_prev, self.h, self.force);
        self.d_prev = (d - self.comp * f).max(0.0); self.force = f; let a = -f / self.m;
        self.v += a * self.h; self.x += 0.5 * a * self.h * self.h; self.pushed((a + self.how.press) * self.h);
        for ((z, c), u) in self.cups.iter_mut().zip(&CUPS).zip(&self.cw) { z.0 += 0.5 * u * f * self.h * self.h; z.1 -= u * f * self.h / (std::f64::consts::TAU * c.f); }
        (a + self.how.press, f)
    }
}

pub struct Castanets { p: Params, sr: f64, hands: [Castanet; 2], spread: f64, nth: u32, rng: u64 }

impl Castanets {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self { Castanets { hands: [Castanet::new(sr, &p), Castanet::new(sr, &p)], p, sr, spread: DEFAULT_SPREAD * SPREAD_MAX, nth: 0, rng: 0x9E37_79B9_7F4A_7C15 } }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; self.p.vary * ((*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) }
}

/// keys: C on the thigh, F the same with both hands, G in the air, A the same with both hands
fn way(a: Art) -> (bool, bool) { match a { Art::Extra(0) => (false, true), Art::Extra(1) => (true, false), Art::Extra(2) => (true, true), _ => (false, false) } }

impl Model for Castanets {
    fn strike(&mut self, s: Stroke) {
        let p = self.p; let (free, both) = way(s.art);
        self.nth = if s.in_roll { self.nth.wrapping_add(1) } else { 0 };
        let rolling = s.in_roll || s.roll_interval > 0.0; let back = self.nth % 2 == 1;
        let speed = p.speed * s.vel.clamp(0.0, 1.0).powf(p.speed_e) * if rolling { p.roll } else { 1.0 } * if back { p.back_roll * s.vel.clamp(0.0, 1.0).powf(p.back_e) } else if free { p.free_speed } else { 1.0 };
        if speed <= 0.0 { return; }
        for h in 0..1 + both as usize {
            let (g, a) = if h == 1 { (p.other_gap, p.other_speed) } else { (1.0, 1.0) };
            let mut how = if back { p.back } else if free { p.free } else { p.thigh }; how.gap *= g * (1.0 + 0.05 * self.rnd());
            let late = if h == 1 { (self.spread * (1.0 + 0.15 * self.rnd()) + 0.0006 * self.rnd().abs()).max(0.0) } else { 0.0 };
            self.hands[h].later(Clap { wait: (late * self.sr) as u32, speed: speed * a, how });
            if free && !rolling {
                let mut how = p.back; how.gap *= g * (1.0 + 0.05 * self.rnd()); let after = late + p.back_after * (1.0 + 0.2 * self.rnd());
                let v = speed * a * p.back_free * (1.0 + 0.3 * self.rnd()); self.hands[h].later(Clap { wait: (after * self.sr) as u32, speed: v, how });
            }
        }
    }
    /// how far the second hand comes after the first when both play (0..1 of `SPREAD_MAX`)
    fn set_spread(&mut self, x: f64) { self.spread = x.clamp(0.0, 1.0) * SPREAD_MAX; }
    fn damp(&mut self) {}
    fn silence(&mut self) { for h in &mut self.hands { h.quiet(); } }
    fn is_silent(&self) -> bool { self.hands.iter().all(|h| h.silent) }
    fn tick(&mut self) -> f64 { self.hands[0].tick() + self.hands[1].tick() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    const KEYS: [Art; 4] = [Art::Hit, Art::Extra(0), Art::Extra(1), Art::Extra(2)];
    fn st(art: Art, vel: f64) -> Stroke { Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Castanets.beaters()[0], muffle: false, hand: false } }
    fn still() -> Params { Params { vary: 0.0, ..Params::default() } }
    fn run(t: &mut Castanets, secs: f64) -> Vec<f64> { (0..(secs * SR) as usize).map(|_| t.tick()).collect() }
    fn energy(x: &[f64]) -> f64 { x.iter().map(|v| v * v).sum() }
    /// frequency of the strongest part between 1000 and 3000 Hz
    fn pitch(x: &[f64]) -> f64 {
        let n = x.len() as f64;
        let line = |f: f64| { let w = std::f64::consts::TAU * f / SR; let (a, b) = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, v)| { let v = v * (std::f64::consts::PI * i as f64 / n).sin().powi(2); (a + v * (w * i as f64).cos(), b + v * (w * i as f64).sin()) }); a * a + b * b };
        (100..300).map(|i| 10.0 * i as f64).max_by(|&a, &b| line(a).total_cmp(&line(b))).unwrap()
    }
    /// a stroke of a roll, the `n`th
    fn rolled(t: &mut Castanets, n: usize, vel: f64) -> Vec<f64> { let mut x = vec![]; for i in 0..=n { t.strike(Stroke { in_roll: i > 0, roll_interval: 0.037, ..st(Art::Hit, vel) }); x = run(t, 0.036); } x }

    /// 2 to 6 ms after the clap, against the owner's recording (docs/CASTANETS.md §7), within 3 %
    #[test]
    fn sounds_at_the_recorded_pitches() {
        for (art, f) in [(Art::Hit, 1764.0), (Art::Extra(1), 2077.0)] {
            let mut t = Castanets::with(SR, still()); t.strike(st(art, 0.79)); run(&mut t, 0.002); let p = pitch(&run(&mut t, 0.004));
            assert!((p / f - 1.0).abs() < 0.03, "{art:?}: {p} Hz, recorded {f}");
        }
    }
    #[test]
    fn stays_finite_below_full_scale_and_falls_silent() {
        for sr in [44100.0, 96000.0] { for art in KEYS {
            let mut t = Castanets::new(sr); let mut p = 0f64;
            for i in 0..(sr * 0.5) as usize {
                if i % 1000 == 0 { t.strike(Stroke { in_roll: i % 3000 != 0, ..st(art, 1.0) }); }
                let x = t.tick(); assert!(x.is_finite()); p = p.max(x.abs());
            }
            assert!(p > 0.01 && p < 0.5, "{sr} {art:?}: {p}");
            for _ in 0..(sr * 0.3) as usize { t.tick(); }
            assert!(t.is_silent(), "{sr} {art:?}");
        } }
    }
    /// the sound (over the whole sphere) carries less energy than the closing cups
    #[test]
    fn radiates_less_than_the_cups_bring() {
        for (art, share) in [(Art::Hit, 1.0), (Art::Extra(1), Params::default().free_speed)] { for vel in [0.3, 0.6, 1.0] {
            let p = still(); let mut t = Castanets::with(SR, p); t.strike(st(art, vel)); let v = p.speed * vel.powf(p.speed_e) * share;
            let out = 2.0 * std::f64::consts::TAU * energy(&run(&mut t, 0.2)) / (p.gain * p.gain) / SR / 413.0;
            // two cups, each at half the speed of closing; the second clap in the air brings its own
            let brought = 0.5 * 0.5 * MOUTH_MASS * v * v * if art == Art::Hit { 1.0 } else { 1.0 + p.back_free * p.back_free };
            assert!(out < brought, "{art:?} {vel}: {out} of {brought} J");
        } }
    }
    #[test]
    fn does_not_depend_on_the_sample_rate() {
        for art in [Art::Hit, Art::Extra(1)] {
            let e = |sr: f64| { let mut t = Castanets::with(sr, still()); t.strike(st(art, 0.6)); (0..(0.1 * sr) as usize).map(|_| t.tick().powi(2)).sum::<f64>() / sr };
            assert!((e(48000.0) / e(96000.0) - 1.0).abs() < 0.05, "{art:?} {} {}", e(48000.0), e(96000.0));
        }
    }
    #[test]
    fn louder_with_velocity() {
        for art in KEYS {
            let l: Vec<f64> = [0.1, 0.3, 0.6, 1.0].iter().map(|&v| { let mut t = Castanets::with(SR, still()); t.strike(st(art, v)); energy(&run(&mut t, 0.1)).sqrt() }).collect();
            assert!(l.windows(2).all(|w| w[1] > 1.3 * w[0]), "{art:?} {l:?}");
        }
    }
    /// both hands: the second castanet starts `spread` after the first; one hand never uses the second
    #[test]
    fn the_hands_are_apart_by_the_spread() {
        for (x, ms) in [(0.0, 0.0), (0.4, 20.0), (1.0, 50.0)] {
            let mut t = Castanets::with(SR, still()); t.set_spread(x); t.strike(st(Art::Extra(0), 0.8));
            let mut start = [None; 2];
            for i in 0..4800 { for h in 0..2 { if t.hands[h].tick() != 0.0 && start[h].is_none() { start[h] = Some(i); } } }
            let d = (start[1].unwrap() - start[0].unwrap()) as f64 / SR * 1000.0; assert!((d - ms).abs() < 0.1, "{x}: {d} ms");
        }
        let mut t = Castanets::new(SR); t.strike(st(Art::Hit, 0.8)); run(&mut t, 0.01); assert!(t.hands[1].silent);
    }
    /// a roll goes down and up: the way back is weaker and higher, in a soft roll too
    #[test]
    fn a_roll_goes_down_and_up() {
        for vel in [0.25, 0.5, 0.9] {
            let (down, up) = (rolled(&mut Castanets::with(SR, still()), 2, vel), rolled(&mut Castanets::with(SR, still()), 3, vel));
            let d = 10.0 * (energy(&up) / energy(&down)).log10(); assert!((-12.0..-4.0).contains(&d), "{vel}: {d} dB");
            assert!(pitch(&up[96..288]) > pitch(&down[96..288]), "{vel}");
        }
    }
}
