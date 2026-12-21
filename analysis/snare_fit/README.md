# Snare Drum: fitting scripts (scratch work, 2026-12-20/21)

Throwaway analysis scripts used to compare the snare model with the owner's reference recordings. Numbers only:
**no recording, waveform, image or other product of the references is kept in the repository** (CLAUDE.md).

## Setup in a new container
The scripts expect, as in the session that wrote them:
- the scripts themselves in `/home/user/scratch` (`cp analysis/snare_fit/* /home/user/scratch/`)
- the single-hit reference at `/home/user/ref/snare.wav` (the owner's snare.wav: piccolo/5"/6.5", snares off then on;
  onsets in `why.py` `REF`)
- the roll references at `/home/user/ref/roll/{piccolo,middle,large}.wav` (the owner's three roll recordings, same video)
- model renders from `target/release/sd_measure --wav DIR` (with `SD_ROLL=23` for 2 s rolls at 23 strokes/s)

## The comparison room (fitted to the reference)
`room2.py`: `addroom2(sr, x, g=0.35, t_lo=1.0, t_hi=0.6)` — a noise reverb with T60 1.0 s at ≤500 Hz and 0.6 s at
8 kHz (log-linear in between), reverb energy 0.35 × the direct sound. It was fitted by `fitroom.py` to the decay after
the last stroke of the reference rolls (within about ±2 dB per octave on average). The older `roomlib.py` (`ROOM=g`, flat
T60 1 s) was used before; `ROOM=0.5` was a bit too much, `ROOM=4` far too much (the owner: too reverberant).
The plugin stays dry (the owner's decision); the room is only for comparisons.

## Candidates not yet the default (set by environment variables of sd_measure)
- Bouncing buzz roll (owner: better than the default): `SD_BUZZ_SPEED_SCALE=1.5 SD_BUZZ_FORCE=3 SD_BUZZ_VAR=0.5`
  (6.5" keeps its own press through `buzz_by_size`)
- Strike and listener: `SD_R_USUAL=0.15 SD_LISTENER_THETA=0.2618` (15°): the mode near 340 Hz (m = 1) was 12–16 dB too
  strong relative to the fundamental; this closes about half of it. Listener 5° was rejected (1–2 kHz peak, "rimshot-like")
- Together: `SD_R_USUAL=0.15 SD_LISTENER_THETA=0.2618 SD_ROLL=23 SD_BUZZ_SPEED_SCALE=1.5 SD_BUZZ_FORCE=3 SD_BUZZ_VAR=0.5`

## Roll: stroke strength (2026-12-21, owner: "the roll is hit too hard, it sounds stuffed")
Measured on the steady part of the reference rolls (0.1–0.5 s), the model with the room above:
- each stroke's attack was 3–4 dB sharper than the reference (2.5–6 kHz, first 2.5 ms over 5–35 ms) and the onset
  steeper (p99 of the 1 ms envelope's rise, 9–11 vs 5–7 dB/ms), and the fundamental band was weak against 315–380 Hz
  (the m = 1 mode near 340 Hz).
- buzz force, press time and hand damping hardly matter; the pressed stroke's landing speed does (×1.5 was too fast).
- Candidate P (not the default; the owner chooses): `SD_BUZZ_BY_SIZE=0 SD_BUZZ_FORCE=2 SD_BUZZ_FRAC=0.5
  SD_BUZZ_SPEED_SCALE=0.5 SD_BUZZ_MASS_SCALE=0.6 SD_BUZZ_FIRST_SCALE=0.25` on top of the candidates above (one press and stick mass for every
  size). The first stroke of the roll is pressed too and lands at 0.25 × a single stroke (`buzz_first_scale`):
  it is then 7 dB over the roll as in the reference (+5–7 dB; it was +18–20 with P alone, and did not bounce).
  The same direction holds in the full model (`SD_FULL=1`). Renders: `SD_ROLL_ONLY=1` skips the single strokes.
- Still open: m = 1 (≈340 Hz) is 5–9 dB too strong in the 5" and 6.5" rolls (also in single strokes); the radiation
  change below is the next step.
Scripts: `strk.py`/`strk2.py` (stroke-synchronous band envelopes), `rscore.py` (roll score), `summ2.py` (grid summary),
`grid2.sh` (`FULL=1` for the full model), `rvs.py` (roll − single spectrum vs the reference's), `modes2.py`, `mk8.py`.

## Roll: the 5" snares (2026-12-21, owner: "the 5-inch wires don't rattle much")
- Relative to the fundamental band, the 5" roll's 300–450 Hz and 1–2 kHz are 4–6 dB over the reference while 2–5 kHz
  is about even, so the wires are 4 dB under the mids (piccolo: −1 dB, which the owner found close).
- The full model's wires hardly respond (tension 3–10 N, preload 2.5e-5–1e-4 m, mass, k, damping, width, spread: ±1 dB).
- Candidate: the light model's rattle for the 5" only, `SD_SIZZLE_BY_SIZE=0.15,0,0` (`sizzle_by_size`; common 0.1):
  wires vs mids −4.1 → −2.6 dB, 1–3 kHz flatness 0.42 → 0.47 (ref 0.53); single 5" stroke 2–10 kHz minus
  150–1000 Hz −7.2 → −5.1 dB (ref −4.6). Scripts: `bal.py`, `rattle.py`, `mk10.py`.
- Owner: better in the roll, a little more ring of the wires wanted. Candidate 2: `SD_SIZZLE_BY_SIZE=0.12,0,0
  SD_SIZZLE_TAU_BY_SIZE=0.01,0,0` (the 5" rattle lasts 10 ms after each slap instead of 5): wires vs mids −0.3 dB,
  1–3 kHz flatness 0.51 (ref 0.53), the 2.5–6 kHz stroke profile held 5–35 ms as the reference (`mk11.py`).

## Open findings
- Onset: the reference grows over 5–10 ms after the hit (−14 dB at first, then the maximum, held to ~25 ms); the model
  peaks in 1–2 ms and drops by 10–20 dB ("the stick is too loud"). Not explained by the room.
- 5" snares on: the fundamental is still ~10 dB under the top peak 150–1000 Hz (30–300 ms); insensitive to wire mass,
  stiffness, preload and the full model.
- Snares off: the reference shows many weak modes (−10 to −20 dB) above the fundamental; the model has few.
- Radiation is computed for a head in an infinite baffle; an unbaffled treatment (air going around the rim) is the next
  physics change to try.

## Useful scripts
`hit6.py` (1/6-octave spectra of single hits), `body.py` (fundamental − m=1 in 30–300 ms), `click.py` (first 5/20 ms vs
body), `f0lib.py`/`f0dec.py` (fundamental decay), `grid.py`, `fitroom.py`, `rollcmp.py`/`rolllib.py` (roll features),
`modsum.py`/`modlib.py` (envelope modulation spectrum), `micro.py`, `wh.py` (wires vs head), `wide.py` (wide bands,
stereo correlation), `rollfig.py` (roll spectrograms), `stroom.py` (stereo room, not fitted yet).
