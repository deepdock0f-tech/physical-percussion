//! Physical Percussion — core (no host code). See docs/SPEC.md.
//!
//! - `kind`: the instruments and their articulation names
//! - `keymap`: the key layout inside one slot's octave (white = single stroke, black = roll)
//! - `model`: the interface every instrument model implements; `placeholder`: a stand-in sound until the physical
//!   models exist
//! - `module`: one slot (model + roll + channel / base note / level / pan)
//! - `rack`: all slots, MIDI routing by channel and base note, stereo mix

pub mod keymap;
pub mod kind;
pub mod model;
pub mod module;
pub mod placeholder;
pub mod rack;
