//! Physical Percussion — core (no host code). See docs/SPEC.md.
//!
//! - `kind`: the instruments and their articulation names
//! - `keymap`: the key layout inside one slot's octave (white = single stroke, black = roll)
//! - `model`: the interface every instrument model implements; `placeholder`: a stand-in sound until the physical
//!   models exist
//! - `modal`: the loops over the modes and the contact solver the drums share
//! - `gran_cassa` (+ `gran_cassa_table`, `bessel`): the Gran Cassa's physical model (docs/GRAN_CASSA.md)
//! - `snare` (+ `snare_table`): the snare drum's physical model (docs/SNARE.md)
//! - `tomtom` (+ `tomtom_table`): the Tomtom's physical model on the same engine (docs/TOMTOM.md)
//! - `cymbal` (+ `cymbal_table`): the suspended cymbal's physical model (docs/SUSP_CYMBAL.md)
//! - `piatti` (+ `piatti_table`): two such plates that meet (docs/PIATTI.md)
//! - `tamtam` (+ `tamtam_table`): the Tam-tam's physical model on the cymbal's plate (docs/TAMTAM.md)
//! - `triangle` (+ `triangle_table`): the triangle's physical model (docs/TRIANGLE.md)
//! - `tambourine` (+ `tambourine_table`): the tambourine's physical model (docs/TAMBOURINE.md)
//! - `bell_plate` (+ `bell_plate_table`): the bell plates' physical model (docs/BELL_PLATE.md)
//! - `hammer` (+ `hammer_table`): Mahler's hammer, a physical model (docs/HAMMER.md)
//! - `woodblock` (+ `woodblock_table`): the woodblocks' physical model (docs/WOODBLOCK.md)
//! - `slapstick` (+ `slapstick_table`): the slapstick's physical model (docs/SLAPSTICK.md)
//! - `almglocken` (+ `almglocken_table`): a herd of cow bells, a physical model (docs/ALMGLOCKEN.md)
//! - `wind_machine`: the wind machine's physical model (docs/WIND_MACHINE.md)
//! - `effects`: slapstick, hammer, wind machine and both thunder sheets in one slot
//! - `module`: one slot (model + roll + channel / base note / level / pan)
//! - `rack`: all slots, MIDI routing by channel and base note, stereo mix; `early`: early reflections per slot

pub mod almglocken;
pub mod almglocken_table;
pub mod bell_plate;
pub mod bell_plate_table;
pub mod bessel;
pub mod castanets;
pub mod castanets_table;
pub mod slapstick;
pub mod slapstick_table;
pub mod sleigh;
pub mod sleigh_table;
pub mod cymbal;
pub mod cymbal_table;
pub mod dynamics;
pub mod dynamics_table;
pub mod early;
pub mod effects;
pub mod gran_cassa;
pub mod gran_cassa_table;
pub mod hammer;
pub mod hammer_table;
pub mod keymap;
pub mod kind;
pub mod modal;
mod simd;
pub mod model;
pub mod module;
pub mod piatti;
pub mod piatti_table;
pub mod placeholder;
pub mod rack;
pub mod snare;
pub mod snare_rim;
pub mod snare_rim_table;
pub mod snare_table;
pub mod snare_free_table;
pub mod tambourine;
pub mod tambourine_table;
pub mod tamtam;
pub mod tamtam_table;
pub mod thunder;
pub mod tomtom;
pub mod tomtom_table;
pub mod triangle;
pub mod triangle_table;
pub mod wind_machine;
pub mod woodblock;
pub mod woodblock_table;
