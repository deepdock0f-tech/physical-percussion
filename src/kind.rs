//! The instruments a slot can hold, and the names of their instrument-specific articulations
//! (the F, G and A keys of the slot's octave, and B where an instrument uses it; see `keymap`). The articulation names are a first proposal
//! (docs/SPEC.md §3) and still need the owner's approval.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    GranCassa,
    Snare,
    Tomtom,
    Triangle,
    SuspCymbal,
    Piatti,
    Tamtam,
    Slapstick,
    Woodblocks,
    Tambourine,
}

/// A beater: a preset of hardness (0 soft – 1 hard), mass and contact radius. "Custom" sets the three directly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beater {
    pub name: &'static str,
    pub hardness: f64,
    pub mass_g: f64,
    pub radius_mm: f64,
}

/// Most beaters any instrument has; the beater parameter's top value (MAX_BEATERS) means Custom.
pub const MAX_BEATERS: usize = 6;

pub const ALL: [Kind; 10] = [
    Kind::GranCassa, Kind::Snare, Kind::Tomtom, Kind::Triangle, Kind::SuspCymbal,
    Kind::Piatti, Kind::Tamtam, Kind::Slapstick, Kind::Woodblocks, Kind::Tambourine,
];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::GranCassa => "Gran Cassa",
            Kind::Snare => "Snare Drum",
            Kind::Tomtom => "Tomtom",
            Kind::Triangle => "Triangle",
            Kind::SuspCymbal => "Suspended Cymbal",
            Kind::Piatti => "Piatti",
            Kind::Tamtam => "Tamtam",
            Kind::Slapstick => "Slapstick",
            Kind::Woodblocks => "Woodblocks",
            Kind::Tambourine => "Tambourine",
        }
    }

    /// Names of the instrument-specific articulations on F, G, A and B ("" = not used: the key and its roll are silent).
    /// B is single strokes only (it has no black key above it in the octave).
    pub fn extra_names(self) -> [&'static str; 4] {
        match self {
            // beaters (Rute, wood stick, triangle / cymbal beaters, ...) are chosen with the slot's beater, not with keys;
            // centre / edge with the strike position (2026-12-18)
            Kind::GranCassa => ["", "", "", ""],
            // rim only = sul cerchio (stick on the hoop alone), owner 2026-12-18
            Kind::Snare => ["Rimshot", "Rim only (sul cerchio)", "Snares off", "Cross stick"],
            Kind::Tomtom => ["Rimshot", "Shell", "", ""],
            Kind::Triangle => ["", "", "", ""],
            Kind::SuspCymbal => ["Bell", "Scrape", "", ""],
            Kind::Piatti => ["Soft clash", "Sizzle (zischend)", "Stick on plate", ""],
            Kind::Tamtam => ["Scrape", "", "", ""],
            Kind::Slapstick => ["Soft", "", "", ""],
            Kind::Woodblocks => ["Block 2", "Block 3", "Block 4", ""],
            Kind::Tambourine => ["Thumb roll", "Knee / fist", "Jingles only", ""],
        }
    }

    /// Whether articulation `i` (0 = F, 1 = G, 2 = A) has a roll on the black key above it. If not, that black key is
    /// silent. B (3) never has one.
    pub fn extra_has_roll(self, i: u8) -> bool {
        match (self, i) {
            (_, 3) => false,
            (Kind::Snare, 1) => false, // rim only: single strokes (owner 2026-12-18)
            (k, i) => !k.extra_names()[i as usize % 4].is_empty(),
        }
    }

    /// The beaters this instrument can be played with (the slot's beater parameter / CC21). The first is the default.
    /// Values are rough presets (class D): to be fitted when the physical models exist.
    pub fn beaters(self) -> &'static [Beater] {
        macro_rules! b { ($n:expr, $h:expr, $m:expr, $r:expr) => { Beater { name: $n, hardness: $h, mass_g: $m, radius_mm: $r } } }
        match self {
            Kind::GranCassa => &[b!("Felt", 0.25, 180.0, 30.0), b!("Hard felt", 0.5, 150.0, 25.0), b!("Wood stick", 0.9, 60.0, 6.0), b!("Rute", 0.7, 120.0, 40.0)],
            Kind::Snare => &[b!("Stick", 0.9, 50.0, 5.0), b!("Brush", 0.4, 40.0, 30.0)],
            Kind::Tomtom => &[b!("Stick", 0.9, 50.0, 5.0), b!("Soft mallet", 0.3, 60.0, 15.0), b!("Brush", 0.4, 40.0, 30.0)],
            Kind::Triangle => &[b!("Beater", 0.95, 25.0, 2.0), b!("Thin beater", 0.95, 10.0, 1.5), b!("Thick beater", 0.95, 50.0, 3.0)],
            Kind::SuspCymbal => &[b!("Yarn mallet", 0.3, 50.0, 15.0), b!("Stick", 0.9, 50.0, 5.0), b!("Brush", 0.4, 40.0, 30.0), b!("Triangle beater", 0.95, 25.0, 2.0)],
            Kind::Piatti => &[b!("Plates", 0.8, 1500.0, 40.0)],
            Kind::Tamtam => &[b!("Soft beater", 0.2, 600.0, 40.0), b!("Hard beater", 0.5, 400.0, 30.0), b!("Stick", 0.9, 50.0, 5.0)],
            Kind::Slapstick => &[b!("Slapstick", 0.9, 200.0, 50.0)],
            Kind::Woodblocks => &[b!("Stick", 0.9, 50.0, 5.0), b!("Rubber mallet", 0.5, 60.0, 12.0)],
            Kind::Tambourine => &[b!("Hand", 0.3, 300.0, 25.0), b!("Stick", 0.9, 50.0, 5.0)],
        }
    }

    /// Whether the D key (muted hit) means something for this instrument. If not, D plays the plain hit.
    pub fn has_muted(self) -> bool {
        !matches!(self, Kind::Slapstick | Kind::Woodblocks)
    }
}
