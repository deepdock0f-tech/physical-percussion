"""Castanets: two cups of granadillo that clap together, the air between them and the sound outside. Writes src/castanets_table.rs.

  python3 analysis/cast_modes.py check   the parts against known answers, and finer meshes
  python3 analysis/cast_modes.py show    the vibrations found
  python3 analysis/cast_modes.py write   -> src/castanets_table.rs (seconds; needs numpy, scipy)

x runs along the grain from the neck (hinge, -A) to the mouth (+A), z up from the plane where the cups meet.
1. The cup: solid finite elements (20-node bricks), wood with its three stiffnesses, free.
2. The air between the cups: a thin layer of varying height (two hollows inside, the gap at the rim), pressure 0 a little outside the edge
   (the end correction). The rims are arched: they touch at the neck and at the mouth and leave a gap at the
   sides. Its mean decides the pitch.
3. Outside: the closed pair taken as a sphere of the same volume; what the cups and the edge push out is split into spherical waves.
"""
import sys
import numpy as np, scipy.sparse as sp
from scipy.sparse.linalg import eigsh
from scipy.special import spherical_jn, spherical_yn, lpmv, factorial
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from wb_modes import shape, XI, stiffness

C0, RHO0, NU, PR = 343.0, 1.204, 1.51e-5, 0.71
A = 0.0365                 # radius of the cup: 2 7/8 inch across (the maker)
H = 0.0145                 # height of one cup: from the maker's photograph from the side (whole pair about 0.33 of its length with the neck)
EDGE, FULL = 0.0045, 2.6   # height of the outer edge above the rim; roundness of the outside (2 = ellipse), from the photograph
B, D = 0.0274, 0.0055      # radius and depth of the hollow: not published; the radius set by the recording's 4.9 kHz (docs/CASTANETS.md)
RHO = 900.0                # Platymiscium: 840 to 950
WOOD = dict(EL=19.6e9 * 1.08, er=.12, et=.075, glr=.085, glt=.065, grt=.022, nLR=.38, nLT=.45, nRT=.65)  # EL measured, the rest typical of heavy hardwoods
ETA = 0.012                # loss factor of the wood
ARCH = 0.8                 # how unevenly the gap goes round: gap (1 - ARCH cos 2 angle), narrow at the neck and the mouth (guess)
GAPS = np.arange(.5, 4.51, .25) * 1e-3   # mean gap (m), even steps
NCAV, FMAX = 5, 16000.0


def inside(r): return np.where(r < B, D * (1 - (r / B) ** 2), 0.0)
def outside(r): return EDGE + (H - EDGE) * np.maximum(1 - (r / A) ** FULL, 0) ** (1 / FULL)


class Cup:
    def __init__(s, n1=5, n2=2, nz=2):
        # rings of a square laid on circles; mid-side nodes on the curves
        lv = np.r_[np.linspace(0, B, 2 * n1 + 1), np.linspace(B, A, 2 * n2 + 1)[1:]]; n = n1 + n2; s.n = n
        ids, P = {}, []
        def node(i, j, k):
            key = (i, j, k)
            if key not in ids:
                m = max(abs(i), abs(j)); r = lv[m]
                if m == 0: x = y = 0.0
                else:
                    q = (np.pi / 4 * j / i if abs(i) >= abs(j) else np.pi / 2 - np.pi / 4 * i / j); sg = np.sign(i if abs(i) >= abs(j) else j); x, y = sg * r * np.cos(q), sg * r * np.sin(q)
                r = min(r, A); z0, z1 = inside(r), outside(r); ids[key] = len(P); P.append((x, y, z0 + (z1 - z0) * k / (2 * nz)))
            return ids[key]
        el = [[node(2 * i + 1 + int(q[0]), 2 * j + 1 + int(q[1]), 2 * k + 1 + int(q[2])) for q in XI] for i in range(-n, n) for j in range(-n, n) for k in range(nz)]
        s.P = P = np.array(P); s.ids = ids; s.nz = nz; s.lv = lv
        C = stiffness(**WOOD); C = C[np.ix_([0, 2, 1, 3, 5, 4], [0, 2, 1, 3, 5, 4])]  # rings lie flat: the radial direction stands up
        g, w = np.polynomial.legendre.leggauss(3); I, J, K, M = [], [], [], []
        sh = [(shape(np.array([a, b, c])), u * v * t) for a, u in zip(g, w) for b, v in zip(g, w) for c, t in zip(g, w)]
        for e in el:
            X = P[e]; ke = np.zeros((60, 60)); me = np.zeros((60, 60))
            for (N, Dn), W in sh:
                Jc = Dn.T @ X; det = np.linalg.det(Jc); d = Dn @ np.linalg.inv(Jc).T; Bm = np.zeros((6, 60)); assert det > 0
                for r, c, q in ((0, 0, 0), (1, 1, 1), (2, 2, 2), (3, 1, 2), (3, 2, 1), (4, 0, 2), (4, 2, 0), (5, 0, 1), (5, 1, 0)): Bm[r, c::3] = d[:, q]
                ke += W * det * Bm.T @ C @ Bm; NN = np.kron(N, np.eye(3)); me += W * det * RHO * NN.T @ NN
            dof = (3 * np.array(e)[:, None] + np.arange(3)).ravel(); I.append(np.repeat(dof, 60)); J.append(np.tile(dof, 60)); K.append(ke.ravel()); M.append(me.ravel())
        ij = (np.concatenate(I), np.concatenate(J)); m = 3 * len(P)
        s.K = sp.csc_matrix((np.concatenate(K), ij), shape=(m, m)); s.M = sp.csc_matrix((np.concatenate(M), ij), shape=(m, m)); s.mass = s.M[0::3, 0::3].sum()
        # inertia about the hinge (the rim at the neck)
        L = np.zeros(m); L[2::3] = P[:, 0] + A; L[0::3] = -P[:, 2]; s.inertia = L @ (s.M @ L)

    def modes(s, k=30):
        w2, V = eigsh(s.K, k=k, M=s.M, sigma=-(2 * np.pi * 800) ** 2, which='LM', v0=np.ones(s.K.shape[0])); o = np.argsort(w2); f = np.sqrt(np.maximum(w2[o], 0)) / 2 / np.pi
        q = f > 300; return f[q], V[:, o][:, q]

    def outer(s):
        """the outside: points, area vectors (weights included) and node weights, for integrals over it"""
        g, w = np.polynomial.legendre.leggauss(3); out = []
        for i in range(-s.n, s.n):
            for j in range(-s.n, s.n):
                e = [s.ids[(2 * i + 1 + int(q[0]), 2 * j + 1 + int(q[1]), 2 * s.nz - 1 + int(q[2]))] for q in XI]; X = s.P[e]
                for a, u in zip(g, w):
                    for b, v in zip(g, w):
                        N, Dn = shape(np.array([a, b, 1.0])); T = Dn.T @ X; out.append((N @ X, np.cross(T[0], T[1]) * u * v, e, N))
        # the edge (r = A), from the rim to the top
        for i in range(-s.n, s.n):
            for j in range(-s.n, s.n):
                for ax, sg in ((0, 1), (0, -1), (1, 1), (1, -1)):
                    if (i, j)[ax] != (s.n - 1 if sg > 0 else -s.n): continue
                    for k in range(s.nz):
                        e = [s.ids[(2 * i + 1 + int(q[0]), 2 * j + 1 + int(q[1]), 2 * k + 1 + int(q[2]))] for q in XI]; X = s.P[e]
                        for a, u in zip(g, w):
                            for b, v in zip(g, w):
                                p = np.array([a, a, b]); p[ax] = sg; p[1 - ax] = a; N, Dn = shape(p); T = Dn.T @ X; c = np.cross(T[1 - ax], T[2]); x = N @ X
                                out.append((x, c * np.sign(c[:2] @ x[:2]) * u * v, e, N))
        return out


# ---- the air between the cups: finite volumes in polar coordinates, even in y
def air(gap, nr=56, nt=24, ncav=NCAV, hollow=True):
    end = 0.61 * gap / 2 * 2 / np.pi * (1 + np.log(np.pi * A / gap))      # end correction of a slit at the edge, two-dimensional spreading up to the size of the cup
    re = np.linspace(0, A, nr + 1); r = (re[1:] + re[:-1]) / 2; dr = re[1]; dt = np.pi / nt; t = (np.arange(nt) + .5) * dt
    h = lambda r, t: (2 * inside(r) if hollow else 0) + gap * (1 - ARCH * (r / A) ** 2 * np.cos(2 * t))
    n = nr * nt; ix = lambda i, j: i * nt + j; K = sp.lil_matrix((n, n)); m = np.zeros(n); edge = np.zeros((nt, 2))
    for i in range(nr):
        for j in range(nt):
            a = ix(i, j); m[a] = h(r[i], t[j]) * r[i] * dr * dt
            if i < nr - 1: g = h(re[i + 1], t[j]) * re[i + 1] * dt / dr; b = ix(i + 1, j)
            else: g = h(A, t[j]) * A * dt / (dr / 2 + end); b = None; edge[j] = t[j], g
            K[a, a] += g
            if b is not None: K[b, b] += g; K[a, b] -= g; K[b, a] -= g
            if j < nt - 1: g = h(r[i], (t[j] + t[j + 1]) / 2) * dr / (r[i] * dt); b = ix(i, j + 1); K[a, a] += g; K[b, b] += g; K[a, b] -= g; K[b, a] -= g
    w2, V = eigsh(sp.csc_matrix(K), k=ncav, M=sp.diags(m), sigma=0, which='LM', v0=np.ones(n)); o = np.argsort(w2); k = np.sqrt(w2[o]); V = V[:, o]; V = V * np.sign(V[ix(nr // 2, 0)])   # positive halfway to the mouth
    R, T = np.repeat(r, nt), np.tile(t, nr); dA = R * dr * dt * 2; V = V / np.sqrt(2)  # both halves: integral h V^2 = 1
    # friction in the thin layers at the walls and heat lost to them
    grad = np.zeros((n, ncav)); q = V.reshape(nr, nt, ncav); gr = np.gradient(q, r, axis=0); gt = np.gradient(q, t, axis=1) / r[:, None, None]; gr[-1] = -q[-1] / (dr / 2 + end); grad = (gr ** 2 + gt ** 2).reshape(n, ncav)
    f = k * C0 / 2 / np.pi; dv = np.sqrt(NU / np.pi / f); dh = dv / np.sqrt(PR)
    loss = np.array([((dA[:, None] * grad)[:, c].sum() / k[c] ** 2 * dv[c] + .4 * dh[c] * (dA * V[:, c] ** 2).sum()) for c in range(ncav)])  # share per radian: 2 walls x half the layer
    closing = (dA[:, None] * V * (1 + R * np.cos(T) / A)[:, None] / 2).sum(0)        # against the cups closing about the hinge at 1 m/s at the mouth
    out = np.array([[t[j], 2 * edge[j, 1]] for j in range(nt)]); flow = out[:, 1][:, None] * V[ix(nr - 1, 0):]   # -> edge volume acceleration per angle, per unit amplitude, x 1/rho
    return f, loss, closing, t, flow


# ---- outside: the sphere of the same volume. Everything is even in z and in y.
RS = (3 / 4 / np.pi * 2 * np.pi * np.trapezoid(outside(np.linspace(0, A, 400)) * np.linspace(0, A, 400), np.linspace(0, A, 400)) * 2) ** (1 / 3)
LM = [(l, m) for l in range(0, 7) for m in range(0, l + 1) if (l + m) % 2 == 0]
def Y(l, m, ct, phi): return np.sqrt((2 * l + 1) * factorial(l - m) / factorial(l + m) * (2 if m else 1)) * lpmv(m, l, ct) * np.cos(m * phi)   # mean square over the sphere 1
def h_(l, x, d=False): return spherical_jn(l, x, d) - 1j * spherical_yn(l, x, d)
def radiate(f, src):
    """src: volume velocities x Y summed over the surface, by (l, m) -> mean square pressure at 1 m (amplitude), sign, and power per |src|^2 (W)"""
    k = 2 * np.pi * f / C0; p2 = 0
    for (l, m), q in zip(LM, src): p2 += abs(RHO0 * C0 * q / (4 * np.pi * RS ** 2) / h_(l, k * RS, True) / k) ** 2
    p = np.sqrt(p2); return p, p2 * 4 * np.pi / 2 / RHO0 / C0


def solve(n1=5, n2=2, nz=2):
    c = Cup(n1, n2, nz); f, V = c.modes(); keep = f < FMAX; f, V = f[keep], V[:, keep]; S = c.outer(); lip = c.ids[(2 * c.n, 0, 0)]; heel = c.ids[(-2 * c.n, 0, 0)]
    src = np.zeros((len(LM), len(f))); vol = np.zeros(len(f))
    for x, a, e, N in S:
        u = sum(N @ V[3 * np.array(e) + q] * a[q] for q in range(3)); R = np.linalg.norm(x); ct, ph = x[2] / R, np.arctan2(x[1], x[0]); vol += u
        for i, (l, m) in enumerate(LM): src[i] += 2 * Y(l, m, ct, ph) * u     # both cups, mirrored
    cup = []
    for i, q in enumerate(f):
        p, P = radiate(q, src[:, i]); g = np.pi * q * ETA + P / 2             # power of both / (2 x energy); unit velocity of both cups: energy 2 x 1/2
        cup.append((q, g, V[3 * lip + 2, i], V[3 * heel + 2, i], p * 2 * np.pi * q, abs(vol[i])))  # sound per displacement velocity x w
    cav = []
    for gap in GAPS:
        fa, loss, clo, t, flow = air(gap); row = []
        for j in range(NCAV):
            s = np.array([(flow[:, j] * Y(l, m, 0.0, t)).sum() for l, m in LM]); w = 2 * np.pi * fa[j]
            p, P = radiate(fa[j], s / RHO0 / w)                               # volume velocity of the edge for amplitude 1
            energy = 1 / (2 * RHO0 * C0 ** 2); g = w * loss[j] / 2 + P / 2 / energy
            row.append((fa[j], g, clo[j], p * np.sign(clo[j])))
        cav.append(row)
    return c, cup, cav


def report(c, cup, cav):
    print(f'cup {c.mass * 1e3:.1f} g, moves at the mouth like {c.inertia / (2 * A) ** 2 * 1e3:.1f} g; sphere {RS * 1e3:.1f} mm')
    for q in cup: print('  cup %6.0f Hz  loss %4.0f /s  mouth %6.2f heel %6.2f  sound %8.2e vol %.2e' % q)
    for g, r in zip(GAPS, cav): print(f'  gap {g * 1e3:.2f} mm:', '  '.join(f'{q[0]:.0f} Hz {q[1]:.0f}/s c{q[2]:.4f} p{q[3]:.1e}' for q in r))


if __name__ == '__main__' and sys.argv[1:] == ['show']: report(*solve())

if __name__ == '__main__' and sys.argv[1:] == ['check']:
    a, b = solve(), solve(8, 3, 3); print('cup, mesh and finer mesh (Hz):', [(round(p[0]), round(q[0])) for p, q in zip(a[1], b[1])][:8])
    f = air(1.4e-3)[0]; q = air(1.4e-3, 112, 48)[0]; print('air, grid and finer grid (Hz):', [(round(x), round(y)) for x, y in zip(f, q)])
    # a flat layer, open at the edge: zeros of J0 (2.405, 5.520) and, across, J1 (3.832)
    w = ARCH; ARCH = 0.0; f = air(1e-3, 112, 24, 4, hollow=False)[0]; ARCH = w; e = 0.61 * 1e-3 / 2 * 2 / np.pi * (1 + np.log(np.pi * A / 1e-3))
    print('flat layer:', np.round(f), 'exact:', np.round(np.array([2.4048, 3.8317, 5.1356, 5.5201]) * C0 / 2 / np.pi / (A + e)))
    # slow closing pushes out exactly the volume swept, pi A^2 / 2 per metre at the mouth: the share of it that the vibrations kept carry
    for gap in (1.25e-3, 2.25e-3):
        fa, _, clo, t, flow = air(gap); print(f'gap {gap * 1e3:.2f} mm: share of the swept volume', np.round(np.cumsum(flow.sum(0) * clo / (2 * np.pi * fa / C0) ** 2) / (np.pi * A * A / 2), 3))

if __name__ == '__main__' and sys.argv[1:] == ['write']:
    c, cup, cav = solve(); report(c, cup, cav); top = max(abs(q[2]) * q[4] for q in cup); cup = [q for q in cup if abs(q[2]) * q[4] > 1e-3 * top]
    with open('src/castanets_table.rs', 'w') as fo:
        fo.write('// Generated by analysis/cast_modes.py. Do not edit.\n\n')
        fo.write(f'/// mass of one cup as felt at the mouth when it turns about the neck (kg)\npub const MOUTH_MASS: f64 = {c.inertia / (2 * A) ** 2:.5f};\n')
        fo.write(f'/// radius of the sphere that stands for the closed pair (m)\npub const SPHERE: f64 = {RS:.5f};\n')
        fo.write('/// A vibration of the cups. f: Hz, g: loss (1/s, amplitude), w: motion at the mouth (unit modal mass), p: sound at 1 m of both cups per displacement of the mode\n')
        fo.write(f'pub struct Cup {{ pub f: f64, pub g: f64, pub w: f64, pub p: f64 }}\npub static CUPS: [Cup; {len(cup)}] = [\n')
        for q in cup: fo.write(f'    Cup {{ f: {q[0]:.1f}, g: {q[1]:.1f}, w: {q[2]:.3f}, p: {q[4]:.4e} }},\n')
        fo.write('];\n/// A vibration of the air between the cups at one gap. f: Hz, g: loss (1/s), c: how strongly closing at 1 m/s (at the mouth) drives it, p: sound at 1 m\n')
        fo.write(f'#[derive(Clone, Copy)]\npub struct Air {{ pub f: f64, pub g: f64, pub c: f64, pub p: f64 }}\n/// mean gap (m) of the first row, and the step\npub const GAP0: f64 = {GAPS[0]:.6f};\npub const GAP_STEP: f64 = {GAPS[1] - GAPS[0]:.6f};\npub static AIR: [[Air; {NCAV}]; {len(GAPS)}] = [\n')
        for r in cav: fo.write('    [' + ', '.join(f'Air {{ f: {q[0]:.1f}, g: {q[1]:.1f}, c: {q[2]:.5f}, p: {q[3]:.4e} }}' for q in r) + '],\n')
        fo.write('];\n')
