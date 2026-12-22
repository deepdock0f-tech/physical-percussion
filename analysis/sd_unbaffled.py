"""
Snare drum: far field of each coupled mode from the drum as it is (two heads on a closed rigid shell in free air), against
the baffled-head far field that src/snare.rs uses (each head's Rayleigh integral, the snare head's sound delayed by
L cos(theta)). Method of fundamental solutions: ring sources (cos m phi) inside the shell, fitted by least squares to
the heads' normal velocity (shell: 0) at points on the surface. docs/SNARE.md §7.13.

    python3 analysis/sd_unbaffled.py check            tests (a baffled-like case, low ka limit)
    python3 analysis/sd_unbaffled.py ratio SIZE       per mode: |free| / |baffled| at 0..90 deg (dB)
    python3 analysis/sd_unbaffled.py write            -> src/snare_free_table.rs (every size, every table mode)
"""
import json, sys, os
import numpy as np
from scipy.special import jv, jn_zeros

C = 343.0
NQ = 256
PH = (np.arange(NQ) + 0.5) / NQ * 2 * np.pi

def surface(a, L, n_disc=100, n_side=50):
    """points (r, z, nr, nz, part) with part 0 = batter (z = 0), 1 = shell, 2 = snare head (z = -L)"""
    pts = []
    rr = (np.arange(n_disc) + 0.5) / n_disc * a
    for r in rr: pts.append((r, 0.0, 0.0, 1.0, 0))
    for z in -(np.arange(n_side) + 0.5) / n_side * L: pts.append((a, z, 1.0, 0.0, 1))
    for r in rr: pts.append((r, -L, 0.0, -1.0, 2))
    return np.array(pts)

def sources(a, L, n=140, inset=0.06):
    """ring sources on a contour inside the shell (a rounded rectangle, inset by inset * min(a, L/2))"""
    d = inset * min(a, L / 2)
    ra, z0, z1 = a - d, -d, -L + d
    per = 2 * (ra - d) + (z0 - z1)
    s = (np.arange(n) + 0.5) / n * per
    out = []
    for t in s:
        if t < ra - d: out.append((d + t, z0))
        elif t < ra - d + (z0 - z1): out.append((ra, z0 - (t - (ra - d))))
        else: out.append((ra - (t - (ra - d) - (z0 - z1)), z1))
    return np.array(out)

def dGdn(m, k, P, S):
    """normal derivative at the points P of the ring sources S (density cos m phi')"""
    r, z, nr, nz = P[:, 0:1, None], P[:, 1:2, None], P[:, 2:3, None], P[:, 3:4, None]
    rs, zs = S[None, :, 0:1], S[None, :, 1:2]
    c = np.cos(PH)[None, None, :]
    R = np.sqrt(r * r + rs * rs - 2 * r * rs * c + (z - zs) ** 2)
    g = np.exp(1j * k * R) * (1j * k * R - 1) / (4 * np.pi * R ** 3)   # dG/dR / R
    dn = g * (nr * (r - rs * c) + nz * (z - zs))
    return (dn * np.cos(m * PH)[None, None, :]).sum(-1) * (2 * np.pi / NQ)

def far_ring(m, k, S, th):
    """far field (without e^{ikR}/R) of the ring sources toward theta (phi = 0)"""
    st, ct = np.sin(th)[:, None], np.cos(th)[:, None]
    return (2 * np.pi * (-1j) ** m / (4 * np.pi)) * jv(m, k * S[None, :, 0] * st) * np.exp(-1j * k * S[None, :, 1] * ct)

def far_free(m, k, a, L, vb, vc, th, **kw):
    """vb, vc: normal (outward) velocity of each head as functions of r. Returns the far field and the fit residual"""
    P = surface(a, L, **{x: kw[x] for x in kw if x.startswith('n_')}); S = sources(a, L)
    A = dGdn(m, k, P, S)
    v = np.where(P[:, 4] == 0, vb(P[:, 0]), np.where(P[:, 4] == 2, vc(P[:, 0]), 0.0)).astype(complex)
    w = np.where(P[:, 4] == 1, L / len(P[P[:, 4] == 1]), a / len(P[P[:, 4] == 0]) * 2 * np.pi * P[:, 0]) ** 0.5
    rhs = 1j * k * v   # dp/dn = i w rho v; the common factor i w rho / k ... kept as i k (rho c = 1)
    Aw, bw = A * w[:, None], rhs * w
    U, s, Vh = np.linalg.svd(Aw, full_matrices=False)
    keep = s > s[0] * 1e-10
    x = (Vh[keep].conj().T @ ((U[:, keep].conj().T @ bw) / s[keep]))
    res = np.linalg.norm(Aw @ x - bw) / np.linalg.norm(bw)
    return far_ring(m, k, S, th) @ x, res

def far_baffled(m, k, a, L, vb, vc, th, nr=400):
    """as src/snare.rs: each head's Rayleigh far field (2 G), the snare head's delayed by L cos(theta)"""
    r = (np.arange(nr) + 0.5) / nr * a; dr = a / nr
    st, ct = np.sin(th), np.cos(th)
    H = lambda v: (2 * np.pi * (-1j) ** m / (4 * np.pi)) * 2 * (v(r)[None, :] * jv(m, k * r[None, :] * st[:, None]) * r).sum(1) * dr
    rhs = -1j * k   # p = -i w rho ∫ 2 G v  (with rho c = 1, per k): sign as far_free's convention
    return (H(vb) + np.exp(1j * k * L * ct) * H(vc)) * (-rhs) * (-1)

def power_ratio(m, k, a, L, vb, vc, nth=181, nr=400):
    """radiated power of the drum in free air over the power the model's resistance gives (gamma_rad of
    src/snare_table.rs, analysis/gc_modes.py air()): for m >= 1 each head into its own baffled half space; for m = 0
    half of that plus the mutual term sinc(kL). Same far-field normalisation for both (the phi integral cancels)."""
    th = np.linspace(0, np.pi, nth); wt = np.sin(th) * (th[1] - th[0]); wt[0] = wt[-1] = 0.0
    pf, res = far_free(m, k, a, L, vb, vc, th)
    Pf = float((np.abs(pf) ** 2 * wt).sum())
    h = th[th <= np.pi / 2 + 1e-12]; wh = np.sin(h) * (h[1] - h[0]); wh[-1] *= 0.5
    r = (np.arange(nr) + 0.5) / nr * a; dr = a / nr
    H = lambda v: 2 * (v(r)[None, :] * jv(m, k * r[None, :] * np.sin(h)[:, None]) * r).sum(1) * dr * (k / 2)
    hb, hc = H(vb), H(vc)
    Pb, Pc, X = float((np.abs(hb) ** 2 * wh).sum()), float((np.abs(hc) ** 2 * wh).sum()), float((np.real(hb * np.conj(hc)) * wh).sum())
    if m == 0:
        kl = k * L; Pm = 0.5 * (Pb + Pc) + (np.sin(kl) / kl) * X
    else:
        Pm = Pb + Pc
    return Pf / max(Pm, 1e-300), res

def check():
    a, L = 0.1778, 0.127
    th = np.radians([0.0, 15.0, 30.0, 60.0])
    for f in (100.0, 500.0, 2000.0):
        k = 2 * np.pi * f / C
        z = jn_zeros(0, 1)[0]
        vb = lambda r: jv(0, z * r / a); vc = lambda r: 0 * r
        pf, res = far_free(0, k, a, L, vb, vc, th); pb = far_baffled(0, k, a, L, vb, vc, th)
        print(f"(0,1) batter only, {f:5.0f} Hz ka {k*a:4.2f}: |free|/|baffled| dB", np.round(20 * np.log10(np.abs(pf) / np.abs(pb)), 1), f"res {res:.1e}")

def shape(md, key, m, a):
    z = jn_zeros(m, len(md[key])) if m > 0 else jn_zeros(0, len(md[key]))
    lam = 2 * np.pi if m == 0 else np.pi
    nj = 1 / np.sqrt(lam * a * a / 2 * jv(m + 1, z) ** 2)
    c = np.array(md[key])
    return lambda r: (c[None, :] * nj[None, :] * jv(m, z[None, :] * np.asarray(r)[:, None] / a)).sum(1)

def ratio(size, fmax=3000.0, out=None):
    d = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sd_modes.json')))
    sz = [s for s in d['sizes'] if s['name'] == size][0]
    a, L = sz['radius'], sz['depth']
    th = np.radians(np.arange(0, 91, 15.0))
    rows = []
    for md in sz['modes']:
        if md['f'] > fmax: continue
        m = md['m']; k = 2 * np.pi * md['f'] / C
        vb, vc = shape(md, 'cb', m, a), shape(md, 'cc', m, a)
        pf, res = far_free(m, k, a, L, vb, vc, th); pb = far_baffled(m, k, a, L, vb, vc, th)
        rows.append(dict(m=m, f=md['f'], res=res, free=np.abs(pf).tolist(), baffled=np.abs(pb).tolist()))
        print(f"m{m} {md['f']:7.1f} Hz res {res:.1e}  dB", ' '.join(f"{v:+5.1f}" for v in 20 * np.log10(np.abs(pf) / np.abs(pb))))
    if out: json.dump(dict(size=size, theta_deg=list(np.degrees(th)), modes=rows), open(out, 'w'))
    return rows

def write():
    here = os.path.dirname(os.path.abspath(__file__))
    d = json.load(open(os.path.join(here, 'sd_modes.json')))
    with open(os.path.join(here, '..', 'src', 'snare_free_table.rs'), 'w') as f:
        f.write("//! GENERATED by analysis/sd_unbaffled.py (python3 analysis/sd_unbaffled.py write) — do not edit.\n")
        f.write("//! Far field of each coupled mode of src/snare_table.rs from the drum in free air (two heads on a closed rigid shell)\n")
        f.write("//! over the baffled-head far field of src/snare.rs, |free| / |baffled|, toward theta = 0, 15, .., 90 degrees from the\n")
        f.write("//! batter head's axis (theta = 0 for m >= 1: the 15 degree value; both are 0 there). docs/SNARE.md §7.13.\n\n")
        f.write("pub const THETA_STEP_DEG: f64 = 15.0;\n\n")
        f.write("pub const FREE: [&[[f64; 7]]; 3] = [\n")
        for sz in d['sizes']:
            rows = ratio(sz['name'], fmax=1e9)
            f.write(f"    // {sz['name']}\n    &[\n")
            for r in rows:
                v = np.array(r['free']) / np.maximum(np.array(r['baffled']), 1e-300)
                if r['m'] > 0: v[0] = v[1]
                v = np.clip(np.nan_to_num(v, nan=1.0), 1e-3, 1e3)
                f.write("        [" + ", ".join(f"{x:.5g}" for x in v) + f"], // m{r['m']} {r['f']:.1f} Hz\n")
            f.write("    ],\n")
        f.write("];\n\n")
        f.write("/// radiated power of each mode from the drum in free air over the power that its `gamma_rad` stands for (modes above\n")
        f.write("/// 3 kHz: 1). docs/SNARE.md §7.16\n")
        f.write("pub const POWER: [&[f64]; 3] = [\n")
        for sz in d['sizes']:
            a, L = sz['radius'], sz['depth']
            f.write(f"    // {sz['name']}\n    &[")
            vals = []
            for md in sz['modes']:
                if md['f'] > 3000.0: vals.append(1.0); continue
                m = md['m']; k = 2 * np.pi * md['f'] / C
                q, _ = power_ratio(m, k, a, L, shape(md, 'cb', m, a), shape(md, 'cc', m, a))
                vals.append(float(np.clip(np.nan_to_num(q, nan=1.0), 1e-3, 1e3)))
                print(sz['name'], f"m{m} {md['f']:7.1f} Hz power free/model {10*np.log10(vals[-1]):+5.1f} dB")
            f.write(", ".join((f"{x:.5g}" if "." in f"{x:.5g}" or "e" in f"{x:.5g}" else f"{x:.5g}.0") for x in vals) + "],\n")
        f.write("];\n")

if __name__ == '__main__':
    if sys.argv[1] == 'check': check()
    elif sys.argv[1] == 'write': write()
    elif sys.argv[1] == 'power':
        d = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sd_modes.json')))
        sz = [x for x in d['sizes'] if x['name'] == sys.argv[2]][0]
        for md in sz['modes']:
            if md['f'] > float(sys.argv[3] if len(sys.argv) > 3 else 1200): continue
            m = md['m']; k = 2 * np.pi * md['f'] / C
            q, res = power_ratio(m, k, sz['radius'], sz['depth'], shape(md, 'cb', m, sz['radius']), shape(md, 'cc', m, sz['radius']))
            print(f"m{m} {md['f']:7.1f} Hz gamma_rad {md['gamma_rad']:8.3f} /s  power free/model {10*np.log10(q):+5.1f} dB  res {res:.1e}")
    elif sys.argv[1] == 'ratio': ratio(sys.argv[2], out=sys.argv[3] if len(sys.argv) > 3 else None)
