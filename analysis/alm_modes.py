"""Almglocken: a bell of bent sheet steel, open below, in the air. Writes src/almglocken_table.rs.

  python3 analysis/alm_modes.py check   the parts against known answers
  python3 analysis/alm_modes.py write   -> src/almglocken_table.rs (some minutes; needs numpy, scipy)

1. The bell: flat shell elements on a quarter of it; the vibrations are even or odd about its two middle planes (four classes).
2. The air inside and outside at once: the sheet carries a jump of pressure that ends at the free edge (boundary elements, one layer).
   Nothing is assumed about the air in the bell: its resonance and what leaves by the mouth are part of the answer.
3. Both together have damped, complex vibrations (poles), as in wb_modes.py: the displacement at x for a force at y is the sum of
   psi(x) psi(y) / (w - wk) and the mirrored terms.
"""
import sys
import numpy as np, scipy.sparse as sp
from scipy.sparse.linalg import eigsh

C0, RHO0 = 343.0, 1.204
E, NU, RHO = 205e9, 0.29, 7850.0   # mild steel

# Shapes (shares of the width at the mouth): H height, d depth at the mouth, ex roundness of the section (2 = ellipse), belly / top width at
# the widest place zb and at the top, dbelly / dtop depth. H, belly and top from the owner's photograph; the depth is not visible (guess).
SHAPES = [dict(H=1.15, d=.62, ex=3.3, belly=1.12, top=.92, zb=.62, zd=.4, dbelly=.64, dtop=.42, dome=.03),
          dict(H=1.06, d=.70, ex=3.6, belly=1.10, top=.93, zb=.60, zd=.4, dbelly=.71, dtop=.45, dome=.03),
          dict(H=1.17, d=.56, ex=3.0, belly=1.13, top=.90, zb=.64, zd=.4, dbelly=.60, dtop=.38, dome=.03)]
# (width at the mouth in m, shape, sheet in mm). The widths and the pitches that go with them: Kolberg's list; the sheet follows from both.
BELLS = [(.200, 1, 2.40), (.180, 2, 2.18), (.160, 0, 2.32), (.150, 1, 2.13), (.140, 0, 2.00), (.130, 2, 1.86),
         (.120, 1, 1.78), (.110, 0, 1.63), (.100, 2, 1.44), (.090, 1, 1.43), (.080, 0, 1.50), (.070, 2, 1.52)]
MESH = .05                 # length of an element, share of the width
STRIKE = .13               # height above the mouth where the clapper strikes (share of H)
# frequency x width (Hz m) at which the air is worked out: close enough for the resonances of the air in the bell (Q about 15)
FW = np.r_[np.geomspace(20, 40, 6)[:-1], np.geomspace(40, 480, 72), np.arange(515, 1780, 40)]


# ---- the shape: a quarter of the bell (x >= 0 half the width, y >= 0 half the depth), the mouth at z = 0
def quarter(W, S, h):
    """W: width at the mouth (m); S: shape, shares of W. Returns nodes, quads (counter-clockwise from outside), masks"""
    H = S['H'] * W; n1 = max(3, round(S['d'] * W / 2 / h)); n2 = max(4, round(W / 2 / h)); nz = round(H / h)
    ex = S['ex']
    def ring(a, b):
        # superellipse; n1 elements up the narrow side, n2 along the broad face
        t = np.linspace(0, np.pi / 2, 4001); r = (np.cos(t) ** ex + np.sin(t) ** ex) ** (-1 / ex); x, y = a * r * np.cos(t), b * r * np.sin(t)
        s = np.r_[0, np.cumsum(np.hypot(np.diff(x), np.diff(y)))]; c = np.argmin(abs(x / a - y / b)); u = np.r_[np.linspace(0, s[c], n1 + 1), np.linspace(s[c], s[-1], n2 + 1)[1:]]
        return np.c_[np.interp(u, s, x), np.interp(u, s, y)]
    from scipy.interpolate import PchipInterpolator as P
    wz = P([0, S['zb'], 1], [1, S['belly'], S['top']]); dz = P([0, S['zd'], 1], [S['d'], S['dbelly'], S['dtop']])
    X = []; m = n1 + n2 + 1
    for i in range(nz + 1):
        u = i / nz; X.append(np.c_[ring(wz(u) * W / 2, dz(u) * W / 2), np.full(m, u * H)])
    X = np.concatenate(X); Q = [(i * m + j, i * m + j + 1, (i + 1) * m + j + 1, (i + 1) * m + j) for i in range(nz) for j in range(m - 1)]
    # the roof, slightly domed: its grid runs from the last ring inwards
    top = X[-m:]; a, b = wz(1.0) * W / 2, dz(1.0) * W / 2; idx = np.zeros((n1 + 1, n2 + 1), int); R = []
    side, front = top[:n1 + 1], top[n1:][::-1]   # side: y from 0 to the corner at x = a; front: x from 0 to the corner
    for i in range(n1 + 1):
        for j in range(n2 + 1):
            if j == n2: idx[i, j] = nz * m + i; continue
            if i == n1: idx[i, j] = nz * m + n1 + (n2 - j); continue
            v, w = i / n1, j / n2
            p = (1 - v) * np.array([front[j, 0] * side[0, 0] / side[-1, 0], 0]) + v * front[j, :2]
            q = (1 - w) * np.array([0, side[i, 1] * front[0, 1] / front[-1, 1]]) + w * side[i, :2]
            c = (1 - v) * w * np.array([side[0, 0], 0]) + v * (1 - w) * np.array([0, front[0, 1]]) + v * w * side[-1, :2]
            xy = p + q - c; k = 1 - max(0, 1 - (xy[0] / a) ** 2) * max(0, 1 - (xy[1] / b) ** 2)
            idx[i, j] = len(X) + len(R); R.append([*xy, H + S['dome'] * W * (1 - k)])
    X = np.r_[X, np.array(R)]; Q += [(idx[i, j], idx[i, j + 1], idx[i + 1, j + 1], idx[i + 1, j]) for i in range(n1) for j in range(n2)]
    return X, np.array(Q), dict(rim=np.arange(m), m=m, nz=nz, n1=n1, n2=n2)


# ---- shell elements: flat quads, membrane with incompatible modes (Taylor), plate with assumed shear (MITC4), weak drilling spring
G2 = [(a, b) for a in (-3 ** -.5, 3 ** -.5) for b in (-3 ** -.5, 3 ** -.5)]
SG = np.array([[-1, -1], [1, -1], [1, 1], [-1, 1]], float)


def frames(X, Q):
    p = X[Q]; d1, d2 = p[:, 2] - p[:, 0], p[:, 3] - p[:, 1]; n = np.cross(d1, d2); n /= np.linalg.norm(n, axis=1)[:, None]
    e1 = (p[:, 1] + p[:, 2] - p[:, 0] - p[:, 3]); e1 -= (e1 * n).sum(1)[:, None] * n; e1 /= np.linalg.norm(e1, axis=1)[:, None]
    return np.stack([e1, np.cross(n, e1), n], 1)  # rows


def shell(X, Q, h):
    ne = len(Q); T = frames(X, Q); p = X[Q]; c = p.mean(1); L = np.einsum('eij,enj->eni', T, p - c[:, None]); x = L[..., :2]
    Cm = E * h / (1 - NU ** 2) * np.array([[1, NU, 0], [NU, 1, 0], [0, 0, (1 - NU) / 2]]); Cb = Cm * h * h / 12; Gs = 5 / 6 * E / 2 / (1 + NU) * h
    def dN(r, s): return np.stack([SG[:, 0] * (1 + SG[:, 1] * s) / 4, SG[:, 1] * (1 + SG[:, 0] * r) / 4])
    def N(r, s): return (1 + SG[:, 0] * r) * (1 + SG[:, 1] * s) / 4
    J0 = np.einsum('an,eni->eai', dN(0, 0), x); d0 = np.linalg.det(J0); I0 = np.linalg.inv(J0)
    K = np.zeros((ne, 24, 24)); M = np.zeros((ne, 24, 24)); Kai = np.zeros((ne, 24, 4)); Kii = np.zeros((ne, 4, 4)); ix = lambda k: np.arange(4) * 6 + k
    # assumed shear at the middles of the edges
    def shear_at(r, s, a):  # covariant strain along a: w,a + beta . x,a ; beta_x = ry, beta_y = -rx
        D, Nn = dN(r, s), N(r, s); g = np.einsum('n,eni->ei', D[a], x); B = np.zeros((ne, 24)); B[:, ix(2)] = D[a]; B[:, ix(4)] = Nn * g[:, :1]; B[:, ix(3)] = -Nn * g[:, 1:]; return B
    A, C, B_, D_ = shear_at(0, 1, 0), shear_at(0, -1, 0), shear_at(1, 0, 1), shear_at(-1, 0, 1)
    for r, s in G2:
        D = dN(r, s); Nn = N(r, s); J = np.einsum('an,eni->eai', D, x); dt = np.linalg.det(J); Ji = np.linalg.inv(J); g = np.einsum('eia,an->ein', Ji, D)
        Bm = np.zeros((ne, 3, 24)); Bm[:, 0, ix(0)] = g[:, 0]; Bm[:, 1, ix(1)] = g[:, 1]; Bm[:, 2, ix(0)] = g[:, 1]; Bm[:, 2, ix(1)] = g[:, 0]
        Bb = np.zeros((ne, 3, 24)); Bb[:, 0, ix(4)] = g[:, 0]; Bb[:, 1, ix(3)] = -g[:, 1]; Bb[:, 2, ix(4)] = g[:, 1]; Bb[:, 2, ix(3)] = -g[:, 0]
        K += np.einsum('e,eki,kl,elj->eij', dt, Bm, Cm, Bm) + np.einsum('e,eki,kl,elj->eij', dt, Bb, Cb, Bb)
        q = np.einsum('eia,a->ei', I0 * (d0 / dt)[:, None, None], np.array([-2 * r, 0])), np.einsum('eia,a->ei', I0 * (d0 / dt)[:, None, None], np.array([0, -2 * s]))
        Bi = np.zeros((ne, 3, 4))
        for k in (0, 1): Bi[:, 0, 2 * k] = q[k][:, 0]; Bi[:, 1, 2 * k + 1] = q[k][:, 1]; Bi[:, 2, 2 * k] = q[k][:, 1]; Bi[:, 2, 2 * k + 1] = q[k][:, 0]
        Kai += np.einsum('e,eki,kl,elj->eij', dt, Bm, Cm, Bi); Kii += np.einsum('e,eki,kl,elj->eij', dt, Bi, Cm, Bi)
        ga = np.stack([(1 + s) / 2 * A + (1 - s) / 2 * C, (1 + r) / 2 * B_ + (1 - r) / 2 * D_], 1); Bs = np.einsum('eia,eaj->eij', Ji, ga); K += np.einsum('e,eki,ekj->eij', dt * Gs, Bs, Bs)
        # drilling: the node's spin about the normal follows the sheet's own
        Bz = np.zeros((ne, 24)); Bz[:, ix(0)] = -g[:, 1] / 2; Bz[:, ix(1)] = g[:, 0] / 2; Bz[:, ix(5)] = -Nn; K += np.einsum('e,ei,ej->eij', dt * E * h * 1e-3, Bz, Bz)
        for k, rho in enumerate([RHO * h] * 3 + [RHO * h ** 3 / 12] * 3): M[np.ix_(range(ne), ix(k), ix(k))] += np.einsum('e,i,j->eij', dt * rho, Nn, Nn)
    K -= np.einsum('eij,ejk->eik', Kai, np.linalg.solve(Kii, Kai.transpose(0, 2, 1)))
    TT = np.zeros((ne, 24, 24))
    for k in range(8): TT[:, 3 * k:3 * k + 3, 3 * k:3 * k + 3] = T
    K = np.einsum('eki,ekl,elj->eij', TT, K, TT); M = np.einsum('eki,ekl,elj->eij', TT, M, TT)
    dof = (6 * Q[:, :, None] + np.arange(6)).reshape(ne, 24); i, j = np.repeat(dof, 24, 1).ravel(), np.tile(dof, (1, 24)).ravel(); n = 6 * len(X)
    return sp.csc_matrix((K.ravel(), (i, j)), (n, n)), sp.csc_matrix((M.ravel(), (i, j)), (n, n))


def modes(X, K, M, sx, sy, fmax, n=40):
    """modes of the whole bell that are even (+1) or odd (-1) about x = 0 and y = 0, unit modal mass of the whole bell"""
    tol = 1e-9; fix = np.zeros(K.shape[0], bool)
    for ax, s in ((0, sx), (1, sy)):
        on = np.where(abs(X[:, ax]) < tol)[0]; o = [k for k in range(3) if k != ax]
        f = [ax, 3 + o[0], 3 + o[1]] if s > 0 else [o[0], o[1], 3 + ax]
        for k in f: fix[6 * on + k] = True
    fr = np.where(~fix)[0]; k, m = K[fr][:, fr] * 4, M[fr][:, fr] * 4; sh = -(2 * np.pi * 100) ** 2
    while True:
        n = min(n, len(fr) - 2); w2, V = eigsh(k, n, m, sigma=sh, v0=np.ones(len(fr))); o = np.argsort(w2); w2, V = w2[o], V[:, o]; f = np.sqrt(np.maximum(w2, 0)) / 2 / np.pi
        if f[-1] > fmax: break
        n = int(n * 1.5)
    use = (f < fmax) & (f > 20); U = np.zeros((K.shape[0], use.sum())); U[fr] = V[:, use]; return f[use], U


# ---- the air on both sides of the sheet: dipoles on it (exp(+iwt)); v = unknown jump of pressure, zero at the free edge
class Air:
    """The quarter and its three mirror images; each image's share is kept apart, so that all four classes come from one calculation."""
    def __init__(s, X, Q, rim):
        s.X, s.Q, s.n, s.rim = X, Q, len(X), rim; s.im = [(1, 1), (1, -1), (-1, 1), (-1, -1)]
        s.o = s.pts(G2_W); x, w, N, n, cu = s.o; ne = len(Q); s.xp = x.reshape(-1, 3); row = np.repeat(np.arange(4 * ne), 4); col = np.repeat(Q, 4, 0).ravel()
        op = lambda v: sp.csr_matrix(((w[..., None] * v).ravel(), (row, col)), (4 * ne, s.n))
        s.On = [op(N * n[..., k, None]) for k in range(3)]; s.Oc = [op(cu[..., k]) for k in range(3)]
        # pairs of elements close to each other: 1/R by finer rules, once for all frequencies; the rest of the wave is smooth
        fine = s.pts(gauss(6)); c = X[Q].mean(1); size = np.linalg.norm(X[Q][:, 2] - X[Q][:, 0], axis=1).max(); own = [s.pts(duffy(r0, t0)) for r0, t0, _ in G2_W]; s.N = np.zeros((4, 2, s.n, s.n)); s.mask = []
        for t, (a, b) in enumerate(s.im):
            F = np.array([a, b, 1.]); I, J = np.argwhere(np.linalg.norm(c[:, None] - c[None] * F, axis=2) < 2.2 * size).T; m = np.zeros((ne, ne), bool); m[I, J] = True; s.mask.append(np.repeat(np.repeat(m, 4, 0), 4, 1))
            for p in range(4):
                for sel, rule in ((I != J, fine), (I == J, own[p])) if a == b == 1 else ((I >= 0, fine),):
                    i, j = I[sel], J[sel]; xi, wi, Ni, ni, ci = (v[j] for v in rule); g = 1 / 4 / np.pi / np.linalg.norm(x[i, None, p] - xi * F, axis=2) * w[i, p, None] * wi
                    rc = (np.repeat(Q[i], 4, 1).ravel(), np.tile(Q[j], (1, 4)).ravel())
                    np.add.at(s.N[t, 0], rc, np.einsum('eq,ea,eqb->eab', g * np.einsum('ek,eqk->eq', n[i, p], ni * F), N[i, p], Ni).ravel())
                    np.add.at(s.N[t, 1], rc, np.einsum('eq,eak,eqbk->eab', g, cu[i, p], ci * F * a * b).ravel())
        s.R = [np.linalg.norm(s.xp[:, None] - s.xp[None] * [a, b, 1], axis=2).astype(np.float32) for a, b in s.im]

    def pts(s, rule):
        """points, weights x area, shape functions, normals, surface curls of the shape functions: (elements, points, ...)"""
        P = s.X[s.Q]; o = []
        for r, t, w in rule:
            Nn = (1 + SG[:, 0] * r) * (1 + SG[:, 1] * t) / 4; dr = SG[:, 0] * (1 + SG[:, 1] * t) / 4; ds = SG[:, 1] * (1 + SG[:, 0] * r) / 4
            a, b = np.einsum('n,eni->ei', dr, P), np.einsum('n,eni->ei', ds, P); n = np.cross(a, b); A = np.linalg.norm(n, axis=1)
            o.append((np.einsum('n,eni->ei', Nn, P), A * w, np.tile(Nn, (len(P), 1)), n / A[:, None], (dr[None, :, None] * b[:, None] - ds[None, :, None] * a[:, None]) / A[:, None, None]))
        return [np.stack(v, 1) for v in zip(*o)]

    def B(s, k):
        """k2 n.n' G - curl.curl' G per image; a mirrored element has the mirrored normal, and its curl turns with the mirror's sign"""
        o = []
        for (a, b), N, R, near in zip(s.im, s.N, s.R, s.mask):
            # single precision is enough here: what is close by was done apart
            q = np.where(R < 1e-6, 1, R); g = np.empty(R.shape, np.complex64); half = np.sin(.5 * k * q); g.imag = -np.sin(k * q) / q; g.real = np.where(near, -2 * half * half, np.cos(k * q)) / q
            g[R < 1e-6] = -1j * k; g /= 4 * np.pi; r = k * k * N[0] - N[1] + 0j
            for d, m in enumerate((a, b, 1)): r += k * k * m * (s.On[d].T @ (s.On[d].T @ g.T).T) - m * a * b * (s.Oc[d].T @ (s.Oc[d].T @ g.T).T)
            o.append((r + r.T) / 2)
        return o

    def signs(s, sx, sy): return [(sx if a < 0 else 1) * (sy if b < 0 else 1) for a, b in s.im]

    def load(s, U):
        """(nodes, modes): the normal displacement against the shape functions"""
        x, w, N, n, _ = s.o; u = U.reshape(len(s.X), 6, -1)[:, :3][s.Q]  # e, node, 3, modes
        v = np.einsum('ep,epa,epb,epk,ebkm->eam', w, N, N, n, u); r = np.zeros((s.n, U.shape[1])); np.add.at(r, s.Q, v); return r

    def solve(s, f, U, sx, sy, B=None):
        """jump of pressure per unit displacement of each vibration U of the class (sx, sy)"""
        k = 2 * np.pi * f / C0; w = 2 * np.pi * f; mu = np.zeros((s.n, U.shape[1]), complex); B = B or s.B(k); on = lambda ax: np.where(abs(s.X[:, ax]) < 1e-9)[0]
        F = np.setdiff1d(np.arange(s.n), np.concatenate([s.rim, on(0) if sx < 0 else [], on(1) if sy < 0 else []]).astype(int))
        mu[F] = np.linalg.solve(sum(g * b for g, b in zip(s.signs(sx, sy), B))[np.ix_(F, F)], RHO0 * w * w * s.load(U)[F]); return mu

    def far(s, f, mu, D, sx, sy):
        """pressure at 1 m in the directions D (far field)"""
        k = 2 * np.pi * f / C0; x, w, N, n, _ = s.o; m = mu[s.Q]; r = 0
        for (a, b), sg in zip(s.im, s.signs(sx, sy)):
            F = np.array([a, b, 1.]); ph = np.exp(1j * k * np.einsum('dk,epk->dep', D, x * F)); r = r + sg * np.einsum('dep,dk,epk,ep,epa,eam->dm', ph, D, n * F, w, N, m, optimize=True)
        return r * 1j * k / 4 / np.pi


def gauss(n):
    g, w = np.polynomial.legendre.leggauss(n); return [(a, b, u * v) for a, u in zip(g, w) for b, v in zip(g, w)]
G2_W = gauss(2)


def duffy(r0, t0, n=4):
    g, w = np.polynomial.legendre.leggauss(n); g, w = (g + 1) / 2, w / 2; o = []
    for a, b in zip(SG, np.roll(SG, -1, 0)):
        A, B = a - [r0, t0], b - [r0, t0]; J = abs(A[0] * B[1] - A[1] * B[0])
        for u, wu in zip(g, w):
            for v, wv in zip(g, w): q = u * ((1 - v) * A + v * B); o.append((r0 + q[0], t0 + q[1], wu * wv * u * J))
    return o


def sphere(n=150):
    i = np.arange(n) + .5; z = 1 - 2 * i / n; q = np.pi * (1 + 5 ** .5) * i; return np.c_[np.sqrt(1 - z * z) * np.cos(q), np.sqrt(1 - z * z) * np.sin(q), z]
OBLIQUE = np.array([[np.sin(.6), np.cos(.6), .1]]); OBLIQUE /= np.linalg.norm(OBLIQUE)


def spots(X, I, S, W):
    """nodes and outward directions where the clapper can strike: four along the broad face (from its middle), two on the narrow side"""
    row = round(STRIKE * I['nz']) * I['m']; m, n1, n2 = I['m'], I['n1'], I['n2']; r = np.arange(row, row + m)
    f = r[n1:][::-1]; e = r[:n1 + 1]; pick = lambda l, ax, u: l[np.argmin(abs(X[l, ax] / X[l, ax].max() - u))]
    return [(pick(f, 0, u), 1) for u in (0, .25, .5, .75)] + [(pick(e, 1, u), 0) for u in (0, .5)]


class Curve:
    """Matrices given at real frequencies x, carried on to complex ones close by: through nine neighbours a common ratio of two polynomials of the
    fourth degree (barycentric, weights by least squares), so that a resonance of the air in the bell is met where it really lies."""
    def __init__(s, x, A): s.x, s.A, s.got = x, A, {}

    def _near(s, f):
        i = int(np.clip(np.searchsorted(s.x, f) - 4, 0, len(s.x) - 9))
        if i not in s.got:
            x, F = s.x[i:i + 9], s.A[i:i + 9].reshape(9, -1); u, o = [0, 2, 4, 6, 8], [1, 3, 5, 7]; F = F / (abs(F).max(0) ** .5 + 1e-30)
            L = np.concatenate([np.stack([(F[j] - F[k]) / (x[j] - x[k]) for k in u], 1) for j in o]); s.got[i] = (x[u], s.A[i:i + 9][u], np.linalg.svd(L.conj().T @ L)[2][-1].conj())
        return s.got[i]

    def __call__(s, z):
        x, F, w = s._near(z.real); d = z - x
        if abs(d).min() < 1e-9: return F[np.argmin(abs(d))]
        c = w / d; return np.tensordot(c, F, 1) / c.sum()

    def slope(s, z): e = 1e-4 * abs(z); return (s(z + e) - s(z - e)) / 2 / e


CLASSES = [(1, 1), (1, -1), (-1, 1), (-1, -1)]


def air(shape, bells, which, mesh=MESH, top=1700, FW=FW):
    """the vibrations of bells of one shape without air, and the air's answer to them at the frequencies `which` of FW. All at width 1: frequencies are f W"""
    S = SHAPES[shape]; X, Q, I = quarter(1.0, S, mesh); A = Air(X, Q, I['rim']); D = np.r_[OBLIQUE, sphere()]; V, G, P = [], [], []
    KM = [shell(X, Q, h * 1e-3 / W) for W, h in bells]
    for sx, sy in CLASSES: V.append([modes(X, K, M, sx, sy, top * 1.12, 40) for K, M in KM])
    U = [np.concatenate([u for _, u in v], 1) for v in V]; L = [A.load(u) for u in U]
    for i in which:
        q = FW[i]; B = A.B(2 * np.pi * q / C0); w2 = (2 * np.pi * q) ** 2; g, p = [], []
        for (sx, sy), v, u, l in zip(CLASSES, V, U, L):
            cut = np.cumsum([0] + [len(f) for f, _ in v]); mu = A.solve(q, u, sx, sy, B); f = A.far(q, mu, D, sx, sy) / w2
            g.append([4 * l[:, a:b].T @ mu[:, a:b] / w2 for a, b in zip(cut, cut[1:])]); p.append([f[:, a:b] for a, b in zip(cut, cut[1:])])
        G.append(g); P.append(p)
    return V, X, I, G, P


SPLIT = 450  # Hz times the width in m: up to here the air's answer is known closely enough to be carried on to complex frequencies


def poles(shape, c, bells, V, X, I, G, P, top=1700, FW=FW):
    """all poles of the class number c: per bell a list of (w, psi at the spots, sound at 1 m obliquely, rms over all directions)

    Below SPLIT the poles are sought in the complex plane, those of the air in the bell too. Above it the loss is small against the frequency and the
    air's own resonances are broad: every vibration of the sheet gives one pole, with the air's answer taken at the real frequency. Between two
    calculated frequencies that answer is a mean of both, which can only take energy from the bell, never give it."""
    (sx, sy), V, G, P = CLASSES[c], V[c], [g[c] for g in G], [p[c] for p in P]
    from scipy.linalg import eig
    S = SHAPES[shape]; out = []; tau = 2 * np.pi
    for n, ((W, h), (f, u)) in enumerate(zip(bells, V)):
        g = np.array([x[n] for x in G]); p = np.array([x[n] for x in P]); Y = Curve(FW, g); Pf = Curve(FW, p); at = np.array([u[6 * i + ax] for i, ax in spots(X, I, S, W)]); got = []; seen = []; one = np.eye(len(f)); K = np.diag((tau * f) ** 2)
        # to the real width: lengths x W, so times x W, masses x W3; the sound at 1 m per unit force x 1 / W2 in all, as the motion
        add = lambda w, x, s: got.append((w / W, at @ x / W, s[0] / W, np.sqrt((abs(s[1:]) ** 2).mean()) / W, sx, sy))
        for f0, d in [(q, .003) for q in f[f < SPLIT * 1.2]] + [(q, .03) for q in np.geomspace(24, SPLIT, 50)]:
            w = tau * f0 * (1 + d * 1j)
            for _ in range(25):
                z = w / tau; y, dy = Y(z), Y.slope(z) / tau; N = K - w * w * (one - y); E_ = -2 * w * (one - y) + w * w * dy
                ev, x = eig(N, -E_); j = np.argmin(abs(ev)); w += ev[j]
                if not tau * FW[0] < w.real < tau * SPLIT or w.imag < -1e-6 * w.real or w.imag > .5 * w.real: break
                if abs(ev[j]) < 1e-7 * abs(w):
                    if all(abs(w - q) > 1e-5 * abs(w) for q in seen):
                        seen.append(w); x = x[:, j]; x = x / np.sqrt(x @ E_ @ x + 0j); add(w, x, Pf(w.real / tau) @ x * w * w)
                    break
        for m in np.where((f > SPLIT * .9) & (f < top))[0]:
            q = f[m]
            for _ in range(4):
                i = np.clip(np.searchsorted(FW, q) - 1, 0, len(FW) - 2); t = np.clip((q - FW[i]) / (FW[i + 1] - FW[i]), 0, 1); M_ = one - ((1 - t) * g[i] + t * g[i + 1])
                ev, x = eig(K, M_); j = np.argmax(abs(x[m]) / np.linalg.norm(x, axis=0)); w = np.sqrt(ev[j]); q = w.real / tau
            if q < SPLIT: continue
            x = x[:, j]; x = x / np.sqrt(x @ (-2 * w * M_) @ x + 0j); add(w, x, ((1 - t) * p[i] + t * p[i + 1]) @ x * w * w)
        out.append(sorted(got, key=lambda q: q[0].real))
    return out


def balance(r):
    """energy radiated into all directions over energy lost to the air, for every pole with a noticeable loss"""
    return np.array([(w.real / 2 / np.pi, w.imag, 4 * np.pi * loud ** 2 / (RHO0 * C0 * w.real) / w.imag) for n, o in enumerate(r) for b in o for w, _, _, loud, _, _ in b if w.imag > .05])


def table(jobs, r, name='src/almglocken_table.rs'):
    c = lambda z: f'({z.real:.3e}, {z.imag:.3e})'
    with open(name, 'w') as fo:
        fo.write('// Generated by analysis/alm_modes.py. Do not edit.\n\n'
                 '/// A damped vibration of a bell with its air. f: Hz; g: loss to the air (1/s, amplitude); p: sound at 1 m; w: share in the outward motion at the\n'
                 '/// places where the clapper strikes: the broad face at 0, 1/4, 1/2, 3/4 of its half width, the narrow side at 0 and 1/2 of its half depth.\n'
                 '/// odd: turns its sign on the other half of the width, of the depth. The displacement at a for a force at b is the sum of\n'
                 '/// w(a) w(b) / (W - Wk), Wk = 2 pi f + i g, and the mirrored terms.\n'
                 'pub struct Pole { pub f: f32, pub g: f32, pub p: (f32, f32), pub w: [(f32, f32); 6], pub odd: (bool, bool) }\n'
                 '/// width: at the mouth (m); height (m); mass (kg); room: from the middle to the sheet where the clapper strikes, towards the narrow side and the broad face (m); rest: how much more the sheet\n'
                 '/// gives way there than the vibrations of the table say (m/N)\n'
                 'pub struct Bell { pub width: f64, pub height: f64, pub mass: f64, pub room: [f64; 2], pub rest: f64, pub poles: &\'static [Pole] }\n\n')
        rows = []
        for n, (W, k, h) in enumerate(BELLS):
            i = sum(b[1] == k for b in BELLS[:n]); q = sorted((q for j, o in zip(jobs, r) if j[0] == k for q in o[i]), key=lambda q: q[0].real)
            S = SHAPES[k]; X, Q, I = quarter(W, S, MESH * W); K, M = shell(X, Q, h * 1e-3); mass = 4 * M[0::6, 0::6].sum(); at = spots(X, I, S, W)
            area = mass / RHO / (h * 1e-3); top = max(q[-1][0].real, 1) / 2 / np.pi
            # modes per Hz of a plate, beyond the table: each gives 1 / (mass w2)
            rest = np.sqrt(3) * area / (h * 1e-3 * 5400) / (mass * 4 * np.pi ** 2 * top)
            fo.write(f'/// {W * 100:.1f} cm, sheet {h} mm, shape {k}\nstatic P{n}: [Pole; {len(q)}] = [\n')
            for w, psi, obl, loud, sx, sy in q:
                p = obl / abs(obl) * np.sqrt((abs(obl) ** 2 + loud ** 2) / 2)  # phase as heard obliquely, size the mean of there and of all directions
                fo.write(f'    Pole {{ f: {w.real / 2 / np.pi:.2f}, g: {max(w.imag, 0):.3f}, p: {c(p)}, w: [' + ', '.join(c(z) for z in psi) + f'], odd: ({str(sx < 0).lower()}, {str(sy < 0).lower()}) }},\n')
            fo.write('];\n'); rows.append(f'    Bell {{ width: {W}, height: {S["H"] * W:.4f}, mass: {mass:.3f}, room: [{X[at[4][0], 0] - h * 5e-4:.4f}, {X[at[0][0], 1] - h * 5e-4:.4f}], rest: {rest:.2e}, poles: &P{n} }},\n')
            print(f'{W * 100:.0f} cm {mass:.2f} kg, {len(q)} poles:', ' '.join(f'{x[0].real / 2 / np.pi:.0f}/{x[0].imag * 8.686:.0f}' for x in q[:9]))
        fo.write(f'/// from the largest to the smallest\npub static BELLS: [Bell; {len(BELLS)}] = [\n' + ''.join(rows) + '];\n')


if __name__ == '__main__' and sys.argv[1:] == ['check']:
    # square plate, free edges and simply supported round disc in air
    def plate(L, n):
        g = np.linspace(0, L / 2, n + 1); X = np.array([[a, b, 0] for b in g for a in g]); Q = np.array([[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(n) for i in range(n)]); return X, Q
    X, Q = plate(.2, 12); K, M = shell(X, Q, .001); D = E * .001 ** 3 / 12 / (1 - NU ** 2)
    f = sorted(np.concatenate([modes(X, K, M, a, b, 1500, 12)[0] for a in (1, -1) for b in (1, -1)]))
    print('free square plate: ', np.round(np.array(f[:5]) * 2 * np.pi * .04 * np.sqrt(RHO * .001 / D), 2), '(13.5 19.6 24.3 34.8 34.8 for nu = 0.3)')
    # free cylinder, inextensional ring modes: Rayleigh, n = 2
    a, L, h = .06, .15, .0015; n, m = 24, 24; th = np.linspace(0, np.pi / 2, n + 1); X = np.array([[a * np.cos(t), a * np.sin(t), z] for z in np.linspace(0, L, m + 1) for t in th]); Q = np.array([[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(m) for i in range(n)])
    K, M = shell(X, Q, h); f, _ = modes(X, K, M, 1, 1, 3000, 12); D = E * h ** 3 / 12 / (1 - NU ** 2)
    R = lambda n: np.sqrt(D / RHO / h) / a ** 2 * n * (n * n - 1) / np.sqrt(n * n + 1) / 2 / np.pi
    print('free cylinder: ', np.round(f[:4]), ' Rayleigh n = 2, 4:', round(R(2)), round(R(4)))
    # air: a stiff disc of radius .1 moving along its axis: added mass 8/3 rho a^3, resistance ~ 8 rho c ... (ka)^4
    n = 9; r0 = .1; X = []; Q = []
    g = np.linspace(0, 1, n + 1)
    for b in g:
        for a_ in g: m_ = max(a_, b); q = np.hypot(a_, b); X.append([a_ * m_ / q * r0 if q else 0, b * m_ / q * r0 if q else 0, 0])
    X = np.array(X); Q = np.array([[j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i] for j in range(n) for i in range(n)]); rim = np.where(np.hypot(X[:, 0], X[:, 1]) > r0 * .999)[0]
    A = Air(X, Q, rim); U = np.zeros((6 * len(X), 1)); U[2::6] = 1
    for f in (100, 500):
        mu = A.solve(f, U, 1, 1); F = 4 * (A.load(U).T @ mu)[0, 0]; w = 2 * np.pi * f; print(f'disc {f} Hz: force / (w2 8/3 rho a3) = {F / (w * w * RHO0 * 8 / 3 * r0 ** 3):.4f}; expected 1 and imaginary {-(w/C0*r0)**3*2/9/np.pi*1:.5f}')
        P = abs(A.far(f, mu, np.array([[0, 0, 1.]]), 1, 1)[0, 0]); ka = w / C0 * r0; print('   power from the far field over power from the force', (2 * np.pi * 2 / 3 * P ** 2 / RHO0 / C0) / (abs(F.imag) * w))

if __name__ == '__main__' and sys.argv[1:2] == ['write']:
    import os, time
    from multiprocessing import Pool
    import pickle
    n = os.cpu_count(); groups = [[(W, h) for W, k, h in BELLS if k == s] for s in range(len(SHAPES))]; m = 11; jobs = [(s, g, list(range(len(FW)))[i::m]) for s, g in enumerate(groups) for i in range(m)]
    with Pool(n) as p:
        r = p.starmap(air, jobs, chunksize=1); done = []
        for s, g in enumerate(groups):
            part = r[m * s:m * s + m]; at = np.argsort(np.concatenate([j[2] for j in jobs[:m]])); G = sum((q[3] for q in part), []); P = sum((q[4] for q in part), []); done.append((g, *part[0][:3], [G[i] for i in at], [P[i] for i in at]))
        if len(sys.argv) > 2: pickle.dump(done, open(sys.argv[2], 'wb'))
        jobs = [(s, c, *d) for s, d in enumerate(done) for c in range(4)]; r = p.starmap(poles, jobs, chunksize=1)
    b = balance(r); print('radiated over lost, 2 25 50 75 98 %:', np.percentile(b[:, 2], [2, 25, 50, 75, 98]).round(2))
    table(jobs, r)
