//! Mahler's hammer alone: blows to a WAV, its load, and how the mallet and the block move. Not part of the plugin.
//!
//!     cargo run --release --bin ham_measure -- out.wav size=0 beater=0 secs=2 hit=time,velocity damp=time ...
//! pos=0..1 (from there on); sr=48000; h, m, rc (hardness, mass in g, radius in mm); any field of `hammer::Params` by name; trace=1.
use percussion_core::hammer::{Hammer, Params};
use percussion_core::keymap::Art;
use percussion_core::kind::{Beater, Kind};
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
    let mut p = Params::default(); let (mut size, mut secs, mut pos, mut sr, mut trace) = (0u8, 2.0, 0.5, 48000.0, false);
    let mut b: Beater = Kind::Hammer.beaters()[0];
    // time, velocity (negative: the hand), beater, position
    let mut ev: Vec<(f64, f64, Beater, f64)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "size" => size = x[0] as u8, "secs" => secs = x[0], "pos" => pos = x[0], "sr" => sr = x[0], "trace" => trace = x[0] > 0.0,
            "beater" => b = Kind::Hammer.beaters()[x[0] as usize], "h" => b.hardness = x[0], "m" => b.mass_g = x[0], "rc" => b.radius_mm = x[0],
            "hit" => ev.push((x[0], x[1] / 127.0, b, pos)), "damp" => ev.push((x[0], -1.0, b, pos)),
            _ => *(match k {
                "speed" => &mut p.speed, "speed_e" => &mut p.speed_e, "vary" => &mut p.vary, "spread" => &mut p.spread, "slap" => &mut p.slap, "slap_t" => &mut p.slap_t, "alone" => &mut p.alone, "step" => &mut p.step, "pitch" => &mut p.pitch, "roll" => &mut p.roll, "crown" => &mut p.crown, "wood" => &mut p.wood, "lambda" => &mut p.lambda, "hands" => &mut p.hands,
                "seat_k" => &mut p.seat_k, "seat_loss" => &mut p.seat_loss, "catch" => &mut p.catch, "eta_box" => &mut p.eta_box, "eta_block" => &mut p.eta_block, "eta_fall" => &mut p.eta_fall, "edge_k" => &mut p.edge_k, "edge_loss" => &mut p.edge_loss,
                "eta_deck" => &mut p.eta_deck, "hand" => &mut p.hand, "gain" => &mut p.gain, _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Hammer::with(size, sr, p); let n = (secs * sr) as usize;
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now(); let (mut part, mut slow) = (t0, 0f64);
    let (mut blow, mut most) = (false, 0f64);
    for s in 0..n {
        if s % 64 == 0 && s > 0 { let t = std::time::Instant::now(); slow = slow.max((t - part).as_secs_f64()); part = t; }
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i];
            if e.1 < 0.0 { t.damp(); } else { t.strike(Stroke { art: Art::Hit, vel: e.1, in_roll: false, roll_interval: 0.0, position: e.3, beater: e.2, muffle: false, hand: false }); }
            i += 1;
        }
        o.push(t.tick() as f32);
        if trace {
            let (f, u, z) = t.look(); most = most.max(f);
            if (f > 0.0) != blow { blow = f > 0.0; println!("{:8.2} ms: mallet {} at {:.2} m/s, block {:.2} mm high{}", s as f64 / sr * 1e3, if blow { "lands" } else { "leaves" }, u, z * 1e3, if blow { String::new() } else { format!(", largest force {most:.0} N") }); if !blow { most = 0.0; } }
        }
    }
    let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
    println!("load {:.2} % of one core, dearest 64 samples {:.3} ms, peak {:.4} ({:.1} dB at 1 m), silent at the end: {}", 100.0 * t0.elapsed().as_secs_f64() / secs, slow * 1000.0, peak, 20.0 * (peak / p.gain / 2e-5).log10(), t.is_silent());
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
