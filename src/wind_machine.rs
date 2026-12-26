//! The wind machine (aeoliphone): a physical model. docs/WIND_MACHINE.md has the reasoning, the sources and the class of every value.
//!
//! - A slatted wooden drum is turned with a crank under a cloth that lies tightly over it. The player's hands push the crank; the drum's
//!   inertia and the friction of the cloth decide how fast it really turns. Velocity and CC11 set the hands, never the loudness.
//! - Every slat that lies under the cloth is dragged across the weave. What it feels there (`Weave`) is a fixed pattern in space, so the
//!   sound's pitch is the slat's speed divided by the spacing of the threads: twice as fast is an octave higher, and louder.
//! - The cloth between two slats is a stretched strip. Above its own lowest tone it moves as its mass allows, below it is held by the
//!   tension; the friction pulls the cloth tighter from the slack to the tight side, and more when the drum turns faster.
//! - The slats, end discs and frame ring a little below that.
//!
//! Nothing here allocates or locks, except `new`.

use crate::model::{Hold, Model, Stroke};
use std::f64::consts::{PI, TAU};

/// slats round the drum
const SLATS: usize = 48;
/// strips of cloth, from the slack to the tight side, that have a tension of their own
const ZONES: usize = 6;
/// the drum's radius and the width of the cloth (m)
const RADIUS: f64 = 0.375;
const WIDTH: f64 = 0.7;
/// how far round the drum the cloth lies on it (rad)
const WRAP: f64 = PI;
/// what `tick` gives per Pa at 1 m: the scale the instruments share (docs/LEVELS.md)
const PER_PA: f64 = 0.0141;
/// between two slats (m)
const SPAN: f64 = TAU * RADIUS / SLATS as f64;
/// of the cloth (kg/m²)
const CLOTH: f64 = 0.25;
/// the drum with its discs, slats and crank (kg m²)
const INERTIA: f64 = 2.1;
/// spacing of the threads the slats run across (m): 28 to the inch
const THREAD: f64 = 0.0009;

/// Speed of the slats (m/s) that the hands aim for at the lowest and the highest level, and the shape in between.
const SLOW: f64 = 0.35;
const FAST: f64 = 4.0;
const SHAPE: f64 = 1.1;

/// samples between two steps of the drum's motion
const STEP: usize = 32;

/// Values that do not come from the shape of the machine (docs/WIND_MACHINE.md §5).
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// C: tension of the cloth on its slack side (N/m)
    pub tension: f64,
    /// C: friction of wood on canvas when it barely moves, and its growth with speed (s/m)
    pub mu: f64, pub mu_v: f64,
    /// C: what the hands can add to the torque that keeps the drum turning (N m), at the lowest level and more at the highest
    pub push: f64, pub push_more: f64,
    /// D: how much stronger the hands push in one half of a turn than in the other
    pub crank: f64,
    /// D: how the hands' speed wanders (relative, at Humanize 1)
    pub wander: f64,
    /// C: growth of the force with speed for the same place in the weave
    pub speed_e: f64,
    /// C: the threads over the cloth's irregularity (dB), how unevenly they are spaced (relative), and the same for twice their number
    pub line: f64, pub line_w: f64, pub line2: f64,
    /// C: resonance of the strips of cloth
    pub q: f64,
    /// C: the wooden parts: frequency (Hz), Q, strength
    pub wood: [(f64, f64, f64); WOOD],
    /// D: sound pressure at 1 m (Pa) per unit of the weave's pattern at 1 m/s
    pub level: f64,
}
const WOOD: usize = 6;

impl Default for Params {
    fn default() -> Self {
        Params {
            tension: 150.0, mu: 0.10, mu_v: 0.04, push: 8.0, push_more: 24.0, crank: 0.15, wander: 0.05, speed_e: 1.1,
            line: 7.5, line_w: 0.025, line2: 1.0, q: 1.5,
            wood: [(82.0, 5.0, 1.0), (115.0, 2.0, 0.3), (180.0, 5.0, 0.65), (250.0, 4.0, 0.45), (405.0, 7.0, 0.4), (600.0, 6.0, 0.25)],
            level: 0.00076,
        }
    }
}

/// The irregularity of the cloth: power (dB) against the order, i.e. the number of its waves in one spacing of the threads.
/// Measured from the owner's recording (docs/WIND_MACHINE.md §4), without the threads themselves.
const ROUGH: [(f64, f64); 14] = [
    (0.02, 6.0), (0.1, 6.0), (0.25, 6.5), (0.5, 4.7), (0.71, 2.0), (1.0, 1.7), (1.41, 1.0), (2.0, -1.2), (2.83, -4.5), (4.0, -7.6), (5.66, -10.8), (8.0, -13.0), (11.3, -14.4), (16.0, -14.6),
];

/// What a slat feels as it is dragged across the cloth. Each level holds waves down to half an octave longer than the one before, so that a
/// fast drum does not meet any too fine for the sample rate; every second level needs half the points.
struct Weave { levels: Vec<Vec<f32>> }
const POINTS: usize = 1 << 18;
const DX: f64 = 1.25e-5;
/// the finest waves of level 0 (points of its pattern per wave)
const FINEST: f64 = 3.0;
const LEVELS: usize = 9;

/// In-place FFT (radix 2), `re` and `im` of a power of two; only used while the machine is built.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len(); let bits = n.trailing_zeros();
    for i in 0..n { let j = i.reverse_bits() >> (usize::BITS - bits); if i < j { re.swap(i, j); im.swap(i, j); } }
    let mut len = 2;
    while len <= n {
        let (half, w) = (len / 2, TAU / len as f64);
        for k in 0..half {
            let (s, c) = (w * k as f64).sin_cos();
            let mut i = k;
            while i < n {
                let (a, b) = (re[i + half] * c - im[i + half] * s, re[i + half] * s + im[i + half] * c);
                re[i + half] = re[i] - a; im[i + half] = im[i] - b; re[i] += a; im[i] += b;
                i += len;
            }
        }
        len *= 2;
    }
}

fn next(rng: &mut u64) -> f64 {
    *rng ^= *rng << 13; *rng ^= *rng >> 7; *rng ^= *rng << 17;
    (*rng >> 11) as f64 / (1u64 << 53) as f64
}
fn gauss(rng: &mut u64) -> f64 { (-2.0 * next(rng).max(1e-300).ln()).sqrt() * (TAU * next(rng)).cos() }

impl Weave {
    /// Random phases under the cloth's spectrum: a pattern that is the same at every speed, and closes on itself.
    fn new(p: &Params) -> Self {
        let mut rng = 0x2545_F491_4F6C_DD1Du64;
        let length = POINTS as f64 * DX;
        let power = |order: f64| {
            let i = ROUGH.iter().position(|r| r.0 > order).unwrap_or(ROUGH.len()).clamp(1, ROUGH.len() - 1);
            let (a, b) = (ROUGH[i - 1], ROUGH[i]);
            let db = a.1 + (b.1 - a.1) * ((order / a.0).ln() / (b.0 / a.0).ln()).clamp(0.0, 1.0);
            let bump = |at: f64, w: f64, db: f64| (10f64.powf(db / 10.0) - 1.0) * (-0.5 * ((order - at) / w).powi(2)).exp();
            10f64.powf(db / 10.0) * (1.0 + bump(1.0, p.line_w, p.line) + bump(2.0, 2.0 * p.line_w, p.line2))
        };
        let half = POINTS / 2;
        let spectrum: Vec<(f64, f64)> = (0..half).map(|k| {
            if k == 0 { return (0.0, 0.0); }
            // power per unit of wave number, in the scale where the numbers of ROUGH are per 1/m
            let a = (power(k as f64 / length * THREAD) / length / 2.0).sqrt();
            (a * gauss(&mut rng), a * gauss(&mut rng))
        }).collect();
        let levels = (0..LEVELS).map(|l| {
            let n = POINTS >> (l / 2);
            let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
            // faded out over the last tenth
            let top = POINTS as f64 / FINEST / 2f64.powf(l as f64 / 2.0);
            for k in 1..n / 2 {
                // reading between the points on a straight line loses a little at the top: made up for here
                let s = PI * k as f64 / n as f64;
                let fade = ((top - k as f64) / (0.1 * top)).clamp(0.0, 1.0) * (s / s.sin()).powi(2);
                re[k] = spectrum[k].0 * fade * std::f64::consts::SQRT_2; im[k] = spectrum[k].1 * fade * std::f64::consts::SQRT_2;
            }
            fft(&mut re, &mut im);
            re.iter().map(|&x| x as f32).collect()
        }).collect();
        Weave { levels }
    }
}

/// One slat: where on the pattern it began its present way across the cloth, and how high it stands.
#[derive(Clone, Copy)]
struct Slat { from: f64, high: f64 }

/// A strip of cloth between the slats: driven above its lowest tone by the slats' force (second order, trapezoidal).
#[derive(Clone, Copy, Default)]
struct Strip { a: f64, b: f64, g: f64, d: f64 }
impl Strip {
    fn tune(&mut self, f: f64, q: f64, sr: f64) { self.g = (PI * (f / sr).min(0.45)).tan(); self.d = 1.0 / q; }
    /// (acceleration of the strip per force)
    fn tick(&mut self, x: f64) -> f64 {
        let hp = (x - (self.d + self.g) * self.a - self.b) / (1.0 + self.g * (self.d + self.g));
        let v = self.g * hp; let bp = v + self.a; self.a = bp + v;
        let v = self.g * bp; let lp = v + self.b; self.b = lp + v;
        hp
    }
}

pub struct WindMachine {
    p: Params, sr: f64, weave: Weave, rng: u64,
    slats: [Slat; SLATS], strips: [Strip; ZONES],
    /// (coefficients, state) of the wooden parts
    wood: [([f64; 3], [f64; 2]); WOOD],
    /// the drum's angle (rad, within a turn), the way its surface has gone (m), its speed (rad/s)
    angle: f64, way: f64, omega: f64,
    /// what the hands do: the level they aim for (None: let go), torque (N m), time since they began (s)
    aim: Option<f64>, torque: f64, since: f64,
    /// the level the note began with, and the one it is at now, gliding to `aim`
    first: f64, level: f64,
    /// a single push: how far the crank still goes before the hands let go (rad)
    shove: Option<f64>,
    /// a hand on the drum
    brake: bool,
    humanize: f64, drift: f64,
    count: usize,
    /// per zone, set every `STEP`: strength of a slat there; the pattern's level and the fade into the next; the loudness now and its slope
    zone: [f64; ZONES], fine: usize, mix: f32, gain: f64, slope: f64,
    /// samples since the drum stood still
    still: usize,
    /// the speed (m/s) is given from outside instead of by the hands (measurements)
    forced: Option<f64>,
}

impl WindMachine {
    /// Allocates (the pattern of the cloth).
    pub fn new(sr: f64) -> Self { Self::with(sr, Params::default()) }
    pub fn with(sr: f64, p: Params) -> Self {
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let length = POINTS as f64 * DX;
        let mut slats = [Slat { from: 0.0, high: 1.0 }; SLATS];
        for s in slats.iter_mut() { *s = Slat { from: next(&mut rng) * length, high: 1.0 + 0.15 * gauss(&mut rng).clamp(-2.0, 2.0) }; }
        let mut wood = [([0.0; 3], [0.0; 2]); WOOD];
        for (w, &(f, q, a)) in wood.iter_mut().zip(&p.wood) {
            let r = (-PI * f / q / sr).exp();
            // the peak's height is `a` whatever the Q
            w.0 = [2.0 * r * (TAU * f / sr).cos(), -r * r, a * (1.0 - r * r)];
        }
        let mut m = WindMachine {
            weave: Weave::new(&p), p, sr, rng, slats, strips: [Strip::default(); ZONES], wood, angle: 0.0, way: 0.0, omega: 0.0, aim: None, torque: 0.0, since: 0.0,
            first: 0.0, level: 0.0, shove: None, brake: false, humanize: 0.3, drift: 0.0, count: 0, zone: [0.0; ZONES], fine: 0, mix: 0.0, gain: 0.0, slope: 0.0, still: usize::MAX, forced: None,
        };
        m.set_cloth(0.0);
        m
    }

    /// Turns the drum at this surface speed (m/s), whatever the hands do.
    pub fn force_speed(&mut self, v: Option<f64>) { if v.is_some() { self.still = 0; } self.forced = v; }
    /// The speed of the slats now (m/s).
    pub fn speed(&self) -> f64 { self.omega * RADIUS }
    /// The tone of the threads at a speed (Hz).
    pub fn tone(v: f64) -> f64 { v / THREAD }

    fn aimed(level: f64) -> f64 { (SLOW + (FAST - SLOW) * level.clamp(0.0, 1.0).powf(SHAPE)) / RADIUS }
    fn mu(&self, v: f64) -> f64 { self.p.mu + self.p.mu_v * v }
    /// The cloth's drag on the drum (N m): the tight side pulls harder than the slack one, as a rope round a bollard.
    pub fn drag(&self, omega: f64) -> f64 { RADIUS * WIDTH * self.p.tension * ((self.mu(omega * RADIUS) * WRAP).exp() - 1.0) }

    /// The tension along the cloth at speed v, and what follows from it.
    fn set_cloth(&mut self, v: f64) {
        for z in 0..ZONES {
            let t = self.p.tension * (self.mu(v) * WRAP * (z as f64 + 0.5) / ZONES as f64).exp();
            self.strips[z].tune((t / CLOTH).sqrt() / (2.0 * SPAN), self.p.q, self.sr);
            // the force that makes the cloth follow a bump grows with the speed of its waves
            self.zone[z] = (t / self.p.tension).sqrt();
        }
    }

    /// `STEP` samples of the hands and the drum.
    fn turn(&mut self) {
        let dt = STEP as f64 / self.sr;
        if let Some(v) = self.forced { self.omega = v / RADIUS; } else {
            self.since += dt;
            let w = dt / 0.7; // the hands wander within about a second
            self.drift += -w * self.drift + (2.0 * w).sqrt() * gauss(&mut self.rng);
            if let Some(left) = &mut self.shove { *left -= self.omega * dt; if *left <= 0.0 || self.since > 1.5 { self.shove = None; self.aim = None; } }
            let drag = self.drag(self.omega);
            let want = match self.aim {
                Some(aim) => {
                    // the note's own strength starts the drum; what is asked for later comes in little by little
                    let late = ((self.since - 0.25) / 0.5).clamp(0.0, 1.0);
                    let to = self.first + (aim - self.first) * late * late * (3.0 - 2.0 * late);
                    self.level += (to - self.level) * (dt / 0.06).min(1.0);
                    let goal = Self::aimed(self.level) * (1.0 + self.p.wander * self.humanize * self.drift.clamp(-2.5, 2.5));
                    // stronger while the crank is pushed over the top, weaker on the way back
                    let push = self.drag(goal) * (1.0 + self.p.crank * self.angle.cos()) + 14.0 * (goal - self.omega);
                    push.clamp(0.0, drag + self.p.push + self.p.push_more * self.level)
                }
                None => 0.0,
            };
            // arms do not change their force at once, and let go of a turning crank only gradually
            self.torque += (want - self.torque) * (dt / if self.aim.is_some() { 0.08 } else if self.brake { 0.03 } else { 0.45 }).min(1.0);
            let hold = drag + if self.brake { 60.0 } else { 0.0 };
            self.omega = (self.omega + (self.torque - hold) / INERTIA * dt).max(0.0);
        }
        let v = self.speed();
        self.set_cloth(v);
        // the level whose finest waves pass at 0.6 of the sample rate or a little below, fading into the next
        let x = (2.0 * (v / self.sr / DX / FINEST / 0.6).max(1.0).log2()).min(LEVELS as f64 - 1.001);
        self.fine = x as usize; self.mix = (x - x.floor()) as f32;
        let gain = self.p.level * v.powf(self.p.speed_e);
        self.slope = (gain - self.gain) / STEP as f64;
        self.still = if v > 0.0 || self.aim.is_some() || self.forced.is_some() { 0 } else { self.still.saturating_add(STEP) };
    }

    /// What the slats under the cloth feel now, per zone.
    fn drag_slats(&mut self, out: &mut [f64; ZONES]) {
        let (fine, coarse) = (&self.weave.levels[self.fine], &self.weave.levels[self.fine + 1]);
        let (mask, mask2) = (fine.len() - 1, coarse.len() - 1);
        let (unit, unit2) = (1.0 / (DX * (1u64 << (self.fine / 2)) as f64), 1.0 / (DX * (1u64 << ((self.fine + 1) / 2)) as f64));
        for (i, s) in self.slats.iter().enumerate() {
            let mut a = self.angle + i as f64 * (TAU / SLATS as f64); if a >= TAU { a -= TAU; }
            if a >= WRAP { continue; }
            // comes under the cloth and leaves it over about one spacing
            let edge = (a.min(WRAP - a) * (SLATS as f64 / TAU)).min(1.0);
            let at = s.from + self.way;
            let x = at * unit;
            let k = x as usize; let f = (x - k as f64) as f32;
            let y = fine[k & mask] + (fine[(k + 1) & mask] - fine[k & mask]) * f;
            let x = at * unit2;
            let k = x as usize; let f = (x - k as f64) as f32;
            let c = coarse[k & mask2] + (coarse[(k + 1) & mask2] - coarse[k & mask2]) * f;
            let z = (a * (ZONES as f64 / WRAP)) as usize;
            out[z.min(ZONES - 1)] += (y + (c - y) * self.mix) as f64 * s.high * edge;
        }
    }
}

impl Model for WindMachine {
    /// One push of the crank, about a turn, and the hands let go.
    fn strike(&mut self, s: Stroke) {
        self.start(s.vel);
        self.shove = Some(TAU * 0.8);
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            None => { self.aim = None; self.shove = None; }
            Some(h) => if self.aim.is_none() || self.shove.is_some() { self.start(h.level); } else { self.aim = Some(h.level); },
        }
    }
    /// A hand on the drum stops it.
    fn damp(&mut self) { self.aim = None; self.shove = None; self.brake = true; }
    fn set_humanize(&mut self, x: f64) { self.humanize = x.clamp(0.0, 1.0); }
    fn silence(&mut self) {
        self.aim = None; self.shove = None; self.brake = false; self.torque = 0.0; self.omega = 0.0; self.gain = 0.0; self.slope = 0.0; self.count = 0; self.still = usize::MAX;
        for s in self.strips.iter_mut() { s.a = 0.0; s.b = 0.0; }
        for w in self.wood.iter_mut() { w.1 = [0.0; 2]; }
    }
    fn is_silent(&self) -> bool { self.still as f64 > 0.4 * self.sr }
    fn tick(&mut self) -> f64 {
        if self.is_silent() { return 0.0; }
        if self.count == 0 { self.turn(); self.count = STEP; }
        self.count -= 1;
        self.gain += self.slope;
        let step = self.omega / self.sr;
        let before = self.angle;
        self.angle += step; self.way += step * RADIUS;
        let length = POINTS as f64 * DX;
        if self.way >= length { self.way -= length; }
        // a slat that comes round again meets the cloth a little differently
        let grid = TAU / SLATS as f64;
        if (self.angle / grid) as usize != (before / grid) as usize {
            let i = (SLATS - (self.angle / grid) as usize % SLATS) % SLATS;
            self.slats[i].from = next(&mut self.rng) * length;
        }
        if self.angle >= TAU { self.angle -= TAU; }
        let mut f = [0.0; ZONES];
        self.drag_slats(&mut f);
        let (mut cloth, mut all) = (0.0, 0.0);
        for z in 0..ZONES { let x = f[z] * self.zone[z] * self.gain; all += x; cloth += self.strips[z].tick(x); }
        for (c, s) in self.wood.iter_mut() {
            let y = c[0] * s[0] + c[1] * s[1] + c[2] * all;
            cloth += y - s[1]; s[1] = s[0]; s[0] = y;
        }
        cloth * PER_PA
    }
}

impl WindMachine {
    fn start(&mut self, level: f64) {
        self.brake = false; self.first = level; self.aim = Some(level); self.since = 0.0; self.still = 0;
        if self.omega == 0.0 { self.level = level; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Art;
    use crate::kind::Kind;
    const SR: f64 = 48000.0;
    fn hold(level: f64) -> Option<Hold> { Some(Hold { art: Hold::ROLL, level }) }
    fn steady() -> Params { Params { wander: 0.0, crank: 0.0, ..Params::default() } }
    fn run(t: &mut WindMachine, secs: f64) -> Vec<f64> { (0..(secs * t.sr) as usize).map(|_| t.tick()).collect() }
    fn rms(x: &[f64]) -> f64 { (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() }
    /// power near f (Goertzel, averaged over pieces of 2048)
    fn near(x: &[f64], f: f64, sr: f64) -> f64 {
        let w = TAU * f / sr;
        x.chunks_exact(2048).map(|c| { let (mut a, mut b) = (0.0, 0.0); for (i, v) in c.iter().enumerate() { let h = 0.5 - 0.5 * (TAU * i as f64 / 2048.0).cos(); a += v * h * (w * i as f64).cos(); b += v * h * (w * i as f64).sin(); } a * a + b * b }).sum()
    }

    /// The tone of the threads stands out where the speed puts it, an octave higher at twice the speed, at every sample rate.
    #[test]
    fn pitch_goes_with_speed() {
        for sr in [44100.0, 48000.0, 96000.0] { for v in [1.2, 2.4] {
            let mut t = WindMachine::with(sr, steady()); t.force_speed(Some(v)); run(&mut t, 0.2); let x = run(&mut t, 3.0); let f = WindMachine::tone(v);
            let side = 0.5 * (near(&x, 0.85 * f, sr) + near(&x, 1.17 * f, sr));
            assert!(near(&x, f, sr) > 2.5 * side, "{sr} {v}: {:.1} dB", 10.0 * (near(&x, f, sr) / side).log10());
        } }
    }
    /// The loudness follows the speed, and does not depend on the sample rate.
    #[test]
    fn louder_when_faster() {
        let at = |sr: f64, v: f64| { let mut t = WindMachine::with(sr, steady()); t.force_speed(Some(v)); run(&mut t, 0.3); 20.0 * rms(&run(&mut t, 2.0)).log10() };
        let l: Vec<f64> = [0.6, 1.2, 2.4, 4.0].iter().map(|&v| at(SR, v)).collect();
        for w in l.windows(2) { assert!(w[1] > w[0] + 3.0, "{l:?}"); }
        for sr in [44100.0, 96000.0] { assert!((at(sr, 2.4) - l[2]).abs() < 1.5, "{sr}"); }
    }
    /// However hard the player begins, the drum gathers speed; and the hands let it run down.
    #[test]
    fn heavy_drum() {
        let mut t = WindMachine::with(SR, steady()); t.hold(hold(1.0)); let mut v = vec![];
        for _ in 0..20 { run(&mut t, 0.1); v.push(t.speed()); }
        assert!(v[1] < 0.25 * FAST && v[3] < 0.6 * FAST && v[12] > 0.9 * FAST && v[19] < 1.1 * FAST, "{v:?}");
        assert!(v.windows(2).take(8).all(|w| w[1] - w[0] < 0.2 * FAST), "{v:?}");
        t.hold(None); run(&mut t, 0.2); assert!(t.speed() > 0.5 * FAST, "{}", t.speed());
        run(&mut t, 2.0); assert_eq!(t.speed(), 0.0); run(&mut t, 0.5); assert!(t.is_silent()); assert_eq!(t.tick(), 0.0);
    }
    /// CC11 while the crank turns: no jump, and it ends where a note of that strength would.
    #[test]
    fn follows_cc_smoothly() {
        let mut t = WindMachine::with(SR, steady()); t.hold(hold(0.3)); run(&mut t, 2.0); let slow = t.speed(); t.hold(hold(0.9));
        let mut last = slow; for _ in 0..200 { run(&mut t, 0.01); assert!((t.speed() - last).abs() < 0.08, "{last} {}", t.speed()); last = t.speed(); }
        let mut u = WindMachine::with(SR, steady()); u.hold(hold(0.9)); run(&mut u, 3.0); assert!((u.speed() - last).abs() < 0.1 && last > 2.0 * slow, "{slow} {last} {}", u.speed());
        t.hold(hold(0.0)); run(&mut t, 2.0); assert!((t.speed() - SLOW).abs() < 0.1, "{}", t.speed());
    }
    /// A single push grows, dies down and ends by itself, louder when it is harder.
    #[test]
    fn one_push() {
        let push = |vel: f64| {
            let mut t = WindMachine::new(SR); t.strike(Stroke { art: Art::Hit, vel, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::WindMachine.beaters()[0], muffle: false, hand: false });
            let x = run(&mut t, 5.0); assert!(t.is_silent()); let l: Vec<f64> = x.chunks(4800).map(rms).collect(); let top = (0..l.len()).max_by(|&a, &b| l[a].total_cmp(&l[b])).unwrap(); assert!((3..16).contains(&top), "{top}"); l[top]
        };
        assert!(push(1.0) > 2.0 * push(0.5) && push(0.5) > 1.5 * push(0.15));
    }
}
