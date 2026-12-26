#!/usr/bin/env python3
"""Mahler's hammer: how the box, the block on it and the sound outside go together -> src/hammer_table.rs
usage: ham_modes.py show | write          (numpy, scipy; `write` takes a few minutes on 4 cores)

- Box: four walls and a top of plywood, glued along the edges, no bottom, on the floor. Finite elements (thin orthotropic plates that bend
  and stretch). The lower edge moves up and down as one piece (`base`); what the floor does with it is left to the instrument.
- Block: a solid glued spruce block, free all round. Rayleigh-Ritz in three dimensions (products of Legendre polynomials), as used for
  resonance measurements on blocks. Shear is included, which the thick block needs.
- Sound: boundary elements for a box on a hard floor. The block's upper face stands for the part of the top it covers.
docs/HAMMER.md has the reasoning and the sources."""
import sys, os
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
import numpy as np
from concurrent.futures import ProcessPoolExecutor
from numpy.polynomial import legendre as Lg
from scipy.linalg import eigh, lstsq
from scipy.sparse import coo_matrix, csc_matrix
from scipy.sparse.linalg import eigsh

RHO, C = 1.204, 343.2
# birch plywood: E along both sides, shear, density (makers' tables)
PLY = dict(ex=9.0e9, ey=9.0e9, g=0.75e9, nu=0.05, rho=680.0)
# spruce board of three crossed layers: along the outer layers, across them
BOARD = dict(ex=8.5e9, ey=3.0e9, g=0.6e9, nu=0.1, rho=460.0)
# the block, glued spruce: E along the grain, across; shear with the grain, across it (C: docs §5); density
SPRUCE = dict(el=9.0e9, et=0.6e9, gl=0.6e9, gr=0.3e9, rho=450.0)
FMAX = 3500.0      # box: the elements are too coarse above
BLOCK_FMAX = 9000.0
# width (left to right), depth, height, thickness of the top, of the walls; the block on it: length, depth, height (photos; docs §3)
SETS = [
    dict(name="BLOCK", box=(0.64, 0.60, 0.70), top=0.065, board=BOARD, wall=0.018, block=(0.48, 0.38, 0.09), mesh=0.037),
    dict(name="LARGE", box=(1.22, 0.91, 1.07), top=0.054, board=PLY, wall=0.024, block=None, mesh=0.056),
]
# the stage: one field of decking between its beams, width, depth (m), bending stiffness (N m), weight (kg/m2); where the box stands (share)
DECK = dict(size=(2.4, 1.8), b=2.5e5, m=60.0, at=(0.42, 0.45), fmax=400.0)
NX, NY = 4, 3      # places where the block touches the top
SPOTS = [(0.0, 0.0), (0.10, 0.06), (0.35, 0.30), (0.62, 0.55)]   # struck places, share of half the length / depth of what is struck
PATCH = [(-0.05, 0.0), (0.05, 0.0), (0.0, -0.05), (0.0, 0.05)]   # where the mallet's face (radius 72.5 mm) bears, from its middle (m): the four quarters
# directions (azimuth, elevation, degrees) spread evenly over the half space, the audience first: most of what is heard in a hall has left the box
# elsewhere than towards the listener. Towards the audience alone, bending waves just above 490 Hz, which leave along the top, would stand out
DIRS = [(0.0, 10.0)] + [((137.508 * k) % 360.0, float(np.degrees(np.arcsin((k + 0.5) / 20)))) for k in range(20)]

TOP_FMAX, TOP_G, FACE = 10000.0, 0.6e9, 0.045   # the struck top above FMAX: highest frequency, shear across its layers (Pa, D), radius that is pressed at a blow (m)

# where the sound is taken: azimuth, elevation (degrees). The top throws its high sound steeply upwards (bending waves faster than sound), and a
# hall sends that back; straight from the side, at 5 to 15 degrees, almost nothing above 1 kHz would be left (docs/HAMMER.md §15)
EAR = (20.0, 68.0)
# the arrival times (ms, 0: the middle of the top) into which the surface is sorted: finely for the top, coarsely for walls and floor
NEAR, FAR = np.arange(-12, 13) * 0.0625, np.arange(-2, 11) * 0.4
FAR_FMAX = 1250.0   # walls and floor are left out above: the coarse times would blur them there

def taps(P, q, times):
    """q (points x modes), volume acceleration per unit modal acceleration at the places P (m, from the middle of the top) -> times x modes"""
    az, el = np.radians(EAR); u = np.array([np.sin(az)*np.cos(el), np.cos(az)*np.cos(el), np.sin(el)]); t = -(P @ u) / C * 1e3
    x = np.clip((t - times[0]) / (times[1] - times[0]), 0, len(times) - 1.001); i = x.astype(int); a = (x - i)[:, None]; out = np.zeros((len(times), q.shape[1]))
    np.add.at(out, i, (1 - a) * q); np.add.at(out, i + 1, a * q); return RHO / 2 / np.pi * out

def box_taps(S, B, v, fm):
    """the sound of box modes (v: outward motion of each surface element, for what lies on the top) at the two sets of times"""
    H = S["box"][2]; N, F = [], []; X = B["xyz"]; g = (np.arange(3) + 0.5) / 3
    for k, (nd, (e1, e2, n), _, mid, s, a, b) in enumerate(B["el"]):
        if mid[2] > H - 1e-9 and not S["block"]:
            w = B["U"][nd, 2]
            for x in g:
                for y in g: N.append((mid + (x-.5)*a*e1 + (y-.5)*b*e2, a*b/9 * ((1-x)*(1-y)*w[0] + x*(1-y)*w[1] + x*y*w[2] + (1-x)*y*w[3])))
        else: (N if mid[2] > H - 1e-9 else F).append((mid, a*b * v[k]))
    z = np.array([0, 0, H]); f = lambda Q, t: taps(np.array([p for p, _ in Q]) - z, np.array([q for _, q in Q]), t)
    return np.concatenate([f(N, NEAR), f(F, FAR) * (fm < FAR_FMAX)])

# ---------------------------------------------------------------- box
def top_high(S):
    """the top alone above FMAX, held along its edges, with shear: frequencies, |p| per unit acceleration, motion at the struck places.
    Far above the frequency (about 400 Hz) where bending waves outrun sound, so it radiates as a flat piston does; averaged over the half space"""
    from scipy.special import j1
    (W, D, _), t, b = S["box"], S["top"], S["board"]; m = b["rho"] * t; B = b["ex"] * t**3 / 12 / (1 - b["nu"]**2); f, st, q0 = [], [], []; xx, yy = (np.arange(48)+.5)/48*W, (np.arange(36)+.5)/36*D; P = np.array([(x-W/2, y-D/2, 0) for x in xx for y in yy])
    for i in range(1, 160):
        for j in range(1, 120):
            kx, ky = i*np.pi/W, j*np.pi/D; k2 = kx*kx + ky*ky; q = np.sqrt(B * k2*k2 / m / (1 + k2 * (B / (5/6*TOP_G*t) + t*t/12))) / 2 / np.pi
            if not FMAX <= q < TOP_FMAX: continue
            z = np.sqrt(k2) * FACE; g = 2 * j1(z) / z * 2 / np.sqrt(m*W*D)
            f.append(q); q0.append((i, j)); st.append([[g * np.sin(kx*(W/2*(1+x)+a)) * np.sin(ky*(D/2*(1+y)+c)) for a, c in PATCH] for x, y in SPOTS])
    f, st = np.array(f), np.array(st); o = np.argsort(f); f, st, q0 = f[o], st[o], np.array(q0)[o]; keep = abs(st).max((1, 2)) > 0.15 * abs(st).max(); f, st = f[keep], st[keep]
    p = RHO * C * np.sqrt(1 / (2*np.pi * m)) / (2*np.pi*f)
    q0 = q0[keep]; heard = taps(P, np.array([np.outer(np.sin(i*np.pi*xx/W), np.sin(j*np.pi*yy/D)).ravel() for i, j in q0]).T * 2 / np.sqrt(m*W*D) * W*D/len(P), NEAR)
    return f, p * np.exp(-0.5j*np.pi), st.transpose(1, 2, 0), np.concatenate([heard, np.zeros((len(FAR), len(f)))])

def plate_element(a, b, t, s):
    """stiffness and mass of a rectangle a x b: nodes (0,0) (a,0) (a,b) (0,b), each u v w tx ty tz (tx = dw/dy, ty = -dw/dx)"""
    ex, ey, g, nu, rho = s["ex"], s["ey"], s["g"], s["nu"], s["rho"]; e = max(ex, ey)
    P = [(0,0),(1,0),(0,1),(2,0),(1,1),(0,2),(3,0),(2,1),(1,2),(0,3),(3,1),(1,3)]
    def d(x, y, i, j):
        f = lambda p, x, k: 0.0 if k > p else np.prod([p - m for m in range(k)]) * x**(p - k)
        return np.array([f(p, x, i) * f(q, y, j) for p, q in P])
    nodes = [(0, 0), (a, 0), (a, b), (0, b)]
    A = np.array([r for x, y in nodes for r in (d(x, y, 0, 0), d(x, y, 0, 1), -d(x, y, 1, 0))]); Ai = np.linalg.inv(A)
    q = 1 / (1 - nu * nu * ey / ex); Db = t**3 / 12 * np.array([[ex*q, nu*ey*q, 0], [nu*ey*q, ey*q, 0], [0, 0, g]]); Dm = Db * 12 / t**2
    gx, gw = np.polynomial.legendre.leggauss(4); K, M = np.zeros((24, 24)), np.zeros((24, 24))
    ib = np.array([6*n + k for n in range(4) for k in (2, 3, 4)]); im = np.array([6*n + k for n in range(4) for k in (0, 1)])
    for x, wx in zip((gx + 1) * a / 2, gw * a / 2):
        for y, wy in zip((gx + 1) * b / 2, gw * b / 2):
            w = wx * wy; B = np.array([d(x, y, 2, 0), d(x, y, 0, 2), 2 * d(x, y, 1, 1)]) @ Ai; N = d(x, y, 0, 0) @ Ai
            K[np.ix_(ib, ib)] += w * B.T @ Db @ B; M[np.ix_(ib, ib)] += w * rho * t * np.outer(N, N)
            s, r = x / a, y / b; n = np.array([(1-s)*(1-r), s*(1-r), s*r, (1-s)*r])
            nx = np.array([-(1-r), 1-r, r, -r]) / a; ny = np.array([-(1-s), -s, s, 1-s]) / b
            Bm = np.zeros((3, 8)); Bm[0, 0::2] = nx; Bm[1, 1::2] = ny; Bm[2, 0::2] = ny; Bm[2, 1::2] = nx
            K[np.ix_(im, im)] += w * Bm.T @ Dm @ Bm
            Nm = np.zeros((2, 8)); Nm[0, 0::2] = n; Nm[1, 1::2] = n; M[np.ix_(im, im)] += w * rho * t * Nm.T @ Nm
    for n in range(4): K[6*n+5, 6*n+5] += 1e-4 * e * t * a * b; M[6*n+5, 6*n+5] += 1e-6 * rho * t * a * b
    return K, M

def box(S):
    """nodes, faces, frequencies, shapes (mass 1), and the surface as elements: centre, outward normal, sizes, corner nodes"""
    (W, D, H), m = S["box"], S["mesh"]; nx, ny, nz = (int(round(v / m)) for v in (W, D, H)); index, xyz = {}, []
    def node(p):
        k = tuple(np.round(np.array(p) * 1e5).astype(int))
        if k not in index: index[k] = len(xyz); xyz.append(p)
        return index[k]
    el, X, Y, Z = [], np.array([1., 0, 0]), np.array([0, 1., 0]), np.array([0, 0, 1.])
    o = np.array([-W/2, -D/2, 0])  # the listener is at +y
    for org, e1, e2, n1, n2, l1, l2, t, stuff in ((o + H*Z, X, Y, nx, ny, W, D, S["top"], S["board"]), (o, X, Z, nx, nz, W, H, S["wall"], PLY), (o + D*Y, X, Z, nx, nz, W, H, S["wall"], PLY),
                                          (o, Y, Z, ny, nz, D, H, S["wall"], PLY), (o + W*X, Y, Z, ny, nz, D, H, S["wall"], PLY)):
        a, b = l1 / n1, l2 / n2; Ke = plate_element(a, b, t, stuff)
        for i in range(n1):
            for j in range(n2):
                c = [org + (i+u)*a*e1 + (j+v)*b*e2 for u, v in ((0, 0), (1, 0), (1, 1), (0, 1))]
                n = np.cross(e1, e2); mid = sum(c) / 4; s = np.sign(n @ (mid - np.array([0, 0, H/2])))
                el.append(([node(tuple(p)) for p in c], (e1, e2, n), Ke, mid, s, a, b))
    xyz = np.array(xyz); N = len(xyz); I, J, KV, MV = [], [], [], []
    for nd, (e1, e2, n), (Ke, Me), *_ in el:
        R = np.array([e1, e2, n]); T = np.zeros((24, 24))
        for k in range(8): T[3*k:3*k+3, 3*k:3*k+3] = R
        g = np.array([6*q + k for q in nd for k in range(6)]); I.append(np.repeat(g, 24)); J.append(np.tile(g, 24)); KV.append((T.T @ Ke @ T).ravel()); MV.append((T.T @ Me @ T).ravel())
    I, J = np.concatenate(I), np.concatenate(J); K = coo_matrix((np.concatenate(KV), (I, J)), (6*N, 6*N)).tocsc(); M = coo_matrix((np.concatenate(MV), (I, J)), (6*N, 6*N)).tocsc()
    # the lower edge: one height for all, no sliding
    low = xyz[:, 2] < 1e-9; col = np.full(6*N, -1); k = 1
    for q in range(N):
        for d in range(6):
            if low[q] and d < 2: continue
            if low[q] and d == 2: col[6*q+2] = 0; continue
            col[6*q+d] = k; k += 1
    r = np.where(col >= 0)[0]; Tm = csc_matrix((np.ones(len(r)), (r, col[r])), (6*N, k)); K, M = Tm.T @ K @ Tm, Tm.T @ M @ Tm
    sig = -(2*np.pi*40)**2; want = 60
    while True:
        v, U = eigsh(K, want, M, sigma=sig, which="LM")
        if np.sqrt(v.max()) / 2 / np.pi > FMAX or want > 900: break
        want = int(want * 1.7)
    o = np.argsort(v); v, U = np.maximum(v[o], 0), U[:, o]; f = np.sqrt(v) / 2 / np.pi; keep = f < FMAX
    return dict(xyz=xyz, el=el, f=f[keep], U=(Tm @ U[:, keep]).reshape(N, 6, -1), base=U[0, keep], mass=S["board"]["rho"] * S["top"] * W*D + PLY["rho"] * S["wall"] * 2*(W+D)*H)

def on_top(S, B, x, y):
    """vertical motion of the top at (x, y): from the elements' own polynomials (nearest four nodes, bilinear with slopes is not needed at this mesh)"""
    W, D, H = S["box"]; X = B["xyz"]; t = np.where(abs(X[:, 2] - H) < 1e-9)[0]; xs, ys = np.unique(np.round(X[t, 0], 6)), np.unique(np.round(X[t, 1], 6))
    i = np.clip(np.searchsorted(xs, x) - 1, 0, len(xs) - 2); j = np.clip(np.searchsorted(ys, y) - 1, 0, len(ys) - 2); a, b = (x - xs[i]) / (xs[i+1] - xs[i]), (y - ys[j]) / (ys[j+1] - ys[j])
    q = lambda i, j: B["U"][t[np.argmin((X[t, 0] - xs[i])**2 + (X[t, 1] - ys[j])**2)], 2]
    return (1-a)*(1-b)*q(i, j) + a*(1-b)*q(i+1, j) + a*b*q(i+1, j+1) + (1-a)*b*q(i, j+1)

def kept(S):
    """`box`, kept between runs where HAM_CACHE names a folder of one's own"""
    d = os.environ.get("HAM_CACHE")
    if not d: return box(S)
    import hashlib, pickle
    p = os.path.join(d, "box_%s.pickle" % hashlib.md5(repr((S["box"], S["top"], S["board"], S["wall"], S["mesh"], PLY)).encode()).hexdigest())
    if not os.path.exists(p): pickle.dump(box(S), open(p, "wb"))
    return pickle.load(open(p, "rb"))

# ---------------------------------------------------------------- block
def block(L, n=(9, 9, 6)):
    """frequencies and shapes (mass 1) of a free orthotropic block, grain along x; the function gives the vertical motion at (x, y, z), -1..1"""
    s = SPRUCE; nu = 0.35; S6 = np.zeros((6, 6)); S6[0, 0] = 1/s["el"]; S6[1, 1] = S6[2, 2] = 1/s["et"]; S6[0, 1] = S6[1, 0] = S6[0, 2] = S6[2, 0] = -nu/s["el"]; S6[1, 2] = S6[2, 1] = -0.4/s["et"]
    S6[3, 3] = 1/s["gr"]; S6[4, 4] = S6[5, 5] = 1/s["gl"]; c = np.linalg.inv(S6)
    x, w = Lg.leggauss(14); T = []
    for m, l in zip(n, L):
        P = np.array([np.sqrt((2*i+1)/2) * Lg.legval(x, np.eye(m)[i]) for i in range(m)]); Q = np.array([np.sqrt((2*i+1)/2) * Lg.legval(x, Lg.legder(np.eye(m)[i])) for i in range(m)]) * 2 / l
        T.append({(0, 0): np.eye(m), (1, 0): (Q*w) @ P.T, (0, 1): (P*w) @ Q.T, (1, 1): (Q*w) @ Q.T})
    ix = np.array([(i, j, k) for i in range(n[0]) for j in range(n[1]) for k in range(n[2])]); keep = np.where(ix[:, 0] / n[0] + ix[:, 1] / n[1] + ix[:, 2] / n[2] < 1.9)[0]
    def G(p, q):
        r = np.array([[1.0]])
        for a in range(3): r = np.kron(r, T[a][(int(p == a), int(q == a))])
        return r[np.ix_(keep, keep)]
    V = [[0, 5, 4], [5, 1, 3], [4, 3, 2]]; nk = len(keep); K = np.zeros((3*nk, 3*nk))
    for i in range(3):
        for k in range(3):
            for p in range(3):
                for q in range(3):
                    v = c[V[i][p], V[k][q]]
                    if v: K[i*nk:(i+1)*nk, k*nk:(k+1)*nk] += v * G(p, q)
    v, U = eigh((K + K.T) / 2 / s["rho"]); f = np.sqrt(np.maximum(v, 0)) / 2 / np.pi; m = np.where((f > 20) & (f < BLOCK_FMAX))[0]; vol = np.prod(L); mass = s["rho"] * vol
    def z(x, y, zz):
        leg = [np.array([np.sqrt((2*i+1)/2) * Lg.legval(p, np.eye(q)[i]) for i in range(q)]) for p, q in zip((x, y, zz), n)]
        return np.kron(leg[0], np.kron(leg[1], leg[2]))[keep] @ U[2*nk:, m] * np.sqrt(8 / mass)
    return f[m], z, mass

# ---------------------------------------------------------------- sound
def surface(B): return np.array([e[3] for e in B["el"]]), np.array([e[4] * e[1][2] for e in B["el"]]), np.array([e[5] * e[6] for e in B["el"]])
def bem(a):
    """pressure (Pa at 1 m, listeners far away) per unit outward acceleration of each element, at frequency f: a row per direction"""
    f, P, n, A, inside = a; k = 2*np.pi*f/C; N = len(P); im = np.array([1, 1, -1.])
    def GH(X):
        g, h = np.zeros((len(X), N), complex), np.zeros((len(X), N), complex)
        for s in (np.ones(3), im):
            R = X[:, None] - (P*s)[None]; r = np.linalg.norm(R, axis=2); self_ = r < 1e-9; r[self_] = 1
            e = np.exp(-1j*k*r) / (4*np.pi*r); q = e * A; near = r < 3 * np.sqrt(A)[None]
            q[self_] = (np.sqrt(A / np.pi) / 2 - 1j*k*A / (4*np.pi))[np.where(self_)[1]]; g += q
            dn = np.einsum("ijk,jk->ij", R, n*s) / r; d = e * A * (1j*k + 1/r) * dn; d[self_] = 0; h += d
        return g, h
    g, h = GH(P); gi, hi = GH(inside)
    # p/2 = int (p dG/dn - G dp/dn); dp/dn = -rho a
    A1 = np.vstack([0.5*np.eye(N) - h, -hi]); B1 = np.vstack([g, gi]) * RHO
    p = np.linalg.solve(A1.conj().T @ A1, A1.conj().T @ B1); out = []
    for az, el in DIRS:
        u = np.array([np.sin(np.radians(az))*np.cos(np.radians(el)), np.cos(np.radians(az))*np.cos(np.radians(el)), np.sin(np.radians(el))]); row = 0
        for s in (np.ones(3), im):
            ph = np.exp(1j*k*((P*s) @ u)) * A / (4*np.pi); row = row + (ph * 1j*k*((n*s) @ u)) @ p + RHO*ph
        out.append(row)
    return np.array(out)

def deck():
    """the stage floor under the box: a plate held along its edges, in a wider floor. Frequencies, motion under the box, sound (Rayleigh)"""
    (W, L), out = DECK["size"], []; x, y = (np.arange(48) + 0.5) / 48, (np.arange(36) + 0.5) / 36; dA = W * L / len(x) / len(y); a, b = DECK["at"]
    for i in range(1, 30):
        for j in range(1, 30):
            f = np.pi / 2 * np.sqrt(DECK["b"] / DECK["m"]) * ((i / W)**2 + (j / L)**2)
            if f > DECK["fmax"]: continue
            s = np.outer(np.sin(i*np.pi*x), np.sin(j*np.pi*y)) * 2 / np.sqrt(DECK["m"] * W * L); k = 2*np.pi*f/C; p = []
            for az, el in DIRS:
                u = np.cos(np.radians(el)) * np.array([np.sin(np.radians(az)), np.cos(np.radians(az))]); X, Y = np.meshgrid((x - a)*W, (y - b)*L, indexing="ij")
                p.append(RHO / 2 / np.pi * (s * np.exp(1j*k*(X*u[0] + Y*u[1]))).sum() * dA)
            mid = np.array([((u-a)*W, (v-b)*L, -SETS[1]["box"][2]) for u in x for v in y]); near = taps(mid, s.reshape(-1, 1) * dA, FAR)[:, 0]
            p = np.array(p); out.append((f, np.sqrt((abs(p)**2).mean()) * np.exp(1j*np.angle(p[0])), np.sin(i*np.pi*a) * np.sin(j*np.pi*b) * 2 / np.sqrt(DECK["m"] * W * L), near))
    out.sort(key=lambda o: o[0]); return np.array([o[0] for o in out]), np.array([o[1] for o in out]), np.array([o[2] for o in out]), np.concatenate([np.zeros((len(NEAR), len(out))), np.array([o[3] for o in out]).T])

def solve(S, pool):
    B = kept(S); P, n, A = surface(B); W, D, H = S["box"]; rng = np.random.default_rng(1); inside = (rng.random((60, 3)) - [0.5, 0.5, 0]) * [W, D, H] * 0.9 + [0, 0, 0.03]
    vel = np.array([(e[4] * e[1][2]) @ B["U"][e[0], :3].mean(0) for e in B["el"]]); bl = S["block"]; res = dict(B=B)
    top = P[:, 2] > H - 1e-9
    if bl:
        fb, z, mb = block(bl); cov = top & (abs(P[:, 0]) < bl[0]/2) & (abs(P[:, 1]) < bl[1]/2); vel[cov] = 0; share = bl[0]*bl[1] / A[cov].sum()
        vb = np.zeros((len(P), 3 + len(fb))); Ix, Iy = mb*(bl[0]**2 + bl[2]**2)/12, mb*(bl[1]**2 + bl[2]**2)/12
        rigid = lambda x, y: np.array([1/np.sqrt(mb), x*bl[0]/2/np.sqrt(Ix), y*bl[1]/2/np.sqrt(Iy)])
        for i in np.where(cov)[0]: x, y = P[i, 0]/bl[0]*2, P[i, 1]/bl[1]*2; vb[i] = np.concatenate([rigid(x, y), z(x, y, 1.0)]) * share
        gx, gy = (np.arange(NX)+0.5)/NX*2-1, (np.arange(NY)+0.5)/NY*2-1; seat = [(x*0.98, y*0.98) for y in gy for x in gx]
        res.update(fb=np.concatenate([[0]*3, fb]), mb=mb, under=np.array([on_top(S, B, x*bl[0]/2, y*bl[1]/2) for x, y in seat]), seat=np.array([np.concatenate([rigid(x, y), z(x, y, -1.0)]) for x, y in seat]),
                   struck=np.array([[np.concatenate([rigid(u, v), z(u, v, 1.0)]) for a, c in PATCH for u, v in [(x + 2*a/bl[0], y + 2*c/bl[1])]] for x, y in SPOTS]))
    else: res.update(struck=np.array([[on_top(S, B, x*W/2 + a, y*D/2 + c) for a, c in PATCH] for x, y in SPOTS]))
    lim = C / 5.0 / np.sqrt(A.max()); F = np.concatenate([[30], np.geomspace(60, lim, 44)]); cache = os.environ.get("HAM_CACHE")  # the boundary elements depend on the outside shape alone
    cache = cache and "%s/bem_%s_%dx%g_%d.npy" % (cache, S["name"], len(P), W, len(DIRS))
    if cache and os.path.exists(cache): T = np.load(cache)
    else:
        T = np.array(list(pool.map(bem, [(f, P, n, A, inside) for f in F])))
        if cache: np.save(cache, T)
    def heard(f, v):
        """complex pressure per unit acceleration of a mode: root mean square over the directions, phase straight ahead"""
        out = []
        for q in range(len(f)):
            fq = min(max(f[q], 30), lim); i = np.clip(np.searchsorted(F, fq) - 1, 0, len(F)-2); a = (fq - F[i]) / (F[i+1] - F[i])
            p = (1-a) * (T[i] @ v[:, q]) + a * (T[i+1] @ v[:, q])
            out.append(np.sqrt((abs(p)**2).mean()) * np.exp(1j*np.angle(p[0])))
        return np.array(out)
    res["p"] = heard(B["f"], vel); res["t"] = box_taps(S, B, vel, B["f"])
    if bl: res["pb"] = heard(res["fb"], vb); res["tb"] = box_taps(S, B, vb, res["fb"])
    return res

if __name__ == "__main__":
    with ProcessPoolExecutor(4) as pool: R = [solve(S, pool) for S in SETS]
    for S, r in zip(SETS, R):
        B = r["B"]; print(S["name"], "box %.1f kg, %d modes" % (B["mass"], len(B["f"])), np.round(B["f"][:24]))
        print("  |p| per unit acceleration", np.round(abs(r["p"][:16]), 3))
        if S["block"]: print("  block %.1f kg, %d modes" % (r["mb"], len(r["fb"])), np.round(r["fb"][:30]), np.round(abs(r["pb"][:10]), 3))
    if sys.argv[1:] == ["write"]:
        o = ["//! Generated by analysis/ham_modes.py write. Do not edit. All shapes are for a modal mass of 1 kg.", "#![allow(clippy::all)]", "use crate::hammer::Mode;",
             "/// struck places (share of half the length / depth)", f"pub const SPOTS: [(f64, f64); {len(SPOTS)}] = {SPOTS};".replace("[(", "[(", 1), f"pub const SEATS: usize = {NX*NY};",
             "/// arrival times (ms) of `Mode::heard`", f"pub const TIMES: [f64; {len(NEAR)+len(FAR)}] = [{', '.join('%.4f' % t for t in np.append(NEAR, FAR))}];"]
        num = lambda v: "[" + ", ".join("%.4g" % x if "." in "%.4g" % x or "e" in "%.4g" % x else "%.4g.0" % x for x in v) + "]"
        def table(name, f, p, struck, seat, base, heard):
            o.append(f"pub static {name}: [Mode; {len(f)}] = [")
            for k in range(len(f)): o.append("    Mode { f: %s, p: %s, struck: %s, seat: %s, base: %s, heard: %s }," % (num([f[k]])[1:-1], num([p[k].real, p[k].imag]), "[" + ", ".join(num(q) for q in struck[:, :, k]) + "]", num(seat[:, k]), num([base[k]])[1:-1], num(heard[:, k])))
            o.append("];")
        for S, r in zip(SETS, R):
            f = r["B"]["f"]; none = np.zeros((NX*NY, len(f)))
            if S["block"]: table("BOX", f, r["p"], np.zeros((len(SPOTS), 4, len(f))), r["under"], r["B"]["base"], r["t"]); table("BLOCK", r["fb"], r["pb"], r["struck"], r["seat"], np.zeros(len(r["fb"])), r["tb"])
            else:
                fh, ph, sh, th = top_high(S); n = len(fh); print("  top above: %d modes" % n)
                table(S["name"], np.append(f, fh), np.append(r["p"], ph), np.concatenate([r["struck"], sh], 2), np.zeros((NX*NY, len(f) + n)), np.append(r["B"]["base"], np.zeros(n)), np.concatenate([r["t"], th], 1))
        f, p, at, td = deck(); table("DECK", f, p, np.zeros((len(SPOTS), 4, len(f))), np.zeros((NX*NY, len(f))), at, td)
        open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../src/hammer_table.rs"), "w").write("\n".join(o) + "\n")
