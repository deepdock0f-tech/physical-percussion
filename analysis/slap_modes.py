#!/usr/bin/env python3
"""Slapstick: the bending vibrations of one board, hinged at one end (docs/SLAPSTICK.md §3).

    python3 analysis/slap_modes.py          frequencies, and the check against a free beam
    python3 analysis/slap_modes.py write    src/slapstick_table.rs

A thick plate (Mindlin: plywood gives way to shear long before solid wood does) with different stiffness along and across,
Ritz with Legendre polynomials; the handle is a beam on it. By symmetry the plane where the two boards meet is a rigid wall,
so one board above a wall is enough, and its outer face sends out sound as a piston in a baffle does (Rayleigh).
"""
import sys
import numpy as np
from numpy.polynomial import legendre as leg
from scipy.linalg import eigh

L, W, H = 0.508, 0.1016, 0.012          # A: 20" x 4" x 12 mm (Black Swamp OV-SS)
RHO, EX, EY = 680.0, 10.719e9, 6.781e9  # A: 12 mm birch plywood (Handbook of Finnish Plywood)
GXY, GXZ, GYZ, NU = 620e6, 207e6, 170e6, 0.05  # A; NU: D
HX, HL, HW, HH = 0.40, 0.150, 0.032, 0.030     # C/D: the handle: centre (share of the length), length, width, height, read off the photograph
HRHO, HE = 700.0, 12.0e9                 # A/D: maple
NX, NY = 16, 4                           # cells of the sound engine
FINE = 2                                 # places along each cell that the outer face sends out sound from
FMAX = 12000.0                           # above, the cells are too coarse to set the vibrations going rightly
RHO_AIR, C = 1.204, 343.0
PX, PY = 20, 9


def basis(x, a, n):
    s = 2 * x / a - 1
    V = np.stack([leg.legval(s, np.eye(n)[i]) * np.sqrt(2 * i + 1) for i in range(n)], 1)
    D = np.stack([leg.legval(s, leg.legder(np.eye(n)[i])) * np.sqrt(2 * i + 1) * 2 / a for i in range(n)], 1)
    return V, D


def solve(handle=True, hinge=True, px=PX, py=PY):
    g, gw = leg.leggauss(40)
    def pieces(cuts):
        x = np.concatenate([(b - a) / 2 * g + (a + b) / 2 for a, b in zip(cuts, cuts[1:])])
        return x, np.concatenate([(b - a) / 2 * gw for a, b in zip(cuts, cuts[1:])])
    x, wx = pieces([0, HX * L - HL / 2, HX * L + HL / 2, L]); y, wy = pieces([0, (W - HW) / 2, (W + HW) / 2, W])
    X, Xd = basis(x, L, px); Y, Yd = basis(y, W, py)
    if hinge: Xw, Xwd = X * (x / L)[:, None], Xd * (x / L)[:, None] + X / L     # w = 0 along the hinge
    else: Xw, Xwd = X, Xd
    gx = lambda A, B, w=wx: (A * w[:, None]).T @ B
    n = px * py; z = lambda: np.zeros((3 * n, 3 * n)); K, M = z(), z()
    def add(T, i, j, a, b):
        k = np.kron(a, b); T[i * n:(i + 1) * n, j * n:(j + 1) * n] += k
        if i != j: T[j * n:(j + 1) * n, i * n:(i + 1) * n] += k.T
    d = H**3 / 12; q = 1 - NU * NU * EY / EX; Dx, Dy, Dxy = EX * d / q, EY * d / q, GXY * d; D1 = NU * EY * d / q
    x_, y_ = lambda A, B: gx(A, B), lambda A, B: gx(A, B, wy)
    add(M, 0, 0, RHO * H * x_(Xw, Xw), y_(Y, Y)); add(M, 1, 1, RHO * d * x_(X, X), y_(Y, Y)); add(M, 2, 2, RHO * d * x_(X, X), y_(Y, Y))
    add(K, 1, 1, Dx * x_(Xd, Xd), y_(Y, Y)); add(K, 1, 1, Dxy * x_(X, X), y_(Yd, Yd))
    add(K, 2, 2, Dy * x_(X, X), y_(Yd, Yd)); add(K, 2, 2, Dxy * x_(Xd, Xd), y_(Y, Y))
    add(K, 1, 2, D1 * x_(Xd, X), y_(Y, Yd)); add(K, 1, 2, Dxy * x_(X, Xd), y_(Yd, Y))
    S, R = GXZ * H, GYZ * H
    add(K, 0, 0, S * x_(Xwd, Xwd), y_(Y, Y)); add(K, 1, 1, S * x_(X, X), y_(Y, Y)); add(K, 0, 1, S * x_(Xwd, X), y_(Y, Y))
    add(K, 0, 0, R * x_(Xw, Xw), y_(Yd, Yd)); add(K, 2, 2, R * x_(X, X), y_(Y, Y)); add(K, 0, 2, R * x_(Xw, X), y_(Yd, Y))
    if handle:
        hx = wx * (abs(x - HX * L) < HL / 2); hy = wy * (abs(y - W / 2) < HW / 2)
        m = HRHO * HH
        add(M, 0, 0, m * gx(Xw, Xw, hx), gx(Y, Y, hy)); add(K, 1, 1, HE * HH**3 / 12 * gx(Xd, Xd, hx), gx(Y, Y, hy))
    e, v = eigh(K, M); f = np.sqrt(np.maximum(e, 0)) / (2 * np.pi)
    def shape(xs, ys):
        A, _ = basis(xs, L, px); B, _ = basis(ys, W, py)
        if hinge: A = A * (xs / L)[:, None]
        return np.einsum('ia,jb,abk->kij', A, B, v[:n].reshape(px, py, -1))
    return f, shape


def main():
    f, _ = solve(False, False)
    b = 1.028 * H / L**2 * np.sqrt(EX / RHO)
    print('free board', f[3:9].round(1), 'thin free beam, first', round(b, 1))
    f, shape = solve(); f2, _ = solve(px=23, py=11); k = (f > 5) & (f < FMAX); n = k.sum()
    print(n, 'vibrations;', f[k].round(0)); print('larger basis: at most', (100 * abs(f2[:n + 1][k[:n + 1]] / f[:n + 1][k[:n + 1]] - 1)).max().round(2), '% away')
    # mean motion of the cells. The bending waves are only 50 mm long at 10 kHz: sampled at the middles of cells of 32 mm, the outer
    # face would send some of them out in directions where the board sends nothing, hence the finer places there
    mean = lambda nx, ny, k=6: shape((np.arange(nx * k) + .5) * L / nx / k, (np.arange(ny * k) + .5) * W / ny / k).reshape(len(f), nx, k, ny, k).mean((2, 4))
    s, out, fine = mean(NX, NY), mean(NX * FINE, NY), mean(NX * FINE, NY * 2)
    xs, ys = (np.arange(NX * FINE) + .5) * L / NX / FINE, (np.arange(NY * 2) + .5) * W / NY / 2
    X, Y = np.meshgrid(xs, ys, indexing='ij'); P = np.stack([X.ravel(), Y.ravel()], 1); D = np.linalg.norm(P[:, None] - P[None], axis=2); A = L * W / len(P)
    hand = shape(np.array([HX * L]), np.array([W / 2]))[:, 0, 0]
    rows = []
    for i in range(len(f)):
        if f[i] > FMAX: break
        p = fine[i].ravel(); o = out[i][:, :NY // 2].ravel(); half = s[i][:, :NY // 2]; odd = abs(half + s[i][:, :NY // 2 - 1:-1]).max() < 1e-3 * abs(half).max()
        assert odd or abs(half - s[i][:, :NY // 2 - 1:-1]).max() < 1e-3 * abs(half).max(), f[i]
        if f[i] < 5: rows.append((0.0, 0.0, abs(hand[i]), half.ravel() * np.sign(half[-1, 0]), odd, o * np.sign(half[-1, 0]))); continue
        w = 2 * np.pi * f[i]; r = RHO_AIR * w * w / (2 * np.pi * C) * A * A * p @ np.sinc(w / C * D / np.pi) @ p
        rows.append((f[i], r / 2, 0.0 if odd else hand[i], half.ravel(), odd, o))
        print(f'{f[i]:8.0f} Hz  radiation {r / 2:6.1f} /s')
    if sys.argv[1:] == ['write']:
        o = ['// Generated by analysis/slap_modes.py. Do not edit.', '', '/// cells along and across a board; its length, width (m)', f'pub const NX: usize = {NX};', f'pub const NY: usize = {NY};', '/// places along each cell that the outer face sends out sound from', f'pub const FINE: usize = {FINE};', f'pub const LENGTH: f64 = {L};', f'pub const WIDTH: f64 = {W};',
             '/// One vibration of a board that is hinged at x = 0, unit modal mass (kg). f: Hz (0 = the board turning about the hinge), g: loss by its sound (1/s, amplitude), hand: motion at the handle, w: motion of the cells of the half y < width / 2 [x * NY / 2 + y], out: the same at the places of the outer face',
             'pub struct Mode { pub f: f64, pub g: f64, pub hand: f64, pub w: [f32; NX * NY / 2], pub out: [f32; NX * FINE * NY / 2] }',
             '/// the first ones move both halves of the board alike, the others (twisting) against each other', f'pub const EVEN: usize = {sum(not r[4] for r in rows)};', f'pub static MODES: [Mode; {len(rows)}] = [']
        for a, g, h, p, _, q in sorted(rows, key=lambda r: r[4]): o.append(f'    Mode {{ f: {a:.1f}, g: {g:.2f}, hand: {h:.4f}, w: [' + ', '.join(f'{v:.4f}' for v in p) + '], out: [' + ', '.join(f'{v:.4f}' for v in q) + '] },')
        open('src/slapstick_table.rs', 'w').write('\n'.join(o + ['];', '']))


if __name__ == '__main__': main()
