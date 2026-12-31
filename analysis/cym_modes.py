"""
Suspended cymbal: natural modes of a tapered shell of revolution (cup + bow, thin-shell theory), free at the edge and at
the hole, and the sound that each mode radiates in free air. docs/SUSP_CYMBAL.md §2, §3.

    python3 analysis/cym_modes.py list SIZE     the lowest modes, the mass, the number of modes
    python3 analysis/cym_modes.py write         -> src/cymbal_table.rs
    python3 analysis/cym_modes.py piatti        -> src/piatti_table.rs

Shell: conical two-node ring elements, displacements cos/sin(n phi) around, u and v linear and w cubic along the meridian.
Air: the cymbal as a flat, infinitely thin disc without a baffle. The pressure jump is expanded in
(r/a)^n sqrt(1 - r^2/a^2) P_j^(n,1/2)(1 - 2 r^2/a^2), whose Hankel transforms are J_(n+2j+3/2)(ka) / (ka)^(3/2).
"""
import sys, os
import numpy as np
from scipy.linalg import eigh
from scipy.special import jv

C0, RHO0 = 343.0, 1.2
E, NU, RHO = 1.05e11, 0.34, 8600.0     # cast and rolled B20 bronze
FMAX = 19000.0

# radius (m), cup radius, cup height, total height, thickness of the cup and of the edge (m), hole radius
SIZES = {
    '14in': dict(a=0.1778, rc=0.056, hc=0.018, h=0.037, tc=1.00e-3, te=0.65e-3),
    '16in': dict(a=0.2032, rc=0.060, hc=0.019, h=0.042, tc=1.12e-3, te=0.67e-3),
    '18in': dict(a=0.2286, rc=0.064, hc=0.020, h=0.040, tc=1.40e-3, te=0.68e-3),
    '20in': dict(a=0.2540, rc=0.068, hc=0.021, h=0.044, tc=1.50e-3, te=0.76e-3),
}
# the plates of the Piatti (docs/PIATTI.md §2): the same profile, thicker, from the weight of a pair
PIATTI = {
    '18in': dict(SIZES['18in'], tc=1.85e-3, te=0.90e-3),
    '20in': dict(SIZES['20in'], tc=2.30e-3, te=1.20e-3),
    # flatter than the suspended 16": its rings then lie at 410-890 Hz, as strong in the ring of the recorded pair as 440-510 Hz are
    '16in': dict(SIZES['16in'], h=0.036, tc=1.72e-3, te=0.84e-3),
    # the 16" one made smaller, the thickness from the weight of a pair
    '14in': dict(SIZES['14in'], h=0.0315, tc=1.59e-3, te=0.775e-3),
}
HOLE = 0.006
# strike radii of the table, r / a
RADII = np.array([0.20, 0.25, 0.30, 0.35, 0.40, 0.46, 0.52, 0.58, 0.64, 0.70, 0.75, 0.80, 0.84, 0.88, 0.91, 0.94, 0.96, 0.98, 1.00])

def height(s, r):
    """the meridian: a round cup that meets the bow at rc, the bow an arc of a circle"""
    bow = lambda x: (s['h'] - s['hc']) * (1 - (x / s['a']) ** 2)
    cup = s['hc'] * np.where(r < s['rc'], np.cos(np.pi / 2 * np.minimum(r / s['rc'], 1)) ** 1.3, 0.0)
    return bow(r) + cup

def thick(s, r):
    x = np.clip((r - s['rc']) / (s['a'] - s['rc']), 0, 1)
    return s['tc'] + (s['te'] - s['tc']) * x

GP = np.array([-np.sqrt(0.6), 0.0, np.sqrt(0.6)]); GW = np.array([5, 8, 5]) / 9.0

def assemble(s, n, r, z):
    """stiffness and mass for cos(n phi) / sin(n phi); 4 unknowns per node: u_r, v, u_z, slope dw/ds"""
    N = len(r); K = np.zeros((4 * N, 4 * N)); M = np.zeros_like(K)
    dr, dz = np.diff(r), np.diff(z); L = np.hypot(dr, dz); c, sn = dr / L, dz / L
    ne = N - 1
    # local (u, v, w, b) from global (ur, v, uz, b): u = c ur + s uz, w = -s ur + c uz
    T = np.zeros((ne, 8, 8))
    for k in (0, 4):
        T[:, k, k] = c; T[:, k, k + 2] = sn; T[:, k + 1, k + 1] = 1; T[:, k + 2, k] = -sn; T[:, k + 2, k + 2] = c; T[:, k + 3, k + 3] = 1
    Ke = np.zeros((ne, 8, 8)); Me = np.zeros((ne, 8, 8))
    for x, w in zip(GP, GW):
        t = (1 + x) / 2; R = r[:-1] + t * dr; h = thick(s, R); wt = w / 2 * L * R
        Z = np.zeros((ne, 8)); Nu, Nus, Nv, Nvs, Nw, Nws, Nwss = (Z.copy() for _ in range(7))
        Nu[:, 0] = 1 - t; Nu[:, 4] = t; Nus[:, 0] = -1 / L; Nus[:, 4] = 1 / L
        Nv[:, 1] = 1 - t; Nv[:, 5] = t; Nvs[:, 1] = -1 / L; Nvs[:, 5] = 1 / L
        Nw[:, 2] = 1 - 3 * t**2 + 2 * t**3; Nw[:, 6] = 3 * t**2 - 2 * t**3; Nw[:, 3] = L * (t - 2 * t**2 + t**3); Nw[:, 7] = L * (t**3 - t**2)
        Nws[:, 2] = (-6 * t + 6 * t**2) / L; Nws[:, 6] = -Nws[:, 2]; Nws[:, 3] = 1 - 4 * t + 3 * t**2; Nws[:, 7] = 3 * t**2 - 2 * t
        Nwss[:, 2] = (-6 + 12 * t) / L**2; Nwss[:, 6] = -Nwss[:, 2]; Nwss[:, 3] = (-4 + 6 * t) / L; Nwss[:, 7] = (6 * t - 2) / L
        q = lambda a: np.asarray(a)[:, None]
        es = Nus
        et = (n * Nv + q(c) * Nu - q(sn) * Nw) / q(R)
        g = Nvs - (n * Nu + q(c) * Nv) / q(R)
        ks = -Nwss
        kt = n * n * Nw / q(R**2) - q(c) * Nws / q(R) - n * q(sn) * Nv / q(R**2)
        kst = 2 * (n * Nws / q(R) - n * q(c) * Nw / q(R**2)) - 2 * q(sn) * (Nvs / q(R) - q(c) * Nv / q(R**2))
        A = E * h / (1 - NU**2) * wt; D = E * h**3 / 12 / (1 - NU**2) * wt; G = (1 - NU) / 2
        o = lambda a, b, k: np.einsum('e,ei,ej->eij', k, a, b)
        Ke += o(es, es, A) + o(et, et, A) + NU * (o(es, et, A) + o(et, es, A)) + G * o(g, g, A)
        Ke += o(ks, ks, D) + o(kt, kt, D) + NU * (o(ks, kt, D) + o(kt, ks, D)) + G * o(kst, kst, D)
        m = RHO * h * wt
        Me += o(Nu, Nu, m) + o(Nv, Nv, m) + o(Nw, Nw, m)
    Ke = np.einsum('eki,ekl,elj->eij', T, Ke, T); Me = np.einsum('eki,ekl,elj->eij', T, Me, T)
    for e in range(ne):
        i = slice(4 * e, 4 * e + 8); K[i, i] += Ke[e]; M[i, i] += Me[e]
    fac = 2 * np.pi if n == 0 else np.pi
    if n == 0:      # v is a separate, silent family (twisting)
        k = np.setdiff1d(np.arange(4 * N), np.arange(1, 4 * N, 4)); return K[np.ix_(k, k)] * fac, M[np.ix_(k, k)] * fac, k
    return K * fac, M * fac, np.arange(4 * N)

def mesh(s, ne=230):
    # finer where the shell is thin
    x = np.linspace(0, 1, ne + 1); r = HOLE + (s['a'] - HOLE) * x ** 0.93
    return r, height(s, r)

def modes(s, fmax=FMAX, nmax=200, ne=230):
    """[(n, f, w(r))]: modes with mass 1 kg, w the displacement normal to the disc (u_z)"""
    r, z = mesh(s, ne); out = []
    for n in range(nmax):
        K, M, idx = assemble(s, n, r, z)
        lam, V = eigh(K, M, subset_by_value=[-np.inf, (2 * np.pi * fmax) ** 2], driver='gvx')
        full = np.zeros((4 * len(r), len(lam))); full[idx] = V
        k = 0
        for j, l in enumerate(lam):
            f = np.sqrt(max(l, 0)) / 2 / np.pi
            if f < 15: continue            # the rigid motions
            k += 1; out.append((n, f, full[2::4, j]))
        if k == 0 and n > 2: break
    return r, out

def smax(ka): return max(4 * ka, 160.0)

def radiation(n, f, r, w, a, thetas, near=None):
    """the disc in free air moving with the velocity w(r) cos(n phi) at the frequency f: its loss (1/s, unit modal mass),
    the added mass (kg on 1 kg) and the far pressure x distance (Pa m, complex) toward each angle from the axis; with `near` = [(distance from the axis,
    distance in front of the disc), ...] (m) also the pressure itself at these points, times their distance from the centre"""
    om = 2 * np.pi * f; k = om / C0; ka = k * a
    kb = np.sqrt(om * np.sqrt(12 * RHO * (1 - NU**2) / E) / 0.8e-3) * a        # bending waves, about
    J = int(min(8 + 0.75 * max(kb - 0.6 * n, ka), 60)) + 4
    nu = n + 2 * np.arange(J) + 1.5
    # projections b_j = int phi_j w r dr through the transform of w: b = int phi^_j(s) W(s) s ds would need W far out;
    # directly instead, on a fine grid with x = sin(t) (the root at the edge is then smooth)
    t = (np.arange(1200) + 0.5) / 1200 * np.pi / 2; x = np.sin(t); dx = np.cos(t) * np.pi / 2 / 1200
    ww = np.interp(x * a, r, w)
    P = jacobi(n, J, 1 - 2 * x * x)                          # x^n P_j^(n,1/2)(1-2x^2) / c_j
    b = a * a * (P * (np.cos(t) * ww * x * dx)[None, :]).sum(1)
    # A = a / (2 om rho) [ i/(2 nu) + int (S - i s) J J / s^2 ds ]
    q = (np.arange(500) + 0.5) / 500
    s1 = ka * np.sin(q * np.pi / 2); w1 = ka * np.cos(q * np.pi / 2) * np.pi / 2 / 500
    tm = np.arccosh(smax(ka) / ka); m2 = 1500; q = (np.arange(m2) + 0.5) / m2
    s2 = ka * np.cosh(q * tm); w2 = ka * np.sinh(q * tm) * tm / m2
    sv = np.r_[s1, s2]
    g = np.r_[(np.sqrt(ka**2 - s1**2) - 1j * s1) * w1, 1j * (np.sqrt(s2**2 - ka**2) - s2) * w2] / sv**2
    B = jv(nu[:, None], sv[None, :])
    A = a / (2 * om * RHO0) * (np.diag(0.5j / nu) + (B * g) @ B.T)
    c = np.linalg.solve(A, b)
    fac = 2 * np.pi if n == 0 else np.pi
    Z = fac * (c * b).sum()
    out = []
    for th in thetas:
        s = max(ka * np.sin(th), 1e-6)
        out.append(1j * k * np.cos(th) / 2 * (-1j) ** n * a * a * (c * jv(nu, s)).sum() / s ** 1.5)
    if near is not None:
        # half the pressure jump travels or fades away from the disc: 1/2 int S(q) J_n(q rho) e^(i kz z) q dq, q = s / a
        wt = np.r_[w1, w2]; kz = np.r_[np.sqrt(ka**2 - s1**2) + 0j, 1j * np.sqrt(s2**2 - ka**2)] / a
        S = (c @ B) / sv ** 1.5 * sv * wt / 2
        q = [(S * jv(n, sv * rh / a) * np.exp(1j * kz * z)).sum() * np.hypot(rh, z) for rh, z in near]
        return Z.real / 2, -Z.imag / om, np.array(out), np.array(q)
    return Z.real / 2, -Z.imag / om, np.array(out)

def jacobi(n, J, y):
    """x^n P_j^(n,1/2)(y) / c_j, y = 1 - 2 x^2, c_j = sqrt(2) Gamma(j+3/2) / Gamma(j+1)"""
    from scipy.special import gammaln
    x = np.sqrt((1 - y) / 2); al, be = float(n), 0.5
    P = np.zeros((J, len(y))); P[0] = x ** n
    if J > 1: P[1] = x ** n * ((al + 1) + (al + be + 2) * (y - 1) / 2)
    for j in range(2, J):
        s = 2 * j + al + be
        P[j] = ((s - 1) * (s * (s - 2) * y + al * al - be * be) * P[j - 1] - 2 * (j + al - 1) * (j + be - 1) * s * P[j - 2]) / (2 * j * (j + al + be) * (s - 2))
    j = np.arange(J)
    return P / (np.sqrt(2) * np.exp(gammaln(j + 1.5) - gammaln(j + 1)))[:, None]

def mass(s):
    r = np.linspace(HOLE, s['a'], 4000); z = height(s, r)
    ds = np.hypot(np.diff(r), np.diff(z)); m = (r[1:] + r[:-1]) / 2
    return (2 * np.pi * m * ds * thick(s, m) * RHO).sum()

if __name__ == '__main__' and sys.argv[1] == 'list':
    s = dict(SIZES[sys.argv[2]])
    for a in sys.argv[3:]: k, v = a.split('='); s[k] = float(v)
    fm = float(s.pop('fmax', 1500))
    r, md = modes(s, fm)
    print(f"mass {mass(s)*1000:.0f} g; {sum(1 if m[0]==0 else 2 for m in md)} modes below {fm:.0f} Hz")
    for n in range(0, 12):
        print(n, ' '.join(f"{m[1]:.0f}" for m in md if m[0] == n))

def one(job):
    n, f, r, w, a = job
    return radiation(n, f, r, w, a, THETAS)

# toward the listener: angles from the axis over which the level of each mode is averaged (the cymbal lies nearly flat,
# the listener or the microphone looks at it from above the edge)
THETAS = np.radians(np.arange(35.0, 76.0, 5.0))

def table(name, sizes=SIZES):
    from multiprocessing import Pool
    s = sizes[name]; r, md = modes(s)
    with Pool() as p: rad = p.map(one, [(n, f, r, w, s['a']) for n, f, w in md], chunksize=8)
    rows = []
    for (n, f, w), (g, ma, p) in zip(md, rad):
        lv = np.sqrt((abs(p) ** 2).mean()); sg = np.sign((p[len(p) // 2] * 1j ** n).imag) or 1.0
        rows.append(dict(n=n, f=f / np.sqrt(1 + max(ma, 0)), g=max(g, 0.0), p=lv * sg, w=np.interp(RADII * s['a'], r, w), cup=np.interp(0.012, r, w)))
    rows.sort(key=lambda q: q['f'])
    return rows

if __name__ == '__main__' and sys.argv[1] == 'write':
    here = os.path.dirname(os.path.abspath(__file__))
    v = lambda x: (lambda t: t if ('.' in t or 'e' in t) else t + '.0')(f"{x:.4g}")
    with open(os.path.join(here, '..', 'src', 'cymbal_table.rs'), 'w') as o:
        o.write("//! GENERATED by analysis/cym_modes.py (python3 analysis/cym_modes.py write) — do not edit.\n")
        o.write("//! Modes of the suspended cymbals (modal mass 1 kg, free in air). docs/SUSP_CYMBAL.md §2, §3.\n\n")
        o.write(f"/// strike radii of `Mode::w`, r / a\npub const RADII: [f32; {len(RADII)}] = [{', '.join(v(x) for x in RADII)}];\n\n")
        o.write(f"""/// n: nodal diameters (n > 0: a pair, cos and sin); f: Hz in air; g: radiation loss (1/s); p: far pressure x distance per
/// modal velocity (Pa m / (m/s), signed level averaged over 35-75 degrees from the axis); cup: the displacement at the
/// felts; w: the displacement at `RADII` (kg^-1/2)
pub struct Mode {{ pub n: u16, pub f: f32, pub g: f32, pub p: f32, pub cup: f32, pub w: [f32; {len(RADII)}] }}
macro_rules! m {{ ($n:expr, $f:expr, $g:expr, $p:expr, $c:expr, $($w:expr),*) => {{ Mode {{ n: $n, f: $f, g: $g, p: $p, cup: $c, w: [$($w),*] }} }} }}

""")
        for name in SIZES:
            rows = table(name); print(name, len(rows), f"{mass(SIZES[name]):.3f} kg")
            o.write(f"/// {name}: mass (kg), radius (m), modes\npub const M{name[:2]}: (f32, f32, &[Mode]) = ({mass(SIZES[name]):.4f}, {SIZES[name]['a']}, &[\n")
            for q in rows: o.write(f"    m!({q['n']}, {q['f']:.2f}, {v(q['g'])}, {v(q['p'])}, {v(q['cup'])}, {', '.join(v(x) for x in q['w'])}),\n")
            o.write("]);\n")

if __name__ == '__main__' and sys.argv[1] == 'piatti':
    here = os.path.dirname(os.path.abspath(__file__))
    v = lambda x: (lambda t: t if ('.' in t or 'e' in t) else t + '.0')(f"{x:.4g}")
    with open(os.path.join(here, '..', 'src', 'piatti_table.rs'), 'w') as o:
        o.write("//! GENERATED by analysis/cym_modes.py (python3 analysis/cym_modes.py piatti) — do not edit.\n")
        o.write("//! Modes of one plate of the Piatti (as in cymbal_table.rs). docs/PIATTI.md §2.\n\nuse crate::cymbal_table::Mode;\n")
        o.write("macro_rules! m { ($n:expr, $f:expr, $g:expr, $p:expr, $c:expr, $($w:expr),*) => { Mode { n: $n, f: $f, g: $g, p: $p, cup: $c, w: [$($w),*] } } }\n\n")
        for name in PIATTI:
            rows = table(name, PIATTI); print(name, len(rows), f"{mass(PIATTI[name]):.3f} kg")
            o.write(f"/// {name}: mass (kg), radius (m), modes\npub const P{name[:2]}: (f32, f32, &[Mode]) = ({mass(PIATTI[name]):.4f}, {PIATTI[name]['a']}, &[\n")
            for q in rows: o.write(f"    m!({q['n']}, {q['f']:.2f}, {v(q['g'])}, {v(q['p'])}, {v(q['cup'])}, {', '.join(v(x) for x in q['w'])}),\n")
            o.write("]);\n")
