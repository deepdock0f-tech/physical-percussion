//! One slot of the rack: an instrument model plus its MIDI channel, base note, level, pan and roll.
//! Key handling follows `keymap`; roll speed and dynamics follow docs/SPEC.md §4.
//! `note_on` / `note_off` / `tick` never allocate.

use crate::dynamics::Dynamics;
use crate::keymap::{self, Art, KeyAction};
use crate::kind::{Beater, Kind, MAX_BEATERS};
use crate::model::{self, Hold, Model, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollSpeed {
    /// a fixed number of strokes per second (`roll_rate`)
    Free,
    /// strokes per beat of the host tempo (`roll_per_beat`)
    Sync,
    /// `roll_rate` at the middle dynamics, faster when louder and slower when softer
    Linked,
}

/// Values of one slot, read from the host parameters once per block. Changing these never rebuilds the model.
#[derive(Clone, Copy, Debug)]
pub struct SlotSettings {
    /// MIDI channel 0..=15
    pub channel: u8,
    /// lowest note of the slot's octave (the C key)
    pub base: u8,
    /// linear gain
    pub gain: f64,
    /// where the instrument stands across the stage, seen from the audience: -1 (left) ..= 1 (right) = ±3 m
    /// (as physical-timpani); the direct sound is panned by the angle it is seen at from `distance`
    pub pan: f64,
    /// the same for each of the Sound Effects (in the order of `effects::KINDS`), in place of `pan`
    pub part_pan: [f64; crate::effects::PARTS],
    /// listener's distance (m, 0..10; below early::CLOSE_D the close microphone, docs/SPEC.md §4g)
    pub distance: f64,
    pub roll_mode: RollSpeed,
    /// strokes per second (Free, and Linked at the middle dynamics)
    pub roll_rate: f64,
    /// strokes per beat (Sync)
    pub roll_per_beat: f64,
    /// strike position parameter: 0 = centre, 0.5 = usual spot, 1 = edge. Last writer wins against the position CC.
    pub position: f64,
    /// beater parameter: index into `Kind::beaters()` (an index past the list = the last beater), MAX_BEATERS = Custom.
    /// Last writer wins against the beater CC.
    pub beater: u8,
    /// the Custom beater's values
    pub custom_hardness: f64,
    pub custom_mass_g: f64,
    pub custom_radius_mm: f64,
    /// the muffle switch (Gran Cassa: a cloth on the head)
    pub muffle: bool,
    /// the snares are on (Snare Drum). Last writer wins against the snares CC.
    pub snares: bool,
    /// how far apart the two hands are (Castanets), 0..1 of `castanets::SPREAD_MAX`. Last writer wins against the spread CC.
    pub spread: f64,
    /// a hand on the instrument, as CC64's value: 0..63 on it, 64..127 off it. Last writer wins against the CC.
    pub mute: u8,
    /// spread of a roll's stroke times and strengths, 0..1
    pub humanize: f64,
    /// the listener's distance also lowers the level (1/d from `early::REF_DIST`); off = only the sound changes
    /// and the loudness stays (as physical-timpani's "lowers level" switch)
    pub distance_level: bool,
    /// how far soft strokes lie below loud ones (`dynamics::share`): 1 = as the instrument has it, 0 = the narrowest
    pub dyn_range: f64,
}
impl Default for SlotSettings {
    fn default() -> Self {
        SlotSettings { channel: 0, base: 24, gain: 1.0, pan: 0.0, part_pan: crate::effects::default_pans(), distance: crate::early::DEFAULT_DISTANCE, roll_mode: RollSpeed::Free, roll_rate: 14.0, roll_per_beat: 4.0, position: 0.5, beater: 0, custom_hardness: 0.5, custom_mass_g: 60.0, custom_radius_mm: 10.0, muffle: false, snares: true, spread: crate::castanets::DEFAULT_SPREAD, mute: 127, humanize: 0.3, distance_level: false, dyn_range: 1.0 }
    }
}

/// Roll controls received on one MIDI channel (every slot on that channel follows them).
#[derive(Clone, Copy, Debug, Default)]
pub struct ChannelState {
    /// roll dynamics CC (0..1). None until the first one arrives on this channel: the roll then keeps the note velocity.
    pub roll_dyn: Option<f64>,
    /// roll speed CC: None = use the slot's own speed setting (CC value 0 or never sent); Some(0..1) = 6..24 strokes/s
    pub roll_speed: Option<f64>,
}

pub const ROLL_MIN_RATE: f64 = 2.0;
pub const ROLL_MAX_RATE: f64 = 40.0;

/// Strokes per second of a roll.
pub fn roll_rate(ss: &SlotSettings, tempo_bpm: f64, level: f64, speed_cc: Option<f64>) -> f64 {
    let r = match speed_cc {
        Some(c) => 6.0 + 18.0 * c.clamp(0.0, 1.0),
        None => match ss.roll_mode {
            RollSpeed::Free => ss.roll_rate,
            RollSpeed::Sync => tempo_bpm.max(1.0) / 60.0 * ss.roll_per_beat,
            RollSpeed::Linked => ss.roll_rate * (0.75 + 0.5 * level.clamp(0.0, 1.0)),
        },
    };
    r.clamp(ROLL_MIN_RATE, ROLL_MAX_RATE)
}

/// Most held sounds a slot has at once (`Kind::held_place`).
pub const HELD: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Roll { key: u8, art: Art, note_vel: f64 }

pub struct Module {
    pub kind: Kind,
    /// index into `Kind::sizes()`
    pub size: u8,
    model: Box<dyn Model>,
    dynamics: Dynamics,
    sr: f64,
    roll: Option<Roll>,
    /// the held sounds (`Kind::extra_held`), each in its place (`Kind::held_place`): its key, articulation, the note's velocity, the strength last told to the model
    /// (`Kind::holds_velocity`: the CC11 the note found, so that only a change of it is told)
    held: [Option<(u8, u8, f64, f64)>; HELD],
    /// the keys that are down (one bit per MIDI key) and play something, for `Kind::hand_waits`
    down: u128,
    /// the key of a stroke still being drawn (`Kind::extra_drawn`)
    drawn: Option<u8>,
    to_next: f64,
    rng: u64,
    /// current strike position (from the parameter or the channel's position CC, whichever moved last)
    pub position: f64,
    last_pos_param: Option<f64>,
    /// current beater selection (0..MAX_BEATERS, MAX_BEATERS = Custom)
    pub beater_sel: u8,
    last_beater_param: Option<u8>,
    last_snares_param: Option<bool>,
    last_spread_param: Option<f64>,
    /// a hand lies on the instrument (from the parameter or the channel's CC64, whichever moved last; docs/SPEC.md §4h)
    pub hand: bool,
    last_mute_param: Option<u8>,
    /// strokes played (tests)
    pub strokes: u64,
    /// velocity of the last stroke (tests)
    pub last_vel: f64,
}

impl Module {
    /// Allocates (builds the model): outside the audio thread.
    pub fn new(kind: Kind, size: u8, sr: f64) -> Self {
        Module { kind, size, model: model::build(kind, size, sr), dynamics: Dynamics::new(kind, size, sr), sr, roll: None, held: [None; HELD], down: 0, drawn: None, to_next: 0.0, position: kind.default_position(), last_pos_param: None, beater_sel: 0, last_beater_param: None, last_snares_param: None, last_spread_param: None, hand: false, last_mute_param: None, rng: 0x9E3779B97F4A7C15, strokes: 0, last_vel: 0.0 }
    }

    pub fn is_rolling(&self) -> bool { self.roll.is_some() }

    fn rand(&mut self) -> f64 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// The beater in use, with the Custom values from `ss`.
    pub fn beater(&self, ss: &SlotSettings) -> Beater {
        let list = self.kind.beaters();
        if self.beater_sel as usize >= MAX_BEATERS {
            Beater { name: "Custom", hardness: ss.custom_hardness.clamp(0.0, 1.0), mass_g: ss.custom_mass_g.max(1.0), radius_mm: ss.custom_radius_mm.max(0.1) }
        } else {
            let b = list[(self.beater_sel as usize).min(list.len() - 1)];
            if b.is_reserved() { list[0] } else { b }
        }
    }

    fn stroke(&mut self, art: Art, vel: f64, in_roll: bool, roll_interval: f64, ss: &SlotSettings) {
        // an articulation this instrument does not have is silent (keymap: "" names)
        if let Art::Extra(i) = art { if self.kind.extra_names()[i as usize % 5].is_empty() { return; } }
        // with the hand on it C and C# are muted
        let art = if art == Art::Hit && self.hand { Art::Muted } else { art };
        let hand = self.hand && matches!(art, Art::Extra(i) if self.kind.extra_takes_hand(i));
        let art = if art == Art::Muted && !self.kind.has_muted() { Art::Hit } else { art };
        let beater = self.beater(ss);
        let (model, parts) = (&self.model, self.kind == Kind::SoundEffects);
        self.dynamics.strike(art, vel, roll_interval > 0.0, &beater, self.beater_sel, |i| if parts { model.part_silent(i) } else { model.is_silent() });
        self.model.strike(Stroke { art, vel, in_roll, roll_interval, position: self.position, beater, muffle: ss.muffle, hand });
        self.strokes += 1;
        self.last_vel = vel;
    }

    /// A held sound begins or changes its strength.
    fn hold(&mut self, h: Hold) {
        let (model, parts) = (&self.model, self.kind == Kind::SoundEffects);
        self.dynamics.hold(h, |i| if parts { model.part_silent(i) } else { model.is_silent() });
        self.model.hold(Some(h));
    }

    fn interval(&mut self, ss: &SlotSettings, tempo: f64, level: f64, ch: &ChannelState) -> f64 {
        let rate = roll_rate(ss, tempo, level, ch.roll_speed);
        self.sr / rate * (1.0 + 0.06 * ss.humanize.clamp(0.0, 1.0) * self.rand())
    }

    /// `offset` = key − base (0..12). `vel` 0..1.
    pub fn note_on(&mut self, key: u8, offset: u8, vel: f64, ss: &SlotSettings, ch: &ChannelState, tempo: f64) {
        let before = self.strokes;
        self.key_down(key, offset, vel, ss, ch, tempo);
        if self.strokes != before { self.down |= 1 << key; } // not a free key
    }
    fn key_down(&mut self, key: u8, offset: u8, vel: f64, ss: &SlotSettings, ch: &ChannelState, tempo: f64) {
        if self.kind.is_tuned() { self.model.pick(offset); self.stroke(Art::Hit, vel, false, 0.0, ss); return; }
        match keymap::key_action(offset) {
            // a white key whose articulation is a roll only (tambourine thumb roll) is silent
            KeyAction::Play { art: Art::Extra(i), roll: false } if !self.kind.extra_has_single(i) => {}
            KeyAction::Play { art, roll: false } => {
                if matches!(art, Art::Extra(i) if self.kind.extra_drawn(i)) { self.drawn = Some(key); }
                self.stroke(art, vel, false, 0.0, ss)
            }
            // a black key with a sound of its own that lasts while it is held
            KeyAction::Play { art: Art::Extra(i), roll: true } if self.kind.extra_held(i).is_some() => {
                let seen = if self.kind.holds_velocity() { ch.roll_dyn.unwrap_or(vel) } else { vel };
                self.held[self.kind.held_place(i)] = Some((key, i, vel, seen));
                self.hold(Hold { art: i, level: vel });
                self.strokes += 1; self.last_vel = vel;
            }
            // a black key whose articulation has no roll (e.g. snare rim only) is silent
            KeyAction::Play { art: Art::Extra(i), roll: true } if !self.kind.extra_has_roll(i) => {}
            // an instrument without rolls (the hammer) leaves C# silent
            KeyAction::Play { art: Art::Hit, roll: true } if !self.kind.has_roll() => {}
            KeyAction::Play { art: Art::Hit, roll: true } if self.kind.roll_held() => {
                let seen = if self.kind.holds_velocity() { ch.roll_dyn.unwrap_or(vel) } else { vel };
                self.held[0] = Some((key, Hold::ROLL, vel, seen));
                self.hold(Hold { art: Hold::ROLL, level: vel });
                self.strokes += 1; self.last_vel = vel;
            }
            KeyAction::Play { art, roll: true } => {
                self.roll = Some(Roll { key, art, note_vel: vel });
                self.to_next = self.interval(ss, tempo, vel, ch);
                self.stroke(art, vel, false, self.to_next / self.sr, ss);
            }
            KeyAction::None => {}
        }
    }

    pub fn note_off(&mut self, key: u8) {
        if self.roll.map_or(false, |r| r.key == key) { self.roll = None; }
        for h in self.held.iter_mut() { if let Some((k, art, ..)) = *h { if k == key { *h = None; self.model.release(art); self.dynamics.release(Some(art)); } } }
        if self.drawn == Some(key) { self.drawn = None; self.model.lift(); }
        let was = self.down; self.down &= !(1 << key);
        if self.kind.hand_waits() && self.hand && was != 0 && self.down == 0 && !self.model.is_silent() { self.model.damp(); }
    }

    /// The mute parameter or the channel's CC64 arrived (0..127). A hand coming to lie on the instrument (63 or below)
    /// stops what sounds; a roll goes on, muted. Where the hand waits for the keys (`Kind::hand_waits`), what a held key plays
    /// rings on until the key is released.
    /// Where it is gradual (`Kind::hand_gradual`) the value below 64 is the pressure.
    pub fn set_mute(&mut self, v: u8) {
        let hand = v < 64;
        if self.kind.hand_gradual() { self.model.press((64.0 - v.min(64) as f64) / 64.0); self.hand = hand; return; }
        if hand && !self.hand && !(self.kind.hand_waits() && self.down != 0) {
            // a held sound (bow, ball) ends: the next change of CC11 must not start it again
            if self.held.iter().any(|h| h.is_some()) { self.held = [None; HELD]; self.model.hold(None); self.dynamics.release(None); }
            if !self.model.is_silent() { self.model.damp(); }
        }
        self.hand = hand;
    }

    /// Called once per block with the slot's parameters: a moved position parameter takes over from the CC.
    pub fn apply_settings(&mut self, ss: &SlotSettings) {
        self.model.set_distance(ss.distance); self.model.set_humanize(ss.humanize); self.dynamics.set_knob(ss.dyn_range);
        if self.last_beater_param != Some(ss.beater) {
            let sel = ss.beater.min(MAX_BEATERS as u8);
            if !self.is_reserved(sel) { self.beater_sel = sel; }
            self.last_beater_param = Some(ss.beater);
        }
        if self.last_snares_param != Some(ss.snares) { self.set_snares(ss.snares); self.last_snares_param = Some(ss.snares); }
        if self.last_spread_param != Some(ss.spread) { self.set_spread(ss.spread); self.last_spread_param = Some(ss.spread); }
        if self.last_mute_param != Some(ss.mute) { self.set_mute(ss.mute); self.last_mute_param = Some(ss.mute); }
        if self.last_pos_param != Some(ss.position) { self.position = ss.position.clamp(0.0, 1.0); self.last_pos_param = Some(ss.position); }
    }
    /// The channel's beater CC arrived (0..1): the range is split evenly among the instrument's beaters (not Custom).
    /// A reserved place (a beater to come) is ignored: the beater in use stays.
    pub fn set_beater_cc(&mut self, v: f64) {
        let n = self.kind.beaters().len();
        let sel = ((v.clamp(0.0, 1.0) * n as f64) as usize).min(n - 1) as u8;
        if !self.is_reserved(sel) { self.beater_sel = sel; }
    }
    /// Whether a beater selection points at a reserved place (an index past the list means the last beater).
    fn is_reserved(&self, sel: u8) -> bool {
        let list = self.kind.beaters();
        (sel as usize) < MAX_BEATERS && list[(sel as usize).min(list.len() - 1)].is_reserved()
    }
    /// The snares go on or off (parameter, or the channel's CC). Other instruments ignore it.
    pub fn set_snares(&mut self, on: bool) { self.model.set_snares(on); }
    /// How far apart the two hands are (parameter, or the channel's CC). Other instruments ignore it.
    pub fn set_spread(&mut self, x: f64) { self.model.set_spread(x); }
    /// The channel's position CC arrived (0..1).
    pub fn set_position(&mut self, p: f64) { self.position = p.clamp(0.0, 1.0); }

    pub fn reset(&mut self) { self.roll = None; self.held = [None; HELD]; self.down = 0; self.drawn = None; self.model.silence(); self.dynamics.reset(); }

    /// Nothing sounds and no roll is running: `tick` would return 0 and change nothing.
    pub fn is_silent(&self) -> bool { self.roll.is_none() && self.held.iter().all(|h| h.is_none()) && self.model.is_silent() }

    /// `Model::mixtures` of the sample that `tick` just gave.
    pub fn mixtures(&self) -> [f64; crate::model::MIXTURES] { let g = self.dynamics.gain(0); self.model.mixtures().map(|x| x * g) }

    /// `Model::part`, `Model::part_silent` and `Model::part_mixtures`.
    pub fn part(&self, i: usize) -> f64 { self.model.part(i) * self.dynamics.gain(i) }
    pub fn part_silent(&self, i: usize) -> bool { self.model.part_silent(i) }
    pub fn part_mixtures(&self, i: usize) -> [f64; crate::model::MIXTURES] { let g = self.dynamics.gain(i); self.model.part_mixtures(i).map(|x| x * g) }

    /// One sample (mono, before gain and pan).
    pub fn tick(&mut self, ss: &SlotSettings, ch: &ChannelState, tempo: f64) -> f64 {
        if let Some(r) = self.roll {
            self.to_next -= 1.0;
            if self.to_next <= 0.0 {
                // 2nd stroke onwards: the channel's roll dynamics CC as the stroke velocity, or the note velocity if none
                let v = ch.roll_dyn.unwrap_or(r.note_vel);
                let v = (v * (1.0 + 0.04 * ss.humanize.clamp(0.0, 1.0) * self.rand())).clamp(0.0, 1.0);
                let next = self.interval(ss, tempo, v, ch);
                self.stroke(r.art, v, true, next / self.sr, ss);
                self.to_next += next;
            }
        }
        // the channel's roll dynamics CC is also the strength of the held sounds
        if let Some(v) = ch.roll_dyn {
            for k in 0..HELD { if let Some(h) = &mut self.held[k] { if v != h.3 { h.3 = v; let art = h.1; self.hold(Hold { art, level: v }); } } }
        }
        let y = self.model.tick();
        if self.kind == Kind::SoundEffects { return (0..crate::effects::PARTS).map(|i| { let y = self.model.part(i); y * self.dynamics.tick(i, y) }).sum(); }
        y * self.dynamics.tick(0, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates() {
        let mut ss = SlotSettings::default();
        ss.roll_rate = 12.0;
        assert_eq!(roll_rate(&ss, 120.0, 0.5, None), 12.0);
        ss.roll_mode = RollSpeed::Sync; ss.roll_per_beat = 8.0;
        assert_eq!(roll_rate(&ss, 120.0, 0.5, None), 16.0); // 2 beats/s × 8
        ss.roll_mode = RollSpeed::Linked;
        assert!(roll_rate(&ss, 120.0, 1.0, None) > roll_rate(&ss, 120.0, 0.0, None));
        assert_eq!(roll_rate(&ss, 120.0, 0.5, Some(1.0)), 24.0); // the speed CC wins
    }
}
