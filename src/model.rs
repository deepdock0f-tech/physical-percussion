//! The sound-making part of a slot. Every instrument implements `Model`; the slot (`module`) handles keys, rolls
//! and level, and only tells the model "strike now with this articulation and velocity" or "damp".
//!
//! Rules for every model (as in physical-timpani): `build` may allocate, `strike` / `damp` / `tick` never allocate
//! or lock (they run on the audio thread).

use crate::keymap::Art;
use crate::kind::Kind;

#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub art: Art,
    /// 0..1 (MIDI velocity / 127)
    pub vel: f64,
    /// the 2nd or later stroke of a roll (a model may play these differently from a single hit)
    pub in_roll: bool,
    /// a stroke of a roll (the first too): the time to the roll's next stroke (s); 0 = a single stroke
    pub roll_interval: f64,
    /// strike position: 0 = centre, 0.5 = the instrument's usual spot, 1 = edge (docs/SPEC.md §4b)
    pub position: f64,
    /// the beater in use (a preset of the instrument or Custom)
    pub beater: crate::kind::Beater,
    /// a muffle (cloth) lies on the head: the slot's switch (docs/SPEC.md §4f); instruments without one ignore it
    pub muffle: bool,
    /// a hand lies on the instrument during one of its own strokes (`Art::Extra`; the channel's CC64, docs/SPEC.md §4h).
    /// The plain stroke with the hand is `Art::Muted`.
    pub hand: bool,
}

/// A sound that lasts as long as its black key is held (`Kind::extra_held`): the bow, the rubber ball.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    /// the articulation's number (as in `Art::Extra`), or `Hold::ROLL`
    pub art: u8,
    /// 0..1: how strongly it is drawn (velocity, then the channel's CC11)
    pub level: f64,
}

impl Hold {
    /// the plain stroke's roll, where it is one held sound (`Kind::roll_held`)
    pub const ROLL: u8 = 255;
}

/// how many ways the sound of a large instrument is mixed for its reflections
pub const MIXTURES: usize = 7;

pub trait Model: Send {
    fn strike(&mut self, s: Stroke);
    /// a tuned instrument (`Kind::is_tuned`): which of its notes the next stroke is for, 0 = the lowest
    fn pick(&mut self, _note: u8) {}
    /// starts a held sound or changes its strength; None: the key was released (the instrument rings on)
    fn hold(&mut self, _h: Option<Hold>) {}
    /// the key of held sound `art` was released, where several can sound at once (`Kind::held_place`)
    fn release(&mut self, _art: u8) { self.hold(None); }
    /// the key of a stroke that takes its time (`Kind::extra_drawn`: the scratch) was released: the tip leaves the metal
    fn lift(&mut self) {}
    /// a hand or cloth stops the instrument (the channel's CC64)
    fn damp(&mut self);
    /// how hard a hand or mallet is pressed on the instrument (0..1), where CC64 is gradual (`Kind::hand_gradual`)
    fn press(&mut self, _x: f64) {}
    /// the snares (Snare Drum) are laid on (true, as built) or thrown off, at once, also while the drum sounds; no allocation
    fn set_snares(&mut self, _on: bool) {}
    /// both hands play at once (Castanets): how far the second comes after the first, 0..1 of the instrument's longest; no allocation
    fn set_spread(&mut self, _x: f64) {}
    /// The slot's Humanize (0..1), for a model that varies its own roll.
    fn set_humanize(&mut self, _x: f64) {}
    /// host reset: silence at once
    fn silence(&mut self);
    /// one mono sample (the slot pans it)
    fn tick(&mut self) -> f64;
    /// The sample just returned by `tick` as the walls and the floor hear it, `MIXTURES` times with the instrument's parts mixed
    /// otherwise (only where `Kind::is_wide`): as loud as `tick`'s, but like it in nothing else.
    fn mixtures(&self) -> [f64; MIXTURES] { [0.0; MIXTURES] }
    /// Where a slot's sounds stand apart on the stage (`Kind::SoundEffects`): what sound `i` put into the sample just returned by `tick`,
    fn part(&self, _i: usize) -> f64 { 0.0 }
    /// whether it is silent, and its `mixtures`
    fn part_silent(&self, _i: usize) -> bool { true }
    fn part_mixtures(&self, _i: usize) -> [f64; MIXTURES] { [0.0; MIXTURES] }
    /// nothing sounds: `tick` returns 0 and changes nothing until the next `strike` (the rack then skips the slot)
    fn is_silent(&self) -> bool { false }
    /// the listener's distance (m, docs/SPEC.md §4g): a model with a near field changes its sound (no allocation)
    fn set_distance(&mut self, _d: f64) {}
}

/// Builds the model of an instrument (allocates; call outside the audio thread).
/// Every instrument has its physical model now; nothing uses `placeholder` any more.
pub fn build(kind: Kind, size: u8, sr: f64) -> Box<dyn Model> {
    match kind {
        Kind::GranCassa => Box::new(crate::gran_cassa::GranCassa::new(size, sr)),
        Kind::Snare => Box::new(crate::snare::Snare::new(size, sr)),
        Kind::Tomtom => Box::new(crate::tomtom::new(size, sr)),
        Kind::SuspCymbal => Box::new(crate::cymbal::Cymbal::new(size, sr)),
        Kind::Piatti => Box::new(crate::piatti::Piatti::with(size, sr, crate::piatti::Params::default())),
        Kind::Tamtam => Box::new(crate::tamtam::Tamtam::new(size, sr)),
        Kind::Triangle => Box::new(crate::triangle::Triangle::new(size, sr)),
        Kind::Woodblocks => Box::new(crate::woodblock::Woodblocks::new(size, sr)),
        Kind::Slapstick => Box::new(crate::slapstick::Slapstick::new(sr)),
        Kind::Hammer => Box::new(crate::hammer::Hammer::new(size, sr)),
        Kind::Castanets => Box::new(crate::castanets::Castanets::new(sr)),
        Kind::BellPlates => Box::new(crate::bell_plate::BellPlates::new(sr)),
        Kind::SleighBells => Box::new(crate::sleigh::Sleigh::new(sr)),
        Kind::Almglocken => Box::new(crate::almglocken::Almglocken::new(sr)),
        Kind::WindMachine => Box::new(crate::wind_machine::WindMachine::new(sr)),
        Kind::ThunderSheet => Box::new(crate::thunder::Thunder::new(size, sr)),
        Kind::SoundEffects => Box::new(crate::effects::Effects::new(size, sr)),
        Kind::Tambourine => Box::new(crate::tambourine::Tambourine::new(size, sr)),
    }
}
