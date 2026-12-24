//! Woodblock alone: a phrase to a WAV, and its load. Not part of the plugin.
//!
//!     cargo run --release --bin wb_measure -- out.wav size=2 beater=0 secs=4 hit=time,velocity low=time,velocity roll=start,length,first velocity,last,strokes per second damp=time ...
//! pos=0..1 (from there on); sr=48000; beater=N (a preset) or h, m, rc (hardness, mass in g, radius in mm); speed, speed_e, rollv, vary, lambda, tiny_v, hand (`woodblock::Params`).
use percussion_core::keymap::Art;
use percussion_core::kind::{Beater, Kind};
use percussion_core::model::{Model, Stroke};
use percussion_core::woodblock::{Params, Woodblocks};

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
    let mut p = Params::default(); let (mut size, mut secs, mut pos, mut sr) = (2u8, 4.0, 0.5, 48000.0);
    let mut b: Beater = Kind::Woodblocks.beaters()[0];
    // time, velocity (negative: the hand), later stroke of a roll, articulation, beater, position
    let mut ev: Vec<(f64, f64, bool, Art, Beater, f64)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "size" => size = x[0] as u8, "secs" => secs = x[0], "pos" => pos = x[0], "sr" => sr = x[0],
            "beater" => b = Kind::Woodblocks.beaters()[x[0] as usize], "h" => b.hardness = x[0], "m" => b.mass_g = x[0], "rc" => b.radius_mm = x[0],
            "hit" => ev.push((x[0], x[1] / 127.0, false, Art::Hit, b, pos)), "low" => ev.push((x[0], x[1] / 127.0, false, Art::Extra(0), b, pos)), "damp" => ev.push((x[0], -1.0, false, Art::Hit, b, pos)),
            "roll" => { let n = (x[1] * x[4]) as usize; for i in 0..n { let u = i as f64 / n as f64; let j = 0.03 * ((i * 7919 % 101) as f64 / 50.0 - 1.0);
                ev.push((x[0] + (i as f64 + j.max(0.0)) / x[4], (x[2] + (x[3] - x[2]) * u) / 127.0, i > 0, Art::Hit, b, pos)); } }
            _ => *(match k { "speed" => &mut p.speed, "speed_e" => &mut p.speed_e, "rollv" => &mut p.roll, "vary" => &mut p.vary, "lambda" => &mut p.lambda, "tiny_v" => &mut p.tiny_v, "hand" => &mut p.hand, _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Woodblocks::with(size, sr, p); let n = (secs * sr) as usize;
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now(); let (mut part, mut slow) = (t0, 0f64);
    for s in 0..n {
        if s % 64 == 0 && s > 0 { let t = std::time::Instant::now(); slow = slow.max((t - part).as_secs_f64()); part = t; }
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i];
            if e.1 < 0.0 { t.damp(); } else { t.strike(Stroke { art: e.3, vel: e.1, in_roll: e.2, roll_interval: 0.0, position: e.5, beater: e.4, muffle: false, hand: false }); }
            i += 1;
        }
        o.push(t.tick() as f32);
    }
    let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
    println!("load {:.2} % of one core, dearest 64 samples {:.3} ms, peak {:.4} ({:.1} dB at 1 m)", 100.0 * t0.elapsed().as_secs_f64() / secs, slow * 1000.0, peak, 20.0 * (peak / p.gain / 2e-5).log10());
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
