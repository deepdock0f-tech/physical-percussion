//! Sleigh bells alone: a phrase to a WAV, its load and the number of blows. Not part of the plugin.
//!
//!     cargo run --release --bin sb_measure -- out.wav secs=4 c=time,velocity (slap) f=... (snap) g=... (swing down) m=... (slap, hand round the bells)
//!     roll=start,length,first velocity,last,turns per second[,1 = upright (F#)] ... sr=48000
//! and any value of `sleigh::Params` (level=eight values in dB).
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};
use percussion_core::sleigh::{Params, Sleigh};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Params::default(); let (mut secs, mut sr) = (4.0, 48000.0);
    // time, velocity, later stroke of a roll, time to the next one, articulation
    let mut ev: Vec<(f64, f64, bool, f64, Art)> = vec![];
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "secs" => secs = x[0], "sr" => sr = x[0], "level" => p.level.copy_from_slice(&x),
            "c" => ev.push((x[0], x[1] / 127.0, false, 0.0, Art::Hit)), "m" => ev.push((x[0], x[1] / 127.0, false, 0.0, Art::Muted)),
            "f" => ev.push((x[0], x[1] / 127.0, false, 0.0, Art::Extra(0))), "g" => ev.push((x[0], x[1] / 127.0, false, 0.0, Art::Extra(1))),
            "roll" => { let n = (x[1] * x[4]) as usize; let mut at = x[0]; for i in 0..n { let u = i as f64 / n as f64; let d = (1.0 + 0.018 * ((i * 7919 % 101) as f64 / 50.0 - 1.0)) / x[4];
                ev.push((at, (x[2] + (x[3] - x[2]) * u) / 127.0, i > 0, d, if x.get(5) == Some(&1.0) { Art::Extra(0) } else { Art::Hit })); at += d; } }
            _ => *(match k { "arm" => &mut p.arm, "off" => &mut p.off, "slap" => &mut p.slap, "slap_t" => &mut p.slap_t, "slap_back" => &mut p.slap_back, "snap" => &mut p.snap, "snap_t" => &mut p.snap_t, "snap_back" => &mut p.snap_back,
                "swing" => &mut p.swing, "swing_t" => &mut p.swing_t, "rolla" => &mut p.roll, "roll_up" => &mut p.roll_up, "recoil" => &mut p.recoil, "sway" => &mut p.sway, "uneven" => &mut p.uneven, "narrow" => &mut p.narrow, "stir" => &mut p.stir, "stir_left" => &mut p.stir_left, "sudden" => &mut p.sudden, "soft" => &mut p.soft, "soft_roll" => &mut p.soft_roll, "strap" => &mut p.strap, "strap_sd" => &mut p.strap_sd, "strap_damp" => &mut p.strap_damp, "loss" => &mut p.loss, "loss_khz" => &mut p.loss_khz,
                "hand_loss" => &mut p.hand_loss, "rub" => &mut p.rub, "rolling" => &mut p.rolling, "back" => &mut p.back, _ => panic!("{k}?") }) = x[0],
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Sleigh::with(sr, p); let n = (secs * sr) as usize; let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now();
    for s in 0..n {
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            let e = ev[i]; i += 1;
            t.strike(Stroke { art: e.4, vel: e.1, in_roll: e.2, roll_interval: e.3, position: 0.5, beater: Kind::SleighBells.beaters()[0], muffle: false, hand: false });
        }
        o.push(t.tick() as f32);
    }
    let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
    println!("load {:.2} % of one core, {} blows, peak {:.4} ({:.1} dB at 1 m), silent at the end: {}", 100.0 * t0.elapsed().as_secs_f64() / secs, t.blows, peak, 20.0 * (peak / p.gain / 2e-5).log10(), t.is_silent());
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
