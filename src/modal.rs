//! Loops shared by the modal instruments (Gran Cassa, Tomtom, Snare Drum), written so that the compiler can use SIMD
//! (sums kept in several partial sums: they differ from a plain loop by rounding only), and the contact force solver.
//! Nothing here allocates.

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

/// q += b w f
#[inline]
pub fn push(q: &mut [f64], b: &[f64], w: &[f64], f: f64) {
    for ((q, b), w) in q.iter_mut().zip(b).zip(w) { *q += b * w * f; }
}

/// The modes that still sound, as runs [start, end) of whole chunks (the last one may be shorter).
pub struct Runs { runs: Vec<(usize, usize)>, n: usize, all: bool }
impl Runs {
    /// Allocates for `n` modes, all on.
    pub fn new(n: usize) -> Self { let mut r = Runs { runs: Vec::with_capacity(n / CHUNK + 4), n, all: false }; r.wake(); r }
    pub fn wake(&mut self) { if !self.all { self.runs.clear(); self.runs.push((0, self.n)); self.all = true; } }
    #[inline]
    pub fn get(&self) -> &[(usize, usize)] { &self.runs }
    pub fn is_empty(&self) -> bool { self.runs.is_empty() }
    /// From mode `from` on, switches off (and sets to rest) the chunks in which every mode's amplitude is below its limit. `inv_w2`:
    /// 1 / (4 sin²(ω dt / 2)), which turns the step q − q₁ into an amplitude; `lim2`: the limits squared.
    pub fn cull(&mut self, from: usize, q: &mut [f64], q1: &mut [f64], inv_w2: &[f64], lim2: &[f64]) {
        // the new list is built behind the old one and then moved down (together at most two entries per two chunks)
        let old = self.runs.len();
        for r in 0..old {
            let (a, b) = self.runs[r];
            let mut open: Option<usize> = None;
            let mut i = a;
            while i < b {
                let e = (i + CHUNK).min(b);
                let on = i < from || (i..e).any(|k| { let v = q[k] - q1[k]; q[k] * q[k] + v * v * inv_w2[k] > lim2[k] });
                if on { open.get_or_insert(i); } else {
                    q[i..e].fill(0.0); q1[i..e].fill(0.0);
                    if let Some(s) = open.take() { self.runs.push((s, i)); }
                }
                i = e;
            }
            if let Some(s) = open { self.runs.push((s, b)); }
        }
        self.runs.drain(..old);
        self.all = false;
    }
}

/// Sums over the modes: Σ gb v, Σ gc v (v = q − q₁), and the strain energies Σ kb q², Σ kc q².
#[derive(Clone, Copy, Default)]
pub struct Sums { sb: [f64; CHUNK], sc: [f64; CHUNK], eb: [f64; CHUNK], ec: [f64; CHUNK] }
impl Sums {
    /// (Σ gb v, Σ gc v, Σ kb q², Σ kc q²)
    pub fn total(&self) -> (f64, f64, f64, f64) { (sum(self.sb), sum(self.sc), sum(self.eb), sum(self.ec)) }
}

/// The modes' coefficients: q ← a1 q − a2 q₁ − min(bkb tb + bkc tc, cmax) q.
pub struct Coeffs<'a> { pub a1: &'a [f64], pub a2: &'a [f64], pub bkb: &'a [f64], pub bkc: &'a [f64], pub cmax: &'a [f64], pub gb: &'a [f64], pub gc: &'a [f64], pub kb: &'a [f64], pub kc: &'a [f64] }

/// One sample over the modes `r`, in one of these forms (all known at compile time):
/// STEP: advance the modes; SUM: add to `s` (after the step); TEN: the tension term and the strain energies;
/// CAP: the tension term is held at `cmax`; KC: these modes have a part on the second head (`bkc`, `kc` ≠ 0).
#[inline(always)]
fn run<const STEP: bool, const SUM: bool, const TEN: bool, const CAP: bool, const KC: bool>(q: &mut [f64], q1: &mut [f64], c: &Coeffs, r: (usize, usize), tb: f64, tc: f64, s: &mut Sums) {
    let (a, e) = r;
    let (q, q1) = (&mut q[a..e], &mut q1[a..e]);
    let n = q.len();
    let (a1, a2, bkb, bkc, cmax, gb, gc, kb, kc) = (&c.a1[a..e], &c.a2[a..e], &c.bkb[a..e], &c.bkc[a..e], &c.cmax[a..e], &c.gb[a..e], &c.gc[a..e], &c.kb[a..e], &c.kc[a..e]);
    let mut i = 0;
    while i + CHUNK <= n {
        let q: &mut [f64; CHUNK] = (&mut q[i..i + CHUNK]).try_into().unwrap();
        let q1: &mut [f64; CHUNK] = (&mut q1[i..i + CHUNK]).try_into().unwrap();
        macro_rules! at { ($v:ident) => { <&[f64; CHUNK]>::try_from(&$v[i..i + CHUNK]).unwrap() } }
        if STEP {
            let (a1, a2) = (at!(a1), at!(a2));
            let mut qn = [0.0; CHUNK];
            for l in 0..CHUNK { qn[l] = a1[l] * q[l] - a2[l] * q1[l]; }
            if TEN {
                let (bkb, bkc, cmax) = (at!(bkb), at!(bkc), at!(cmax));
                for l in 0..CHUNK {
                    let mut t = bkb[l] * tb;
                    if KC { t += bkc[l] * tc; }
                    if CAP { t = if t < cmax[l] { t } else { cmax[l] }; }
                    qn[l] -= t * q[l];
                }
            }
            *q1 = *q; *q = qn;
        }
        if SUM {
            let (gb, gc) = (at!(gb), at!(gc));
            for l in 0..CHUNK { let v = q[l] - q1[l]; s.sb[l] += gb[l] * v; s.sc[l] += gc[l] * v; }
            if TEN {
                let (kb, kc) = (at!(kb), at!(kc));
                for l in 0..CHUNK { let q2 = q[l] * q[l]; s.eb[l] += kb[l] * q2; if KC { s.ec[l] += kc[l] * q2; } }
            }
        }
        i += CHUNK;
    }
    while i < n {
        if STEP {
            let mut t = if TEN { bkb[i] * tb + bkc[i] * tc } else { 0.0 };
            if CAP { t = t.min(cmax[i]); }
            let qn = a1[i] * q[i] - a2[i] * q1[i] - t * q[i];
            q1[i] = q[i]; q[i] = qn;
        }
        if SUM {
            let v = q[i] - q1[i];
            s.sb[0] += gb[i] * v; s.sc[0] += gc[i] * v;
            if TEN { let q2 = q[i] * q[i]; s.eb[0] += kb[i] * q2; s.ec[0] += kc[i] * q2; }
        }
        i += 1;
    }
}

/// Which parts of a sample `sample` does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part { Step, Sum, Both }

/// One sample (or a part of it) over the modes that are on; modes from `nk` on have no part on the second head
/// (their `bkc` and `kc` are 0). `ten`: with the tension term; `cap`: held at `cmax`.
#[inline]
pub fn sample(part: Part, runs: &Runs, nk: usize, q: &mut [f64], q1: &mut [f64], c: &Coeffs, tb: f64, tc: f64, ten: bool, cap: bool) -> Sums {
    let mut s = Sums::default();
    for &(a, e) in runs.get() {
        let mid = nk.clamp(a, e);
        for (r, kc) in [((a, mid), true), ((mid, e), false)] {
            if r.0 == r.1 { continue; }
            match (part, ten, cap, kc) {
                (Part::Both, false, _, _) => run::<true, true, false, false, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Both, true, false, true) => run::<true, true, true, false, true>(q, q1, c, r, tb, tc, &mut s),
                (Part::Both, true, false, false) => run::<true, true, true, false, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Both, true, true, true) => run::<true, true, true, true, true>(q, q1, c, r, tb, tc, &mut s),
                (Part::Both, true, true, false) => run::<true, true, true, true, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Step, false, _, _) => run::<true, false, false, false, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Step, true, false, true) => run::<true, false, true, false, true>(q, q1, c, r, tb, tc, &mut s),
                (Part::Step, true, false, false) => run::<true, false, true, false, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Step, true, true, true) => run::<true, false, true, true, true>(q, q1, c, r, tb, tc, &mut s),
                (Part::Step, true, true, false) => run::<true, false, true, true, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Sum, false, _, _) => run::<false, true, false, false, false>(q, q1, c, r, tb, tc, &mut s),
                (Part::Sum, true, _, true) => run::<false, true, true, false, true>(q, q1, c, r, tb, tc, &mut s),
                (Part::Sum, true, _, false) => run::<false, true, true, false, false>(q, q1, c, r, tb, tc, &mut s),
            }
        }
    }
    s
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
}
