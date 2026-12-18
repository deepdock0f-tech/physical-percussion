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
            Kind::GranCassa => ["Center", "Wood stick", "Rute", ""],
            // rim only = sul cerchio (stick on the hoop alone), owner 2026-12-18
            Kind::Snare => ["Rimshot", "Rim only (sul cerchio)", "Snares off", "Cross stick"],
            Kind::Tomtom => ["Rimshot", "Soft mallet", "Shell (stick)", ""],
            Kind::Triangle => ["Thin beater", "Thick beater", "", ""],
            Kind::SuspCymbal => ["Stick (edge)", "Bell", "Scrape", ""],
            Kind::Piatti => ["Soft clash", "Sizzle (zischend)", "Stick on plate", ""],
            Kind::Tamtam => ["Hard beater", "Edge (stick)", "Scrape", ""],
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

    /// Whether the D key (muted hit) means something for this instrument. If not, D plays the plain hit.
    pub fn has_muted(self) -> bool {
        !matches!(self, Kind::Slapstick | Kind::Woodblocks)
    }
}
