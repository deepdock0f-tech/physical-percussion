#!/usr/bin/env python3
"""Bell plates: the free vibrations of a rectangular aluminium plate and the sound they send out -> src/bell_plate_table.rs
usage: bp_modes.py [show NOTE] | write          (numpy, scipy; `write` takes about a minute and a half on 4 cores)

- Shapes and frequencies: thin plate, all edges free (Ritz, Legendre polynomials). All plates have the same proportions, so one
  solution serves them all; bending to a thick plate is corrected for each wave number (Mindlin's dispersion).
- Sound up to FREE_HZ: the plate hangs free, front and back work against each other round the edges. The pressure jump over the plate is
  worked out (Galerkin in wave-number space, functions sqrt(1-x^2) U_n that vanish at the edges). Above: as in a wall, both sides.
- p: pressure (Pa) at 1 m per m/s of the mode (shape of rms 1), root mean square over directions in front, with the phase in one of them
  (the modes' first moments add up only if their phases are right); g: loss by the sound (1/s).
docs/BELL_PLATE.md has the reasoning and the sources."""
import sys, os
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
import numpy as np
from concurrent.futures import ProcessPoolExecutor
from numpy.polynomial import legendre as Lg
from scipy.linalg import eigh
from scipy.special import jv, spherical_jn

RHO, C = 1.204, 343.2
E, D, NU = 71e9, 2660.0, 0.35   # aluminium 5083; NU is the value that places the recorded partials best (docs §3)
RATIO = 1.38                    # length / width (C)
HEAVY, LIGHT = 9.5e-3, 6.35e-3  # 3/8" for C2..E2, 1/4" from F2 (docs §3)
LOW, HIGH = 36, 47              # C2 .. B2
FMAX, FREE_HZ = 12000.0, 2500.0
N = 40
HOLE = (0.56, 0.552)            # the cord's holes: share of half the width / length from the middle (photo)
STEPS = 41                      # places from the middle to the lower edge

def basis(n):
    x, w = Lg.leggauss(n + 6); c = [np.eye(n)[i] * np.sqrt((2 * i + 1) / 2) for i in range(n)]
    P = np.array([Lg.legval(x, a) for a in c]); D1 = np.array([Lg.legval(x, Lg.legder(a)) for a in c]); D2 = np.array([Lg.legval(x, Lg.legder(a, 2)) for a in c])
    g = lambda a, b: (a * w) @ b.T
    return g(D2, D2), g(D1, D1), g(D2, P)

def modes(r=RATIO, nu=NU, n=N):
    """lambda = omega L^2 sqrt(rho h / D), V[m, n, mode]: coefficients along the length and the width; the first three (rigid) left out"""
    K2, K1, X = basis(n); ax, ay = 2.0, 2.0 * r; lam, V = [], []
    for a in (0, 1):
        for b in (0, 1):
            i, j = np.arange(a, n, 2), np.arange(b, n, 2); s = lambda M, k: M[np.ix_(k, k)]
            K = ax**4 * np.kron(s(K2, i), np.eye(len(j))) + ay**4 * np.kron(np.eye(len(i)), s(K2, j)) \
                + nu * (ax * ay)**2 * (np.kron(s(X, i), s(X, j).T) + np.kron(s(X, i).T, s(X, j))) + 2 * (1 - nu) * (ax * ay)**2 * np.kron(s(K1, i), s(K1, j))
            v, U = eigh((K + K.T) / 2, subset_by_index=(0, min(150, len(K)) - 1))
            for q in range(len(v)):
                if v[q] < 1.0: continue
                F = np.zeros((n, n)); F[np.ix_(i, j)] = U[:, q].reshape(len(i), len(j)); lam.append(np.sqrt(v[q])); V.append(F)
    o = np.argsort(lam); return np.array(lam)[o], np.array(V)[o].transpose(1, 2, 0)

def leg(n, x): return np.array([np.sqrt((2 * i + 1) / 2) * Lg.legval(x, np.eye(n)[i]) for i in range(n)])
def at(V, x, y):
    """shapes (rms 1 over the plate) at x along the width, y along the length, -1..1"""
    return 2 * np.einsum("mk,mnq,nk->qk", leg(len(V), np.atleast_1d(y)), V, leg(len(V), np.atleast_1d(x)))

def thickness(note): return HEAVY if note < 41 else LIGHT
def thick(f0, h):
    """bending wave number of a mode, and the frequency with shear and rotation"""
    cb = np.sqrt(E / 12 / D / (1 - NU**2)) * h; k2 = 2 * np.pi * f0 / cb
    return f0 / np.sqrt(1 + k2 * h * h / 12 * (1 + 2 / (5 / 6 * (1 - NU))))
def length(note, lam1):
    h = thickness(note); f = 440 * 2 ** ((note - 69) / 12)
    return np.sqrt(lam1 * np.sqrt(E / 12 / D / (1 - NU**2)) * h / (2 * np.pi * f)), h

DIRS = [(np.sin(t) * np.cos(a), np.sin(t) * np.sin(a), np.cos(t)) for t in np.radians([12, 30, 50]) for a in np.radians([20, 65, 110, 155, 200, 245, 290, 335])]

AHEAD = 9   # the one whose phases are taken: 30 degrees from straight ahead, 65 degrees round

def fourier(V, kx, ky, L, W):
    """transform of a shape (rms 1); kx along the length"""
    m = np.flatnonzero(np.abs(V).max(1) > 1e-9); n = np.flatnonzero(np.abs(V).max(0) > 1e-9)
    f = lambda idx, s: np.array([(-1j)**i * np.sign(s)**i * np.sqrt((2 * i + 1) / 2) * 2 * spherical_jn(i, np.abs(s)) for i in idx])
    return 2 * L * W / 4 * np.einsum("mk,mk->k", f(m, kx * L / 2), V[np.ix_(m, n)] @ f(n, ky * W / 2))

def in_a_wall(V, k, L, W):
    na, nr = 40 + int(k * L / 2), 40 + int(k * L / 2)
    x, w = Lg.leggauss(nr); t = (x + 1) * np.pi / 4; a, wa = Lg.leggauss(na); a = (a + 1) * np.pi / 4; kr = k * np.sin(t)
    v = fourier(V, np.outer(kr, np.cos(a)).ravel(), np.outer(kr, np.sin(a)).ravel(), L, W)
    F = 2 * RHO * k * C * np.sum(np.outer(w * np.pi / 4 * kr, wa * np.pi).ravel() * np.abs(v)**2) / (4 * np.pi**2)
    d = np.array(DIRS).T; return F, 1j * k * C * RHO / (2 * np.pi) * fourier(V, k * d[1], k * d[0], L, W)

def hanging(V, k, L, W):
    pm, pn = (int((V[1::2]**2).sum() > (V[0::2]**2).sum()), int((V[:, 1::2]**2).sum() > (V[:, 0::2]**2).sum()))
    nx, ny = int(min(26, max(8, k * L / 4 + 9))), int(min(22, max(8, k * W / 4 + 9)))
    ms, ns = pm + 2 * np.arange(nx), pn + 2 * np.arange(ny)
    sx, sy = (-1.0)**np.arange(nx), (-1.0)**np.arange(ny)
    f = lambda idx, s: np.array([np.pi * (n + 1) * jv(n + 1, np.maximum(np.abs(s), 1e-9)) / np.maximum(np.abs(s), 1e-9) * np.where(s < 0, (-1.0)**n, 1.0) for n in idx])
    # waves that leave (kr < k), and those that stay at the plate
    x, w = Lg.leggauss(60); t = (x + 1) * np.pi / 4; kr = k * np.sin(t); kz = k * np.cos(t) + 0j; q = w * np.pi / 4 * k * np.cos(t) * kr
    top = max(8 * k, 160 / W); x, w = Lg.leggauss(180); u = (x + 1) / 2 * np.sqrt(top - k); kr2 = k + u * u; q2 = w * np.sqrt(top - k) * u * kr2
    kr, kz, q = np.r_[kr, kr2], np.r_[kz, -1j * np.sqrt(kr2**2 - k * k)], np.r_[q, q2]
    a, wa = Lg.leggauss(60); a = (a + 1) * np.pi / 4; wa = wa * np.pi
    S = np.einsum("ik,jk->ijk", f(ms, np.outer(kr, np.cos(a)).ravel() * L / 2) * sx[:, None], f(ns, np.outer(kr, np.sin(a)).ravel() * W / 2) * sy[:, None]).reshape(nx * ny, -1) * L * W / 4
    Z = (S * (np.repeat(kz, len(a)) * np.outer(q, wa).ravel() / (2 * k * C * RHO * 4 * np.pi**2))) @ S.T
    g = 60; th = np.pi * np.arange(1, g + 1) / (g + 1); U = lambda idx: np.array([np.sin((n + 1) * th) / np.sin(th) for n in idx]) * np.pi / (g + 1) * np.sin(th)**2
    P = leg(len(V), np.cos(th)); b = 2 * L * W / 4 * ((U(ms) @ P.T) @ V @ (U(ns) @ P.T).T).ravel()
    c = np.linalg.solve(Z, b); d = np.array(DIRS).T
    out = np.einsum("ik,jk->ijk", f(ms, k * d[1] * L / 2) * sx[:, None], f(ns, k * d[0] * W / 2) * sy[:, None]).reshape(nx * ny, -1) * L * W / 4
    return b @ c, 1j * k * d[2] / (4 * np.pi) * (c @ out)

def plate(a):
    note, lam, V = a; L, h = length(note, lam[0] if lam[0] > 20 else lam[1]); W = L / RATIO; mass = D * h * L * W; rows = []
    for i, l in enumerate(lam):
        f = thick(l * np.sqrt(E / 12 / D / (1 - NU**2)) * h / L**2 / (2 * np.pi), h)
        if f > FMAX: break
        F, p = (hanging if f < FREE_HZ else in_a_wall)(V[:, :, i], 2 * np.pi * f / C, L, W)
        # the air moves along: a little lower
        f *= 1 - 0.5 * F.imag / (2 * np.pi * f) / mass if f < FREE_HZ else 1.0
        rows.append((f, F.real / (2 * mass), np.sqrt(np.mean(np.abs(p)**2)) * np.exp(1j * np.angle(p[AHEAD]))))
    # the first ring mode is the note the plate is named after
    s = 440 * 2 ** ((note - 69) / 12) / rows[1][0]
    return note, L, W, h, mass, [(f * s, g, p) for f, g, p in rows]

def main():
    lam, V = modes(); what = sys.argv[1] if len(sys.argv) > 1 else "show"
    if what == "show":
        note, L, W, h, m, rows = plate((int(sys.argv[2]) if len(sys.argv) > 2 else 45, lam[:40], V[:, :, :40]))
        print(f"note {note}: {L*1e3:.0f} x {W*1e3:.0f} x {h*1e3:.2f} mm, {m:.2f} kg"); hole = (at(V[:, :, :40], [HOLE[0], -HOLE[0]], [HOLE[1]] * 2)**2).mean(1)
        for (f, g, p), c in zip(rows, hole): print(f"{f:8.1f} Hz  sound {8.686*g:6.2f} dB/s  p {abs(p):6.3f}  cord {c:5.2f}")
        return
    with ProcessPoolExecutor(os.cpu_count()) as ex: plates = list(ex.map(plate, [(n, lam, V) for n in range(LOW, HIGH + 1)]))
    most = max(len(p[5]) for p in plates); y = np.linspace(0, 1, STEPS)
    # the stroke goes a hand's breadth beside the middle line, further out towards the edge
    shape = at(V[:, :, :most], 0.10 + 0.15 * y, y); hole = (at(V[:, :, :most], [HOLE[0], -HOLE[0]], [HOLE[1]] * 2)**2).mean(1)
    n3 = lambda v: f"{v:.3f}".rstrip("0") if "." in f"{v:.3f}" else f"{v}"
    o = ["//! Generated by analysis/bp_modes.py write. Do not edit.", "",
         "/// one plate: length, width, thickness (m), mass (kg), and its modes (Hz, loss by the sound 1/s, Pa at 1 m per m/s: real, imaginary)", "pub struct Plate { pub size: [f32; 3], pub mass: f32, pub modes: &'static [(f32, f32, f32, f32)] }", "",
         f"/// the lowest plate's note, and how many there are, a semitone apart", f"pub const LOW: u8 = {LOW};", f"pub const PLATES: usize = {len(plates)};", f"pub const PLACES: usize = {STEPS};",
         f"pub static CORD: [f32; {most}] = [{', '.join(n3(v) for v in hole)}];", "/// each mode's shape (rms 1) at places from the middle (0) to the lower edge", f"pub static SHAPE: [[f32; PLACES]; {most}] = ["]
    o += ["    [" + ", ".join(n3(v) for v in s) + "]," for s in shape] + ["];", "pub static PLATE: [Plate; PLATES] = ["]
    o += [f"    Plate {{ size: [{L:.4f}, {W:.4f}, {h:.5f}], mass: {m:.3f}, modes: &[{', '.join(f'({f:.2f}, {g:.4f}, {p.real:.4f}, {p.imag:.4f})' for f, g, p in r)}] }}," for _, L, W, h, m, r in plates] + ["];", ""]
    open(os.path.join(os.path.dirname(__file__), "..", "src", "bell_plate_table.rs"), "w").write("\n".join(o))
    print(most, "modes at most,", sum(len(p[5]) for p in plates), "in all")

if __name__ == "__main__": main()
