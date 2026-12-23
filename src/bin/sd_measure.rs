//! Measurements of the snare drum model (docs/SNARE.md §7): modes, single strokes with the snares off and on, CPU.
//!
//!     cargo run --release --bin sd_measure -- [--wav DIR] [--vel V]
//!
//! Size index 2 is the piccolo (13" x 3.5") of the table: measured here against the owner's reference, not a slot preset.

use percussion_core::keymap::Art;
use percussion_core::kind::Kind;
use percussion_core::model::{Model, Stroke};
use percussion_core::snare::{Params, Snare};
use std::io::Write;

fn sr() -> f64 { std::env::var("SD_SR").ok().and_then(|v| v.parse().ok()).unwrap_or(48000.0) }

fn write_wav(path: &str, x: &[f64]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let n = x.len() as u32;
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF"); h.extend_from_slice(&(36 + n * 4).to_le_bytes()); h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes()); h.extend_from_slice(&3u16.to_le_bytes()); h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&(sr() as u32).to_le_bytes()); h.extend_from_slice(&(sr() as u32 * 4).to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes()); h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data"); h.extend_from_slice(&(n * 4).to_le_bytes());
    f.write_all(&h).unwrap();
    for &v in x { f.write_all(&(v as f32).to_le_bytes()).unwrap(); }
}

fn stroke(vel: f64, art: Art) -> Stroke {
    Stroke { art, vel, in_roll: false, roll_interval: 0.0, position: std::env::var("SD_POSITION").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5), beater: Kind::Snare.beaters()[0], muffle: false, hand: false }
}

/// Params from the environment for trials: SD_<NAME>=value for a few fields
fn params() -> Params {
    let mut p = if std::env::var("SD_FULL").is_ok() { Params::full() } else { Params::default() };
    let get = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    macro_rules! set { ($($f:ident),*) => { $( if let Some(v) = get(&format!("SD_{}", stringify!($f).to_uppercase())) { p.$f = v as _; } )* } }
    set!(wire_spread, shell_mobility, wire_hi_gamma, stick_k_scale, gamma_int, gamma_int_f, gamma_int_exp, r_usual, roll_r, buzz_v_ref, r_soft, r_loud, hand_dth, beater_mass_scale, wire_mu, wire_tension, wire_width, wire_preload, wire_k, wire_lambda, wire_gamma, wire_fmax, batter_fmax, carry_fmax, listener_theta, out_gain, e_mod, sizzle_gain, sizzle_tau, sizzle_hp, sizzle_lp, stick_gain, stick_eta, stick_f_max, stick_sigma_exp, hi_gain, hi_tau, hi_hp, hi_mid, hi_gain2, hi_tau2, hi_lp, buzz_force, buzz_frac, buzz_lift, buzz_damp, buzz_grip_k, buzz_trap, contact_lambda, gamma_rad_cap, bed_depth, zone_drive, bed_half, bed_taper, buzz_var, roll_speed_scale, buzz_mass_scale, buzz_speed_scale, buzz_first_scale);
    if std::env::var("SD_RIGID_HEAD").is_ok() { p.rigid_head = true; }
    if std::env::var("SD_FREE_LOSS").is_ok() { p.free_loss = true; }
    if let Some(v) = get("SD_WIRE_NODES") { p.wire_nodes = v as usize; }
    if let Some(v) = get("SD_WIRE_GROUPS") { p.wire_groups = v as usize; }
    // a trial tension or preload applies to every size
    if get("SD_WIRE_TENSION").is_some() || get("SD_WIRE_PRELOAD").is_some() || get("SD_BED_DEPTH").is_some() { p.wire_by_size = [(0.0, 0.0); 3]; }
    // SD_BUZZ_BY_SIZE=0: the common buzz press and stick mass for every size
    if get("SD_BUZZ_BY_SIZE") == Some(0.0) { p.buzz_by_size = [(0.0, 0.0); 3]; }
    // SD_SIZZLE_BY_SIZE=a,b,c: the rattle's level per size (5", 6.5", piccolo; 0 = the common value)
    if let Ok(v) = std::env::var("SD_SIZZLE_BY_SIZE") { for (i, x) in v.split(',').take(3).enumerate() { p.sizzle_by_size[i] = x.parse().unwrap_or(0.0); } }
    if let Ok(v) = std::env::var("SD_SIZZLE_TAU_BY_SIZE") { for (i, x) in v.split(',').take(3).enumerate() { p.sizzle_tau_by_size[i] = x.parse().unwrap_or(0.0); } }
    if let Some(v) = get("SD_FREE_FIELD") { p.free_field = v != 0.0; }
    if let Some(v) = get("SD_WIRE_CONS") { p.wire_cons = v != 0.0; }
    if let Some(v) = get("SD_FREE_FMAX") { p.free_fmax = v; }
    // SD_FREE_BY_SIZE=a,b,c (1/0 for 5", 6.5", piccolo)
    if let Ok(v) = std::env::var("SD_FREE_BY_SIZE") { for (i, x) in v.split(',').take(3).enumerate() { p.free_by_size[i] = x.trim() == "1"; } }
    if std::env::var("SD_RIGID_HEAD").is_ok() { p.rigid_head = true; }
    if let Some(v) = get("SD_WIRE_NODES") { p.wire_nodes = v as usize; }
    if let Some(v) = get("SD_WIRE_GROUPS") { p.wire_groups = v as usize; }
    if let Some(v) = get("SD_WIRE_STRANDS") { p.wire_strands = v as usize; }
    if let Some(v) = get("SD_WIRE_ZONE") { p.wire_zone = v as usize; }
    if let Some(v) = get("SD_WIRE_SAMPLES") { p.wire_samples = v as usize; }
    p
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.iter().position(|a| a == "--wav").map(|i| args[i + 1].clone());
    let vel = args.iter().position(|a| a == "--vel").map(|i| args[i + 1].parse::<f64>().unwrap()).unwrap_or(90.0) / 127.0;
    let names = ["5in", "6.5in", "piccolo"];
    let only = std::env::var("SD_ONLY").ok();
    for (s, name) in names.iter().enumerate() {
        if let Some(o) = &only { if !o.split(',').any(|x| x == *name) { continue; } }
        let t0 = std::time::Instant::now();
        let sd = Snare::with_params(s as u8, sr(), params());
        let build = t0.elapsed().as_secs_f64();
        println!("{name}: {} modes ({} seen by the wires, {} driven by them), build {:.2} s", sd.n_modes(), sd.n_contact_modes(), sd.n_high_modes(), build);
        let mut low: Vec<(u16, f64, f64)> = (0..sd.n_modes()).map(|i| sd.mode_info(i)).collect();
        low.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        if std::env::var("SD_MODES").is_ok() {
            for (m, f, t) in low.iter().filter(|x| x.1 > 300.0 && x.1 < 3000.0).step_by(7) { println!("    m{m} {f:.0} Hz T60 {t:.2}"); }
        }
        println!("  lowest: {}", low.iter().take(8).map(|(m, f, t)| format!("m{m} {f:.0} Hz T60 {t:.2}s")).collect::<Vec<_>>().join(", "));
        let roll_only = std::env::var("SD_ROLL_ONLY").is_ok();
        // the strokes with the hoop (docs/SNARE.md §10)
        if !roll_only { for (tag, art) in [("rimshot", Art::Extra(0)), ("closed", Art::Extra(1)), ("stick_on_stick", Art::Extra(2)), ("hoop", Art::Extra(3))] {
            let mut sd = Snare::with_params(s as u8, sr(), params());
            sd.strike(stroke(vel, art));
            let mut f = 0.0f64;
            let x: Vec<f64> = (0..sr() as usize).map(|_| { let y = sd.tick(); f = f.max(sd.last_force); y }).collect();
            println!("  {tag}: peak {:.1} dBFS, force on the head {f:.0} N", 20.0 * x.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10());
            if let Some(d) = &dir { std::fs::create_dir_all(d).unwrap(); write_wav(&format!("{d}/sd_{name}_{tag}.wav"), &x); }
        } }
        for (tag, snares) in [("off", false), ("on", true)] {
            let art = Art::Hit;
            // SD_ROLL_ONLY: only the roll with the snares on (for fitting the roll)
            if roll_only && tag == (if std::env::var("SD_ROLL_OFF").is_ok() { "on" } else { "off" }) { continue; }
            let mut sd = Snare::with_params(s as u8, sr(), params());
            sd.set_snares(snares);
            // SD_PRESS=seconds: the stroke is a buzz-roll stroke whose next stroke is this far away (the hand presses for
            // buzz_frac of it): the head with the stick held on it
            let press = std::env::var("SD_PRESS").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            sd.strike(Stroke { roll_interval: press, in_roll: press > 0.0, ..stroke(vel, art) });
            let t1 = std::time::Instant::now();
            let trace = std::env::var("SD_TRACE").is_ok() && tag == "on";
            let mut wf = Vec::new();
            let energy = std::env::var("SD_ENERGY").is_ok();
            let mut k_e = 0usize;
            let x: Vec<f64> = (0..(if roll_only { 0.0 } else { 1.0 } * sr()) as usize).map(|_| { let y = sd.tick(); if trace { wf.push((sd.wire_force, sd.last_force)); }
                if energy && k_e % (0.01 * sr()) as usize == 0 && k_e < (0.4 * sr()) as usize { let (lo, hi, kw) = if std::env::var("SD_ENERGY").map(|v| v == "2").unwrap_or(false) { sd.energies_scheme(320.0) } else { sd.energies(320.0) }; println!("    E {tag} t {:5.0} ms  head<320 {:10.3e}  head>320 {:10.3e}  wires KE {:10.3e}", k_e as f64 / sr() * 1e3, lo, hi, kw); }
                if std::env::var("SD_CONTACT").is_ok() && tag == "on" && [0usize, 2, 5, 10, 20, 50, 100].iter().any(|&ms| k_e == (ms as f64 * 1e-3 * sr()) as usize) {
                    let c = sd.wire_contact();
                    println!("    C t {:4.0} ms  head {:6.1} um  in contact: {}", k_e as f64 / sr() * 1e3, sd.carry_disp_max() * 1e6, c.iter().map(|x| format!("{:3.0}%", 100.0 * x.0)).collect::<Vec<_>>().join(" "));
                    println!("                force N   : {}", c.iter().map(|x| format!("{:5.2}", x.1)).collect::<Vec<_>>().join(" "));
                    println!("                gap um    : {}", c.iter().map(|x| format!("{:5.1}", -x.2 * 1e6)).collect::<Vec<_>>().join(" "));
                }
                k_e += 1; y }).collect();
            if energy { println!("    newton max iterations {}", sd.newton_max); }
            if std::env::var("SD_STICKE").is_ok() {
                // one stroke's energy: the stick's before, the stick's after it leaves, the head's (scheme energy) after
                let mut sd2 = Snare::with_params(s as u8, sr(), params());
                sd2.set_snares(snares);
                sd2.strike(stroke(vel, art));
                let e_in = sd2.stick_ke().0;
                let (mut e_out, mut seen) = (0.0, false);
                for _ in 0..(0.03 * sr()) as usize { sd2.tick(); let (e, on) = sd2.stick_ke(); if on { seen = true; } else if seen && e > 0.0 { e_out = e; } }
                let (a, b, c) = sd2.energies_scheme(320.0);
                println!("    stick energy {tag}: in {:.4e} J, stick out {:.4e}, head+wires {:.4e}, lost {:.2} %", e_in, e_out, a + b + c, 100.0 * (1.0 - (e_out + a + b + c) / e_in));
            }
            if trace {
                let n = (0.0005 * sr()) as usize;
                for (k, c) in wf.chunks(n).take(80).enumerate() {
                    let w = c.iter().map(|v| v.0).fold(0.0f64, f64::max); let f = c.iter().map(|v| v.1).fold(0.0f64, f64::max);
                    println!("    t {:4.1} ms  wire force max {:8.3} N  stick {:7.2} N", k as f64 * 0.5, w, f);
                }
            }
            let cpu = t1.elapsed().as_secs_f64();
            let pk = x.iter().fold(0.0f64, |a, v| a.max(v.abs()));
            println!("  snares {tag}: peak {:.1} dBFS, contact {:.2} ms, CPU {:.0} % of real time, finite {}", 20.0 * pk.log10(), sd.max_contact_samples as f64 / sr() * 1e3, cpu * 100.0, x.iter().all(|v| v.is_finite()));
            if let Some(d) = &dir { std::fs::create_dir_all(d).unwrap(); if !roll_only { write_wav(&format!("{d}/sd_{name}_{tag}.wav"), &x); } }
            // SD_ROLL=strokes/s: also a 2 s roll at that rate (velocity as above), alternating hands, then 1 s of ring
            if let (Some(d), Some(rate)) = (&dir, std::env::var("SD_ROLL").ok().and_then(|v| v.parse::<f64>().ok())) {
                let mut sd = Snare::with_params(s as u8, sr(), params());
                // as the plugin's roll with humanize 1 (src/module.rs): ±3 % in the interval, ±2 % in velocity
                let mut rng: u64 = 0x9E3779B97F4A7C15;
                let mut rnd = move || { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; (rng >> 11) as f64 / (1u64 << 53) as f64 - 0.5 };
                let mut next = 0usize;
                let mut y = Vec::with_capacity((3.0 * sr()) as usize);
                let mut lf: Vec<f64> = Vec::new();
                let mut vt: Vec<(bool, f64, f64, f64, f64)> = Vec::new();
                for i in 0..(3.0 * sr()) as usize {
                    if i < (2.0 * sr()) as usize && i == next {
                        let to_next = sr() / rate * (1.0 + 0.06 * rnd());
                        next = i + to_next as usize;
                        let rv = std::env::var("SD_ROLL_VEL").ok().and_then(|v| v.parse::<f64>().ok()).map_or(vel * 0.8, |v| v / 127.0);
                        let v = (if i > 0 { rv } else { vel } * (1.0 + 0.04 * rnd())).clamp(0.0, 1.0);
                        sd.strike(Stroke { in_roll: i > 0, roll_interval: to_next / sr(), ..stroke(v, art) });
                    }
                    y.push(sd.tick());
                    if std::env::var("SD_TRACE_ROLL").is_ok() && tag == "on" && i < (std::env::var("SD_TRACE_SECS").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.25) * sr()) as usize { lf.push(sd.last_force); }
                    if std::env::var("SD_TRACE_V").is_ok() && i < (0.3 * sr()) as usize {
                        let tr = sd.mallet_trace();
                        if vt.len() < tr.len() { vt.resize(tr.len(), (false, 0.0, 0.0, 0.0, 0.0)); }
                        for (k, &(act, v, f)) in tr.iter().enumerate() {
                            let st = &mut vt[k];
                            if act && f > 0.0 && !st.0 { st.0 = true; st.1 = st.4; st.2 = i as f64; }
                            if st.0 && (f <= 0.0 || !act) { st.0 = false;
                                let t = st.2 / sr() * 1e3;
                                println!("    slot {k} hit {t:6.1} ms  v_in {:5.3}  v_out {:6.3}  e {:4.2}  since last {:5.1} ms", st.1, v, -v / st.1, t - st.3);
                                st.3 = t; }
                            st.4 = v;
                        }
                    }
                }
                if !lf.is_empty() {
                    let (mut on, mut pk, mut t0) = (false, 0.0f64, 0usize);
                    for (i, f) in lf.iter().enumerate() {
                        if *f > 0.0 { if !on { on = true; t0 = i; pk = 0.0; } pk = pk.max(*f); }
                        else if on { on = false; println!("    contact at {:6.1} ms for {:4.2} ms, peak {:6.1} N", t0 as f64 / sr() * 1e3, (i - t0) as f64 / sr() * 1e3, pk); }
                    }
                }
                println!("  roll {tag} at {rate}/s: peak {:.1} dBFS, finite {}", 20.0 * y.iter().fold(0.0f64, |a, v| a.max(v.abs())).log10(), y.iter().all(|v| v.is_finite()));
                write_wav(&format!("{d}/sd_{name}_{tag}_roll.wav"), &y);
            }
        }
    }
}
