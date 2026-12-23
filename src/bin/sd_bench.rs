//! Speed of the snare drum model, and its output for bit-exact comparisons (not part of the product).
//!
//!     cargo run --release --bin sd_bench -- [OUT_DIR] [SECONDS]
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};
use percussion_core::snare::{Params, Snare};
use std::io::Write;
const SR: f64 = 48000.0;
fn stroke(vel: f64, art: Art, in_roll: bool) -> Stroke {
    Stroke { art, vel, in_roll, roll_interval: if in_roll { 1.0 / 20.0 } else { 0.0 }, position: 0.5, beater: Kind::Snare.beaters()[0], muffle: false, hand: false }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned();
    let secs: f64 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(2.0);
    let reps: usize = std::env::var("REPS").ok().map(|s| s.parse().unwrap()).unwrap_or(5);
    for (s, name) in ["5in", "6.5in", "piccolo"].iter().enumerate() {
        for (tag, snares, roll) in [("off_hit", false, false), ("on_hit", true, false), ("on_roll", true, true)] {
            if let Ok(o) = std::env::var("ONLY") { if o != format!("{name}:{tag}") { continue; } }
            let mut best = f64::MAX;
            let mut x = Vec::new();
            for _ in 0..reps {
                let mut sd = Snare::with_params(s as u8, SR, if std::env::var("SD_FULL").is_ok() { Params::full() } else { Params::default() });
                sd.set_snares(snares);
                let n = (secs * SR) as usize;
                let every = (SR / 20.0) as usize;
                let mut y = Vec::with_capacity(n);
                let t0 = std::time::Instant::now();
                for i in 0..n {
                    if i == 0 || (roll && i % every == 0) { sd.strike(stroke(if roll { 0.6 } else { 0.7 }, Art::Hit, roll && i > 0)); }
                    y.push(sd.tick());
                }
                best = best.min(t0.elapsed().as_secs_f64() / secs);
                x = y;
            }
            println!("{name:8} {tag:8} {:5.1} % of real time (best of {reps})", best * 100.0);
            if let Some(d) = &out {
                std::fs::create_dir_all(d).unwrap();
                let mut f = std::fs::File::create(format!("{d}/{name}_{tag}.f64")).unwrap();
                for v in &x { f.write_all(&v.to_le_bytes()).unwrap(); }
            }
        }
    }
}
