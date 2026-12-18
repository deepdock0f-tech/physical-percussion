//! The instruments a slot can hold, and the names of their instrument-specific articulations
//! (the F, G and A keys of the slot's octave; see `keymap`). The articulation names are a first proposal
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

    /// Names of the instrument-specific articulations on F, G and A ("" = not used: the key and its roll are silent).
    pub fn extra_names(self) -> [&'static str; 3] {
        match self {
            Kind::GranCassa => ["Center", "Wood stick", "Rute"],
            Kind::Snare => ["Rimshot", "Snares off", "Cross stick"],
            Kind::Tomtom => ["Rimshot", "Soft mallet", "Shell (stick)"],
            Kind::Triangle => ["Thin beater", "Thick beater", ""],
            Kind::SuspCymbal => ["Stick (edge)", "Bell", "Scrape"],
            Kind::Piatti => ["Soft clash", "Sizzle (zischend)", "Stick on plate"],
            Kind::Tamtam => ["Hard beater", "Edge (stick)", "Scrape"],
            Kind::Slapstick => ["Soft", "", ""],
            Kind::Woodblocks => ["Block 2", "Block 3", "Block 4"],
            Kind::Tambourine => ["Thumb roll", "Knee / fist", "Jingles only"],
        }
    }

    /// Whether the D key (muted hit) means something for this instrument. If not, D plays the plain hit.
    pub fn has_muted(self) -> bool {
        !matches!(self, Kind::Slapstick | Kind::Woodblocks)
    }
}
