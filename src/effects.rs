//! Sound Effects: the slapstick, the hammer, the wind machine and the two thunder sheets in one slot (owner 2026-12-26), each on keys of
//! its own. Nothing is modelled here: every part is the instrument's own model at the level it has in a slot of its own
//! (`Kind::balance_db`), so it sounds as it does there. The rack gives every part its own place on the stage (`SlotSettings::part_pan`). The parts sound side by side; the wind and both sheets can be held at once.
//!
//! | key | part |
//! |---|---|
//! | C | slapstick |
//! | D | hammer (the slot's size and beater are the hammer's) |
//! | F, F# | wind machine: one push, turned |
//! | G, G# | large thunder sheet: one shake, shaken |
//! | A, A# | small thunder sheet: one shake, shaken |

use crate::hammer::Hammer;
use crate::keymap::Art;
use crate::kind::Kind;
use crate::model::{Hold, Model, Stroke, MIXTURES};
use crate::slapstick::Slapstick;
use crate::thunder::Thunder;
use crate::wind_machine::WindMachine;

/// The parts in the order of their keys, and the instrument each one is.
pub const PARTS: usize = 5;
pub const KINDS: [Kind; PARTS] = [Kind::Slapstick, Kind::Hammer, Kind::WindMachine, Kind::ThunderSheet, Kind::ThunderSheet];
const SLAPSTICK: usize = 0;
const HAMMER: usize = 1;
/// the wind, the large and the small sheet are articulations 0..=2 (F, G, A), which can be held
const HELD: usize = 2;

/// Where the parts stand until they are moved: the instruments' own places (pan units, as `SlotSettings::pan`).
pub fn default_pans() -> [f64; PARTS] { KINDS.map(|k| k.default_pan()) }

/// The part an articulation belongs to.
pub fn part_of(art: Art) -> Option<usize> {
    match art {
        Art::Hit | Art::Muted => Some(SLAPSTICK),
        Art::Extra(i @ 0..=2) => Some(HELD + i as usize),
        Art::Extra(4) => Some(HAMMER),
        Art::Extra(_) => None,
    }
}

/// The size of part `i` in a slot of size `size`: the hammer has the slot's, the thunder sheets are the large and the small one.
pub fn size_of(i: usize, size: u8) -> u8 { match i { HAMMER => size, 4 => 1, _ => 0 } }

struct Part { model: Box<dyn Model>, gain: f64, last: f64 }

pub struct Effects { parts: [Part; PARTS] }

impl Effects {
    /// `size`: what the hammer strikes (`Kind::Hammer.sizes()`).
    pub fn new(size: u8, sr: f64) -> Self {
        let part = |kind: Kind, model: Box<dyn Model>| Part { model, gain: 10f64.powf(kind.balance_db() / 20.0), last: 0.0 };
        Effects {
            parts: [
                part(Kind::Slapstick, Box::new(Slapstick::new(sr))),
                part(Kind::Hammer, Box::new(Hammer::new(size, sr))),
                part(Kind::WindMachine, Box::new(WindMachine::new(sr))),
                part(Kind::ThunderSheet, Box::new(Thunder::new(0, sr))),
                part(Kind::ThunderSheet, Box::new(Thunder::new(1, sr))),
            ],
        }
    }
}

impl Model for Effects {
    fn strike(&mut self, s: Stroke) {
        let Some(part) = part_of(s.art) else { return };
        self.parts[part].model.strike(Stroke { art: Art::Hit, ..s });
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            Some(h) => if let Some(p) = self.parts[HELD..].get_mut(h.art as usize) { p.model.hold(Some(Hold { art: Hold::ROLL, level: h.level })); },
            None => for p in &mut self.parts[HELD..] { p.model.hold(None); },
        }
    }
    fn release(&mut self, art: u8) { if let Some(p) = self.parts[HELD..].get_mut(art as usize) { p.model.hold(None); } }
    fn damp(&mut self) { for p in &mut self.parts { if !p.model.is_silent() { p.model.damp(); } } }
    fn set_humanize(&mut self, x: f64) { for p in &mut self.parts { p.model.set_humanize(x); } }
    fn set_distance(&mut self, d: f64) { for p in &mut self.parts { p.model.set_distance(d); } }
    fn silence(&mut self) { for p in &mut self.parts { p.model.silence(); p.last = 0.0; } }
    fn is_silent(&self) -> bool { self.parts.iter().all(|p| p.model.is_silent()) }
    fn tick(&mut self) -> f64 {
        let mut sum = 0.0;
        for p in &mut self.parts { p.last = if p.model.is_silent() { 0.0 } else { p.gain * p.model.tick() }; sum += p.last; }
        sum
    }
    fn part(&self, i: usize) -> f64 { self.parts[i].last }
    fn part_silent(&self, i: usize) -> bool { self.parts[i].model.is_silent() }
    fn part_mixtures(&self, i: usize) -> [f64; MIXTURES] { let p = &self.parts[i]; p.model.mixtures().map(|x| p.gain * x) }
}
