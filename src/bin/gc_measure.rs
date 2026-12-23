//! Measurements of the Gran Cassa model (docs/GRAN_CASSA.md §7). No recordings are involved: these are the model's own
//! numbers, to compare versions and to check against the literature values quoted in the document.
//!
//!     cargo run --release --bin gc_measure                 modes, strokes, CPU
//!     cargo run --release --bin gc_measure -- --wav DIR     also write WAV files (48 kHz, 32-bit float, mono)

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

/// Magnitude spectrum (Hann) of x[from..from+n], n a power of two.
fn spectrum(x: &[f64], from: usize, n: usize) -> Vec<f64> {
    let mut re = vec![0.0; n]; let mut im = vec![0.0; n];
    for i in 0..n { if from + i < x.len() { re[i] = x[from + i] * (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()); } }
    fft(&mut re, &mut im);
    (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect()
}

fn peaks(sp: &[f64], n: usize, fmax: f64, count: usize) -> Vec<(f64, f64)> {
    let df = SR / n as f64;
    let top = sp.iter().cloned().fold(0.0, f64::max).max(1e-30);
    let mut p: Vec<(f64, f64)> = (2..sp.len() - 2).filter(|&k| (k as f64) * df < fmax && sp[k] > sp[k - 1] && sp[k] >= sp[k + 1] && sp[k] > sp[k - 2] && sp[k] >= sp[k + 2])
        .map(|k| {
            let (a, b, c) = (sp[k - 1].ln(), sp[k].ln(), sp[k + 1].ln());
            let d = 0.5 * (a - c) / (a - 2.0 * b + c);
            ((k as f64 + d) * df, 20.0 * (sp[k] / top).log10())
        }).collect();
    p.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    p.truncate(count);
    p.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    p
}

fn band_db(sp: &[f64], n: usize, lo: f64, hi: f64) -> f64 {
    let df = SR / n as f64;
    let tot: f64 = sp.iter().map(|v| v * v).sum();
    let b: f64 = sp.iter().enumerate().filter(|(k, _)| (*k as f64) * df >= lo && (*k as f64) * df < hi).map(|(_, v)| v * v).sum();
    10.0 * (b / tot.max(1e-30)).log10()
}

fn centroid(sp: &[f64], n: usize) -> f64 {
    let df = SR / n as f64;
    let (mut s, mut w) = (0.0, 0.0);
    for (k, v) in sp.iter().enumerate() { s += k as f64 * df * v * v; w += v * v; }
    s / w.max(1e-30)
}

fn render(gc: &mut GranCassa, strokes: &[(f64, Stroke)], secs: f64) -> Vec<f64> {
    let n = (secs * SR) as usize;
    let mut out = Vec::with_capacity(n);
    let mut k = 0;
    for i in 0..n {
        while k < strokes.len() && (strokes[k].0 * SR) as usize <= i { gc.strike(strokes[k].1); k += 1; }
        out.push(gc.tick());
    }
    out
}

fn env_db(x: &[f64], t: f64) -> f64 {
    let (a, b) = (((t - 0.005) * SR) as usize, ((t + 0.005) * SR) as usize);
    let rms = (x[a..b].iter().map(|v| v * v).sum::<f64>() / (b - a) as f64).sqrt();
    20.0 * rms.max(1e-12).log10()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let wav_dir = args.iter().position(|a| a == "--wav").map(|i| args[i + 1].clone());
    if let Some(d) = &wav_dir { std::fs::create_dir_all(d).unwrap(); }
    let beaters = Kind::GranCassa.beaters();
    let st = |vel: f64, b: usize, pos: f64, art: Art| Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: pos, beater: beaters[b], muffle: false, hand: false };

    println!("== modes ==");
    for (si, name) in ["32in", "36in", "40in"].iter().enumerate() {
        let gc = GranCassa::new(si as u8, SR);
        let mut low: Vec<(u16, f64, f64)> = (0..gc.n_modes()).map(|i| gc.mode_info(i)).filter(|x| x.1 < 160.0).collect();
        low.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap()); low.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9);
        println!("{name}: {} modes; below 160 Hz (m, f, T60):", gc.n_modes());
        println!("   {}", low.iter().map(|(m, f, t)| format!("({m}) {f:.1} Hz {t:.1}s")).collect::<Vec<_>>().join(", "));
    }

    println!("\n== single strokes, 36in, usual spot ==  level dBFS peak / env 0.15 s, 0.5 s, 1.5 s (dB re peak) / contact ms / centroid 0-50 ms, 0.3-1.3 s / >500 Hz, >2 kHz in 0-50 ms (dB) / main peaks 0.1-1.5 s");
    let dyns = [("p", 40.0), ("mf", 70.0), ("f", 90.0), ("ff", 110.0), ("fff", 120.0)];
    for (bi, b) in beaters.iter().enumerate() {
        for (dn, v) in dyns {
            let mut gc = GranCassa::new(2, SR);
            let x = render(&mut gc, &[(0.01, st(v / 127.0, bi, 0.5, Art::Hit))], 4.0);
            let peak = x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
            let pk = 20.0 * peak.max(1e-12).log10();
            let e = |t: f64| env_db(&x, t) - pk;
            let n = 1 << 15;
            let sa = spectrum(&x, (0.01 * SR) as usize, 2048);
            let ss = spectrum(&x, (0.3 * SR) as usize, 1 << 16);
            let sp = spectrum(&x, (0.1 * SR) as usize, n);
            let pks = peaks(&sp, n, 400.0, 6);
            println!("{:10} {:3}  {:6.1} / {:5.1} {:5.1} {:5.1} / {:4.1} / {:5.0} {:5.0} / {:5.1} {:5.1} / {}", b.name, dn, pk, e(0.16), e(0.51), e(1.51),
                gc.max_contact_samples as f64 / SR * 1000.0, centroid(&sa, 2048), centroid(&ss, 1 << 16), band_db(&sa, 2048, 500.0, 24000.0), band_db(&sa, 2048, 2000.0, 24000.0),
                pks.iter().map(|(f, d)| format!("{f:.1}({d:.0})")).collect::<Vec<_>>().join(" "));
            if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc36_{}_{}.wav", b.name.replace(' ', "_").to_lowercase(), dn), &x); }
        }
    }

    println!("\n== strike position (felt, f), 36in ==");
    for pos in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let mut gc = GranCassa::new(2, SR);
        let x = render(&mut gc, &[(0.01, st(90.0 / 127.0, 0, pos, Art::Hit))], 3.0);
        let n = 1 << 15; let sp = spectrum(&x, (0.1 * SR) as usize, n);
        let pk = 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10();
        println!("pos {pos:.2}: peak {pk:6.1} dBFS, env 0.5 s {:5.1} dB, peaks {}", env_db(&x, 0.51) - pk,
            peaks(&sp, n, 400.0, 6).iter().map(|(f, d)| format!("{f:.1}({d:.0})")).collect::<Vec<_>>().join(" "));
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc36_position_{:.0}.wav", pos * 100.0), &x); }
    }

    println!("\n== sizes (felt, f) / muted / damp ==");
    for si in 0..tab::SIZES.len() as u8 {
        let mut gc = GranCassa::new(si, SR);
        let x = render(&mut gc, &[(0.01, st(90.0 / 127.0, 0, 0.5, Art::Hit))], 3.0);
        let n = 1 << 15; let sp = spectrum(&x, (0.1 * SR) as usize, n);
        println!("size {si}: peaks {}", peaks(&sp, n, 300.0, 5).iter().map(|(f, d)| format!("{f:.1}({d:.0})")).collect::<Vec<_>>().join(" "));
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc_size{si}_felt_f.wav", ), &x); }
    }
    {
        let mut gc = GranCassa::new(2, SR);
        let x = render(&mut gc, &[(0.01, st(90.0 / 127.0, 0, 0.5, Art::Muted))], 3.0);
        let pk = 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10();
        println!("muted: env 0.15 / 0.5 s {:5.1} {:5.1} dB re peak", env_db(&x, 0.16) - pk, env_db(&x, 0.51) - pk);
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc36_muted_f.wav"), &x); }
        let mut gc = GranCassa::new(2, SR);
        let mut x = render(&mut gc, &[(0.01, st(90.0 / 127.0, 0, 0.5, Art::Hit))], 1.0);
        gc.damp();
        x.extend(render(&mut gc, &[], 1.0));
        let pk = 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10();
        println!("damp at 1.0 s: env 0.95 / 1.2 / 1.5 s {:5.1} {:5.1} {:5.1} dB re peak", env_db(&x, 0.95) - pk, env_db(&x, 1.2) - pk, env_db(&x, 1.5) - pk);
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc36_damp.wav"), &x); }
    }

    println!("\n== roll (felt, mf, 14 strokes/s, near the rim) and CPU ==");
    let mut gc = GranCassa::new(2, SR);
    let strokes: Vec<(f64, Stroke)> = (0..56).map(|k| (0.01 + k as f64 / 14.0, st((60.0 + 20.0 * (k as f64 / 56.0)) / 127.0, 0, 0.8, Art::Hit))).collect();
    let t0 = std::time::Instant::now();
    let x = render(&mut gc, &strokes, 6.0);
    let el = t0.elapsed().as_secs_f64();
    println!("6 s of roll in {el:.2} s: {:.1} % of one core; peak {:.1} dBFS", el / 6.0 * 100.0, 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10());
    if let Some(d) = &wav_dir { write_wav(&format!("{d}/gc36_roll.wav"), &x); }
    let _ = Params::default();
}
