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
