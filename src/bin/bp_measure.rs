//! Bell plates alone: a phrase to a WAV, and its load (LOAD=1: also of every 0.1 s and of the dearest 64 samples). Not part of the plugin.
//!
//!     cargo run --release --bin bp_measure -- out.wav beater=0 secs=8 hit=time,velocity,note cc64=time,value ...
//! note = the plate (0 = C2 .. 11 = B2); pos=0..1 (from there on); sr=48000; beater=N (a preset) or h, m, rc (hardness, mass in g, radius in mm);
//! any value of `bell_plate::Params`. dist=metres: as the plugin plays it from there, in stereo (reflections, balance; the presets, position, Humanize and `Params` as they are).
use percussion_core::keymap::Art;
use percussion_core::kind::{Beater, Kind};
use percussion_core::model::{Model, Stroke};
use percussion_core::bell_plate::{BellPlates, Params};
use percussion_core::module::SlotSettings;
use percussion_core::rack::{Event, Msg, Rack, RackSettings, MAX_SLOTS};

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

/// Through the rack: velocity, plate and beater of each stroke, and CC64. Left and right in turn.
fn in_the_hall(ev: &[(f64, f64, u8, Beater, f64)], dist: f64, sr: f64, n: usize) -> Vec<f32> {
    let k = Kind::BellPlates; let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((k, 0));
    let mut rack = Rack::new(&cfg, sr); let mut ss = [SlotSettings::default(); MAX_SLOTS];
    ss[0] = SlotSettings { base: k.default_base(), distance: dist, pan: k.default_pan(), position: k.default_position(), ..Default::default() };
    let (mut l, mut r, mut i) = (vec![0f32; n], vec![0f32; n], 0);
    for (b, (x, y)) in l.chunks_mut(64).zip(r.chunks_mut(64)).enumerate() {
        while i < ev.len() && ev[i].0 * sr < ((b + 1) * 64) as f64 {
            let e = ev[i]; let t = ((e.0 * sr) as usize).saturating_sub(b * 64) as u32; i += 1;
            if e.1 <= -2.0 { rack.push_event(Event { t, ch: 0, msg: Msg::Cc { cc: 64, value: ((-2.0 - e.1) / 127.0) as f32 } }); continue; }
            ss[0].beater = k.beaters().iter().position(|b| (b.mass_g, b.hardness) == (e.3.mass_g, e.3.hardness)).unwrap_or(0) as u8;
            rack.push_event(Event { t, ch: 0, msg: Msg::NoteOn { key: k.default_base() + e.2, vel: e.1 as f32 } });
        }
        rack.process(&RackSettings::default(), &ss, x, y);
    }
    l.into_iter().zip(r).flat_map(|(a, b)| [a, b]).collect()
}

fn main() {
    flush_denormals();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Params::default(); let (mut secs, mut pos, mut sr, mut dist) = (8.0, 0.5, 48000.0, -1.0);
    let mut b: Beater = Kind::BellPlates.beaters()[0];
    // time, velocity (<= -2: CC64), plate, beater, position
    let mut ev: Vec<(f64, f64, u8, Beater, f64)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "secs" => secs = x[0], "pos" => pos = x[0], "sr" => sr = x[0], "dist" => dist = x[0],
            "beater" => b = Kind::BellPlates.beaters()[x[0] as usize], "h" => b.hardness = x[0], "m" => b.mass_g = x[0], "rc" => b.radius_mm = x[0],
            "hit" => ev.push((x[0], x[1] / 127.0, x[2] as u8, b, pos)), "cc64" => ev.push((x[0], -2.0 - x[1], 0, b, pos)),
            _ => *(match k {
                "cord" => &mut p.cord, "base" => &mut p.base, "hand" => &mut p.hand, "hand_f" => &mut p.hand_f, "hand_t" => &mut p.hand_t, "speed" => &mut p.speed, "speed_e" => &mut p.speed_e,
                "vary" => &mut p.vary, "alpha" => &mut p.alpha, "lambda" => &mut p.lambda, "thump" => &mut p.thump, "gain" => &mut p.gain, _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = (secs * sr) as usize;
    if dist >= 0.0 { let o = in_the_hall(&ev, dist, sr, n); println!("peak {:.4}", o.iter().fold(0f32, |m, x| m.max(x.abs()))); return write(&a[0], &o, 2, sr); }
    let mut t = BellPlates::with(sr, p);
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now();
    // the load of every 0.1 s, and of the dearest 64 samples
    let (mut mark, mut part, mut slow, mut tenth) = (t0, t0, 0f64, vec![]);
    for s in 0..n {
        if s % 64 == 0 && s > 0 { let t = std::time::Instant::now(); slow = slow.max((t - part).as_secs_f64()); part = t; }
        if s % (sr as usize / 10) == 0 && s > 0 { let t = std::time::Instant::now(); tenth.push((t - mark).as_secs_f64() * 1000.0); mark = t; }
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i];
            if e.1 <= -2.0 { t.press((66.0 + e.1).max(0.0) / 64.0); } else { t.pick(e.2); t.strike(Stroke { art: Art::Hit, vel: e.1, in_roll: false, roll_interval: 0.0, position: e.4, beater: e.3, muffle: false, hand: false }); }
            i += 1;
        }
        o.push(t.tick() as f32);
    }
    if std::env::var("LOAD").is_ok() { println!("0.1 s: {}", tenth.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ")); println!("64 samples: {:.3} ms", slow * 1000.0); }
    println!("load {:.2} % of one core, peak {:.4}", 100.0 * t0.elapsed().as_secs_f64() / secs, o.iter().fold(0f32, |m, x| m.max(x.abs())));
    write(&a[0], &o, 1, sr);
}

/// 32-bit float WAV
fn write(path: &str, o: &[f32], ch: u16, sr: f64) {
    let mut w = vec![]; let len = (o.len() * 4) as u32; let frame = 4 * ch;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(ch.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * frame as u32).to_le_bytes()); w.extend(frame.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(path, w).unwrap();
}
