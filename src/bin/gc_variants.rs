//! A/B variants of the Gran Cassa (docs/GRAN_CASSA.md §9 / physical-timpani PHYSICS.md §9 step 5).
//!     cargo run --release --bin gc_variants -- DIR
//! Each variant changes ONE mechanism against A (the default). Prints, per variant, how much of the ringing
//! (0.3–2.0 s, 20–400 Hz) sits on the batter's (m,1) series — the near-harmonic series that gives a timpani-like pitch.

use percussion_core::gran_cassa::{GranCassa, Params};
use percussion_core::gran_cassa_table as tab;
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};
use std::io::Write;

const SR: f64 = 48000.0;
fn write_wav(path: &str, x: &[f64]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let n = x.len() as u32;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF"); h.extend_from_slice(&(36 + n * 4).to_le_bytes()); h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes()); h.extend_from_slice(&3u16.to_le_bytes()); h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&(SR as u32).to_le_bytes()); h.extend_from_slice(&(SR as u32 * 4).to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes()); h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data"); h.extend_from_slice(&(n * 4).to_le_bytes());
    f.write_all(&h).unwrap();
    for &v in x { f.write_all(&(v as f32).to_le_bytes()).unwrap(); }
}
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n { let mut bit = n >> 1; while j & bit != 0 { j ^= bit; bit >>= 1; } j |= bit; if i < j { re.swap(i, j); im.swap(i, j); } }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for i in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (ur, ui) = (re[i + k], im[i + k]);
                let (vr, vi) = (re[i + k + len / 2] * c - im[i + k + len / 2] * s, re[i + k + len / 2] * s + im[i + k + len / 2] * c);
                re[i + k] = ur + vr; im[i + k] = ui + vi; re[i + k + len / 2] = ur - vr; im[i + k + len / 2] = ui - vi;
            }
        }
        len <<= 1;
    }
}
fn spectrum(x: &[f64], from: usize, n: usize) -> Vec<f64> {
    let mut re = vec![0.0; n]; let mut im = vec![0.0; n];
    for i in 0..n { if from + i < x.len() { re[i] = x[from + i] * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()); } }
    fft(&mut re, &mut im);
    (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect()
}

fn variants() -> Vec<(&'static str, &'static str, Params)> {
    let a = Params::default();
    let l = Params { pair_split: 0.012, beater_mass_scale: 0.1, r_usual: 0.3, gamma_int: 0.7, gamma_int_f: 8.0, gamma_int_exp: 0.8, ..a };
    // fitted at 32" to the owner's reference recordings (hard.wav, roll.wav; analysis only, docs §7.5): the full beater
    // mass, two hands with a scattered strike point, a listener 1 m away at 30 deg, losses as L with gamma_int_f 6
    let n = Params { beater_mass_scale: 1.0, hand_dth: 0.35, strike_jitter: 0.02, listener_theta: 30f64.to_radians(), listener_r: 1.0, gamma_int_f: 6.0, ..l };
    // N + mode mixing by non-uniform tension (1 %), with the beater presets from real mallets (docs §7.6)
    let n2 = Params { mix: 0.01, ..n };
    vec![
        ("L", "previous best (owner: so-so): losses fitted to VSCO, impact mass 0.1, split pairs, usual spot r/a 0.3", l),
        ("N", "fitted to the owner's 32\" reference: L + full impact mass + two hands + listener 1 m at 30 deg + gamma_int_f 6", n),
        ("N2", "N + mode mixing by non-uniform tension (mix 0.01); beaters sized like real mallets", n2),
    ]
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/ab".into());
    std::fs::create_dir_all(&dir).unwrap();
    let b = Kind::GranCassa.beaters();
    for size in [0u8, 2] {
    let sname = Kind::GranCassa.size(size).name.trim_end_matches('"');
    // the batter's (m,1) modes (m = 1..6), from the table
    let series: Vec<f64> = (1..=6u8).filter_map(|m| tab::SIZES[size as usize].modes.iter().find(|md| md.m == m && md.share_b > 0.5).map(|md| md.f)).collect();
    println!("\n==== {sname}\": batter (m,1) series {}", series.iter().map(|f| format!("{f:.1}")).collect::<Vec<_>>().join(", "));
    for (name, what, p) in variants() {
        println!("\n{name}: {what}");
        for (bn, bi, vel) in [("felt_mf", 0usize, 70.0), ("hardfelt_f", 1, 90.0), ("hardfelt_ff", 1, 110.0)] {
            let mut gc = GranCassa::with_params(size, SR, p);
            gc.strike(Stroke { art: Art::Hit, vel: vel / 127.0, in_roll: false, position: 0.5, beater: b[bi] });
            let x: Vec<f64> = (0..(4.0 * SR) as usize).map(|_| gc.tick()).collect();
            let n = 1 << 16;
            let sp = spectrum(&x, (0.3 * SR) as usize, n);
            let df = SR / n as f64;
            let (mut tot, mut ser, mut m0) = (0.0, 0.0, 0.0);
            for (k, v) in sp.iter().enumerate() {
                let f = k as f64 * df;
                if f < 20.0 || f > 400.0 { continue; }
                tot += v * v;
                if series.iter().any(|&s| (f - s).abs() < 2.0) { ser += v * v; }
                if (f - 31.6).abs() < 2.0 || (f - 74.0).abs() < 2.0 || (f - 97.8).abs() < 2.0 { m0 += v * v; }
            }
            let pk = x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
            let rms = (x[..12000].iter().map(|v| v * v).sum::<f64>() / 12000.0).sqrt();
            let cen = { let sa = spectrum(&x, 0, 4096); let (mut s1, mut s0) = (0.0, 0.0); for (k, v) in sa.iter().enumerate() { s1 += k as f64 * SR / 4096.0 * v * v; s0 += v * v; } s1 / s0 };
            print!("  contact {:4.1} ms, centroid 0-85 ms {:4.0} Hz;", gc.max_contact_samples as f64 / SR * 1000.0, cen);
            println!("  {bn:12} peak {:6.1} dBFS, rms 0-250 ms {:6.1}; ringing 0.3-2 s: (m,1) series {:5.1} %, low m=0 {:5.1} %",
                20.0 * pk.log10(), 20.0 * rms.log10(), 100.0 * ser / tot, 100.0 * m0 / tot);
            write_wav(&format!("{dir}/{name}_{sname}in_{bn}.wav"), &x);
        }
        let mut gc = GranCassa::with_params(size, SR, p);
        let mut x = vec![];
        let mut rng = 0x1234_5678_9ABC_DEF1u64;
        let mut rnd = || { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; (rng >> 11) as f64 / (1u64 << 53) as f64 - 0.5 };
        // a roll that swells and fades, as in the owner's reference roll (roll.wav, analysis only): ~25 strokes/s,
        // timing ±15 %, velocity ±25 %, hard felt, at the usual spot
        for k in 0..100 {
            let u = k as f64 / 100.0;
            let base = 70.0 * (0.4 + 0.6 * (std::f64::consts::PI * u).sin().powf(0.7));
            gc.strike(Stroke { art: Art::Hit, vel: (base * (1.0 + 0.5 * rnd())).clamp(5.0, 127.0) / 127.0, in_roll: true, position: 0.5, beater: b[1] });
            x.extend((0..((SR / 25.0) * (1.0 + 0.3 * rnd())) as usize).map(|_| gc.tick()));
        }
        x.extend((0..(2.0 * SR) as usize).map(|_| gc.tick()));
        write_wav(&format!("{dir}/{name}_{sname}in_roll.wav"), &x);
    }
    }
}
