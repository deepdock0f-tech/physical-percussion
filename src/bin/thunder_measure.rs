//! Thunder sheet alone: a phrase to a WAV, and its load. Not part of the plugin.
//!
//!     cargo run --release --bin thunder_measure -- out.wav size=0 secs=8 hit=0.1,100 roll=start,length,velocity cc=time,value ...
//! dist=8: played in a slot of the rack (C, C#, CC11, CC64), stereo, at this distance (m), with the plugin's level.
//! mallet=start,length,energy: a roll of soft mallets that swells and fades (J a stroke), to compare the sheet alone.
//! sr=48000; TRACE=1: energy, bend and the hands' place every 50 ms; any value of `thunder::params` by its name.
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Hold, Model, Stroke};
use percussion_core::module::SlotSettings;
use percussion_core::rack::{Event, Msg, Rack, RackSettings, MAX_SLOTS};
use percussion_core::thunder::{params, Thunder};

/// Denormals to zero, as in the plugin (see rack_load.rs).
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let mut csr = 0u32;
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr);
        csr |= 1 << 15;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &csr);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr);
        fpcr |= 1 << 24;
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr);
    }
}

fn main() {
    flush_denormals();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().find_map(|s| s.strip_prefix(&format!("{k}=")).map(|v| v.parse::<f64>().unwrap()));
    let size = get("size").unwrap_or(0.0) as u8; let sr = get("sr").unwrap_or(48000.0); let secs = get("secs").unwrap_or(6.0);
    let mut p = params(size);
    macro_rules! set { ($($f:ident)*) => { $( if let Some(v) = get(stringify!($f)) { p.$f = v; } )* } }
    if let Some(v) = get("size_m") { p.size = v; }
    if let Some(v) = get("across") { p.across = v as usize; }
    set!(width length thick bar grip reach reach_p rate rate_up arm_k arm_d arm_m rise fall uneven brake twist start jerk once fold share snap spread yield_at shift bang rattle edge unlike decades chain delay fork least rest curl dent patch glow broad apart stay wander flow4 flow3 flow2 far loss steep drag leak low_hz top_hz gain);
    // (sample, what, value)
    let mut ev: Vec<(usize, u8, f64)> = vec![]; let at = |t: f64| (t * sr) as usize;
    for s in &a { if let Some((k, v)) = s.split_once('=') {
        let v: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        match k { "hit" => ev.push((at(v[0]), 0, v[1])), "roll" => { ev.push((at(v[0]), 1, v[2])); ev.push((at(v[0] + v[1]), 2, 0.0)); } "cc" => ev.push((at(v[0]), 1, v[1])), "mallet" => for i in 0..(v[1] * 12.0) as usize { let u = i as f64 / (v[1] * 12.0); ev.push((at(v[0] + i as f64 / 12.0), 4, v[2] * (std::f64::consts::PI * u).sin().powi(4))); }, "damp" => ev.push((at(v[0]), 3, 0.0)), _ => {} }
    } }
    if let Some(d) = get("dist") {
        let k = Kind::ThunderSheet; let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((k, size)); let mut rack = Rack::new(&cfg, sr);
        let mut ss = [SlotSettings::default(); MAX_SLOTS]; ss[0].distance = d; ss[0].pan = k.default_pan();
        let n = at(secs); let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]); let mut held = false;
        ev.sort_by_key(|e| e.0);
        for (i, (l, r)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
            for e in ev.iter().filter(|e| e.0 / 64 == i) {
                let (t, v) = ((e.0 % 64) as u32, (e.2 / 127.0) as f32); let mut send = |msg| rack.push_event(Event { t, ch: 0, msg });
                match e.1 {
                    0 => { send(Msg::NoteOn { key: 24, vel: v }); send(Msg::NoteOff { key: 24 }); }
                    1 if held => send(Msg::Cc { cc: 11, value: v }),
                    1 => { held = true; send(Msg::NoteOn { key: 25, vel: v }); }
                    2 => { held = false; send(Msg::NoteOff { key: 25 }); }
                    _ => { send(Msg::Cc { cc: 64, value: 0.0 }); send(Msg::Cc { cc: 64, value: 1.0 }); }
                }
            }
            rack.process(&RackSettings::default(), &ss, l, r);
        }
        let x: Vec<f64> = l.iter().zip(&r).flat_map(|(a, b)| [*a as f64, *b as f64]).collect();
        println!("peak {:.1} dBFS", 20.0 * x.iter().fold(0f64, |m, x| m.max(x.abs())).log10());
        if let Some(path) = a.iter().find(|s| s.ends_with(".wav")) { write(path, &x, sr as u32, 2); }
        return;
    }
    let mut t = Thunder::with(sr, p, size); let trace = std::env::var("TRACE").is_ok();
    let start = std::time::Instant::now(); let n = at(secs); let mut x = Vec::with_capacity(n);
    for i in 0..n {
        for e in ev.iter().filter(|e| e.0 == i) { let l = e.2 / 127.0; match e.1 {
            0 => t.strike(Stroke { art: Art::Hit, vel: l, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Tamtam.beaters()[0], muffle: false, hand: false }),
            1 => t.hold(Some(Hold { art: Hold::ROLL, level: l })), 2 => t.hold(None), 4 => t.mallet(e.2), _ => t.damp() } }
        if trace && i % 2400 == 0 { let s = t.state(); println!("{:.2} E {:.2e} J, bend {:.2} /m, hand {:+.3} m", i as f64 / sr, s.0, s.1, s.2); }
        x.push(t.tick());
    }
    let took = start.elapsed().as_secs_f64(); let peak = x.iter().fold(0f64, |m, x| m.max(x.abs()));
    println!("{} modes, load {:.1} %, peak {:.1} dBFS ({:.1} dB SPL at 1 m)", t.modes(), 100.0 * took / secs, 20.0 * peak.log10(), 20.0 * (peak / 0.0141 / 2e-5).log10());
    if let Some(path) = a.iter().find(|s| s.ends_with(".wav")) { write(path, &x, sr as u32, 1); }
}

/// 32-bit float
fn write(path: &str, x: &[f64], sr: u32, ch: u16) {
    let n = (x.len() * 4) as u32; let mut b: Vec<u8> = Vec::with_capacity(n as usize + 44);
    b.extend(b"RIFF"); b.extend((36 + n).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(3u16.to_le_bytes()); b.extend(ch.to_le_bytes());
    b.extend(sr.to_le_bytes()); b.extend((sr * 4 * ch as u32).to_le_bytes()); b.extend((4 * ch).to_le_bytes()); b.extend(32u16.to_le_bytes()); b.extend(b"data"); b.extend(n.to_le_bytes());
    for v in x { b.extend((*v as f32).to_le_bytes()); }
    std::fs::write(path, b).unwrap();
}
