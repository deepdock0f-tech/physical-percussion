//! Castanets alone: a phrase to a WAV, and its load. Not part of the plugin.
//!
//!     cargo run --release --bin cast_measure -- out.wav secs=4 c=time,velocity f=... g=... a=... m=... (C with the fingers on the cups) roll=start,length,first velocity,last,strokes per second[,key 0 C 1 F 2 G 3 A] ...
//! spread=0..127 (CC23; from there on); sr=48000; speed, speed_e, rollv, free_speed, slow, vary, cup, cup_loss, back_free, back_after, other_gap, other_speed, and thigh= / free= / back=gap mm,k,loss,press,tilt (`castanets::Params`).
use percussion_core::keymap::Art;
use percussion_core::castanets::{Castanets, Closing, Params};
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};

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
    let mut p = Params::default(); let (mut secs, mut sr, mut spread) = (4.0, 48000.0, 38.0);
    let key = |i: usize| [Art::Hit, Art::Extra(0), Art::Extra(1), Art::Extra(2)][i];
    // time, velocity, later stroke of a roll, time to the next one, articulation, hands apart
    let mut ev: Vec<(f64, f64, bool, f64, Art, f64)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let closing = || Closing { gap: x[0] * 1e-3, k: x[1], loss: x[2], press: x[3], tilt: x[4] };
        match k {
            "secs" => secs = x[0], "sr" => sr = x[0], "spread" => spread = x[0],
            "m" => ev.push((x[0], x[1] / 127.0, false, 0.0, Art::Muted, spread)),
            "c" | "f" | "g" | "a" => ev.push((x[0], x[1] / 127.0, false, 0.0, key("cfga".find(k).unwrap()), spread)),
            "roll" => { let n = (x[1] * x[4]) as usize; let mut at = x[0]; for i in 0..n { let u = i as f64 / n as f64; at += if i == 0 { 0.0 } else { (1.0 + 0.018 * ((i * 7919 % 101) as f64 / 50.0 - 1.0)) / x[4] };
                ev.push((at, (x[2] + (x[3] - x[2]) * u) / 127.0, i > 0, 1.0 / x[4], key(x.get(5).map_or(0, |k| *k as usize)), spread)); } }
            "settle" => for i in 0..4 { p.turns[i].settle = x[i]; }, "hard" => for i in 0..4 { p.turns[i].hard = x[i]; },
            "thigh" => p.thigh = closing(), "held" => p.held = closing(), "free" => p.free = closing(), "back" => p.back = closing(),
            _ => *(match k { "speed" => &mut p.speed, "speed_e" => &mut p.speed_e, "rollv" => &mut p.roll, "vary" => &mut p.vary, "back_free" => &mut p.back_free, "settle_after" => &mut p.settle_after, "settle_k" => &mut p.settle_k, "settle_loss" => &mut p.settle_loss, "back_e" => &mut p.back_e, "back_after" => &mut p.back_after,
                "free_speed" => &mut p.free_speed, "slow" => &mut p.slow, "cup" => &mut p.cup, "cup_loss" => &mut p.cup_loss, "other_gap" => &mut p.other_gap, "other_speed" => &mut p.other_speed, _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Castanets::with(sr, p); let n = (secs * sr) as usize;
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now(); let (mut part, mut slow) = (t0, 0f64);
    for s in 0..n {
        if s % 64 == 0 && s > 0 { let t = std::time::Instant::now(); slow = slow.max((t - part).as_secs_f64()); part = t; }
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i];
            t.set_spread(e.5 / 127.0); t.strike(Stroke { art: e.4, vel: e.1, in_roll: e.2, roll_interval: e.3, position: 0.5, beater: Kind::Castanets.beaters()[0], muffle: false, hand: false });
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
