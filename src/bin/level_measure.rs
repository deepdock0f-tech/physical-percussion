//! How loud each instrument is next to the others, as the plugin plays it (docs/LEVELS.md): one instrument at a time
//! through the rack at its default size, beater, place and distance.
//!
//! `cargo run --release --bin level_measure -- [vel=100] [dist=8] [flat=1] [all=1]`
//! flat=1: without the balance between the instruments (`Kind::balance_db`); all=1: every size and beater, plain stroke only.
//! Columns: peak (dBFS, louder channel), the loudest 400 ms (LUFS, BS.1770 K weighting, both channels), the loudest 125 ms.
use percussion_core::kind::{Kind, ALL};
use percussion_core::module::SlotSettings;
use percussion_core::rack::{Event, Msg, Rack, RackSettings, CC_ROLL_DYN, MAX_SLOTS};

const SR: f64 = 48000.0;

/// The two K-weighting filters of ITU-R BS.1770 at 48 kHz.
fn k_weight(x: &[f32]) -> Vec<f64> {
    let mut y: Vec<f64> = x.iter().map(|&v| v as f64).collect();
    for (b, a) in [([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]),
                   ([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621])] {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for v in y.iter_mut() {
            let o = b[0] * *v + b[1] * x1 + b[2] * x2 - a[0] * y1 - a[1] * y2;
            x2 = x1; x1 = *v; y2 = y1; y1 = o; *v = o;
        }
    }
    y
}

fn loudest(l: &[f64], r: &[f64], secs: f64) -> f64 {
    let n = (secs * SR) as usize;
    let (mut sum, mut top) = (0.0f64, 0.0f64);
    for i in 0..l.len() {
        sum += l[i] * l[i] + r[i] * r[i];
        if i >= n { sum -= l[i - n] * l[i - n] + r[i - n] * r[i - n]; }
        top = top.max(sum);
    }
    -0.691 + 10.0 * (top / n as f64).max(1e-20).log10()
}

struct Take { peak: f64, lufs: f64, fast: f64 }

fn take(kind: Kind, size: u8, beater: u8, key: u8, vel: f32, dist: f64, flat: bool) -> Take {
    let mut cfg = [None; MAX_SLOTS];
    cfg[0] = Some((kind, size));
    let mut rack = Rack::new(&cfg, SR);
    let mut ss = [SlotSettings::default(); MAX_SLOTS];
    ss[0] = SlotSettings {
        distance: dist, humanize: 0.0, pan: kind.default_pan(), position: kind.default_position(), base: kind.default_base(), roll_rate: kind.default_roll_rate(),
        mute: 127, beater, gain: if flat { 10f64.powf(-kind.balance_db() / 20.0) } else { 1.0 }, ..Default::default()
    };
    rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: CC_ROLL_DYN, value: vel / 127.0 } });
    rack.push_event(Event { t: 480, ch: 0, msg: Msg::NoteOn { key: kind.default_base() + key, vel: vel / 127.0 } });
    let n = (4.0 * SR) as usize;
    let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
    for (x, y) in l.chunks_mut(256).zip(r.chunks_mut(256)) { rack.process(&RackSettings::default(), &ss, x, y); }
    let pk = l.iter().chain(&r).fold(0f32, |m, v| m.max(v.abs())) as f64;
    let (l, r) = (k_weight(&l), k_weight(&r));
    Take { peak: 20.0 * pk.max(1e-9).log10(), lufs: loudest(&l, &r, 0.4), fast: loudest(&l, &r, 0.125) }
}

fn main() {
    let arg = |k: &str, d: f64| std::env::args().find_map(|a| a.strip_prefix(&format!("{k}=")).and_then(|v| v.parse().ok())).unwrap_or(d);
    let (vel, dist, flat, all) = (arg("vel", 100.0) as f32, arg("dist", 8.0), arg("flat", 0.0) > 0.5, arg("all", 0.0) > 0.5);
    println!("velocity {vel}, {dist} m: peak dBFS / loudest 400 ms LUFS / loudest 125 ms");
    for kind in ALL {
        if all {
            for size in kind.sizes_in_order() { for (b, beater) in kind.beaters().iter().enumerate() {
                if beater.is_reserved() { continue; }
                let t = take(kind, size, b as u8, 0, vel, dist, flat);
                println!("{:17}{:14}{:18}{:7.1}{:7.1}{:7.1}", kind.name(), kind.size(size).name, beater.name, t.peak, t.lufs, t.fast);
            } }
            continue;
        }
        let c = take(kind, kind.default_size(), 0, 0, vel, dist, flat);
        print!("{:17} stroke{:7.1}{:7.1}{:7.1}", kind.name(), c.peak, c.lufs, c.fast);
        if kind.has_roll() {
            let t = take(kind, kind.default_size(), 0, 1, vel, dist, flat);
            print!("   roll{:7.1}{:7.1}{:7.1}", t.peak, t.lufs, t.fast);
        }
        println!();
    }
}
