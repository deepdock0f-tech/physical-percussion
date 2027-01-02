//! Loops shared by the modal instruments (Gran Cassa, Tomtom, Snare Drum), written so that the compiler can use SIMD
//! (sums kept in several partial sums: they differ from a plain loop by rounding only), and the contact force solver.
//!
//! The drums' modes are kept in single precision (`Coeffs`, `step`), in a form that loses nothing by it (docs/CPU.md §11).
//! Only `new`s and `Coeffs::resize` allocate.

use crate::simd::{Lanes, F4};

/// Modes per chunk: the loops run over whole chunks, and chunks are what `Runs` switches off.
pub const CHUNK: usize = 8;

/// Dot product with eight partial sums.
#[inline]
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    let (ca, cb) = (a[..n].chunks_exact(CHUNK), b[..n].chunks_exact(CHUNK));
    let mut t = 0.0;
    for (x, y) in ca.remainder().iter().zip(cb.remainder()) { t += x * y; }
    let mut s = [0.0f64; CHUNK];
    for (x, y) in ca.zip(cb) { for l in 0..CHUNK { s[l] += x[l] * y[l]; } }
    t + sum(s)
}
#[inline]
fn sum(s: [f64; CHUNK]) -> f64 { ((s[0] + s[1]) + (s[2] + s[3])) + ((s[4] + s[5]) + (s[6] + s[7])) }

/// The same in single precision, with sixteen partial sums.
#[inline]
pub fn dot32(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len().min(b.len());
    let (ca, cb) = (a[..n].chunks_exact(16), b[..n].chunks_exact(16));
    let mut t = 0.0;
    for (x, y) in ca.remainder().iter().zip(cb.remainder()) { t += *x as f64 * *y as f64; }
    let mut s = [0.0f32; 16];
    for (x, y) in ca.zip(cb) { for l in 0..16 { s[l] += x[l] * y[l]; } }
    t + s.iter().map(|&v| v as f64).sum::<f64>()
}

/// a = b f (`first`) or a += b f, in single precision and whole chunks of 16
#[inline]
pub fn add32(a: &mut [f32], b: &[f32], f: f32, first: bool) {
    for (a, b) in a.chunks_exact_mut(16).zip(b.chunks_exact(16)) {
        let (a, b): (&mut [f32; 16], &[f32; 16]) = (a.try_into().unwrap(), b.try_into().unwrap());
        let mut x = [0f32; 16];
        for l in 0..16 { x[l] = b[l] * f; }
        if !first { for l in 0..16 { x[l] += a[l]; } }
        *a = x;
    }
}

/// Where the whole groups of four in a..e end: the loops below run over them with `F4`, then over the few modes left with `f32`.
#[inline(always)]
fn fours(a: usize, e: usize) -> usize { a + (e - a) / F4::N * F4::N }

/// q and v += Σ rows[u] f[u]; returns the share of it in `step`'s two sums of the sound (`gb`, `gc`: how the modes are heard).
#[inline]
pub fn push_rows<const U: usize>(q: &mut [f32], v: &mut [f32], gb: &[f32], gc: &[f32], rows: [&[f32]; U], f: [f32; U]) -> (f64, f64) {
    #[inline(always)]
    fn part<L: Lanes, const U: usize>(q: &mut [f32], v: &mut [f32], gb: &[f32], gc: &[f32], rows: [&[f32]; U], f: [f32; U]) -> (f64, f64) {
        let n = q.len();
        let (v, gb, gc, rows, f) = (&mut v[..n], &gb[..n], &gc[..n], rows.map(|r| &r[..n]), f.map(L::splat));
        let (mut sb, mut sc) = (L::splat(0.0), L::splat(0.0));
        let mut i = 0;
        while i + L::N <= n {
            let mut d = L::load(rows[0], i) * f[0];
            for u in 1..U { d += L::load(rows[u], i) * f[u]; }
            (L::load(q, i) + d).store(q, i);
            (L::load(v, i) + d).store(v, i);
            sb += L::load(gb, i) * d; sc += L::load(gc, i) * d;
            i += L::N;
        }
        (sb.sum(), sc.sum())
    }
    let (n, m) = (q.len(), fours(0, q.len()));
    let x = part::<F4, U>(&mut q[..m], v, gb, gc, rows, f);
    let y = part::<f32, U>(&mut q[m..], &mut v[m..n], &gb[m..n], &gc[m..n], rows.map(|r| &r[m..n]), f);
    (x.0 + y.0, x.1 + y.1)
}

/// A blow of force `f` on the modes with the weights `w`: q and v += b w f. Returns as `push_rows`.
#[inline]
pub fn push(q: &mut [f32], v: &mut [f32], c: &Coeffs, w: &[f32], f: f64) -> (f64, f64) {
    #[inline(always)]
    fn part<L: Lanes>(q: &mut [f32], v: &mut [f32], b: &[f32], w: &[f32], gb: &[f32], gc: &[f32], f: f32) -> (f64, f64) {
        let n = q.len();
        let (v, b, w, gb, gc, f) = (&mut v[..n], &b[..n], &w[..n], &gb[..n], &gc[..n], L::splat(f));
        let (mut sb, mut sc) = (L::splat(0.0), L::splat(0.0));
        let mut i = 0;
        while i + L::N <= n {
            let d = L::load(b, i) * L::load(w, i) * f;
            (L::load(q, i) + d).store(q, i);
            (L::load(v, i) + d).store(v, i);
            sb += L::load(gb, i) * d; sc += L::load(gc, i) * d;
            i += L::N;
        }
        (sb.sum(), sc.sum())
    }
    let (n, m, f) = (q.len(), fours(0, q.len()), f as f32);
    let x = part::<F4>(&mut q[..m], v, &c.b, w, &c.gb, &c.gc, f);
    let y = part::<f32>(&mut q[m..], &mut v[m..n], &c.b[m..n], &w[m..n], &c.gb[m..n], &c.gc[m..n], f);
    (x.0 + y.0, x.1 + y.1)
}

/// Dot product of a double and a single precision row (analysis only: slow).
pub fn dot_mixed(a: &[f64], b: &[f32]) -> f64 { a.iter().zip(b).map(|(a, b)| a * *b as f64).sum() }

/// The modes that still sound, as runs [start, end) of whole chunks (the last one may be shorter).
pub struct Runs { runs: Vec<(usize, usize)>, n: usize, all: bool }
impl Runs {
    /// Allocates for `n` modes, all on.
    pub fn new(n: usize) -> Self { let mut r = Runs { runs: Vec::with_capacity(n / CHUNK + 4), n, all: false }; r.wake(); r }
    pub fn wake(&mut self) { if !self.all { self.runs.clear(); self.runs.push((0, self.n)); self.all = true; } }
    /// Only the modes below `upto` on (all others at rest).
    pub fn wake_only(&mut self, upto: usize) { if upto >= self.n { self.all = false; return self.wake(); } self.runs.clear(); self.runs.push((0, upto)); self.all = false; }
    /// Switches on the modes below `upto`; those above it stay as they are (on where they still sound).
    pub fn wake_to(&mut self, upto: usize) {
        if self.all { return; }
        if upto >= self.n { return self.wake(); }
        if self.runs.first().is_some_and(|&(a, b)| a == 0 && b >= upto) { return; }
        let old = self.runs.len();
        self.runs.push((0, upto));
        for r in 0..old {
            let (a, b) = self.runs[r];
            if b <= upto { continue; }
            let last = self.runs.last_mut().unwrap();
            if a <= last.1 { last.1 = b; } else { self.runs.push((a, b)); }
        }
        self.runs.drain(..old);
    }
    #[inline]
    pub fn get(&self) -> &[(usize, usize)] { &self.runs }
    pub fn is_empty(&self) -> bool { self.runs.is_empty() }
    /// Switches off the chunks for which `on(start, end)` is false (it may set their modes to rest).
    fn keep(&mut self, mut on: impl FnMut(usize, usize) -> bool) {
        // the new list is built behind the old one and then moved down (together at most two entries per two chunks)
        let old = self.runs.len();
        for r in 0..old {
            let (a, b) = self.runs[r];
            let mut open: Option<usize> = None;
            let mut i = a;
            while i < b {
                let e = (i + CHUNK).min(b);
                if on(i, e) { open.get_or_insert(i); } else if let Some(s) = open.take() { self.runs.push((s, i)); }
                i = e;
            }
            if let Some(s) = open { self.runs.push((s, b)); }
        }
        self.runs.drain(..old);
        self.all = false;
    }
    /// From mode `from` on, switches off (and sets to rest) the chunks in which every mode's amplitude is below its limit. `inv_w2`:
    /// 1 / (4 sin²(ω dt / 2)), which turns the step q − q₁ into an amplitude; `lim2`: the limits squared.
    pub fn cull(&mut self, from: usize, q: &mut [f64], q1: &mut [f64], inv_w2: &[f64], lim2: &[f64]) {
        self.keep(|i, e| {
            let on = i < from || (i..e).any(|k| { let v = q[k] - q1[k]; q[k] * q[k] + v * v * inv_w2[k] > lim2[k] });
            if !on { q[i..e].fill(0.0); q1[i..e].fill(0.0); }
            on
        });
    }
    /// The same for the modes of `step` (v = q − q₁).
    pub fn cull32(&mut self, from: usize, q: &mut [f32], v: &mut [f32], c: &Coeffs) {
        self.keep(|i, e| {
            let on = i < from || (i..e).any(|k| q[k] * q[k] + v[k] * v[k] * c.inv_w2[k] > c.lim2[k]);
            if !on { q[i..e].fill(0.0); v[i..e].fill(0.0); }
            on
        });
    }
}

/// What `step` returns: the change in this sample of Σ gb v and Σ gc v (the sound), and the strain energies Σ kb q², Σ kc q².
#[derive(Clone, Copy, Default)]
pub struct Sums { pub ab: f64, pub ac: f64, pub eb: f64, pub ec: f64 }

/// The modes' coefficients in single precision, set from the double precision ones a mode is worked out in.
///
/// The recursion q⁺ = a1 q − a2 q₁ − T q (T the tension term) is kept as q and v = q − q₁:
///     a = −(d v + (e + T) q),  v += a,  q += v,   d = 1 − a2, e = 1 + a2 − a1.
/// The same scheme, but the two small numbers that hold a mode's decay and pitch are kept with all their digits (a1 and a2
/// themselves lie so close to 2 and 1 that single precision would shift the low modes), and the sound, Σ g a, is summed
/// directly instead of as a small difference of two large sums.
#[derive(Default)]
pub struct Coeffs { d: Vec<f32>, e: Vec<f32>, pub b: Vec<f32>, bkb: Vec<f32>, bkc: Vec<f32>, cmax: Vec<f32>, pub gb: Vec<f32>, pub gc: Vec<f32>, kb: Vec<f32>, kc: Vec<f32>, inv_w2: Vec<f32>, lim2: Vec<f32> }
impl Coeffs {
    /// Allocates.
    pub fn resize(&mut self, n: usize) {
        for x in [&mut self.d, &mut self.e, &mut self.b, &mut self.bkb, &mut self.bkc, &mut self.cmax, &mut self.gb, &mut self.gc, &mut self.kb, &mut self.kc, &mut self.inv_w2, &mut self.lim2] { x.resize(n, 0.0); }
    }
    /// mode i: the recursion, its force input, its stiffness on each head, the most that the tension term may be
    pub fn set(&mut self, i: usize, a1: f64, a2: f64, b: f64, kb: f64, kc: f64, cmax: f64) {
        self.d[i] = (1.0 - a2) as f32; self.e[i] = (1.0 + a2 - a1) as f32; self.b[i] = b as f32;
        self.bkb[i] = (b * kb) as f32; self.bkc[i] = (b * kc) as f32; self.kb[i] = kb as f32; self.kc[i] = kc as f32; self.cmax[i] = cmax as f32;
    }
    /// mode i: how it is heard from each head, and when it is taken to be at rest (see `Runs::cull`)
    pub fn hear(&mut self, i: usize, gb: f64, gc: f64, inv_w2: f64, lim2: f64) {
        self.gb[i] = gb as f32; self.gc[i] = gc as f32; self.inv_w2[i] = inv_w2 as f32; self.lim2[i] = lim2 as f32;
    }
}

/// One sample over the modes a..e, in one of these forms (all known at compile time):
/// TEN: the tension term and the strain energies; CAP: the tension term is held at `cmax`; KC: these modes have a part on
/// the second head (`bkc`, `kc` ≠ 0).
fn run<const TEN: bool, const CAP: bool, const KC: bool>(q: &mut [f32], v: &mut [f32], c: &Coeffs, (a, e): (usize, usize), tb: f32, tc: f32, s: &mut Sums) {
    #[inline(always)]
    fn part<L: Lanes, const TEN: bool, const CAP: bool, const KC: bool>(q: &mut [f32], v: &mut [f32], c: &Coeffs, (a, e): (usize, usize), tb: f32, tc: f32, s: &mut Sums) {
        let (q, v) = (&mut q[a..e], &mut v[a..e]);
        let n = q.len();
        let (d, es, bkb, bkc, cmax, gb, gc, kb, kc) = (&c.d[a..e], &c.e[a..e], &c.bkb[a..e], &c.bkc[a..e], &c.cmax[a..e], &c.gb[a..e], &c.gc[a..e], &c.kb[a..e], &c.kc[a..e]);
        let (tb, tc, o) = (L::splat(tb), L::splat(tc), L::splat(0.0));
        let (mut ab, mut ac, mut eb, mut ec) = (o, o, o, o);
        let mut i = 0;
        while i + L::N <= n {
            let (q0, v0) = (L::load(q, i), L::load(v, i));
            let mut k = L::load(es, i);
            if TEN {
                let mut t = L::load(bkb, i) * tb;
                if KC { t += L::load(bkc, i) * tc; }
                if CAP { t = t.min(L::load(cmax, i)); }
                k += t;
            }
            let acc = -(L::load(d, i) * v0 + k * q0);
            let v1 = v0 + acc;
            let q1 = q0 + v1;
            v1.store(v, i); q1.store(q, i);
            ab += L::load(gb, i) * acc; ac += L::load(gc, i) * acc;
            if TEN {
                let q2 = q1 * q1;
                eb += L::load(kb, i) * q2;
                if KC { ec += L::load(kc, i) * q2; }
            }
            i += L::N;
        }
        s.ab += ab.sum(); s.ac += ac.sum(); s.eb += eb.sum(); s.ec += ec.sum();
    }
    let m = fours(a, e);
    part::<F4, TEN, CAP, KC>(q, v, c, (a, m), tb, tc, s);
    part::<f32, TEN, CAP, KC>(q, v, c, (m, e), tb, tc, s);
}

/// One sample over the modes that are on; modes from `nk` on have no part on the second head (their stiffness there is 0).
/// `tb`, `tc`: the heads' tension above rest, `ten`: with that term; `cap`: held at `cmax`.
#[inline]
pub fn step(runs: &Runs, nk: usize, q: &mut [f32], v: &mut [f32], c: &Coeffs, tb: f64, tc: f64, ten: bool, cap: bool) -> Sums {
    let mut s = Sums::default();
    let (tb, tc) = (tb as f32, tc as f32);
    for &(a, e) in runs.get() {
        let mid = nk.clamp(a, e);
        for (r, kc) in [((a, mid), true), ((mid, e), false)] {
            if r.0 == r.1 { continue; }
            match (ten, cap, kc) {
                (false, _, _) => run::<false, false, false>(q, v, c, r, tb, tc, &mut s),
                (true, false, true) => run::<true, false, true>(q, v, c, r, tb, tc, &mut s),
                (true, false, false) => run::<true, false, false>(q, v, c, r, tb, tc, &mut s),
                (true, true, true) => run::<true, true, true>(q, v, c, r, tb, tc, &mut s),
                (true, true, false) => run::<true, true, false>(q, v, c, r, tb, tc, &mut s),
            }
        }
    }
    s
}

/// The strain energies Σ kb q², Σ kc q² (after a blow has moved the modes).
#[inline]
pub fn strain(runs: &Runs, nk: usize, q: &[f32], c: &Coeffs) -> (f64, f64) {
    // (four sums side by side: one alone would wait for each addition)
    fn sum(q: &[f32], k: &[f32]) -> f64 {
        let n = q.len();
        let (k, mut s, mut i) = (&k[..n], [F4::splat(0.0); 4], 0);
        let at = |i: usize| { let x = F4::load(q, i); F4::load(k, i) * (x * x) };
        while i + 16 <= n { s[0] += at(i); s[1] += at(i + 4); s[2] += at(i + 8); s[3] += at(i + 12); i += 16; }
        while i + 4 <= n { s[0] += at(i); i += 4; }
        ((s[0] + s[1]) + (s[2] + s[3])).sum() + (i..n).map(|i| (k[i] * q[i] * q[i]) as f64).sum::<f64>()
    }
    let part = |k: &[f32], end: usize| {
        let mut s = 0.0;
        for &(a, e) in runs.get() {
            let e = e.min(end);
            if a >= e { continue; }
            s += sum(&q[a..e], &k[a..e]);
        }
        s
    };
    (part(&c.kb, usize::MAX), part(&c.kc, nk))
}

/// The force F of a one-sided contact F = k d^α (1 + λ (d − d_prev) / dt), d = free − c F. The left side rises with F
/// and the right side falls, so there is one root: Newton's method kept inside a bracket (4–6 evaluations).
/// `guess`: a first try, such as the force of the sample before (0 = none).
#[inline]
pub fn contact_force(free: f64, c: f64, k: f64, alpha: f64, lambda: f64, d_prev: f64, dt: f64, guess: f64) -> f64 {
    if free <= 0.0 || c <= 0.0 { return 0.0; }
    let (mut lo, mut hi) = (0.0, free / c);
    // parting so fast that the damping cancels the force: still touching, so not quite 0
    if 1.0 + lambda * (free - d_prev) / dt <= 0.0 { return hi * 1e-15; }
    let mut f = if guess > lo && guess < hi { guess } else { 0.5 * hi };
    for _ in 0..60 {
        let d = free - c * f;
        let (mut phi, mut slope) = (0.0, 0.0);
        if d > 0.0 {
            let rate = 1.0 + lambda * (d - d_prev) / dt;
            if rate > 0.0 {
                let e = k * if alpha == 1.5 { d * d.sqrt() } else { d.powf(alpha) };
                phi = e * rate;
                slope = c * e * (alpha * rate / d + lambda / dt);
            }
        }
        if f < phi { lo = f } else { hi = f }
        let mut next = f - (f - phi) / (1.0 + slope);
        if !(next > lo && next < hi) { next = 0.5 * (lo + hi); }
        let step = (next - f).abs();
        f = next;
        if step <= 1e-12 * f { break; }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_force_is_the_root() {
        for (alpha, lambda) in [(1.5, 0.5), (3.0, 0.5), (2.1, 0.0), (1.5, 0.12)] {
            for free in [1e-9, 1e-6, 1e-4, 3e-3] { for d_prev in [-1e-5, 0.0, 0.5 * free, 2.0 * free] { for guess in [0.0, 1.0, 1e4] {
                let (c, k, dt) = (1e-8, 5e6, 1.0 / 48000.0);
                let f = contact_force(free, c, k, alpha, lambda, d_prev, dt, guess);
                let phi = |f: f64| { let d: f64 = free - c * f; if d <= 0.0 { 0.0 } else { k * d.powf(alpha) * (1.0 + lambda * (d - d_prev) / dt).max(0.0) } };
                let (mut lo, mut hi) = (0.0, free / c);
                for _ in 0..200 { let m = 0.5 * (lo + hi); if m < phi(m) { lo = m } else { hi = m } }
                assert!((f - lo).abs() <= 1e-9 * lo + 1e-14 * free / c, "{alpha} {lambda} {free} {d_prev} {guess}: {f} {lo}");
            } } }
        }
    }

    #[test]
    fn single_precision_keeps_pitch_decay_and_sound() {
        // the lowest and slowest modes are the hard ones: 20 Hz with a T60 of 23 s, 30 s long, against the exact solution
        let dt = 1.0 / 48000.0;
        for (f, g) in [(20.0, 0.3), (45.0, 0.5), (300.0, 2.0), (6000.0, 20.0)] {
            let (w, r) = (2.0 * std::f64::consts::PI * f, f64::exp(-g * dt));
            let (a1, a2) = (2.0 * r * (w * dt).cos(), r * r);
            let mut c = Coeffs::default(); c.resize(1);
            c.set(0, a1, a2, 1.0, 0.0, 0.0, 0.0); c.hear(0, 1.0, 0.0, 1.0, 0.0);
            let x = |n: f64| r.powf(n) * (w * dt * n).cos();
            let (mut q, mut v) = ([1.0f32], [(x(0.0) - x(-1.0)) as f32]);
            let runs = Runs::new(1);
            let (mut worst, mut last) = (0.0f64, 0.0);
            for n in 1..(30.0 / dt) as usize {
                let s = step(&runs, 1, &mut q, &mut v, &c, 0.0, 0.0, false, false);
                let n = n as f64;
                let env = (w * dt).powi(2) * r.powf(n);
                if env < 1e-25 { break; }
                last = (s.ab - (x(n) - 2.0 * x(n - 1.0) + x(n - 2.0))).abs() / env;
                worst = worst.max(last);
            }
            // (3e-3 rad after 10⁵ rad: the pitch is off by a few parts in 10⁸)
            assert!(worst < 5e-3, "{f} Hz: {worst:e} (at the end {last:e})");
        }
    }

    #[test]
    fn culling_keeps_the_loud_chunks() {
        let n = 5 * CHUNK + 3;
        let (mut q, mut q1) = (vec![1e-6; n], vec![1e-6; n]);
        for k in [0, 1, 3] { q[k * CHUNK..(k + 1) * CHUNK].fill(1e-12); q1[k * CHUNK..(k + 1) * CHUNK].fill(1e-12); }
        q[CHUNK + 2] = 1.0;
        let mut r = Runs::new(n);
        let (iw, lim) = (vec![1.0; n], vec![1e-20; n]);
        r.cull(0, &mut q, &mut q1, &iw, &lim);
        assert_eq!(r.get(), &[(CHUNK, 3 * CHUNK), (4 * CHUNK, n)]);
        assert!(q[..CHUNK].iter().all(|&x| x == 0.0) && q[CHUNK + 2] == 1.0);
        q.fill(0.0); q1.fill(0.0);
        r.cull(0, &mut q, &mut q1, &iw, &lim);
        assert!(r.is_empty());
        r.wake();
        assert_eq!(r.get(), &[(0, n)]);
    }

    #[test]
    fn waking_the_first_modes_keeps_the_others() {
        let n = 6 * CHUNK;
        let mut r = Runs::new(n);
        let (iw, lim) = (vec![1.0; n], vec![1e-20; n]);
        let (mut q, mut q1) = (vec![0.0; n], vec![0.0; n]);
        q[4 * CHUNK + 1] = 1.0;
        r.cull(0, &mut q, &mut q1, &iw, &lim);
        assert_eq!(r.get(), &[(4 * CHUNK, 5 * CHUNK)]);
        r.wake_to(2 * CHUNK + 5);
        assert_eq!(r.get(), &[(0, 2 * CHUNK + 5), (4 * CHUNK, 5 * CHUNK)]);
        r.wake_to(2 * CHUNK + 5);
        assert_eq!(r.get(), &[(0, 2 * CHUNK + 5), (4 * CHUNK, 5 * CHUNK)]);
        r.wake_to(4 * CHUNK + 5);
        assert_eq!(r.get(), &[(0, 5 * CHUNK)]);
        r.wake_to(n);
        assert_eq!(r.get(), &[(0, n)]);
        r.wake_only(CHUNK);
        assert_eq!(r.get(), &[(0, CHUNK)]);
        r.wake_to(CHUNK);
        assert_eq!(r.get(), &[(0, CHUNK)]);
    }
}
