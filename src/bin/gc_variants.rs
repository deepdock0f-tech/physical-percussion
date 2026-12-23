//! A/B variants of the Gran Cassa (docs/GRAN_CASSA.md §9 / physical-timpani PHYSICS.md §9 step 5).
//!     cargo run --release --bin gc_variants -- DIR
//! Each variant changes ONE mechanism against A (the default). Prints, per variant, how much of the ringing
//! (0.3–2.0 s, 20–400 Hz) sits on the batter's (m,1) series — the near-harmonic series that gives a timpani-like pitch.

use percussion_core::early::{self, Early};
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
    // N4 is the default since the owner's choice (2026-12-18). Earlier candidates (L, N, N2, N3) are in git history
    // and docs/GRAN_CASSA.md §7.4–7.8.
    vec![("N4", "the default (fitted at 32\" to the owner's reference recordings)", Params::default())]
}

/// The rack's direct sound and early reflections as the plugin plays a Gran Cassa slot by default (its stage
/// position, the default distance, the level kept): stereo.
fn with_early(x: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (pan, dist) = (percussion_core::kind::Kind::GranCassa.default_pan(), early::DEFAULT_DISTANCE);
    let mut e = Early::new(1, SR);
    e.update(0, dist, pan);
    let norm = (1.0 / (1.0 + e.energy(0))).sqrt();
    let a = (early::direct_pan(pan, dist) + 1.0) * std::f64::consts::FRAC_PI_4;
    let (gl, gr) = (a.cos() * std::f64::consts::SQRT_2 * norm, a.sin() * std::f64::consts::SQRT_2 * norm);
    let (mut l, mut rr) = (Vec::with_capacity(x.len()), Vec::with_capacity(x.len()));
    let (mut el, mut er) = ([0.0; early::BLOCK], [0.0; early::BLOCK]);
    for b in x.chunks(early::BLOCK) {
        e.block(0, b, &mut el, &mut er);
        e.skip(b.len());
        for (i, &v) in b.iter().enumerate() { l.push(gl * v + norm * el[i] as f64); rr.push(gr * v + norm * er[i] as f64); }
    }
    (l, rr)
}

fn write_wav2(path: &str, l: &[f64], r: &[f64]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let n = l.len() as u32;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF"); h.extend_from_slice(&(36 + n * 8).to_le_bytes()); h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes()); h.extend_from_slice(&3u16.to_le_bytes()); h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&(SR as u32).to_le_bytes()); h.extend_from_slice(&(SR as u32 * 8).to_le_bytes());
    h.extend_from_slice(&8u16.to_le_bytes()); h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data"); h.extend_from_slice(&(n * 8).to_le_bytes());
    f.write_all(&h).unwrap();
    for (a, b) in l.iter().zip(r) { f.write_all(&(*a as f32).to_le_bytes()).unwrap(); f.write_all(&(*b as f32).to_le_bytes()).unwrap(); }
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
        for (bn, bi, vel, art) in [("felt_mf", 0usize, 70.0, Art::Hit), ("hardfelt_f", 1, 90.0, Art::Hit), ("hardfelt_ff", 1, 110.0, Art::Hit),
                                   ("muted_felt_mf", 0, 70.0, Art::Muted), ("muted_felt_f", 0, 95.0, Art::Muted), ("muted_felt_ff", 0, 115.0, Art::Muted),
                                   ("rute_mf", 3, 70.0, Art::Hit), ("rute_f", 3, 100.0, Art::Hit), ("rute_rim_f", 3, 100.0, Art::Extra(0)), ("wood_rim_f", 2, 100.0, Art::Extra(0))] {
            let mut gc = GranCassa::with_params(size, SR, p);
            gc.strike(Stroke { art, vel: vel / 127.0, in_roll: false, roll_interval: 0.0, position: 0.5, beater: b[bi], muffle: false, hand: false });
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
            let (l, r) = with_early(&x);
            write_wav2(&format!("{dir}/{name}er_{sname}in_{bn}.wav"), &l, &r);
        }
        // the muffle (cloth on the heads, a slot switch)
        for (bn, bi, vel) in [("muffle_hardfelt_f", 1usize, 95.0), ("muted_hardfelt_f", 1, 85.0), ("muffle_felt_mf", 0, 70.0)] {
            let mut gc = GranCassa::with_params(size, SR, p);
            gc.strike(Stroke { art: if bn.starts_with("muted") { Art::Muted } else { Art::Hit }, vel: vel / 127.0, in_roll: false, roll_interval: 0.0, position: 0.5, beater: b[bi], muffle: bn.starts_with("muffle"), hand: false });
            let x: Vec<f64> = (0..(4.0 * SR) as usize).map(|_| gc.tick()).collect();
            write_wav(&format!("{dir}/{name}_{sname}in_{bn}.wav"), &x);
            let (l, r) = with_early(&x);
            write_wav2(&format!("{dir}/{name}er_{sname}in_{bn}.wav"), &l, &r);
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
            gc.strike(Stroke { art: Art::Hit, vel: (base * (1.0 + 0.5 * rnd())).clamp(5.0, 127.0) / 127.0, in_roll: true, roll_interval: 1.0 / 16.0, position: 0.5, beater: b[1], muffle: false, hand: false });
            x.extend((0..((SR / 25.0) * (1.0 + 0.3 * rnd())) as usize).map(|_| gc.tick()));
        }
        x.extend((0..(2.0 * SR) as usize).map(|_| gc.tick()));
        write_wav(&format!("{dir}/{name}_{sname}in_roll.wav"), &x);
        let (l, r) = with_early(&x);
        write_wav2(&format!("{dir}/{name}er_{sname}in_roll.wav"), &l, &r);
    }
    }
}
