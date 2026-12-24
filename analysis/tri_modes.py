"""Triangle: the modes of a bent steel rod with one open corner, and what it radiates. Writes src/triangle_table.rs.

  python3 analysis/tri_modes.py check   compares with the triangle measured by Stanciu et al. 2022 (docs/TRIANGLE.md)
  python3 analysis/tri_modes.py write   -> src/triangle_table.rs

The rod is a chain of 1 mm Timoshenko beam elements (stretching, bending with shear and rotary inertia, torsion), free
everywhere: it hangs from a thin loop. In a plane frame the motion in the plane and out of it are independent.
"""
import sys
import numpy as np
from scipy.linalg import eigh
from scipy.special import h1vp

C0, RHO0 = 343.0, 1.204


def path(sides, bends, gap, h=1e-3):
    """Centre line, from the open end along the base, round the closed bottom corner, up the right side, round the top, down the
    left side. sides: base, right, left between the corners of the straight centre lines (m); bends: radii at the two closed corners;
    gap: length missing at the open corner on both ends."""
    a, b, c = sides
    P0 = np.zeros(2); P1 = np.array([a, 0.0])
    x = (a * a + c * c - b * b) / (2 * a); P2 = np.array([x, np.sqrt(c * c - x * x)])
    pts = [P1 / a * gap]
    for A, B, D, r in ((P0, P1, P2, bends[0]), (P1, P2, P0, bends[1])):
        u, v = (B - A) / np.linalg.norm(B - A), (D - B) / np.linalg.norm(D - B)
        turn = np.arccos(u @ v); s = B - u * r * np.tan(turn / 2)
        n = np.array([-u[1], u[0]]); O = s + n * r
        pts.append(s)
        k = max(4, int(round(r * turn / h)))
        pts += [O + r * (np.sin(turn * i / k) * u - np.cos(turn * i / k) * n) for i in range(1, k + 1)]
    pts.append(P2 / c * gap)
    out = [pts[0]]
    for p, q in zip(pts[:-1], pts[1:]):
        k = max(1, int(round(np.linalg.norm(q - p) / h)))
        out += [p + (q - p) * i / k for i in range(1, k + 1)]
    return np.array(out)


def rod(X, d, tip, thin):
    """diameter of each element: pointed ends, from `thin` d at the end to d after the length `tip`"""
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(X, axis=0), axis=1))]; m = (s[1:] + s[:-1]) / 2
    return d * np.clip(thin + (1 - thin) * np.minimum(m, s[-1] - m) / max(tip, 1e-6), 0, 1)


# Black Swamp OV-TR6 and OV-TR8 (11 mm steel): the sides, bends and ends that put the modes on the lines of the owner's recordings
SIZES = {
    '6in': dict(sides=(.16761, .16886, .16956), bends=(.01193, .01256), gap=.01435, tip=.01425, thin=.585, d=.011, cs=5150.0),
    '8in': dict(sides=(.21147, .21831, .21831), bends=(.01146, .01146), gap=.01217, tip=.00271, thin=.35, d=.011, cs=5187.0),
    # no recording: the 8" enlarged, with a rod of 12 mm (guess)
    '10in': dict(sides=(.26434, .27289, .27289), bends=(.01433, .01433), gap=.0152, tip=.003, thin=.35, d=.012, cs=5187.0),
}
# Modes put on the line of the recording that they belong to: (family, computed Hz, recorded Hz). The model is within about 0.5 %, but the
# beat of two close modes hangs on their small distance: at 2.4 kHz the 6" has 9 Hz where the computation gives 1 Hz. Above 10 kHz
# (1 % off) the pairing is a guess.
LINES = {'6in': [(1, 1103, 1102.7), (0, 1369, 1361.2), (1, 2100, 2090.3), (0, 2167, 2152.4), (0, 2399, 2397.0), (1, 2400, 2388.4), (1, 3753, 3752.9),
                 (0, 4321, 4329.9), (1, 4770, 4791.9), (0, 5384, 5400.7), (1, 5849, 5848.8), (1, 5912, 5913.0), (0, 6607, 6632.8), (1, 6682, 6660.3),
                 (0, 8562, 8618.6), (1, 8636, 8647.2), (1, 10717, 10678.0), (0, 10764, 10854.0), (0, 11964, 12105.0), (1, 12729, 12664.0),
                 (0, 14234, 14243.0), (1, 14280, 14423.0), (0, 14986, 15131.0), (1, 16324, 16366.0)]}
RHO, NU = 7850.0, 0.29


def directions(n=400):
    i = np.arange(n) + 0.5; z = 1 - 2 * i / n; q = np.pi * (1 + 5 ** 0.5) * i
    return np.c_[np.sqrt(1 - z * z) * np.cos(q), np.sqrt(1 - z * z) * np.sin(q), z]


def radiation(X, d, f, u, N):
    """pressure (Pa) at 1 m in the directions N for velocity amplitudes u (m/s, nodes x 3). Every short piece of the rod pushes the air
    as a cylinder moving sideways does (exact for a long one); pieces do not shade each other."""
    k = 2 * np.pi * f / C0
    Y = np.c_[X, np.zeros(len(X))]; dY = np.diff(Y, axis=0); L = np.linalg.norm(dY, axis=1); t = dY / L[:, None]
    v = (u[1:] + u[:-1]) / 2; v = v - (v * t).sum(1)[:, None] * t
    mid = (Y[1:] + Y[:-1]) / 2; a = d / 2
    sin = np.sqrt(np.maximum(1 - (N @ t.T) ** 2, 1e-9)); z = k * a * sin
    C = 2j / np.pi / (z * z * h1vp(1, z))
    return RHO0 * 2 * np.pi * f * k / 2 * ((N @ v.T) * C * np.exp(-1j * k * (N @ mid.T)) * a * a * L).sum(1)


def modes(X, d, E, rho, nu, fmax, low=False):
    """frequencies, shapes ux uy uz per unit modal mass (modes x nodes), family 0 in the plane, 1 out of it. d: diameter, of each element;
    low: with the motions of the whole rod"""
    n = len(X); d = np.broadcast_to(d, n - 1); As = np.pi * d * d / 4; Is = np.pi * d ** 4 / 64; G = E / 2 / (1 + nu); ks = 0.9
    dX = np.diff(X, axis=0); L = np.linalg.norm(dX, axis=1); T = dX / L[:, None]
    nA = np.zeros(n); nI = np.zeros(n)
    for q in (slice(0, -1), slice(1, None)): nA[q] += L * As / 2; nI[q] += L * Is / 2
    res = []
    for fam in (0, 1):
        K = np.zeros((3 * n, 3 * n))
        for e in range(n - 1):
            l = L[e]; c, s = T[e]; A, I = As[e], Is[e]
            ix = np.r_[3 * e:3 * e + 6]
            if fam == 0:  # ux, uy, rotation about z
                B = [(E * A, [-c / l, -s / l, 0, c / l, s / l, 0]),
                     (G * A * ks, [s / l, -c / l, -.5, -s / l, c / l, -.5]),
                     (E * I, [0, 0, -1 / l, 0, 0, 1 / l])]
            else:  # uz, rotations about x and y; t = tangent, m = normal in the plane (-s, c); slope of uz = -(rotation about m)
                B = [(G * A * ks, [-1 / l, -s / 2, c / 2, 1 / l, -s / 2, c / 2]),
                     (E * I, [0, s / l, -c / l, 0, -s / l, c / l]),
                     (G * 2 * I, [0, -c / l, -s / l, 0, c / l, s / l])]
            for k, b in B:
                b = np.array(b); K[np.ix_(ix, ix)] += k * l * np.outer(b, b)
        M = np.zeros((3 * n, 3 * n)); r = np.arange(n)
        if fam == 0:
            M[3 * r, 3 * r] = M[3 * r + 1, 3 * r + 1] = rho * nA; M[3 * r + 2, 3 * r + 2] = rho * nI
        else:
            M[3 * r, 3 * r] = rho * nA
            for e in range(n - 1):  # rotary inertia: I about the normal, 2 I about the axis of the rod
                t = T[e]; J = rho * Is[e] * L[e] / 2 * (np.eye(2) + np.outer(t, t))
                for q in (e, e + 1): M[3 * q + 1:3 * q + 3, 3 * q + 1:3 * q + 3] += J
        w2, V = eigh(K, M)
        f = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi
        for j in np.where(((f > 5) | low) & (f < fmax))[0]:
            v = V[:, j].reshape(n, 3); u = np.zeros((n, 3))
            if fam == 0: u[:, :2] = v[:, :2]
            else: u[:, 2] = v[:, 0]
            res.append((f[j], fam, u))
    res.sort(key=lambda m: m[0])
    return res, rho * nA, rho * (As * L).sum()


if __name__ == '__main__' and sys.argv[1:] == ['check']:
    # the measured triangle T1: sides 149, 161, 149 mm, rod 7.84 mm, 166.97 g, E 184.479 GPa, 7818 kg/m3
    X = path((0.149, 0.161, 0.149), (0.009, 0.009), 0.0)
    r, _, m = modes(X, 7.84e-3, 184.479e9, 7818, 0.3, 1800)
    print(f'mass {m * 1e3:.1f} g:', ' '.join(f'{f:.0f}{"io"[k]}' for f, k, _ in r))
    print('their finite elements: 156 162 269 805 979 1466 1499 1627; measured first 159.5, strongest 1657')

# Places of the table. x: along the base from the open corner (share of its length), then distances from the closed bottom corner up
# the right side, from the top down the right side and from the top down the left side (share of the side).
BASE = [.50, .54, .58, .62, .66, .70, .74, .78, .82, .86, .90, .93]
SIDE = [.07, .11, .15, .19, .23, .27, .31, .35, .39, .43, .47, .51, .55, .59]
TOP_HZ, HEARD_HZ = 45000.0, 20000.0
GRIP = 0.02     # the fingers lie on this length of the rod on both sides of the top (m)


def table(name, h=1e-3):
    S = SIZES[name]; X = path(S['sides'], S['bends'], S['gap'], h); d = rod(X, S['d'], S['tip'], S['thin'])
    r, node, mass = modes(X, d, S['cs'] ** 2 * RHO, RHO, NU, TOP_HZ, low=True)
    t = np.gradient(X, axis=0); t /= np.linalg.norm(t, axis=1)[:, None]; n = np.c_[-t[:, 1], t[:, 0]]
    a, b, c = S['sides']; P0 = np.zeros(2); P1 = np.array([a, 0.0]); x = (a * a + c * c - b * b) / (2 * a); P2 = np.array([x, np.sqrt(c * c - x * x)])
    at = [P1 * q for q in BASE] + [P1 + (P2 - P1) * q for q in SIDE] + [P2 + (P1 - P2) * q for q in SIDE] + [P2 + (P0 - P2) * q for q in SIDE]
    at = [int(np.argmin(np.linalg.norm(X - p, axis=1))) for p in at]
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(X, axis=0), axis=1))]; top = s[int(np.argmax(X[:, 1]))]; grip = np.abs(s - top) < GRIP
    N = directions(); front = N @ np.array([0.0, 0.5, 0.866]) > np.cos(np.radians(40))
    out = []
    lines = {min((i for i in range(len(r)) if r[i][1] == k), key=lambda i: abs(r[i][0] - f)): g for k, f, g in LINES.get(name, [])}
    assert len(lines) == len(LINES.get(name, []))
    for i, (f, fam, u) in enumerate(r):
        f = lines.get(i, f)
        w = (u[:, :2] * n).sum(1) if fam == 0 else u[:, 2]
        g = o = 0.0
        if 5 < f < HEARD_HZ:
            p = radiation(X, d, f, u, N); q = np.abs(p) ** 2; g = 4 * np.pi * q.mean() / (2 * RHO0 * C0); o = np.sqrt(0.5 * q.mean() + 0.5 * q[front].mean())
        out.append((max(f, 0.0) if f > 5 else 0.0, fam, g, o, (u[grip] ** 2).sum(1).mean(), w[at]))
    return mass, out


if __name__ == '__main__' and sys.argv[1:] == ['write']:
    with open('src/triangle_table.rs', 'w') as fo:
        nx = len(BASE) + 3 * len(SIDE)
        fo.write('// Generated by analysis/tri_modes.py. Do not edit.\n\n')
        fo.write('/// A mode of the bent rod (unit modal mass). f: Hz (0: the rod moving as a whole); out: 1 = out of the plane; g: loss to the air (1/s, amplitude);\n'
                 '/// p: sound at 1 m (Pa per m/s of modal velocity; 0 above 20 kHz); grip: mean squared motion where the fingers hold it (1/kg);\n'
                 '/// w: motion at the places BASE, then SIDE from the bottom corner up, from the top down on the right, from the top down on the left (1/sqrt kg)\n')
        fo.write(f'pub struct Mode {{ pub f: f32, pub out: u8, pub g: f32, pub p: f32, pub grip: f32, pub w: [f32; {nx}] }}\n')
        fo.write(f'pub const BASE: [f64; {len(BASE)}] = {BASE};\npub const SIDE: [f64; {len(SIDE)}] = {SIDE};\n')
        for name in SIZES:
            m, l = table(name)
            fo.write(f'/// {name}: {m * 1e3:.0f} g\npub static M{name[:-2]}: [Mode; {len(l)}] = [\n')
            for f, fam, g, o, gr, w in l:
                fo.write(f'    Mode {{ f: {f:.2f}, out: {fam}, g: {g:.4f}, p: {o:.5f}, grip: {gr:.4f}, w: [' + ', '.join(f'{v:.4f}' for v in w) + '] },\n')
            fo.write('];\n'); print(name, f'{m * 1e3:.0f} g', len(l), 'modes,', sum(1 for x in l if 5 < x[0] < HEARD_HZ), 'heard')
