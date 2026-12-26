//! The wind machine alone: to a WAV, with its load. Not part of the plugin.
//!
//! `cargo run --release --bin wind_measure -- OUT.wav [track=FILE] [hold=VEL,SECS] [cc=T:VALUE,...] [push=VEL] [secs=8] [NAME=VALUE ...]`
//! track: a text file of "time speed(m/s)" lines that drives the drum in place of the hands; cc: CC11 (0..1) at those times;
//! dist=METRES [notes=T:KEY:VELOCITY:SECONDS,...]: instead, through a slot of the plugin in stereo (KEY 0 = C, 1 = C#; velocity 0..1; cc as above);
//! NAME: a field of `Params`. Prints the speed every quarter of a second. The WAV is sound pressure at 1 m times 0.1 (32-bit float).
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Hold, Model, Stroke};
use percussion_core::wind_machine::{Params, WindMachine};
use percussion_core::module::SlotSettings;
use percussion_core::rack::{Event, Msg, Rack, RackSettings, CC_ROLL_DYN, MAX_SLOTS};
use std::io::Write;

/// 32-bit float WAV of interleaved samples
fn write(path: &str, x: &[f32], channels: u16, sr: u32) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap()); let bytes = 4 * x.len() as u32;
    f.write_all(b"RIFF").unwrap(); f.write_all(&(36 + bytes).to_le_bytes()).unwrap(); f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap(); f.write_all(&3u16.to_le_bytes()).unwrap(); f.write_all(&channels.to_le_bytes()).unwrap();
    f.write_all(&sr.to_le_bytes()).unwrap(); f.write_all(&(4 * channels as u32 * sr).to_le_bytes()).unwrap(); f.write_all(&(4 * channels).to_le_bytes()).unwrap(); f.write_all(&32u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap(); f.write_all(&bytes.to_le_bytes()).unwrap(); for v in x { f.write_all(&v.to_le_bytes()).unwrap(); }
}

/// The notes and CC11 through a slot at `dist` metres.
fn slot(path: &str, dist: f64, notes: &[[f64; 4]], cc: &[(f64, f64)], secs: f64) {
    let sr = 48000.0; let k = Kind::WindMachine; let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((k, 0)); let mut rack = Rack::new(&cfg, sr);
    let mut ss = [SlotSettings::default(); MAX_SLOTS]; ss[0].distance = dist; ss[0].pan = 0.0;
    let mut ev: Vec<(f64, Msg)> = cc.iter().map(|c| (c.0, Msg::Cc { cc: CC_ROLL_DYN, value: c.1 as f32 })).collect();
    for n in notes { let key = 24 + n[1] as u8; ev.push((n[0], Msg::NoteOn { key, vel: n[2] as f32 })); ev.push((n[0] + n[3], Msg::NoteOff { key })); }
    let n = (secs * sr) as usize; let mut out = Vec::with_capacity(2 * n); let (mut l, mut r) = ([0f32; 480], [0f32; 480]);
    for b in 0..n / 480 {
        for e in &ev { let t = (e.0 * sr) as usize; if t / 480 == b { rack.push_event(Event { t: (t % 480) as u32, ch: 0, msg: e.1 }); } }
        rack.process(&RackSettings::default(), &ss, &mut l, &mut r); for i in 0..480 { out.push(l[i]); out.push(r[i]); }
    }
    println!("peak {:.1} dBFS", 20.0 * out.iter().fold(0f32, |m, v| m.max(v.abs())).log10());
    write(path, &out, 2, sr as u32);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sr = 48000.0;
    let (mut p, mut secs, mut track, mut hold, mut push) = (Params::default(), 8.0, vec![], None, None);
    let mut cc: Vec<(f64, f64)> = vec![]; let (mut dist, mut notes) = (None, vec![]);
    for s in &a[1..] {
        let (k, v) = s.split_once('=').expect("NAME=VALUE");
        let x: Vec<f64> = v.split(',').filter_map(|y| y.parse().ok()).collect();
        match k {
            "track" => track = std::fs::read_to_string(v).unwrap().lines().map(|l| { let mut w = l.split_whitespace().map(|y| y.parse::<f64>().unwrap()); (w.next().unwrap(), w.next().unwrap()) }).collect(),
            "hold" => hold = Some((x[0], x[1])), "push" => push = Some(x[0]), "secs" => secs = x[0],
            "dist" => dist = Some(x[0]),
            "notes" => notes = v.split(',').map(|y| { let q: Vec<f64> = y.split(':').map(|z| z.parse().unwrap()).collect(); [q[0], q[1], q[2], q[3]] }).collect(),
            "cc" => cc = v.split(',').map(|y| { let (t, c) = y.split_once(':').unwrap(); (t.parse().unwrap(), c.parse().unwrap()) }).collect(),
            "tension" => p.tension = x[0], "mu" => p.mu = x[0], "mu_v" => p.mu_v = x[0], "speed_e" => p.speed_e = x[0], "line" => p.line = x[0], "line_w" => p.line_w = x[0],
            "line2" => p.line2 = x[0], "q" => p.q = x[0], "level" => p.level = x[0], "crank" => p.crank = x[0], "wander" => p.wander = x[0], "push_more" => p.push_more = x[0],
            "wood" => for (w, y) in p.wood.iter_mut().zip(x.chunks(3)) { *w = (y[0], y[1], y[2]); },
            _ => panic!("{k}?"),
        }
    }
    if let Some(d) = dist { return slot(&a[0], d, &notes, &cc, secs); }
    let mut t = WindMachine::with(sr, p);
    if let Some(v) = push { t.strike(Stroke { art: Art::Hit, vel: v, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::WindMachine.beaters()[0], muffle: false, hand: false }); }
    let n = (secs * sr) as usize; let mut out = Vec::with_capacity(n); let mut j = 0; let mut c = 0;
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let now = i as f64 / sr;
        if let Some((v, end)) = hold { if i == 0 { t.hold(Some(Hold { art: Hold::ROLL, level: v })); } if i == (end * sr) as usize { t.hold(None); } }
        while c < cc.len() && cc[c].0 <= now { t.hold(Some(Hold { art: Hold::ROLL, level: cc[c].1 })); c += 1; }
        if !track.is_empty() && i % 32 == 0 {
            while j + 2 < track.len() && track[j + 1].0 < now { j += 1; }
            let (a, b) = (track[j], track[j + 1]);
            t.force_speed(Some(a.1 + (b.1 - a.1) * ((now - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)));
        }
        out.push(t.tick() / 0.0141);
        if i % 12000 == 0 { print!("{now:.2}s {:.2} m/s | ", t.speed()); }
    }
    println!("\nload {:.2} % of a core", t0.elapsed().as_secs_f64() / secs * 100.0);
    println!("peak {:.3} Pa, rms {:.3} Pa", out.iter().fold(0.0f64, |m, x| m.max(x.abs())), (out.iter().map(|x| x * x).sum::<f64>() / n as f64).sqrt());
    write(&a[0], &out.iter().map(|x| (x * 0.1) as f32).collect::<Vec<_>>(), 1, sr as u32);
}
