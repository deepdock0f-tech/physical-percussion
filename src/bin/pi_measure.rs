//! Piatti: one crash to a WAV and its numbers. Not part of the plugin.
//!
//!     cargo run --release --bin pi_measure -- out.wav size=0 vel=100 secs=3 [secco=0.3] [roll=start,length,strength[,strength at the end]] [field=value ...]
use percussion_core::piatti::{Params, Piatti};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut brush = 0.0; // velocity 0..127: a brush instead of the crash
    let mut roll: Option<(f64, f64, f64, f64)> = None; // start, length (s), strength 0..127 at the start and at the end
    let (mut p, mut size, mut vel, mut secs, mut secco, mut sr) = (Params::default(), 0u8, 100.0, 3.0, None, 48000.0);
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap();
        if k == "roll" { let q: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect(); roll = Some((q[0], q[1], q[2], *q.get(3).unwrap_or(&q[2]))); continue; }
        let x: f64 = v.parse().unwrap();
        *(match k {
            "brush" => { brush = x; continue } "size" => { size = x as u8; continue } "vel" => { vel = x; continue } "secs" => { secs = x; continue } "secco" => { secco = Some(x); continue } "sr" => { sr = x; continue }
            "tune" => &mut p.tune, "offset" => &mut p.offset, "bow" => &mut p.bow, "k" => &mut p.k, "lambda" => &mut p.lambda, "rc" => &mut p.rc, "v0" => &mut p.v0, "v1" => &mut p.v1,
            "tilt" => &mut p.tilt, "twist" => &mut p.twist, "hand_k" => &mut p.hand_k, "hand_d" => &mut p.hand_d, "hand_t" => &mut p.hand_t, "knuckle" => &mut p.knuckle, "strap" => &mut p.strap, "kiss_v" => &mut p.kiss_v, "dwell_v" => &mut p.dwell_v, "tilt_v" => &mut p.tilt_v, "kiss" => &mut p.kiss, "dwell" => &mut p.dwell, "part" => &mut p.part,
            "slide" => &mut p.slide, "groove" => &mut p.groove, "rough" => &mut p.rough,
            "roll_hold" => &mut p.roll_hold, "roll_follow" => &mut p.roll_follow, "roll_begin" => &mut p.roll_begin, "roll_even" => &mut p.roll_even, "roll_press_max" => &mut p.roll_press_max, "roll_slide_max" => &mut p.roll_slide_max, "brush_t0" => &mut p.brush_t0, "brush_t1" => &mut p.brush_t1, "brush_way" => &mut p.brush_way, "brush_press" => &mut p.brush_press, "brush_hold" => &mut p.brush_hold, "brush_lean" => &mut p.brush_lean, "brush_groove" => &mut p.brush_groove, "brush_rough" => &mut p.brush_rough,
            "roll_lean" => &mut p.roll_lean, "roll_turn" => &mut p.roll_turn, "roll_press" => &mut p.roll_press, "roll_slide" => &mut p.roll_slide, "roll_sway" => &mut p.roll_sway, "roll_rough" => &mut p.roll_rough,
            "flow" => &mut p.plate.flow, "flow_f" => &mut p.plate.flow_f, "flow_max" => &mut p.plate.flow_max, "loss" => &mut p.plate.loss, "loss_exp" => &mut p.plate.loss_exp, "g_max" => &mut p.plate.g_max, "mix" => &mut p.plate.mix, "hand" => &mut p.plate.hand, "gain" => &mut p.plate.gain,
            _ => panic!("{k}?"),
        }) = x;
    }
    let mut c = Piatti::with(size, sr, p); if brush > 0.0 { c.brush(brush / 127.0); } else if vel > 0.0 { c.crash(vel / 127.0, secco); }
    let n = (secs * sr) as usize; let mut o = Vec::with_capacity(n); let e0 = c.energy(); let mut top = 0f64; let mut busy = 0.0; let t0 = std::time::Instant::now();
    for i in 0..n {
        if let Some((a, l, v, w)) = roll { let t = i as f64 / sr - a; if i == (a * sr) as usize || w != v && i % 480 == 0 && t > 0.0 && t < l { c.roll(Some((v + (w - v) * (t / l).clamp(0.0, 1.0)) / 127.0)); } if i == ((a + l) * sr) as usize { c.roll(None); } }
        o.push(c.tick() as f32); if i % 64 == 0 { top = top.max(c.energy().0); } if i == (0.1 * sr) as usize { busy = t0.elapsed().as_secs_f64() / 0.1; } }
    println!("{:?}", c.stat);
    println!("wholes at the start {:.4} J, vibration at most {:.4} J; load: first 0.1 s {:.0} %, all {:.1} %; peak {:.3}", e0.1, top, 100.0 * busy, 100.0 * t0.elapsed().as_secs_f64() / secs, o.iter().fold(0f32, |m, x| m.max(x.abs())));
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
