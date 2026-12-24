"""Sleigh bells: one round steel bell with a crossed slit, the steel ball in it, and the sound outside. Writes src/sleigh_table.rs.

  python3 analysis/sb_modes.py show    vibrations, a finer mesh, the ball's blow
  python3 analysis/sb_modes.py write   -> src/sleigh_table.rs (seconds; needs numpy, scipy)

The bell's axis is z; the crossed slit opens at the top (z > 0), the leather strap holds the bell at the bottom.
1. The bell: solid finite elements (20-node bricks, 2x2x2 points for the stiffness), steel, free.
2. Outside: a sphere; what the wall pushes out is split into spherical waves. The air inside answers through the slit (Helmholtz): below its
   resonance it flows out again what the wall pushes in.
3. The blow: ball and wall joined by a Hertz contact, with all vibrations up to 60 kHz. The wall is so thin that it gives way: this, not the
   hardness of the steel, makes the blow about 0.1 ms long.
"""
import sys
import numpy as np, scipy.sparse as sp
from scipy.sparse.linalg import eigsh
from scipy.special import spherical_jn, spherical_yn, lpmv, factorial
sys.path.insert(0, __file__.rsplit('/', 1)[0])
from wb_modes import shape, XI

C0, RHO0 = 343.0, 1.204
E, NU, RHO = 200e9, .29, 7850.0     # mild steel
R = 0.0147                          # middle of the wall: 30 mm across, from the maker's photograph (335 mm long in all)
T = 0.00049                         # wall: not published; set by the recording's pitches
SLIT, CUT = 0.0018, 76.0            # width of the slit, its end (degrees from the top): photograph, then set by the pitches
FLAT = 0.2                          # the slit half is flatter than a sphere by this share: set by the pitches (the photograph shows it too)
HOLE = 0.002                        # radius of the rivet hole
TIP = 6.0                           # the leaves' points are cut off a little (degrees)
BALL = 0.004                        # radius of the ball: not published, usual for bells of this size
NTH, NPH = 20, 8                    # places of contact in the table: from top to bottom, across a quarter
FMAX = 20500.0
# where the recording has these vibrations (Hz), by order of frequency (0 = not found there: as computed)
HEARD = [1570, 1637, 2590, 2590, 0, 5860, 6100, 6100, 6850, 9330, 10540, 10540, 11100, 16900, 17300, 17300, 18200]


class Bell:
    def __init__(s, na=4, nt1=7, nt2=9):
        s0 = SLIT / 2 / R; c = np.radians(CUT); top = np.sin(np.pi / 4 - np.radians(TIP)); s.c = c
        s.pe = lambda th: np.arcsin(np.minimum(s0 / np.sin(np.minimum(th, c)), top))       # angle of the slit's edge
        s.ths = np.r_[np.linspace(np.arcsin(s0 / top), c, 2 * nt1 + 1), np.linspace(c, np.pi - HOLE / R, 2 * nt2 + 1)[1:]]
        s.na, s.nq = na, na + 1; n = 8 * s.nq; s.ids, P = {}, []
        def phi(j, th):
            q, r = divmod(j, 2 * s.nq); e = s.pe(th); return q * np.pi / 2 + (e + (np.pi / 2 - 2 * e) * r / (2 * na) if r <= 2 * na else np.pi / 2 - e + 2 * e * (r - 2 * na) / 2)
        def node(i, j, k):
            j %= n; key = (i, j, k)
            if key not in s.ids:
                th, r = s.ths[i], R + T * (k - 1) / 2; f = phi(j, th); s.ids[key] = len(P); P.append((r * np.sin(th) * np.cos(f), r * np.sin(th) * np.sin(f), r * np.cos(th) * (1 - FLAT * (th < np.pi / 2))))
            return s.ids[key]
        s.el = [[node(2 * i + 1 + int(q[0]), 2 * j + 1 + int(q[1]), 1 + int(q[2])) for q in XI] for i in range(nt1 + nt2) for j in range(4 * s.nq) if i >= nt1 or j % s.nq != na]
        s.P = P = np.array(P); X = P[np.array(s.el)]; ne = len(s.el)
        lam, mu = E * NU / (1 + NU) / (1 - 2 * NU), E / 2 / (1 + NU); C = np.diag([2 * mu] * 3 + [mu] * 3); C[:3, :3] += lam
        ke, me = np.zeros((ne, 60, 60)), np.zeros((ne, 60, 60))
        for points in (2, 3):
            g, w = np.polynomial.legendre.leggauss(points)
            for a, u in zip(g, w):
                for b, v in zip(g, w):
                    for d, t in zip(g, w):
                        N, Dn = shape(np.array([a, b, d])); J = np.einsum('ai,eaj->eij', Dn, X); det = np.abs(np.linalg.det(J)); W = u * v * t * det
                        if points == 3: NN = np.kron(N, np.eye(3)); me += W[:, None, None] * RHO * (NN.T @ NN); continue
                        D = np.einsum('ai,eji->eaj', Dn, np.linalg.inv(J)); B = np.zeros((ne, 6, 60))
                        for r, c_, q in ((0, 0, 0), (1, 1, 1), (2, 2, 2), (3, 1, 2), (3, 2, 1), (4, 0, 2), (4, 2, 0), (5, 0, 1), (5, 1, 0)): B[:, r, c_::3] = D[:, :, q]
                        ke += np.einsum('e,eki,kl,elj->eij', W, B, C, B, optimize=True)
        dof = (3 * np.array(s.el)[:, :, None] + np.arange(3)).reshape(ne, 60); ij = (np.repeat(dof, 60, axis=1).ravel(), np.tile(dof, (1, 60)).ravel()); m = 3 * len(P)
        s.K = sp.csc_matrix((ke.ravel(), ij), shape=(m, m)); s.M = sp.csc_matrix((me.ravel(), ij), shape=(m, m)); s.mass = s.M[0::3, 0::3].sum()

    def modes(s, k):
        w2, V = eigsh(s.K, k=k, M=s.M, sigma=-(2 * np.pi * 500) ** 2, which='LM', v0=np.ones(s.K.shape[0])); o = np.argsort(w2); return np.sqrt(np.maximum(w2[o], 0)) / 2 / np.pi, V[:, o]

    def inside(s, V):
        """outward motion of the inner wall at the table's places: [theta][phi over all four quarters][mode]"""
        out = np.zeros((NTH, 4 * NPH, V.shape[1])); rad = lambda i, j: (s.P[s.ids[(i, j % (8 * s.nq), 0)]] / np.linalg.norm(s.P[s.ids[(i, j % (8 * s.nq), 0)]])) @ V[3 * s.ids[(i, j % (8 * s.nq), 0)]:][:3]
        for a in range(NTH):
            th = np.clip((a + .5) * np.pi / NTH, s.ths[0], s.ths[-1]); i = int(np.argmin(np.abs(s.ths[::2] - th))) * 2; e = s.pe(th)
            for q in range(4):
                for b in range(NPH):
                    f = np.clip(((b + .5) / NPH * np.pi / 2 - e) / (np.pi / 2 - 2 * e), 0, 1) * s.na; j = min(int(f), s.na - 1); x = f - j; j0 = 2 * (q * s.nq + j); out[a, q * NPH + b] = (1 - x) * rad(i, j0) + x * rad(i, j0 + 2)
        return out

    def outer(s):
        g, w = np.polynomial.legendre.leggauss(3)
        for e in s.el:
            X = s.P[e]
            for a, u in zip(g, w):
                for b, v in zip(g, w):
                    N, Dn = shape(np.array([a, b, 1.0])); t = Dn.T @ X; c = np.cross(t[0], t[1]) * u * v; x = N @ X; yield x, c * np.sign(c @ x), e, N


LM = [(l, m) for l in range(0, 8) for m in range(-l, l + 1)]
def Y(l, m, ct, ph): a = abs(m); return np.sqrt((2 * l + 1) * factorial(l - a) / factorial(l + a) * (2 if a else 1)) * lpmv(a, l, ct) * (np.cos(a * ph) if m >= 0 else np.sin(a * ph))
def dh(l, x): return spherical_jn(l, x, True) - 1j * spherical_yn(l, x, True)
def h(l, x): return spherical_jn(l, x) - 1j * spherical_yn(l, x)

VOLUME = 4 / 3 * np.pi * R ** 3 * (1 - FLAT / 2)
AREA = 2 * SLIT * 2 * np.radians(CUT) * R
END = T + 2 * SLIT / np.pi * np.log(4 * R / SLIT)          # the slit's end correction, both sides
HELM = C0 / 2 / np.pi * np.sqrt(AREA / VOLUME / END)


def sound(b, f, V):
    """per mode: mean pressure at 1 m (rms over the directions) per unit velocity of the mode; power lost (1/s, amplitude)"""
    src = np.zeros((len(LM), len(f)))
    for x, a, e, N in b.outer():
        u = sum(N @ V[3 * np.array(e) + q] * a[q] for q in range(3)); r = np.linalg.norm(x); y = np.array([Y(l, m, x[2] / r, np.arctan2(x[1], x[0])) for l, m in LM]); src += y[:, None] * u
    p, g = [], []
    for i, q in enumerate(f):
        k = 2 * np.pi * q / C0; s = src[:, i].astype(complex); x = q / HELM; s[0] -= s[0] / (1 - x * x + 1j * x / 8)        # what flows through the slit
        p2 = sum(abs(RHO0 * C0 * z / (4 * np.pi * R * R) / dh(l, k * R)) ** 2 / k ** 2 for (l, m), z in zip(LM, s)); p.append(np.sqrt(p2)); g.append(p2 * 4 * np.pi / RHO0 / C0 / 2)
    return np.array(p), np.array(g)


def blow(b, f, V, v, places, loss=100.0):
    """the ball meets the wall at v: force over time -> share of the speed given back, shape of the force at the modes' frequencies"""
    m = 4 / 3 * np.pi * BALL ** 3 * RHO; dt = 2e-7; n = 3000; w = 2 * np.pi * f; back, spec = [], []
    Es = E / (1 - NU ** 2) / 2; k = 4 / 3 * Es * np.sqrt(1 / (1 / BALL - 1 / (R - T / 2)))
    al = b.inside(V)
    for a, c in places:
        u = al[a, c]; z = np.zeros((2, len(f))); x, s = 0.0, v; F = np.zeros(n)
        for i in range(n):
            d = x - u @ z[0]; q = k * max(d, 0) ** 1.5; F[i] = q; s -= q / m * dt; x += s * dt; z[1] += (u * q - w * w * z[0]) * dt; z[0] += z[1] * dt
            if q == 0 and i > 50 and s < u @ z[1] - 1e-3 * v and x < u @ z[0] and i > 1500: break
        back.append(-s / v); J = F.sum() * dt; t = np.arange(n) * dt; spec.append(np.abs((F[None] * np.exp(-1j * w[:18, None] * t)).sum(1) * dt) / J)
    return np.array(back), np.array(spec)


def solve(na=4, nt1=7, nt2=9, k=110):
    b = Bell(na, nt1, nt2); f, V = b.modes(k); return b, f, V

if __name__ == '__main__' and sys.argv[1:] in (['show'], ['write']):
    b, f, V = solve(); el = f > 100; fe, Ve = f[el], V[:, el]; keep = fe < FMAX; p, g = sound(b, fe[keep], Ve[:, keep])
    print(f'bell {b.mass * 1e3:.1f} g, ball {4 / 3 * np.pi * BALL ** 3 * RHO * 1e3:.2f} g, air inside {HELM:.0f} Hz, highest vibration kept for the blow {f[-1]:.0f} Hz')
    al = b.inside(Ve[:, keep])
    H = []
    for v in (.05, .3, 1.0):
        back, sp_ = blow(b, f, V, v, [(a, c) for a in (3, 6, 9, 11, 14, 17) for c in (1, 3)]); print(f'blow at {v} m/s: given back', back.round(2)); s = np.sqrt((sp_[:, :] ** 2).mean(0)); H.append(s); print('   force at the frequencies', s.round(2))
    H = np.interp(fe[keep], f[:18][f[:18] > 100], H[1][f[:18] > 100])
    for i, q in enumerate(fe[keep]): print(f'  {q:7.0f} Hz (heard {HEARD[i] if i < len(HEARD) else 0}) sound {p[i]:.3f} Pa per m/s, radiated loss {g[i]:.1f} /s, wall rms {np.sqrt((al[..., i] ** 2).mean()):.1f}, share of blow {H[i]:.2f}')
    if sys.argv[1] == 'show':
        q = solve(6, 10, 12, 30)[1]; q = q[q > 100]; print('finer mesh:', q[q < FMAX].round())
    else:
        n = len(HEARD); back = blow(b, f, V, .3, [(a, c) for a in range(NTH) for c in (1, 3)])[0].reshape(NTH, 2).mean(1).clip(0)
        with open('src/sleigh_table.rs', 'w') as o:
            o.write(f'// Generated by analysis/sb_modes.py. Do not edit.\n\npub const MODES: usize = {n};\n/// places of contact: from the slit\'s crossing to the strap, across all four leaves\npub const NTH: usize = {NTH};\npub const NPH: usize = {4 * NPH};\n')
            o.write(f'/// radius in which the ball\'s centre moves, of the ball, of the bell\'s wall (m); end of the slit (radians from its crossing), half its width (m)\npub const ROOM: f64 = {R - T / 2 - BALL:.6f};\npub const BALL: f64 = {BALL};\npub const WALL: f64 = {R};\npub const CUT: f64 = {np.radians(CUT):.4f};\npub const HALF_SLIT: f64 = {SLIT / 2};\n/// mass of the ball, of the bell (kg)\npub const BALL_MASS: f64 = {4 / 3 * np.pi * BALL ** 3 * RHO:.6f};\npub const BELL_MASS: f64 = {b.mass:.6f};\n')
            o.write('/// A vibration of the bell. f: Hz (as heard in the recording, `computed` from the shape), g: loss by the sound sent out (1/s, amplitude), p: sound at 1 m (Pa, rms over the\n/// directions) per unit velocity of the mode, h: share of the blow\'s impulse that reaches it (the blow is not infinitely short)\npub struct Mode { pub f: f64, pub computed: f64, pub g: f64, pub p: f64, pub h: f64 }\npub static BELL: [Mode; MODES] = [\n')
            for i in range(n): o.write(f'    Mode {{ f: {HEARD[i] or fe[i]:.1f}, computed: {fe[i]:.1f}, g: {g[i]:.2f}, p: {p[i]:.4f}, h: {H[i]:.3f} }},\n')
            o.write('];\n/// outward motion of the wall (unit modal mass, kg^-1/2) at each place of contact, for each vibration\npub static AT: [[[f32; MODES]; NPH]; NTH] = [\n')
            for r in al: o.write('    [' + ', '.join('[' + ', '.join(f'{x:.1f}' for x in c[:n]) + ']' for c in r) + '],\n')
            o.write(f'];\n/// share of its speed the ball gets back from the wall, by place from the slit\'s crossing to the strap\npub static BACK: [f64; NTH] = [{", ".join(f"{x:.3f}" for x in back)}];\n')
