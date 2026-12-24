//! Four numbers in single precision at a time: the instructions every Apple Silicon and every x86-64 processor has, and plain
//! arrays elsewhere. Written out because the compiler turned the same loops into them only now and then (docs/CPU.md §11).
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[cfg(target_arch = "aarch64")]
mod arch {
    use std::arch::aarch64::*;
    pub type T = float32x4_t;
    // SAFETY: NEON is part of the aarch64 target; the pointers come from arrays of four
    #[inline(always)] pub fn load(x: &[f32; 4]) -> T { unsafe { vld1q_f32(x.as_ptr()) } }
    #[inline(always)] pub fn store(x: &mut [f32; 4], a: T) { unsafe { vst1q_f32(x.as_mut_ptr(), a) } }
    #[inline(always)] pub fn splat(x: f32) -> T { unsafe { vdupq_n_f32(x) } }
    #[inline(always)] pub fn add(a: T, b: T) -> T { unsafe { vaddq_f32(a, b) } }
    #[inline(always)] pub fn sub(a: T, b: T) -> T { unsafe { vsubq_f32(a, b) } }
    #[inline(always)] pub fn mul(a: T, b: T) -> T { unsafe { vmulq_f32(a, b) } }
    #[inline(always)] pub fn min(a: T, b: T) -> T { unsafe { vminq_f32(a, b) } }
}
#[cfg(target_arch = "x86_64")]
mod arch {
    use std::arch::x86_64::*;
    pub type T = __m128;
    // SAFETY: SSE is part of the x86-64 target; the pointers come from arrays of four
    #[inline(always)] pub fn load(x: &[f32; 4]) -> T { unsafe { _mm_loadu_ps(x.as_ptr()) } }
    #[inline(always)] pub fn store(x: &mut [f32; 4], a: T) { unsafe { _mm_storeu_ps(x.as_mut_ptr(), a) } }
    #[inline(always)] pub fn splat(x: f32) -> T { unsafe { _mm_set1_ps(x) } }
    #[inline(always)] pub fn add(a: T, b: T) -> T { unsafe { _mm_add_ps(a, b) } }
    #[inline(always)] pub fn sub(a: T, b: T) -> T { unsafe { _mm_sub_ps(a, b) } }
    #[inline(always)] pub fn mul(a: T, b: T) -> T { unsafe { _mm_mul_ps(a, b) } }
    #[inline(always)] pub fn min(a: T, b: T) -> T { unsafe { _mm_min_ps(a, b) } }
}
#[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
mod arch {
    use std::array::from_fn;
    pub type T = [f32; 4];
    #[inline(always)] pub fn load(x: &[f32; 4]) -> T { *x }
    #[inline(always)] pub fn store(x: &mut [f32; 4], a: T) { *x = a }
    #[inline(always)] pub fn splat(x: f32) -> T { [x; 4] }
    #[inline(always)] pub fn add(a: T, b: T) -> T { from_fn(|l| a[l] + b[l]) }
    #[inline(always)] pub fn sub(a: T, b: T) -> T { from_fn(|l| a[l] - b[l]) }
    #[inline(always)] pub fn mul(a: T, b: T) -> T { from_fn(|l| a[l] * b[l]) }
    #[inline(always)] pub fn min(a: T, b: T) -> T { from_fn(|l| a[l].min(b[l])) }
}

/// What the loops are written in: `F4` for the bulk of the modes, `f32` for the few that are left over.
pub trait Lanes: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Neg<Output = Self> + AddAssign {
    const N: usize;
    /// x[i .. i + N]
    fn load(x: &[f32], i: usize) -> Self;
    fn store(self, x: &mut [f32], i: usize);
    fn splat(x: f32) -> Self;
    fn min(self, b: Self) -> Self;
    /// the sum of the lanes
    fn sum(self) -> f64;
}

#[derive(Clone, Copy)]
pub struct F4(arch::T);
impl Add for F4 { type Output = F4; #[inline(always)] fn add(self, b: F4) -> F4 { F4(arch::add(self.0, b.0)) } }
impl Sub for F4 { type Output = F4; #[inline(always)] fn sub(self, b: F4) -> F4 { F4(arch::sub(self.0, b.0)) } }
impl Mul for F4 { type Output = F4; #[inline(always)] fn mul(self, b: F4) -> F4 { F4(arch::mul(self.0, b.0)) } }
impl Neg for F4 { type Output = F4; #[inline(always)] fn neg(self) -> F4 { F4(arch::sub(arch::splat(0.0), self.0)) } }
impl AddAssign for F4 { #[inline(always)] fn add_assign(&mut self, b: F4) { *self = *self + b } }
impl Lanes for F4 {
    const N: usize = 4;
    #[inline(always)] fn load(x: &[f32], i: usize) -> F4 { F4(arch::load(x[i..i + 4].try_into().unwrap())) }
    #[inline(always)] fn store(self, x: &mut [f32], i: usize) { arch::store((&mut x[i..i + 4]).try_into().unwrap(), self.0) }
    #[inline(always)] fn splat(x: f32) -> F4 { F4(arch::splat(x)) }
    #[inline(always)] fn min(self, b: F4) -> F4 { F4(arch::min(self.0, b.0)) }
    #[inline(always)] fn sum(self) -> f64 { let mut x = [0.0; 4]; arch::store(&mut x, self.0); x.iter().map(|&x| x as f64).sum() }
}
impl Lanes for f32 {
    const N: usize = 1;
    #[inline(always)] fn load(x: &[f32], i: usize) -> f32 { x[i] }
    #[inline(always)] fn store(self, x: &mut [f32], i: usize) { x[i] = self }
    #[inline(always)] fn splat(x: f32) -> f32 { x }
    #[inline(always)] fn min(self, b: f32) -> f32 { f32::min(self, b) }
    #[inline(always)] fn sum(self) -> f64 { self as f64 }
}
