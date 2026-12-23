//! Suspended cymbal alone: a phrase to a WAV, and its load. Not part of the plugin.
//!
//!     cargo run --release --bin cym_measure -- out.wav size=1 beater=1 secs=6 hit=0.1,100 roll=8,4,20,90,14 loss=0.6 ...
//! rub=start,length,1 rubber ball / 2 bow,strength; bow.press=.. ball.lean=..: fields of `cymbal::Friction`;
//! hit=time,velocity; roll=start,length,first velocity,last velocity,strokes per second[,power of the ramp]; damp=time; art=0 plain 1 muted
//! 2 bell 3 scrape 4 edge; pos=0..1; sr=48000; h, m, rc: a Custom beater; any field of `cymbal::Params`.
use percussion_core::cymbal::{Cymbal, Params};
use percussion_core::keymap::Art;
use percussion_core::kind::{Beater, Kind};
use percussion_core::model::{Hold, Model, Stroke};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut p, mut size, mut beater, mut secs, mut pos, mut art) = (Params::default(), 1u8, 0usize, 6.0, 0.5, Art::Hit);
    let mut sr = 48000.0;
    let mut up = f64::MAX; // the key of the scratch is released
    let mut custom: Option<Beater> = None;
    let mut rubs: Vec<(f64, Option<Hold>)> = vec![]; // in the order of time
    let mut ev: Vec<(f64, f64, f64)> = vec![]; // time, velocity (< 0: damp), roll interval
    for kv in &a[1..] {
        let (k, v) = kv.split_once('=').unwrap(); let x: Vec<f64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        match k {
            "sr" => sr = x[0], "size" => size = x[0] as u8, "beater" => beater = x[0] as usize, "secs" => secs = x[0], "pos" => pos = x[0],
            "art" => art = [Art::Hit, Art::Muted, Art::Extra(0), Art::Extra(1), Art::Extra(4)][x[0] as usize],
            "h" | "m" | "rc" => { let b = custom.get_or_insert(Kind::SuspCymbal.beaters()[beater]); match k { "h" => b.hardness = x[0], "m" => b.mass_g = x[0], _ => b.radius_mm = x[0] } }
            "hit" => ev.push((x[0], x[1] / 127.0, 0.0)), "damp" => ev.push((x[0], -1.0, 0.0)),
            "roll" => { let n = (x[1] * x[4]) as usize; for i in 0..n { let u = (i as f64 / n as f64).powf(x.get(5).copied().unwrap_or(1.0)); let j = 0.06 * 0.3 * ((i * 7919 % 101) as f64 / 50.0 - 1.0); ev.push((x[0] + (i as f64 + j.max(0.0)) / x[4], (x[2] + (x[3] - x[2]) * u) / 127.0, 1.0 / x[4])); } }
            "rub" => { rubs.push((x[0], Some(Hold { art: x[2] as u8, level: x[3] / 127.0 }))); rubs.push((x[0] + x[1], None)); }
            _ if k.starts_with("bow.") || k.starts_with("ball.") => {
                let (w, k) = k.split_once('.').unwrap(); let f = if w == "bow" { &mut p.bow } else { &mut p.ball };
                *(match k { "high" => &mut f.high, "low" => &mut f.low, "fall" => &mut f.fall, "lag" => &mut f.lag, "rough" => &mut f.rough, "press" => &mut f.press, "speed" => &mut f.speed, "rc" => &mut f.rc, "r" => &mut f.r, "travel" => &mut f.travel, "lean" => &mut f.lean, "m" => &mut f.m, "k" => &mut f.k, "d" => &mut f.d, "loud" => &mut f.loud, "rest" => &mut f.rest, "rise" => &mut f.rise, "wander" => &mut f.wander, "steady" => &mut f.steady, _ => panic!("{k}?") }) = x[0];
            }
            "stick_gain" => p.stick_gain = x[0], "stick_eta" => p.stick_eta = x[0], "stick_at" => p.stick_at = x[0], "edge_h" => p.edge_h = x[0], "edge_speed" => p.edge_speed = x[0], "scrape_v" => p.scrape_v = x[0], "scrape_imp" => p.scrape_imp = x[0], "scrape_rough" => p.scrape_rough = x[0], "scrape_t" => p.scrape_t = x[0], "bow_heard" => p.bow_heard = x[0], "finger" => p.finger = x[0], "bow_hz" => p.bow_hz = x[0], "loss" => p.loss = x[0], "loss_exp" => p.loss_exp = x[0], "split" => p.split = x[0], "mix" => p.mix = x[0], "wide" => p.wide = x[0], "flow" => p.flow = x[0],
            "flow_f" => p.flow_f = x[0], "hand" => p.hand = x[0], "hand_f" => p.hand_f = x[0], "cup_g" => p.cup_g = x[0], "cup_p" => p.cup_p = x[0], "cup_split" => p.cup_split = x[0], "cup_r" => p.cup_r = x[0], "edge_pure" => p.edge_pure = x[0], "edge_m" => p.edge_m = x[0], "edge_rc" => p.edge_rc = x[0], "edge_bite" => p.edge_bite = x[0], "edge_wood" => p.edge_wood = x[0], "edge_stay" => p.edge_stay = x[0], "edge_rub" => p.edge_rub = x[0], "cup_speed" => p.cup_speed = x[0], "cup_in" => p.cup_in = x[0], "cup_out" => p.cup_out = x[0], "bow_off" => p.bow_off = x[0], "mute" => p.mute = x[0], "mute_f" => p.mute_f = x[0], "scrape_give" => p.scrape_give = x[0], "ball_sway" => p.ball_sway = x[0], "ball_m" => p.ball_m = x[0], "ball_k" => p.ball_k = x[0], "ball_d" => p.ball_d = x[0], "ball_high" => p.ball_high = x[0], "ball_low" => p.ball_low = x[0], "ball_n" => p.ball_n = x[0], "ball_v" => p.ball_v = x[0], "ball_dig" => p.ball_dig = x[0], "ball_rough" => p.ball_rough = x[0], "ball_soft" => p.ball_soft = x[0], "ball_push" => p.ball_push = x[0], "ball_thud" => p.ball_thud = x[0], "tilt_m" => p.tilt_m = x[0], "tilt_hz" => p.tilt_hz = x[0], "tilt_d" => p.tilt_d = x[0], "hand_w" => p.hand_w = x[0], "hand_mix" => p.hand_mix = x[0], "edge_tilt" => p.edge_tilt = x[0], "edge_half" => p.edge_half = x[0], "grip" => p.grip = x[0], "grip_at" => p.grip_at = x[0], "scrape_step" => p.scrape_step = x[0], "flow_max" => p.flow_max = x[0], "top_hz" => p.top_hz = x[0], "g_max" => p.g_max = x[0], "gain" => p.gain = x[0], "apart" => p.hands_apart = x[0],
            "lift" => up = x[0],
            _ => panic!("{k}?"),
        }
    }
    let mut ri = 0;
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
     let mut c = Cymbal::with(size, sr, p); let n = (secs * sr) as usize;
    let b = custom.unwrap_or(Kind::SuspCymbal.beaters()[beater]);
    let (mut i, mut o) = (0, Vec::with_capacity(n)); let t0 = std::time::Instant::now();
    for s in 0..n {
        while i < ev.len() && ev[i].0 * sr <= s as f64 {
            if ev[i].1 < 0.0 { c.damp(); } else { c.strike(Stroke { art, vel: ev[i].1, in_roll: ev[i].2 > 0.0, roll_interval: ev[i].2, position: pos, beater: b, muffle: false, hand: false }); }
            i += 1;
        }
        while ri < rubs.len() && rubs[ri].0 * sr <= s as f64 { c.hold(rubs[ri].1); ri += 1; }
        if s as f64 >= up * sr { c.lift(); up = f64::MAX; }
        o.push(c.tick() as f32);
    }
    let el = t0.elapsed().as_secs_f64();
    println!("load {:.2} % of one core, peak {:.4}", 100.0 * el / secs, o.iter().fold(0f32, |m, x| m.max(x.abs())));
    let mut w = vec![]; let len = (o.len() * 4) as u32;
    w.extend(b"RIFF"); w.extend((36 + len).to_le_bytes()); w.extend(b"WAVEfmt "); w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(1u16.to_le_bytes());
    w.extend((sr as u32).to_le_bytes()); w.extend((sr as u32 * 4).to_le_bytes()); w.extend(4u16.to_le_bytes()); w.extend(32u16.to_le_bytes()); w.extend(b"data"); w.extend(len.to_le_bytes());
    for x in o { w.extend(x.to_le_bytes()); }
    std::fs::write(&a[0], w).unwrap();
}
