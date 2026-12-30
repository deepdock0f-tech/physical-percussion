//! How the level of every stroke and held sound follows the velocity (or CC11), for the Dynamic range knob
//! (docs/SPEC.md §4i). Every size, usual spot, 48 kHz, the model alone (no reflections, no balance).
//!
//! `cargo run --release --bin dyn_measure`        prints the curves
//! `cargo run --release --bin dyn_measure write [kind=Snare]`  writes src/dynamics_table.rs (that instrument's rows alone; all: about 5 minutes)
//!
//! `cargo run --release --bin dyn_measure check`  the slot's levels with the knob at its lowest
//!
//! A stroke's level is the highest value of the 50 ms mean square (`dynamics::Follower`), the mean (in dB) of four
//! strokes; a roll's the mean square of the second half of 1.6 s at the usual speed; a held sound's is the mean square over the last part of a long hold. `rise`: how long a held sound takes from
//! soft to loud when CC11 jumps (63 % of the way in dB).
use percussion_core::dynamics::{interpolate, Follower, HELD, HIT, POINTS, ROLL, VELS};
use percussion_core::keymap::Art;
use percussion_core::kind::{Kind, ALL};
use percussion_core::module::{ChannelState, Module, SlotSettings};
use percussion_core::model::{self, Hold, Model, Stroke};
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex};

const SR: f64 = 48000.0;

#[derive(Clone, Copy, Debug)]
struct Job { kind: Kind, size: u8, art: u8, beater: u8, roll: bool }

fn db(ms: f64) -> f64 { 10.0 * ms.max(1e-30).log10() }

fn strike(m: &mut dyn Model, j: Job, vel: f64) {
    let art = if j.art == HIT { Art::Hit } else { Art::Extra(j.art) };
    let interval = if j.roll { 1.0 / j.kind.default_roll_rate() } else { 0.0 };
    m.strike(Stroke { art, vel, in_roll: j.roll, roll_interval: interval, position: j.kind.default_position(), beater: j.kind.beaters()[j.beater as usize], muffle: false, hand: false });
}

/// The top of the 50 ms level of one stroke.
fn stroke(m: &mut dyn Model, j: Job, vel: f64) -> f64 {
    strike(m, j, vel);
    let mut f = Follower::new(SR);
    let (mut top, mut at) = (0.0f64, 0);
    for i in 0..(2.5 * SR) as usize {
        if f.push(m.tick()) > top { top = f.ms; at = i; }
        if i > at + (0.25 * SR) as usize { break; }
    }
    m.silence();
    db(top)
}

/// The level of a roll that has run for a while.
fn roll(m: &mut dyn Model, j: Job, vel: f64) -> f64 {
    let step = (SR / j.kind.default_roll_rate()) as usize;
    let n = (1.6 * SR) as usize;
    let mut sum = 0.0;
    strike(m, Job { roll: false, ..j }, vel);
    for i in 1..n { if i % step == 0 { strike(m, j, vel); } let y = m.tick(); if i >= n / 2 { sum += y * y; } }
    m.silence();
    db(sum / (n - n / 2) as f64)
}

fn held(m: &mut dyn Model, j: Job, vel: f64) -> f64 {
    let art = if j.art == ROLL { Hold::ROLL } else { j.art };
    m.hold(Some(Hold { art, level: vel }));
    let (mut sum, n) = (0.0, (6.0 * SR) as usize);
    for i in 0..n { let y = m.tick(); if i >= n / 3 { sum += y * y; } }
    m.hold(None); m.silence();
    db(sum / (n - n / 3) as f64)
}

/// seconds from CC11's jump 32 → 112 until the 50 ms level has gone 63 % of its way (dB)
fn rise(m: &mut dyn Model, j: Job, curve: &[f64; POINTS]) -> f64 {
    let art = if j.art == ROLL { Hold::ROLL } else { j.art };
    let at = |v: f64| interpolate(curve, v);
    let goal = at(32.0) + 0.63 * (at(112.0) - at(32.0));
    m.hold(Some(Hold { art, level: 32.0 / 127.0 }));
    for _ in 0..(3.0 * SR) as usize { m.tick(); }
    m.hold(Some(Hold { art, level: 112.0 / 127.0 }));
    let mut f = Follower::new(SR);
    let mut t = 0.0;
    for i in 0..(6.0 * SR) as usize { if db(f.push(m.tick())) >= goal { t = i as f64 / SR; break; } }
    m.hold(None); m.silence();
    t
}

/// The nearest curve that never falls (pool adjacent violators): chance makes a few points come out below their neighbours.
fn never_falling(c: [f64; POINTS]) -> [f64; POINTS] {
    let mut pools: Vec<(f64, usize)> = vec![];
    for x in c {
        pools.push((x, 1));
        while pools.len() > 1 && pools[pools.len() - 2].0 > pools[pools.len() - 1].0 {
            let (b, a) = (pools.pop().unwrap(), pools.pop().unwrap());
            pools.push(((a.0 * a.1 as f64 + b.0 * b.1 as f64) / (a.1 + b.1) as f64, a.1 + b.1));
        }
    }
    let mut v: Vec<f64> = pools.iter().flat_map(|&(x, n)| std::iter::repeat(x).take(n)).collect();
    // Where a sound sets in only at some velocity (the balls of the Sleigh Bells, the thunder sheet) the level just above it would
    // be read far too low between the points, and brought up far too much: a silent point (here: more
    // than 60 dB below the next) counts as 3 dB below the next, any other as at most 24 dB below it.
    for i in (0..POINTS - 1).rev() { v[i] = if v[i] < v[i + 1] - 60.0 { v[i + 1] - 3.0 } else { v[i].max(v[i + 1] - 24.0) }; }
    std::array::from_fn(|i| v[i])
}

/// Through the slot with the knob at its lowest: the range that comes out, and how far any velocity's level and peak rise over
/// those of velocity 127.
fn check() {
    let only = std::env::args().find_map(|a| a.strip_prefix("kind=").map(String::from));
    let mut jobs = vec![];
    for kind in ALL {
        if only.as_ref().is_some_and(|o| *o != format!("{kind:?}")) { continue; }
        for b in 0..kind.beaters().len() { if !kind.beaters()[b].is_reserved() { for key in 0..12u8 {
        if kind.is_tuned() && ![0, 5, 11].contains(&key) { continue; }
        if b > 0 && key > 1 { continue; }
        // the other sizes with the plain stroke and its roll
        for size in 0..kind.sizes().len() as u8 { if size == kind.default_size() || (key < 2 && b == 0) { jobs.push((kind, size, b as u8, key)); } }
    } } } }
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) { s.spawn(|| loop {
        let Some(&(kind, size, beater, key)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
        let mut m = Module::new(kind, size, SR);
        let ss = |knob| SlotSettings { beater, dyn_range: knob, humanize: 0.0, position: kind.default_position(), roll_rate: kind.default_roll_rate(), ..Default::default() };
        let mut take = |vel: f64, knob: f64| {
            let (ss, ch) = (ss(knob), ChannelState::default());
            m.reset(); m.apply_settings(&ss);
            m.note_on(key, key, vel / 127.0, &ss, &ch, 120.0);
            let (mut f, mut top, mut peak) = (Follower::new(SR), 0.0f64, 0.0f64);
            for _ in 0..(if kind == Kind::ThunderSheet { 3.0 } else { 1.0 } * SR) as usize { let y = m.tick(&ss, &ch, 120.0); peak = peak.max(y.abs()); top = top.max(f.push(y)); }
            (db(top), 20.0 * peak.max(1e-15).log10())
        };
        let (l0, p0) = take(127.0, 1.0);
        if l0 < -200.0 { continue; } // a free key
        let (n1, _) = take(1.0, 1.0);
        let (l, p) = take(127.0, 0.0);
        let mut line = format!("{:14} size {size} key {key:2} beater {beater}: natural {:6.1}  narrowest {:5.1}  127 {:+.2} dB |", format!("{kind:?}"), l0 - n1, l - take(1.0, 0.0).0, l - l0);
        let (mut lm, mut pm) = ((-300.0, 0.0), (p - p0, 127.0));
        for v in [2.0, 3.0, 6.0, 10.0, 12.0, 14.0, 20.0, 26.0, 40.0, 56.0, 72.0, 88.0, 104.0, 120.0] {
            let (a, b) = take(v, 0.0);
            line += &format!("{:6.1}", a - l0);
            if a - l0 > lm.0 { lm = (a - l0, v); } if b - p0 > pm.0 { pm = (b - p0, v); }
        }
        println!("{line} | level {:+.1} at {}, peak {:+.1} at {}", lm.0, lm.1, pm.0, pm.1);
    }); });
}

/// A stroke into the ring of another, with the knob at its lowest: the level after the second stroke against each stroke
/// having its own gain (rendered apart, and what the instrument itself makes of it with the knob at natural), over the first 100 ms and from 0.3 to 0.5 s.
fn check_pairs() {
    let mut jobs = vec![];
    for kind in [Kind::GranCassa, Kind::Snare, Kind::Tomtom, Kind::Triangle, Kind::SuspCymbal, Kind::Tamtam, Kind::Woodblocks, Kind::BellPlates, Kind::Tambourine] {
        for (a, b) in [(110.0, 40.0), (110.0, 70.0), (70.0, 40.0), (40.0, 110.0)] { for gap in [0.2, 1.0] { jobs.push((kind, a, b, gap)); } }
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) { s.spawn(|| loop {
        let Some(&(kind, a, b, gap)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
        let set = |knob| SlotSettings { dyn_range: knob, humanize: 0.0, position: kind.default_position(), mute: 127, ..Default::default() };
        let at = (gap * SR) as usize;
        let n = at + (0.6 * SR) as usize;
        let deviation = |knob: f64| {
        let render = |hits: &[(usize, f64)]| {
            let (mut m, ss, ch) = (Module::new(kind, kind.default_size(), SR), set(knob), ChannelState::default());
            m.apply_settings(&ss);
            (0..n).map(|i| { for &(t, v) in hits { if t == i { m.note_on(0, 0, v / 127.0, &ss, &ch, 120.0); } } m.tick(&ss, &ch, 120.0) }).collect::<Vec<f64>>()
        };
        let (both, first, second) = (render(&[(0, a), (at, b)]), render(&[(0, a)]), render(&[(at, b)]));
        let level = |y: &dyn Fn(usize) -> f64, from: f64, to: f64| { let r = at + (from * SR) as usize..at + (to * SR) as usize; let n = r.len() as f64; db(r.map(|i| y(i) * y(i)).sum::<f64>() / n) };
        let ideal = |i: usize| first[i] + second[i];
        (level(&|i| second[i], 0.0, 0.1) - level(&|i| first[i], 0.0, 0.1), level(&|i| both[i], 0.0, 0.1) - level(&ideal, 0.0, 0.1), level(&|i| both[i], 0.3, 0.5) - level(&ideal, 0.3, 0.5))
        };
        let ((_, n0, n1), (ring, d0, d1)) = (deviation(1.0), deviation(0.0));
        println!("{:12} {a:3.0} then {b:3.0} after {gap:.1} s: ring {ring:6.1} dB under the stroke | 0-100 ms {d0:+.1} dB (natural {n0:+.1}), 300-500 ms {d1:+.1} dB (natural {n1:+.1})", format!("{kind:?}"));
    }); });
}

fn main() {
    if std::env::args().any(|a| a == "pairs") { return check_pairs(); }
    if std::env::args().any(|a| a == "check") { return check(); }
    let write = std::env::args().any(|a| a == "write");
    // kind=Snare: that instrument alone, the table's other rows stay
    let only = std::env::args().find_map(|a| a.strip_prefix("kind=").map(String::from));
    let mut jobs = vec![];
    for kind in ALL {
        if only.as_ref().is_some_and(|o| *o != format!("{kind:?}")) { continue; }
        if kind == Kind::SoundEffects { continue; } // its parts are the four instruments
        for size in 0..kind.sizes().len() as u8 { for (b, beater) in kind.beaters().iter().enumerate() {
            if beater.is_reserved() { continue; }
            let mut push = |art, roll| jobs.push(Job { kind, size, art, beater: b as u8, roll });
            push(HIT, false);
            if kind.has_roll() && !kind.roll_held() && (b == 0 || kind != Kind::Tambourine) { push(HIT, true); } // (the shake)
            for i in 0..5 {
                // played with something of its own, whatever the slot's beater
                if b > 0 && matches!((kind, i), (Kind::SuspCymbal, 1 | 4) | (Kind::Tamtam, 1) | (Kind::Tambourine, 2)) { continue; }
                if kind.extra_has_single(i) { push(i, false); }
                if kind.extra_has_roll(i) { push(i, true); }
            }
            if b == 0 {
                if kind.roll_held() { push(ROLL, true); }
                for i in 0..5 { if kind.extra_held(i).is_some() { push(HELD + i, true); } }
            }
        } }
    }
    let next = AtomicUsize::new(0);
    let out = Mutex::new(vec![None; jobs.len()]);
    std::thread::scope(|s| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) { s.spawn(|| loop {
        let k = next.fetch_add(1, Ordering::Relaxed);
        let Some(&j) = jobs.get(k) else { break };
        let mut m = model::build(j.kind, j.size, SR);
        m.set_humanize(0.0);
        let is_held = (HELD..=ROLL).contains(&j.art);
        let job = Job { art: if is_held && j.art != ROLL { j.art - HELD } else { j.art }, ..j };
        let curve: [f64; POINTS] = std::array::from_fn(|i| {
            let v = VELS[i] / 127.0;
            if is_held { held(&mut *m, job, v) } else { if j.roll { roll(&mut *m, job, v) } else {
                // four strokes; where the keys are notes, four of them
                (0..4u8).map(|k| { if j.kind.is_tuned() { m.pick(k * 11 / 3); } stroke(&mut *m, job, v).max(-250.0) }).sum::<f64>() / 4.0
            } }
        });
        let curve = never_falling(curve);
        let r = if is_held { rise(&mut *m, job, &curve) } else { 0.0 };
        out.lock().unwrap()[k] = Some((curve, r));
    }); });
    let out = out.into_inner().unwrap();
    for (j, o) in jobs.iter().zip(&out) {
        let (c, r) = o.unwrap();
        print!("{:14}{} {:4}{:>17} {} ", format!("{:?}", j.kind), j.size, j.art, j.kind.beaters()[j.beater as usize].name, if j.roll { "roll" } else { "    " });
        for x in c { print!("{x:7.1}"); }
        println!("  range {:5.1}{}", c[POINTS - 1] - c[0], if r > 0.0 { format!("  rise {r:.2} s") } else { String::new() });
    }
    if write {
        let mut t = String::from("//! Generated by `cargo run --release --bin dyn_measure write`; do not edit. Levels (dB) at the velocities `dynamics::VELS`.\n\nuse crate::dynamics::Curve;\nuse crate::kind::Kind::*;\n\n");
        let old = std::fs::read_to_string("src/dynamics_table.rs").unwrap_or_default();
        let mut rows = vec![];
        for kind in ALL {
            let head = format!("    Curve {{ kind: {kind:?},");
            let new: Vec<String> = jobs.iter().zip(&out).filter(|(j, _)| j.kind == kind).map(|(j, o)| {
                let (c, r) = o.unwrap();
                let c: Vec<String> = c.iter().map(|x| format!("{x:.1}")).collect();
                format!("{head} size: {}, art: {}, beater: {}, roll: {}, db: [{}], rise: {:.2} }},", j.size, j.art, j.beater, j.roll, c.join(", "), r)
            }).collect();
            if new.is_empty() { rows.extend(old.lines().filter(|l| l.starts_with(&head)).map(String::from)); } else { rows.extend(new); }
        }
        t += &format!("pub static TABLE: [Curve; {}] = [\n{}\n", rows.len(), rows.join("\n"));
        t += "];\n";
        std::fs::write("src/dynamics_table.rs", t).expect("run from the repository's root");
    }
}
