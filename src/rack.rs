//! The rack: up to `MAX_SLOTS` instrument slots in one plugin. Every note goes to each slot whose MIDI channel matches
//! and whose octave (base note .. base + 11) holds the key; CCs are kept per channel. Output: one stereo pair.
//! Built (allocates) in `new`; `process` never allocates.

use crate::keymap;
use crate::kind::Kind;

/// What a slot holds: an instrument and its size (index into `Kind::sizes()`), or nothing. Changing it rebuilds.
pub type SlotConfig = Option<(Kind, u8)>;
use crate::module::{ChannelState, Module, SlotSettings};
use crate::early::{self, Early};
use crate::model::MIXTURES;

pub const MAX_SLOTS: usize = 12;
const MAX_EVENTS: usize = 2048;

#[derive(Clone, Copy, Debug)]
pub enum Msg {
    NoteOn { key: u8, vel: f32 }, // vel 0..1
    NoteOff { key: u8 },
    Cc { cc: u8, value: f32 },    // value 0..1
}

#[derive(Clone, Copy, Debug)]
pub struct Event { pub t: u32, pub ch: u8, pub msg: Msg }
impl Event {
    /// order within one timestamp: CC, note-off, note-on
    fn prio(&self) -> u8 { match self.msg { Msg::Cc { .. } => 0, Msg::NoteOff { .. } => 1, Msg::NoteOn { .. } => 2 } }
}

// The CC numbers are fixed (owner 2026-12-23). Values are kept per MIDI channel (docs/SPEC.md §4–§4h).
/// strength of a held roll's strokes
pub const CC_ROLL_DYN: u8 = 11;
/// roll speed: 0 = the slot's setting, 1..127 slow to fast
pub const CC_ROLL_SPEED: u8 = 19;
/// strike position: 0 = centre, 64 = usual spot, 127 = edge (Snare Drum: Auto)
pub const CC_POSITION: u8 = 20;
/// beater: 0..127 split evenly among the instrument's beaters
pub const CC_BEATER: u8 = 21;
/// snares (Snare Drum): 0..63 off, 64..127 on
pub const CC_SNARES: u8 = 22;
/// Castanets: how far apart the two hands are, 0 = together .. 127 = `castanets::SPREAD_MAX`
pub const CC_SPREAD: u8 = 23;
/// as physical-timpani's: 0..63 a hand on the instrument, 64..127 off it (for the Piatti a sustain pedal: `Kind::hand_waits`)
pub const CC_DAMP: u8 = 64;

/// Values for the whole rack, read once per block.
#[derive(Clone, Copy, Debug)]
pub struct RackSettings {
    pub tempo_bpm: f64,
    /// the master level (linear)
    pub out_gain: f64,
    /// The Snare Drum's reflections also carry the part the surfaces scatter (src/early.rs; owner 2026-12-22: a little
    /// more distance). Other instruments keep the mirror part only.
    pub snare_scatter: bool,
}
impl Default for RackSettings {
    fn default() -> Self { RackSettings { tempo_bpm: 120.0, out_gain: 1.0, snare_scatter: true } }
}

/// One of the Sound Effects on its way to the listener: it has its own place on the stage, so its own reflections.
struct Voice {
    /// one line, or one per mixture where the instrument is large (`Kind::is_wide`)
    early: Early,
    wide: bool,
    /// the air's state for the direct sound and for the mixtures
    air: [(f64, f64); 1 + MIXTURES],
    tail: u32,
    /// direct sound left and right, reflections
    gains: (f64, f64),
    refl: f64,
}
impl Voice {
    fn new(kind: Kind, sr: f64) -> Self {
        let wide = kind.is_wide();
        Voice { early: if wide { Early::parted(MIXTURES, sr) } else { Early::new(1, sr) }, wide, air: [(0.0, 0.0); 1 + MIXTURES], tail: 0, gains: (0.0, 0.0), refl: 0.0 }
    }
    fn lines(&self) -> usize { if self.wide { MIXTURES } else { 1 } }
    fn reset(&mut self) { self.early.reset(); self.air = [(0.0, 0.0); 1 + MIXTURES]; self.tail = 0; }
}

pub struct Rack {
    pub slots: Vec<Option<Module>>,
    chans: [ChannelState; 16],
    events: Vec<Event>,
    early: Early,
    /// the reflections of a large instrument (`Kind::is_wide`) instead of `early`'s, and the air's state for its mixtures
    wide: Vec<Option<(Early, [(f64, f64); MIXTURES])>>,
    /// the Sound Effects' parts, in the slots that hold them
    voices: Vec<Option<Vec<Voice>>>,
    /// air absorption per slot: first-order low-pass (b0, b1, a1) and its state (x[n−1], y[n−1])
    air: [(f64, f64, f64, f64, f64); MAX_SLOTS],
    /// per slot: samples of silence still to run until its reflections have died away (`Early::drain`); 0 = the lines
    /// are empty and a silent slot is skipped
    tail: [u32; MAX_SLOTS],
    sr: f64,
}

/// Constant-power pan, 1 at the centre on both sides.
fn pan_gains(p: f64) -> (f64, f64) {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
    (a.cos() * std::f64::consts::SQRT_2, a.sin() * std::f64::consts::SQRT_2)
}

impl Rack {
    /// `config[k]` = the instrument and size in slot k (None = empty). Allocates.
    pub fn new(config: &[SlotConfig; MAX_SLOTS], sr: f64) -> Self {
        Rack { slots: config.iter().map(|c| c.map(|(k, s)| Module::new(k, s, sr))).collect(), chans: [ChannelState::default(); 16], events: Vec::with_capacity(MAX_EVENTS), early: Early::new(MAX_SLOTS, sr), wide: config.iter().map(|c| c.filter(|c| c.0.is_wide()).map(|_| (Early::parted(MIXTURES, sr), [(0.0, 0.0); MIXTURES]))).collect(), voices: config.iter().map(|c| c.filter(|c| c.0 == Kind::SoundEffects).map(|_| crate::effects::KINDS.iter().map(|&k| Voice::new(k, sr)).collect())).collect(), air: [(1.0, 0.0, 0.0, 0.0, 0.0); MAX_SLOTS], tail: [0; MAX_SLOTS], sr }
    }

    pub fn config(&self) -> [SlotConfig; MAX_SLOTS] {
        let mut out = [None; MAX_SLOTS];
        for (o, s) in out.iter_mut().zip(&self.slots) { *o = s.as_ref().map(|m| (m.kind, m.size)); }
        out
    }

    pub fn channel_state(&self, ch: u8) -> ChannelState { self.chans[(ch & 15) as usize] }

    pub fn push_event(&mut self, e: Event) { if self.events.len() < MAX_EVENTS { self.events.push(e); } }

    pub fn reset(&mut self) {
        self.events.clear();
        for m in self.slots.iter_mut().flatten() { m.reset(); }
        self.early.reset();
        for w in self.wide.iter_mut().flatten() { w.0.reset(); w.1 = [(0.0, 0.0); MIXTURES]; }
        for v in self.voices.iter_mut().flatten().flatten() { v.reset(); }
        for a in self.air.iter_mut() { a.3 = 0.0; a.4 = 0.0; }
        self.tail = [0; MAX_SLOTS];
    }

    /// No slot sounds and no reflection is on its way: the output stays 0 until the next event.
    pub fn is_idle(&self) -> bool {
        self.slots.iter().zip(&self.tail).all(|(m, &t)| m.as_ref().map_or(true, |m| t == 0 && m.is_silent()))
    }

    fn handle(&mut self, e: Event, rs: &RackSettings, ss: &[SlotSettings; MAX_SLOTS]) {
        let ci = (e.ch & 15) as usize;
        match e.msg {
            Msg::Cc { cc, value } => {
                let v = value.clamp(0.0, 1.0) as f64;
                if cc == CC_ROLL_DYN { self.chans[ci].roll_dyn = Some(v); }
                if cc == CC_ROLL_SPEED {
                    let n = (v * 127.0).round();
                    self.chans[ci].roll_speed = if n < 0.5 { None } else { Some((n - 1.0) / 126.0) };
                }
                if cc == CC_POSITION {
                    for (m, s) in self.slots.iter_mut().zip(ss) {
                        if let Some(m) = m { if s.channel as usize == ci { m.set_position(v); } }
                    }
                }
                if cc == CC_BEATER {
                    for (m, s) in self.slots.iter_mut().zip(ss) {
                        if let Some(m) = m { if s.channel as usize == ci { m.set_beater_cc(v); } }
                    }
                }
                if cc == CC_SNARES {
                    for (m, s) in self.slots.iter_mut().zip(ss) {
                        if let Some(m) = m { if s.channel as usize == ci { m.set_snares(v >= 0.5); } }
                    }
                }
                if cc == CC_SPREAD {
                    for (m, s) in self.slots.iter_mut().zip(ss) {
                        if let Some(m) = m { if s.channel as usize == ci { m.set_spread(v); } }
                    }
                }
                if cc == CC_DAMP {
                    for (m, s) in self.slots.iter_mut().zip(ss) {
                        if let Some(m) = m { if s.channel as usize == ci { m.set_mute((v * 127.0).round() as u8); } }
                    }
                }
            }
            Msg::NoteOn { key, vel } => {
                let chs = self.chans[ci];
                for (m, s) in self.slots.iter_mut().zip(ss) {
                    let Some(m) = m else { continue };
                    if s.channel as usize != ci { continue; }
                    if let Some(off) = keymap::offset(key, s.base) { m.note_on(key, off, vel.clamp(0.0, 1.0) as f64, s, &chs, rs.tempo_bpm); }
                }
            }
            Msg::NoteOff { key } => {
                for (m, s) in self.slots.iter_mut().zip(ss) {
                    let Some(m) = m else { continue };
                    if s.channel as usize == ci && keymap::offset(key, s.base).is_some() { m.note_off(key); }
                }
            }
        }
    }

    /// Render one block. `out_l` and `out_r` must have equal length.
    pub fn process(&mut self, rs: &RackSettings, ss: &[SlotSettings; MAX_SLOTS], out_l: &mut [f32], out_r: &mut [f32]) {
        for (m, s) in self.slots.iter_mut().zip(ss) { if let Some(m) = m { m.apply_settings(s); } }
        if self.events.is_empty() && self.is_idle() {
            out_l.fill(0.0); out_r.fill(0.0);
            self.early.skip(out_l.len());
            for w in self.wide.iter_mut().flatten() { w.0.skip(out_l.len()); }
            for v in self.voices.iter_mut().flatten().flatten() { v.early.skip(out_l.len()); }
            return;
        }
        let drain = self.early.drain();
        let mut ev = std::mem::take(&mut self.events);
        ev.sort_unstable_by_key(|e| (e.t, e.prio()));
        let mut gains = [(0.0, 0.0); MAX_SLOTS];
        let mut refl = [0.0; MAX_SLOTS];
        for (j, s) in ss.iter().enumerate() {
            if self.slots[j].is_none() { continue; }
            // as physical-timpani's Distance: below early::CLOSE_D the close microphone (the sound as fitted at
            // REF_DIST, no room); else the stage's reflections at that distance, and the sound, the air and the
            // 1/d level from REF_DIST on
            let raw = s.distance.clamp(0.0, 10.0);
            let close = raw < early::CLOSE_D;
            let dist = raw.max(early::REF_DIST);
            let pan = s.pan.clamp(-1.0, 1.0);
            let is_snare = self.slots[j].as_ref().map_or(false, |m| m.kind == crate::kind::Kind::Snare);
            self.early.set_scatter(j, rs.snare_scatter && is_snare);
            self.early.update(j, raw.max(early::CLOSE_D), pan);
            if let Some(w) = &mut self.wide[j] { for q in 0..MIXTURES { w.0.update(q, raw.max(early::CLOSE_D), pan); } }
            let r = if close { 0.0 } else { 1.0 };
            // without the 1/d level, direct + reflections together keep the energy the direct sound alone had (on
            // average over frequency), as physical-timpani
            let level = |energy: f64| if s.distance_level { early::REF_DIST / dist } else { (1.0 / (1.0 + r * energy)).sqrt() };
            let (b0, b1, a1) = early::air_lowpass(dist, self.sr);
            self.air[j].0 = b0; self.air[j].1 = b1; self.air[j].2 = a1;
            let (l, rr) = pan_gains(early::direct_pan(pan, if close { 0.0 } else { raw }));
            let balance = self.slots[j].as_ref().map_or(1.0, |m| 10f64.powf(m.kind.balance_db() / 20.0));
            let g = s.gain * balance * rs.out_gain * level(self.early.energy(j));
            gains[j] = (l * g, rr * g);
            refl[j] = g * r;
            if let Some(voices) = &mut self.voices[j] { for (v, pan) in voices.iter_mut().zip(s.part_pan) {
                let pan = pan.clamp(-1.0, 1.0);
                let lines = v.lines();
                for q in 0..lines { v.early.update(q, raw.max(early::CLOSE_D), pan); }
                let (l, rr) = pan_gains(early::direct_pan(pan, if close { 0.0 } else { raw }));
                let g = s.gain * rs.out_gain * level((0..lines).map(|q| v.early.energy(q)).sum());
                v.gains = (l * g, rr * g); v.refl = g * r;
            } }
        }
        let mut k = 0;
        // in pieces of at most early::BLOCK samples that begin at an event
        let n = out_l.len();
        let mut i = 0;
        while i < n {
            while k < ev.len() && ev[k].t as usize <= i { let e = ev[k]; self.handle(e, rs, ss); k += 1; }
            let end = n.min(i + early::BLOCK).min(ev.get(k).map_or(n, |e| e.t as usize));
            let len = end - i;
            let (mut l, mut r) = ([0.0f64; early::BLOCK], [0.0f64; early::BLOCK]);
            let (mut y, mut el, mut er) = ([0.0f64; early::BLOCK], [0.0f32; early::BLOCK], [0.0f32; early::BLOCK]);
            for (j, m) in self.slots.iter_mut().enumerate() {
                let Some(m) = m else { continue };
                let s = &ss[j];
                let ch = &self.chans[(s.channel & 15) as usize];
                if let Some(voices) = &mut self.voices[j] {
                    let mut dry = [[0.0f64; early::BLOCK]; crate::effects::PARTS];
                    let mut mixed = [[[0.0f64; early::BLOCK]; MIXTURES]; crate::effects::PARTS];
                    let mut sounds = [false; crate::effects::PARTS];
                    for q in 0..len {
                        if m.is_silent() { break; }
                        for (i, s) in sounds.iter_mut().enumerate() { *s |= !m.part_silent(i); }
                        m.tick(s, ch, rs.tempo_bpm);
                        for (i, v) in voices.iter().enumerate() {
                            if !sounds[i] { continue; }
                            dry[i][q] = m.part(i);
                            if v.wide { for (out, x) in mixed[i].iter_mut().zip(m.part_mixtures(i)) { out[q] = x; } }
                        }
                    }
                    let (b0, b1, a1) = (self.air[j].0, self.air[j].1, self.air[j].2);
                    self.tail[j] = 0;
                    for (i, v) in voices.iter_mut().enumerate() {
                        // as below: a silent part runs on until its reflections have died away
                        if sounds[i] { v.tail = drain; } else if v.tail == 0 { continue; } else {
                            v.tail = v.tail.saturating_sub(len as u32);
                            if v.tail == 0 && v.refl == 0.0 { for q in 0..v.lines() { v.early.clear(q); } }
                        }
                        self.tail[j] = self.tail[j].max(v.tail);
                        let air = |x: &mut [f64], z: &mut (f64, f64)| for x in x { let y = b0 * *x + b1 * z.0 - a1 * z.1; *z = (*x, y); *x = y; };
                        air(&mut dry[i][..len], &mut v.air[0]);
                        for q in 0..len { l[q] += dry[i][q] * v.gains.0; r[q] += dry[i][q] * v.gains.1; }
                        if v.wide { for (x, z) in mixed[i].iter_mut().zip(&mut v.air[1..]) { air(&mut x[..len], z); } }
                        if v.refl == 0.0 { continue; }
                        for k in 0..v.lines() {
                            v.early.block(k, if v.wide { &mixed[i][k][..len] } else { &dry[i][..len] }, &mut el, &mut er);
                            for q in 0..len { l[q] += el[q] as f64 * v.refl; r[q] += er[q] as f64 * v.refl; }
                        }
                    }
                    continue;
                }
                let mut run = 0;
                let mut mixed = [[0.0f64; early::BLOCK]; MIXTURES];
                while run < len {
                    // a slot that sounds feeds its reflections; a silent one runs on until they have died away, then is skipped
                    if !m.is_silent() { self.tail[j] = drain; } else if self.tail[j] == 0 { break; } else {
                        self.tail[j] -= 1;
                        // the close microphone does not feed the lines: whatever an earlier distance left there goes now
                        if self.tail[j] == 0 && refl[j] == 0.0 {
                            self.early.clear(j);
                            if let Some(w) = &mut self.wide[j] { for q in 0..MIXTURES { w.0.clear(q); } }
                        }
                    }
                    let y0 = m.tick(s, ch, rs.tempo_bpm);
                    // air absorption over the distance (the direct sound and the reflections alike)
                    let ap = &mut self.air[j];
                    let v = ap.0 * y0 + ap.1 * ap.3 - ap.2 * ap.4;
                    ap.3 = y0; ap.4 = v;
                    y[run] = v;
                    if let Some(w) = &mut self.wide[j] {
                        for ((x, z), out) in m.mixtures().into_iter().zip(&mut w.1).zip(&mut mixed) {
                            let v = ap.0 * x + ap.1 * z.0 - ap.2 * z.1;
                            *z = (x, v); out[run] = v;
                        }
                    }
                    run += 1;
                }
                if run == 0 { continue; }
                for q in 0..run { l[q] += y[q] * gains[j].0; r[q] += y[q] * gains[j].1; }
                if let (Some(w), true) = (&mut self.wide[j], refl[j] != 0.0) {
                    for (q, x) in mixed.iter().enumerate() {
                        w.0.block(q, &x[..run], &mut el, &mut er);
                        for q in 0..run { l[q] += el[q] as f64 * refl[j]; r[q] += er[q] as f64 * refl[j]; }
                    }
                } else if refl[j] != 0.0 {
                    self.early.block(j, &y[..run], &mut el, &mut er);
                    for q in 0..run { l[q] += el[q] as f64 * refl[j]; r[q] += er[q] as f64 * refl[j]; }
                }
            }
            self.early.skip(len);
            for w in self.wide.iter_mut().flatten() { w.0.skip(len); }
            for v in self.voices.iter_mut().flatten().flatten() { v.early.skip(len); }
            for q in 0..len { out_l[i + q] = l[q] as f32; out_r[i + q] = r[q] as f32; }
            i = end;
        }
        while k < ev.len() { let e = ev[k]; self.handle(e, rs, ss); k += 1; } // events past the block end
        ev.clear();
        self.events = ev;
    }
}

/// The default slots: the first twelve instruments in order at their usual sizes, each on its own MIDI channel (1–12),
/// all on the octave C1–B1.
pub fn default_config() -> [SlotConfig; MAX_SLOTS] {
    let mut k = [None; MAX_SLOTS];
    for (i, kind) in crate::kind::ALL.iter().take(MAX_SLOTS).enumerate() { k[i] = Some((*kind, kind.default_size())); }
    k
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::RollSpeed;

    const SR: f64 = 48000.0;

    fn setup() -> (Rack, RackSettings, [SlotSettings; MAX_SLOTS]) {
        let (rs, ss) = settings();
        (Rack::new(&default_config(), SR), rs, ss)
    }
    fn settings() -> (RackSettings, [SlotSettings; MAX_SLOTS]) {
        let mut ss = [SlotSettings::default(); MAX_SLOTS];
        for (i, s) in ss.iter_mut().enumerate() { s.channel = i as u8; s.base = 24; s.humanize = 0.0; }
        (RackSettings::default(), ss)
    }
    fn run(rack: &mut Rack, rs: &RackSettings, ss: &[SlotSettings; MAX_SLOTS], n: usize) -> f64 {
        let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
        rack.process(rs, ss, &mut l, &mut r);
        l.iter().chain(&r).map(|x| x.abs() as f64).fold(0.0, f64::max)
    }
    fn strokes(rack: &Rack, slot: usize) -> u64 { rack.slots[slot].as_ref().unwrap().strokes }

    #[test]
    fn channel_routing() {
        let (mut rack, rs, ss) = setup();
        // C1 on channel 2 (index 1) = Snare only
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::NoteOn { key: 24, vel: 0.8 } });
        let peak = run(&mut rack, &rs, &ss, 4800);
        assert!(peak > 1e-3, "no sound");
        for s in 0..10 { assert_eq!(strokes(&rack, s), if s == 1 { 1 } else { 0 }, "slot {s}"); }
    }

    #[test]
    fn one_channel_with_base_notes() {
        let (mut rack, rs, mut ss) = setup();
        for (i, s) in ss.iter_mut().enumerate() { s.channel = 0; s.base = 12 * i as u8; }
        rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 36, vel: 0.8 } }); // slot 3's C
        run(&mut rack, &rs, &ss, 64);
        for s in 0..10 { assert_eq!(strokes(&rack, s), if s == 3 { 1 } else { 0 }, "slot {s}"); }
    }

    #[test]
    fn roll_runs_while_held_and_follows_cc() {
        let (mut rack, rs, mut ss) = setup();
        ss[0].roll_rate = 10.0; ss[0].roll_mode = RollSpeed::Free;
        rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 25, vel: 0.5 } }); // C#1 = roll
        run(&mut rack, &rs, &ss, SR as usize); // 1 s at 10/s
        let n = strokes(&rack, 0);
        assert!((10..=11).contains(&n), "strokes {n}");
        assert!((rack.slots[0].as_ref().unwrap().last_vel - 0.5).abs() < 1e-9, "no CC yet: note velocity");
        rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: 11, value: 0.9 } });
        run(&mut rack, &rs, &ss, (SR / 5.0) as usize);
        assert!((rack.slots[0].as_ref().unwrap().last_vel - 0.9).abs() < 1e-6, "CC11 sets the roll strokes");
        // CC11 on another channel does not touch slot 0
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::Cc { cc: 11, value: 0.1 } });
        run(&mut rack, &rs, &ss, (SR / 5.0) as usize);
        assert!((rack.slots[0].as_ref().unwrap().last_vel - 0.9).abs() < 1e-6);
        rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 25 } });
        run(&mut rack, &rs, &ss, 64);
        let n = strokes(&rack, 0);
        run(&mut rack, &rs, &ss, SR as usize);
        assert_eq!(strokes(&rack, 0), n, "roll stops at note-off");
    }

    #[test]
    fn damp_stops_sound() {
        let (mut rack, rs, ss) = setup();
        rack.push_event(Event { t: 0, ch: 6, msg: Msg::NoteOn { key: 24, vel: 1.0 } }); // tamtam
        let p0 = run(&mut rack, &rs, &ss, 4800);
        rack.push_event(Event { t: 0, ch: 6, msg: Msg::Cc { cc: 64, value: 0.0 } }); // a hand on it
        // a hand at one place stops a heavy tam-tam only little by little (docs/TAMTAM.md §5)
        run(&mut rack, &rs, &ss, (SR * 5.0) as usize);
        let p1 = run(&mut rack, &rs, &ss, 4800);
        assert!(p1 < p0 * 0.03, "damped {p1} vs {p0}");
    }

    /// F, G, A and B each strike once, without rolls (the snare rolls on C# only)
    #[test]
    fn snare_keys() {
        for (key, n, rolls) in [(25u8, 1, true), (29, 1, false), (30, 0, false), (31, 1, false), (32, 0, false), (33, 1, false), (34, 0, false), (35, 1, false)] {
            let (mut rack, rs, ss) = setup();
            rack.push_event(Event { t: 0, ch: 1, msg: Msg::NoteOn { key, vel: 0.8 } });
            let p = run(&mut rack, &rs, &ss, 1200);
            assert_eq!((p > 0.0, strokes(&rack, 1), rack.slots[1].as_ref().unwrap().is_rolling()), (n > 0, n, rolls), "key {key}");
        }
        // the Tomtom's rimshot has none either; its shell keeps its own
        for (key, rolls) in [(30u8, false), (32, true)] {
            let (mut rack, rs, ss) = setup();
            note(&mut rack, 0, 2, key);
            assert_eq!((run(&mut rack, &rs, &ss, 1200) > 0.0, rack.slots[2].as_ref().unwrap().is_rolling()), (rolls, rolls), "tomtom key {key}");
        }
    }

    /// E is free in every instrument, D and D# in all but the Suspended Cymbal
    #[test]
    fn free_keys_are_silent() {
        let (mut rack, rs, ss) = setup();
        for i in 0..MAX_SLOTS { for key in [26u8, 27, 28] {
            if crate::kind::ALL[i] == crate::kind::Kind::SuspCymbal && key != 28 { continue; }
            rack.push_event(Event { t: 0, ch: i as u8, msg: Msg::NoteOn { key, vel: 1.0 } });
            assert_eq!(run(&mut rack, &rs, &ss, 2400), 0.0, "slot {i} key {key}");
            assert!(!rack.slots[i].as_ref().unwrap().is_rolling());
        } }
    }

    /// The Suspended Cymbal's superball (G#) and bow (A#): they sound while the key is held, follow CC11 and then ring out.
    #[test]
    fn held_keys_of_the_cymbal() {
        for key in [32u8, 34] {
            let (mut rack, rs, ss) = setup();
            rack.push_event(Event { t: 0, ch: 4, msg: Msg::NoteOn { key, vel: 0.6 } });
            run(&mut rack, &rs, &ss, 192000);
            let on = run(&mut rack, &rs, &ss, 9600);
            assert!(on > 1e-4, "key {key}: {on}");
            assert!(!rack.slots[4].as_ref().unwrap().is_rolling());
            cc(&mut rack, 4, 11, 5);
            run(&mut rack, &rs, &ss, 192000); // the metal rings on under the softer ball
            let soft = run(&mut rack, &rs, &ss, 9600);
            assert!(soft < 0.7 * on, "key {key}: CC11 {on} -> {soft}");
            rack.push_event(Event { t: 0, ch: 4, msg: Msg::NoteOff { key } });
            run(&mut rack, &rs, &ss, 48000 * 6);
            assert!(run(&mut rack, &rs, &ss, 9600) < 0.3 * soft, "key {key} goes on");
            // a hand on it ends the sound, and CC11 does not bring it back while the key is still down
            rack.push_event(Event { t: 0, ch: 4, msg: Msg::NoteOn { key, vel: 0.6 } });
            run(&mut rack, &rs, &ss, 48000);
            cc(&mut rack, 4, 64, 0); cc(&mut rack, 4, 11, 100);
            run(&mut rack, &rs, &ss, 48000 * 3);
            assert!(run(&mut rack, &rs, &ss, 9600) < 1e-4, "key {key} under the hand");
        }
    }

    /// CC64 is a sustain pedal for the Piatti. Up: what a key plays is the usual sound until the key is released, then the plates go to the
    /// chest; down: it rings on.
    #[test]
    fn piatti_cc64_is_a_sustain_pedal() {
        const CH: u8 = 5;
        let rms = |x: &[f32]| (x.iter().map(|v| (v * v) as f64).sum::<f64>() / x.len() as f64).sqrt();
        let off = |r: &mut Rack, t: u32, key: u8| r.push_event(Event { t, ch: CH, msg: Msg::NoteOff { key } });
        for key in [24u8, 25, 31] {
            let free = take(CH, 72000, &|r, _| { note(r, 0, CH, key); off(r, 28800, key) });
            let hand = take(CH, 72000, &|r, _| { cc(r, CH, 64, 0); note(r, 0, CH, key); off(r, 28800, key) });
            assert_eq!(free[..28800], hand[..28800], "key {key}: held");
            let (a, b) = (rms(&free[52800..]), rms(&hand[52800..]));
            assert!(a > 1e-5 && b < 0.03 * a, "key {key}: half a second after its release {a} {b}");
        }
        // 0..63 is up, 64..127 down; with no CC64 at all the slot's parameter counts, and the Piatti's starts as a pedal that is up
        let play = |r: &mut Rack| { note(r, 0, CH, 24); off(r, 14400, 24) };
        let (up, down) = (take(CH, 48000, &|r, _| { cc(r, CH, 64, 0); play(r) }), take(CH, 48000, &|r, _| { cc(r, CH, 64, 127); play(r) }));
        assert!(rms(&up[38400..]) < 0.03 * rms(&down[38400..]));
        assert_eq!(up, take(CH, 48000, &|r, _| { cc(r, CH, 64, 63); play(r) }));
        assert_eq!(down, take(CH, 48000, &|r, _| { cc(r, CH, 64, 64); play(r) }));
        assert_eq!(up, take(CH, 48000, &|r, ss| { ss[CH as usize].mute = crate::kind::Kind::Piatti.default_mute(); play(r) }), "no CC64 yet");
        // a very short note is still a whole crash, and then stops
        let short = take(CH, 48000, &|r, _| { cc(r, CH, 64, 0); note(r, 0, CH, 24); off(r, 480, 24) });
        let free = take(CH, 48000, &|r, _| note(r, 0, CH, 24));
        assert_eq!(short[..4800], free[..4800]);
        assert!(rms(&short[33600..]) < 0.03 * rms(&free[33600..]));
        // the pedal goes up while a key is held: the sound waits for the key; with no key down: it stops at once
        let late = take(CH, 72000, &|r, _| { note(r, 0, CH, 24); r.push_event(Event { t: 14400, ch: CH, msg: Msg::Cc { cc: 64, value: 0.0 } }); off(r, 28800, 24) });
        let free = take(CH, 72000, &|r, _| { note(r, 0, CH, 24); off(r, 4800, 24) });
        let now = take(CH, 72000, &|r, _| { note(r, 0, CH, 24); off(r, 4800, 24); r.push_event(Event { t: 14400, ch: CH, msg: Msg::Cc { cc: 64, value: 0.0 } }) });
        assert_eq!(late[..28800], free[..28800]);
        assert!(rms(&late[52800..]) < 0.03 * rms(&free[52800..]) && rms(&now[38400..52800]) < 0.03 * rms(&free[38400..52800]));
        // one of two keys released: the other still holds the sound
        let two = take(CH, 48000, &|r, _| { cc(r, CH, 64, 0); note(r, 0, CH, 24); note(r, 24000, CH, 31); off(r, 26400, 24) });
        assert!(rms(&two[43200..]) > 0.3 * rms(&take(CH, 48000, &|r, _| { note(r, 0, CH, 24); note(r, 24000, CH, 31) })[43200..]));
    }
    /// The Piatti's roll (C#) is one held sound: it follows CC11, a crash in between is followed by the roll again, and it ends with its key.
    #[test]
    fn piatti_roll_is_held() {
        let (mut rack, rs, ss) = setup();
        note(&mut rack, 0, 5, 25);
        run(&mut rack, &rs, &ss, 96000); let on = run(&mut rack, &rs, &ss, 48000);
        assert!(on > 1e-4 && !rack.slots[5].as_ref().unwrap().is_rolling());
        cc(&mut rack, 5, 11, 10); run(&mut rack, &rs, &ss, 144000); let soft = run(&mut rack, &rs, &ss, 48000);
        assert!(soft < 0.7 * on, "CC11: {on} -> {soft}");
        cc(&mut rack, 5, 11, 100); note(&mut rack, 0, 5, 24); cc(&mut rack, 5, 11, 101);
        let crash = run(&mut rack, &rs, &ss, 24000); assert!(crash > 2.0 * on, "a crash inside the roll: {crash} {on}");
        run(&mut rack, &rs, &ss, 48000 * 7); let again = run(&mut rack, &rs, &ss, 48000);
        assert!(again > 0.4 * on, "the roll after the crash: {on} -> {again}");
        rack.push_event(Event { t: 0, ch: 5, msg: Msg::NoteOff { key: 25 } });
        run(&mut rack, &rs, &ss, 48000 * 6); assert!(run(&mut rack, &rs, &ss, 9600) < 0.1 * again);
        // and everything comes to rest
        for _ in 0..60 { run(&mut rack, &rs, &ss, 48000); if rack.is_idle() { break; } }
        assert!(rack.is_idle());
    }
    /// Strong crashes in quick succession add up to a steady level (at 20 a second about four times the peak of one) and no further.
    #[test]
    fn piatti_quick_crashes_do_not_run_away() {
        let peak = |x: &[f32]| x.iter().fold(0f32, |a, v| a.max(v.abs()));
        let hit = |r: &mut Rack, t: u32| r.push_event(Event { t, ch: 5, msg: Msg::NoteOn { key: 24, vel: 1.0 } });
        let one = peak(&take(5, 24000, &|r, _| hit(r, 0)));
        for every in [480u32, 2400, 4800, 7200] {
            let many = peak(&take(5, 96000, &|r, _| for i in 0..(90000 / every).min(40) { hit(r, i * every) }));
            assert!(many < 6.0 * one && many < 1.0, "every {every}: {one} -> {many}");
        }
    }

    /// A crescendo of one second on the Piatti's roll, as drawn in a DAW (CC11 25 to 124 while the key is held): the sound begins
    /// with the key and grows with the curve.
    #[test]
    fn piatti_roll_follows_a_short_crescendo() {
        let o = take(5, 48000, &|r, _| {
            for i in 0..100u32 { r.push_event(Event { t: i * 400, ch: 5, msg: Msg::Cc { cc: 11, value: (25 + i) as f32 / 127.0 } }); }
            r.push_event(Event { t: 0, ch: 5, msg: Msg::NoteOn { key: 25, vel: 0.45 } });
        });
        let level = |a: usize, b: usize| (o[a..b].iter().map(|x| (x * x) as f64).sum::<f64>() / (b - a) as f64).sqrt();
        let (start, middle, end) = (level(4800, 12000), level(19200, 26400), level(40800, 48000));
        assert!(start > 1e-4 && middle > 1.4 * start && end > 8.0 * start && end > 2.0 * middle, "{start} {middle} {end}");
    }

    /// The scratch (G) sounds for as long as its key is held, up to the end of its way.
    #[test]
    fn scratch_ends_with_its_key() {
        let level = |held: usize, vel: f32| {
            let (mut rack, rs, ss) = setup();
            rack.push_event(Event { t: 0, ch: 4, msg: Msg::NoteOn { key: 31, vel } });
            run(&mut rack, &rs, &ss, held);
            rack.push_event(Event { t: 0, ch: 4, msg: Msg::NoteOff { key: 31 } });
            run(&mut rack, &rs, &ss, 48000 - held);
            run(&mut rack, &rs, &ss, 9600)
        };
        // released after 0.2 s it is weaker a second later than one drawn to the edge
        assert!(level(9600, 0.2) < 0.7 * level(47000, 0.2));
    }

    /// The output of `n` samples (left) of the default instrument on channel `ch` after `f` has set the rack up.
    fn take(ch: u8, n: usize, f: &dyn Fn(&mut Rack, &mut [SlotSettings; MAX_SLOTS])) -> Vec<f32> {
        let mut cfg = [None; MAX_SLOTS]; cfg[ch as usize] = default_config()[ch as usize];
        let mut rack = Rack::new(&cfg, SR);
        let (rs, mut ss) = settings();
        f(&mut rack, &mut ss);
        let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
        rack.process(&rs, &ss, &mut l, &mut r);
        l
    }
    fn cc(rack: &mut Rack, ch: u8, cc: u8, value: u8) { rack.push_event(Event { t: 0, ch, msg: Msg::Cc { cc, value: value as f32 / 127.0 } }); }
    fn note(rack: &mut Rack, t: u32, ch: u8, key: u8) { rack.push_event(Event { t, ch, msg: Msg::NoteOn { key, vel: 0.8 } }); }

    /// The snares go off and on by the slot's parameter and CC22, for every key; the last one moved wins.
    #[test]
    fn snares_by_parameter_and_cc() {
        for key in [24u8, 25, 29, 31, 33, 35] {
            let on = take(1, 9600, &|r, _| note(r, 0, 1, key));
            let off = take(1, 9600, &|r, ss| { ss[1].snares = false; note(r, 0, 1, key) });
            assert_ne!(on, off, "key {key}");
            assert_eq!(off, take(1, 9600, &|r, _| { cc(r, 1, 22, 63); note(r, 0, 1, key) }), "key {key}: CC22 63 = off");
            assert_eq!(on, take(1, 9600, &|r, _| { cc(r, 1, 22, 64); note(r, 0, 1, key) }), "key {key}: CC22 64 = on");
            assert_eq!(on, take(1, 9600, &|r, _| { cc(r, 2, 22, 0); note(r, 0, 1, key) }), "key {key}: another channel's CC22");
        }
        // the parameter moved after the CC takes over
        let (mut rack, rs, mut ss) = setup();
        cc(&mut rack, 1, 22, 127);
        run(&mut rack, &rs, &ss, 64);
        ss[1].snares = false;
        run(&mut rack, &rs, &ss, 64);
        note(&mut rack, 0, 1, 24);
        let (mut l, mut r) = (vec![0f32; 4800], vec![0f32; 4800]);
        rack.process(&rs, &ss, &mut l, &mut r);
        assert_eq!(l, take(1, 4800, &|r, ss| { ss[1].snares = false; note(r, 0, 1, 24) }));
    }

    /// CC64 as physical-timpani: 0..63 = a hand on the instrument, 64..127 or nothing yet = off it.
    #[test]
    fn hand_by_cc64() {
        let peak = |x: &[f32]| x.iter().fold(0f32, |a, v| a.max(v.abs()));
        // strokes with the hand are muted where muting means something, and only there
        for (i, k) in crate::kind::ALL.iter().take(MAX_SLOTS).enumerate() {
            let ch = i as u8;
            let free = take(ch, 9600, &|r, _| note(r, 0, ch, 24));
            let hand = take(ch, 9600, &|r, _| { cc(r, ch, 64, 63); note(r, 0, ch, 24) });
            assert_eq!(free, take(ch, 9600, &|r, _| { cc(r, ch, 64, 64); note(r, 0, ch, 24) }), "{}: 64 = hand off", k.name());
            assert_eq!(free != hand, k.has_muted(), "{}", k.name());
            for e in 0..5u8 {
                if !k.extra_has_single(e) { continue; }
                let key = [29, 31, 33, 35, 26][e as usize];
                let free = take(ch, 9600, &|r, _| note(r, 0, ch, key));
                let hand = take(ch, 9600, &|r, _| { cc(r, ch, 64, 0); note(r, 0, ch, key) });
                assert_eq!(free != hand, k.extra_takes_hand(e), "{} {}", k.name(), k.extra_names()[e as usize]);
            }
        }
        // a hand laid on a held roll: the roll goes on, muted; off again: it rings again
        let (mut rack, rs, ss) = setup();
        note(&mut rack, 0, 2, 25);
        let open = run(&mut rack, &rs, &ss, 48000);
        cc(&mut rack, 2, 64, 0);
        run(&mut rack, &rs, &ss, 24000);
        let n = strokes(&rack, 2);
        let muted = run(&mut rack, &rs, &ss, 48000);
        assert!(rack.slots[2].as_ref().unwrap().is_rolling() && strokes(&rack, 2) > n + 5);
        assert!(muted > 0.0 && muted < 0.9 * open, "roll {open}, with the hand {muted}");
        cc(&mut rack, 2, 64, 127);
        run(&mut rack, &rs, &ss, 24000);
        assert!(run(&mut rack, &rs, &ss, 48000) > 1.05 * muted);
        // the value moving below 64 with the hand already on does not stop the next stroke again
        let a = take(0, 4800, &|r, _| { cc(r, 0, 64, 10); note(r, 0, 0, 24) });
        let (mut rack, rs, ss) = setup();
        cc(&mut rack, 0, 64, 10);
        note(&mut rack, 0, 0, 24);
        rack.push_event(Event { t: 100, ch: 0, msg: Msg::Cc { cc: 64, value: 0.0 } });
        let (mut l, mut r) = (vec![0f32; 4800], vec![0f32; 4800]);
        rack.process(&rs, &ss, &mut l, &mut r);
        assert_eq!(a, l);
        assert!(peak(&a) > 0.0);
    }

    /// Humanize and "distance lowers level" belong to the slot: one slot's leave the others as they were.
    #[test]
    fn humanize_and_distance_level_are_the_slots_own() {
        let base = take(2, 24000, &|r, _| note(r, 0, 2, 25));
        assert_ne!(base, take(2, 24000, &|r, ss| { ss[2].humanize = 1.0; note(r, 0, 2, 25) }));
        assert_eq!(base, take(2, 24000, &|r, ss| { ss[1].humanize = 1.0; ss[1].distance_level = true; note(r, 0, 2, 25) }));
        let peak = |x: &[f32]| x.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!(peak(&take(2, 24000, &|r, ss| { ss[2].distance_level = true; note(r, 0, 2, 25) })) < 0.5 * peak(&base));
    }

    /// The slot's mute parameter does what CC64 does, stopping what sounds included; the one moved last holds.
    #[test]
    fn mute_parameter_and_cc64() {
        let by_cc = take(1, 9600, &|r, _| { cc(r, 1, 64, 63); note(r, 0, 1, 24) });
        assert_eq!(by_cc, take(1, 9600, &|r, ss| { ss[1].mute = 63; note(r, 0, 1, 24) }));
        let open = take(1, 9600, &|r, _| note(r, 0, 1, 24));
        assert_eq!(open, take(1, 9600, &|r, ss| { ss[1].mute = 64; note(r, 0, 1, 24) }));
        assert_eq!(open, take(1, 9600, &|r, ss| { ss[1].mute = 0; cc(r, 1, 64, 127); note(r, 0, 1, 24) }), "the CC moved last");
        // both stop a ringing drum alike; without them it rings on
        let tail = |how: u8| {
            let (mut rack, rs, mut ss) = setup();
            note(&mut rack, 0, 0, 24);
            run(&mut rack, &rs, &ss, 9600);
            match how { 1 => cc(&mut rack, 0, 64, 0), 2 => ss[0].mute = 0, _ => {} }
            run(&mut rack, &rs, &ss, 24000);
            let p = run(&mut rack, &rs, &ss, 4800);
            // the parameter moved after the CC takes over
            if how == 1 { ss[0].mute = 100; run(&mut rack, &rs, &ss, 64); assert!(!rack.slots[0].as_ref().unwrap().hand); }
            p
        };
        let (rings, cc64, knob) = (tail(0), tail(1), tail(2));
        assert_eq!(cc64, knob);
        assert!(knob < 0.2 * rings, "{knob} after the knob, {rings} without");
    }

    /// Snares and hand moving all the time under strokes on every key at 127, close up: below full scale.
    #[test]
    fn snare_switched_while_playing_does_not_clip() {
        for size in 0..2u8 {
            let mut cfg = [None; MAX_SLOTS]; cfg[1] = Some((Kind::Snare, size));
            let (_, rs, mut ss) = setup();
            ss[1].distance = 0.0;
            let mut rack = Rack::new(&cfg, SR);
            for i in 0..120u32 {
                rack.push_event(Event { t: 0, ch: 1, msg: Msg::NoteOn { key: [24, 29, 31, 33, 35][i as usize % 5], vel: 1.0 } });
                cc(&mut rack, 1, 22, if i % 2 == 0 { 0 } else { 127 });
                if i % 3 == 0 { cc(&mut rack, 1, 64, if i % 2 == 0 { 0 } else { 127 }); }
                let pk = run(&mut rack, &rs, &ss, 1500 + 700 * (i as usize % 7));
                assert!(pk < 1.0, "size {size} stroke {i}: peak {:.1} dBFS", 20.0 * pk.log10());
            }
        }
    }

    #[test]
    fn position_param_and_cc_last_writer_wins() {
        let (mut rack, rs, mut ss) = setup();
        ss[1].position = 0.0;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().position, 0.0);
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::Cc { cc: 20, value: 1.0 } });
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().position, 1.0, "CC moved last");
        assert_eq!(rack.slots[0].as_ref().unwrap().position, 0.5, "other channel untouched");
        ss[1].position = 0.3;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().position, 0.3, "parameter moved last");
    }

    #[test]
    fn beater_param_cc_and_custom() {
        let (mut rack, rs, mut ss) = setup();
        // slot 4 = suspended cymbal (yarn, stick, brush, triangle beater, timpani mallet, hard yarn) on channel 5
        let name = |r: &Rack, ss: &[SlotSettings; MAX_SLOTS]| r.slots[4].as_ref().unwrap().beater(&ss[4]).name;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(name(&rack, &ss), "Yarn mallet");
        rack.push_event(Event { t: 0, ch: 4, msg: Msg::Cc { cc: 21, value: 40.0 / 127.0 } }); // 2nd sixth
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(name(&rack, &ss), "Stick");
        rack.push_event(Event { t: 0, ch: 4, msg: Msg::Cc { cc: 21, value: 1.0 } });
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(name(&rack, &ss), "Hard yarn mallet");
        ss[4].beater = crate::kind::MAX_BEATERS as u8; ss[4].custom_hardness = 0.7;
        run(&mut rack, &rs, &ss, 64);
        let b = rack.slots[4].as_ref().unwrap().beater(&ss[4]);
        assert_eq!((b.name, b.hardness), ("Custom", 0.7));
        // an index past the instrument's list = its last beater
        ss[2].beater = 5;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[2].as_ref().unwrap().beater(&ss[2]).name, "Brush");
        // the Snare's brush place is reserved: its parameter value and CC21 64–127 leave the beater as it was
        assert_eq!(rack.slots[1].as_ref().unwrap().kind, crate::kind::Kind::Snare);
        ss[1].beater = 1;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().beater(&ss[1]).name, "Stick");
        ss[1].beater = crate::kind::MAX_BEATERS as u8;
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().beater(&ss[1]).name, "Custom");
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::Cc { cc: 21, value: 1.0 } });
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().beater(&ss[1]).name, "Custom", "reserved CC value ignored");
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::Cc { cc: 21, value: 0.0 } });
        run(&mut rack, &rs, &ss, 64);
        assert_eq!(rack.slots[1].as_ref().unwrap().beater(&ss[1]).name, "Stick");
    }

    #[test]
    fn two_cymbals_of_different_sizes() {
        // Bartok: a large and a small suspended cymbal, on channels 1 and 2
        let mut cfg = [None; MAX_SLOTS];
        cfg[0] = Some((Kind::SuspCymbal, 2)); cfg[1] = Some((Kind::SuspCymbal, 0));
        let mut rack = Rack::new(&cfg, SR);
        assert_eq!(rack.config()[0], Some((Kind::SuspCymbal, 2)));
        let rs = RackSettings::default();
        let mut ss = [SlotSettings::default(); MAX_SLOTS];
        ss[1].channel = 1;
        rack.push_event(Event { t: 0, ch: 1, msg: Msg::NoteOn { key: 24, vel: 0.8 } });
        run(&mut rack, &rs, &ss, 64);
        assert_eq!((strokes(&rack, 0), strokes(&rack, 1)), (0, 1));
    }

    #[test]
    fn tambourine_in_a_slot() {
        for size in 0..3u8 {
            let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::Tambourine, size)); let (rs, mut ss) = settings(); ss[0].roll_rate = Kind::Tambourine.default_roll_rate(); ss[0].distance = 0.0;
            for key in 0..12u8 { for beater in 0..if key == 0 { 3 } else { 1 } {
                let mut rack = Rack::new(&cfg, SR); ss[0].beater = beater; cc(&mut rack, 0, 11, 127);
                rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 24000);
                assert!(if [0, 1, 6, 9].contains(&key) { p > 0.005 && p < 0.9 } else { p == 0.0 }, "size {size} key {key} beater {beater}: {p}");
                if p == 0.0 { continue; }
                // the rolls last as long as their key
                let on = run(&mut rack, &rs, &ss, 24000); assert!(key == 0 || key == 9 || on > 0.3 * p, "size {size} key {key}: {on} after {p}");
                rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 24 + key } });
                for _ in 0..60 { if !rack.is_idle() { run(&mut rack, &rs, &ss, 4800); } } assert!(rack.is_idle(), "size {size} key {key} goes on");
            } }
        }
    }

    /// The hammer (slot 11, channel 11): C sounds, every other key is silent; no clipping at 127.
    #[test]
    fn hammer_single_blows_only() {
        for (key, sounds) in [(24u8, true), (25, false), (26, false), (27, false), (29, false), (30, false), (35, false)] {
            let (mut rack, rs, mut ss) = setup();
            ss[10].distance = 0.0;
            for b in 0..3u8 {
                ss[10].beater = b;
                rack.push_event(Event { t: 0, ch: 10, msg: Msg::NoteOn { key, vel: 1.0 } });
                let pk = run(&mut rack, &rs, &ss, 9600);
                assert_eq!(pk > 0.0, sounds, "key {key} beater {b}");
                assert!(pk < 1.0, "key {key} beater {b}: peak {:.1} dBFS", 20.0 * pk.log10());
            }
            assert!(!rack.slots[10].as_ref().unwrap().is_rolling());
        }
    }

    /// Bell plates: an octave of keys, each its own plate, no rolls; the keys beside them are silent, and at 127 nothing clips.
    #[test]
    fn bell_plates_by_key() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::BellPlates, 0));
        let (rs, mut ss) = settings(); ss[0].base = Kind::BellPlates.default_base(); ss[0].distance = 0.0;
        for (key, sounds) in [(35u8, false), (36, true), (37, true), (41, true), (47, true), (48, false), (72, false)] {
            for b in 0..4 {
                ss[0].beater = b;
                let mut rack = Rack::new(&cfg, SR);
                rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key, vel: 1.0 } });
                let pk = run(&mut rack, &rs, &ss, 24000);
                assert_eq!(pk > 0.0, sounds, "key {key}");
                assert!(pk < 1.0, "key {key} beater {b}: peak {:.1} dBFS", 20.0 * pk.log10());
                assert_eq!(strokes(&rack, 0), sounds as u64); assert!(!rack.slots[0].as_ref().unwrap().is_rolling());
            }
        }
    }

    /// Bell plates ring on under each other: a run of loud strokes at the usual distance stays below full scale.
    #[test]
    fn bell_plates_pile_up_without_clipping() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::BellPlates, 0));
        for b in 0..4 {
            let (rs, mut ss) = settings(); ss[0].base = Kind::BellPlates.default_base(); ss[0].beater = b;
            let mut rack = Rack::new(&cfg, SR); let mut pk = 0f64;
            for i in 0..12u8 { rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 36 + (i * 5) % 12, vel: 1.0 } }); pk = pk.max(run(&mut rack, &rs, &ss, 24000)); }
           
            assert!(pk < 1.0, "beater {b}: peak {:.1} dBFS", 20.0 * pk.log10());
        }
    }

    /// Every instrument falls asleep after a stroke, only once its reflections are over, and then sounds again.
    #[test]
    fn silent_slots_sleep_after_their_reflections() {
        for i in 0..MAX_SLOTS {
            let mut cfg = [None; MAX_SLOTS]; cfg[i] = default_config()[i];
            let (_, rs, mut ss) = setup();
            let mut rack = Rack::new(&cfg, SR);
            assert!(rack.is_idle(), "slot {i}: asleep before the first note");
            rack.push_event(Event { t: 0, ch: i as u8, msg: Msg::NoteOn { key: 24, vel: 0.8 } });
            assert!(run(&mut rack, &rs, &ss, 4800) > 1e-4, "slot {i}");
            assert!(!rack.is_idle());
            rack.push_event(Event { t: 0, ch: i as u8, msg: Msg::Cc { cc: 64, value: 0.0 } }); // damp
            let mut last = 0.0;
            for _ in 0..3000 { if rack.is_idle() { break; } last = run(&mut rack, &rs, &ss, 4800); }
            assert!(rack.is_idle(), "slot {i} never sleeps");
            assert!(last < 1e-9, "slot {i}: cut off at {last}");
            assert_eq!(run(&mut rack, &rs, &ss, 4800), 0.0);
            rack.push_event(Event { t: 0, ch: i as u8, msg: Msg::Cc { cc: 64, value: 1.0 } });
            // the reflections come back with the next stroke, and nothing of the old sound with them
            ss[i].distance = 3.0;
            assert_eq!(run(&mut rack, &rs, &ss, 4800), 0.0);
            rack.push_event(Event { t: 0, ch: i as u8, msg: Msg::NoteOn { key: 24, vel: 0.8 } });
            assert!(run(&mut rack, &rs, &ss, 4800) > 1e-4, "slot {i}: silent after sleeping");
        }
    }

    /// Going to the close microphone while the reflections are on their way leaves nothing behind for later.
    #[test]
    fn close_microphone_leaves_no_old_reflections() {
        let (_, rs, mut ss) = setup();
        let mut cfg = [None; MAX_SLOTS]; cfg[8] = default_config()[8]; // woodblocks
        let mut rack = Rack::new(&cfg, SR);
        rack.push_event(Event { t: 0, ch: 8, msg: Msg::NoteOn { key: 24, vel: 1.0 } });
        run(&mut rack, &rs, &ss, 2400);
        ss[8].distance = 0.0;
        for _ in 0..100 { run(&mut rack, &rs, &ss, 4800); }
        assert!(rack.is_idle());
        ss[8].distance = 8.0;
        rack.push_event(Event { t: 0, ch: 8, msg: Msg::NoteOn { key: 24, vel: 1e-4 } });
        assert!(run(&mut rack, &rs, &ss, 16384) < 1e-6);
    }

    #[test]
    fn spare_key_is_silent() {
        let (mut rack, rs, ss) = setup();
        rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 35, vel: 1.0 } }); // B1
        assert_eq!(run(&mut rack, &rs, &ss, 4800), 0.0);
    }

    /// No clipping at the top (owner 2026-12-19: "velocity100もいかないうちにレベル振り切って音割れ"): the bass drum's
    /// 127 roll with CC11 at 127, close up (the loudest place), with the felt and the Rute, stays under 0 dBFS.
    #[test]
    fn loudest_roll_does_not_clip() {
        for beater in [0u8, 3] {
            let (mut rack, rs, mut ss) = setup();
            ss[0].distance = 0.0; ss[0].beater = beater;
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: 11, value: 1.0 } });
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 25, vel: 1.0 } }); // C#1: roll
            let (mut l, mut r) = (vec![0f32; 2 * SR as usize], vec![0f32; 2 * SR as usize]);
            for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) { rack.process(&rs, &ss, a, b); }
            let pk = l.iter().chain(r.iter()).fold(0f32, |m, v| m.max(v.abs()));
            assert!(pk < 1.0, "beater {beater}: roll peak {:.1} dBFS", 20.0 * pk.log10());
        }
    }

    /// The Tomtom (slot 2, 12"): every key at 127, close up, with the stick, stays under 0 dBFS (docs/TOMTOM.md §9).
    #[test]
    fn tomtom_keys_do_not_clip() {
        for (key, hand) in [(0u8, false), (1, false), (0, true), (1, true), (5, false), (5, true), (7, false), (7, true)] {
            let (mut rack, rs, mut ss) = setup();
            ss[2].distance = 0.0;
            rack.push_event(Event { t: 0, ch: 2, msg: Msg::Cc { cc: 11, value: 1.0 } });
            if hand { cc(&mut rack, 2, 64, 0); }
            rack.push_event(Event { t: 0, ch: 2, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } });
            let pk = run(&mut rack, &rs, &ss, SR as usize);
            assert!(pk > 0.01 && pk < 1.0, "key {key} hand {hand}: peak {:.1} dBFS", 20.0 * pk.log10());
        }
    }

    /// The instruments' proportions at velocity 127 (docs/LEVELS.md): the triangle and the other small instruments stay
    /// well below cymbals and drums, whatever a new model puts out.
    #[test]
    fn natural_balance() {
        let peak = |k: Kind, size: u8, key: u8| {
            let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((k, size));
            let mut rack = Rack::new(&cfg, SR);
            let (rs, mut ss) = settings();
            ss[0].distance = 0.0; ss[0].pan = k.default_pan(); ss[0].position = k.default_position(); ss[0].mute = 127;
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } });
            20.0 * run(&mut rack, &rs, &ss, 24000).log10()
        };
        let usual = |k: Kind| peak(k, k.default_size(), 0);
        let (triangle, wood) = (usual(Kind::Triangle), usual(Kind::Woodblocks));
        for k in [Kind::GranCassa, Kind::Snare, Kind::Tomtom, Kind::SuspCymbal, Kind::Piatti, Kind::Tamtam] {
            let p = usual(k);
            assert!(triangle < p - 8.0, "{}: {p:.1} dBFS, triangle {triangle:.1}", k.name());
            assert!(wood < p - 5.0, "{}: {p:.1} dBFS, woodblock {wood:.1}", k.name());
        }
        assert!(triangle < usual(Kind::Piatti) - 15.0);
        // the only instrument raised here does not clip
        for size in 0..3 { for key in [0, 7] { let p = peak(Kind::Piatti, size, key); assert!(p < -0.5, "piatti {size} {key}: {p:.1} dBFS"); } }
    }
    /// The Sleigh Bells in a slot: C, F, G and the rolls C#, F# sound, the other keys do not; nothing clips at 127, with the roll at
    /// its quickest; a key's sound ends by itself, and at once with the hand (CC64).
    #[test]
    fn sleigh_bells_in_a_slot() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::SleighBells, 0)); let (rs, mut ss) = settings(); ss[0].roll_rate = Kind::SleighBells.default_roll_rate(); ss[0].distance = 0.0;
        for key in 0..12u8 {
            let mut rack = Rack::new(&cfg, SR); cc(&mut rack, 0, 11, 127); if key == 1 { cc(&mut rack, 0, 19, 127); }
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 48000);
            assert!(if [0, 1, 5, 6, 7].contains(&key) { p > 0.01 && p < 0.5 } else { p == 0.0 }, "key {key}: {p}");
            if p == 0.0 { continue; }
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 24 + key } });
            // no hand reaches all the bells: CC64 changes nothing
            let one = |v: Option<u8>| { let mut r = Rack::new(&cfg, SR); if let Some(v) = v { cc(&mut r, 0, 64, v); } r.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let (mut a, mut b) = (vec![0f32; 9600], vec![0f32; 9600]); r.process(&rs, &ss, &mut a, &mut b); if v.is_some() { cc(&mut r, 0, 64, 5); } r.process(&rs, &ss, &mut a, &mut b); a };
            assert_eq!(one(None), one(Some(0)), "key {key}"); assert_eq!(one(None), one(Some(127)), "key {key}");
            for _ in 0..60 { if !rack.is_idle() { run(&mut rack, &rs, &ss, 4800); } } assert!(rack.is_idle(), "key {key} goes on");
        }
    }
    /// The wind machine in a slot: C is one push, C# goes on as long as its key is held; the other keys are silent; nothing clips. A held
    /// note keeps its velocity whatever CC11 stood at before, until CC11 moves.
    #[test]
    fn wind_machine_in_a_slot() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::WindMachine, 0)); let (rs, mut ss) = settings(); ss[0].distance = 0.0;
        for key in 0..12u8 {
            let mut rack = Rack::new(&cfg, SR); rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 96000);
            assert!(if key < 2 { p > 0.01 && p < 0.89 } else { p == 0.0 }, "key {key}: {p}");
            let on = run(&mut rack, &rs, &ss, 96000); assert!(if key == 1 { on > 0.5 * p } else { on < 0.5 * p || p == 0.0 }, "key {key}: {on} after {p}");
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 24 + key } });
            for _ in 0..30 { run(&mut rack, &rs, &ss, 4800); } assert!(rack.is_idle(), "key {key} goes on");
        }
        let held = |before: Option<u8>, after: Option<u8>| {
            let mut rack = Rack::new(&cfg, SR); if let Some(v) = before { cc(&mut rack, 0, 11, v); }
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 25, vel: 0.5 } }); run(&mut rack, &rs, &ss, 72000);
            if let Some(v) = after { cc(&mut rack, 0, 11, v); } run(&mut rack, &rs, &ss, 72000); run(&mut rack, &rs, &ss, 24000)
        };
        let plain = held(None, None); assert_eq!(plain, held(Some(127), None)); assert_eq!(plain, held(Some(10), None));
        assert!(held(None, Some(127)) > 1.5 * plain && held(Some(127), Some(10)) < 0.6 * plain);
    }
    /// The Slapstick in a slot: C sounds, the other keys do not; nothing clips at 127;
    /// it ends by itself.
    #[test]
    fn slapstick_in_a_slot() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::Slapstick, 0)); let (rs, mut ss) = settings(); ss[0].distance = 0.0;
        for key in 0..12u8 {
            let mut rack = Rack::new(&cfg, SR);
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 48000);
            assert!(if key == 0 { p > 0.01 && p < 0.89 } else { p == 0.0 }, "key {key}: {p}");
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 24 + key } });
            for _ in 0..10 { run(&mut rack, &rs, &ss, 4800); } assert!(rack.is_idle(), "key {key} goes on");
        }
    }
    /// The Almglocken in a slot: every key, black ones too, strikes a bell of its own once; the keys beside the octave are silent; nothing clips,
    /// nor does a herd of all twelve struck hard again and again.
    #[test]
    fn almglocken_by_key() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::Almglocken, 0)); let (rs, mut ss) = settings(); ss[0].distance = 0.0;
        for key in 23..37u8 {
            let mut rack = Rack::new(&cfg, SR); rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 24000);
            assert!(if (24..36).contains(&key) { p > 0.003 && p < 0.89 } else { p == 0.0 }, "key {key}: {p}"); assert!(!rack.slots[0].as_ref().unwrap().is_rolling());
        }
        let mut rack = Rack::new(&cfg, SR); let mut p = 0f64;
        for i in 0..60u8 { rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + i * 5 % 12, vel: 1.0 } }); p = p.max(run(&mut rack, &rs, &ss, 4800)); }
        assert!(p < 0.95, "{p}");
    }
    /// The Thunder Sheet in a slot: C is one shake, C# lasts as long as its key, the other keys are silent. The shaking begins with the
    /// velocity, whatever CC11 said before, and follows CC11 once it moves.
    #[test]
    fn thunder_sheet_in_a_slot() {
        let loud = |cc: Option<f32>, vel: f32, later: Option<f32>| {
            let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::ThunderSheet, 1)); let (rs, ss) = settings(); let mut rack = Rack::new(&cfg, SR);
            if let Some(v) = cc { rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: CC_ROLL_DYN, value: v } }); run(&mut rack, &rs, &ss, 64); }
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 25, vel } }); run(&mut rack, &rs, &ss, 48000);
            if let Some(v) = later { rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: CC_ROLL_DYN, value: v } }); }
            run(&mut rack, &rs, &ss, 72000); run(&mut rack, &rs, &ss, 48000)
        };
        let (soft, hard) = (loud(None, 0.2, None), loud(None, 0.9, None));
        assert!(hard > 4.0 * soft, "{soft} {hard}");
        assert_eq!(loud(Some(1.0), 0.2, None), soft); assert_eq!(loud(Some(0.1), 0.9, None), hard);
        let up = loud(None, 0.2, Some(0.9)); assert!(up > 0.4 * hard, "{up} {hard}");
        let down = loud(None, 0.9, Some(0.2)); assert!(down < 0.5 * hard, "{down} {hard}");
        for size in 0..2 { for key in 0..12u8 {
            let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::ThunderSheet, size)); let (rs, mut ss) = settings(); ss[0].distance = 0.0; let mut rack = Rack::new(&cfg, SR);
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 1.0 } }); let p = run(&mut rack, &rs, &ss, 48000);
            assert!(if key < 2 { p > 0.02 && p < 0.95 } else { p == 0.0 }, "size {size} key {key}: {p}");
            if key == 1 { let q = run(&mut rack, &rs, &ss, 96000); assert!(q > 0.3 * p); rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOff { key: 25 } }); run(&mut rack, &rs, &ss, 144000); let q = run(&mut rack, &rs, &ss, 4800); assert!(q < 0.05 * p, "{q} {p}"); }
        } }
    }
    /// What a slot of `kind` plays (both channels) for the events `ev` = (seconds, message), at 8 m or close up.
    fn play(kind: Kind, size: u8, distance: f64, secs: f64, ev: &[(f64, Msg)]) -> Vec<f32> {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((kind, size)); let (rs, mut ss) = settings();
        ss[0].distance = distance; ss[0].pan = kind.default_pan(); ss[0].humanize = 0.3;
        let mut rack = Rack::new(&cfg, SR); let n = (secs * SR) as usize; let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
        for &(t, msg) in ev { rack.push_event(Event { t: (t * SR) as u32, ch: 0, msg }); }
        rack.process(&rs, &ss, &mut l, &mut r); l.extend(r); l
    }
    fn on(key: u8, vel: f32) -> Msg { Msg::NoteOn { key, vel } }
    fn off(key: u8) -> Msg { Msg::NoteOff { key } }
    /// (key of the Sound Effects, the instrument, its size, its key there)
    const PARTS: [(u8, Kind, u8, u8); 8] = [(24, Kind::Slapstick, 0, 24), (26, Kind::Hammer, 1, 24), (29, Kind::WindMachine, 0, 24), (30, Kind::WindMachine, 0, 25),
        (31, Kind::ThunderSheet, 0, 24), (32, Kind::ThunderSheet, 0, 25), (33, Kind::ThunderSheet, 1, 24), (34, Kind::ThunderSheet, 1, 25)];
    /// `a` is `b` up to the rounding of the output
    fn same(a: &[f32], b: &[f32]) -> bool {
        let top = b.iter().fold(0f32, |m, x| m.max(x.abs()));
        top > 1e-3 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5 * top)
    }

    /// Every key of the Sound Effects sounds as the instrument does in a slot of its own, near and far, CC11 and the hand included;
    /// the other keys are silent.
    #[test]
    fn sound_effects_are_the_instruments_themselves() {
        for (key, kind, size, own) in PARTS { for distance in [0.0, 8.0] {
            let ev = |k: u8| [(0.0, on(k, 0.8)), (1.0, Msg::Cc { cc: CC_ROLL_DYN, value: 0.3 }), (2.0, off(k)), (2.2, Msg::Cc { cc: CC_DAMP, value: 0.0 })];
            assert!(same(&play(Kind::SoundEffects, 1, distance, 3.0, &ev(key)), &play(kind, size, distance, 3.0, &ev(own))), "key {key} at {distance} m");
        } }
        assert!(same(&play(Kind::SoundEffects, 0, 8.0, 1.0, &[(0.0, on(26, 1.0))]), &play(Kind::Hammer, 0, 8.0, 1.0, &[(0.0, on(24, 1.0))])), "the hammer's other size");
        for key in [25, 27, 28, 35] { assert!(play(Kind::SoundEffects, 1, 0.0, 0.5, &[(0.0, on(key, 1.0))]).iter().all(|x| *x == 0.0), "key {key}"); }
    }
    /// All of them at once are the sum of the single ones: the wind and both sheets are held side by side, and each ends with its own key.
    #[test]
    fn sound_effects_sound_together() {
        let ev = |k: u8, at: f64, to: f64| vec![(at, on(k, 0.7)), (to, off(k))];
        let notes = [(30u8, 0.0, 3.0), (32, 0.5, 2.0), (34, 1.0, 2.5), (24, 1.2, 1.3), (26, 1.5, 1.6)];
        let all: Vec<_> = notes.iter().flat_map(|&(k, a, b)| ev(k, a, b)).collect();
        let mut sum = vec![0f32; 2 * 4 * SR as usize];
        for (k, a, b) in notes { for (s, x) in sum.iter_mut().zip(play(Kind::SoundEffects, 1, 8.0, 4.0, &ev(k, a, b))) { *s += x; } }
        assert!(same(&play(Kind::SoundEffects, 1, 8.0, 4.0, &all), &sum));
    }
    /// Every part has its own place: moving one moves it (direct sound and reflections, as the instrument's own slot does) and no other.
    #[test]
    fn sound_effects_pan_each_part() {
        let take = |kind: Kind, size: u8, key: u8, set: &dyn Fn(&mut SlotSettings)| {
            let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((kind, size)); let (rs, mut ss) = settings(); ss[0].pan = kind.default_pan(); set(&mut ss[0]);
            let mut rack = Rack::new(&cfg, SR); let (mut l, mut r) = (vec![0f32; 24000], vec![0f32; 24000]);
            rack.push_event(Event { t: 0, ch: 0, msg: on(key, 0.8) }); rack.process(&rs, &ss, &mut l, &mut r); l.extend(r); l
        };
        for (part, (key, kind, size, own)) in [PARTS[0], PARTS[1], PARTS[2], PARTS[4], PARTS[6]].into_iter().enumerate() {
            let usual = take(Kind::SoundEffects, 1, key, &|_| {});
            for moved in 0..crate::effects::PARTS {
                let x = take(Kind::SoundEffects, 1, key, &|s| s.part_pan[moved] = 0.7);
                if moved == part { assert!(same(&x, &take(kind, size, own, &|s| s.pan = 0.7)) && !same(&x, &usual), "key {key}"); } else { assert_eq!(x, usual, "key {key}, part {moved}"); }
            }
            assert_eq!(usual, take(Kind::SoundEffects, 1, key, &|s| s.pan = 0.7), "the slot's own pan does nothing");
        }
    }
    /// The slot falls asleep when all its parts have ended.
    #[test]
    fn sound_effects_come_to_rest() {
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((Kind::SoundEffects, 1)); let (rs, ss) = settings(); let mut rack = Rack::new(&cfg, SR); assert!(rack.is_idle());
        for (key, ..) in PARTS { rack.push_event(Event { t: 0, ch: 0, msg: on(key, 0.8) }); } run(&mut rack, &rs, &ss, 48000);
        for (key, ..) in PARTS { rack.push_event(Event { t: 0, ch: 0, msg: off(key) }); }
        for _ in 0..60 { if !rack.is_idle() { run(&mut rack, &rs, &ss, 48000); } } assert!(rack.is_idle());
    }
    /// CC23 sets how far apart the Castanets' two hands are, on its channel only; the slot's parameter takes over when it moves.
    #[test]
    fn hands_apart_cc() {
        let k = crate::kind::ALL.iter().position(|k| *k == Kind::Castanets).unwrap();
        let (_, rs, mut ss) = setup(); ss[k].distance = 0.0; ss[k].roll_rate = 10.0;
        // how long the first 60 ms of both hands sound
        let length = |cc: Option<(u8, u8)>, param: f64| {
            let mut slots = [None; MAX_SLOTS]; slots[k] = Some((Kind::Castanets, 0)); let mut rack = Rack::new(&slots, SR); let mut ss = ss; run(&mut rack, &rs, &ss, 64);
            if let Some((ch, v)) = cc { rack.push_event(Event { t: 0, ch, msg: Msg::Cc { cc: CC_SPREAD, value: v as f32 / 127.0 } }); run(&mut rack, &rs, &ss, 64); }
            ss[k].spread = param; rack.push_event(Event { t: 0, ch: k as u8, msg: Msg::NoteOn { key: 29, vel: 0.8 } });
            let (mut l, mut r) = (vec![0f32; 4800], vec![0f32; 4800]); rack.process(&rs, &ss, &mut l, &mut r);
            let top = l.iter().fold(0f32, |m, x| m.max(x.abs())); l.iter().rposition(|x| x.abs() > 0.3 * top).unwrap() as f64 / SR * 1000.0
        };
        let usual = crate::castanets::DEFAULT_SPREAD;
        assert!((15.0..28.0).contains(&length(None, usual))); assert!(length(Some((k as u8, 0)), usual) < 10.0);
        assert!((40.0..62.0).contains(&length(Some((k as u8, 127)), usual))); assert!(length(Some((0, 127)), usual) < 28.0);
        assert!(length(Some((k as u8, 127)), 0.0) < 10.0, "the parameter moved last");
    }

    /// Dynamic range (docs/SPEC.md §4i): slot 0 plays `events` (time, key offset, velocity; 0 = key up) with the knob at `knob`.
    fn dynamics_take(kind: Kind, knob: f64, secs: f64, events: &[(f64, u8, f32)]) -> Vec<f32> {
        let mut cfg = [None; MAX_SLOTS];
        cfg[0] = Some((kind, kind.default_size()));
        let mut rack = Rack::new(&cfg, SR);
        let mut ss = [SlotSettings::default(); MAX_SLOTS];
        ss[0] = SlotSettings { distance: 0.0, humanize: 0.0, position: kind.default_position(), roll_rate: kind.default_roll_rate(), base: 24, dyn_range: knob, ..Default::default() };
        for &(t, key, v) in events {
            let msg = if v > 0.0 { Msg::NoteOn { key: 24 + key, vel: v / 127.0 } } else { Msg::NoteOff { key: 24 + key } };
            rack.push_event(Event { t: (t * SR) as u32, ch: 0, msg });
        }
        let n = (secs * SR) as usize;
        let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
        rack.process(&RackSettings::default(), &ss, &mut l, &mut r);
        l
    }
    fn level_db(x: &[f32]) -> f64 { 10.0 * (x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64).max(1e-30).log10() }

    /// The knob at its lowest: 127 stays bit for bit, a soft stroke is the same sound at another level, and the range is about 20 dB.
    #[test]
    fn dynamic_range_changes_levels_only() {
        for kind in [Kind::Snare, Kind::Tomtom, Kind::Woodblocks, Kind::Tamtam] {
            let take = |knob, v| dynamics_take(kind, knob, 0.5, &[(0.0, 0, v)]);
            assert_eq!(take(0.0, 127.0), take(1.0, 127.0), "{kind:?}: 127");
            let (a, b) = (take(1.0, 40.0), take(0.0, 40.0));
            let g = 10f64.powf((level_db(&b) - level_db(&a)) / 20.0);
            assert!(g > 2.0, "{kind:?}: velocity 40 × {g:.2}");
            let err: Vec<f32> = a.iter().zip(&b).map(|(a, b)| (*a as f64 * g - *b as f64) as f32).collect();
            assert!(level_db(&err) < level_db(&b) - 80.0, "{kind:?}: another sound, {:.0} dB", level_db(&err) - level_db(&b));
        }
        for kind in [Kind::Snare, Kind::Tomtom, Kind::Tamtam] {
            let r = level_db(&dynamics_take(kind, 0.0, 0.5, &[(0.0, 0, 127.0)])) - level_db(&dynamics_take(kind, 0.0, 0.5, &[(0.0, 0, 1.0)]));
            assert!((10.0..26.0).contains(&r), "{kind:?}: range {r:.1} dB");
        }
    }

    /// A soft stroke in the ring of a loud one does not lift the ring, and once the ring is gone soft strokes are up again.
    #[test]
    fn dynamic_range_does_not_pump() {
        let at = |t: f64| (t * SR) as usize;
        let ring = dynamics_take(Kind::Tamtam, 0.0, 1.5, &[(0.0, 0, 120.0)]);
        let both = dynamics_take(Kind::Tamtam, 0.0, 1.5, &[(0.0, 0, 120.0), (1.0, 0, 25.0)]);
        let d = level_db(&both[at(1.0)..at(1.5)]) - level_db(&ring[at(1.0)..at(1.5)]);
        assert!(d.abs() < 2.0, "the ring moved by {d:.1} dB");
        let soft = dynamics_take(Kind::Woodblocks, 0.0, 0.5, &[(0.0, 0, 40.0)]);
        let after = dynamics_take(Kind::Woodblocks, 0.0, 2.0, &[(0.0, 0, 120.0), (1.5, 0, 40.0)]);
        let d = level_db(&after[at(1.5)..]) - level_db(&soft);
        assert!(d.abs() < 1.5, "the later soft stroke is off by {d:.1} dB");
    }

    /// A held sound that grows with CC11 grows with the knob down too, without a dip on the way; brought up, nothing clips.
    #[test]
    fn dynamic_range_of_held_sounds() {
        for (kind, key) in [(Kind::Piatti, 1u8), (Kind::WindMachine, 1), (Kind::SuspCymbal, 10)] {
            let mut cfg = [None; MAX_SLOTS];
            cfg[0] = Some((kind, kind.default_size()));
            let mut rack = Rack::new(&cfg, SR);
            let mut ss = [SlotSettings::default(); MAX_SLOTS];
            ss[0] = SlotSettings { distance: 0.0, dyn_range: 0.0, ..Default::default() };
            rack.push_event(Event { t: 0, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: 30.0 / 127.0 } });
            let n = (0.5 * SR) as usize;
            let mut levels = vec![];
            for k in 0..8 {
                if k == 4 { rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: 11, value: 1.0 } }); }
                let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
                rack.process(&RackSettings::default(), &ss, &mut l, &mut r);
                assert!(l.iter().chain(&r).all(|v| v.abs() < 1.0), "{kind:?} clips");
                levels.push(level_db(&l));
            }
            let (soft, first, loud) = (levels[3], levels[4], levels[7]);
            assert!(loud > soft + 2.0 && first > soft - 3.0, "{kind:?}: {levels:.1?}");
        }
    }
}
