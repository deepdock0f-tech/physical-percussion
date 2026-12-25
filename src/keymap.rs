//! Key layout inside one slot's octave (agreed 2026-12-18, simplified 2026-12-23: docs/SPEC.md §2). The octave starts at the slot's base
//! note; white keys are single strokes, black keys are rolls of the white key below. The keys say what is
//! struck and how; the state of the instrument and of the player's hand (snares, damping, muting) is set by CCs.
//!
//! | offset | key | action |
//! |---|---|---|
//! | 0 | C  | hit |
//! | 1 | C# | roll |
//! | 2 | D  | articulation 5 (only where an instrument names one: the Suspended Cymbal's edge) |
//! | 3 | D# | articulation 5 roll |
//! | 4 | E | free (silent) |
//! | 5 | F  | articulation 1 |
//! | 6 | F# | articulation 1 roll |
//! | 7 | G  | articulation 2 |
//! | 8 | G# | articulation 2 roll |
//! | 9 | A  | articulation 3 |
//! | 10 | A# | articulation 3 roll |
//! | 11 | B  | articulation 4, single strokes only (used only by instruments that name one) |
//!
//! A black key can also carry a sound of its own that lasts while it is held (`Kind::extra_held`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    Hit,
    /// the plain stroke with a hand on the instrument (the channel's CC64)
    Muted,
    /// instrument-specific articulation 0..=4 (keys F, G, A, B, D)
    Extra(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Play { art: Art, roll: bool },
    /// a free key: silent
    None,
}

pub const OCTAVE: u8 = 12;

/// Offset of `key` inside the `span` keys starting at `base`, if it is inside (an octave; more for a tuned instrument, `Kind::span`).
pub fn offset(key: u8, base: u8, span: u8) -> Option<u8> {
    key.checked_sub(base).filter(|&o| o < span)
}

pub fn key_action(offset: u8) -> KeyAction {
    match offset {
        0 => KeyAction::Play { art: Art::Hit, roll: false },
        1 => KeyAction::Play { art: Art::Hit, roll: true },
        2 => KeyAction::Play { art: Art::Extra(4), roll: false },
        3 => KeyAction::Play { art: Art::Extra(4), roll: true },
        5 => KeyAction::Play { art: Art::Extra(0), roll: false },
        6 => KeyAction::Play { art: Art::Extra(0), roll: true },
        7 => KeyAction::Play { art: Art::Extra(1), roll: false },
        8 => KeyAction::Play { art: Art::Extra(1), roll: true },
        9 => KeyAction::Play { art: Art::Extra(2), roll: false },
        10 => KeyAction::Play { art: Art::Extra(2), roll: true },
        11 => KeyAction::Play { art: Art::Extra(3), roll: false },
        _ => KeyAction::None,
    }
}

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Note name with C4 = 60 (REAPER's default), e.g. 24 -> "C1".
pub fn note_name(n: u8) -> String {
    format!("{}{}", NAMES[(n % 12) as usize], n as i32 / 12 - 1)
}
/// Parses "C1", "F#2", "Bb0", "C-1" or a plain number.
pub fn parse_note(s: &str) -> Option<u8> {
    let s = s.trim();
    if let Ok(v) = s.parse::<i32>() { return u8::try_from(v).ok().filter(|v| *v <= 127); }
    let mut ch = s.chars();
    let base = match ch.next()?.to_ascii_uppercase() { 'C' => 0, 'D' => 2, 'E' => 4, 'F' => 5, 'G' => 7, 'A' => 9, 'B' => 11, _ => return None };
    let rest: String = ch.collect();
    let (acc, oct) = if let Some(r) = rest.strip_prefix('#') { (1, r) } else if let Some(r) = rest.strip_prefix('b') { (-1, r) } else { (0, rest.as_str()) };
    let oct: i32 = oct.parse().ok()?;
    u8::try_from((oct + 1) * 12 + base + acc).ok().filter(|v| *v <= 127)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn white_single_black_roll() {
        for off in 0..12u8 {
            let black = matches!(off, 1 | 3 | 6 | 8 | 10);
            match key_action(off) {
                KeyAction::Play { roll, .. } => assert_eq!(roll, black, "offset {off}"),
                KeyAction::None => assert_eq!(off, 4),
            }
        }
    }
    #[test]
    fn offsets() {
        assert_eq!(offset(24, 24, OCTAVE), Some(0));
        assert_eq!(offset(35, 24, OCTAVE), Some(11));
        assert_eq!(offset(36, 24, OCTAVE), None);
        assert_eq!(offset(23, 24, OCTAVE), None);
        assert_eq!(offset(127, 120, OCTAVE), Some(7));
    }
    #[test]
    fn names() {
        assert_eq!(note_name(24), "C1");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(0), "C-1");
        assert_eq!(parse_note("C1"), Some(24));
        assert_eq!(parse_note("F#2"), Some(42));
        assert_eq!(parse_note("C-1"), Some(0));
        assert_eq!(parse_note("36"), Some(36));
    }
}
