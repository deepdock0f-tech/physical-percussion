"""
Snare drum: coupled modes of the batter head + the snare (carry) head + the air inside the shell and outside.
The same zero-fit air model as analysis/gc_modes.py (docs/GRAN_CASSA.md §2; its functions are reused), with a
different mass per area on each head (the snare head is much thinner: 3 mil against 10 mil). docs/SNARE.md §2.

    python3 analysis/sd_modes.py explore Tb Tc size        low modes of one size (size: 5in, 6.5in, piccolo)
    python3 analysis/sd_modes.py check                     tensions from the tunings, lowest mode of each size
    python3 analysis/sd_modes.py write                     -> analysis/sd_modes.json, src/snare_table.rs
"""
import json, sys, os
import numpy as np
from scipy.linalg import eigh
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gc_modes as G

RHO, C = G.RHO, G.C
NB = G.NB
M_MAX = 10
N_TRACK = 6
# Heads (class A, product data): batter = 10 mil Mylar with a coating (Remo Ambassador coated), snare side = 3 mil
# Mylar (Ambassador / Evans Hazy 300). The coating's mass is a guess (D).
H_B, H_C = 0.254e-3, 0.0762e-3
SIGMA_B = 1380.0 * H_B + 0.025
SIGMA_C = 1380.0 * H_C
A = 0.1778  # 14" head, radius (m); the piccolo of the references is 13" (owner 2026-12-20)
A13 = 0.1651
# the exterior air matrices are interpolated on a log grid in frequency: the snare's range
G.F_GRID = np.geomspace(30.0, 12000.0, 160)
_CACHE = {}
def setup(a, m, L):
    key = (a, m, L)
    if key not in _CACHE:
        P = G.setup(a, m, L)
        fn = f"/tmp/sd_ext_{a}_{m}.npy"       # the exterior grid depends on a and m only
        if os.path.exists(fn): P['grid'] = [tuple(x) for x in np.load(fn)]
        else: G.ext_grid(P); np.save(fn, np.array([np.array(g) for g in P['grid']]))
        _CACHE[key] = P
    return _CACHE[key]
# Tuning (class A: the maker's stated tuning of the reference drums, Black Swamp Percussion): the note of each head
# is taken as its own (1,1) frequency in vacuo, f11 = (3.8317 / 2 pi a) sqrt(T / sigma). This choice is checked, not
# fitted: with it the lowest coupled mode lands within 1-4 % of the strongest peak of each reference (docs/SNARE.md §3).
# (name, radius m, shell depth m, batter note Hz, snare-head note Hz); sizes in the order of the slot presets (kind.rs).
# Sizes of the reference drums from the owner (2026-12-20): 14" x 5", 14" x 6.5", piccolo 13" x 3.5"
SIZES = [
    ("5in", A, 0.127, 466.16, 659.26),        # 14" x 5":   B-flat on top, E on the bottom
    ("6.5in", A, 0.165, 440.00, 622.25),      # 14" x 6.5": A on top, E-flat on the bottom
    ("piccolo", A13, 0.0889, 523.25, 739.99), # 13" x 3.5": C on top, F-sharp on the bottom
]
def tension(f11, sigma, a=A):
    return sigma * (2 * np.pi * f11 * a / 3.8317) ** 2

def solve_m(a, m, L, Tb, Tc, ntrack=2 * N_TRACK, iters=40):
    P = setup(a, m, L); kk = (P['j'] / a) ** 2
    K = np.diag(np.r_[Tb * kk, Tc * kk]); S = np.diag(np.r_[np.full(NB, SIGMA_B), np.full(NB, SIGMA_C)])
    out = []
    w0 = np.sort(np.r_[np.sqrt(Tb / SIGMA_B) * P['j'] / a, np.sqrt(Tc / SIGMA_C) * P['j'] / a])
    for n in range(ntrack):
        w = 0.7 * w0[n]
        for it in range(iters):
            Mp, Mn, Rr = G.air(P, w / C); M = S + Mp
            ev, V = eigh(K - w * w * Mn, M); idx = np.argsort(ev); ev = ev[idx]; V = V[:, idx]
            w_new = np.sqrt(max(ev[n], 1e-9))
            if abs(w_new - w) < 1e-7 * w: w = w_new; break
            w = 0.5 * w + 0.5 * w_new
        v = V[:, n] / np.sqrt(V[:, n] @ M @ V[:, n])
        gam = w * (v @ Rr @ v) / 2.0
        eb = float(v[:NB] @ v[:NB]) * SIGMA_B; ec = float(v[NB:] @ v[NB:]) * SIGMA_C
        out.append(dict(m=m, f=w / (2 * np.pi), gamma_rad=float(gam), cb=v[:NB].tolist(), cc=v[NB:].tolist(),
                        share_b=eb / (eb + ec), it=it))
    return out

def explore(Tb, Tc, L, mmax=4, ntrack=6):
    print(f"a {A}, L {L}, sigma_b {SIGMA_B:.3f} sigma_c {SIGMA_C:.3f}, Tb {Tb:.0f} Tc {Tc:.0f}; in vacuo f01_b "
          f"{np.sqrt(Tb/SIGMA_B)*2.405/A/2/np.pi:.1f}, f01_c {np.sqrt(Tc/SIGMA_C)*2.405/A/2/np.pi:.1f} Hz")
    res = []
    for m in range(0, mmax + 1):
        for d in solve_m(A, m, L, Tb, Tc, ntrack=ntrack):
            res.append(d)
    for d in sorted(res, key=lambda d: d['f']):
        print(f"  m={d['m']}  f {d['f']:7.1f}  T60_rad {6.91/max(d['gamma_rad'],1e-9):6.2f} s  batter share {d['share_b']:.2f}  sign {np.sign(d['cb'][0]*d['cc'][0]):+.0f}")
    return res

def one_size(name):
    _, a, L, fb, fc = next(s for s in SIZES if s[0] == name)
    Tb, Tc = tension(fb, SIGMA_B, a), tension(fc, SIGMA_C, a)
    modes = []
    for m in range(M_MAX + 1):
        modes += solve_m(a, m, L, Tb, Tc)
    return dict(name=name, radius=a, depth=L, T_batter=float(Tb), T_carry=float(Tc), note_b=fb, note_c=fc, modes=modes)

def write():
    out = dict(sigma_b=SIGMA_B, sigma_c=SIGMA_C, h_b=H_B, h_c=H_C, nb=NB, m_max=M_MAX, sizes=[one_size(s[0]) for s in SIZES])
    for sz in out['sizes']:
        for md in sz['modes']:
            md['f'] = round(float(md['f']), 6); md['gamma_rad'] = float(f"{md['gamma_rad']:.6g}")
            md['cb'] = [float(f"{x:.7g}") for x in md['cb']]; md['cc'] = [float(f"{x:.7g}") for x in md['cc']]
            md['share_b'] = round(md['share_b'], 4); md.pop('it', None)
    here = os.path.dirname(os.path.abspath(__file__))
    json.dump(out, open(os.path.join(here, "sd_modes.json"), "w"), indent=0)
    with open(os.path.join(here, "..", "src", "snare_table.rs"), "w") as f:
        f.write("//! GENERATED by analysis/sd_modes.py (python3 analysis/sd_modes.py write) — do not edit.\n")
        f.write("//! Coupled modes of the snare drum (batter head + snare head + the air inside and outside), for m = 0..=M_MAX\n")
        f.write("//! (cos part; the sin part of m >= 1 is the same). Each mode has unit modal mass (kg): `cb` / `cc` are its\n")
        f.write("//! coefficients on the orthonormal disc functions N_j J_m(z_mj r/a) of the batter / snare head. docs/SNARE.md §2.\n\n")
        f.write(f"pub const NB: usize = {NB};\npub const M_MAX: usize = {M_MAX};\n\n")
        f.write("pub struct TabMode { pub m: u8, pub f: f64, pub gamma_rad: f64, pub share_b: f64, pub cb: [f64; NB], pub cc: [f64; NB] }\n")
        f.write("pub struct TabSize { pub radius: f64, pub depth: f64, pub t_batter: f64, pub t_carry: f64, pub sigma_b: f64, pub sigma_c: f64, pub h_b: f64, pub h_c: f64, pub modes: &'static [TabMode] }\n\n")
        f.write(f"pub const SIZES: [TabSize; {len(out['sizes'])}] = [\n")
        fmt = lambda v: "[" + ", ".join(f"{x:e}" for x in v) + "]"
        for sz in out['sizes']:
            f.write(f"    // {sz['name']}: batter {sz['note_b']} Hz, snare head {sz['note_c']} Hz (their (1,1) in vacuo)\n")
            f.write(f"    TabSize {{ radius: {sz['radius']!r}, depth: {sz['depth']!r}, t_batter: {sz['T_batter']!r}, t_carry: {sz['T_carry']!r}, sigma_b: {SIGMA_B!r}, sigma_c: {SIGMA_C!r}, h_b: {H_B!r}, h_c: {H_C!r}, modes: &[\n")
            for md in sz['modes']:
                f.write(f"        TabMode {{ m: {md['m']}, f: {md['f']!r}, gamma_rad: {md['gamma_rad']!r}, share_b: {md['share_b']!r}, cb: {fmt(md['cb'])}, cc: {fmt(md['cc'])} }},\n")
            f.write("    ] },\n")
        f.write("];\n")

if __name__ == "__main__" and sys.argv[1] == "explore":
    explore(float(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]))
if __name__ == "__main__" and sys.argv[1] == "check":
    for name, a, L, fb, fc in SIZES:
        Tb, Tc = tension(fb, SIGMA_B, a), tension(fc, SIGMA_C, a)
        f0 = min(d['f'] for d in solve_m(a, 0, L, Tb, Tc, ntrack=1))
        print(f"{name}: T_b {Tb:.0f} N/m, T_c {Tc:.0f} N/m, lowest mode {f0:.1f} Hz")
if __name__ == "__main__" and sys.argv[1] == "write":
    write()

if __name__ == "__main__" and sys.argv[1] == "ext":
    setup(float(sys.argv[3]) if len(sys.argv) > 3 else A, int(sys.argv[2]), 0.127)
