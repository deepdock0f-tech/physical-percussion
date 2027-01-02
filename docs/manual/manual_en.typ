// Physical Percussion user manual (English source; the Japanese one is manual.typ)
// Build the PDF: typst compile docs/manual/manual_en.typ docs/manual/manual_en.pdf
// Keep this file in step with manual.typ: change both in the same commit.

#let version = "0.2.0"
#let date = "2 January 2027"

#set document(title: "Physical Percussion User Manual", author: "Physical Percussion")
#set text(lang: "en", font: ("Helvetica Neue", "Helvetica", "Liberation Sans", "DejaVu Sans", "Hiragino Sans", "Noto Sans CJK JP"), size: 10pt)
#set page(paper: "a4", margin: (x: 22mm, top: 22mm, bottom: 24mm),
  numbering: "1",
  footer: context {
    if counter(page).get().first() > 1 [
      #set text(size: 8pt, fill: luma(110))
      Physical Percussion v#version User Manual #h(1fr) #counter(page).display()
    ]
  })
#set par(justify: true, leading: 0.7em, first-line-indent: 0pt, spacing: 1.1em)
#set heading(numbering: "1.1")
#show heading.where(level: 1): it => block(above: 2.2em, below: 1em, sticky: true, text(size: 16pt, it))
#show figure: set block(breakable: false)
#show table: it => block(breakable: false, it)
#show heading.where(level: 2): it => block(above: 1.6em, below: 0.8em, sticky: true, text(size: 12pt, it))
#show heading.where(level: 3): it => block(above: 1.3em, below: 0.6em, sticky: true, text(size: 10.5pt, it))
#show raw: set text(font: ("DejaVu Sans Mono", "Hiragino Sans", "Noto Sans CJK JP"))
#show raw.where(block: true): it => block(fill: luma(244), inset: 8pt, radius: 3pt, width: 100%, text(size: 8.5pt, it))
#show raw.where(block: false): it => text(size: 9pt, it)
#set table(stroke: 0.5pt + luma(170), inset: (x: 6pt, y: 5pt))
#show table.cell.where(y: 0): set text(weight: "bold")
#show table.cell: set par(justify: false)
#set table(fill: (x, y) => if y == 0 { luma(232) })

#let note(body) = block(fill: rgb("#f3efe6"), inset: 9pt, radius: 3pt, width: 100%, stroke: (left: 2.5pt + rgb("#b08a4a")), body)
#let ks(s) = box(stroke: 0.5pt + luma(120), inset: (x: 3pt, y: 1.5pt), radius: 2pt, text(size: 9pt, s))
// the keys of one instrument: key, stroke, how it is played
#let keys(..rows) = table(columns: (auto, 34%, 1fr), [Key], [Stroke], [How it is played], ..rows)

// ---------------------------------------------------------------- cover
#page(numbering: none, footer: none)[
  #v(55mm)
  #text(size: 30pt, weight: "bold")[Physical Percussion]
  #v(4mm)
  #text(size: 16pt)[User Manual]
  #v(10mm)
  #line(length: 60%, stroke: 1pt + rgb("#b08a4a"))
  #v(6mm)
  #text(size: 11pt)[
    Orchestral percussion based on physical models \
    VST3 instrument (macOS / Apple Silicon)
  ]
  #v(1fr)
  #text(size: 10pt)[
    Version: v#version \
    #date
  ]
]

#[
  #set text(size: 8.5pt)
  #set par(leading: 0.5em, spacing: 0.7em)
  #outline(title: "Contents", indent: auto, depth: 2)
]

// ---------------------------------------------------------------- 1
#pagebreak(weak: true)
= Introduction

== About this instrument
Physical Percussion makes its sound without any recordings (samples). For every stroke it computes how the beater, the hand or another part of the instrument meets the drumhead, metal or wood, how the instrument then vibrates, and the sound it sends out.
A stroke therefore hits an instrument that may still be vibrating from the previous one. Rolls and repeated notes come out of the same calculation, which keeps down the "machine-gun effect" common in other instruments.

- Instruments: 14 (Gran Cassa, Snare Drum, Tomtom, Triangle, Suspended Cymbal, Piatti, Tamtam, Woodblocks, Tambourine, Castanets, Sleigh Bells, Almglocken, Bell Plates, Sound Effects). Sound Effects holds a slapstick, Mahler's hammer, a wind machine and two thunder sheets
- One plug-in holds up to 12 instruments, each in its own slot (the same instrument may be used more than once)
- Many instruments come in several sizes and with several beaters (@sec-instruments)
- Output: one stereo pair (all instruments together; each has its own place on the stage)

== Requirements
#table(columns: (auto, 1fr),
  [Item], [Details],
  [OS / CPU], [macOS, Apple Silicon],
  [Format], [VST3 instrument only (no AU, AAX or standalone)],
  [Host], [Made for REAPER. Other hosts are untested],
)

== Conventions
- Note names use C4 = 60 (the REAPER default): C2 = 36, C1 = 24, C0 = 12.
- Keys are given for a slot whose base note is C1, the default. If you move the slot, the keys move with it.
- "CC11" means MIDI control change number 11. The CC numbers are fixed.
- Names of controls and parameters are written as they appear in the plug-in (e.g. "Roll speed").

// ---------------------------------------------------------------- 2
= Installation <sec-install>

== Download
+ Open #link("https://github.com/deepdock0f-tech/physical-percussion/releases")[the Releases page on GitHub] (`github.com/deepdock0f-tech/physical-percussion/releases`).
+ From "Assets" of the top (latest) release, download #raw("Physical-Percussion-v" + version + ".zip").
+ Double-click the zip to unpack it. You get a folder `Physical Percussion` with `Physical Percussion.vst3` and `install.command` in it.

The plug-in is for Apple Silicon Macs; it does not load on Intel Macs.

== Install
+ Right-click (or Control-click) `install.command` in the unpacked folder and choose "Open". If a confirmation appears, press "Open" again.
+ A Terminal window opens and does the following:
  - removes the "downloaded from the internet" mark (quarantine attribute)
  - copies `Physical Percussion.vst3` to `~/Library/Audio/Plug-Ins/VST3/` (an older copy of the same name is replaced)
  - signs it (ad-hoc) on this Mac
+ When it says it has finished ("完了しました"), press any key to close it.
+ Restart REAPER (always restart it if it was running while you installed).

== If macOS blocks it
The plug-in is not signed with an Apple Developer ID nor notarized, so macOS may refuse to open it.

- If macOS says it cannot open the file or cannot verify the developer and offers no "Open", go to "System Settings → Privacy & Security", press "Open Anyway" near the bottom, and open `install.command` again.
- If that does not work, open Terminal, type `zsh` and one space, drag `install.command` into the window and press Enter (you can always install this way).
  ```
  zsh ~/Downloads/Physical\ Percussion/install.command    # what dragging produces
  ```
- If you copied the VST3 directly and macOS says it will move it to the Trash, install it again with `install.command`, or run the following in Terminal.
  ```
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
  codesign --force --deep -s - ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
  ```

== Loading in REAPER
+ In "Options → Preferences → Plug-ins → VST", press "Re-scan" (only after a new installation).
+ Insert "Physical Percussion" (VST3, instrument) in a track's FX chain.
+ Arm the track for MIDI input, or place a MIDI item and play it.

If it is listed but does not load, run the `xattr` and `codesign` lines above and re-scan.

== Updating and removing
- *Update*: download the zip of the new release, install it the same way and restart REAPER. Settings saved in your projects are loaded as before.
- *Remove*: delete `~/Library/Audio/Plug-Ins/VST3/Physical Percussion.vst3`.

// ---------------------------------------------------------------- 3
= Getting started

Right after insertion the plug-in is empty and makes no sound. Add the instruments you need.

+ Press "+ Add instrument" on the left and choose, for example, Gran Cassa. The first instrument goes to slot 1 and listens on MIDI channel 1, the second to slot 2 on channel 2, and so on.
+ Play #ks[C1] (24) on that channel for a single stroke. The velocity is how hard it is struck.
+ Hold #ks[C\#1] (25) for a roll. It lasts as long as the note. Change its strength with CC11.
+ Open the "Keys" tab to see what the other keys of this instrument do.
+ Choose the beater with the "Beater" buttons on the "Playing" tab.

#note[
  White keys are single strokes, and the black key above a white key is its roll.
  Exceptions: in Almglocken and Bell Plates every key is a bell or a plate of its own, and Sound Effects has a different instrument on each white key (@sec-instruments).
]

// ---------------------------------------------------------------- 4
= The editor

#figure(
  image("gui_playing.png", width: 80%),
  caption: [The editor, "Playing" tab (all 12 slots in use)],
)

On the left are the level of the whole plug-in and the list of instruments. On the right are the settings of the instrument selected in the list.

== Using the knobs
- Drag up or down to change the value. Hold Shift for fine steps.
- Double-click to return to the instrument's default.
- The current value is shown under the knob. A small "CC20" and so on next to a name is the control change that moves the same setting.

== The instrument list
#table(columns: (auto, 1fr),
  [Control], [Function],
  [Master], [Level of all instruments together (−24 to +12 dB)],
  [\+ Add instrument], [Puts an instrument into the first free slot, with its default settings. If the slot's MIDI channel is taken, it gets a free one],
  [List], [Slot number, instrument, MIDI channel and keys. Click one to show its settings on the right],
)

== The selected slot
#table(columns: (auto, 1fr),
  [Control], [Function],
  [Duplicate], [Copies the slot with all its settings to a free slot, on a MIDI channel of its own],
  [Remove], [Empties the slot],
  [Instrument], [Changes the instrument. All settings go to the new instrument's defaults; MIDI channel and keys stay (except to and from Bell Plates, where the keys change as well)],
  [Size], [Size of the instrument (@sec-instruments). For Sound Effects it is called "Hammer strikes": what the hammer falls on],
  [MIDI channel], [The channel the slot listens on (1–16)],
  [Keys], [The keys the slot answers to: 12 keys, one octave from a C up. Chosen by the octave, from C-1 to C8],
)
After a change of instrument or size, the new instrument is computed in the background. Until it is ready the previous one keeps playing.

== Playing
#table(columns: (auto, 1fr),
  [Control], [Function],
  [Beater], [The instrument's beaters and "Custom" (@sec-beater). Same as CC21. Called "Hammer" for Sound Effects],
  [Muffle], [A cloth on the head (Gran Cassa only)],
  [Snares on], [Snares on or off (Snare Drum only) (@sec-snares). Same as CC22],
  [Free / Tempo sync / Linked], [How the roll speed is set (@sec-roll)],
  [Position], [Strike position (@sec-position). Same as CC20. Called "Hammer spot" for Sound Effects],
  [Roll speed], [Strokes per second in a roll (@sec-roll)],
  [Level], [Level of this slot (−36 to +12 dB)],
  [Dyn. range], [How far soft notes lie below loud ones (@sec-dyn)],
  [Humanize], [Variation of the intervals and strengths in rolls (0–1, default 0.30)],
  [Mute], [A hand on the instrument (@sec-hand). Same as CC64. Called "Sustain" for Piatti],
  [Flam], [How far apart the two hands are (Castanets only). Same as CC23],
  [Beater hardness / mass / radius], [Values of the "Custom" beater, shown when it is chosen],
  [Spatial], [Shows Pan and Distance; "Open tab" goes to the Spatial tab],
)
For settings that exist both as a parameter and as a CC, whichever was moved last applies. CC19 is different: it overrides the slot's roll speed until it is set to 0.

== Spatial
"Pan", "Distance" and "lowers level" (@sec-space). Sound Effects has five pans, one for each of its sounds.

== Keys
Shows what each key of the slot does. Keys marked "free" are silent.

#figure(
  image("gui_keys.png", width: 72%),
  caption: [The "Keys" tab (Suspended Cymbal)],
)

// ---------------------------------------------------------------- 5
= Playing

== Keys
The keys say what is struck, where and how. The state of the instrument and of the player's hand is set by CCs.

#table(columns: (auto, auto, 1fr),
  [Key], [Note number], [Function],
  [#ks[C1] / #ks[C\#1]], [24 / 25], [Single stroke / roll],
  [#ks[D1] / #ks[D\#1]], [26 / 27], [Free (Suspended Cymbal: edge / its roll; Sound Effects: hammer on #ks[D1])],
  [#ks[E1]], [28], [Free],
  [#ks[F1] / #ks[F\#1]], [29 / 30], [Special stroke 1 / its roll],
  [#ks[G1] / #ks[G\#1]], [31 / 32], [Special stroke 2 / its roll],
  [#ks[A1] / #ks[A\#1]], [33 / 34], [Special stroke 3 / its roll],
  [#ks[B1]], [35], [Special stroke 4 (single only)],
)
The special strokes differ from instrument to instrument (@sec-instruments). Keys an instrument does not use are silent, and so is the black key of a stroke without a roll.

== Velocity
The velocity is how hard the instrument is struck, not just how loud it is. Harder strokes also change the sound: the contact is shorter and more high frequencies appear.
Letting go of a key does not stop the sound, except where @sec-instruments says so.

== Rolls <sec-roll>
A roll lasts as long as its black key is held. The instrument then rings on.

- *Strength*: the first stroke uses the note's velocity. The second and later strokes use the value of CC11 as the velocity of each stroke. As long as no CC11 has been received on the channel, the roll keeps the note's velocity. Draw crescendos and diminuendos with CC11.
- *Speed*: chosen with three buttons.
  - "Free": the number of strokes per second on the "Roll speed" knob (4–30).
  - "Tempo sync": follows the host's tempo. Choose the note value of one stroke, 1/8 to 1/64 (T = triplet).
  - "Linked": the knob's speed at medium strength, up to 25 % faster when louder and 25 % slower when softer.
- *CC19*: 1–127 = 6 to 24 strokes/s. It takes the place of all three. 0 returns to the slot's setting.
- *Two at once*: one slot plays one roll at a time; a new roll replaces the old one. A single stroke played during a roll sounds together with it.

The default roll speed is 14 strokes/s. Exceptions: Snare Drum and Tamtam 8, Woodblocks 12, Sleigh Bells 10.5, Tambourine 16.7, Castanets 28.

#note[
  Some black keys play one continuous sound instead of a row of strokes: the bow and the superball of the Suspended Cymbal, the thumb roll of the Tambourine, #ks[C\#1] of Piatti, and the wind and thunder of Sound Effects.
  For these CC11 also changes the strength while the key is held, but the roll speed does nothing. The wind and the two thunder sheets can be held at the same time.
]

== Strike position <sec-position>
"Position" and CC20 set where the instrument is struck: 0 = centre, 64 = the usual spot, 127 = edge.

On the *Snare Drum* the top (CC20 = 127) is "Auto": the spot follows the strength, nearer the edge when soft and nearer the centre when loud. This is the Snare Drum's default. For the edge itself use 126.

In *Sound Effects* the position is that of the hammer only.

The position has no effect on Piatti, Castanets, Sleigh Bells and Almglocken, nor on strokes that have a fixed place (such as the edge or bell of the cymbal).

== Beaters <sec-beater>
Choose the beater with the buttons, by automation or with CC21. The values of CC21 for each instrument are below. A change takes effect from the next stroke.

#figure(
  {
    set text(size: 9pt)
    set align(left)
    table(columns: (25mm,) + (1fr,) * 3,
      [Instrument], [0–42], [43–84], [85–127],
      [Tomtom], [*Stick*], [Soft mallet], [Brush],
      [Tambourine], [*Fingertips*], [Stick], [Fist],
      [Sound Effects (hammer)], [*Wooden hammer 9 kg*], [Padded hammer], [Wooden hammer 5 kg],
    )
    table(columns: (25mm,) + (1fr,) * 4,
      [Instrument], [0–31], [32–63], [64–95], [96–127],
      [Gran Cassa], [*Felt*], [Hard felt], [Wood stick], [Rute],
      [Triangle], [*Beater*], [Thin beater], [Thick beater], [Wood stick],
      [Woodblocks], [*Hard rubber mallet*], [Soft rubber mallet], [Plastic mallet], [Stick],
      [Bell Plates], [*Rubber hammer*], [Covered disc], [Hard hammer], [Small mallet],
    )
    table(columns: (25mm,) + (1fr,) * 6,
      [Instrument], [0–21], [22–42], [43–63], [64–84], [85–105], [106–127],
      [Suspended Cymbal], [*Yarn mallet*], [Stick], [Brush], [Triangle beater], [Timpani mallet], [Hard yarn mallet],
      [Tamtam], [*Soft beater*], [Hard beater], [Stick], [Plastic mallet], [Timpani mallet], [Triangle beater],
    )
  },
  caption: [CC21 values and beaters (*bold* = default). Instruments not listed have only one beater, so CC21 has nothing to choose],
) <tbl-beaters>

"Custom" cannot be chosen with CC21; with it you set hardness (0–1), mass (5–2000 g) and contact radius (0.5–60 mm) yourself.

== A hand on the instrument: damping and muting <sec-hand>
CC64 and "Mute" put a hand on the instrument.

- *64–127*: the hand is off and the instrument rings freely. This is the state when CC64 has never been sent.
- *Going to 63 or below*: stops what is sounding.
- *0–63*: #ks[C1], #ks[C\#1] and some special strokes sound muted. A roll that is running goes on, muted; a held sound such as the bow ends.

#block(sticky: true)[Several instruments differ:]

#table(columns: (30%, 1fr),
  [Instrument], [What CC64 does],
  [Piatti], [Works as a sustain pedal. 0–63 (default): the plates ring while the key is held and are stopped against the chest when it is released. 64–127: they ring on after the key is released],
  [Tamtam, Triangle, Bell Plates], [63 down to 0 is how hard the hand presses: just below 64 lightly, at 0 hardest. The sound fades gradually, faster with more pressure],
  [Woodblocks], [Stops what is sounding; new strokes are not muted],
  [Castanets], [The strokes on the thigh (#ks[C1], #ks[F1] and their rolls) sound as if held down with a finger],
  [Sound Effects], [Stops all its sounds, held ones too. Playing again works as usual],
  [Sleigh Bells, Almglocken], [No effect],
)

#note[
  Some keyboards send CC64 = 0 while the pedal is up, and some hosts send it when playback stops. The hand then lies on the instrument. If everything sounds muted, check CC64.
]

== Snares <sec-snares>
CC22 or "Snares on" switches the snares of the Snare Drum: 64–127 on, 0–63 off. It works for every stroke, also while the drum rings.

// ---------------------------------------------------------------- 6
#pagebreak(weak: true)
= Using several instruments <sec-multi>

A note goes to every slot whose MIDI channel and keys match. There are two ways to lay out a set.

== One channel per instrument (recommended)
Leave all slots on the same keys (C1–B1) and give each its own MIDI channel. This is what "+ Add instrument" does.
CCs work per channel, so every instrument can have its own crescendo, strike position and beater changes.

== All instruments on one channel
Give all slots the same MIDI channel and give each its own octave in "Keys". Ten octaves are available. All instruments on the channel then share the same CCs.

== The same instrument twice
Use "Duplicate" and change the size, for example for a large and a small suspended cymbal or a set of tomtoms.

== Layering
Two slots with the same channel and overlapping keys both sound.

// ---------------------------------------------------------------- 7
= Position on the stage and level <sec-space>

== Pan
Sets where the instrument stands on the stage, seen from the audience: −1.00 is 3 m left of the centre, +1.00 is 3 m right. The farther the listener, the closer to the middle it is heard.
Each instrument starts at its own place on the left (@tbl-sizes). MIDI CC10 is not used.

Sound Effects has a pan for each of its five sounds in place of the single one: "Slapstick", "Hammer", "Wind", "Large thunder" and "Small thunder". Distance and level are common to all five.

== Distance
Sets the distance to the listener, 0 to 10 m (default 8 m).

- Below 0.2 m it is a close microphone: no reflections and no loss in the air.
- From 0.2 m on, early reflections from the floor, walls and ceiling of a stage (20 m wide, 15 m deep, 12 m high) are added; the farther away, the stronger they are compared with the direct sound. High frequencies are absorbed by the air in proportion to the distance.
- There is no long reverberation; use a reverb with it.
- With "lowers level" (default off) the level also falls with distance. With it off, only the character of the sound changes.

== Level
With every "Level" at 0 dB, the instruments are set to be about as loud against each other as the real ones. "Level" changes one slot, "Master" all of them. MIDI CC7 is not used.

== Dyn. range <sec-dyn>
Sets how much softer velocity 1 is than velocity 127 (the dynamic range). Use it to match other libraries, or when soft notes get lost.

- "natural" at the top (the default) is the instrument's own range.
- The lower the knob, the narrower the range and the louder the soft notes. The level of velocity 127 and the tone of each velocity stay the same.
- The value is the range of the plain stroke (C). Other strokes, such as rimshots and rolls, are narrowed by the same proportion. For Sound Effects it is shown as a percentage of the natural range.
- It also applies to rolls and to sounds that last as long as the key is held (bow, wind, thunder).
- A soft note played while a loud one still rings is raised less, so that the ringing does not swell unnaturally.

// ---------------------------------------------------------------- 8
#pagebreak(weak: true)
= The instruments <sec-instruments>

== Sizes and places

#figure(
  table(columns: (auto, 1fr, auto), align: left,
    [Instrument], [Sizes (*bold* = default)], [Pan],
    [Gran Cassa], [32\", 34\", *36\"*, 38\", 40\", 42\"], [−0.80],
    [Snare Drum], [14\" x 5\", *14\" x 6.5\"*], [−0.50],
    [Tomtom], [6\", 8\", 10\", *12\"*, 14\", 16\" (two-headed)], [−0.55],
    [Triangle], [6\", *8\"*, 10\"], [−0.45],
    [Suspended Cymbal], [14\" thin, 16\" thin, *18\" medium*, 20\" medium], [−0.60],
    [Piatti], [14\" medium, 16\" medium, *18\" medium*, 20\" heavy], [−0.70],
    [Tamtam], [28\", *32\"*, 38\"], [−1.00],
    [Woodblocks], [Tiny 5 3/4\", Small 6 5/8\", *Medium 8 1/8\"*, Large 8 7/8\", X large 10 1/2\"], [−0.40],
    [Tambourine], [*10\" double row*, 10\" single row, 12\" single row], [−0.40],
    [Castanets], [2 7/8\"], [−0.40],
    [Sleigh Bells], [25 bells], [−0.40],
    [Almglocken], [12 bells, 7–20 cm], [−0.40],
    [Bell Plates], [C2–B2 (12 plates)], [−0.95],
    [Sound Effects], [What the hammer falls on: Block on a box, *Large box*], [Slapstick −0.35, others −0.90],
  ),
  caption: [Sizes and default places on the stage],
) <tbl-sizes>

The beaters and their CC21 values are in @tbl-beaters.

== Gran Cassa (bass drum)
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the slot's beater],
  [#ks[F1] / #ks[F\#1]], [Rim / its roll], [the beater on the wooden hoop],
)
"Muffle" lays a cloth on the head. It can be combined with the hand (CC64).

== Snare Drum
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / buzz roll], [the stick on the head; in the roll the sticks bounce],
  [#ks[F1]], [Open rimshot], [one stick on head and rim at once],
  [#ks[G1]], [Closed rimshot (cross stick)], [tip held on the head by the hand, shaft on the rim],
  [#ks[A1]], [Stick on stick], [one stick lies on head and rim, the other strikes it],
  [#ks[B1]], [Rim only (sul cerchio)], [the tip on the metal rim, not on the head],
)
Snares on and off: CC22 (@sec-snares). Strike position "Auto": @sec-position.

== Tomtom
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the slot's beater],
  [#ks[F1]], [Rimshot], [one stick on head and rim at once],
  [#ks[G1] / #ks[G\#1]], [Shell / its roll], [the stick on the side of the drum],
)

== Triangle
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the bottom side, struck at an angle; the roll to and fro in the closed bottom corner],
  [#ks[F1] / #ks[F\#1]], [Upper side / its roll], [the side near the loop; the roll in the upper corner],
  [#ks[G1] / #ks[G\#1]], [Straight / its roll], [the bottom side, struck in its plane: thinner],
)

== Suspended Cymbal
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the slot's beater],
  [#ks[D1] / #ks[D\#1]], [Edge / its roll], [the shoulder of a stick on the very edge, whatever the slot's beater],
  [#ks[F1] / #ks[F\#1]], [Bell / its roll], [on the raised centre],
  [#ks[G1]], [Scratch], [a metal stick drawn once outward over the grooves; releasing the key early ends it],
  [#ks[G\#1]], [Superball], [a rubber ball rubbed over the metal as long as the key is held],
  [#ks[A\#1]], [Bow], [a string bow drawn across the edge as long as the key is held],
)
The velocity sets the speed of the scratch: loud is fast and short. CC11 changes the strength of the superball and the bow.

== Piatti (clash cymbals)
#keys(
  [#ks[C1]], [Hit (a2)], [the two plates struck together; soft clashes with a soft velocity],
  [#ks[C\#1]], [Roll], [the two plates rubbed together as long as the key is held; swell with CC11],
  [#ks[G1]], [Slide (zischend)], [one edge drawn once across the other plate],
)
The plates are stopped when the key is released (secco). To let them ring, write long notes or set CC64 to 64 or above (@sec-hand).
A roll with mallets on a hanging cymbal is a Suspended Cymbal slot.

== Tamtam
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the slot's beater, a little off the centre],
  [#ks[G1]], [Scratch], [a triangle beater drawn once outward over the face; releasing the key early ends it],
)

== Woodblocks
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [the block of the slot's size (the higher one)],
  [#ks[F1] / #ks[F\#1]], [Next larger block / its roll], [the block one size larger (the lower one); with X large it is the same block],
)
For more blocks, add another slot of a different size.

== Tambourine
#keys(
  [#ks[C1]], [Hit], [the slot's beater (at first the fingertips) on the head],
  [#ks[C\#1]], [Shake], [held up and shaken to and fro; the roll speed counts the turns, two for one to and fro],
  [#ks[F\#1]], [Thumb roll], [the thumb rubbed round the edge of the head as long as the key is held],
  [#ks[A1]], [Jingles only], [held sideways; the other hand taps the holding hand at the root of the thumb],
)

== Castanets
One on a handle in each hand.
#keys(
  [#ks[C1] / #ks[C\#1]], [Hit / roll], [one hand, on the thigh; the roll down on the thigh and up again],
  [#ks[F1] / #ks[F\#1]], [Both hands, thigh / roll], [both castanets],
  [#ks[G1] / #ks[G\#1]], [One hand, air / roll], [shaken: looser and higher, with a second clap on the way back],
  [#ks[A1] / #ks[A\#1]], [Both hands, air / roll], [both shaken],
)
CC23 or "Flam" sets how much later the second hand comes on #ks[F1], #ks[A1] and their rolls: 0 = together, 127 = 50 ms (default 20 ms).

== Sleigh Bells
#keys(
  [#ks[C1]], [Hit], [hanging down; the other hand strikes the hand that holds it],
  [#ks[C\#1]], [Shake], [hanging down, turned quickly to and fro],
  [#ks[F1] / #ks[F\#1]], [Snap / its roll], [held upright, one quick twist; the roll turned to and fro],
  [#ks[G1]], [Swing down], [swung down and held still],
)

== Almglocken (cow bells)
Twelve cow bells with clappers, one on each key, black keys included; all single strokes. They are not tuned to the notes of the keys.

#table(columns: (auto, 1fr, 1fr, auto, 1fr, 1fr),
  [Key], [Width], [Lowest tone], [Key], [Width], [Lowest tone],
  [#ks[C1]], [20 cm], [231 Hz], [#ks[F\#1]], [12 cm], [469 Hz],
  [#ks[C\#1]], [18 cm], [272 Hz], [#ks[G1]], [11 cm], [513 Hz],
  [#ks[D1]], [16 cm], [346 Hz], [#ks[G\#1]], [10 cm], [573 Hz],
  [#ks[D\#1]], [15 cm], [361 Hz], [#ks[A1]], [9 cm], [667 Hz],
  [#ks[E1]], [14 cm], [390 Hz], [#ks[A\#1]], [8 cm], [887 Hz],
  [#ks[F1]], [13 cm], [438 Hz], [#ks[B1]], [7 cm], [1210 Hz],
)
For a herd (Mahler's Herdenglocken), write many bells at irregular times in the host. Only the velocity matters; the CCs have no effect.

== Bell Plates
Twelve large metal plates, one on each key from C2 (36) to B2 (47), black keys included; all single strokes. The key is the pitch as long as the keys stay at C2–B2. The "Keys" tab shows the size of each plate.
Plates ring on after the key is released and when other plates are struck. CC64 stops them gradually (@sec-hand).

== Sound Effects
Five instruments in one slot, each on its own keys. They can all sound together.
#keys(
  [#ks[C1]], [Slapstick], [the two boards of a whip (frusta) clapped together],
  [#ks[D1]], [Hammer], [the hammer of Mahler's Symphony No. 6: a large mallet on a wooden block or box],
  [#ks[F1]], [Wind: one push], [one push of the crank, then it runs out],
  [#ks[F\#1]], [Wind: turned], [the crank turned as long as the key is held],
  [#ks[G1]], [Thunder, large: one shake], [a sheet of 1.0 × 3.0 m hung up, shaken once to and fro],
  [#ks[G\#1]], [Thunder, large: shaken], [the same, shaken as long as the key is held],
  [#ks[A1]], [Thunder, small: one shake], [a sheet of 0.42 × 0.95 m held in the hands, shaken once],
  [#ks[A\#1]], [Thunder, small: shaken], [the same, shaken as long as the key is held],
)

- *Hammer*: "Hammer strikes", the "Hammer" buttons (CC21) and "Hammer spot" (CC20) change the hammer only.
- *Wind*: velocity and CC11 are not the level but how fast the player means to turn. The drum is heavy, so even a hard start takes about a second to get up to speed. Faster is louder, higher and brighter.
- *Thunder*: velocity and CC11 are how hard the arms shake, not the level. The sound swells after a delay.
- *CC11*: a held sound begins with its velocity; when CC11 moves after that, it glides to the new value. A CC11 value sent before the note is not used. CC11 moves all held wind and thunder of the slot together. To move them separately, use two Sound Effects slots on different MIDI channels.
- *Pan*: each of the five sounds has its own on the "Spatial" tab (@sec-space).

// ---------------------------------------------------------------- 9
#pagebreak(weak: true)
= MIDI quick reference

== Keys
In brackets: single stroke only. "hold" = one sound as long as the key is held. Keys not listed are silent.

#table(columns: (auto, auto, auto, auto, auto, auto, auto),
  [Instrument], [C / C\#], [D / D\#], [F / F\#], [G / G\#], [A / A\#], [B],
  [Gran Cassa], [hit / roll], [], [rim / roll], [], [], [],
  [Snare Drum], [hit / roll], [], [(open rimshot)], [(closed rimshot)], [(stick on stick)], [(rim)],
  [Tomtom], [hit / roll], [], [(rimshot)], [shell / roll], [], [],
  [Triangle], [hit / roll], [], [upper / roll], [straight / roll], [], [],
  [Susp. Cymbal], [hit / roll], [edge / roll], [bell / roll], [scratch / superball, hold], [– / bow, hold], [],
  [Piatti], [hit / roll, hold], [], [], [(slide)], [], [],
  [Tamtam], [hit / roll], [], [], [(scratch)], [], [],
  [Woodblocks], [high / roll], [], [low / roll], [], [], [],
  [Tambourine], [hit / shake], [], [– / thumb roll, hold], [], [(jingles)], [],
  [Castanets], [one, thigh / roll], [], [both, thigh / roll], [one, air / roll], [both, air / roll], [],
  [Sleigh Bells], [hit / shake], [], [snap / roll], [(swing down)], [], [],
  [Sound Effects], [(slapstick)], [(hammer)], [wind: push / turn, hold], [large thunder: once / shake, hold], [small thunder: once / shake, hold], [],
)
Almglocken: 12 bells on 12 keys. Bell Plates: 12 plates on C2–B2.

== Control changes <sec-cc>
#table(columns: (auto, auto, 1fr),
  [CC], [Setting], [Function],
  [CC11], [–], [Strength of the second and later roll strokes and of held sounds (used as velocity)],
  [CC19], [Roll speed], [Roll speed (1–127 = 6 to 24 strokes/s). 0, or never sent, = the slot's setting],
  [CC20], [Position], [Strike position (0 centre, 64 usual, 127 edge; Snare Drum: 126 edge, 127 Auto). In Sound Effects for the hammer only],
  [CC21], [Beater], [Beater; values in @tbl-beaters. In Sound Effects for the hammer only],
  [CC22], [Snares on], [Snares (0–63 off, 64–127 on). Snare Drum only],
  [CC23], [Flam], [How far apart the hands are (0–127 = 0 to 50 ms). Castanets only],
  [CC64], [Mute / Sustain], [Hand on the instrument (0–63 on, 64–127 off); for Piatti a sustain pedal (@sec-hand)],
)
A CC applies to all slots on its MIDI channel. The CC numbers cannot be changed.

== Order of events at the same time <sec-order>
MIDI events at the same instant are processed in this order: CC, note-off, note-on.
So a CC placed at the same time as a note already applies to that note.
The wind and thunder of Sound Effects are the exception for CC11: only a CC11 that comes after the note counts.

// ---------------------------------------------------------------- 10
#pagebreak(weak: true)
= Parameter list

These are the names shown in the host's generic parameter view and in automation. "Automatable" says whether the host can automate it. Every slot has its own set, so "Slot 1" to "Slot 12" stands in front of every name but the last (e.g. "Slot 3 level").

#table(columns: (auto, 1fr, auto, auto),
  [Name], [Range], [Default], [Automatable],
  [instrument], [Off and the 14 instruments \*\*], [Off], [no],
  [size], [the instrument's sizes], [@tbl-sizes], [no],
  [MIDI channel], [1–16], [the slot's number], [no],
  [base note], [C-1 to G\#8 (editor: only Cs)], [C1 (Bell Plates C2) \*], [no],
  [level], [−36 to +12 dB], [0 dB], [yes],
  [dynamic range], [natural to 20 dB (half the natural range where that is below 40 dB)], [natural], [yes],
  [pan], [−1.00 to +1.00 (±3 m)], [@tbl-sizes], [yes],
  [pan slapstick and so on], [−1.00 to +1.00 (Sound Effects) \*\*\*], [@tbl-sizes], [yes],
  [distance], [0–10 m (below 0.2 m close microphone)], [8 m], [yes],
  [distance lowers level], [on / off], [off], [yes],
  [roll speed mode], [Free (strokes/s) / Tempo sync / Linked to dynamics], [Free], [yes],
  [roll speed], [4–30 /s], [14 /s \*], [yes],
  [roll sync note], [1/8, 1/8T, 1/16, 1/16T, 1/32, 1/32T, 1/64], [1/32], [yes],
  [strike position], [center (0) – normal (0.5) – edge (1)], [normal (Snare Drum: Auto)], [yes],
  [beater], [the instrument's beaters, Custom], [the first], [yes],
  [custom beater hardness], [0–1], [0.5], [yes],
  [custom beater mass], [5–2000 g], [60 g], [yes],
  [custom beater contact radius], [0.5–60 mm], [10 mm], [yes],
  [muffle], [on / off (Gran Cassa)], [off], [yes],
  [snares], [on / off (Snare Drum)], [on], [yes],
  [hands apart], [0–50 ms (Castanets; "Flam" in the editor)], [20 ms], [yes],
  [mute], [0–127, shown as On (0–63) / Off (64–127)], [Off (Piatti: On)], [yes],
  [humanize], [0–1], [0.30], [yes],
  [Master], [−24 to +12 dB], [0 dB], [yes],
)
\* Defaults that depend on the instrument (size, base note, pan, roll speed, position, mute) are set when you choose the instrument in the editor. Changing "Slot 1 instrument" and so on in the host's parameter view leaves the other settings as they are.

\*\* The host's list also contains Slapstick, Hammer, Wind Machine and Thunder Sheet as separate instruments. They are there so that older projects open as they were saved; the editor offers them only as Sound Effects.

\*\*\* Five parameters that take the place of "pan" in Sound Effects: "pan slapstick", "pan hammer", "pan wind", "pan large thunder" and "pan small thunder".

For Piatti the host shows "mute", while the editor shows the same parameter as "Sustain": mute On = Sustain Off.

// ---------------------------------------------------------------- 11
= CPU load

The sound is computed at every sample, so the plug-in uses more CPU than a typical sample library.

- The load depends on what is sounding. Small instruments such as the Woodblocks need very little; drums, Piatti, Tambourine and the thunder sheets need the most. An instrument that has died away needs almost nothing.
- As a guide, a short march with seven instruments took about 20 % of one core on the development computer (not a Mac), and fairly loud rolls in all 12 slots at once about 77 %. The heaviest single sound measured, a Piatti roll at full strength, took about 40 %. It has not been measured on a Mac.
- All slots are computed one after the other on one core. To spread the load, put instruments on several tracks, each with its own copy of the plug-in.
- If you hear dropouts (clicks), increase the audio buffer size (256 samples or more). REAPER's normal offline render does not drop out for lack of processing time.

// ---------------------------------------------------------------- 12
= Limitations

- macOS (Apple Silicon) VST3 only.
- It is an early version (v#version): the sound and the settings may still change.
- It is not signed with an Apple Developer ID nor notarized, so macOS may ask you to confirm it (@sec-install).
- No long reverberation (Distance adds early reflections only). Use a reverb with it.
- One stereo output for all slots. For separate tracks, use several copies of the plug-in.
- MIDI CC10 (pan), CC7 (volume) and aftertouch are not used.

// ---------------------------------------------------------------- 13
= Troubleshooting

#table(columns: (36%, 1fr),
  [Problem], [What to check],
  [macOS says it cannot open the file, or will move the plug-in to the Trash], [Installation chapter, "If macOS blocks it"],
  [Not listed in REAPER], [Is `Physical Percussion.vst3` in `~/Library/Audio/Plug-Ins/VST3/`? Did you press "Re-scan"? If it does not load, run the `codesign` line (Installation chapter) and re-scan],
  [No sound], [Has an instrument been added? Does the note's MIDI channel match the slot's? Is the note in the slot's "Keys" (C1–B1 at first)? Is the key "free" on the "Keys" tab? Is the track's MIDI input armed?],
  [Only the first instrument sounds], [The other slots listen on other MIDI channels. Send their notes on those channels, or change the slots (@sec-multi)],
  [Everything sounds muted or stops at once], [Is CC64 at 63 or below, for example from a pedal that is up (@sec-hand)?],
  [Piatti stop too early], [They stop when the key is released. Write longer notes, or set CC64 to 64 or above],
  [The roll does not follow "Roll speed"], [CC19 has been received and takes its place. Send CC19 = 0],
  [The roll jumps to another strength after the first stroke], [CC11 from earlier on the channel still applies. Put a CC11 value at the start of the roll],
  [The wind or the thunder starts late], [This is how they work: the drum or sheet has to get going first. Start the note earlier],
  [Two instruments sound at once], [Two slots have the same MIDI channel and overlapping keys],
  [Still the old instrument right after a change], [The new one is built in the background],
  [Dropouts], [Buffer size 256 samples or more. Spread the instruments over several tracks],
)
