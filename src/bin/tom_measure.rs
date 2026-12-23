//! Measurements of the Tomtom model (docs/TOMTOM.md §7). No recordings are involved: the model's own numbers.
//!
//!     cargo run --release --bin tom_measure                    modes, strokes, contact, CPU
//!     cargo run --release --bin tom_measure -- --wav DIR        also write WAV files (48 kHz, 32-bit float, mono)
//!     TOM_SET="name=value,..."                                  override Params fields (trying values; not the default)

use percussion_core::gran_cassa::{GranCassa, Params};
use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};
use percussion_core::tomtom;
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

#[allow(dead_code)]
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


fn params() -> Params {
    let mut p = tomtom::params();
    if let Ok(s) = std::env::var("TOM_SET") {
        for kv in s.split(',').filter(|x| !x.is_empty()) {
            let (k, v) = kv.split_once('=').expect("name=value");
            let v: f64 = v.parse().unwrap();
            match k {
                "j_max" => p.j_max = v, "m_hi" => p.m_hi = v as usize,
                "gamma_int" => p.gamma_int = v, "gamma_int_f" => p.gamma_int_f = v, "gamma_int_exp" => p.gamma_int_exp = v,
                "e_mod" => p.e_mod = v, "beater_mass_scale" => p.beater_mass_scale = v, "max_speed" => p.max_speed = v,
                "r_usual" => p.r_usual = v, "mix" => p.mix = v, "pair_split" => p.pair_split = v,
                "roll_speed_scale" => p.roll_speed_scale = v, "out_gain" => p.out_gain = v,
                "hoop_gain" => p.hoop_gain = v, "shell_gain" => p.shell_gain = v, "rimshot_hoop_level" => p.rimshot_hoop_level = v,
                "shell_level" => p.shell_level = v, "listener_theta" => p.listener_theta = v.to_radians(),
                "stick_gain" => p.stick_gain = v, "gamma_m0" => p.gamma_m0 = v, "stick_eta" => p.stick_eta = v, "stick_f_max" => p.stick_f_max = v,
                "berger" => p.berger = v > 0.5, "rim_piston" => p.rim_piston = v, "rim_couple" => p.rim_couple = v, "rimshot_r" => p.rimshot_r = v, "shell_couple" => p.shell_couple = v,
                "mute_radius" => p.mute_radius = v, "mute_c" => p.mute_c = v, "mute_k" => p.mute_k = v,
                _ => panic!("unknown {k}"),
            }
        }
    }
    p
}

/// a tom with its neighbours as `tomtom::new` builds it (NBG: their gain, 0 = none)
fn drum(size: u8) -> GranCassa {
    let mut d = GranCassa::with_spec(&tomtom::TOMTOM, size, SR, params());
    let g: f64 = std::env::var("NBG").map(|v| v.parse().unwrap()).unwrap_or(tomtom::NEIGHBOUR_GAIN);
    if g > 0.0 {
        let o: Vec<GranCassa> = (0..6u8).filter(|&k| k != size).map(|k| GranCassa::with_spec(&tomtom::TOMTOM, k, SR, Params { j_max: 0.0, m_hi: 0, table_m_max: 0, ..params() })).collect();
        d.add_neighbours(&o, g);
    }
    d
}

/// render, also the largest contact force (N)
fn render(gc: &mut GranCassa, strokes: &[(f64, Stroke)], secs: f64) -> (Vec<f64>, f64) {
    let n = (secs * SR) as usize;
    let mut out = Vec::with_capacity(n);
    let (mut k, mut fmax) = (0, 0.0f64);
    for i in 0..n {
        while k < strokes.len() && (strokes[k].0 * SR) as usize <= i { gc.strike(strokes[k].1); k += 1; }
        out.push(gc.tick());
        fmax = fmax.max(gc.last_force);
    }
    (out, fmax)
}

fn pk_db(x: &[f64]) -> f64 { 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).max(1e-12).log10() }

fn write_wav2(path: &str, l: &[f32], r: &[f32]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let n = l.len() as u32;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF"); h.extend_from_slice(&(36 + n * 8).to_le_bytes()); h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes()); h.extend_from_slice(&3u16.to_le_bytes()); h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&(SR as u32).to_le_bytes()); h.extend_from_slice(&(SR as u32 * 8).to_le_bytes());
    h.extend_from_slice(&8u16.to_le_bytes()); h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data"); h.extend_from_slice(&(n * 8).to_le_bytes());
    f.write_all(&h).unwrap();
    for (a, b) in l.iter().zip(r) { f.write_all(&a.to_le_bytes()).unwrap(); f.write_all(&b.to_le_bytes()).unwrap(); }
}

/// Through the rack as the plugin plays it: `--rack KIND SIZE KEY VEL DIST [CC11] [OUT.wav]` (KIND gc|tom, KEY 0..11 in the
/// octave, VEL 1..127, DIST m). Prints the peak (dBFS).
fn rack_mode(a: &[String]) {
    use percussion_core::rack::{Event, Msg, Rack, RackSettings, MAX_SLOTS};
    use percussion_core::module::SlotSettings;
    let kind = if a[0] == "gc" { Kind::GranCassa } else { Kind::Tomtom };
    let size: u8 = a[1].parse().unwrap(); let key: u8 = a[2].parse().unwrap(); let vel: f32 = a[3].parse().unwrap(); let dist: f64 = a[4].parse().unwrap();
    let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((kind, size));
    let mut rack = Rack::new(&cfg, SR);
    if let Ok(v) = std::env::var("TOM_SET") { let _ = v; } // (Params overrides apply to tom_measure's own models, not the rack)
    let mut ss = [SlotSettings::default(); MAX_SLOTS];
    ss[0].distance = dist; ss[0].pan = kind.default_pan();
    if let Ok(b) = std::env::var("BEATER") { ss[0].beater = b.parse().unwrap(); }
    let rs = RackSettings { humanize: 0.0, ..Default::default() };
    if let Some(cc) = a.get(5).and_then(|v| v.parse::<f32>().ok()) { rack.push_event(Event { t: 0, ch: 0, msg: Msg::Cc { cc: 11, value: cc / 127.0 } }); }
    rack.push_event(Event { t: 480, ch: 0, msg: Msg::NoteOn { key: 24 + key, vel: vel / 127.0 } });
    let n = (3.0 * SR) as usize;
    let (mut l, mut r) = (vec![0f32; n], vec![0f32; n]);
    for (x, y) in l.chunks_mut(256).zip(r.chunks_mut(256)) { rack.process(&rs, &ss, x, y); }
    let pk = l.iter().chain(r.iter()).fold(0f32, |m, v| m.max(v.abs()));
    println!("{:.2}", 20.0 * pk.max(1e-9).log10());
    if let Some(o) = a.get(6) { write_wav2(o, &l, &r); }
}

fn main() {
    { let a: Vec<String> = std::env::args().collect(); if let Some(i) = a.iter().position(|x| x == "--rack") { rack_mode(&a[i + 1..]); return; } }
    let only: Option<usize> = std::env::var("ONLY").ok().map(|v| v.parse().unwrap());
    let args: Vec<String> = std::env::args().collect();
    let wav_dir = args.iter().position(|a| a == "--wav").map(|i| args[i + 1].clone());
    let quick = args.iter().any(|a| a == "--quick");
    if let Some(d) = &wav_dir { std::fs::create_dir_all(d).unwrap(); }
    let mut beaters: Vec<percussion_core::kind::Beater> = Kind::Tomtom.beaters().to_vec();
    if let Ok(v) = std::env::var("STICK_H") { beaters[0].hardness = v.parse().unwrap(); }
    if let Ok(v) = std::env::var("STICK_R") { beaters[0].radius_mm = v.parse().unwrap(); }
    let st = |vel: f64, b: usize, pos: f64, art: Art| Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: pos, beater: beaters[b], muffle: false, hand: false };
    let names = ["6in", "8in", "10in", "12in", "14in", "16in"];

    println!("== modes ==");
    for (si, name) in names.iter().enumerate() {
        let gc = drum(si as u8);
        let mut low: Vec<(u16, f64, f64)> = (0..gc.n_modes()).map(|i| gc.mode_info(i)).collect();
        low.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let top = low.last().map(|x| x.1).unwrap_or(0.0);
        low.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1.0);
        println!("{name}: {} modes up to {top:.0} Hz; lowest (m, f, T60): {}", gc.n_modes(),
            low.iter().take(8).map(|(m, f, t)| format!("({m}) {f:.1} Hz {t:.2}s")).collect::<Vec<_>>().join(", "));
    }

    println!("\n== stick, usual spot: peak dBFS / contact ms / max force N / centroid 0-50 ms ==");
    let dyns = [("pp", 20.0), ("p", 40.0), ("mf", 70.0), ("f", 90.0), ("ff", 110.0), ("fff", 120.0), ("127", 127.0)];
    for (si, name) in names.iter().enumerate() {
        if only.map_or(false, |o| o != si) { continue; }
        for (dn, v) in dyns {
            if quick && dn != std::env::var("DYN").unwrap_or("f".into()) { continue; }
            let mut gc = drum(si as u8);
            let (x, fmax) = render(&mut gc, &[(0.01, st(v / 127.0, 0, 0.5, Art::Hit))], 2.0);
            let sa = spectrum(&x, (0.01 * SR) as usize, 2048);
            println!("{name:5} {dn:4} {:6.1} / {:4.1} / {:6.1} / {:5.0}", pk_db(&x), gc.max_contact_samples as f64 / SR * 1000.0, fmax, centroid(&sa, 2048));
            if let Some(d) = &wav_dir { write_wav(&format!("{d}/tom{name}_stick_{dn}.wav"), &x); }
        }
    }
    if quick { return; }
    let keys_only = std::env::var("KEYS").is_ok();

    println!("\n== beaters (12in, f) / keys ==");
    for (bi, b) in beaters.iter().enumerate() {
        if keys_only { break; }
        let mut gc = drum(3);
        let (x, fmax) = render(&mut gc, &[(0.01, st(90.0 / 127.0, bi, 0.5, Art::Hit))], 2.0);
        println!("{:12} {:6.1} dBFS, contact {:4.1} ms, force {:6.1} N", b.name, pk_db(&x), gc.max_contact_samples as f64 / SR * 1000.0, fmax);
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/tom12in_{}_f.wav", b.name.replace(' ', "_").to_lowercase()), &x); }
    }
    for (an, art) in [("rimshot", Art::Extra(0)), ("shell", Art::Extra(1)), ("muted", Art::Muted)] {
        for si in [0u8, 1, 3, 5] {
            let mut gc = drum(si);
            let kv: f64 = std::env::var("KVEL").ok().map(|v| v.parse().unwrap()).unwrap_or(90.0);
            let (x, _) = render(&mut gc, &[(0.01, st(kv / 127.0, 0, 0.5, art))], 2.0);
            let n = 1 << 14; let sp = spectrum(&x, (0.01 * SR) as usize, n);
            println!("{an:8} {}: {:6.1} dBFS, centroid {:5.0} Hz, peaks {}", names[si as usize], pk_db(&x), centroid(&sp, n),
                peaks(&sp, n, 6000.0, 6).iter().map(|(f, d)| format!("{f:.0}({d:.0})")).collect::<Vec<_>>().join(" "));
            if let Some(d) = &wav_dir { write_wav(&format!("{d}/tom{}_{an}_f.wav", names[si as usize]), &x); }
        }
    }
    {
        let mut gc = drum(3);
        let (mut x, _) = render(&mut gc, &[(0.01, st(90.0 / 127.0, 0, 0.5, Art::Hit))], 0.3);
        gc.damp();
        x.extend(render(&mut gc, &[], 0.7).0);
        if let Some(d) = &wav_dir { write_wav(&format!("{d}/tom12in_damp.wav"), &x); }
    }

    println!("\n== roll (stick, 12in, CC 127 strokes after the first, 16 strokes/s) and CPU ==");
    let mut gc = drum(3);
    let strokes: Vec<(f64, Stroke)> = (0..64).map(|k| (0.01 + k as f64 / 16.0, Stroke { in_roll: k > 0, roll_interval: 1.0 / 16.0, ..st(1.0, 0, 0.5, Art::Hit) })).collect();
    let t0 = std::time::Instant::now();
    let (x, _) = render(&mut gc, &strokes, 4.5);
    let el = t0.elapsed().as_secs_f64();
    let mut g1 = drum(3);
    let (y, _) = render(&mut g1, &[(0.01, st(1.0, 0, 0.5, Art::Hit))], 1.0);
    println!("4.5 s of roll in {el:.2} s: {:.1} % of one core; roll peak {:.1} dBFS, single 127 {:.1} dBFS", el / 4.5 * 100.0, pk_db(&x[(0.5 * SR) as usize..]), pk_db(&y));
    if let Some(d) = &wav_dir { write_wav(&format!("{d}/tom12in_roll.wav"), &x); }
}
