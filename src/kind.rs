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
    /// Mahler's hammer (Symphony No. 6): a large wooden mallet on a wooden box or platform
    Hammer,
    /// concert castanets on handles, one in each hand
    Castanets,
    /// 25 round bells on a stick
    SleighBells,
    /// cow bells with clappers, for a herd (Mahler's Herdenglocken)
    Almglocken,
    /// tuned aluminium plates hung from cords, C2 to C5: church bells in the distance (Mahler, R. Strauss)
    BellPlates,
    /// a slatted drum turned with a crank under a stretched cloth (R. Strauss, Don Quixote and Eine Alpensinfonie)
    WindMachine,
    /// a thin sheet of steel, hung up or held, shaken by its edge (R. Strauss, Eine Alpensinfonie)
    ThunderSheet,
    /// slapstick, hammer, wind machine and both thunder sheets in one slot, each on keys of its own (owner 2026-12-26; src/effects.rs)
    SoundEffects,
}

/// A beater: a preset of hardness (0 soft – 1 hard), mass and contact radius. "Custom" sets the three directly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beater {
    pub name: &'static str,
    pub hardness: f64,
    pub mass_g: f64,
    pub radius_mm: f64,
}

impl Beater {
    /// A place kept in an instrument's list for a beater to come (the parameter's and CC's values for it stay free):
    /// choosing it does nothing, the beater in use stays (docs/SPEC.md §4c)
    pub const RESERVED: Beater = Beater { name: "", hardness: 0.0, mass_g: 1.0, radius_mm: 1.0 };
    pub fn is_reserved(&self) -> bool { self.name.is_empty() }
}

/// A size of an instrument (preset). `thickness` is relative to the usual weight (1 = medium; thin < 1 < heavy).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub name: &'static str,
    pub diameter_cm: f64,
    pub thickness: f64,
}
/// Most sizes any instrument has.
pub const MAX_SIZES: usize = 6;

/// Most beaters any instrument has; the beater parameter's top value (MAX_BEATERS) means Custom.
pub const MAX_BEATERS: usize = 6;

pub const ALL: [Kind; 18] = [
    Kind::GranCassa, Kind::Snare, Kind::Tomtom, Kind::Triangle, Kind::SuspCymbal,
    Kind::Piatti, Kind::Tamtam, Kind::Slapstick, Kind::Woodblocks, Kind::Tambourine,
    Kind::Hammer, Kind::Castanets, Kind::SleighBells, Kind::Almglocken, Kind::BellPlates,
    Kind::WindMachine,
    Kind::ThunderSheet, Kind::SoundEffects,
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
            Kind::Hammer => "Hammer",
            Kind::Castanets => "Castanets",
            Kind::SleighBells => "Sleigh Bells",
            Kind::Almglocken => "Almglocken",
            Kind::BellPlates => "Bell Plates",
            Kind::WindMachine => "Wind Machine",
            Kind::ThunderSheet => "Thunder Sheet",
            Kind::SoundEffects => "Sound Effects",
        }
    }

    /// Now a part of the Sound Effects slot and no longer offered as an instrument of its own (owner 2026-12-26). A project saved with
    /// one keeps it, on the keys it was written for.
    pub fn in_effects(self) -> bool { matches!(self, Kind::Slapstick | Kind::Hammer | Kind::WindMachine | Kind::ThunderSheet) }

    /// Names of the instrument-specific articulations on F, G, A, B and D (in this order; "" = not used: the key and its roll are silent).
    /// B is single strokes only (it has no black key above it in the octave).
    pub fn extra_names(self) -> [&'static str; 5] {
        match self {
            // beaters (Rute, wood stick, triangle / cymbal beaters, ...) are chosen with the slot's beater, not with keys;
            // centre / edge with the strike position (2026-12-18)
            // F / F#: on the hoop (rim) with the slot's beater, owner 2026-12-18
            Kind::GranCassa => ["Rim", "", "", "", ""],
            // rim only = sul cerchio (stick on the hoop alone), owner 2026-12-18; the snares are switched by the slot's
            // parameter and CC22, not by a key (owner 2026-12-23)
            Kind::Snare => ["Open rimshot", "Closed rimshot", "Stick on stick", "Rim only (sul cerchio)", ""],
            Kind::Tomtom => ["Rimshot", "Shell", "", "", ""],
            Kind::Triangle => ["Upper side", "Straight", "", "", ""],
            Kind::SuspCymbal => ["Bell", "Scratch", "", "", "Edge"],
            // soft clashes are soft strokes on C; one plate struck with a stick is a Suspended Cymbal slot (owner 2026-12-23)
            Kind::Piatti => ["", "Slide (zischend)", "", "", ""],
            // a metal beater drawn over the face, on the key of the cymbal's scratch (owner 2026-12-24)
            Kind::Tamtam => ["", "Scratch", "", "", ""],
            // C alone: soft slaps are soft velocities, and nobody plays a roll on it (owner 2026-12-25)
            Kind::Slapstick => ["", "", "", "", ""],
            // a high / low pair (owner 2026-12-18): C = high, F = low. C is the block of the slot's size, F the next larger one
            // (proposal 2026-12-24); another block = another slot at another size
            Kind::Woodblocks => ["Next larger block", "", "", "", ""],
            // C is the hand on the head, C# the shake, F# the thumb roll, A the jingles alone (proposal 2026-12-24); the fist is a beater, softer strokes are soft velocities
            Kind::Tambourine => ["Thumb roll", "", "Jingles only", "", ""],
            // single blows only (proposal 2026-12-20): no F–B articulations
            Kind::Hammer => ["", "", "", "", ""],
            // C is one hand on the thigh; the hands apart: CC23 (proposal 2026-12-24)
            Kind::Castanets => ["Both hands, thigh", "One hand, air", "Both hands, air", "", ""],
            // C is the slap on the hand that holds it, C# the shake (proposal 2026-12-24)
            Kind::SleighBells => ["Snap", "Swing down", "", "", ""],
            // every key is a bell of its own (`is_tuned`)
            Kind::Almglocken => ["", "", "", "", ""],
            // every key is a plate of its own (`span`)
            Kind::BellPlates => ["", "", "", "", ""],
            // C one push, C# turned as long as the key is held
            Kind::WindMachine => ["", "", "", "", ""],
            // C one shake, C# shaken as long as the key is held
            Kind::ThunderSheet => ["", "", "", "", ""],
            // C is the slapstick; the order of `effects::Effects`' parts (keys: owner 2026-12-26)
            Kind::SoundEffects => ["Wind: one push", "Thunder, large: one shake", "Thunder, small: one shake", "", "Hammer"],
        }
    }

    /// A sound of its own on the black key of articulation `i`, in place of a roll: it lasts as long as the key is held
    /// (name, how it is played). The Suspended Cymbal's rubber ball (G#) and bow (A#), owner 2026-12-23.
    pub fn extra_held(self, i: u8) -> Option<(&'static str, &'static str)> {
        match (self, i) {
            (Kind::SuspCymbal, 1) => Some(("Superball", "a rubber ball rubbed over the metal; hold the key")),
            (Kind::SuspCymbal, 2) => Some(("Bow", "a string bow drawn across the edge; hold the key")),
            // the thumb skips round the edge of the head as long as the key is held; CC11 presses it harder or softer
            (Kind::Tambourine, 0) => Some(("Thumb roll", "the thumb rubbed round the edge of the head; hold the key")),
            (Kind::SoundEffects, 0) => Some(("Wind: turned", "as long as the key is held; CC11: how fast")),
            (Kind::SoundEffects, 1) => Some(("Thunder, large: shaken", "as long as the key is held; CC11: how hard")),
            (Kind::SoundEffects, 2) => Some(("Thunder, small: shaken", "as long as the key is held; CC11: how hard")),
            _ => None,
        }
    }

    /// A white key whose one stroke is drawn over the instrument and takes its time: it ends at the end of the way,
    /// or earlier when the key is released (owner 2026-12-23: a scratch cannot go on like a roll).
    pub fn extra_drawn(self, i: u8) -> bool { matches!(self, Kind::SuspCymbal | Kind::Tamtam) && i == 1 }

    /// The roll (C#) is one sound that lasts as long as the key is held, not a series of strokes: the Piatti's plates rubbed together,
    /// the wind machine's crank turned, the thunder sheet shaken.
    pub fn roll_held(self) -> bool { matches!(self, Kind::Piatti | Kind::WindMachine | Kind::ThunderSheet) }

    /// Turned with a crank: no strokes, so no roll speed, strike position or beater; CC11 is how fast the player means to turn it.
    pub fn is_cranked(self) -> bool { self == Kind::WindMachine }

    /// so large that its parts reach the listener over the floor and the walls on different ways (`Model::mixtures`)
    pub fn is_wide(self) -> bool { self == Kind::ThunderSheet }

    /// Nothing is struck: the hands keep the instrument itself moving, so no strike position and no roll speed; CC11 is how hard they shake.
    pub fn is_shaken(self) -> bool { self == Kind::ThunderSheet }

    /// A held sound begins with the note's velocity and keeps it until the channel's CC11 moves: what CC11 stood at before the
    /// note does not count (the first strength is the velocity, what comes after it CC11; proposal 2026-12-26).
    pub fn holds_velocity(self) -> bool { matches!(self, Kind::WindMachine | Kind::ThunderSheet | Kind::SoundEffects) }

    /// Which of the slot's held sounds (`module::HELD`) articulation `i` is. One instrument has one, and a new one takes its place;
    /// the wind and the two thunder sheets sound at the same time.
    pub fn held_place(self, i: u8) -> usize { if self == Kind::SoundEffects { i as usize % crate::module::HELD } else { 0 } }

    /// The hand (CC64) waits for the key: what is played rings as usual while its key is held and is stopped when the key is
    /// released (owner 2026-12-23: the plates go to the chest; quick passages are then written with the note lengths alone).
    /// Seen from the player's side this is a sustain pedal: up (0..63) = the key ends the sound, down (64..127) = it rings on.
    pub fn hand_waits(self) -> bool { self == Kind::Piatti }

    /// CC64 below 64 is a pressure that grows towards 0, not a switch: the player rubs the mallet over the face and the sound
    /// fades little by little (owner 2026-12-24)
    pub fn hand_gradual(self) -> bool { matches!(self, Kind::Tamtam | Kind::Triangle | Kind::BellPlates) }

    /// The slot's mute parameter where nothing has moved it (0..63: the hand on, 64..127: off it). For the Piatti CC64 is a sustain
    /// pedal, and one that was never pressed is up: the sound stops with its key (owner 2026-12-23).
    pub fn default_mute(self) -> u8 { if self.hand_waits() { 0 } else { 127 } }

    /// One line on what the plain stroke (C) is, and its roll (C#), for the plugin's Keys tab.
    pub fn hit_about(self) -> (&'static str, &'static str) {
        match self {
            Kind::Triangle => ("the bottom side, struck at an angle", "to and fro in the closed bottom corner"),
            Kind::GranCassa | Kind::Tomtom | Kind::Tamtam => ("the slot's beater", "strokes in quick alternation"),
            Kind::SuspCymbal => ("the slot's beater", "strokes in quick alternation"),
            Kind::Snare => ("the stick on the head", "buzz roll: the sticks bounce"),
            Kind::Piatti => ("the two plates struck together", "the two plates rubbed together"),
            Kind::Slapstick => ("the two boards clapped together", ""),
            Kind::Woodblocks => ("the block of the slot's size", "strokes in quick alternation"),
            Kind::Tambourine => ("the fingertips on the head", "held up and shaken to and fro"),
            Kind::Hammer => ("on the wooden box", ""),
            Kind::Castanets => ("one hand, struck on the thigh", "down on the thigh and up again (redoble)"),
            Kind::Almglocken => ("one bell on each key, the largest on C", ""),
            Kind::SleighBells => ("hanging down; the other hand strikes the hand that holds it", "hanging down, turned quickly to and fro"),
            Kind::BellPlates => ("one plate per key, a semitone apart", ""),
            Kind::WindMachine => ("one push of the crank, then it runs out", "the crank turned as long as the key is held; CC11: how fast"),
            Kind::ThunderSheet => ("one shake, to and fro", "shaken as long as the key is held"),
            Kind::SoundEffects => ("the two boards clapped together", ""),
        }
    }

    /// One line on how articulation `i` is played, for the plugin's Keys tab ("" = not used).
    pub fn extra_about(self, i: u8) -> &'static str {
        match (self, i) {
            (Kind::GranCassa, 0) => "the beater on the wooden hoop",
            (Kind::Snare, 0) => "one stick on head and rim at once",
            (Kind::Snare, 1) => "tip held on the head by the hand, shaft on the rim",
            (Kind::Snare, 2) => "one stick lies on head and rim, the other strikes it",
            (Kind::Snare, 3) => "the stick's tip on the metal rim, not on the head",
            (Kind::Tomtom, 0) => "one stick on head and rim at once",
            (Kind::Tomtom, 1) => "the stick on the side of the drum",
            (Kind::SuspCymbal, 0) => "on the raised centre",
            (Kind::SuspCymbal, 1) => "a metal stick drawn quickly outward over the grooves",
            (Kind::SuspCymbal, 4) => "the shoulder of a stick on the very edge",
            (Kind::Tamtam, 1) => "a triangle beater drawn quickly outward over the face",
            (Kind::Triangle, 0) => "the side near the loop; the roll in the upper corner",
            (Kind::Triangle, 1) => "the bottom side, struck in its plane: thinner",
            (Kind::Piatti, 1) => "one edge drawn once across the other plate",
            (Kind::Woodblocks, 0) => "the block one size larger (Extra large: the same one)",
                        (Kind::Castanets, 0) => "both castanets; CC23 sets how far apart",
            (Kind::Castanets, 1) => "shaken: looser, higher, with a second clap on the way back",
            (Kind::Castanets, 2) => "both shaken; CC23 sets how far apart",
            (Kind::Tambourine, 2) => "head sideways; the other hand taps the root of the holding thumb",
            (Kind::SleighBells, 0) => "held upright, one quick twist; the roll: turned to and fro, a little softer",
            (Kind::SleighBells, 1) => "swung down and held still",
            (Kind::SoundEffects, 0) => "of the crank, then it runs out",
            (Kind::SoundEffects, 1) => "the sheet hung up, to and fro",
            (Kind::SoundEffects, 2) => "the sheet held in the hands, to and fro",
            (Kind::SoundEffects, 4) => "on the wooden box",
            _ => "",
        }
    }

    /// Whether articulation `i` has a single stroke on its white key. Every roll is on a black key (owner 2026-12-18),
    /// so an articulation that is itself a roll (the tambourine's thumb roll) leaves its white key silent.
    pub fn extra_has_single(self, i: u8) -> bool {
        match (self, i) {
            (Kind::Tambourine, 0) => false, // thumb roll: F# only
            (k, i) => !k.extra_names()[i as usize % 5].is_empty(),
        }
    }

    /// Whether articulation `i` (0 = F, 1 = G, 2 = A, 4 = D) has a roll on the black key above it. If not, that black key is
    /// silent. B (3) never has one.
    pub fn extra_has_roll(self, i: u8) -> bool {
        match (self, i) {
            (_, 3) => false,
            (k, i) if k.extra_held(i).is_some() => false,
            // a rimshot strikes the hoop and the head together: no roll (owner 2026-12-23); the snare rolls on C# only
            (Kind::Snare, _) | (Kind::Tomtom, 0) => false,
            // the slide is one movement across the plate
            (Kind::Piatti, 1) => false,
            (Kind::Tamtam, 1) => false,
            // single strokes only (the shake is the roll of the jingles alone)
            (Kind::Tambourine, 2) => false,
            // one movement down
            (Kind::SleighBells, 1) => false,
            // the hammer (the others' black keys are held sounds)
            (Kind::SoundEffects, _) => false,
            (k, i) => !k.extra_names()[i as usize % 5].is_empty(),
        }
    }

    /// Whether a hand on the instrument (CC64, docs/SPEC.md §4h) changes articulation `i`. Not where the player's hands
    /// are taken or already lie on it (the snare's stick on stick and closed rimshot, the plates, the tambourine) or
    /// where the hand would stop what is played (scrapes).
    pub fn extra_takes_hand(self, i: u8) -> bool {
        matches!((self, i), (Kind::GranCassa, 0) | (Kind::Snare, 0 | 3) | (Kind::Tomtom, 0 | 1) | (Kind::SuspCymbal, 0 | 4) | (Kind::Tamtam, 1) | (Kind::Triangle, 0 | 1) | (Kind::Castanets, 0))
    }

    /// The beaters this instrument can be played with (the slot's beater parameter / CC21). The first is the default.
    /// Values are rough presets (class D): to be fitted when the physical models exist.
    pub fn beaters(self) -> &'static [Beater] {
        macro_rules! b { ($n:expr, $h:expr, $m:expr, $r:expr) => { Beater { name: $n, hardness: $h, mass_g: $m, radius_mm: $r } } }
        match self {
            Kind::GranCassa => &[b!("Felt", 0.25, 180.0, 37.0), b!("Hard felt", 0.45, 150.0, 28.5), b!("Wood stick", 0.9, 60.0, 6.0), b!("Rute", 0.7, 120.0, 40.0)],
            // the brush is left for later (the owner, 2026-12-21): its place (CC21 64–127) is kept
            Kind::Snare => &[b!("Stick", 0.9, 50.0, 5.0), Beater::RESERVED],
            Kind::Tomtom => &[b!("Stick", 0.9, 50.0, 5.0), b!("Soft mallet", 0.3, 60.0, 15.0), b!("Brush", 0.4, 40.0, 30.0)],
            Kind::Triangle => &[b!("Beater", 1.0, 50.0, 3.0), b!("Thin beater", 1.0, 12.5, 1.5), b!("Thick beater", 1.0, 89.0, 4.0), b!("Wood stick", 0.35, 25.0, 6.5)],
            // the mass that takes part in the stroke; all but the brush fitted (docs/SUSP_CYMBAL.md §6)
            Kind::SuspCymbal => &[b!("Yarn mallet", 0.74, 30.0, 16.0), b!("Stick", 0.98, 38.0, 4.0), b!("Brush", 0.4, 40.0, 30.0), b!("Triangle beater", 1.0, 25.0, 2.0), b!("Timpani mallet", 0.70, 26.0, 20.0), b!("Hard yarn mallet", 0.82, 28.0, 14.0)],
            Kind::Piatti => &[b!("Plates", 0.8, 1500.0, 40.0)],
            Kind::Tamtam => &[b!("Soft beater", 0.21, 500.0, 69.0), b!("Hard beater", 0.45, 400.0, 45.0), b!("Stick", 0.98, 38.0, 4.0), b!("Plastic mallet", 1.0, 17.0, 14.0), b!("Timpani mallet", 0.70, 26.0, 20.0), b!("Triangle beater", 1.0, 25.0, 2.0)],
            Kind::Slapstick => &[b!("Slapstick", 0.9, 200.0, 50.0)],
            Kind::Woodblocks => &[b!("Hard rubber mallet", 0.66, 18.0, 15.9), b!("Soft rubber mallet", 0.35, 18.0, 15.9), b!("Plastic mallet", 0.96, 16.0, 14.3), b!("Stick", 0.85, 38.0, 4.0)],
            // the fingertips held together: the part of the hand's mass that takes part, fitted (docs/TAMBOURINE.md §5)
            Kind::Tambourine => &[b!("Fingertips", 0.2055, 144.0, 12.0), b!("Stick", 0.9, 50.0, 5.0), b!("Fist", 0.35, 300.0, 25.0)],
            // the cups strike each other
            Kind::Castanets => &[b!("Castanets", 0.9, 40.0, 10.0)],
            // the balls in the bells
            Kind::SleighBells => &[b!("Sleigh bells", 0.9, 2.1, 4.0)],
            // the iron clapper in each bell
            Kind::Almglocken => &[b!("Clappers", 1.0, 130.0, 16.0)],
            // the cloth over the slats
            Kind::WindMachine => &[b!("Cloth", 0.3, 100.0, 50.0)],
            // fitted to the owner's recordings (docs/BELL_PLATE.md §5)
            Kind::BellPlates => &[b!("Rubber hammer", 0.52, 600.0, 35.0), b!("Covered disc", 0.48, 1500.0, 60.0), b!("Hard hammer", 0.80, 200.0, 20.0), b!("Small mallet", 0.58, 70.0, 15.0)],
            Kind::ThunderSheet => &[b!("Hands", 0.2, 3000.0, 40.0)],
            // the 20 pounds of Boston, whose box is the default; a 5 kg mallet with leather and felt round the head, for the "dumpf" blow Mahler
            // asks for; and that one bare: hornbeam, 14.5 x 28 cm, 0.8 kg of handle not taking part (docs/HAMMER.md §2)
            // the Sound Effects': the only part of theirs with a choice
            Kind::Hammer | Kind::SoundEffects => &[b!("Wooden hammer 9 kg", 1.0, 8200.0, 90.0), b!("Padded hammer", 0.6, 4400.0, 80.0), b!("Wooden hammer 5 kg", 1.0, 4200.0, 72.5)],
        }
    }

    /// The sizes an instrument comes in (the slot's size parameter; changing it rebuilds the slot). Common sizes,
    /// values nominal (class D until a model is fitted).
    pub fn sizes(self) -> &'static [Size] {
        macro_rules! s { ($n:expr, $d:expr, $t:expr) => { Size { name: $n, diameter_cm: $d, thickness: $t } } }
        match self {
            Kind::GranCassa => &[s!("32\"", 81.0, 1.0), s!("34\"", 86.4, 1.0), s!("36\"", 91.0, 1.0), s!("38\"", 96.5, 1.0), s!("40\"", 102.0, 1.0), s!("42\"", 106.7, 1.0)],
            Kind::Snare => &[s!("14\" x 5\"", 35.6, 1.0), s!("14\" x 6.5\"", 35.6, 1.0)],
            // even sizes 6–16" (owner 2026-12-20); the shells' depths are in analysis/tom_modes.py
            Kind::Tomtom => &[s!("6\"", 15.2, 1.0), s!("8\"", 20.3, 1.0), s!("10\"", 25.4, 1.0), s!("12\"", 30.5, 1.0), s!("14\"", 35.6, 1.0), s!("16\"", 40.6, 1.0)],
            Kind::Triangle => &[s!("6\"", 15.2, 1.0), s!("8\"", 20.3, 1.0), s!("10\"", 25.4, 1.0)],
            Kind::SuspCymbal => &[s!("16\" thin", 40.6, 0.8), s!("18\" medium", 45.7, 1.0), s!("20\" medium", 50.8, 1.0), s!("14\" thin", 35.6, 0.8)],
            Kind::Piatti => &[s!("18\" medium", 45.7, 1.0), s!("20\" heavy", 50.8, 1.3)],
            Kind::Tamtam => &[s!("28\"", 71.0, 1.0), s!("32\"", 81.0, 1.0), s!("38\"", 96.5, 1.0)],
            Kind::Slapstick => &[s!("20\" x 4\"", 0.0, 1.0)],
            Kind::Woodblocks => &[s!("Tiny 5 3/4\"", 14.6, 1.0), s!("Small 6 5/8\"", 16.8, 1.0), s!("Medium 8 1/8\"", 20.6, 1.0), s!("Large 8 7/8\"", 22.5, 1.0), s!("X large 10 1/2\"", 26.7, 1.0)],
            Kind::Tambourine => &[s!("10\" double row", 25.4, 1.0), s!("10\" single row", 25.4, 1.0), s!("12\" single row", 30.5, 1.0)],
            Kind::Castanets => &[s!("2 7/8\"", 7.3, 1.0)],
            Kind::SleighBells => &[s!("25 bells", 3.0, 1.0)],
            // width of the largest bell
            Kind::Almglocken => &[s!("12 bells", 20.0, 1.0)],
            Kind::BellPlates => &[s!("C2 – C5", 88.0, 1.0)],
            Kind::WindMachine => &[s!("75 cm drum", 75.0, 1.0)],
            // the width of the sheet
            Kind::ThunderSheet => &[s!("Large, hung", 100.0, 1.0), s!("Small, hand-held", 42.0, 1.0)],
            // what is struck: a thick block lying on a box (the owner's pictures), or the top of a large box itself (Boston)
            Kind::Hammer | Kind::SoundEffects => &[s!("Block on a box", 64.0, 1.0), s!("Large box", 122.0, 1.0)],
        }
    }
    /// The usual size (the default, and the size the placeholder's numbers are for).
    /// Default position across the stage, seen from the audience (pan units, ±1 = ±3 m; docs/SPEC.md §4f). The bass
    /// drum and the auxiliary percussion stand stage right (the audience's left) at the back, the timpani in the
    /// middle (owner 2026-12-19, after https://easystagecraft.com/blog/how-to-lay-out-a-70-player-orchestra). The
    /// order within the row is an estimate (D): the large instruments outermost.
    pub fn default_pan(self) -> f64 {
        match self {
            Kind::Tamtam => -1.0, Kind::GranCassa => -0.8, Kind::Piatti => -0.7, Kind::SuspCymbal => -0.6,
            Kind::Tomtom => -0.55, Kind::Snare => -0.5, Kind::Triangle => -0.45, Kind::Tambourine => -0.4,
            Kind::Woodblocks => -0.4, Kind::Slapstick => -0.35, Kind::Hammer => -0.9, Kind::Castanets => -0.4, Kind::SleighBells => -0.4, Kind::Almglocken => -0.4, Kind::BellPlates => -0.95, Kind::WindMachine => -0.9, Kind::ThunderSheet => -0.9,
            // not used: every part has its own (`effects::default_pans`)
            Kind::SoundEffects => -0.9,
        }
    }

    /// The instrument's level next to the others (dB), on top of what its model puts out: with every slot's Level at 0 dB
    /// the instruments stand in their natural proportions (docs/LEVELS.md, measured with `level_measure`). The models
    /// that compute the sound pressure at 1 m (Pa) share one scale here, 0.0141 per Pa (131 dB = full scale).
    pub fn balance_db(self) -> f64 {
        match self {
            // the anchor (matched to physical-timpani by the owner): 10 dB above its computed pressure
            Kind::GranCassa => 0.0,
            Kind::Snare => -3.0, Kind::Tomtom => -6.5, Kind::SuspCymbal => -3.5, Kind::Tamtam => 0.0,
            // 6.5 dB above its computed pressure (measured clashes are about as loud as a snare drum); more would
            // clip the 20" pair at velocity 127
            Kind::Piatti => 3.0,
            // computed: 101 dB at 1 m
            Kind::Triangle => 0.0,
            // 17 dB below its computed 122 dB at 1 m: nothing measured to hold that against, and a small instrument is not to top
            // the drums and cymbals (docs/WOODBLOCK.md §7)
            Kind::Woodblocks => -17.0,
            // computed: 144 dB at 1 m at velocity 127, up to 145 by chance. As loud as fits under full scale from a close microphone:
            // it is over in a few ms, and still sounds softer than its peak (docs/LEVELS.md)
            Kind::Slapstick => -15.5,
            // computed: 153.5 dB peak at 1 m on the large box; set so that the heaviest blow stays unclipped (docs/HAMMER.md §7)
            Kind::Hammer => -25.5,
            Kind::Castanets => 0.0,
            // the shake peaks at about 108 dB at 1 m, the snap at 104, the slap at 101 (estimate, class D; docs/SLEIGH_BELLS.md)
            Kind::SleighBells => -20.0,
            // the bells at velocity 127 compute to 116 to 128 dB at 1 m (peak), 122 on average; set to about 109 dB on average, as the
            // Sleigh Bells and the Tambourine (estimate, class D; docs/ALMGLOCKEN.md §6)
            Kind::Almglocken => -13.0,
            Kind::BellPlates => -3.0,
            Kind::WindMachine => 0.0,
            // computed; set so that the large sheet stays unclipped (docs/THUNDER_SHEET.md §8)
            Kind::ThunderSheet => 3.0,
            // each part has its own instrument's (src/effects.rs)
            Kind::SoundEffects => 0.0,
            // a hard shake or stroke computes to 108 to 112 dB at 1 m; set to about 108 dB (estimate, class D; docs/TAMBOURINE.md §7)
            Kind::Tambourine => -2.0,
        }
    }

    /// The strike position a new slot starts at (docs/SPEC.md §4b): the Snare Drum's is Auto (the top of the range:
    /// the spot follows the dynamics, owner 2026-12-22), the others' the usual spot.
    pub fn default_position(self) -> f64 {
        match self { Kind::Snare => 1.0, _ => 0.5 }
    }

    /// The roll speed (strokes per second, both hands) a new slot starts at (docs/SPEC.md §4). The Snare Drum's roll
    /// is a buzz roll: each hand's stroke bounces 3–4 times about 40 ms apart, so the hands alternate about 8 times a
    /// second (the owner saw a piccolo forte roll's right hand move 3 times a second; the auditioned rolls were at 8).
    pub fn default_roll_rate(self) -> f64 {
        match self { Kind::Snare | Kind::Tamtam => 8.0,
            // each hand goes down and up 7 times a second (the owner's recording): four claps
            Kind::Castanets => 28.0,
            // turns a second (the owner's recording: 5.2 times to and fro)
            Kind::SleighBells => 10.5,
            // turns a second (the owner's recordings: 16.7)
            Kind::Tambourine => 16.7, _ => 14.0 }
    }

    pub fn default_size(self) -> u8 {
        match self { Kind::GranCassa => 2, Kind::Snare | Kind::Triangle | Kind::SuspCymbal | Kind::Tamtam | Kind::Hammer | Kind::SoundEffects => 1, Kind::Woodblocks => 2, Kind::Tomtom => 3, _ => 0 }
    }
    /// The indices of the sizes from small to large, as a list shows them. (A size added later stands at the end of
    /// `sizes`, so that the index a project has saved keeps its meaning.)
    pub fn sizes_in_order(self) -> Vec<u8> {
        let l = self.sizes(); let mut o: Vec<u8> = (0..l.len() as u8).collect();
        o.sort_by(|&a, &b| l[a as usize].diameter_cm.total_cmp(&l[b as usize].diameter_cm)); o
    }
    /// The size at `index` (an index past the list = the last size).
    pub fn size(self, index: u8) -> Size { let l = self.sizes(); l[(index as usize).min(l.len() - 1)] }
    /// Metal plates and bars: pitch goes as thickness / size², not 1 / size as for membranes.
    pub fn is_plate(self) -> bool { matches!(self, Kind::Triangle | Kind::SuspCymbal | Kind::Piatti | Kind::Tamtam) }

    /// Whether the plain stroke has a roll (C#). If not, that black key is silent.
    pub fn has_roll(self) -> bool {
        !matches!(self, Kind::Hammer | Kind::Almglocken | Kind::BellPlates | Kind::Slapstick | Kind::SoundEffects) // a hammer blow is single (proposal 2026-12-20); a herd is written bell by bell, and bell plates and the slapstick are struck singly (owner 2026-12-25)
    }

    /// How many keys the slot takes, from its base note up. The bell plates have three octaves (owner 2026-12-25).
    pub fn span(self) -> u8 { if self == Kind::BellPlates { crate::bell_plate_table::PLATES as u8 } else { crate::keymap::OCTAVE } }
    /// Each key is a note (a bell, a plate) of its own instead of a way to play; plain strokes only
    pub fn is_tuned(self) -> bool { matches!(self, Kind::Almglocken | Kind::BellPlates) }
    /// The base note a new slot starts at: C1, or the lowest note of the bell plates, so that every key sounds as written.
    pub fn default_base(self) -> u8 { if self == Kind::BellPlates { crate::bell_plate_table::LOW } else { 24 } }

    /// Whether a hand can stop the instrument at all (CC64). None reaches all the sleigh bells or all the Almglocken; the wind machine stops when the key is released.
    pub fn takes_hand(self) -> bool { !matches!(self, Kind::SleighBells | Kind::Almglocken | Kind::WindMachine) }

    /// Whether a hand on the instrument (CC64) changes its plain stroke. If not, C and C# sound the same with it.
    pub fn has_muted(self) -> bool {
        !matches!(self, Kind::Slapstick | Kind::Woodblocks | Kind::Hammer | Kind::Piatti | Kind::SleighBells | Kind::Almglocken | Kind::WindMachine | Kind::ThunderSheet | Kind::SoundEffects)
    }
}
