//! Tam-tam alone: a phrase to a WAV, and its load (LOAD=1: also of every 0.1 s and of the dearest 64 samples). Not part of the plugin.
//!
//!     cargo run --release --bin tt_measure -- out.wav size=1 h=0.4 m=500 rc=50 secs=8 hit=0.1,100 roll=start,length,first velocity,last,strokes per second[,power] scratch=time,velocity[,release] damp=time cc64=time,value ...
//! pos=0..1; sr=48000; beater=N (a preset) or h, m, rc (hardness, mass in g, radius in mm); any value of `tamtam::params`.
use percussion_core::keymap::Art;
use percussion_core::kind::{Beater, Kind};
use percussion_core::model::{Model, Stroke};
use percussion_core::tamtam::{params, Tamtam};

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
    let mut p = params(); let (mut size, mut secs, mut pos, mut sr, art) = (1u8, 8.0, 0.5, 48000.0, Art::Hit);
    let mut b: Beater = Kind::Tamtam.beaters()[0];
    // time, velocity (< 0: damp; NaN: the key of the scratch goes up), roll interval, articulation, beater
    let mut ev: Vec<(f64, f64, f64, Art, Beater)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "size" => size = x[0] as u8, "secs" => secs = x[0], "pos" => pos = x[0], "sr" => sr = x[0],
            "beater" => b = Kind::Tamtam.beaters()[x[0] as usize], "h" => b.hardness = x[0], "m" => b.mass_g = x[0], "rc" => b.radius_mm = x[0],
            "hit" => ev.push((x[0], x[1] / 127.0, 0.0, art, b)), "damp" => ev.push((x[0], -1.0, 0.0, art, b)), "cc64" => ev.push((x[0], -2.0 - x[1], 0.0, art, b)),
            "scratch" => { ev.push((x[0], x[1] / 127.0, 0.0, Art::Extra(1), b)); if x.len() > 2 { ev.push((x[2], f64::NAN, 0.0, art, b)); } }
            "roll" => { let n = (x[1] * x[4]) as usize; for i in 0..n { let u = (i as f64 / n as f64).powf(x.get(5).copied().unwrap_or(1.0)); let j = 0.02 * ((i * 7919 % 101) as f64 / 50.0 - 1.0); ev.push((x[0] + (i as f64 + j.max(0.0)) / x[4], (x[2] + (x[3] - x[2]) * u) / 127.0, 1.0 / x[4], art, b)); } }
            "spot0" => p.spot.as_mut().unwrap()[0] = x[0], "spot" => p.spot.as_mut().unwrap()[1] = x[0], "spot1" => p.spot.as_mut().unwrap()[2] = x[0],
            _ => *(match k {
                "loss" => &mut p.loss, "loss_exp" => &mut p.loss_exp, "split" => &mut p.split, "split_even" => &mut p.split_even, "uneven" => &mut p.uneven, "mix" => &mut p.mix, "mix_low" => &mut p.mix_low, "wide" => &mut p.wide, "g_max" => &mut p.g_max,
                "flow" => &mut p.flow, "flow_f" => &mut p.flow_f, "flow4" => &mut p.flow4, "flow_max" => &mut p.flow_max, "hand" => &mut p.hand, "hand_f" => &mut p.hand_f, "hand_mix" => &mut p.hand_mix,
                "hand_min" => &mut p.hand_min, "hand_w" => &mut p.hand_w, "mute" => &mut p.mute, "mute_f" => &mut p.mute_f, "top_hz" => &mut p.top_hz, "gain" => &mut p.gain, "apart" => &mut p.hands_apart,
                "scrape_v" => &mut p.scrape_v, "scrape_imp" => &mut p.scrape_imp, "scrape_rough" => &mut p.scrape_rough, "scrape_step" => &mut p.scrape_step, "scrape_t" => &mut p.scrape_t,
                "scrape_give" => &mut p.scrape_give, "scrape_from" => &mut p.scrape_from, "scrape_to" => &mut p.scrape_to, "scrape_in" => &mut p.scrape_in, "scrape_fade" => &mut p.scrape_fade,
                _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Tamtam::with(size, sr, p); let n = (secs * sr) as usize;
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now();
    // the load of every 0.1 s, and of the dearest 64 samples
    let (mut mark, mut part, mut slow, mut tenth) = (t0, t0, 0f64, vec![]);
    for s in 0..n {
        if s % 64 == 0 && s > 0 { let t = std::time::Instant::now(); slow = slow.max((t - part).as_secs_f64()); part = t; }
        if s % (sr as usize / 10) == 0 && s > 0 { let t = std::time::Instant::now(); tenth.push((t - mark).as_secs_f64() * 1000.0); mark = t; }
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i];
            if e.1.is_nan() { t.lift(); } else if e.1 <= -2.0 { t.press((66.0 + e.1).max(0.0) / 64.0); } else if e.1 < 0.0 { t.damp(); }
            else { t.strike(Stroke { art: e.3, vel: e.1, in_roll: e.2 > 0.0, roll_interval: e.2, position: pos, beater: e.4, muffle: false, hand: false }); }
            i += 1;
        }
        o.push(t.tick() as f32);
    }
    if std::env::var("LOAD").is_ok() { println!("0.1 s: {}", tenth.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(" ")); println!("64 samples: {:.3} ms", slow * 1000.0); }
    println!("load {:.2} % of one core, peak {:.4}", 100.0 * t0.elapsed().as_secs_f64() / secs, o.iter().fold(0f32, |m, x| m.max(x.abs())));
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
