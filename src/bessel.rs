//! Bessel functions of the first kind (Miller backward recurrence) and their zeros.
//! Copied from physical-timpani (src/bessel.rs), same licence.

/// J_n(x) for integer n >= 0, x >= 0.
pub fn jn(n: usize, x: f64) -> f64 {
    if x == 0.0 { return if n == 0 { 1.0 } else { 0.0 }; }
    let big = (n as f64).max(x);
    let mut start = (big + 20.0 + 6.0 * big.sqrt()) as usize;
    if start % 2 == 1 { start += 1; }
    let mut jp1 = 0.0f64; // J_{k+1}
    let mut jk = 1e-300f64; // J_k
    let mut sum = 0.0f64;
    let mut result = 0.0f64;
    let mut k = start;
    while k > 0 {
        let jm1 = 2.0 * k as f64 / x * jk - jp1;
        jp1 = jk; jk = jm1; k -= 1;
        if k == n { result = jk; }
        if k % 2 == 0 && k > 0 { sum += 2.0 * jk; }
        if jk.abs() > 1e250 { jk *= 1e-250; jp1 *= 1e-250; sum *= 1e-250; result *= 1e-250; }
    }
    sum += jk; // J_0 term
    if n == 0 { result = jk; }
    result / sum
}

/// Positive zeros of J_m below jmax, ascending.
pub fn zeros(m: usize, jmax: f64) -> Vec<f64> {
    let mut out = vec![];
    let step = 0.05;
    let mut x = (m as f64).max(0.5);
    let mut fprev = jn(m, x);
    while x < jmax {
        let xn = x + step;
        let fx = jn(m, xn);
        if fprev == 0.0 || fprev.signum() != fx.signum() {
            let (mut lo, mut hi, mut flo) = (x, xn, fprev);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                let fm = jn(m, mid);
                if fm.signum() == flo.signum() { lo = mid; flo = fm; } else { hi = mid; }
            }
            let z = 0.5 * (lo + hi);
            if z < jmax { out.push(z); }
        }
        x = xn; fprev = fx;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_values() {
        assert!((jn(0, 1.0) - 0.7651976866).abs() < 1e-9);
        assert!((jn(3, 10.0) - 0.0583793793).abs() < 1e-9);
        let z = zeros(1, 20.0);
        assert!((z[0] - 3.8317059702).abs() < 1e-8);
        let z5 = zeros(5, 30.0);
        assert!((z5[0] - 8.7714838160).abs() < 1e-8);
        let z0 = zeros(0, 100.0);
        assert!((z0[0] - 2.4048255577).abs() < 1e-8);
        assert!((z0[30] - 96.6052679510).abs() < 1e-7);
    }
}
