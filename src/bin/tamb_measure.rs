//! Tambourine alone: a phrase to a WAV, its load and the number of blows. Not part of the plugin.
//!
//!     cargo run --release --bin tamb_measure -- out.wav size=0 secs=4 c=time,velocity[,position[,beater]] (struck) m=... (with the palm on the head) a=... (on the hand that holds it)
//!     shake=start,length,first velocity,last,turns per second  thumb=start,length,first velocity,last ... sr=48000
//!     hand0=hardness,mass (g),radius (mm) of the first beater
//! and any value of `tambourine::Params`.
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Hold, Model, Stroke};
use percussion_core::tambourine::{Params, Tambourine};

#[derive(Clone, Copy)]
enum Do { Strike(Stroke), Hold(f64), Lift }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Params::default(); let (mut secs, mut sr, mut size) = (4.0, 48000.0, 0u8); let mut ev: Vec<(f64, Do)> = vec![]; let mut hand = Kind::Tambourine.beaters()[0];
    for kv in &a[1..] { if let Some(v) = kv.strip_prefix("hand0=") { let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect(); hand.hardness = x[0]; hand.mass_g = x[1]; hand.radius_mm = x[2]; } }
    let st = |art, vel: f64, in_roll, roll_interval, position, b: usize| Stroke { art, vel: vel / 127.0, in_roll, roll_interval, position, beater: if b == 0 { hand } else { Kind::Tambourine.beaters()[b] }, muffle: false, hand: false };
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect(); let o = |i: usize, d: f64| x.get(i).copied().unwrap_or(d);
        macro_rules! set { ($($n:ident),*) => { match k { $(stringify!($n) => p.$n = x[0],)* _ => panic!("{k}?") } } }
        match k {
            "hand0" => {}
            "level" => p.level.copy_from_slice(&x),
            "secs" => secs = x[0], "sr" => sr = x[0], "size" => size = x[0] as u8,
            "c" | "m" | "a" => ev.push((x[0], Do::Strike(st(match k { "c" => Art::Hit, "m" => Art::Muted, _ => Art::Extra(2) }, x[1], false, 0.0, o(2, 0.5), o(3, 0.0) as usize)))),
            "shakes" => { let n = (x[1] * x[4]) as usize; let mut at = x[0]; for i in 0..n { let u = i as f64 / n as f64; let d = (1.0 + 0.018 * ((i * 7919 % 101) as f64 / 50.0 - 1.0)) / x[4];
                ev.push((at, Do::Strike(st(Art::Hit, x[2] + (x[3] - x[2]) * u, i > 0, d, 0.5, 0)))); at += d; } }
            "thumbs" => { for i in 0..20 { let u = i as f64 / 20.0; ev.push((x[0] + x[1] * u, Do::Hold((x[2] + (x[3] - x[2]) * u) / 127.0))); } ev.push((x[0] + x[1], Do::Lift)); }
            _ => set!(play, slots, back, back_wood, drag, slow, press_s, touch, touch_wood, loss, loss_khz, lying, apart, spread, air, air_loss, air_level, choke, jingles, head, head_loss, head_damp, hold, hold_damp, hand, lean, speed, soft,
                shake, push, nod, elbow, pin, soft_shake, uneven, thumb, thumb_uneven, thumb_force, thumb_t, thumb_rub, soft_thumb, slip, knock, knock_t, arm, soft_knock, bend, bend_damp, leak, odd, pad, palm, palm_hold, gain),
        }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut t = Tambourine::with(size, sr, p); let n = (secs * sr) as usize; let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now();
    for s in 0..n {
        while i < ev.len() && ev[i].0 * sr <= s as f64 { match ev[i].1 { Do::Strike(s) => t.strike(s), Do::Hold(l) => t.hold(Some(Hold { art: 0, level: l })), Do::Lift => t.hold(None) } i += 1; }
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
