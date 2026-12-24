"""Woodblock: a block of maple with a slot, the air in the slot and the sound outside. Writes src/woodblock_table.rs.

  python3 analysis/wb_modes.py check   the parts against known answers, and a finer mesh
  python3 analysis/wb_modes.py write   -> src/woodblock_table.rs (a few minutes; needs numpy, scipy, pypardiso)

1. The wood: solid finite elements (20-node bricks), maple with its three different stiffnesses. x along the grain and the block, y from
   the slot's mouth to the back, z up. The rings stand upright in the top ("vertical grain"), so y is the radial direction.
2. The air in the slot: pressure even over the slot's height, waves along its length and depth.
3. The air outside: boundary elements on the block's box, the mouth being part of its front, above a table with a soft cover.
4. The three together have damped, complex vibrations (poles). The displacement at x for a force at y is the sum of
   psi(x) psi(y) / (w - wk) and the mirrored terms; the sound at 1 m the same with P in place of psi(x).
"""
import sys
import numpy as np, scipy.sparse as sp, scipy.linalg as sl
from scipy.sparse.linalg import eigsh, LinearOperator

C0, RHO0, IN = 343.0, 1.204, 0.0254
# Hard maple (Wood Handbook, FPL, tables 5-1 to 5-3): E along the grain with the 10 % for shear, ratios of the others. GRT is not listed (guess).
# Density from the weights shops give (X Large 2.2 lb, Medium 1.2 lb); the stiffness grows with it.
RHO = 745.0
MAPLE = dict(EL=12.6e9 * 1.1 * RHO / 706, er=.132, et=.065, glr=.111, glt=.063, grt=.02, nLR=.424, nLT=.476, nRT=.774)
ETA = 0.013    # loss factor of the wood
TABLE = 0.6    # share of the sound that the table's cover gives back
SLOT = 0.012   # height of the slot (m), from the photograph
WALL = 0.045   # wood left at each end of the slot (share of the length), from the photograph
# length, width = height (inch; the maker's and shops' figures), top above the slot (mm), wood behind the slot (mm), speed of sound in
# the slot (factor: stands for what is not known of its shape). The last three put the two lowest poles on the owner's recordings.
SIZES = {'Tiny': (5.75, 2.0, 10.0, 6.5, 1.04), 'Small': (6.625, 2.25, 12.5, 5.0, 1.04), 'Medium': (8.125, 2.5, 12.7, 7.5, 0.90),
         'Large': (8.875, 2.75, 12.7, 10.0, 0.90), 'Extra large': (10.5, 3.0, 12.7, 5.0, 0.96)}
SPOT = [0.0, .04, .08, .12, .16, .20, .24, .28, .32, .36, .40, .43, .46, .48]   # places along the top (share of the length from the middle)
IN_FROM_FRONT = 0.016                                                            # and their distance from the front edge (m)
TOP_HZ = 10000.0
FQ = np.r_[np.arange(150, 3000, 250), np.arange(3000, 12601, 400)].astype(float)
FRONT = np.array([[0, -np.cos(np.radians(10)), np.sin(np.radians(10))]])         # the listener: in front of the slot


def seg(points, h):
    g = [points[0]]
    for a, b in zip(points[:-1], points[1:]):
        if b - a < 1e-9: continue
        n = max(1, int(round((b - a) / h))); g += [a + (b - a) * i / n for i in range(1, n + 1)]
    return np.array(g)


# ---- 1. the wood
def stiffness(EL, er, et, glr, glt, grt, nLR, nLT, nRT):
    ER, ET = er * EL, et * EL; S = np.zeros((6, 6)); S[0, 0] = 1 / EL; S[1, 1] = 1 / ER; S[2, 2] = 1 / ET
    S[0, 1] = S[1, 0] = -nLR / EL; S[0, 2] = S[2, 0] = -nLT / EL; S[1, 2] = S[2, 1] = -nRT / ER
    S[3, 3] = 1 / (grt * EL); S[4, 4] = 1 / (glt * EL); S[5, 5] = 1 / (glr * EL)  # yz, xz, xy
    return np.linalg.inv(S)


XI = np.array([[-1, -1, -1], [1, -1, -1], [1, 1, -1], [-1, 1, -1], [-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1], [0, -1, -1], [1, 0, -1], [0, 1, -1],
               [-1, 0, -1], [0, -1, 1], [1, 0, 1], [0, 1, 1], [-1, 0, 1], [-1, -1, 0], [1, -1, 0], [1, 1, 0], [-1, 1, 0]], float)


def shape(p):
    x = XI * p; N = np.zeros(20); D = np.zeros((20, 3)); a = 1 + x
    for i in range(20):
        X = XI[i]; z = np.where(X == 0)[0]
        if len(z) == 0:
            s = x[i].sum() - 2; N[i] = a[i].prod() * s / 8
            for k in range(3):
                o = [j for j in range(3) if j != k]; D[i, k] = X[k] * a[i, o[0]] * a[i, o[1]] * (s + a[i, k]) / 8
        else:
            m = z[0]; o = [j for j in range(3) if j != m]; b = 1 - p[m] ** 2; N[i] = b * a[i, o[0]] * a[i, o[1]] / 4
            D[i, m] = -2 * p[m] * a[i, o[0]] * a[i, o[1]] / 4; D[i, o[0]] = b * X[o[0]] * a[i, o[1]] / 4; D[i, o[1]] = b * X[o[1]] * a[i, o[0]] / 4
    return N, D


def lowest(K, M, fmax, n):
    """modes below fmax (Hz), unit modal mass; the solver's shift lies below zero so that the free block's own motions do no harm"""
    import pypardiso
    s = -(2 * np.pi * 300) ** 2; A = sp.csr_matrix(sp.triu(sp.csr_matrix(K - s * M))); A.sort_indices()
    P = pypardiso.PyPardisoSolver(mtype=2); P.set_phase(12); P._call_pardiso(A, np.zeros((A.shape[0], 1))); P.set_phase(33)
    op = LinearOperator(A.shape, matvec=lambda x: P._call_pardiso(A, np.asfortranarray(x.reshape(-1, 1))).ravel(), dtype=float); M = sp.csr_matrix(M)
    while True:
        w2, V = eigsh(K, k=n, M=M, sigma=s, which='LM', OPinv=op, tol=1e-7, v0=np.ones(A.shape[0])); o = np.argsort(w2); w2, V = w2[o], V[:, o]
        f = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi
        if f[-1] > fmax: break
        n = int(n * 1.6)
    P.free_memory(True); return f[f < fmax], V[:, f < fmax]


class Block:
    def __init__(s, L, W, H, t, hs, d, wall, h, hz, C, rho):
        s.dim = (L, W, H, t, hs, d, wall); gx = seg([-L / 2, -L / 2 + wall, L / 2 - wall, L / 2], h); gy = seg([0, d, W], h * .8); gz = seg([0, H - t - hs, H - t, H], hz)
        s.g = (gx, gy, gz); s.nid = {}; X = 0; I, J, K, M = [], [], [], []; cache = {}; P, w = np.polynomial.legendre.leggauss(3)
        for i in range(len(gx) - 1):
            for j in range(len(gy) - 1):
                for k in range(len(gz) - 1):
                    if s.empty((i, j, k)): continue
                    ids = []
                    for q in XI:
                        key = (2 * i + 1 + int(q[0]), 2 * j + 1 + int(q[1]), 2 * k + 1 + int(q[2]))
                        if key not in s.nid: s.nid[key] = X; X += 1
                        ids.append(s.nid[key])
                    e = np.array([gx[i + 1] - gx[i], gy[j + 1] - gy[j], gz[k + 1] - gz[k]]); key = tuple(np.round(e, 9))
                    if key not in cache:
                        ke = np.zeros((60, 60)); me = np.zeros((60, 60))
                        for a, A in enumerate(P):
                            for b, B in enumerate(P):
                                for g, G in enumerate(P):
                                    N, D = shape(np.array([A, B, G])); D = D * 2 / e; Bm = np.zeros((6, 60))
                                    for r, c, q in ((0, 0, 0), (1, 1, 1), (2, 2, 2), (3, 1, 2), (3, 2, 1), (4, 0, 2), (4, 2, 0), (5, 0, 1), (5, 1, 0)): Bm[r, c::3] = D[:, q]
                                    W3 = w[a] * w[b] * w[g] * e.prod() / 8; ke += W3 * Bm.T @ C @ Bm; NN = np.kron(N, np.eye(3)); me += W3 * rho * NN.T @ NN
                        cache[key] = (ke, me)
                    dof = (3 * np.array(ids)[:, None] + np.arange(3)).ravel(); I.append(np.repeat(dof, 60)); J.append(np.tile(dof, 60)); K.append(cache[key][0].ravel()); M.append(cache[key][1].ravel())
        ij = (np.concatenate(I), np.concatenate(J)); n = 3 * X
        s.K = sp.csc_matrix((np.concatenate(K), ij), shape=(n, n)); s.M = sp.csc_matrix((np.concatenate(M), ij), shape=(n, n)); s.mass = s.M[0::3, 0::3].sum()

    def empty(s, c):
        L, W, H, t, hs, d, wall = s.dim; m = [(G[i] + G[i + 1]) / 2 for G, i in zip(s.g, c)]
        return abs(m[0]) < L / 2 - wall and m[1] < d and H - t - hs < m[2] < H - t

    def at(s, pts, V):
        """displacement of the modes V at points on or in the wood: (points, 3, modes)"""
        out = np.zeros((len(pts), 3, V.shape[1]))
        for a, p in enumerate(pts):
            c, q = [], []
            for G, v in zip(s.g, p):
                i = min(max(np.searchsorted(G, v) - 1, 0), len(G) - 2); c.append(i); q.append(2 * (v - G[i]) / (G[i + 1] - G[i]) - 1)
            for alt in ((0, 0, 0), (0, 0, -1), (0, 0, 1), (0, -1, 0), (0, 1, 0), (1, 0, 0), (-1, 0, 0)):  # the element beside, on the slot's walls
                cc = [c[k] + alt[k] for k in range(3)]; qq = [q[k] - 2 * alt[k] for k in range(3)]
                if max(abs(x) for x in qq) > 1 + 1e-6 or min(cc) < 0 or any(cc[k] > len(s.g[k]) - 2 for k in range(3)) or s.empty(cc): continue
                N, _ = shape(np.array(qq)); ids = 3 * np.array([s.nid[2 * cc[0] + 1 + int(x[0]), 2 * cc[1] + 1 + int(x[1]), 2 * cc[2] + 1 + int(x[2])] for x in XI])
                for k in range(3): out[a, k] = N @ V[ids + k]
                break
            else: raise ValueError(p)
        return out


# ---- 3. the air outside (exp(+iwt))
class Box:
    """Flat panels on the box without its bottom: it stands on the table (a mirror that gives back the share `refl`)."""
    def __init__(s, L, W, H, t, hs, wall, h=.0085, refl=TABLE):
        s.refl = refl; gx = seg([-L / 2, -L / 2 + wall, L / 2 - wall, L / 2], h); gy = seg([0, W], h); gz = seg([0, H - t - hs, H - t, H], h); l = [[] for _ in range(5)]
        def face(ax, val, sgn, ga, gb, a, b):
            for i in range(len(ga) - 1):
                for j in range(len(gb) - 1):
                    c = np.zeros(3); c[ax] = val; c[a] = (ga[i] + ga[i + 1]) / 2; c[b] = (gb[j] + gb[j + 1]) / 2; N = np.zeros(3); N[ax] = sgn
                    u = np.zeros(3); u[a] = ga[i + 1] - ga[i]; v = np.zeros(3); v[b] = gb[j + 1] - gb[j]
                    for q, x in zip(l, (c, N, u, v, ax == 1 and sgn < 0 and abs(c[0]) < L / 2 - wall and H - t - hs < c[2] < H - t)): q.append(x)
        face(0, -L / 2, -1, gy, gz, 1, 2); face(0, L / 2, 1, gy, gz, 1, 2); face(1, 0, -1, gx, gz, 0, 2); face(1, W, 1, gx, gz, 0, 2); face(2, H, 1, gx, gy, 0, 1)
        if refl < 1: face(2, 0, -1, gx, gy, 0, 1)
        s.c, s.n, s.e1, s.e2, s.mouth = map(np.array, l); s.A = np.linalg.norm(np.cross(s.e1, s.e2), axis=1); s.dim = (L, W, H); s.gx = gx
        s.mx = [x for x in range(len(gx) - 1) if abs((gx[x] + gx[x + 1]) / 2) < L / 2 - wall]
        # points inside, where the pressure must come out as 0 (CHIEF)
        r = np.random.default_rng(1); s.inside = np.c_[(r.random(40) - .5) * L * .9, (.05 + .9 * r.random(40)) * W, (.05 + .9 * r.random(40)) * H]
        F = np.array([1, 1, -1.]); lift = np.array([0, 0, .006 if refl < 1 else 0])  # rubber feet
        s.geo = [s._geo(X, q) for X, q in ((s.c, True), (s.inside, False), (s.c * F - lift, False), (s.inside * F - lift, False))]

    def _geo(s, X, own):
        near = np.argwhere(np.linalg.norm(X[:, None] - s.c[None], axis=2) < 2.5 * np.sqrt(s.A).max())
        def q(n):
            g, w = np.polynomial.legendre.leggauss(n); return [(a / 2, b / 2, u * v / 4) for a, u in zip(g, w) for b, v in zip(g, w)]
        far, nr = [], []; i, j = near.T
        for a, b, w in q(2):
            r = (s.c + a * s.e1 + b * s.e2)[None] - X[:, None]; R = np.linalg.norm(r, axis=2); far.append((R, (r * s.n[None]).sum(2) / R, w))
        for a, b, w in q(8):
            r = s.c[j] + a * s.e1[j] + b * s.e2[j] - X[i]; R = np.linalg.norm(r, axis=1) + 1e-12; nr.append((R, (r * s.n[j]).sum(1) / R, w))
        l, m = np.linalg.norm(s.e1, axis=1), np.linalg.norm(s.e2, axis=1)
        return X, far, (i, j, nr), 2 * (l * np.arcsinh(m / l) + m * np.arcsinh(l / m)) if own else None

    def _mat(s, g, k):
        X, far, (i, j, nr), own = g; S = D = a = b = 0
        for r, dr, w in far: e = np.exp(-1j * k * r) / r * w; S = S + e; D = D - e * (1j * k + 1 / r) * dr
        for r, dr, w in nr: e = np.exp(-1j * k * r) / r * w; a = a + e; b = b - e * (1j * k + 1 / r) * dr
        S[i, j] = a; D[i, j] = b; S = S * s.A / 4 / np.pi; D = D * s.A / 4 / np.pi
        if own is not None: q = np.arange(len(X)); S[q, q] = (own - 1j * k * s.A) / 4 / np.pi; D[q, q] = 0
        return S, D

    def Z(s, f):
        """pressure on the panels per outward velocity of the panels"""
        k = 2 * np.pi * f / C0; m = [s._mat(g, k) for g in s.geo]; n = len(s.c)
        S, D, Sc, Dc = (m[a][b] + s.refl * m[a + 2][b] for a, b in ((0, 0), (0, 1), (1, 0), (1, 1)))
        A = np.r_[.5 * np.eye(n) - D, -Dc * 2]; B = 2j * np.pi * f * RHO0 * np.r_[S, Sc * 2]; AH = A.conj().T
        return np.linalg.solve(AH @ A, AH @ B)

    def far(s, f, N, Z):
        """pressure at 1 m in the directions N, per velocity of the panels"""
        k = 2 * np.pi * f / C0; r = 0
        for F, a in ((np.array([1, 1, 1.]), 1), (np.array([1, 1, -1.]), s.refl)):
            E = np.exp(1j * k * (N @ (s.c * F - np.array([0, s.dim[1] / 2, 0])).T)) * s.A / 4 / np.pi; r = r + a * ((E * 1j * k * (N @ (s.n * F).T)) @ Z + 2j * np.pi * f * RHO0 * E)
        return r


def half_sphere(n=200):
    i = np.arange(n) + .5; z = 1 - i / n; q = np.pi * (1 + 5 ** .5) * i; return np.c_[np.sqrt(1 - z * z) * np.cos(q), np.sqrt(1 - z * z) * np.sin(q), z]


# ---- 2. and 4. the slot, and all together. Unknowns: the wood's modes and the outward displacement of each column of the mouth.
class Whole:
    N = np.r_[FRONT, half_sphere()]

    def __init__(s, size, fmax=12500, mesh=1.0):
        L, W, t, back, cs = SIZES[size]; L *= IN; W *= IN; H = W; t *= 1e-3; d = W - back * 1e-3; wall = WALL * L; hs = SLOT
        s.blk = Block(L, W, H, t, hs, d, wall, L / 18 * mesh, .012 * mesh, stiffness(**MAPLE), RHO); f, V = lowest(s.blk.K, s.blk.M, fmax, 80)
        f, V = f[6:], V[:, 6:]  # the block as a whole rests on its feet
        s.f = f; s.top = s.blk.at(np.array([[x * L, IN_FROM_FRONT, H] for x in SPOT]), V)[:, 2]
        b = s.b = Box(L, W, H, t, hs, wall); s.Z = [b.Z(q) for q in FQ]; ns = len(f); nm = len(b.mx); s.ns, s.nm = ns, nm
        U = np.zeros((len(b.c), ns + nm)); o = ~b.mouth; U[o, :ns] = np.einsum('pkm,pk->pm', s.blk.at(b.c[o], V), b.n[o]); m = np.array(b.mx)
        xm, wm = (b.gx[m] + b.gx[m + 1]) / 2, np.diff(b.gx)[m]
        for q, x in enumerate(xm): U[b.mouth & (abs(b.c[:, 0] - x) < 1e-6), ns + q] = 1
        s.R = np.array([U.T @ (b.A[:, None] * (z @ U)) for z in s.Z]); s.R = (s.R + s.R.transpose(0, 2, 1)) / 2; s.F = np.array([b.far(q, s.N, z) @ U for q, z in zip(FQ, s.Z)])
        # the slot: waves cos cos between hard walls, driven by the movement of its walls and of the mouth
        ls = L - 2 * wall; g = np.polynomial.legendre.leggauss; X, wx = g(14); Y, wy = g(8); X, wx, Y, wy = X * ls / 2, wx * ls / 2, (Y + 1) * d / 2, wy * d / 2
        m, n = (v.ravel() for v in np.meshgrid(np.arange(10), np.arange(30), indexing='ij'))
        c = lambda x, y: np.cos(np.pi * np.outer(x / ls + .5, m)) * np.cos(np.pi * np.outer(y / d, n)); zt, zb = H - t, H - t - hs; zm = (zt + zb) / 2; Q = np.zeros((len(m), ns + nm))
        P = np.array([[x, y, 0] for x in X for y in Y]); w = np.outer(wx, wy).ravel(); Q[:, :ns] += c(P[:, 0], P[:, 1]).T @ (w[:, None] * (s.blk.at(P + [0, 0, zt], V) - s.blk.at(P + [0, 0, zb], V))[:, 2])
        Q[:, :ns] += c(X, np.full(len(X), d)).T @ (wx[:, None] * hs * s.blk.at(np.array([[x, d, zm] for x in X]), V)[:, 1])
        for q in (-1, 1): Q[:, :ns] += c(np.full(len(Y), q * ls / 2), Y).T @ (wy[:, None] * hs * q * s.blk.at(np.array([[q * ls / 2, y, zm] for y in Y]), V)[:, 0])
        gx, gw = g(4)
        for q, (x, wd) in enumerate(zip(xm, wm)): Q[:, ns + q] = c(x + gx * wd / 2, np.zeros(4)).T @ (gw * wd / 2 * hs)
        s.Q = Q; s.lam = ls * d * hs * np.where(m == 0, 1, .5) * np.where(n == 0, 1, .5); s.k2 = ((np.pi * m / ls) ** 2 + (np.pi * n / d) ** 2) * cs ** 2; s.kmod = (2 * np.pi * f) ** 2

    def _lag(s, w, A):
        """A, given at FQ, and its derivative at the complex angular frequency w (cubic through the four nearest)"""
        f = w / 2 / np.pi; i = int(np.clip(np.searchsorted(FQ, f.real) - 2, 0, len(FQ) - 4)); x = FQ[i:i + 4]; v = d = 0
        for j in range(4):
            o = [q for l, q in enumerate(x) if l != j]; den = np.prod([x[j] - q for q in o]); v = v + np.prod([f - q for q in o]) / den * A[i + j]
            d = d + sum(np.prod([f - q for r, q in enumerate(o) if r != e]) for e in range(3)) / den * A[i + j]
        return v, d / 2 / np.pi

    def D(s, w):
        """dynamic stiffness and its derivative"""
        w = complex(w); ns = s.ns; n = ns + s.nm; R, dR = s._lag(w, s.R)
        loss = 1 - .012j * np.sqrt(2000 * np.pi / abs(w))  # friction and heat at the slot's walls
        e = s.k2 - (w / C0) ** 2 * loss; G = RHO0 * w * w / (e * s.lam); dG = 2 * G / w + RHO0 * w * w / (e ** 2 * s.lam) * 2 * w / C0 ** 2 * loss; q = np.r_[np.ones(ns), np.zeros(n - ns)]
        return np.diag(np.r_[s.kmod * (1 + 1j * ETA), np.zeros(s.nm)] - w * w * q) + 1j * w * R - s.Q.T @ (G[:, None] * s.Q), np.diag(-2 * w * q) + 1j * R + 1j * w * dR - s.Q.T @ (dG[:, None] * s.Q)

    def poles(s, fmax=TOP_HZ):
        got = []
        for f0 in np.unique(np.r_[s.f[s.f < fmax * 1.03], np.arange(300, 6000, 150)]):
            w = 2 * np.pi * f0 * (1 + .03j)
            for _ in range(25):
                D, E = s.D(w); ev, X = sl.eig(D, -E); j = np.argmin(abs(ev)); w += ev[j]
                if not 600 < w.real < 2 * np.pi * 12500 or w.imag < 0 or w.imag > w.real: break
                if abs(ev[j]) < 1e-6 * abs(w):
                    if all(abs(w - q[0]) > 1e-4 * abs(w) for q in got): x = X[:, j]; got.append((w, x / np.sqrt(x @ E @ x + 0j)))
                    break
        got = sorted((q for q in got if q[0].real < 2 * np.pi * fmax and q[0].real > 5 * q[0].imag), key=lambda q: q[0].real)
        s.w = np.array([q[0] for q in got]); s.x = np.array([q[1] for q in got]).T; s.psi = s.top @ s.x[:s.ns]
        s.P = np.array([s._lag(complex(w.real), s.F)[0] @ x * 1j * w for w, x in zip(s.w, s.x.T)])
        return s

    def direct(s, f, spot=0):
        """pressure at 1 m in front per newton at a place, without the poles"""
        w = 2 * np.pi * f; return (s._lag(complex(w), s.F)[0][0] * 1j * w) @ np.linalg.solve(s.D(w)[0], np.r_[s.top[spot], np.zeros(s.nm)])

    def summed(s, f, spot=0):
        w = 2 * np.pi * f; r = s.psi[spot] * s.P[:, 0]; return (r / (w - s.w)).sum() - (np.conj(r) / (w + np.conj(s.w))).sum()


if __name__ == '__main__' and sys.argv[1:] == ['check']:
    b = Box(.2064, .0635, .0635, .0127, .012, .0093, refl=1.0); a = np.array([.05, .03, .02]); print('sound of a point source inside the box, from the box alone (error on the box):')
    for f in (300, 1000, 3000, 6000):
        k = 2 * np.pi * f / C0; p = dp = 0
        for q in (a, a * [1, 1, -1]): r = b.c - q; R = np.linalg.norm(r, axis=1); e = np.exp(-1j * k * R) / R; p = p + e; dp = dp - e * (1j * k + 1 / R) * (r * b.n).sum(1) / R
        print(f'  {f} Hz: {np.linalg.norm(b.Z(f) @ (dp / (-2j * np.pi * f * RHO0)) - p) / np.linalg.norm(p) * 100:.1f} %')
    # a thin bar without a slot against the formula for a thin bar
    C = stiffness(**MAPLE); bar = Block(.3, .02, .01, .005, 0, .01, .1, .015, .005, C, RHO); f, _ = lowest(bar.K, bar.M, 700, 12); print('bar 300 x 20 x 10 mm, first bending mode:', round(f[6]), 'Hz; formula', round(1.028 * .01 / .09 * np.sqrt(MAPLE['EL'] / RHO)))
    for m in (1.0, .7): i = Whole('Medium', 6000, m).poles(5000); print(f'Medium, mesh {m}: {i.blk.mass * 1e3:.0f} g, poles', [(round(w.real / 2 / np.pi), round(w.imag)) for w in i.w[:4]])
    print('sum of the poles against the direct solution (dB):', [round(20 * np.log10(abs(i.summed(f) / i.direct(f))), 1) for f in (900, 1100, 1200, 1500, 2000, 3000, 4000)])

if __name__ == '__main__' and sys.argv[1] == 'one':  # one size, for running the sizes side by side
    import pickle
    s = Whole(sys.argv[2]).poles(); s.b = s.Z = s.R = s.blk.K = s.blk.M = None; pickle.dump(s, open(sys.argv[3], 'wb'))

if __name__ == '__main__' and sys.argv[1:] == ['write']:
    import os, pickle, subprocess, tempfile
    tmp = tempfile.mkdtemp(); env = dict(os.environ, OPENBLAS_NUM_THREADS='1', MKL_NUM_THREADS='1'); todo = list(SIZES); run = []
    while todo or run:
        while todo and len(run) < (os.cpu_count() or 1): n = todo.pop(); run.append(subprocess.Popen([sys.executable, __file__, 'one', n, f'{tmp}/{n}'], env=env))
        assert run.pop(0).wait() == 0
    with open('src/woodblock_table.rs', 'w') as fo:
        fo.write('// Generated by analysis/wb_modes.py. Do not edit.\n\n')
        fo.write('/// A damped vibration of the block with its air. f: Hz; g: loss (1/s, amplitude); p: sound at 1 m; w: share in the motion at the places SPOT.\n'
                 '/// p and w are complex (re, im): the displacement at a for a force at b is the sum of w(a) w(b) / (W - Wk), Wk = 2 pi f + i g, and the mirrored terms.\n')
        fo.write(f'pub struct Pole {{ pub f: f32, pub g: f32, pub p: (f32, f32), pub w: [(f32, f32); {len(SPOT)}] }}\n/// places along the top: share of the length from its middle\npub const SPOT: [f64; {len(SPOT)}] = {SPOT};\n')
        for i, n in enumerate(SIZES):
            s = pickle.load(open(f'{tmp}/{n}', 'rb')); loud = np.sqrt((abs(s.P[:, 1:]) ** 2).mean(1))
            # phase as in front, size as the mean of the front and of all directions
            p = s.P[:, 0] / abs(s.P[:, 0]) * np.sqrt((abs(s.P[:, 0]) ** 2 + loud ** 2) / 2)
            stroke = abs(s.psi).max(0); keep = (stroke * abs(p) > 3e-4 * (stroke * abs(p)).max())
            L, W, t, back, cs = SIZES[n]; fo.write(f'/// {n}: {L} x {W} x {W} inch, {s.blk.mass * 1e3:.0f} g\npub static S{i}: [Pole; {keep.sum()}] = [\n')
            for k in np.where(keep)[0]:
                c = lambda z: f'({z.real:.4e}, {z.imag:.4e})'
                fo.write(f'    Pole {{ f: {s.w[k].real / 2 / np.pi:.2f}, g: {s.w[k].imag:.2f}, p: {c(p[k])}, w: [' + ', '.join(c(z) for z in s.psi[:, k]) + '] },\n')
            fo.write('];\n'); print(n, f'{s.blk.mass * 1e3:.0f} g', keep.sum(), 'of', len(keep), [(round(w.real / 2 / np.pi), round(w.imag)) for w in s.w[:3]])
