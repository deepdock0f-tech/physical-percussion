//! Early reflections (about 3–30 ms) of a room, per slot, so that each instrument sits at its own place.
//! No late reverb: that is left to the DAW (owner's decision 2026-12-18, docs/SPEC.md §4e).
//!
//! Each slot feeds its own delay line. `TAPS` reflections per slot, at fixed pseudo-random times in 3–30 ms
//! (different for every slot: different positions in the room), with amplitudes ∝ (t0 / t)^½ and random signs (chosen so that the
//! drum's lowest modes are not cancelled),
//! each sent more to the left or the right (a reflection from one side wall) with a bias towards the slot's pan.
//! The level of the reflections against the direct sound was fitted to the owner's reference recording
//! (docs/GRAN_CASSA.md §7.9): direct 0.3, reflections up to 1.15 (t = 3 ms). The sum is normalised so that the
//! energy of an impulse is the same with or without the reflections. Built (allocates) in `new`; `process` does not.

pub const TAPS: usize = 12;
const MAX_DELAY_S: f64 = 0.032;

pub struct Early {
    buf: Vec<f64>,       // one delay line per slot, `len` samples each
    len: usize,
    pos: usize,
    delay: Vec<usize>,   // per slot, per tap (samples)
    gain: Vec<f64>,      // per slot, per tap (signed, before the level)
    side: Vec<f64>,      // per slot, per tap: −1 left .. +1 right
}

/// Per tap and the whole set at a given level: (direct gain, reflection gain), energy-normalised.
pub fn mix_gains(level_db: f64, taps_energy: f64) -> (f64, f64) {
    let r = 10f64.powf(level_db / 20.0);
    let n = (1.0 + r * r * taps_energy).sqrt();
    (1.0 / n, r / n)
}

impl Early {
    pub fn new(slots: usize, sr: f64) -> Self {
        let len = (MAX_DELAY_S * sr) as usize + 2;
        let mut e = Early { buf: vec![0.0; slots * len], len, pos: 0, delay: vec![0; slots * TAPS], gain: vec![0.0; slots * TAPS], side: vec![0.0; slots * TAPS] };
        for s in 0..slots {
            let mut h = 0x9E37_79B9_7F4A_7C15u64 ^ ((s as u64 + 1) * 0xBF58_476D_1CE4_E5B9);
            let mut rnd = || { h ^= h << 13; h ^= h >> 7; h ^= h << 17; (h >> 11) as f64 / (1u64 << 53) as f64 };
            let mut t = [0.0; TAPS];
            for k in 0..TAPS {
                t[k] = 0.003 + 0.027 * rnd();
                let i = s * TAPS + k;
                e.delay[i] = ((t[k] * sr) as usize).clamp(1, len - 1);
                e.side[i] = 2.0 * rnd() - 1.0;
            }
            // Signs: a reflection's sign is not known. Of 256 random sets, keep one that does not cancel the
            // drum's lowest modes (20–80 Hz stays at least at the direct sound) and colours 80–500 Hz least
            // (smallest peak of the response there), so that no single line of the drum is lifted.
            let (mut best, mut best_cost) = ([1.0; TAPS], f64::INFINITY);
            for _ in 0..256 {
                let mut g = [0.0; TAPS];
                for k in 0..TAPS { g[k] = (if rnd() < 0.5 { -1.0 } else { 1.0 }) * (0.004 / t[k]).sqrt() / 0.3; }
                let (dg, rg) = mix_gains(0.0, g.iter().map(|v| v * v).sum());
                let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
                let mut f = 20.0;
                while f <= 500.0 {
                    let (mut re, mut im) = (dg, 0.0);
                    for k in 0..TAPS {
                        let w = 2.0 * std::f64::consts::PI * f * (e.delay[s * TAPS + k] as f64 / sr);
                        re += rg * g[k] * w.cos(); im -= rg * g[k] * w.sin();
                    }
                    let m = (re * re + im * im).sqrt();
                    if f <= 80.0 { lo = lo.min(m) } else { hi = hi.max(m) }
                    f += 1.0;
                }
                let cost = if lo > dg { hi } else { f64::INFINITY };
                if cost < best_cost { best_cost = cost; best = g; }
            }
            e.gain[s * TAPS..(s + 1) * TAPS].copy_from_slice(&best);
        }
        e
    }

    /// Σ gain² of one slot's taps (the reflections' energy against a direct sound of 1).
    pub fn taps_energy(&self, slot: usize) -> f64 { self.gain[slot * TAPS..(slot + 1) * TAPS].iter().map(|g| g * g).sum() }

    pub fn reset(&mut self) { for x in self.buf.iter_mut() { *x = 0.0; } }

    /// Push one slot's mono sample and return its reflections (left, right), before the level.
    /// Call `advance` once per sample after all slots.
    #[inline]
    pub fn tick(&mut self, slot: usize, x: f64, pan: f64) -> (f64, f64) {
        let base = slot * self.len;
        self.buf[base + self.pos] = x;
        let (mut l, mut r) = (0.0, 0.0);
        for k in 0..TAPS {
            let i = slot * TAPS + k;
            let p = (self.pos + self.len - self.delay[i]) % self.len;
            let v = self.buf[base + p] * self.gain[i];
            // side of this reflection, pulled towards the source's side; constant power
            let s = (0.7 * self.side[i] + 0.3 * pan).clamp(-1.0, 1.0);
            let a = (s + 1.0) * std::f64::consts::FRAC_PI_4;
            l += v * a.cos() * std::f64::consts::SQRT_2; r += v * a.sin() * std::f64::consts::SQRT_2;
        }
        (l, r)
    }

    #[inline]
    pub fn advance(&mut self) { self.pos = (self.pos + 1) % self.len; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_are_in_3_to_30_ms_and_the_mix_keeps_the_energy() {
        let sr = 48000.0;
        let e = Early::new(12, sr);
        assert!(e.delay.iter().all(|&d| d as f64 >= 0.0029 * sr && d as f64 <= 0.0301 * sr));
        for s in 0..12 {
            let te = e.taps_energy(s);
            let (d, r) = mix_gains(0.0, te);
            assert!((d * d + r * r * te - 1.0).abs() < 1e-12);
            assert!(r * r * te > d * d); // the reflections carry more energy than the direct sound (fitted)
        }
        // the lowest modes (20–80 Hz) are not cancelled: the response stays at least that of the direct sound
        for s in 0..12 {
            let (dg, rg) = mix_gains(0.0, e.taps_energy(s));
            for f in 20..=80 {
                let (mut re, mut im) = (dg, 0.0);
                for k in 0..TAPS {
                    let w = 2.0 * std::f64::consts::PI * f as f64 * e.delay[s * TAPS + k] as f64 / sr;
                    re += rg * e.gain[s * TAPS + k] * w.cos(); im -= rg * e.gain[s * TAPS + k] * w.sin();
                }
                assert!((re * re + im * im).sqrt() > dg, "slot {s} {f} Hz");
            }
        }
        // slots differ (different places in the room)
        assert!(e.delay[0..TAPS] != e.delay[TAPS..2 * TAPS]);
    }
}
