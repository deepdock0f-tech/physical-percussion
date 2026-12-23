"""The snare drum's body as it sounds when the hoop is struck: both hoops, the tension rods, the lugs and the shell as one
structure (docs/SNARE.md §10.3-10.4). Writes the table of its modes.

    python3 analysis/sd_rim.py > src/snare_rim_table.rs

Hoops, two kinds (docs/SNARE.md §10.3): die-cast rings of 3-D beam elements (bending both ways, twist, stretching), and
hoops pressed from 1.6 mm steel sheet (triple-flanged), as a thin shell of revolution whose section can bend, both with
the ears of ten rods. The stick with its taper and bead is a free bending beam. Rods: springs
between the ears and the lugs. Lugs: masses on the shell; a rod pulls outside the wall, so its force turns into a pair of
forces across the wall. Shell: a cross-laminated maple cylinder (Donnell's terms, free-free beam functions along the axis)
that also moves as a rigid body. The heads' films are weak springs
between the hoops and the shell's edges and keep the edges round.
"""
import sys
import numpy as np
from scipy.linalg import eigh
from scipy.special import h1vp

RHO, C = 1.2, 343.0
FMAX = 11000.0
RODS = 10
SIZES = [("5 in", 0.1778, 0.127), ("6.5 in", 0.1778, 0.1651), ("piccolo", 0.1651, 0.0889)]
PHI0 = np.pi / RODS * 0.86     # the player strikes near the middle between two rods (D)
PHI_PRESSED = np.pi / RODS * 0.75

# hoop (A/D): zinc alloy, section 190 mm2, about 29 mm high; second moments, torsion constant; air: the effective section
# of air that moves with it, for its radiation as a line of dipoles
H = dict(rho=6600.0, E=85.5e9, G=32.0e9, A=1.9e-4, Iv=1.3e-8, Ih=4.0e-9, J=2.2e-9, ear=0.010, air=3.5e-4)
IN, OFF = 0.35, 0.008          # radial part of the blow; the struck edge's distance from the section's centre (m) (D)
# rods (A/D): steel, core 4.9 mm, 45 mm free; the threads and the swivel nut take 30 %
K_ROD = 0.7 * 200e9 * 1.9e-5 / 0.045
K_FILM = 5.0e9 * 0.25e-3 / 0.02      # N/m per m round the hoop: the head's collar (A/D)
# the heads' films stretched across hold the shell's edges round (plane stress, inextensional edge): N/m per m per order
K_DISC = [5.0e9 * h / 1.3 for h in (0.254e-3, 0.0762e-3)]
# shell (A/D): hard maple, 7 cross plies (4 round, 3 along), 7 mm; lugs 45 g, the rod 10 mm outside the wall, feet 40 mm apart
S = dict(h=0.007, rho=705.0, EL=12.6e9, ET=1.57e9, G=1.5e9, nu=0.1, lug=0.045, arm=0.010, feet=0.04, first=0.04, rigid=4.0,
         fittings=((1.65, 0.4, 0.18), (1.65 + np.pi, 0.4, 0.10)))     # the strainer and its butt plate: angle, height, kg (D)


def hoop(R, rng):
    """free hoop with its ears: (Hz, struck point, z at the rods, z round the hoop, radiation)"""
    N = 120
    phi = 2 * np.pi * np.arange(N) / N
    K, M = np.zeros((6 * N, 6 * N)), np.zeros((6 * N, 6 * N))
    L = 2 * R * np.sin(np.pi / N)
    E, G, A, J, m = H['E'], H['G'], H['A'], H['J'], H['rho'] * H['A']
    Ip = H['rho'] * (H['Iv'] + H['Ih'])
    ke, me = np.zeros((12, 12)), np.zeros((12, 12))
    def add(a, idx, v): a[np.ix_(idx, idx)] += v
    # local: x along, y radial, z along the drum's axis
    pair = np.array([[1, -1], [-1, 1.0]]); mass = np.array([[2, 1], [1, 2.0]])
    add(ke, (0, 6), pair * E * A / L); add(me, (0, 6), mass * m * L / 6)
    add(ke, (3, 9), pair * G * J / L); add(me, (3, 9), mass * Ip * L / 6)
    kb = np.array([[12, 6 * L, -12, 6 * L], [6 * L, 4 * L * L, -6 * L, 2 * L * L], [-12, -6 * L, 12, -6 * L], [6 * L, 2 * L * L, -6 * L, 4 * L * L]]) / L ** 3
    mb = np.array([[156, 22 * L, 54, -13 * L], [22 * L, 4 * L * L, 13 * L, -3 * L * L], [54, 13 * L, 156, -22 * L], [-13 * L, -3 * L * L, -22 * L, 4 * L * L]]) * m * L / 420
    sg = np.diag([1.0, -1, 1, -1])
    add(ke, (1, 5, 7, 11), kb * E * H['Ih']); add(me, (1, 5, 7, 11), mb)
    add(ke, (2, 4, 8, 10), sg @ kb @ sg * E * H['Iv']); add(me, (2, 4, 8, 10), sg @ mb @ sg)
    for e in range(N):
        t = phi[e] + np.pi / N
        ex = np.array([-np.sin(t), np.cos(t), 0]); ez = np.array([0, 0, 1.0])
        T = np.kron(np.eye(4), np.array([ex, np.cross(ez, ex), ez]))
        d = np.r_[6 * e:6 * e + 6, 6 * ((e + 1) % N):6 * ((e + 1) % N) + 6]
        K[np.ix_(d, d)] += T.T @ ke @ T; M[np.ix_(d, d)] += T.T @ me @ T
    rods = np.arange(RODS) * N // RODS
    for n in rods:
        mj = H['ear'] * (1 + 0.2 * rng.uniform(-1, 1))
        for c in range(3): M[6 * n + c, 6 * n + c] += mj
    w2, V = eigh(K, M)
    f = np.sqrt(np.maximum(w2, 0)) / (2 * np.pi)
    V = V[:, f < 1.6 * FMAX]; f = f[f < 1.6 * FMAX]; f[:6] = 0
    U = V.reshape(N, 6, -1)
    x = PHI0 / (2 * np.pi) * N; a = int(x); t = x - a
    p = U[a] * (1 - t) + U[(a + 1) % N] * t
    er = np.array([np.cos(PHI0), np.sin(PHI0), 0])
    u = p[:3] + np.cross(p[3:].T, -OFF * er).T          # the struck inner edge
    at = -u[2] + IN * (er @ u)
    return f, at, U[rods, 2, :], U[:, 2, :], U[:, :3, :], phi


# pressed hoop (A/D): steel sheet; its section's middle line as (outwards from the shell, up), mm: lip, wall, step that lies on
# the head's hoop, skirt, flange with the ears. air: the section of air that moves with it, radially / along the axis (m2)
P_ = dict(E=200e9, nu=0.29, rho=7850.0, t=1.6e-3, ear=0.010, air=(8e-4, 2.5e-4))
PROF = [(8, 32), (0, 30.5), (0, 17), (9, 14), (9, 2), (16, 0)]


def ring(R, rng):
    """free pressed hoop: per order n round it, conical shell elements (membrane + bending), then the ears' masses; returns as `hoop`"""
    E, nu, rho, t = P_['E'], P_['nu'], P_['rho'], P_['t']
    pts = [np.array(PROF[0], float)]; key = [0]
    for a, b in zip(PROF, PROF[1:]):
        a, b = np.array(a, float), np.array(b, float); k = max(2, int(round(np.hypot(*(b - a)) / 2.2)))
        pts += [a + (b - a) * (i + 1) / k for i in range(k)]; key.append(len(pts) - 1)
    P = np.array(pts) * 1e-3 + np.array([R, 0]); nn = len(P); nd = 4 * nn
    gp = [(0.5 - 0.5 * np.sqrt(0.6), 5 / 18), (0.5, 8 / 18), (0.5 + 0.5 * np.sqrt(0.6), 5 / 18)]
    Cm = E * t / (1 - nu ** 2) * np.array([[1, nu, 0], [nu, 1, 0], [0, 0, (1 - nu) / 2]]); Cb = Cm * t * t / 12
    res = []
    for n in range(0, 46):
        K, M = np.zeros((nd, nd)), np.zeros((nd, nd))
        for e in range(nn - 1):
            d = P[e + 1] - P[e]; l = np.hypot(*d); sa, ca = d / l
            Q = np.zeros((8, 8))              # (u v w b) x2 from (Ur Uz v b) x2
            for j in (0, 4): Q[j, j], Q[j, j + 1], Q[j + 1, j + 2], Q[j + 2, j], Q[j + 2, j + 1], Q[j + 3, j + 3] = sa, ca, 1, ca, -sa, 1
            k8, m8 = np.zeros((8, 8)), np.zeros((8, 8))
            for x, w in gp:
                r = P[e, 0] + x * d[0]
                u = np.array([1 - x, 0, 0, 0, x, 0, 0, 0]); du = np.array([-1, 0, 0, 0, 1, 0, 0, 0]) / l
                v = np.roll(u, 1); dv = np.roll(du, 1)
                H0 = np.array([1 - 3 * x ** 2 + 2 * x ** 3, l * (x - 2 * x ** 2 + x ** 3), 3 * x ** 2 - 2 * x ** 3, l * (x ** 3 - x ** 2)])
                H1 = np.array([(-6 * x + 6 * x ** 2) / l, 1 - 4 * x + 3 * x ** 2, (6 * x - 6 * x ** 2) / l, 3 * x ** 2 - 2 * x])
                H2 = np.array([(-6 + 12 * x) / l ** 2, (-4 + 6 * x) / l, (6 - 12 * x) / l ** 2, (6 * x - 2) / l])
                W = [np.array([0, 0, h[0], h[1], 0, 0, h[2], h[3]]) for h in (H0, H1, H2)]
                Bm = np.array([du, (n * v + sa * u + ca * W[0]) / r, dv - n * u / r - sa * v / r])
                Bb = np.array([-W[2], n * n * W[0] / r ** 2 + n * ca * v / r ** 2 - sa * W[1] / r, 2 * (n * W[1] / r - n * sa * W[0] / r ** 2 + ca * dv / r - sa * ca * v / r ** 2)])
                k8 += w * l * r * (Bm.T @ Cm @ Bm + Bb.T @ Cb @ Bb); m8 += w * l * r * rho * t * (np.outer(u, u) + np.outer(v, v) + np.outer(W[0], W[0]))
            i = slice(4 * e, 4 * e + 8); K[i, i] += Q.T @ k8 @ Q; M[i, i] += Q.T @ m8 @ Q
        a = 2 * np.pi if n == 0 else np.pi
        M += np.eye(nd) * 1e-9
        w2, V = eigh(K * a, M * a); f = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi
        for q in np.where(f < 1.6 * FMAX)[0]:
            if n == 0 and abs(V[2::4, q]).max() > 1e-6 * abs(V[:, q]).max() and abs(V[2::4, q]).max() > abs(V[0::4, q]).max() + abs(V[1::4, q]).max(): continue   # twisting in its plane
            for sn in ((0,) if n == 0 else (0, 1)): res.append((0.0 if f[q] < 20 else f[q], n, sn, V[:, q].reshape(nn, 4)))
    f = np.array([a[0] for a in res]); N = 120; phi = 2 * np.pi * np.arange(N) / N
    cs = lambda n, sn, p: np.sin(n * p) if sn else np.cos(n * p)
    si = lambda n, sn, p: -np.cos(n * p) if sn else np.sin(n * p)
    lip, step, ear = key[0], (key[2] + key[3]) // 2, key[4]
    at = np.array([(-v[lip, 1] + IN * v[lip, 0]) * cs(n, sn, PHI_PRESSED) for _, n, sn, v in res])
    th = 2 * np.pi * np.arange(RODS) / RODS
    zr = np.array([v[ear, 1] * cs(n, sn, th) for _, n, sn, v in res]).T
    zs = np.array([v[step, 1] * cs(n, sn, phi) for _, n, sn, v in res]).T
    seg = np.hypot(*np.diff(P, axis=0).T); wt = (np.r_[seg, 0] + np.r_[0, seg]) / 2 / seg.sum()
    ar, az = P_['air']
    ur = np.array([ar * wt @ v[:, 0] * cs(n, sn, phi) for _, n, sn, v in res]); uz = np.array([az * wt @ v[:, 1] * cs(n, sn, phi) for _, n, sn, v in res])
    xyz = np.stack([ur * np.cos(phi), ur * np.sin(phi), uz], 0).transpose(2, 0, 1) / H['air']     # point, axis, mode
    ears = [np.stack([v[ear, 0] * cs(n, sn, th) for _, n, sn, v in res], 1), np.stack([v[ear, 1] * cs(n, sn, th) for _, n, sn, v in res], 1), np.stack([v[ear, 2] * si(n, sn, th) for _, n, sn, v in res], 1)]
    m = np.eye(len(f)); mj = P_['ear'] * (1 + 0.2 * rng.uniform(-1, 1, RODS))
    for u in ears: m += u.T @ (mj[:, None] * u)
    w2, V = eigh(np.diag((2 * np.pi * f) ** 2), m)
    g = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi; g[g < 20] = 0
    return g, at @ V, zr @ V, zs @ V, np.tensordot(xyz, V, 1), phi


def beam(m, xi):
    if m == 0: return np.ones_like(xi)
    if m == 1: return np.sqrt(12) * (xi - 0.5)
    b = {2: 4.730041, 3: 7.853205, 4: 10.995608}.get(m, (2 * m - 1) * np.pi / 2)
    s = (np.cosh(b) - np.cos(b)) / (np.sinh(b) - np.sin(b))
    return 0.5 * (1 + s) * np.exp(-b * xi) + 0.5 * (1 - s) * np.exp(b * xi) + np.cos(b * xi) - s * np.sin(b * xi)


def shell(R, L):
    h = S['h']; rh = S['rho'] * h
    z = np.linspace(-0.5, 0.5, 8) * h
    rnd = [i % 2 == 0 for i in range(7)]                # the outer plies run round the shell
    Dr = sum((z[i + 1] ** 3 - z[i] ** 3) / 3 * (S['EL'] if rnd[i] else S['ET']) for i in range(7))
    Dx = sum((z[i + 1] ** 3 - z[i] ** 3) / 3 * (S['ET'] if rnd[i] else S['EL']) for i in range(7))
    Dxy = 2 * S['G'] * h ** 3 / 12 + S['nu'] * np.sqrt(Dr * Dx)
    Em = (4 * S['ET'] + 3 * S['EL']) / 7
    modes = []
    for n in range(2, 36):
        for m in range(0, 10):
            kn = n / R
            if m < 2:
                w2 = Dr / (rh * R ** 4) * n ** 2 * (n ** 2 - 1) ** 2 / (n ** 2 + 1)
                if m == 1: w2 *= 1 + 24 * (1 - S['nu']) * (Dxy / Dr) * R * R / (n * n * L * L)
            else:
                km = {2: 4.73, 3: 7.853, 4: 10.996}.get(m, (2 * m - 1) * np.pi / 2) / L
                w2 = (Dx * km ** 4 + 2 * Dxy * km ** 2 * kn ** 2 + Dr * kn ** 4 + Em * h / R ** 2 * km ** 4 / (km ** 2 + kn ** 2) ** 2) / rh
            f = np.sqrt(w2) / (2 * np.pi)
            if f < 1.6 * FMAX: modes += [(f, n, m, 0), (f, n, m, 1)]
    return modes, rh * 2 * np.pi * R * L / 2


def body(R, L, make, phi0):
    rng = np.random.default_rng(14)
    hoops = [make(R + 0.009, rng) for _ in range(2)]
    sm, smass = shell(R, L)
    n0, n1, ns = len(hoops[0][0]), len(hoops[1][0]), len(sm)
    nt = n0 + n1 + ns + 3
    ih, is_, ir = [slice(0, n0), slice(n0, n0 + n1)], slice(n0 + n1, n0 + n1 + ns), slice(n0 + n1 + ns, nt)
    th = 2 * np.pi * np.arange(RODS) / RODS
    sh = lambda q, x: np.array([(np.sin if sn else np.cos)(n * q) * beam(m, np.array([x]))[0] for f, n, m, sn in sm]) / np.sqrt(smass)
    inertia = S['rigid'] * (R * R / 2 + L * L / 12)
    rigid = lambda q: np.array([1 / np.sqrt(S['rigid']), R * np.cos(q) / np.sqrt(inertia), R * np.sin(q) / np.sqrt(inertia)])
    # stiffness outside the wood, in the wood; and of the first the part in the rods with their threads and washers, and in
    # the head's collar under the hoop
    Km, Kw, Kr, Kf, M = [np.zeros((nt, nt)) for _ in range(4)] + [np.eye(nt)]
    for s in range(2): Km[ih[s], ih[s]] = np.diag((2 * np.pi * hoops[s][0]) ** 2)
    Kw[is_, is_] = np.diag([(2 * np.pi * a[0]) ** 2 for a in sm])
    for s in range(2):
        up = 1 if s == 0 else -1
        x1, x2 = S['first'] / L, (S['first'] + S['feet']) / L
        if x2 > 0.5: x1, x2 = 0.5 - S['feet'] / L / 2, 0.5 + S['feet'] / L / 2          # a shallow drum: one lug for both
        if s == 1: x1, x2 = 1 - x1, 1 - x2
        for j in range(RODS):
            mid = np.zeros(nt); mid[is_] = sh(th[j], (x1 + x2) / 2)
            M += S['lug'] * (1 + 0.1 * rng.uniform(-1, 1)) * np.outer(mid, mid)
            d = np.zeros(nt); d[ih[s]] = up * hoops[s][2][j]; d[ir] = -up * rigid(th[j])
            d[is_] = -S['arm'] / S['feet'] * (sh(th[j], x1) - sh(th[j], x2))
            b = K_ROD * (1 + 0.15 * rng.uniform(-1, 1)) * np.outer(d, d)
            Km += b; Kr += b
        for sn in (0, 1):
            for nr in range(2, 36):
                d = np.zeros(nt)
                for q, (f, n, m, z) in enumerate(sm):
                    if n == nr and z == sn: d[is_.start + q] = beam(m, np.array([float(s)]))[0] / np.sqrt(smass)
                Kw += K_DISC[s] * (nr - 1) / R * np.pi * R * np.outer(d, d)
        N = len(hoops[s][5]); k = K_FILM * 2 * np.pi * R / N
        for n in range(N):
            d = np.zeros(nt); d[ih[s]] = hoops[s][3][n]; d[ir] = -rigid(hoops[s][5][n])
            b = k * np.outer(d, d)
            Km += b; Kf += b
    for q, x, kg in S['fittings']:
        mid = np.zeros(nt); mid[is_] = sh(q + phi0, x)
        M += kg * np.outer(mid, mid)
    w2, V = eigh(Km + Kw, M)
    w2 = np.maximum(w2, (2 * np.pi * 15.0) ** 2)          # the drum as a whole, on its stand (D)
    f = np.sqrt(w2) / (2 * np.pi)
    B = {m: beam(m, np.linspace(0, 1, 201)) for m in range(10)}
    nn, mm, ss = (np.array([a[i] for a in sm]) for i in (1, 2, 3))
    mu = np.linspace(-0.96, 0.96, 24); xi = np.linspace(0, 1, 201)
    dirs = [np.array([np.cos(t) * np.cos(p), np.cos(t) * np.sin(p), np.sin(t)]) for t in np.arcsin(np.linspace(-0.95, 0.95, 10)) for p in 2 * np.pi * np.arange(12) / 12]
    phi = hoops[0][5]; pos = (R + 0.009) * np.c_[np.cos(phi), np.sin(phi), 0 * phi]
    out = []
    for i in range(len(f)):
        if f[i] >= FMAX: continue
        v = V[:, i]; k = 2 * np.pi * f[i] / C
        wood, rods, collar = (v @ a @ v / w2[i] for a in (Kw, Kr, Kf))
        at = hoops[0][1] @ v[ih[0]]
        # shell: far field of an infinite cylinder, per order round it; hoops: lines of dipoles
        ft = {m: np.trapezoid(B[m] * np.exp(-1j * k * L * np.outer(mu, xi)), xi, axis=1) * L for m in B}
        a = v[is_] / np.sqrt(smass); e = 0
        for n in range(2, 36):
            hn = k * np.sqrt(1 - mu ** 2) * np.abs(h1vp(n, k * R * np.sqrt(1 - mu ** 2)))
            for sn in (0, 1): e = e + 0.5 * np.abs(RHO / np.pi * sum(a[q] * ft[mm[q]] for q in np.where((nn == n) & (ss == sn))[0]) / hn) ** 2
        rs = np.sqrt(np.mean(e)); rh = 0
        for s in range(2):
            u = hoops[s][4] @ v[ih[s]]
            rh += np.mean([abs(np.sum((u @ d) * np.exp(1j * k * pos @ d)) * 2 * np.pi * (R + 0.009) / len(phi)) ** 2 for d in dirs])
        rh = RHO * H['air'] * 2 * np.pi * f[i] / (4 * np.pi * C) * np.sqrt(rh)
        g = v[ir]
        out.append((f[i], at, rs, rh, wood, rods, collar, -g[0] / np.sqrt(S['rigid']), -R * (g[1] * np.cos(phi0) + g[2] * np.sin(phi0)) / np.sqrt(inertia)))
    return out


def stick(d=0.0151, neck=0.0075, bead=0.0105, taper=0.085, L=0.406, E=15.6e9, G=0.95e9, rho=750.0, hand=0.26, tip=0.007):
    """the stick with taper and bead (5B; the taper's measures D), free: mass, centre of mass, inertia, air it moves (m3), and
    per bending mode (unit modal mass) Hz, shape at the bead and at the hand, radiation as a line of dipoles, share of its
    stiffness in shear. Wood is soft in shear along the grain (E / G = 16), so the beam is Timoshenko's: linear elements in
    deflection and rotation, the shear at the middle of each"""
    N = 203; x = np.linspace(0, L, N + 1); l = L / N; xm = (x[1:] + x[:-1]) / 2
    D = np.where(xm < 0.013, np.sqrt(np.maximum(0, 1 - ((xm - 0.0065) / 0.0066) ** 2)) * bead, 0)
    D = np.maximum(D, np.where(xm < 0.010, 0, np.interp(xm, [0.010, taper], [neck, d])))
    Kb, Ks, M = (np.zeros((2 * N + 2,) * 2) for _ in range(3))
    two = np.array([[2, 1], [1, 2.0]]) * l / 6
    for e in range(N):
        A, I = np.pi * D[e] ** 2 / 4, np.pi * D[e] ** 4 / 64
        w, r = [2 * e, 2 * e + 2], [2 * e + 1, 2 * e + 3]
        Kb[np.ix_(r, r)] += E * I / l * np.array([[1, -1], [-1, 1]])
        g = np.array([-1 / l, -0.5, 1 / l, -0.5]); i = slice(2 * e, 2 * e + 4)      # w' - rotation
        Ks[i, i] += 0.9 * G * A * l * np.outer(g, g)
        M[np.ix_(w, w)] += rho * A * two; M[np.ix_(r, r)] += rho * I * two
    w2, V = eigh(Kb + Ks, M); f = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi
    m = np.sum(rho * np.pi * D ** 2 / 4 * l)
    out = []; U = V[::2]
    dm = rho * np.pi * D ** 2 / 4 * l; xc = (xm * dm).sum() / m; J = ((xm - xc) ** 2 * dm).sum()
    at = lambda u, q: np.interp(q, x, u)
    S = np.pi * D ** 2 / 2                              # air it moves, per metre
    mu = np.linspace(-0.98, 0.98, 48)
    for i in range(2, 12):
        k = 2 * np.pi * f[i] / C; u = (U[1:, i] + U[:-1, i]) / 2
        e = np.mean([0.5 * (1 - c * c) * abs(np.sum(S * u * np.exp(1j * k * xm * c)) * l) ** 2 for c in mu])
        out.append((f[i], at(U[:, i], tip), at(U[:, i], hand), RHO * 2 * np.pi * f[i] / (4 * np.pi * C) * np.sqrt(e), V[:, i] @ Ks @ V[:, i] / w2[i]))
    return m, xc, J, S.sum() * l, out


def main():
    print("//! GENERATED by analysis/sd_rim.py (python3 analysis/sd_rim.py > src/snare_rim_table.rs) — do not edit.")
    print("//! Modes of the drum's body (both hoops, rods, lugs, shell), each with unit modal mass (kg). docs/SNARE.md §10.3.\n")
    print("/// `at`: motion of the struck point (downwards); `shell`, `hoops`: radiation, Pa at 1 m per m/s² of the mode, rms over the\n/// directions; `wood`, `rods`, `collar`: the shares of its stiffness that are in the shell, in the rods\n/// and in the head's collar under the hoop; `axial`, `tilt`: the shell's motion as a whole\n/// (downwards; the tilt as the edge's motion on the player's side)")
    print("pub struct BodyMode { pub f: f64, pub at: f64, pub shell: f64, pub hoops: f64, pub wood: f64, pub rods: f64, pub collar: f64, pub axial: f64, pub tilt: f64 }\n")
    for table, note, make, phi0 in (("DIE_CAST", "with die-cast hoops", hoop, PHI0), ("PRESSED", "with hoops of 1.6 mm pressed steel", ring, PHI_PRESSED)):
        print(f"/// {note}\npub static {table}: [&[BodyMode]; {len(SIZES)}] = [")
        for name, R, L in SIZES:
            print(f"    // {name}\n    &[")
            for m in body(R, L, make, phi0):
                print("        BodyMode { " + ", ".join(f"{k}: {v:e}" for k, v in zip(("f", "at", "shell", "hoops", "wood", "rods", "collar", "axial", "tilt"), m)).replace(f"{m[0]:e}", f"{m[0]:.2f}", 1) + " },")
            print("    ],")
        print("];\n")
    m, xc, J, air, modes = stick()
    print("/// The stick with its taper and bead (free; struck with the bead, 7 mm from the tip; held 26 cm from it): mass (kg), centre of\n/// mass (m from the tip), radius of gyration (m), air it moves (m³)")
    print(f"pub static STICK: (f64, f64, f64, f64) = ({m:.6f}, {xc:.5f}, {np.sqrt(J / m):.5f}, {air:.4e});")
    print("/// its bending modes, unit modal mass: Hz, shape at the bead, at the hand, radiation (Pa at 1 m per m/s², rms over the directions), share in shear")
    print(f"pub static STICK_MODES: [(f64, f64, f64, f64, f64); {len(modes)}] = [")
    for a in modes: print("    (%.1f, %.4f, %.4f, %.4e, %.3f)," % a)
    print("];")


if __name__ == "__main__":
    main()
