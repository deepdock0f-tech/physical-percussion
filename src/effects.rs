//! Sound Effects: the slapstick, the hammer, the wind machine and the two thunder sheets in one slot (owner 2026-12-26), each on keys of
//! its own. Nothing is modelled here: every part is the instrument's own model at the level it has in a slot of its own
//! (`Kind::balance_db`), so it sounds as it does there. The parts sound side by side; the wind and both sheets can be held at once.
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

/// The parts 0..=2 are articulations 0..=2 (F, G, A), which can be held.
const WIND: usize = 0;
const LARGE: usize = 1;
const SMALL: usize = 2;
const SLAPSTICK: usize = 3;
const HAMMER: usize = 4;

struct Part { model: Box<dyn Model>, gain: f64, wide: bool }

pub struct Effects {
    parts: [Part; 5],
    /// the last sample of the parts that are not wide (`Kind::is_wide`): all their reflections carry the same sound
    narrow: f64,
}

impl Effects {
    /// `size`: what the hammer strikes (`Kind::Hammer.sizes()`).
    pub fn new(size: u8, sr: f64) -> Self {
        let part = |kind: Kind, model: Box<dyn Model>| Part { model, gain: 10f64.powf(kind.balance_db() / 20.0), wide: kind.is_wide() };
        Effects {
            parts: [
                part(Kind::WindMachine, Box::new(WindMachine::new(sr))),
                part(Kind::ThunderSheet, Box::new(Thunder::new(0, sr))),
                part(Kind::ThunderSheet, Box::new(Thunder::new(1, sr))),
                part(Kind::Slapstick, Box::new(Slapstick::new(sr))),
                part(Kind::Hammer, Box::new(Hammer::new(size, sr))),
            ],
            narrow: 0.0,
        }
    }
}

impl Model for Effects {
    fn strike(&mut self, s: Stroke) {
        let part = match s.art {
            Art::Hit | Art::Muted => SLAPSTICK,
            Art::Extra(0) => WIND,
            Art::Extra(1) => LARGE,
            Art::Extra(2) => SMALL,
            Art::Extra(4) => HAMMER,
            Art::Extra(_) => return,
        };
        self.parts[part].model.strike(Stroke { art: Art::Hit, ..s });
    }
    fn hold(&mut self, h: Option<Hold>) {
        match h {
            Some(h) => if let Some(p) = self.parts[..=SMALL].get_mut(h.art as usize) { p.model.hold(Some(Hold { art: Hold::ROLL, level: h.level })); },
            None => for p in &mut self.parts[..=SMALL] { p.model.hold(None); },
        }
    }
    fn release(&mut self, art: u8) { if let Some(p) = self.parts[..=SMALL].get_mut(art as usize) { p.model.hold(None); } }
    fn damp(&mut self) { for p in &mut self.parts { if !p.model.is_silent() { p.model.damp(); } } }
    fn set_humanize(&mut self, x: f64) { for p in &mut self.parts { p.model.set_humanize(x); } }
    fn set_distance(&mut self, d: f64) { for p in &mut self.parts { p.model.set_distance(d); } }
    fn silence(&mut self) { for p in &mut self.parts { p.model.silence(); } self.narrow = 0.0; }
    fn is_silent(&self) -> bool { self.parts.iter().all(|p| p.model.is_silent()) }
    fn tick(&mut self) -> f64 {
        let (mut narrow, mut wide) = (0.0, 0.0);
        for p in &mut self.parts {
            if p.model.is_silent() { continue; }
            let y = p.gain * p.model.tick();
            if p.wide { wide += y; } else { narrow += y; }
        }
        self.narrow = narrow;
        narrow + wide
    }
    fn mixtures(&self) -> [f64; MIXTURES] {
        let mut out = [self.narrow; MIXTURES];
        for p in self.parts.iter().filter(|p| p.wide) { for (o, x) in out.iter_mut().zip(p.model.mixtures()) { *o += p.gain * x; } }
        out
    }
}
