//! The Dynamic range knob (docs/SPEC.md §4i): how far velocity 1 lies below velocity 127, as physical-timpani's.
//! Only the level of what is played changes, not its sound: the models are struck as always, and the slot's output is
//! multiplied by a gain that goes with the velocity. Velocity 127 keeps its level, softer strokes come up.
//!
//! How loud each velocity is by itself comes from a table (`dynamics_table`, measured with `src/bin/dyn_measure.rs`).
//! Its levels are scaled in dB about velocity 127, by the same share for every stroke of the instrument.
//!
//! One gain for the slot's whole sound, so a new stroke must not pump what still rings: the gain moves to the mean of
//! the ring's and the stroke's, weighted by their energies. After a loud stroke it hardly moves for a soft one until
//! the ring has died away; after a soft one a loud stroke takes it over at once.

use crate::dynamics_table::TABLE;
use crate::effects;
use crate::keymap::Art;
use crate::kind::{Beater, Kind};
use crate::model::Hold;

pub const POINTS: usize = 12;
/// the velocities of a curve's points
pub const VELS: [f64; POINTS] = [1.0, 4.0, 8.0, 16.0, 32.0, 48.0, 64.0, 80.0, 96.0, 112.0, 120.0, 127.0];
/// Levels further than this below velocity 127's count as this (dB): some instruments are as good as silent at the lowest
/// velocities (Triangle, Woodblocks), and there is nothing to bring up.
pub const FLOOR: f64 = 80.0;
/// the lower end of the knob (dB), as physical-timpani's; half the natural range where that is less
pub const MIN_RANGE: f64 = 20.0;

/// `Curve::art`: the plain stroke, a held sound (+ its articulation), the held roll; below 5 the articulation of `Art::Extra`
pub const HIT: u8 = 255;
pub const HELD: u8 = 100;
pub const ROLL: u8 = 200;

/// How the level of one kind of stroke follows the velocity.
pub struct Curve {
    pub kind: Kind,
    pub size: u8,
    pub art: u8,
    /// index into `Kind::beaters()`; a stroke that does not depend on the beater has only the first
    pub beater: u8,
    /// strokes of a roll (the level of the running roll)
    pub roll: bool,
    /// dB, never falling, at `VELS`
    pub db: [f32; POINTS],
    /// held sounds: seconds to follow a jump of CC11
    pub rise: f32,
}
impl Curve {
    fn top(&self) -> f64 { self.db[POINTS - 1] as f64 }
    /// dB at `vel` (0..1), at least `FLOOR` below the top
    pub fn level(&self, vel: f64) -> f64 { interpolate(&self.db.map(|x| x as f64), vel * 127.0).max(self.top() - FLOOR) }
    /// linear gain of a stroke at `vel` where the ranges are scaled to `share` of the natural ones
    pub fn gain(&self, vel: f64, share: f64) -> f64 {
        if share >= 1.0 { 1.0 } else { 10f64.powf((1.0 - share) * (self.top() - self.level(vel)) / 20.0) }
    }
}

pub fn interpolate(c: &[f64; POINTS], vel127: f64) -> f64 {
    let v = vel127.clamp(VELS[0], VELS[POINTS - 1]);
    let k = (0..POINTS - 2).find(|&k| v <= VELS[k + 1]).unwrap_or(POINTS - 2);
    let t = (v - VELS[k]) / (VELS[k + 1] - VELS[k]);
    c[k] * (1.0 - t) + c[k + 1] * t
}

pub fn curve(kind: Kind, size: u8, art: u8, beater: u8, roll: bool) -> Option<&'static Curve> {
    let size = size.min(kind.sizes().len() as u8 - 1);
    let find = |beater, roll| TABLE.iter().find(|c| c.kind == kind && c.size == size && c.art == art && c.beater == beater && c.roll == roll);
    find(beater, roll).or_else(|| find(0, roll)).or_else(|| find(beater, false)).or_else(|| find(0, false))
}

/// The natural distance (dB) from velocity 1 to 127 of the instrument's plain stroke at its usual size with its usual beater, at most `FLOOR`.
/// None for the Sound Effects, whose parts each have their own.
pub fn natural_range(kind: Kind) -> Option<f64> {
    if kind == Kind::SoundEffects { return None; }
    curve(kind, kind.default_size(), HIT, 0, false).map(|c| c.top() - c.level(0.0))
}
/// The knob (0..1) as a share of the natural range: 1 = natural, 0 = `MIN_RANGE`.
pub fn share(kind: Kind, knob: f64) -> f64 {
    let min = natural_range(kind).map_or(0.4, |n| (MIN_RANGE / n).min(0.5));
    min + (1.0 - min) * knob.clamp(0.0, 1.0)
}
/// The other way round, from a range in dB (Sound Effects: in % of the natural one).
pub fn knob(kind: Kind, range: f64) -> f64 {
    let min = share(kind, 0.0);
    ((range / natural_range(kind).unwrap_or(100.0) - min) / (1.0 - min)).clamp(0.0, 1.0)
}

/// Mean square over about 50 ms.
#[derive(Clone, Copy, Debug)]
pub struct Follower { pub ms: f64, k: f64 }
impl Follower {
    pub fn new(sr: f64) -> Self { Self::over(0.05, sr) }
    fn over(secs: f64, sr: f64) -> Self { Follower { ms: 0.0, k: 1.0 / (secs * sr) } }
    #[inline]
    pub fn push(&mut self, y: f64) -> f64 { self.ms += self.k * (y * y - self.ms); self.ms }
}

/// The gain of one instrument's sound.
#[derive(Clone, Copy)]
struct Voice {
    follow: Follower,
    /// a quicker one: the ring of a drum has died away long before 50 ms have forgotten the stroke
    quick: Follower,
    gain: f64,
    /// a stroke's gain is reached in a few steps, without a click
    target: f64,
    step: f64,
    /// the held sound: its curve, its strength, and gain and mean square there
    held: Option<(&'static Curve, f64, f64, f64)>,
    /// what the sound is multiplied by to be in the table's units
    scale: f64,
}
impl Voice {
    fn new(sr: f64, scale: f64) -> Self { Voice { follow: Follower::new(sr), quick: Follower::over(0.012, sr), gain: 1.0, target: 1.0, step: 0.0, held: None, scale } }
    fn start(&mut self, c: &Curve, vel: f64, share: f64, silent: bool, sr: f64) {
        let new = c.gain(vel, share);
        if silent { self.follow.ms = 0.0; self.quick.ms = 0.0; self.gain = new; self.target = new; self.step = 0.0; return; }
        let (e_old, e_new) = (self.follow.ms.min(self.quick.ms), 10f64.powf(c.level(vel) / 10.0));
        self.target = ((self.gain * self.gain * e_old + new * new * e_new) / (e_old + e_new)).sqrt();
        // down before a loud stroke has begun to sound, up a little slower
        let secs = if self.target < self.gain { 0.00025 } else { 0.001 };
        self.step = (self.target - self.gain) / (secs * sr).max(1.0);
    }
    #[inline]
    fn tick(&mut self, y: f64, sr: f64) -> f64 {
        let ms = self.follow.push(y * self.scale);
        self.quick.push(y * self.scale);
        if self.step != 0.0 {
            self.gain += self.step;
            if (self.target - self.gain) * self.step <= 0.0 { self.gain = self.target; self.step = 0.0; }
        } else if let Some((c, _, goal, e)) = self.held {
            // as fast as the sound itself follows the hand; slower while something louder still rings
            if goal != self.gain { self.gain += (goal - self.gain) * (e / ms.max(1e-30)).min(1.0) / (c.rise.max(0.05) as f64 * sr); }
        }
        self.gain
    }
}

/// The slot's gains: one, or one for each of the Sound Effects.
pub struct Dynamics { kind: Kind, size: u8, sr: f64, share: f64, voices: [Voice; effects::PARTS] }

impl Dynamics {
    pub fn new(kind: Kind, size: u8, sr: f64) -> Self {
        let voices = std::array::from_fn(|i| Voice::new(sr, if kind == Kind::SoundEffects { 10f64.powf(-effects::KINDS[i].balance_db() / 20.0) } else { 1.0 }));
        Dynamics { kind, size, sr, share: 1.0, voices }
    }
    /// the voice, instrument, size and `Curve::art` of an articulation
    fn place(&self, art: Art) -> (usize, Kind, u8, u8) {
        if self.kind == Kind::SoundEffects { let i = effects::part_of(art).unwrap_or(0); return (i, effects::KINDS[i], effects::size_of(i, self.size), HIT); }
        (0, self.kind, self.size, match art { Art::Extra(i) => i, _ => HIT })
    }
    /// Once per block. A held sound follows the knob at once, a stroke keeps the gain it was struck with.
    pub fn set_knob(&mut self, knob: f64) {
        let share = share(self.kind, knob);
        if share == self.share { return; }
        self.share = share;
        for v in &mut self.voices { if let Some((c, vel, goal, _)) = &mut v.held { *goal = c.gain(*vel, share); } }
    }
    /// `silent(i)`: nothing sounds of voice i.
    pub fn strike(&mut self, art: Art, vel: f64, roll: bool, beater: &Beater, beater_sel: u8, silent: impl Fn(usize) -> bool) {
        let (i, kind, size, art) = self.place(art);
        // a Custom beater goes by the preset nearest in hardness
        let list = kind.beaters();
        let b = if (beater_sel as usize) < list.len() { beater_sel } else {
            let far = |b: &Beater| if b.is_reserved() { f64::INFINITY } else { (b.hardness - beater.hardness).abs() };
            (0..list.len()).min_by(|&a, &b| far(&list[a]).total_cmp(&far(&list[b]))).unwrap_or(0) as u8
        };
        if let Some(c) = curve(kind, size, art, b, roll) { self.voices[i].start(c, vel, self.share, silent(i), self.sr); }
    }
    /// A held sound begins or changes its strength.
    pub fn hold(&mut self, h: Hold, silent: impl Fn(usize) -> bool) {
        let (i, kind, size, art) = if self.kind == Kind::SoundEffects { let (i, kind, size, _) = self.place(Art::Extra(h.art)); (i, kind, size, ROLL) }
            else { (0, self.kind, self.size, if h.art == Hold::ROLL { ROLL } else { HELD + h.art }) };
        let Some(c) = curve(kind, size, art, 0, true) else { return };
        let v = &mut self.voices[i];
        if v.held.map_or(true, |o| !std::ptr::eq(o.0, c)) { v.start(c, h.level, self.share, silent(i), self.sr); }
        v.held = Some((c, h.level, c.gain(h.level, self.share), 10f64.powf(c.level(h.level) / 10.0)));
    }
    /// The key of a held sound was released (None: every one): it rings on at the gain it has.
    pub fn release(&mut self, art: Option<u8>) {
        match art {
            Some(a) if self.kind == Kind::SoundEffects => if let Some(i) = effects::part_of(Art::Extra(a)) { self.voices[i].held = None; },
            _ => for v in &mut self.voices { v.held = None; },
        }
    }
    pub fn reset(&mut self) { for v in &mut self.voices { *v = Voice { held: None, ..Voice::new(self.sr, v.scale) }; } }
    /// The gain for voice `i`'s sample `y`.
    #[inline]
    pub fn tick(&mut self, i: usize, y: f64) -> f64 { self.voices[i].tick(y, self.sr) }
    /// The gain of voice i's last sample.
    #[inline]
    pub fn gain(&self, i: usize) -> f64 { self.voices[i].gain }
}
