# Physical Percussion

Physically modelled orchestral percussion for macOS. No samples: every stroke is computed from the
physics of the instrument and of the beater or hand that plays it.

**Status:** in development (v0.1.0). macOS on Apple Silicon, VST3 instrument, made for REAPER.
The sound and the settings may still change.
Free and open source (GPL-3.0, see [License](#license)).
Sister project: [Physical Timpani](https://github.com/deepdock0f-tech/physical-timpani).

![Physical Percussion editor](docs/manual/gui_playing.png)

## What it does

- Up to 12 instruments in one plug-in, each in its own slot with its own MIDI channel, keys, level
  and place on the stage.
- The instruments: Gran Cassa, Snare Drum, Tomtom, Triangle, Suspended Cymbal, Piatti, Tamtam,
  Woodblocks, Tambourine, Castanets, Sleigh Bells, Almglocken, Bell Plates and Sound Effects
  (slapstick, Mahler's hammer, wind machine, and a large and a small thunder sheet in one slot).
  Many come in several sizes and with several beaters.
- The sound is worked out from the vibrations of heads, plates, bars, wood and air, and from the
  contact that sets them going: mallets, sticks, snares, jingles, clappers, a bow, a crank.
- Each stroke hits an instrument that may still be ringing, so rolls and repeated notes come out of
  the same calculation instead of a set of round-robin samples.
- White keys are single strokes, black keys are rolls or sustained sounds that last as long as the key is held.
  Special strokes have keys of their own: rimshots, cross stick, cymbal edge, bell and bow, and more.
- Strike position, beater, snares and hand damping by automation or MIDI CC.
- Dynamic range per slot: bring soft strokes closer to loud ones without changing their tone.
- Distance (0–10 m) adds air absorption and the early reflections of a stage, not a long reverb.

## Requirements

| | |
|---|---|
| OS / CPU | macOS, Apple Silicon (M1 or later) |
| Format | VST3 instrument only (no AU, AAX, CLAP or standalone) |
| Host | Made for REAPER. Other VST3 hosts may work but are untested |
| CPU | Heavier than a sample library. A short march with seven instruments took about 20 % of one core on the development machine (x86, not a Mac); not yet measured on a Mac |

## Install

Download `Physical-Percussion-v0.1.0.zip` from [Releases](https://github.com/deepdock0f-tech/physical-percussion/releases), unpack it, right-click
`install.command` and choose *Open*, then restart your DAW.
The plug-in is **not signed with an Apple Developer ID**, so macOS asks you to confirm it once.
The installation chapter of the [manual](docs/manual/manual_en.pdf) shows how.

### Build from source

1. Install the Xcode command line tools: `xcode-select --install`
2. Install Rust 1.88 or newer:
   `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
3. Download or clone this repository and double-click `build_and_install.command`
   (right-click → Open the first time), or run

   ```sh
   cargo xtask bundle phys_percussion --release
   mkdir -p ~/Library/Audio/Plug-Ins/VST3
   ditto "target/bundled/Physical Percussion.vst3" ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
   codesign --force --deep -s - ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
   ```
4. Restart your DAW. In REAPER: *Options → Preferences → Plug-ins → VST → Re-scan*.

## Quick start

1. Insert *Physical Percussion* as an instrument on a track. It starts empty.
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

CCs apply per MIDI channel, so each instrument can have its own.

**Full manual:** [English (PDF)](docs/manual/manual_en.pdf) · [日本語 (PDF)](docs/manual/manual.pdf)

## Limitations

- macOS / Apple Silicon / VST3 only.
- No long reverb (Distance adds early reflections only); use your own reverb.
- One stereo output for all slots.
- MIDI CC7, CC10 and aftertouch are ignored; use the slot's level and pan.
- Not every size and beater has been checked by ear yet. How it sounds is for your ears to judge.

## How it was made

Each instrument has a document on its model, the sources and the origin of its values in
[docs/](docs/) (Japanese), for example [Gran Cassa](docs/GRAN_CASSA.md), [Snare Drum](docs/SNARE.md)
and [Suspended Cymbal](docs/SUSP_CYMBAL.md). The specification is in [docs/SPEC.md](docs/SPEC.md)
and the history in [CHANGELOG.md](CHANGELOG.md).

No recordings are included in this repository or in the plug-in. Some recordings were analysed
privately to obtain **numbers only** (frequencies, decay times, spectral measures), which serve to
check and fit the models.

Physical Percussion is developed together with Claude (Anthropic's AI, through Claude Code): Claude
wrote most of the code and the analysis scripts, and the author directs the work, makes the design
decisions and does all the listening tests.

## Development

- Tests: `cargo test --release --workspace`
- Manual: `typst compile docs/manual/manual_en.typ` and `typst compile docs/manual/manual.typ`

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). You may use, share and modify it, and you may use the
sound in any music, commercial or not; modified versions you distribute must stay under the GPL
with their source code. Third-party Rust crates keep their own licenses.

VST is a registered trademark of Steinberg Media Technologies GmbH.
This project is not affiliated with Steinberg, Apple or Cockos (REAPER).

## Support

Bug reports and questions: [GitHub Issues](https://github.com/deepdock0f-tech/physical-percussion/issues).
This is a one-person hobby project, so replies may take a while.
