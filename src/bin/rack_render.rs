//! Plays a standard MIDI file through the whole rack, as the plugin does (default slots, default settings), and
//! writes the stereo output as a WAV. For checking what the plugin plays, not part of the plugin.
//!
//! `cargo run --release --bin rack_render -- in.mid out.wav`
//! Environment: RR_SIZE (snare size 0 = 5", 1 = 6.5", 2 = piccolo), RR_RATE (roll speed /s, default: the instrument's),
//! RR_DIST (distance m, default 8; below 0.2 = close mic), RR_BLOCK (block size, default 512), RR_HUMANIZE (0.3),
//! RR_TEMPO (bpm when the file has no tempo, default 120), RR_SR (sample rate, default 48000), RR_NO_SCATTER (the snare's reflections without the scattered part)
use percussion_core::kind::Kind;
use percussion_core::module::SlotSettings;
use percussion_core::rack::{default_config, Event, Msg, Rack, RackSettings, MAX_SLOTS};

fn env<T: std::str::FromStr>(k: &str, d: T) -> T { std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d) }

fn vlq(b: &[u8], i: &mut usize) -> u32 { let mut v = 0u32; loop { let c = b[*i]; *i += 1; v = (v << 7) | (c & 0x7f) as u32; if c < 0x80 { return v; } } }

/// (time in seconds, channel, message), sorted
fn read_midi(path: &str, default_bpm: f64) -> Vec<(f64, u8, Msg)> {
    let d = std::fs::read(path).expect("read midi");
    let div = u16::from_be_bytes([d[12], d[13]]) as f64;
    let ntr = u16::from_be_bytes([d[10], d[11]]) as usize;
    let mut raw: Vec<(u64, Option<f64>, u8, Option<Msg>)> = vec![]; // tick, tempo change (µs/qn), ch, msg
    let mut i = 14;
    for _ in 0..ntr {
        let len = u32::from_be_bytes([d[i + 4], d[i + 5], d[i + 6], d[i + 7]]) as usize;
        let b = &d[i + 8..i + 8 + len]; i += 8 + len;
        let (mut j, mut tick, mut rs) = (0usize, 0u64, 0u8);
        while j < b.len() {
            tick += vlq(b, &mut j) as u64;
            let s = b[j];
            if s == 0xff { let typ = b[j + 1]; j += 2; let l = vlq(b, &mut j) as usize;
                if typ == 0x51 { raw.push((tick, Some(((b[j] as u32) << 16 | (b[j + 1] as u32) << 8 | b[j + 2] as u32) as f64), 0, None)); }
                j += l; continue; }
            if s == 0xf0 || s == 0xf7 { j += 1; let l = vlq(b, &mut j) as usize; j += l; continue; }
            if s >= 0x80 { rs = s; j += 1; }
            let n = if matches!(rs & 0xf0, 0xc0 | 0xd0) { 1 } else { 2 };
            let (a, v) = (b[j], if n == 2 { b[j + 1] } else { 0 }); j += n;
            let ch = rs & 15;
            let msg = match rs & 0xf0 {
                0x90 if v > 0 => Some(Msg::NoteOn { key: a, vel: v as f32 / 127.0 }),
                0x80 | 0x90 => Some(Msg::NoteOff { key: a }),
                0xb0 => Some(Msg::Cc { cc: a, value: v as f32 / 127.0 }),
                _ => None,
            };
            raw.push((tick, None, ch, msg));
        }
    }
    raw.sort_by_key(|r| r.0);
    let (mut t, mut last, mut us) = (0.0, 0u64, 60e6 / default_bpm);
    let mut out = vec![];
    for (tick, tempo, ch, msg) in raw {
        t += (tick - last) as f64 / div * us / 1e6; last = tick;
        if let Some(u) = tempo { us = u; }
        if let Some(m) = msg { out.push((t, ch, m)); }
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr: f64 = env("RR_SR", 48000.0);
    let evs = read_midi(&a[1], env("RR_TEMPO", 120.0));
    let mut cfg = default_config();
    for c in cfg.iter_mut() { if let Some((Kind::Snare, s)) = c { *s = env("RR_SIZE", *s); } }
    let mut rack = Rack::new(&cfg, sr);
    let rs = RackSettings { snare_scatter: std::env::var("RR_NO_SCATTER").is_err(), ..Default::default() };
    let mut ss = [SlotSettings::default(); MAX_SLOTS];
    for (i, s) in ss.iter_mut().enumerate() {
        s.channel = i as u8;
        s.humanize = env("RR_HUMANIZE", 0.3);
        s.distance = env("RR_DIST", percussion_core::early::DEFAULT_DISTANCE);
        if let Some((k, _)) = cfg[i] { s.position = k.default_position(); s.mute = k.default_mute(); s.pan = k.default_pan(); s.roll_rate = env("RR_RATE", k.default_roll_rate()); }
    }
    let block: usize = env("RR_BLOCK", 512);
    let end = evs.last().map_or(0.0, |e| e.0) + 1.5;
    let n = (end * sr) as usize;
    let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
    let mut k = 0;
    let mut pos = 0;
    while pos < n {
        let m = block.min(n - pos);
        while k < evs.len() && ((evs[k].0 * sr) as usize) < pos + m {
            let t = ((evs[k].0 * sr) as usize).saturating_sub(pos) as u32;
            rack.push_event(Event { t, ch: evs[k].1, msg: evs[k].2 }); k += 1;
        }
        rack.process(&rs, &ss, &mut l[pos..pos + m], &mut r[pos..pos + m]);
        pos += m;
    }
    let spec = (2u16, sr as u32);
    let mut w = vec![];
    let data: Vec<u8> = l.iter().zip(&r).flat_map(|(a, b)| a.to_le_bytes().into_iter().chain(b.to_le_bytes())).collect();
    w.extend(b"RIFF"); w.extend(((36 + data.len()) as u32).to_le_bytes()); w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(spec.0.to_le_bytes()); w.extend(spec.1.to_le_bytes());
    w.extend((spec.1 * 8).to_le_bytes()); w.extend(8u16.to_le_bytes()); w.extend(32u16.to_le_bytes());
    w.extend(b"data"); w.extend((data.len() as u32).to_le_bytes()); w.extend(data);
    std::fs::write(&a[2], w).expect("write wav");
}
