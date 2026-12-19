"""
Gran Cassa: coupled modes of two heads + the air inside the shell + the air outside. No fitted air parameters.

Extends physical-timpani's analysis/airload_physical.py (same exterior Rayleigh/King integral and cylindrical duct
modes, checked there against three timpani measurements, 30-43 cent RMS) from "one head on a closed kettle" to
"two heads at the ends of an open-ended rigid cylinder" (docs/GRAN_CASSA.md §2):

 Heads h = b (batter, struck) and c (carry / resonant), displacement w_h measured OUTWARD from the cavity:
     sigma w_h,tt = T_h lap(w_h) - p_ext,h + p_int|_h
 Basis per azimuthal order m (cos part; sin is identical): phi_j = N_j J_m(j_mj r/a) cos(m th), orthonormal on the disc.
 Exterior (each head into its own baffled half space, Rayleigh/King in Hankel space, as the timpani model):
     M_ext(k), R_ext(k)
 Interior (rigid cylinder radius a, length L, closed by the two heads; duct modes psi_s = J_m(al_s r/a), J_m'(al_s)=0):
     pressure of duct mode s at a head = rho w^2 [ G_s W_same + Gm_s W_other ]
     evanescent (g = sqrt(kap_s^2-k^2)):  G_s = coth(gL)/g,       Gm_s = 1/(g sinh gL)
     propagating (b = sqrt(k^2-kap_s^2)): G_s = -cot(bL)/b,       Gm_s = -1/(b sin bL)
   Positive parts act as added mass, negative parts as air springs (moved to the stiffness side).
 Radiation resistance: baffled R_ext of each head; for m = 0 (the modes with a net volume) the unbaffled low-ka value
 (half, Levine & Schwinger 1948) and the mutual resistance of the two heads a distance L apart:
     R = 1/2 [ R_ext, sinc(kL) R_ext ; sinc(kL) R_ext, R_ext ]
 (the in-phase "translation" mode then radiates as a dipole, the "breathing" mode as a monopole).
 Frequency-dependent -> each mode by fixed-point iteration on w (as airload_physical.py).

    python3 analysis/gc_modes.py explore T_batter [size]     print the low modes for a batter tension (N/m)
    python3 analysis/gc_modes.py table                        all sizes -> analysis/gc_modes.json, src/gran_cassa_table.rs
"""
import json, sys, os
import numpy as np
from scipy.special import jv, jn_zeros, jnp_zeros
from scipy.linalg import eigh

RHO, C = 1.2, 343.0
# Head: single-ply Mylar 10 mil (Remo Fiberskyn III concert bass drum head is 10 mil single ply); density as the timpani
H_HEAD = 0.254e-3
SIGMA = 1380.0 * H_HEAD          # kg/m^2
NB = 14                          # radial basis functions per head and per m
N_TRACK = 8                      # modes kept per head and per m (2*N_TRACK coupled modes per m)
M_MAX = 12
# Sizes: (name, radius m, shell depth m). Diameters as the slot presets (kind.rs); depth = a common shell for that size
SIZES = [("32in", 0.405, 0.406), ("34in", 0.432, 0.432), ("36in", 0.455, 0.457), ("38in", 0.483, 0.483), ("40in", 0.510, 0.508), ("42in", 0.533, 0.533)]
# Tuning (class D, docs/GRAN_CASSA.md §3): batter tension, carry a fourth lower (in-vacuo frequencies 2^(-5/12))
T_BATTER = float(os.environ.get("GC_T", "1270"))   # 2026-12-18: 1800 -> 1270, the 32" translation mode at the owner's reference (30.8 Hz)
CARRY_RATIO = 2.0 ** (-10.0 / 12.0)   # tension ratio = (frequency ratio)^2, fourth lower

def setup(a, m, L):
    j = jn_zeros(m, NB); Lam = 2 * np.pi if m == 0 else np.pi
    N = 1 / np.sqrt(Lam * a * a / 2 * jv(m + 1, j) ** 2)
    x, wq = np.polynomial.legendre.leggauss(400); r = (x + 1) / 2 * a; wr = wq * a / 2
    R = N[:, None] * jv(m, np.outer(j / a, r))
    al = jnp_zeros(m, 40) if m > 0 else np.r_[0.0, jnp_zeros(0, 39)]
    psi = jv(m, np.outer(al / a, r)); Ns = (psi ** 2 * r * wr).sum(1); B = (R * r * wr) @ psi.T
    S = Lam * (R * r * wr).sum(1) if m == 0 else np.zeros(NB)    # volume of each basis function
    s = np.linspace(0, 250 / a, 3000); ds = s[1] - s[0]; ws = np.full_like(s, ds); ws[0] = ws[-1] = ds / 2
    return dict(a=a, m=m, L=L, j=j, N=N, Lam=Lam, R=R, r=r, wr=wr, al=al, B=B, Ns=Ns, S=S, s=s, ws=ws)

def hankel(P, kap):
    return (P['R'] * P['r'] * P['wr']) @ jv(P['m'], np.outer(P['r'], kap))

def exterior(P, k):
    H = hankel(P, np.sqrt(k * k + P['s'] ** 2)); Mext = RHO * P['Lam'] * (H * P['ws']) @ H.T
    t = np.linspace(0, k, 400); wt = np.full_like(t, t[1] - t[0]); wt[0] = wt[-1] = wt[0] / 2
    Hr = hankel(P, np.sqrt(np.maximum(k * k - t * t, 0))); Rext = RHO * P['Lam'] * (Hr * wt) @ Hr.T
    return Mext, Rext

# The exterior matrices are smooth in k: computed once per m on a log grid and interpolated (the interior part, which has
# the duct resonances, is computed exactly at each k)
F_GRID = np.geomspace(3.0, 2500.0, 160)
def ext_grid(P):
    P['grid'] = [exterior(P, 2 * np.pi * f / C) for f in F_GRID]

def ext_at(P, k):
    f = k * C / (2 * np.pi); x = np.interp(np.log(f), np.log(F_GRID), np.arange(len(F_GRID)))
    i = min(int(x), len(F_GRID) - 2); u = x - i
    (M0, R0), (M1, R1) = P['grid'][i], P['grid'][i + 1]
    return (1 - u) * M0 + u * M1, (1 - u) * R0 + u * R1

def air(P, k):
    """2NB x 2NB: positive (mass) part, negative part (spring, as negative mass), radiation resistance (x w later)."""
    a, Lam, L = P['a'], P['Lam'], P['L']
    Mext, Rext = ext_at(P, k)
    n = NB; Mpos = np.zeros((2 * n, 2 * n)); Mneg = np.zeros((2 * n, 2 * n)); Rr = np.zeros((2 * n, 2 * n))
    Mpos[:n, :n] += Mext; Mpos[n:, n:] += Mext; Rr[:n, :n] += Rext; Rr[n:, n:] += Rext
    if P['m'] == 0:
        # unbaffled heads (Levine & Schwinger 1948: an unflanged opening radiates half the flanged resistance at low ka)
        # and the two heads seen from outside as two sources a distance L apart (free-space mutual resistance sinc(kL))
        kl = k * L; sinc = np.sin(kl) / kl if kl > 0 else 1.0
        Rr[:n, :n] *= 0.5; Rr[n:, n:] *= 0.5; Rr[:n, n:] += 0.5 * sinc * Rext; Rr[n:, :n] += 0.5 * sinc * Rext
    for sidx, ks in enumerate(P['al'] / a):
        if ks > k:
            g = np.sqrt(ks * ks - k * k); gs = 1 / (np.tanh(g * L) * g); gm = 1 / (np.sinh(g * L) * g)
        else:
            b = np.sqrt(k * k - ks * ks)
            if b * L < 1e-9: gs, gm = -1e12, -1e12
            else: gs = -1 / (np.tan(b * L) * b); gm = -1 / (np.sin(b * L) * b)
        Bs = P['B'][:, sidx]; e_sym = np.r_[Bs, Bs] / np.sqrt(2); e_anti = np.r_[Bs, -Bs] / np.sqrt(2)
        for g_, e in ((gs + gm, e_sym), (gs - gm, e_anti)):
            Mx = RHO * Lam * g_ / P['Ns'][sidx] * np.outer(e, e)
            if g_ > 0: Mpos += Mx
            else: Mneg += Mx
    return Mpos, Mneg, Rr

def solve_m(a, m, L, Tb, Tc, ntrack=2 * N_TRACK, iters=40):
    P = setup(a, m, L); ext_grid(P); kk = (P['j'] / a) ** 2
    K = np.diag(np.r_[Tb * kk, Tc * kk])
    out = []
    w0 = np.sort(np.r_[np.sqrt(Tb / SIGMA) * P['j'] / a, np.sqrt(Tc / SIGMA) * P['j'] / a])
    for n in range(ntrack):
        w = 0.7 * w0[n]
        for it in range(iters):
            Mp, Mn, Rr = air(P, w / C); M = SIGMA * np.eye(2 * NB) + Mp
            ev, V = eigh(K - w * w * Mn, M); idx = np.argsort(ev); ev = ev[idx]; V = V[:, idx]
            w_new = np.sqrt(max(ev[n], 1e-9))
            if abs(w_new - w) < 1e-7 * w: w = w_new; break
            w = 0.5 * w + 0.5 * w_new
        v = V[:, n] / np.sqrt(V[:, n] @ M @ V[:, n])            # unit modal mass (kg)
        gam = w * (v @ Rr @ v) / 2.0
        eb = float(v[:NB] @ v[:NB]); ec = float(v[NB:] @ v[NB:])
        out.append(dict(m=m, f=w / (2 * np.pi), gamma_rad=float(gam), cb=v[:NB].tolist(), cc=v[NB:].tolist(),
                        share_b=eb / (eb + ec), it=it))
    return out

def explore(Tb, size="36in"):
    name, a, L = next(s for s in SIZES if s[0] == size)
    Tc = Tb * CARRY_RATIO
    print(f"{name}: a {a} m, L {L} m, sigma {SIGMA:.3f}, T_b {Tb:.0f}, T_c {Tc:.0f} N/m; in vacuo f01_b "
          f"{np.sqrt(Tb/SIGMA)*2.405/a/2/np.pi:.1f}, f11_b {np.sqrt(Tb/SIGMA)*3.832/a/2/np.pi:.1f} Hz")
    for m in range(0, 5):
        for d in solve_m(a, m, L, Tb, Tc, ntrack=6):
            nb = np.argmax(np.abs(d['cb'])) + 1; nc = np.argmax(np.abs(d['cc'])) + 1
            print(f"  m={m}  f {d['f']:7.1f} Hz  T60_rad {6.91/max(d['gamma_rad'],1e-9):7.2f} s  batter share {d['share_b']:.2f}"
                  f"  (b n~{nb}, c n~{nc}, sign b0*c0 {np.sign(d['cb'][0]*d['cc'][0]):+.0f})  it {d['it']}")

def one_size(size):
    name, a, L = next(s for s in SIZES if s[0] == size)
    Tc = T_BATTER * CARRY_RATIO
    modes = []
    for m in range(M_MAX + 1):
        modes += solve_m(a, m, L, T_BATTER, Tc)
        print(f"{name} m={m} done", flush=True)
    return dict(name=name, radius=a, depth=L, T_batter=T_BATTER, T_carry=Tc, modes=modes)

if __name__ == "__main__":
    if sys.argv[1] == "explore":
        explore(float(sys.argv[2]), sys.argv[3] if len(sys.argv) > 3 else "36in")
    elif sys.argv[1] == "one":
        json.dump(one_size(sys.argv[2]), open(f"/tmp/gc_{sys.argv[2]}.json", "w"))

def write():
    """Collects the per-size results (python3 analysis/gc_modes.py one <size>, -> /tmp/gc_<size>.json) into
    analysis/gc_modes.json and the Rust table src/gran_cassa_table.rs."""
    out = dict(sigma=SIGMA, h_head=H_HEAD, nb=NB, m_max=M_MAX, carry_ratio=CARRY_RATIO,
               sizes=[json.load(open(f"/tmp/gc_{s[0]}.json")) for s in SIZES
                      if s[0] in os.environ.get("GC_WRITE_ONLY", s[0]).split(",")])   # GC_WRITE_ONLY=32in: a partial table while fitting
    for sz in out['sizes']:
        for md in sz['modes']:
            md['f'] = round(md['f'], 6); md['gamma_rad'] = float(f"{md['gamma_rad']:.6g}")
            md['cb'] = [float(f"{x:.7g}") for x in md['cb']]; md['cc'] = [float(f"{x:.7g}") for x in md['cc']]
            md['share_b'] = round(md['share_b'], 4); md.pop('it', None)
    json.dump(out, open("analysis/gc_modes.json", "w"), indent=0)
    with open("src/gran_cassa_table.rs", "w") as f:
        f.write("//! GENERATED by analysis/gc_modes.py (python3 analysis/gc_modes.py write) — do not edit.\n")
        f.write("//! Coupled modes of the Gran Cassa (batter head + carry head + the air inside and outside), for m = 0..=M_MAX\n")
        f.write("//! (cos part; the sin part of m >= 1 is the same). Each mode has unit modal mass (kg): `cb` / `cc` are its\n")
        f.write("//! coefficients on the orthonormal disc functions N_j J_m(z_mj r/a) of the batter / carry head. docs/GRAN_CASSA.md §2.\n\n")
        f.write(f"pub const NB: usize = {NB};\npub const M_MAX: usize = {M_MAX};\npub const SIGMA: f64 = {SIGMA!r};\npub const H_HEAD: f64 = {H_HEAD!r};\n\n")
        f.write("pub struct TabMode { pub m: u8, pub f: f64, pub gamma_rad: f64, pub share_b: f64, pub cb: [f64; NB], pub cc: [f64; NB] }\n")
        f.write("pub struct TabSize { pub radius: f64, pub depth: f64, pub t_batter: f64, pub t_carry: f64, pub modes: &'static [TabMode] }\n\n")
        f.write(f"pub const SIZES: [TabSize; {len(out['sizes'])}] = [\n")
        fmt = lambda v: "[" + ", ".join(f"{x:e}" for x in v) + "]"
        for sz in out['sizes']:
            f.write(f"    // {sz['name']}\n    TabSize {{ radius: {sz['radius']!r}, depth: {sz['depth']!r}, t_batter: {sz['T_batter']!r}, t_carry: {sz['T_carry']!r}, modes: &[\n")
            for md in sz['modes']:
                f.write(f"        TabMode {{ m: {md['m']}, f: {md['f']!r}, gamma_rad: {md['gamma_rad']!r}, share_b: {md['share_b']!r}, cb: {fmt(md['cb'])}, cc: {fmt(md['cc'])} }},\n")
            f.write("    ] },\n")
        f.write("];\n")

if __name__ == "__main__" and sys.argv[1] == "write":
    write()
