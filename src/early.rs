//! Early reflections of the stage, per slot, and the listener's distance: the same room as physical-timpani's
//! Distance control (its `ensemble::room`, owner 2026-11-27), so that the two plugins sit in one hall
//! (owner 2026-12-19: "timpaniは1m〜10mの間で調整できる。それと同じにしないと、馴染まない").
//! No late reverb: that is left to the DAW (owner's decision 2026-12-18, docs/SPEC.md §4e).
//!
//! Image sources of a shoebox stage up to order 3: the instrument and every mirrored copy of it in the floor, walls
//! and ceiling reach the listener with their own delay R/c and spreading 1/R (relative to the direct sound), times
//! the reflection coefficients of the surfaces they bounced off. Each bounce passes the sound through a one-pole
//! low-pass at `SCATTER_HZ` (above it a surface scatters rather than mirrors; the scattered part belongs to the
//! reverb). The reflections are picked up by a spaced omni pair (left / right channel). Built (allocates) in `new`;
//! `update` and `block` never allocate.

/// Stage, as physical-timpani's `ensemble::room` (class D estimates there).
pub mod room {
    pub const W: f64 = 20.0;  // stage width (x, centred on 0), m
    pub const L: f64 = 15.0;  // depth (y: 0 = back wall, audience towards +y), m
    pub const H: f64 = 12.0;  // height (z), m
    pub const SRC_Y: f64 = 1.5;  // the percussion on the back riser, 1.5 m in front of the back wall (as the timpani)
    pub const SRC_Z: f64 = 0.9;  // height of the sounding surface
    pub const LIS_Z: f64 = 2.5;  // listener / main microphone height
    pub const MIC_SPACING: f64 = 0.6;
    pub const R_FLOOR: f64 = 0.6; pub const R_WALL: f64 = 0.8; pub const R_CEIL: f64 = 0.7;
    pub const MAX_IMAGES: usize = 64;
    pub const SCATTER_HZ: f64 = 1500.0;
    pub const ORDER: i32 = 3;
    /// Where an instrument stands across the stage for its pan (m; pan ±1 = ±3 m from the centre), as the timpani
    pub const PAN_TO_X: f64 = 3.0;

    fn img(s: f64, i: i32, a: f64, b: f64) -> f64 {
        let w = b - a;
        match i { 1 => 2.0 * b - s, -1 => 2.0 * a - s, 2 => s - 2.0 * w, -2 => s + 2.0 * w, 3 => 2.0 * b - s + 2.0 * w, -3 => 2.0 * a - s - 2.0 * w, _ => s }
    }
    /// (delay in s relative to the direct sound, gain relative to the direct sound, number of bounces) of each image
    /// up to order `ORDER`, heard by an omni microphone at `lis_x` across the stage, `dist` m in front of the source
    /// row (the hall side does not reflect).
    pub fn images(src_x: f64, dist: f64, lis_x: f64, out: &mut [(f64, f64, f64); MAX_IMAGES]) -> usize {
        let (sx, sy, sz) = (src_x, SRC_Y, SRC_Z);
        let (lx, ly, lz) = (lis_x, SRC_Y + dist, LIS_Z);
        let direct = ((sx).powi(2) + (sy - ly).powi(2) + (sz - lz).powi(2)).sqrt().max(0.1);
        let mut n = 0;
        for ix in -3i32..=3 { for iy in -1i32..=0 { for iz in -3i32..=3 {
            let order = ix.abs() + iy.abs() + iz.abs();
            if order == 0 || order > ORDER { continue; }
            let x = img(sx, ix, -W / 2.0, W / 2.0);
            let y = if iy == 0 { sy } else { -sy };
            let z = img(sz, iz, 0.0, H);
            let r = ((x - lx).powi(2) + (y - ly).powi(2) + (z - lz).powi(2)).sqrt();
            let (floors, ceils) = match iz { 1 => (0, 1), 2 | -2 => (1, 1), 3 => (1, 2), -1 => (1, 0), -3 => (2, 1), _ => (0, 0) };
            let g = R_WALL.powi(ix.abs() + iy.abs()) * R_FLOOR.powi(floors) * R_CEIL.powi(ceils) * direct / r;
            if n < MAX_IMAGES { out[n] = ((r - direct) / 343.0, g, order as f64); n += 1; }
        } } }
        n
    }
}

/// Distance the instruments' own sound was fitted at (m): the level falls as `REF_DIST / d` when the
/// "Distance lowers level" switch is on.
pub const REF_DIST: f64 = 1.0;
/// Default listener distance (m)
pub const DEFAULT_DISTANCE: f64 = 8.0;
/// Distance used for the stereo angle of the nearest listener (m), as physical-timpani's CLOSE_ANGLE_D
pub const CLOSE_ANGLE_D: f64 = 1.3;

/// Distance below which the slot plays the close microphone (no room), m (physical-timpani: Distance < 0.2).
pub const CLOSE_D: f64 = 0.2;

/// Stereo pan of the direct sound of an instrument at stage position `pos` (pan units) heard from `dist` m in front:
/// the angle it is seen at, ±45° = fully left / right (as physical-timpani's `direct_pan`).
pub fn direct_pan(pos: f64, dist: f64) -> f64 {
    let d = if dist < CLOSE_D { CLOSE_ANGLE_D } else { dist.max(CLOSE_ANGLE_D) };
    ((pos * room::PAN_TO_X).atan2(d) / std::f64::consts::FRAC_PI_4).clamp(-1.0, 1.0)
}

/// Air absorption over `dist` m beyond the fitted `REF_DIST`, as a first-order low-pass (bilinear) that loses exactly
/// the right amount at 10 kHz: 0.005 dB/m at 1 kHz, ∝ f^1.5 (20 °C, 50 % humidity; the law physical-timpani uses per
/// mode, after ISO 9613-1; B). Returns (b0, b1, a1) of y = b0 x + b1 x₋₁ − a1 y₋₁; at `REF_DIST` it passes everything.
pub fn air_lowpass(dist: f64, sr: f64) -> (f64, f64, f64) {
    let loss_db = 0.005 * 10f64.powf(1.5) * (dist - REF_DIST).max(0.0);
    if loss_db < 1e-6 { return (1.0, 0.0, 0.0); }
    let w = (std::f64::consts::PI * 10000.0 / sr).tan();
    let k = w / (10f64.powf(loss_db / 10.0) - 1.0).sqrt();
    (k / (1.0 + k), k / (1.0 + k), (k - 1.0) / (1.0 + k))
}

pub struct Early {
    // per slot: three delay lines (`len` each) of the sound after 1, 2 and 3 bounces' scattering low-passes
    buf: Vec<Vec<f32>>,
    mask: usize,
    pos: usize,
    lp: Vec<[f32; 3]>,
    a: f32,
    taps: Vec<[(usize, f32, f32); 2 * room::MAX_IMAGES]>, // (bounces − 1)·len + delay, gain left, gain right
    n: Vec<usize>,
    key: Vec<(f64, f64)>,
    energy: Vec<f64>, // Σ g² of one microphone's reflections, relative to the direct sound
    sr: f64,
    // the scattered part (only where `set_scatter`): per slot, a delay line of the sound minus its first
    // low-pass (the part one bounce scatters, s(f) = 1 − |H(f)|²) and its diffuse taps (delay, gain left, gain right)
    sbuf: Vec<Vec<f32>>,
    staps: Vec<Vec<(usize, f32, f32)>>,
    scatter: Vec<bool>,
    /// `parted`: slot k plays only the images k, k + slots, k + 2 slots ..
    parted: bool,
}

/// Samples worked on at a time.
pub const BLOCK: usize = 32;

/// Pulses per image and microphone for the scattered part, and how far behind the mirror path they spread
/// (a share of the image's extra path; D: Lambert scattering off a surface reaches the listener over paths from the
/// whole lit area, longer than the mirror path by up to a comparable amount)
pub const SCATTER_PULSES: usize = 3;
pub const SCATTER_SPREAD: f64 = 0.5;

impl Early {
    pub fn new(slots: usize, sr: f64) -> Self {
        let len = ((0.2 * sr) as usize).next_power_of_two();
        Early {
            buf: vec![vec![0.0; 3 * len]; slots], mask: len - 1, pos: 0, lp: vec![[0.0; 3]; slots],
            a: (1.0 - (-2.0 * std::f64::consts::PI * room::SCATTER_HZ / sr).exp()) as f32,
            taps: vec![[(0, 0.0, 0.0); 2 * room::MAX_IMAGES]; slots], n: vec![0; slots],
            key: vec![(f64::NAN, f64::NAN); slots], energy: vec![0.0; slots], sr,
            sbuf: vec![vec![0.0; len]; slots], staps: (0..slots).map(|_| Vec::with_capacity(2 * room::MAX_IMAGES * SCATTER_PULSES)).collect(),
            scatter: vec![false; slots], parted: false,
        }
    }

    /// The reflections of one large instrument, whose parts are not equally far from the listener's mirror images: each
    /// image is fed by another mixture of the parts (one slot per mixture), so that direct sound and reflections do not
    /// form a comb, as those of a point would.
    pub fn parted(mixtures: usize, sr: f64) -> Self { Early { parted: true, ..Early::new(mixtures, sr) } }

    /// Also play the part of each reflection that the surfaces scatter instead of mirroring (off by default).
    pub fn set_scatter(&mut self, k: usize, on: bool) {
        if self.scatter[k] != on { self.scatter[k] = on; self.key[k] = (f64::NAN, f64::NAN); }
    }

    /// Recompute a slot's taps when its distance or position changed (no allocation).
    pub fn update(&mut self, k: usize, dist: f64, pan: f64) {
        if self.key[k] == (dist, pan) { return; }
        self.key[k] = (dist, pan);
        self.staps[k].clear();
        let mut im = [(0.0, 0.0, 0.0); room::MAX_IMAGES];
        let (mut c, mut e) = (0, 0.0);
        for side in 0..2 {
            let m = room::images(pan * room::PAN_TO_X, dist, (side as f64 - 0.5) * room::MIC_SPACING, &mut im);
            for (i, &(dt, g, order)) in im[..m].iter().enumerate() {
                if self.parted && i % self.n.len() != k { continue; }
                let d = (dt * self.sr).round() as usize;
                if d == 0 || d > self.mask - BLOCK { continue; }
                let d = d + (order as usize - 1) * (self.mask + 1);
                self.taps[k][c] = if side == 0 { (d, g as f32, 0.0) } else { (d, 0.0, g as f32) };
                if side == 0 { e += g * g; }
                c += 1;
                if self.scatter[k] {
                    // the scattered energy g² (its spectrum s(f) comes from the high-pass buffer) as pulses of random
                    // sign spread over [mirror delay, mirror delay × (1 + SCATTER_SPREAD)], different for each microphone
                    let d0 = (dt * self.sr).round();
                    let a = (g / (SCATTER_PULSES as f64).sqrt()) as f32;
                    let mut h = (k as u64 + 1) * 0x9E37_79B9_7F4A_7C15 ^ ((d0 as u64) << 8) ^ side as u64;
                    for _ in 0..SCATTER_PULSES {
                        h ^= h << 13; h ^= h >> 7; h ^= h << 17;
                        let u = (h >> 11) as f64 / (1u64 << 53) as f64;
                        let dd = ((d0 * (1.0 + SCATTER_SPREAD * u)) as usize).min(self.mask - BLOCK);
                        let sg = if h & 1 == 0 { a } else { -a };
                        if self.staps[k].len() < self.staps[k].capacity() {
                            self.staps[k].push(if side == 0 { (dd, sg, 0.0) } else { (dd, 0.0, sg) });
                        }
                    }
                }
            }
        }
        self.n[k] = c; self.energy[k] = e;
    }

    /// Σ g² of one slot's reflections against a direct sound of 1 (one microphone).
    pub fn energy(&self, k: usize) -> f64 { self.energy[k] }

    pub fn reset(&mut self) {
        for b in self.buf.iter_mut().chain(self.sbuf.iter_mut()) { for x in b.iter_mut() { *x = 0.0; } }
        for z in self.lp.iter_mut() { *z = [0.0; 3]; }
    }

    /// Feed one slot's sound `x` (at most `BLOCK` samples from the present one on) and write its reflections over the same
    /// samples into `l` and `r`. Call `skip(n)` once per `n` samples after all slots.
    pub fn block(&mut self, k: usize, x: &[f64], l: &mut [f32; BLOCK], r: &mut [f32; BLOCK]) {
        let len = self.mask + 1;
        let (p, n, a, scatter) = (self.pos, x.len().min(BLOCK), self.a, self.scatter[k]);
        let (buf, lp, sb) = (&mut self.buf[k], &mut self.lp[k], &mut self.sbuf[k]);
        for (i, &v) in x[..n].iter().enumerate() {
            let m = v as f32;
            let at = (p + i) & self.mask;
            lp[0] += a * (m - lp[0]); lp[1] += a * (lp[0] - lp[1]); lp[2] += a * (lp[1] - lp[2]);
            buf[at] = lp[0]; buf[len + at] = lp[1]; buf[2 * len + at] = lp[2];
            if scatter { sb[at] = m - lp[0]; }
        }
        *l = [0.0; BLOCK]; *r = [0.0; BLOCK];
        // one path at a time over the whole block (its delay is short of the line's length by at least a block, so
        // what is read has not been written over)
        let mut add = |line: &[f32], d: usize, tl: f32, tr: f32| {
            let (out, g) = if tl != 0.0 { (&mut *l, tl) } else { (&mut *r, tr) };
            let from = (p + len - d) & (len - 1);
            if from + BLOCK <= len {
                let src: &[f32; BLOCK] = line[from..from + BLOCK].try_into().unwrap();
                for i in 0..BLOCK { out[i] += g * src[i]; }
            } else { for i in 0..n { out[i] += g * line[(from + i) & (len - 1)]; } }
        };
        for &(d, tl, tr) in self.taps[k][..self.n[k]].iter() { add(&buf[d / len * len..(d / len + 1) * len], d % len, tl, tr); }
        if scatter { for &(d, tl, tr) in self.staps[k].iter() { add(sb, d, tl, tr); } }
    }

    /// Move on by `n` samples (after every slot's `block`, or when no slot sounds).
    pub fn skip(&mut self, n: usize) { self.pos = (self.pos + n) & self.mask; }

    /// Empty one slot's delay lines (they were not fed for a while: close microphone). No allocation.
    pub fn clear(&mut self, k: usize) { self.buf[k].fill(0.0); self.sbuf[k].fill(0.0); self.lp[k] = [0.0; 3]; }

    /// Samples of silence after which a slot's delay lines hold nothing any more (the mirror and the
    /// scattered part's alike, all of one length): their whole length, after 20 ms in
    /// which the low-passes in front of them (1500 Hz, and the air's) die away by far more than f32's range.
    pub fn drain(&self) -> u32 { (self.mask + 1) as u32 + (0.02 * self.sr).ceil() as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflections_grow_with_distance_and_arrive_after_the_direct_sound() {
        let mut e = Early::new(2, 48000.0);
        e.update(0, 1.0, 0.0);
        let near = e.energy(0);
        e.update(0, 10.0, 0.0);
        let far = e.energy(0);
        assert!(near > 0.2 && far > near, "{near} {far}");
        // an impulse: nothing comes back before 1 ms, something does within 30 ms
        e.reset();
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        let mut x = [0.0; BLOCK]; x[0] = 1.0;
        e.block(0, &x, &mut l, &mut r); e.skip(BLOCK);
        assert!(l.iter().chain(&r).all(|&v| v == 0.0));
        let mut got = 0.0;
        for _ in 0..(0.03 * 48000.0) as usize / BLOCK { e.block(0, &[0.0; BLOCK], &mut l, &mut r); got += l.iter().chain(&r).map(|v| v.abs()).sum::<f32>(); e.skip(BLOCK); }
        assert!(got > 0.0);
    }

    /// blocks of any length give the same samples
    #[test]
    fn block_length_does_not_matter() {
        let x: Vec<f64> = (0..40000u64).map(|i| (i.wrapping_mul(0x9E3779B97F4A7C15) >> 40) as f64 / 1e7 - 0.8).collect();
        let run = |lens: &[usize]| {
            let mut e = Early::new(1, 48000.0);
            e.set_scatter(0, true); e.update(0, 8.0, -0.4);
            let (mut l, mut r, mut out, mut i, mut k) = ([0.0; BLOCK], [0.0; BLOCK], vec![], 0, 0);
            while i < x.len() {
                let n = lens[k % lens.len()].min(x.len() - i);
                e.block(0, &x[i..i + n], &mut l, &mut r); e.skip(n);
                out.extend(l[..n].iter().zip(&r[..n]).map(|(a, b)| (*a, *b)));
                i += n; k += 1;
            }
            out
        };
        assert_eq!(run(&[1]), run(&[BLOCK, 7, 1, 19]));
    }

    #[test]
    fn air_absorption_at_10_khz() {
        let sr = 48000.0;
        assert_eq!(air_lowpass(1.0, sr), (1.0, 0.0, 0.0));
        let (b0, b1, a1) = air_lowpass(10.0, sr);
        let w = 2.0 * std::f64::consts::PI * 10000.0 / sr;
        let (c, s) = (w.cos(), w.sin());
        let num = ((b0 + b1 * c).powi(2) + (b1 * s).powi(2)).sqrt();
        let den = ((1.0 + a1 * c).powi(2) + (a1 * s).powi(2)).sqrt();
        let db = 20.0 * (num / den).log10();
        assert!((db + 0.005 * 10f64.powf(1.5) * 9.0).abs() < 0.01, "{db}");
    }

    #[test]
    fn direct_pan_narrows_with_distance() {
        assert!(direct_pan(-0.8, 1.0) < direct_pan(-0.8, 10.0));
        assert!(direct_pan(-0.8, 10.0) < 0.0);
        assert_eq!(direct_pan(0.0, 5.0), 0.0);
    }
}
