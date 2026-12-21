"""
Tomtom: coupled modes of two heads + the air inside the shell + the air outside, with the zero-fit model of
analysis/gc_modes.py (the Gran Cassa's; docs/TOMTOM.md §2). Only the drum's dimensions, heads and tuning differ.

 Heads: single-ply Mylar 10 mil (Remo Ambassador, the usual tom head; Worland & Boe 2015 used coated Ambassadors on a
 12" tom), the same sigma as gc_modes.py.
 Sizes: diameter as the slot presets (kind.rs); shell depth = a common tom depth for that diameter (class D).
 Tuning (class D): the batter tension is solved so that the lowest coupled mode (the heads moving together, the drum's
 "fundamental pitch") falls on the Tune-Bot tuning guide's fundamental for that size; the resonant head is tuned
 higher, at the guide's "medium resonance" lug ratio (resonant lug / batter lug ≈ 1.43, so tension × 2.04).

    python3 analysis/tom_modes.py fit                 batter tension per size -> /tmp/tom_tension.json
    python3 analysis/tom_modes.py one <size>           all m for one size -> /tmp/tom_<size>.json (uses the fitted tension)
    python3 analysis/tom_modes.py table                all sizes, 4 processes -> /tmp/tom_<size>.json
    python3 analysis/tom_modes.py write                -> analysis/tom_modes.json, src/tomtom_table.rs
"""
import json, sys, os
import numpy as np
from scipy.linalg import eigh
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gc_modes as g

# (name, radius m, shell depth m, target fundamental Hz). Depths: common tom shells 6x5, 8x7, 10x8, 12x9, 14x12, 16x14
# (class D). Fundamentals: the owner's reference recording (a set of toms struck with a snare stick, 2026-12-20; analysis
# only), the lowest strong line 0.4-0.9 s after the stroke (docs/TOMTOM.md §3). The recording is tuned about 1.3 x
# higher than the Tune-Bot guide's drum-set tuning (10" 147, 12" 124, 14" 98, 16" 73.4 Hz).
SIZES = [("6in", 0.0762, 0.127, 308.2), ("8in", 0.1016, 0.178, 259.6), ("10in", 0.127, 0.203, 193.0),
         ("12in", 0.1524, 0.229, 158.4), ("14in", 0.1778, 0.305, 116.8), ("16in", 0.2032, 0.356, 95.2)]
# tension ratio resonant / batter: 1.2 puts the 8" model's lines nearest the recording's (369 / 410 / 445 Hz against
# 366 / 428 / 468; ratio 1.0 gives 364 / 443 / 449, 2.04 (Tune-Bot "medium") 392 / 389 / 551); the guide also tunes the
# resonant head higher (class D)
CARRY_RATIO = 1.2
# tom modes reach higher than the bass drum's: the exterior grid up to 9 kHz
g.F_GRID = np.geomspace(20.0, 9000.0, 160)

def lowest(P, Tb, Tc, iters=60):
    kk = (P['j'] / P['a']) ** 2
    K = np.diag(np.r_[Tb * kk, Tc * kk])
    w = 0.8 * np.sqrt(Tb / g.SIGMA) * P['j'][0] / P['a']
    for _ in range(iters):
        Mp, Mn, Rr = g.air(P, w / g.C); M = g.SIGMA * np.eye(2 * g.NB) + Mp
        ev = eigh(K - w * w * Mn, M, eigvals_only=True)
        w_new = np.sqrt(max(np.sort(ev)[0], 1e-9))
        if abs(w_new - w) < 1e-8 * w: return w_new / (2 * np.pi)
        w = 0.5 * w + 0.5 * w_new
    return w / (2 * np.pi)

def fit_one(sz):
    name, a, L, f0 = sz
    P = g.setup(a, 0, L); g.ext_grid(P)
    lo, hi = 100.0, 10000.0
    for _ in range(40):
        t = np.sqrt(lo * hi)
        f = lowest(P, t, t * CARRY_RATIO)
        if f < f0: lo = t
        else: hi = t
    t = np.sqrt(lo * hi)
    fb = np.sqrt(t / g.SIGMA) * 2.405 / a / 2 / np.pi
    print(f"{name}: T_b {t:.1f} N/m, T_c {t*CARRY_RATIO:.1f} N/m, lowest {lowest(P, t, t*CARRY_RATIO):.2f} Hz (target {f0}), "
          f"batter f01 in vacuo {fb:.1f} Hz", flush=True)
    return name, t

def fit():
    from multiprocessing import Pool
    with Pool(4) as p: out = dict(p.map(fit_one, SIZES))
    json.dump(out, open("/tmp/tom_tension.json", "w"))

def one_size(size):
    name, a, L, _ = next(s for s in SIZES if s[0] == size)
    Tb = json.load(open("/tmp/tom_tension.json"))[name]; Tc = Tb * CARRY_RATIO
    modes = []
    for m in range(g.M_MAX + 1):
        modes += g.solve_m(a, m, L, Tb, Tc)
        print(f"{name} m={m} done", flush=True)
    return dict(name=name, radius=a, depth=L, T_batter=Tb, T_carry=Tc, modes=modes)

def solve_job(job):
    name, m = job
    _, a, L, _ = next(s for s in SIZES if s[0] == name)
    Tb = json.load(open("/tmp/tom_tension.json"))[name]
    out = g.solve_m(a, m, L, Tb, Tb * CARRY_RATIO)
    print(f"{name} m={m} done", flush=True)
    return name, m, out

def table():
    """All sizes and m in parallel (4 processes) -> /tmp/tom_<size>.json"""
    from multiprocessing import Pool
    Tens = json.load(open("/tmp/tom_tension.json"))
    jobs = [(s[0], m) for m in range(g.M_MAX + 1) for s in SIZES]
    with Pool(4) as p: res = p.map(solve_job, jobs, chunksize=1)
    for name, a, L, _ in SIZES:
        modes = [d for n, m, out in sorted(res, key=lambda r: r[1]) if n == name for d in out]
        json.dump(dict(name=name, radius=a, depth=L, T_batter=Tens[name], T_carry=Tens[name] * CARRY_RATIO, modes=modes),
                  open(f"/tmp/tom_{name}.json", "w"))

def write():
    out = dict(sigma=g.SIGMA, h_head=g.H_HEAD, nb=g.NB, m_max=g.M_MAX, carry_ratio=CARRY_RATIO,
               sizes=[json.load(open(f"/tmp/tom_{s[0]}.json")) for s in SIZES])
    for sz in out['sizes']:
        for md in sz['modes']:
            md['f'] = round(md['f'], 6); md['gamma_rad'] = float(f"{md['gamma_rad']:.6g}")
            md['cb'] = [float(f"{x:.7g}") for x in md['cb']]; md['cc'] = [float(f"{x:.7g}") for x in md['cc']]
            md['share_b'] = round(md['share_b'], 4); md.pop('it', None)
    json.dump(out, open("analysis/tom_modes.json", "w"), indent=0)
    with open("src/tomtom_table.rs", "w") as f:
        f.write("//! GENERATED by analysis/tom_modes.py (python3 analysis/tom_modes.py write) — do not edit.\n")
        f.write("//! Coupled modes of the Tomtom (batter head + resonant head + the air inside and outside), for m = 0..=M_MAX,\n")
        f.write("//! in the same form as `gran_cassa_table` (unit modal mass; `cb` / `cc` on the disc functions). docs/TOMTOM.md §2.\n\n")
        f.write("pub use crate::gran_cassa_table::{TabMode, TabSize, NB};\n")
        f.write(f"pub const M_MAX: usize = {g.M_MAX};\npub const SIGMA: f64 = {g.SIGMA!r};\npub const H_HEAD: f64 = {g.H_HEAD!r};\n\n")
        f.write(f"pub const SIZES: [TabSize; {len(out['sizes'])}] = [\n")
        fmt = lambda v: "[" + ", ".join(f"{x:e}" for x in v) + "]"
        for sz in out['sizes']:
            f.write(f"    // {sz['name']}\n    TabSize {{ radius: {sz['radius']!r}, depth: {sz['depth']!r}, t_batter: {sz['T_batter']!r}, t_carry: {sz['T_carry']!r}, modes: &[\n")
            for md in sz['modes']:
                f.write(f"        TabMode {{ m: {md['m']}, f: {md['f']!r}, gamma_rad: {md['gamma_rad']!r}, share_b: {md['share_b']!r}, cb: {fmt(md['cb'])}, cc: {fmt(md['cc'])} }},\n")
            f.write("    ] },\n")
        f.write("];\n")

if __name__ == "__main__":
    if sys.argv[1] == "fit": fit()
    elif sys.argv[1] == "one": json.dump(one_size(sys.argv[2]), open(f"/tmp/tom_{sys.argv[2]}.json", "w"))
    elif sys.argv[1] == "table": table()
    elif sys.argv[1] == "write": write()
