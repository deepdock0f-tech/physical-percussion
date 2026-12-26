//! CPU load of the whole rack as the plugin runs it (default slots, 8 m), silent and sounding, and its output for
//! comparing two versions sample by sample. Not part of the plugin.
//!
//!     cargo run --release --bin rack_load                 the loads, % of one core in real time
//!     cargo run --release --bin rack_load -- play         the loads of one instrument playing (best of 3 runs)
//!     cargo run --release --bin rack_load -- song         the loads of a score-like passage, by instrument, and its heaviest 128 samples
//!     cargo run --release --bin rack_load -- dump DIR     raw f32 stereo output of test phrases into DIR
use percussion_core::kind::{Kind, ALL};
use percussion_core::module::SlotSettings;
use percussion_core::rack::{default_config, Event, Msg, Rack, RackSettings, SlotConfig, MAX_SLOTS};
use std::time::Instant;

const SR: f64 = 48000.0;
const BLOCK: usize = 512;
type Settings = [SlotSettings; MAX_SLOTS];

fn settings(cfg: &[SlotConfig; MAX_SLOTS], dist: f64) -> Settings {
    std::array::from_fn(|i| {
        let mut s = SlotSettings { channel: i as u8, distance: dist, ..Default::default() };
        if let Some((k, _)) = cfg[i] { s.pan = k.default_pan(); s.position = k.default_position(); s.mute = k.default_mute(); s.roll_rate = k.default_roll_rate(); }
        s
    })
}
fn on(t: f64, ch: u8, key: u8, vel: f32) -> (f64, u8, Msg) { (t, ch, Msg::NoteOn { key, vel }) }

/// Plays `ev` (seconds, channel, message; sorted) for `secs`; returns the output (l, r interleaved) and the time spent
/// in each whole second.
fn play(rack: &mut Rack, rs: &RackSettings, ss: &dyn Fn(f64) -> Settings, ev: &[(f64, u8, Msg)], secs: f64) -> (Vec<f32>, Vec<f64>) {
    let n = (secs * SR) as usize;
    let mut out = Vec::with_capacity(2 * n);
    let mut cost = vec![0.0; secs.ceil() as usize];
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let (mut k, mut pos) = (0, 0);
    while pos < n {
        let m = BLOCK.min(n - pos);
        while k < ev.len() && ((ev[k].0 * SR) as usize) < pos + m {
            rack.push_event(Event { t: ((ev[k].0 * SR) as usize - pos) as u32, ch: ev[k].1, msg: ev[k].2 }); k += 1;
        }
        let s = ss(pos as f64 / SR);
        let t0 = Instant::now();
        rack.process(rs, &s, &mut l[..m], &mut r[..m]);
        cost[(pos as f64 / SR) as usize] += t0.elapsed().as_secs_f64();
        for i in 0..m { out.push(l[i]); out.push(r[i]); }
        pos += m;
    }
    (out, cost)
}

/// Denormals to zero on this thread, as nice-plug sets it around the plugin's `process` (without it the last traces of
/// a sound cost several times more on x86 than they do in the plugin).
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        let mut csr = 0u32;
        std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr);
        csr |= 1 << 15;
        std::arch::asm!("ldmxcsr [{}]", in(reg) &csr);
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut fpcr: u64;
        std::arch::asm!("mrs {}, fpcr", out(reg) fpcr);
        fpcr |= 1 << 24;
        std::arch::asm!("msr fpcr, {}", in(reg) fpcr);
    }
}

fn loads() {
    let rs = RackSettings::default();
    let full = default_config();
    let median = |v: &[f64]| { let mut v = v.to_vec(); v.sort_by(f64::total_cmp); 100.0 * v[v.len() / 2] };
    println!("never played (% of one core)");
    let mut one = [None; MAX_SLOTS]; one[0] = full[0];
    for (name, cfg, d) in [("no slots", [None; MAX_SLOTS], 8.0), ("Gran Cassa only", one, 8.0), ("default 11 slots", full, 8.0), ("default 11 slots, close mic (no reflections)", full, 0.0)] {
        let s = settings(&cfg, d);
        let (_, c) = play(&mut Rack::new(&cfg, SR), &rs, &|_| s, &[], 5.0);
        println!("  {name:46} {:6.3}", median(&c));
    }
    println!("one stroke (velocity 100) in the default 11 slots: load in its 1st second, median load of the next 9 s,");
    println!("load in the last second, and how long after the stroke everything has stopped");
    let s = settings(&full, 8.0);
    let show = |name: &str, ev: &[(f64, u8, Msg)]| {
        let mut rack = Rack::new(&full, SR);
        let (_, c) = play(&mut rack, &rs, &|_| s, ev, 1.0);
        let (_, d) = play(&mut rack, &rs, &|_| s, &[], 9.0);
        let mut t = 10.0;
        while !rack.is_idle() && t < 120.0 { play(&mut rack, &rs, &|_| s, &[], 0.5); t += 0.5; }
        let stop = if t >= 120.0 { "not within 120 s".into() } else if t == 10.0 { "within 10 s".into() } else { format!("{t:.1} s") };
        let (_, e) = play(&mut rack, &rs, &|_| s, &[], 3.0);
        println!("  {name:18} {:6.2} {:6.2} {:6.3}   {stop}", 100.0 * c[0], median(&d), median(&e));
    };
    for (i, k) in ALL.iter().take(MAX_SLOTS).enumerate() { show(k.name(), &[on(0.0, i as u8, 24, 100.0 / 127.0)]); }
    show("all at once", &(0..MAX_SLOTS).map(|i| on(0.0, i as u8, 24, 100.0 / 127.0)).collect::<Vec<_>>());
}

/// One instrument playing alone, 2 s from its first stroke: strokes every 0.5 s, or a roll held all the time. The best
/// of several runs (the machine's other work only adds), at 8 m and with the close microphone (no reflections).
fn playing() {
    let rs = RackSettings::default();
    println!("one instrument playing for 2 s (% of one core): {:>14} {:>14}", "8 m", "close mic");
    let only = std::env::var("ONLY").unwrap_or_default();
    for (kind, name, key, roll, beater, snares) in [
        (Kind::Snare, "stroke", 24u8, false, 0u8, true), (Kind::Snare, "roll", 25, true, 0, true), (Kind::Snare, "open rimshot", 29, false, 0, true),
        (Kind::Snare, "closed rimshot", 31, false, 0, true), (Kind::Snare, "stick on stick", 33, false, 0, true), (Kind::Snare, "rim only", 35, false, 0, true),
        (Kind::Snare, "stroke, snares off", 24, false, 0, false), (Kind::Snare, "roll, snares off", 25, true, 0, false), (Kind::Snare, "open rimshot, snares off", 29, false, 0, false),
        (Kind::Snare, "closed rimshot, snares off", 31, false, 0, false), (Kind::Snare, "stick on stick, snares off", 33, false, 0, false), (Kind::Snare, "rim only, snares off", 35, false, 0, false),
        (Kind::GranCassa, "stroke", 24, false, 0, true), (Kind::GranCassa, "roll", 25, true, 0, true), (Kind::GranCassa, "rute roll", 25, true, 3, true), (Kind::GranCassa, "hoop, rute", 29, false, 3, true),
        (Kind::Tomtom, "stroke", 24, false, 0, true), (Kind::Tomtom, "roll", 25, true, 0, true), (Kind::Tomtom, "rimshot", 29, false, 0, true),
        (Kind::SuspCymbal, "stroke, yarn mallet", 24, false, 0, true), (Kind::SuspCymbal, "roll, yarn mallet", 25, true, 0, true), (Kind::SuspCymbal, "stroke, stick", 24, false, 1, true), (Kind::SuspCymbal, "roll, timpani mallet", 25, true, 4, true), (Kind::SuspCymbal, "edge", 26, false, 0, true), (Kind::SuspCymbal, "scratch", 31, false, 0, true), (Kind::SuspCymbal, "superball", 32, true, 0, true), (Kind::SuspCymbal, "bow", 34, true, 0, true),
        (Kind::Piatti, "crash", 24, false, 0, true), (Kind::Piatti, "roll", 25, true, 0, true), (Kind::Piatti, "slide", 31, false, 0, true),
        (Kind::SleighBells, "slap", 24, false, 0, true), (Kind::SleighBells, "shake", 25, true, 0, true), (Kind::SleighBells, "shake, upright", 30, true, 0, true),
        (Kind::ThunderSheet, "large, one shake", 24, false, 0, true), (Kind::ThunderSheet, "large, shaken", 25, true, 0, true), (Kind::ThunderSheet, "small, shaken", 25, true, 1, true),
        (Kind::Almglocken, "largest bell", 24, false, 0, true), (Kind::Almglocken, "smallest bell", 35, false, 0, true),
        (Kind::SoundEffects, "slapstick", 24, false, 0, true), (Kind::SoundEffects, "hammer", 26, false, 0, true), (Kind::SoundEffects, "wind turned", 30, true, 0, true), (Kind::SoundEffects, "large thunder shaken", 32, true, 0, true),
        (Kind::WindMachine, "push", 24, false, 0, true), (Kind::WindMachine, "turned", 25, true, 0, true),
        (Kind::Tambourine, "stroke", 24, false, 0, true), (Kind::Tambourine, "shake", 25, true, 0, true), (Kind::Tambourine, "thumb roll", 30, true, 0, true),
    ] {
        let label = format!("{} {name}", kind.name());
        if !label.contains(&only) { continue; }
        let mut cfg = [None; MAX_SLOTS]; cfg[0] = Some((kind, kind.default_size()));
        let ev: Vec<_> = if roll { vec![on(0.0, 0, key, 0.7)] } else { (0..4).map(|j| on(0.5 * j as f64, 0, key, 0.7)).collect() };
        let load = |d: f64| {
            let mut s = settings(&cfg, d); s[0].beater = beater; s[0].snares = snares;
            (0..3).map(|_| play(&mut Rack::new(&cfg, SR), &rs, &|_| s, &ev, 2.0).1.iter().sum::<f64>() / 2.0).fold(f64::MAX, f64::min) * 100.0
        };
        println!("  {label:44} {:14.2} {:14.2}", load(8.0), load(0.0));
    }
    if !only.is_empty() && only != "all 12 slots" { return; }
    // twelve instruments at once, Sleigh Bells in the place of the Hammer (which has no roll): a roll held in every slot; and what silent slots cost
    let mut cfg = default_config(); for c in cfg.iter_mut() { if let Some((k, s)) = c { if *k == Kind::Hammer { (*k, *s) = (Kind::SleighBells, Kind::SleighBells.default_size()); } } }
    let s = settings(&cfg, 8.0);
    let load = |ev: &[(f64, u8, Msg)], secs: f64| (0..3).map(|_| { let c = play(&mut Rack::new(&cfg, SR), &rs, &|_| s, ev, secs).1; 100.0 * c.iter().sum::<f64>() / secs }).fold(f64::MAX, f64::min);
    let every: Vec<_> = (0..MAX_SLOTS as u8).map(|c| on(0.0, c, if c == 9 { 30 } else { 25 }, 0.7)).collect();
    println!("  {:44} {:14.2}", "all 12 slots, a roll in each (4 s)", load(&every, 4.0));
    println!("  {:44} {:14.2}", "all 12 slots, only Sleigh Bells shaking", load(&[on(0.0, 10, 25, 0.7)], 4.0));
    println!("  {:44} {:14.3}", "all 12 slots, nothing played", load(&[], 4.0));
}

/// Eight bars of a march (4/4 at 120): bass drum, snare, a roll, cymbals, a tom fill, a tam-tam, a triangle.
fn song() {
    use Kind::*;
    const M: usize = 128;
    let slot = |k: Kind| ALL.iter().position(|x| *x == k).unwrap() as u8;
    let mut ev: Vec<(f64, u8, Msg)> = vec![];
    let mut hold = |t: f64, d: f64, k: Kind, key: u8, vel: f32| { ev.push(on(t, slot(k), key, vel)); ev.push((t + d, slot(k), Msg::NoteOff { key })); };
    for bar in 0..8 {
        let t = 2.0 * bar as f64;
        hold(t, 0.2, GranCassa, 24, 0.75); hold(t + 1.0, 0.2, GranCassa, 24, 0.6);
        if bar % 4 < 3 { for (x, v) in [(0.0, 0.7), (1.0, 0.5), (1.5, 0.45), (2.0, 0.7), (2.5, 0.4), (2.75, 0.4), (3.0, 0.6), (3.5, 0.5)] { hold(t + 0.5 * x, 0.2, Snare, 24, v); } }
        else { hold(t, 2.0, Snare, 25, 0.6); hold(t, 2.0, SuspCymbal, 25, 0.5); }
        if bar % 4 == 0 { hold(t, 0.2, Piatti, 24, 0.8); }
        if bar == 4 { hold(t, 0.2, Tamtam, 24, 0.7); }
        if bar == 5 { for j in 0..8 { hold(t + 0.25 * j as f64, 0.2, Tomtom, 24, 0.6); } }
        if bar >= 6 { for j in 0..4 { hold(t + 0.5 * j as f64, 0.2, Triangle, 24, 0.5); } }
    }
    ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    let full = default_config();
    let load = |cfg: &[SlotConfig; MAX_SLOTS], ev: &[(f64, u8, Msg)]| {
        let (s, rs) = (settings(cfg, 8.0), RackSettings::default());
        let mut best = vec![f64::MAX; (18.0 * SR) as usize / M];
        for _ in 0..5 {
            let (mut rack, mut k, mut l, mut r) = (Rack::new(cfg, SR), 0, [0f32; M], [0f32; M]);
            // the first block also sets every instrument up for its distance: not a part of the playing
            rack.process(&rs, &s, &mut l, &mut r);
            for (b, best) in best.iter_mut().enumerate() {
                while k < ev.len() && ((ev[k].0 * SR) as usize) < (b + 1) * M { rack.push_event(Event { t: ((ev[k].0 * SR) as usize - b * M) as u32, ch: ev[k].1, msg: ev[k].2 }); k += 1; }
                let t0 = Instant::now();
                rack.process(&rs, &s, &mut l, &mut r);
                *best = best.min(t0.elapsed().as_secs_f64());
            }
        }
        (100.0 * best.iter().sum::<f64>() / 18.0, 100.0 * best.iter().fold(0.0f64, |a, &b| a.max(b)) * SR / M as f64)
    };
    println!("a passage of 18 s (% of one core): {:>10} {:>24}", "mean", "heaviest 128 samples");
    let show = |name: &str, x: (f64, f64)| println!("  {name:32} {:10.2} {:24.1}", x.0, x.1);
    show("all", load(&full, &ev));
    for k in [GranCassa, Snare, Tomtom, Triangle, SuspCymbal, Piatti, Tamtam] {
        let i = slot(k) as usize;
        let mut cfg = [None; MAX_SLOTS]; cfg[i] = full[i];
        show(k.name(), load(&cfg, &ev.iter().filter(|e| e.1 as usize == i).cloned().collect::<Vec<_>>()));
    }
}

fn dump(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let rs = RackSettings::default();
    let save = |name: String, x: Vec<f32>| {
        std::fs::write(format!("{dir}/{name}.f32"), x.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    };
    // ONLY=name: that instrument alone
    let only = std::env::var("ONLY").unwrap_or_default();
    std::thread::scope(|sc| for (i, kind) in ALL.iter().take(MAX_SLOTS).enumerate().filter(|(_, k)| k.name().contains(&only)) { let (rs, save) = (&rs, &save); sc.spawn(move || {
        flush_denormals();
        let ch = i as u8;
        // strokes on every key in use, a fast run, rolls (the second with the hand on) with CC11 moving, a damp, silence, and
        // strokes after it
        let mut ev = vec![];
        for (j, key) in [24u8, 29, 31, 33, 35].iter().enumerate() { ev.push(on(0.6 * j as f64, ch, *key, 0.3 + 0.12 * j as f32)); }
        for j in 0..16 { ev.push(on(4.0 + 0.07 * j as f64, ch, 24, 0.4 + 0.035 * j as f32)); }
        ev.push((6.9, ch, Msg::Cc { cc: 64, value: 0.0 })); ev.push((8.4, ch, Msg::Cc { cc: 64, value: 1.0 }));
        for (j, key) in [25u8, 25, 32].iter().enumerate() {
            let t = 5.5 + 1.5 * j as f64;
            ev.push(on(t, ch, *key, 0.6));
            for c in 0..10 { ev.push((t + 0.1 * c as f64, ch, Msg::Cc { cc: 11, value: 0.3 + 0.06 * c as f32 })); }
            ev.push((t + 1.2, ch, Msg::NoteOff { key: *key }));
        }
        ev.push(on(10.0, ch, 24, 0.9)); ev.push((10.5, ch, Msg::Cc { cc: 64, value: 0.0 })); ev.push((20.0, ch, Msg::Cc { cc: 64, value: 1.0 })); // damp
        for (j, t) in [28.0, 28.2, 32.0, 32.5].iter().enumerate() { ev.push(on(*t, ch, 24, 0.4 + 0.15 * j as f32)); }
        ev.sort_by(|a, b| a.0.total_cmp(&b.0));
        for size in 0..kind.sizes().len() as u8 {
            for dist in [0.0, 1.0, 8.0] {
                if dist != 8.0 && size != kind.default_size() { continue; }
                let mut cfg = [None; MAX_SLOTS]; cfg[i] = Some((*kind, size));
                let s = settings(&cfg, dist);
                let (x, _) = play(&mut Rack::new(&cfg, SR), rs, &|_| s, &ev, 36.0);
                save(format!("{}_{size}_{dist}m", kind.name().replace(' ', "")), x);
            }
        }
    }); });
    if !only.is_empty() && only != "all 12 slots" { return; }
    // the default rack, everything together, and the distance moving while the slots sound and while they are silent
    let cfg = default_config();
    let ev: Vec<_> = (0..200).map(|j| on(0.11 * j as f64 + if j >= 100 { 35.0 } else { 0.0 }, (j * 7 % 11) as u8, 24 + (j * 5 % 12) as u8, 0.2 + 0.0035 * j as f32))
        .chain((0..11).map(|c| (57.0, c as u8, Msg::Cc { cc: 11, value: 0.5 }))).collect();
    let mut ev = ev; ev.sort_by(|a, b| a.0.total_cmp(&b.0));
    for k in 24..36 { for c in 0..11 { ev.push((57.5, c, Msg::NoteOff { key: k })); } }
    let (s8, s3) = (settings(&cfg, 8.0), settings(&cfg, 3.0));
    let (x, _) = play(&mut Rack::new(&cfg, SR), &rs, &|_| s8, &ev, 62.0);
    save("all_8m".into(), x);
    let (x, _) = play(&mut Rack::new(&cfg, SR), &rs, &|t| if (5.0..47.0).contains(&t) { s3 } else { s8 }, &ev, 62.0);
    save("all_moving".into(), x);
}

fn main() {
    flush_denormals();
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) { Some("dump") => dump(&a[2]), Some("play") => playing(), Some("song") => song(), _ => loads() }
}
