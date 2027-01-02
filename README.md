# Physical Percussion

Physically modelled orchestral percussion for macOS. No samples: every stroke is computed from the
physics of the instrument and of the beater or hand that plays it.

**Status:** beta. macOS on Apple Silicon, VST3 instrument, made for REAPER.
Free and open source (GPL-3.0, see [License](#license)).
Sister project: [Physical Timpani](https://github.com/deepdock0f-tech/physical-timpani).

**[▶ Watch the demo on YouTube](https://www.youtube.com/watch?v=dQKftwQU3a8)**: all fourteen instruments, one after another.

[![Physical Percussion editor (click to watch the demo)](docs/manual/gui_playing.png)](https://www.youtube.com/watch?v=dQKftwQU3a8)

## What it does

- Fourteen instruments: Gran Cassa, Snare Drum, Tomtom, Triangle, Suspended Cymbal, Piatti, Tamtam,
  Woodblocks, Tambourine, Castanets, Sleigh Bells, Almglocken, Bell Plates and Sound Effects
  (slapstick, Mahler's hammer, wind machine, large and small thunder sheet).
- One instance holds up to 12 of them, each in its own slot with its own MIDI channel, keys, level
  and place on the stage.
- Drums: two heads coupled by the air in the shell, a nonlinear stick or mallet contact
  (Hunt–Crossley), and snare wires that beat against the lower head.
- Cymbals and tamtam: thin plates whose vibrations feed each other when struck hard, so the bright
  wash builds up after the stroke. Piatti are two such plates that collide and rub.
- The others are modelled part by part: the jingles of the tambourine, the pellets in the sleigh
  bells, the clappers of the Almglocken, the cloth and drum of the wind machine.
- Each stroke hits an instrument that may still be ringing, so rolls and repeated notes come out of
  the same calculation instead of a set of round-robin samples.
- White keys are single strokes, black keys rolls or sustained sounds from a single held note, with
  dynamics from CC11. Rimshots, cross stick, cymbal edge, bell, scratch and bow have keys of their own.
- Sizes and beaters to choose from, strike position, snares on and off, hand damping.
- Dynamic range per slot: brings soft strokes closer to loud ones without changing their tone.
- Distance (0–10 m) adds air absorption and the early reflections of a stage.

## Requirements

| | |
|---|---|
| OS / CPU | macOS, Apple Silicon (M1 or later) |
| Format | VST3 instrument only (no AU, AAX, CLAP or standalone) |
| Host | Made for REAPER. Other VST3 hosts may work but are untested |
| CPU | Heavier than a sample library: a short march with seven instruments took about 20 % of one core on the development machine (x86; not yet measured on a Mac). All slots run on one core |

## Install

Download `Physical-Percussion-v0.2.1.zip` from [Releases](https://github.com/deepdock0f-tech/physical-percussion/releases) and follow [INSTALL.md](INSTALL.md).
The plug-in is **not signed with an Apple Developer ID**, so macOS asks you to confirm it once.
INSTALL.md shows how.

To build it yourself instead, see "Build from source" in INSTALL.md.

## Quick start

1. Insert *Physical Percussion* as an instrument on a track and rescan plug-ins if it is not listed.
   It starts empty.
2. Press *+ Add instrument*. The first instrument listens on MIDI channel 1, the second on channel 2,
   and so on.
3. Play C1 (MIDI 24) for a single stroke and hold C#1 for a roll. The *Keys* tab shows what the other
   keys do. Note names use C4 = 60.

| CC | Function |
|---|---|
| 11 | Strength of roll strokes after the first and of held sounds such as bow, wind and thunder (does not change output level) |
| 19 | Roll speed (1–127 = 6–24 strokes/s; 0 or unsent = the slot's setting) |
| 20 | Strike position (0 centre, 64 normal, 127 edge; Snare Drum: 126 edge, 127 follows the dynamics) |
| 21 | Beater |
| 22 | Snares (63 or below off, 64 or above on) |
| 23 | How far apart the two hands are (Castanets) |
| 64 | Hand on the instrument: 63 or below stops and mutes it. For Piatti a sustain pedal |

CCs apply per MIDI channel, so each instrument can have its own. The full manual is in
[docs/manual/manual_en.pdf](docs/manual/manual_en.pdf) (Japanese: [`manual.pdf`](docs/manual/manual.pdf)).

## Limitations

- macOS / Apple Silicon / VST3 only.
- No long reverb (Distance adds early reflections only); use your own reverb.
- One stereo output for all slots.
- MIDI CC7, CC10 and aftertouch are ignored; use the slot's level and pan.
- The models were checked against measured numbers (frequencies, decay times, spectra). Not every
  size and beater has been checked by ear. How it sounds is for your ears to judge.

## How it was made

Each instrument has a document in [docs/](docs/) with its model, its sources and where its values
come from, for example [Gran Cassa](docs/GRAN_CASSA.md), [Snare Drum](docs/SNARE.md) and
[Suspended Cymbal](docs/SUSP_CYMBAL.md). The specification is in [docs/SPEC.md](docs/SPEC.md) and
the history in [CHANGELOG.md](CHANGELOG.md) (all in Japanese).

No recordings are included in this repository or in the plug-in. Some recordings were analysed
privately to obtain **numbers only** (frequencies, decay times, spectral measures), which serve to
check and fit the models.

Physical Percussion is developed together with Claude (Anthropic's AI, through Claude Code): Claude
wrote most of the code and the analysis scripts, and the author directs the work, makes the
design decisions and does all the listening tests.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). You may use, share and modify it, and you may use the
sound in any music, commercial or not; modified versions you distribute must stay under the GPL
with their source code.
Third-party Rust crates keep their own licenses (all permissive or offered under a permissive
choice: MIT, Apache-2.0, ISC, BSD, Zlib and similar); the GUI uses the default fonts bundled with
egui. See [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

VST is a registered trademark of Steinberg Media Technologies GmbH.
This project is not affiliated with Steinberg, Apple or Cockos (REAPER).

## Support

Bug reports and questions: [GitHub Issues](https://github.com/deepdock0f-tech/physical-percussion/issues).
This is a one-person hobby project, so replies may take a while.
