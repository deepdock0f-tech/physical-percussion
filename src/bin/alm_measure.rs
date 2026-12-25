//! Almglocken alone: a phrase to a WAV, its load and the number of blows. Not part of the plugin.
//!
//!     cargo run --release --bin alm_measure -- out.wav secs=20 size=1 c=time,velocity ... herd=start,length,level at the start,level at the end one=time,bell (0 the largest),m/s ... sr=48000
//! and any value of `almglocken::Params`.
use percussion_core::almglocken::{Almglocken, Params};
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Hold, Model, Stroke};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut p = Params::default(); let (mut secs, mut sr, mut size) = (20.0, 48000.0, 1u8); let (mut c, mut one, mut herd) = (vec![], vec![], vec![]);
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "secs" => secs = x[0], "sr" => sr = x[0], "size" => size = x[0] as u8, "c" => c.push((x[0], x[1] / 127.0)), "one" => one.push((x[0], x[1] as usize, x[2])), "herd" => herd.push((x[0], x[1], x[2] / 127.0, x[3] / 127.0)),
            _ => *(match k { "loss" => &mut p.loss, "loss_khz" => &mut p.loss_khz, "clapper" => &mut p.clapper, "length" => &mut p.length, "face" => &mut p.face, "hard" => &mut p.hard, "lambda" => &mut p.lambda, "strap" => &mut p.strap, "sway_loss" => &mut p.sway_loss, "clapper_loss" => &mut p.clapper_loss,
                "speed" => &mut p.speed, "speed_e" => &mut p.speed_e, "stir" => &mut p.stir, "stir_e" => &mut p.stir_e, "half" => &mut p.half, "turns" => &mut p.turns, "every" => &mut p.every, "every_soft" => &mut p.every_soft, "mood" => &mut p.mood, "mood_t" => &mut p.mood_t, _ => panic!("{k}?") }) = x[0],
        }
    }
    let mut t = Almglocken::with(size, sr, p); let n = (secs * sr) as usize; let mut o = Vec::with_capacity(n); let t0 = std::time::Instant::now(); let mut seen = 0; let mut times = vec![];
    for s in 0..n {
        let now = |x: f64| (x * sr) as usize == s;
        for &(x, v) in &c { if now(x) { t.strike(Stroke { art: Art::Hit, vel: v, in_roll: false, roll_interval: 0.0, position: 0.5, beater: Kind::Almglocken.beaters()[0], muffle: false, hand: false }); } }
        for &(x, i, v) in &one { if now(x) { t.single(i, v); } }
        for &(x, len, l0, l1) in &herd {
            let u = (s as f64 / sr - x) / len; if now(x + len) { t.hold(None); } else if u >= 0.0 && u < 1.0 && (now(x) || s % 480 == 0) { t.hold(Some(Hold { art: Hold::ROLL, level: l0 + (l1 - l0) * u })); }
        }
        o.push(t.tick() as f32); if t.blows() != seen { seen = t.blows(); times.push(s as f64 / sr); }
    }
    let peak = o.iter().fold(0f32, |m, x| m.max(x.abs())) as f64;
    println!("load {:.2} % of one core, {} blows, peak {:.4} ({:.1} dB at 1 m), silent at the end: {}", 100.0 * t0.elapsed().as_secs_f64() / secs, seen, peak, 20.0 * (peak / p.gain / 2e-5).log10(), t.is_silent());
    if times.len() < 40 { println!("{times:.3?}"); }
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
