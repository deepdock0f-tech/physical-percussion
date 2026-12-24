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
const WAIT: usize = 12;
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

/// One of the four strokes that a roll goes round: a hand down and up, the other hand down and up (docs/CASTANETS.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    /// C: comes this much later than an even roll's stroke, and how much that varies (shares of the time between strokes)
    pub late: f64, pub late_sd: f64,
    /// C: speed against the first of the four, and how much its level varies (dB)
    pub speed: f64, pub level_sd: f64,
    /// C: gap and stiffness where the rims meet (the stiffness less so in a soft roll), against the single stroke's (the other castanet and the wrist's angle)
    pub gap: f64, pub hard: f64,
    /// C: the loosely held cups close once more, softly, before the first sound is gone: speed against the stroke's
    pub settle: f64,
    /// C: a second, weaker clap after it: how often, how much later (s), its speed against the stroke's
    pub again: f64, pub again_after: f64, pub again_speed: f64,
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
    /// C: with the fingers on the cups: speed against a free stroke
    pub held_speed: f64,
    /// on the thigh with the fingers pressing on the cups (CC64)
    pub held: Closing,
    /// on the thigh; in the air; the way back (every second stroke of a roll, the second clap in the air)
    pub thigh: Closing, pub free: Closing, pub back: Closing,
    /// the strokes of a roll
    pub turns: [Turn; 4],
    /// C: speed of the second clap in the air against the first
    pub back_free: f64,
    /// D: in a soft roll the way back is weaker still (exponent of the velocity): else it would be louder than the stroke on the thigh
    pub back_e: f64,
    /// C: that soft closing: how much later (s), stiffness, loss (Closing::k, loss)
    pub settle_after: f64, pub settle_k: f64, pub settle_loss: f64,
    /// C: the gap at the weak second clap after a stroke down, against the way back's
    pub again_gap: f64,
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
        Params { speed: 3.0, speed_e: 1.6, roll: 0.85, free_speed: 0.55, slow: 0.7,
            held_speed: 0.84, held: Closing { gap: 0.96e-3, k: 1.0e7, loss: 2.6, press: 128.0, tilt: 1.8 },
            thigh: Closing { gap: 1.073e-3, k: 1.62e7, loss: 3.15, press: 46.0, tilt: 2.1 }, free: Closing { gap: 1.43e-3, k: 3.7e8, loss: 1.0, press: 25.0, tilt: 2.5 }, back: Closing { gap: 1.40e-3, k: 4.3e8, loss: 1.0, press: 0.0, tilt: 2.95 },
            turns: [
                Turn { late: 0.40, late_sd: 0.18, speed: 1.0, level_sd: 1.2, gap: 1.03, hard: 1.4, settle: 0.35, again: 0.4, again_after: 0.0165, again_speed: 0.075 },
                Turn { late: 0.56, late_sd: 0.22, speed: 0.10, level_sd: 3.5, gap: 1.12, hard: 1.0, settle: 0.75, again: 0.3, again_after: 0.014, again_speed: 0.55 },
                Turn { late: 0.36, late_sd: 0.20, speed: 0.72, level_sd: 1.8, gap: 1.05, hard: 3.0, settle: 0.35, again: 0.4, again_after: 0.0165, again_speed: 0.09 },
                Turn { late: 0.32, late_sd: 0.13, speed: 0.23, level_sd: 1.5, gap: 0.90, hard: 1.1, settle: 0.75, again: 0.75, again_after: 0.014, again_speed: 0.6 }],
            back_e: 0.05, back_free: 0.35, settle_after: 0.0042, settle_k: 5.0e7, settle_loss: 2.0, again_gap: 0.80, back_after: 0.015, other_gap: 0.94, other_speed: 0.95, cup: 0.19, cup_loss: 340.0, vary: 1.0, gain: 0.0141 }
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

pub struct Castanets { p: Params, sr: f64, hands: [Castanet; 2], spread: f64, nth: u32, loose: f64, rng: u64 }

impl Castanets {
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self { Castanets { hands: [Castanet::new(sr, &p), Castanet::new(sr, &p)], p, sr, spread: DEFAULT_SPREAD * SPREAD_MAX, nth: 0, loose: 1.0, rng: 0x9E37_79B9_7F4A_7C15 } }
    /// standard deviation 1, never beyond 3
    fn around(&mut self) -> f64 { self.rnd() + self.rnd() + self.rnd() }
    /// A stroke of a held roll. One castanet's keys: the hands in turn, each down and up. Both hands' keys: both down, both up, half as
    /// often when the roll is quicker than a hand can go.
    fn roll(&mut self, s: Stroke, free: bool, both: bool, held: bool) {
        let p = self.p; let first = !s.in_roll; self.nth = if first { 0 } else { self.nth.wrapping_add(1) };
        let half = both && s.roll_interval < 0.055; if half && self.nth % 2 == 1 { return; }
        let n = if half { self.nth / 2 } else { self.nth } as usize; let k = if both { [0, 3][n % 2] } else { n % 4 }; let t = p.turns[k]; let up = k % 2 == 1;
        let vel = s.vel.clamp(0.0, 1.0); let speed = p.speed * vel.powf(p.speed_e) * p.roll * if up { vel.powf(p.back_e) } else if free { p.free_speed } else if held { p.held_speed } else { 1.0 };
        if speed <= 0.0 { return; }
        for h in 0..1 + both as usize {
            let hand = if both { h } else { k / 2 }; let (g, a) = if h == 1 { (p.other_gap, p.other_speed) } else { (1.0, 1.0) };
            let mut how = if held { p.held } else if up { p.back } else if free { p.free } else { p.thigh }; how.gap *= g * t.gap * (1.0 + 0.05 * self.rnd()); how.k *= t.hard.powf(vel) * (0.3 * self.loose * self.around()).exp();
            // the first stroke comes with the key; a slow roll is no looser than a quick one
            let mut late = if first { 0.0 } else { (t.late + t.late_sd * self.loose * self.around()).max(0.0) * s.roll_interval.min(0.037) };
            if h == 1 { late += self.spread * (1.0 + 0.15 * self.rnd()); }
            let speed = speed * a * t.speed * 10f64.powf(t.level_sd * self.loose * self.around() / 20.0);
            self.hands[hand].later(Clap { wait: (late * self.sr) as u32, speed, how });
            // (without variation: always)
            if held { continue; }
            let mut soft = how; soft.k = p.settle_k; soft.loss = p.settle_loss; let after = late + p.settle_after * if up { 1.2 } else { 1.0 } * (1.0 + 0.12 * self.around());
            let v = speed * t.settle * 10f64.powf(1.5 * self.around() / 20.0);
            self.hands[hand].later(Clap { wait: (after * self.sr) as u32, speed: v, how: soft });
            if p.vary == 0.0 || 0.5 + 0.5 * self.rnd() / p.vary < t.again {
                let mut how = if up { soft } else { p.back }; if !up { how.gap *= g * p.again_gap * (1.0 + 0.05 * self.rnd()); }
                let after = late + t.again_after * (1.0 + 0.1 * self.around()); let speed = speed * t.again_speed * 10f64.powf(1.5 * self.around() / 20.0);
                self.hands[hand].later(Clap { wait: (after * self.sr) as u32, speed, how });
            }
        }
    }
    fn rnd(&mut self) -> f64 { let r = &mut self.rng; *r ^= *r << 13; *r ^= *r >> 7; *r ^= *r << 17; self.p.vary * ((*r >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) }
}

/// keys (with the fingers on the cups, CC64, C and F are held closed): C on the thigh, F the same with both hands, G in the air, A the same with both hands
fn way(a: Art) -> (bool, bool) { match a { Art::Extra(0) => (false, true), Art::Extra(1) => (true, false), Art::Extra(2) => (true, true), _ => (false, false) } }

impl Model for Castanets {
    fn strike(&mut self, s: Stroke) {
        let p = self.p; let (free, both) = way(s.art); let held = !free && (s.hand || s.art == Art::Muted);
        if s.in_roll || s.roll_interval > 0.0 { return self.roll(s, free, both, held); }
        let speed = p.speed * s.vel.clamp(0.0, 1.0).powf(p.speed_e) * if free { p.free_speed } else if held { p.held_speed } else { 1.0 };
        if speed <= 0.0 { return; }
        for h in 0..1 + both as usize {
            let (g, a) = if h == 1 { (p.other_gap, p.other_speed) } else { (1.0, 1.0) };
            let mut how = if held { p.held } else if free { p.free } else { p.thigh }; how.gap *= g * (1.0 + 0.05 * self.rnd());
            let late = if h == 1 { (self.spread * (1.0 + 0.15 * self.rnd()) + 0.0006 * self.rnd().abs()).max(0.0) } else { 0.0 };
            self.hands[h].later(Clap { wait: (late * self.sr) as u32, speed: speed * a, how });
            if free {
                let mut how = p.back; how.gap *= g * (1.0 + 0.05 * self.rnd()); let after = late + p.back_after * (1.0 + 0.2 * self.rnd());
                let v = speed * a * p.back_free * (1.0 + 0.3 * self.rnd()); self.hands[h].later(Clap { wait: (after * self.sr) as u32, speed: v, how });
            }
        }
    }
    /// how far the second hand comes after the first when both play (0..1 of `SPREAD_MAX`)
    fn set_spread(&mut self, x: f64) { self.spread = x.clamp(0.0, 1.0) * SPREAD_MAX; }
    /// how uneven a roll is (0.3 = as the recorded one)
    fn set_humanize(&mut self, x: f64) { self.loose = x.clamp(0.0, 1.0) / 0.3; }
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
    /// a roll of `n` strokes, `every` seconds apart: the sound from each stroke to the next
    fn rolled(t: &mut Castanets, art: Art, n: usize, every: f64, vel: f64) -> Vec<Vec<f64>> {
        (0..n).map(|i| { t.strike(Stroke { in_roll: i > 0, roll_interval: every, ..st(art, vel) }); run(t, every) }).collect()
    }

    /// 2 to 6 ms after the clap, against the owner's recording (docs/CASTANETS.md §7: thigh strokes with and without the fingers on the cups together), within 3 %
    #[test]
    fn sounds_at_the_recorded_pitches() {
        for (art, f) in [(Art::Hit, 1764.0), (Art::Extra(1), 2077.0)] {
            let mut t = Castanets::with(SR, still()); t.strike(st(art, 0.79)); run(&mut t, 0.002); let p = pitch(&run(&mut t, 0.004));
            assert!((p / f - 1.0).abs() < 0.03, "{art:?}: {p} Hz, recorded {f}");
        }
    }
    /// with the fingers on the cups the thigh strokes are lower and do not rise, singly and in a roll; the air ones stay as they are
    #[test]
    fn fingers_on_the_cups() {
        let x = |s: Stroke| { let mut t = Castanets::with(SR, still()); t.strike(s); run(&mut t, 0.05) };
        let p = pitch(&x(st(Art::Muted, 0.79))[96..288]); assert!((p / 1705.0 - 1.0).abs() < 0.02, "{p} Hz, recorded 1705");
        assert_eq!(x(Stroke { hand: true, ..st(Art::Extra(0), 0.8) })[..900], x(st(Art::Muted, 0.8))[..900]);
        assert_eq!(x(Stroke { hand: true, ..st(Art::Extra(1), 0.8) }), x(st(Art::Extra(1), 0.8)));
        let r = Stroke { roll_interval: 0.1, ..st(Art::Muted, 0.8) }; assert!(energy(&x(r)) < energy(&x(Stroke { art: Art::Hit, ..r })));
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
    /// a roll goes down and up, one hand and the other: the ways back are weaker and higher, in a soft roll too
    #[test]
    fn a_roll_goes_down_and_up() {
        for vel in [0.2, 0.5, 0.9] {
            let x = rolled(&mut Castanets::with(SR, still()), Art::Hit, 8, 0.1, vel); let l: Vec<f64> = x.iter().map(|y| 10.0 * (energy(y) / energy(&x[4])).log10()).collect();
            for c in 0..2 { let l = &l[4 * c..]; assert!(l[2] < l[0] && l[2] > l[0] - 7.0 && l[3] < l[2] - 1.5 && l[3] > l[0] - 13.0 && l[1] < l[3], "{vel}: {l:?}"); }
            let p = |x: &[f64]| { let k = x.iter().position(|v| *v != 0.0).unwrap(); pitch(&x[k + 48..k + 240]) }; assert!(p(&x[7]) > p(&x[4]), "{vel}");
        }
    }
    /// a quick roll is uneven, as a player's (the owner's ear: an even one is a clockwork toy); Humanize 0 repeats itself every four strokes
    #[test]
    fn a_roll_is_uneven() {
        let starts = |loose: f64| { let mut t = Castanets::new(SR); t.set_humanize(loose); let mut s = vec![]; let mut busy = [false; 2];
            for i in 0..(2.0 * SR) as usize {
                if i % 1776 == 0 { t.strike(Stroke { in_roll: i > 0, roll_interval: 0.037, ..st(Art::Hit, 0.7) }); }
                t.tick(); for h in 0..2 { let b = t.hands[h].age == 1 && t.hands[h].moving; if b && !busy[h] { s.push(i as f64 / SR); } busy[h] = b; }
            } s };
        let spread = |s: &[f64]| { let d: Vec<f64> = s.windows(2).map(|w| w[1] - w[0]).collect(); let m = d.iter().sum::<f64>() / d.len() as f64; (d.iter().map(|x| (x - m).powi(2)).sum::<f64>() / d.len() as f64).sqrt() / m };
        let s = starts(0.3); assert!(spread(&s) > 0.3 && s.len() > 54, "{} {}", spread(&s), s.len());
    }
    /// a quick roll with both hands: each hand strokes half as often as the keys ask, and both are heard
    #[test]
    fn both_hands_roll_no_quicker_than_a_hand_can() {
        let mut t = Castanets::with(SR, still()); let x = rolled(&mut t, Art::Extra(0), 8, 0.037, 0.8); assert!(x.iter().all(|x| energy(x) > 0.0)); assert!(t.nth == 7);
        let mut t = Castanets::with(SR, still()); rolled(&mut t, Art::Extra(0), 1, 0.037, 0.8); run(&mut t, 0.2); assert!(t.is_silent()); t.strike(Stroke { in_roll: true, roll_interval: 0.037, ..st(Art::Extra(0), 0.8) }); assert!(t.is_silent(), "the second stroke is left out");
    }
}
