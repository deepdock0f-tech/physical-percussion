//! Physical Percussion — VST3 wrapper around percussion_core::rack.
//! The wrapper only converts host events and parameters; all behaviour lives in percussion_core.
//! The editor (src/gui.rs) is laid out after physical-timpani's.

use nice_plug::plugin::ParamValue;
use nice_plug::prelude::*;
use nice_plug_egui::{create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier};
use percussion_core::castanets::{DEFAULT_SPREAD, SPREAD_MAX};
use percussion_core::{dynamics, effects, keymap};
use percussion_core::kind::{Kind, MAX_BEATERS, MAX_SIZES};
use percussion_core::module::{RollSpeed, SlotSettings};
use percussion_core::rack::{Event, Msg, Rack, RackSettings, SlotConfig, MAX_SLOTS};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

mod gui;

#[derive(Enum, PartialEq, Clone, Copy, Debug)]
pub enum KindP {
    Off,
    #[name = "Gran Cassa"] GranCassa,
    #[name = "Snare Drum"] Snare,
    Tomtom,
    Triangle,
    #[name = "Suspended Cymbal"] SuspCymbal,
    Piatti,
    Tamtam,
    Slapstick,
    Woodblocks,
    Tambourine,
    Hammer,
    Castanets,
    #[name = "Sleigh Bells"] SleighBells,
    Almglocken,
    #[name = "Bell Plates"] BellPlates,
    #[name = "Wind Machine"] WindMachine,
    #[name = "Thunder Sheet"] ThunderSheet,
    #[name = "Sound Effects"] SoundEffects,
}
const KIND_P: [KindP; 19] = [KindP::Off, KindP::GranCassa, KindP::Snare, KindP::Tomtom, KindP::Triangle, KindP::SuspCymbal,
    KindP::Piatti, KindP::Tamtam, KindP::Slapstick, KindP::Woodblocks, KindP::Tambourine, KindP::Hammer, KindP::Castanets, KindP::SleighBells, KindP::Almglocken, KindP::BellPlates, KindP::WindMachine, KindP::ThunderSheet, KindP::SoundEffects];
impl KindP {
    fn kind(self) -> Option<Kind> {
        match self {
            KindP::Off => None,
            KindP::GranCassa => Some(Kind::GranCassa),
            KindP::Snare => Some(Kind::Snare),
            KindP::Tomtom => Some(Kind::Tomtom),
            KindP::Triangle => Some(Kind::Triangle),
            KindP::SuspCymbal => Some(Kind::SuspCymbal),
            KindP::Piatti => Some(Kind::Piatti),
            KindP::Tamtam => Some(Kind::Tamtam),
            KindP::Slapstick => Some(Kind::Slapstick),
            KindP::Woodblocks => Some(Kind::Woodblocks),
            KindP::Tambourine => Some(Kind::Tambourine),
            KindP::Hammer => Some(Kind::Hammer),
            KindP::Castanets => Some(Kind::Castanets),
            KindP::SleighBells => Some(Kind::SleighBells),
            KindP::Almglocken => Some(Kind::Almglocken),
            KindP::BellPlates => Some(Kind::BellPlates),
            KindP::WindMachine => Some(Kind::WindMachine),
            KindP::ThunderSheet => Some(Kind::ThunderSheet),
            KindP::SoundEffects => Some(Kind::SoundEffects),
        }
    }
    /// Can be put into a slot: not Off, and not an instrument that is now a part of the Sound Effects. Those stay in the list, so that
    /// a saved project's numbers keep their meaning.
    fn offered(self) -> bool { self.kind().is_some_and(|k| !k.in_effects()) }
    fn from_kind(k: Option<Kind>) -> Self {
        match k {
            None => KindP::Off,
            Some(Kind::GranCassa) => KindP::GranCassa,
            Some(Kind::Snare) => KindP::Snare,
            Some(Kind::Tomtom) => KindP::Tomtom,
            Some(Kind::Triangle) => KindP::Triangle,
            Some(Kind::SuspCymbal) => KindP::SuspCymbal,
            Some(Kind::Piatti) => KindP::Piatti,
            Some(Kind::Tamtam) => KindP::Tamtam,
            Some(Kind::Slapstick) => KindP::Slapstick,
            Some(Kind::Woodblocks) => KindP::Woodblocks,
            Some(Kind::Tambourine) => KindP::Tambourine,
            Some(Kind::Hammer) => KindP::Hammer,
            Some(Kind::Castanets) => KindP::Castanets,
            Some(Kind::SleighBells) => KindP::SleighBells,
            Some(Kind::Almglocken) => KindP::Almglocken,
            Some(Kind::BellPlates) => KindP::BellPlates,
            Some(Kind::WindMachine) => KindP::WindMachine,
            Some(Kind::ThunderSheet) => KindP::ThunderSheet,
            Some(Kind::SoundEffects) => KindP::SoundEffects,
        }
    }
}

#[derive(Enum, PartialEq, Clone, Copy, Debug)]
pub enum RollModeP {
    #[name = "Free (strokes/s)"] Free,
    #[name = "Tempo sync"] Sync,
    #[name = "Linked to dynamics"] Linked,
}

/// Note value of one roll stroke in tempo sync.
#[derive(Enum, PartialEq, Clone, Copy, Debug)]
pub enum DivP {
    #[name = "1/8"] D8,
    #[name = "1/8T"] D8T,
    #[name = "1/16"] D16,
    #[name = "1/16T"] D16T,
    #[name = "1/32"] D32,
    #[name = "1/32T"] D32T,
    #[name = "1/64"] D64,
}
impl DivP {
    fn per_beat(self) -> f64 {
        match self { DivP::D8 => 2.0, DivP::D8T => 3.0, DivP::D16 => 4.0, DivP::D16T => 6.0, DivP::D32 => 8.0, DivP::D32T => 12.0, DivP::D64 => 16.0 }
    }
}

/// The Sound Effects' parts, in the order of `effects::KINDS`.
const PART_NAMES: [&str; effects::PARTS] = ["Slapstick", "Hammer", "Wind", "Large thunder", "Small thunder"];

/// One slot of the rack. Only `kind` rebuilds the slot; everything else applies at once.
#[derive(Params)]
pub struct SlotParams {
    #[id = "kind"]
    pub kind: EnumParam<KindP>,
    /// index into the instrument's sizes (past the list = the largest); changing it rebuilds the slot
    #[id = "size"]
    pub size: IntParam,
    #[id = "ch"]
    pub channel: IntParam,
    #[id = "base"]
    pub base: IntParam,
    #[id = "gain"]
    pub gain: FloatParam,
    /// where the instrument stands across the stage (−100 % left .. +100 % right = ±3 m, seen from the audience)
    #[id = "pan"]
    pub pan: FloatParam,
    /// the same for each of the Sound Effects, in place of `pan`
    #[id = "panslap"]
    pub pan_slapstick: FloatParam,
    #[id = "panham"]
    pub pan_hammer: FloatParam,
    #[id = "panwind"]
    pub pan_wind: FloatParam,
    #[id = "panthl"]
    pub pan_thunder_large: FloatParam,
    #[id = "panths"]
    pub pan_thunder_small: FloatParam,
    /// the listener's distance (m), as physical-timpani's Distance
    #[id = "dist"]
    pub distance: FloatParam,
    #[id = "rmode"]
    pub roll_mode: EnumParam<RollModeP>,
    #[id = "rrate"]
    pub roll_rate: FloatParam,
    #[id = "rdiv"]
    pub roll_div: EnumParam<DivP>,
    #[id = "pos"]
    pub position: FloatParam,
    /// index into the instrument's beaters; the top value = Custom
    #[id = "beater"]
    pub beater: IntParam,
    #[id = "bhard"]
    pub custom_hardness: FloatParam,
    #[id = "bmass"]
    pub custom_mass: FloatParam,
    #[id = "brad"]
    pub custom_radius: FloatParam,
    /// a cloth on the head (Gran Cassa)
    #[id = "muffle"]
    pub muffle: BoolParam,
    /// the snares on or thrown off (Snare Drum)
    #[id = "snares"]
    pub snares: BoolParam,
    /// how far apart the two hands are (Castanets), in ms; CC23
    #[id = "spread"]
    pub spread: FloatParam,
    /// a hand on the instrument, as CC64's value: 0..63 on it (muted), 64..127 off it
    #[id = "mute"]
    pub mute: IntParam,
    /// spread of a roll's stroke times and strengths
    #[id = "human"]
    pub humanize: FloatParam,
    /// the distance also lowers the level (1/d)
    #[id = "dlev"]
    pub distance_level: BoolParam,
    /// how far velocity 1 lies below 127: the top is the instrument's own range, the bottom `dynamics::MIN_RANGE`
    #[id = "dynr"]
    pub dyn_range: FloatParam,
}
/// The Dynamic range knob in words: dB for the slot's instrument, for the Sound Effects (five instruments) % of their own ranges.
fn dyn_range_text(kind: Option<Kind>, v: f32) -> String {
    let Some(k) = kind else { return if v >= 0.999 { "natural".into() } else { format!("{:.0} %", v * 100.0) } };
    let share = dynamics::share(k, v as f64);
    match dynamics::natural_range(k) {
        // the table goes no further down: at the lowest velocities these are fainter still
        Some(n) if v >= 0.999 => if n >= dynamics::FLOOR - 0.5 { "natural".into() } else { format!("natural ({n:.0} dB)") },
        Some(n) => format!("{:.0} dB", n * share),
        None => if v >= 0.999 { "natural".into() } else { format!("{:.0} %", share * 100.0) },
    }
}
/// The other way round, for a value typed in the host.
fn dyn_range_value(kind: Option<Kind>, s: &str) -> Option<f32> {
    let s = s.trim().to_ascii_lowercase();
    if s.starts_with("natural") { return Some(1.0); }
    let x: f64 = s.trim_end_matches("db").trim_end_matches('%').trim().parse().ok()?;
    Some(kind.map_or(x / 100.0, |k| dynamics::knob(k, x)).clamp(0.0, 1.0) as f32)
}
impl SlotParams {
    fn new(k: usize, cfg: SlotConfig) -> Self {
        let kind = cfg.map(|c| c.0);
        let n = k + 1;
        // the beater's displayed name depends on the slot's instrument: kept here, updated when the instrument changes
        let kind_now = Arc::new(AtomicU8::new(KindP::from_kind(kind) as u8));
        let (kw, kr, ks, kd, kv) = (kind_now.clone(), kind_now.clone(), kind_now.clone(), kind_now.clone(), kind_now);
        let kind_at = |k: &AtomicU8| KIND_P[(k.load(Ordering::Relaxed) as usize).min(KIND_P.len() - 1)].kind();
        let part_pan = |i: usize| FloatParam::new(format!("Slot {n} pan {}", PART_NAMES[i].to_lowercase()), effects::default_pans()[i] as f32, FloatRange::Linear { min: -1.0, max: 1.0 }).with_step_size(0.01);
        Self {
            pan_slapstick: part_pan(0), pan_hammer: part_pan(1), pan_wind: part_pan(2), pan_thunder_large: part_pan(3), pan_thunder_small: part_pan(4),
            kind: EnumParam::new(format!("Slot {n} instrument"), KindP::from_kind(kind)).non_automatable()
                .with_callback(Arc::new(move |k: KindP| kw.store(k as u8, Ordering::Relaxed))),
            size: IntParam::new(format!("Slot {n} size"), cfg.map_or(0, |c| c.1 as i32), IntRange::Linear { min: 0, max: MAX_SIZES as i32 - 1 }).non_automatable()
                .with_value_to_string(Arc::new(move |v| match KIND_P[(ks.load(Ordering::Relaxed) as usize).min(KIND_P.len() - 1)].kind() {
                    Some(k) => k.size(v.max(0) as u8).name.to_string(),
                    None => "-".into(),
                })),
            beater: IntParam::new(format!("Slot {n} beater"), 0, IntRange::Linear { min: 0, max: MAX_BEATERS as i32 })
                .with_value_to_string(Arc::new(move |v| {
                    if v as usize >= MAX_BEATERS { return "Custom".into(); }
                    match KIND_P[(kr.load(Ordering::Relaxed) as usize).min(KIND_P.len() - 1)].kind() {
                        Some(k) => { let l = k.beaters(); let b = l[(v as usize).min(l.len() - 1)]; if b.is_reserved() { "(reserved)".into() } else { b.name.to_string() } }
                        None => "-".into(),
                    }
                })),
            custom_hardness: FloatParam::new(format!("Slot {n} custom beater hardness"), 0.5, FloatRange::Linear { min: 0.0, max: 1.0 }).with_step_size(0.01),
            custom_mass: FloatParam::new(format!("Slot {n} custom beater mass"), 60.0, FloatRange::Skewed { min: 5.0, max: 2000.0, factor: 0.3 }).with_unit(" g").with_step_size(1.0),
            custom_radius: FloatParam::new(format!("Slot {n} custom beater contact radius"), 10.0, FloatRange::Skewed { min: 0.5, max: 60.0, factor: 0.4 }).with_unit(" mm").with_step_size(0.1),
            muffle: BoolParam::new(format!("Slot {n} muffle"), false),
            snares: BoolParam::new(format!("Slot {n} snares"), true),
            spread: FloatParam::new(format!("Slot {n} hands apart"), (DEFAULT_SPREAD * SPREAD_MAX * 1000.0) as f32, FloatRange::Linear { min: 0.0, max: (SPREAD_MAX * 1000.0) as f32 }).with_unit(" ms").with_step_size(0.5),
            mute: IntParam::new(format!("Slot {n} mute"), kind.map_or(127, |k| k.default_mute()) as i32, IntRange::Linear { min: 0, max: 127 })
                .with_value_to_string(Arc::new(|v| if v < 64 { "On".into() } else { "Off".into() }))
                .with_string_to_value(Arc::new(|s| match s.trim().to_ascii_lowercase().as_str() { "on" => Some(0), "off" => Some(127), s => s.parse().ok() })),
            humanize: FloatParam::new(format!("Slot {n} humanize"), 0.3, FloatRange::Linear { min: 0.0, max: 1.0 }).with_step_size(0.01),
            distance_level: BoolParam::new(format!("Slot {n} distance lowers level"), false),
            dyn_range: FloatParam::new(format!("Slot {n} dynamic range"), 1.0, FloatRange::Linear { min: 0.0, max: 1.0 }).with_step_size(0.005)
                .with_value_to_string(Arc::new(move |v| dyn_range_text(kind_at(&kd), v)))
                .with_string_to_value(Arc::new(move |s| dyn_range_value(kind_at(&kv), s))),
            channel: IntParam::new(format!("Slot {n} MIDI channel"), (n as i32).min(16), IntRange::Linear { min: 1, max: 16 }).non_automatable(),
            // the octave base .. base + 11 must stay inside 0..127
            base: IntParam::new(format!("Slot {n} base note"), 24, IntRange::Linear { min: 0, max: 116 }).non_automatable()
                .with_value_to_string(Arc::new(|v| keymap::note_name(v as u8)))
                .with_string_to_value(Arc::new(|s| keymap::parse_note(s).map(|v| (v as i32).min(116)))),
            gain: FloatParam::new(format!("Slot {n} level"), 0.0, FloatRange::Linear { min: -36.0, max: 12.0 }).with_unit(" dB").with_step_size(0.1),
            pan: FloatParam::new(format!("Slot {n} pan"), kind.map_or(0.0, |k| k.default_pan()) as f32, FloatRange::Linear { min: -1.0, max: 1.0 }).with_step_size(0.01),
            distance: FloatParam::new(format!("Slot {n} distance"), percussion_core::early::DEFAULT_DISTANCE as f32, FloatRange::Skewed { min: 0.0, max: 10.0, factor: 0.5 }).with_unit(" m").with_step_size(0.05),
            roll_mode: EnumParam::new(format!("Slot {n} roll speed mode"), RollModeP::Free),
            roll_rate: FloatParam::new(format!("Slot {n} roll speed"), kind.map_or(14.0, |k| k.default_roll_rate()) as f32, FloatRange::Linear { min: 4.0, max: 30.0 }).with_unit(" /s").with_step_size(0.5),
            roll_div: EnumParam::new(format!("Slot {n} roll sync note"), DivP::D32),
            position: FloatParam::new(format!("Slot {n} strike position"), kind.map_or(0.5, |k| k.default_position()) as f32, FloatRange::Linear { min: 0.0, max: 1.0 }).with_step_size(0.01)
                .with_value_to_string(Arc::new(|v| if v < 0.02 { "center".into() } else if v > 0.995 { "edge (snare: Auto)".into() } else if v > 0.98 { "edge".into() } else if (v - 0.5).abs() < 0.005 { "normal".into() } else { format!("{v:.2}") })),
        }
    }
    /// The Sound Effects' pans, in the order of `effects::KINDS`.
    fn part_pans(&self) -> [&FloatParam; effects::PARTS] { [&self.pan_slapstick, &self.pan_hammer, &self.pan_wind, &self.pan_thunder_large, &self.pan_thunder_small] }
    fn settings(&self) -> SlotSettings {
        SlotSettings {
            channel: (self.channel.value() - 1).clamp(0, 15) as u8,
            base: self.base.value().clamp(0, 116) as u8,
            gain: 10f64.powf(self.gain.value() as f64 / 20.0),
            pan: self.pan.value() as f64,
            part_pan: self.part_pans().map(|p| p.value() as f64),
            distance: self.distance.value() as f64,
            roll_mode: match self.roll_mode.value() { RollModeP::Free => RollSpeed::Free, RollModeP::Sync => RollSpeed::Sync, RollModeP::Linked => RollSpeed::Linked },
            roll_rate: self.roll_rate.value() as f64,
            roll_per_beat: self.roll_div.value().per_beat(),
            position: self.position.value() as f64,
            beater: self.beater.value().clamp(0, MAX_BEATERS as i32) as u8,
            custom_hardness: self.custom_hardness.value() as f64,
            custom_mass_g: self.custom_mass.value() as f64,
            custom_radius_mm: self.custom_radius.value() as f64,
            muffle: self.muffle.value(),
            snares: self.snares.value(),
            spread: self.spread.value() as f64 / (SPREAD_MAX * 1000.0),
            mute: self.mute.value().clamp(0, 127) as u8,
            humanize: self.humanize.value() as f64,
            distance_level: self.distance_level.value(),
            dyn_range: self.dyn_range.value() as f64,
        }
    }
}

#[derive(Params)]
pub struct PercussionParams {
    #[nested(array, group = "Slot")]
    pub slots: [SlotParams; MAX_SLOTS],
    #[id = "gain"]
    pub gain: FloatParam,
}

impl PercussionParams {
    /// `cfg[k]` = what slot k holds until the project or the user changes it.
    fn with_slots(cfg: [SlotConfig; MAX_SLOTS]) -> Self {
        Self {
            slots: std::array::from_fn(|k| SlotParams::new(k, cfg[k])),
            gain: FloatParam::new("Master", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 }).with_unit(" dB").with_step_size(0.1),
        }
    }
}

/// A new plugin holds no instrument: the user adds the ones the piece needs (owner 2026-12-24).
impl Default for PercussionParams {
    fn default() -> Self { Self::with_slots([None; MAX_SLOTS]) }
}

/// Projects saved before the slots had `mute` do not say where it stands: the instrument's own default, not the empty slot's.
fn fill_missing_mute(state: &mut PluginState) {
    for n in 1..=MAX_SLOTS {
        let id = format!("mute_{n}");
        if state.params.contains_key(&id) { continue; }
        let Some(ParamValue::I32(i)) = state.params.get(&format!("kind_{n}")) else { continue };
        if let Some(k) = KIND_P.get(*i as usize).and_then(|k| k.kind()) { state.params.insert(id, ParamValue::I32(k.default_mute() as i32)); }
    }
}

/// Background work: build a new rack (allocates, so never on the audio thread).
pub enum Task { Build { config: [SlotConfig; MAX_SLOTS], sr: f32 } }

struct PhysPercussion {
    params: Arc<PercussionParams>,
    rack: Option<Box<Rack>>,
    /// a rack built in the background, waiting for the audio thread; and old racks, dropped in the background
    incoming: Arc<Mutex<Option<Box<Rack>>>>,
    retired: Arc<Mutex<Vec<Box<Rack>>>>,
    to_retire: Option<Box<Rack>>,
    wanted: [SlotConfig; MAX_SLOTS],
    sr: f32,
    editor_state: Arc<EguiEditorState>,
}

impl Default for PhysPercussion {
    fn default() -> Self {
        Self { params: Arc::new(PercussionParams::default()), rack: None, incoming: Arc::new(Mutex::new(None)),
            retired: Arc::new(Mutex::new(Vec::with_capacity(4))), to_retire: None, wanted: [None; MAX_SLOTS], sr: 48000.0,
            editor_state: EguiEditorState::from_size(nice_plug::editor::dpi::LogicalSize::new(gui::WINDOW.0 as f64, gui::WINDOW.1 as f64), 1.0) }
    }
}

impl PhysPercussion {
    fn config(&self) -> [SlotConfig; MAX_SLOTS] {
        std::array::from_fn(|k| { let s = &self.params.slots[k]; s.kind.value().kind().map(|kind| (kind, s.size.value().max(0) as u8)) })
    }
}

impl Plugin for PhysPercussion {
    const NAME: &'static str = "Physical Percussion";
    const VENDOR: &'static str = "deepdock";
    const URL: &'static str = "https://github.com/deepdock0f-tech/physical-percussion";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = EguiEditor<gui::Gui>;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> { self.params.clone() }

    fn filter_state(state: &mut PluginState) { fill_missing_mute(state); }

    fn editor(&mut self, _ex: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create_egui_editor(self.editor_state.clone(), RepaintNotifier::new(), EguiNiceSettings::new().with_tile("Physical Percussion")
                // how often a changed parameter (automation) is looked for: at most 20 frames/s
                .with_repaint_poll_interval(std::time::Duration::from_millis(50)),
            gui::Gui { params: self.params.clone(), ctx: None, banner: None })
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let (incoming, retired) = (self.incoming.clone(), self.retired.clone());
        Box::new(move |task| match task {
            Task::Build { config, sr } => {
                let r = Box::new(Rack::new(&config, sr as f64));
                if let Ok(mut g) = incoming.lock() { *g = Some(r); }
                if let Ok(mut old) = retired.lock() { old.clear(); } // drop old racks here, not on the audio thread
            }
        })
    }

    fn activate(&mut self, _layout: &AudioIOLayout, cfg: &BufferConfig, _ctx: &mut impl ActivateContext<Self>) -> bool {
        self.sr = cfg.sample_rate;
        let config = self.config();
        self.rack = Some(Box::new(Rack::new(&config, self.sr as f64)));
        self.wanted = config;
        true
    }

    fn reset(&mut self) {
        if let Some(r) = self.rack.as_mut() { r.reset(); }
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        // an instrument or size changed: build a new rack in the background, take it here when ready (try_lock only)
        let want = self.config();
        if want != self.wanted {
            context.execute_background(Task::Build { config: want, sr: self.sr });
            self.wanted = want;
        }
        if let Ok(mut g) = self.incoming.try_lock() {
            if let Some(new) = g.take() { if let Some(old) = self.rack.replace(new) { self.to_retire = Some(old); } }
        }
        if self.to_retire.is_some() {
            if let Ok(mut r) = self.retired.try_lock() { if r.len() < r.capacity() { r.push(self.to_retire.take().unwrap()); } }
        }
        let Some(rack) = self.rack.as_mut() else { return ProcessStatus::Normal };

        let p = &self.params;
        let rs = RackSettings {
            tempo_bpm: context.transport().tempo.unwrap_or(120.0),
            out_gain: 10f64.powf(p.gain.value() as f64 / 20.0),
            snare_scatter: true,
        };
        let ss: [SlotSettings; MAX_SLOTS] = std::array::from_fn(|k| p.slots[k].settings());

        while let Some(ev) = context.next_event() {
            let e = match ev {
                NoteEvent::NoteOn { timing, key, velocity, channel, .. } =>
                    key.number().map(|k| Event { t: timing, ch: channel.number().unwrap_or(0), msg: Msg::NoteOn { key: k, vel: velocity } }),
                NoteEvent::NoteOff { timing, key, channel, .. } =>
                    key.number().map(|k| Event { t: timing, ch: channel.number().unwrap_or(0), msg: Msg::NoteOff { key: k } }),
                NoteEvent::MidiCC { timing, cc, value, channel, .. } => Some(Event { t: timing, ch: channel, msg: Msg::Cc { cc, value } }),
                _ => None,
            };
            if let Some(e) = e { rack.push_event(e); }
        }
        let chans = buffer.as_slice();
        if chans.len() >= 2 {
            let (l, r) = chans.split_at_mut(1);
            rack.process(&rs, &ss, &mut *l[0], &mut *r[0]);
        }
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for PhysPercussion {
    const VST3_CLASS_ID: [u8; 16] = *b"PhysPercussion01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Instrument, Vst3SubCategory::Drum];
}

nice_export_vst3!(PhysPercussion);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::params::InternalParamMut;
    use percussion_core::rack;
    #[test]
    fn starts_empty() {
        let p = PercussionParams::default();
        assert!(p.slots.iter().all(|s| s.kind.value() == KindP::Off));
        assert_eq!(PhysPercussion::default().config(), [None; MAX_SLOTS]);
        // slot n listens on channel n, all on C1
        for (k, s) in p.slots.iter().enumerate() { let s = s.settings(); assert_eq!((s.channel, s.base), (k as u8, 24)); }
    }
    /// A saved project brings its instruments back, whatever a new plugin starts with.
    #[test]
    fn saved_projects_keep_their_instruments() {
        // the state as nice-plug stores it: plain values, an enum as its index
        let saved = PercussionParams::with_slots(rack::default_config());
        let mut state = PluginState { version: String::new(), params: Default::default(), fields: Default::default() };
        for (id, ptr, _) in saved.param_map() {
            let v = unsafe { match ptr {
                ParamPtr::FloatParam(p) => ParamValue::F32((*p).value()),
                ParamPtr::IntParam(p) => ParamValue::I32((*p).value()),
                ParamPtr::BoolParam(p) => ParamValue::Bool((*p).value()),
                ParamPtr::EnumParam(p) => ParamValue::I32((*p).unmodulated_plain_value()),
            } };
            state.params.insert(id, v);
        }
        // an older one, from before `mute`
        let mut old = state.clone();
        old.params.retain(|id, _| !id.starts_with("mute_"));
        for mut state in [state, old] {
            PhysPercussion::filter_state(&mut state);
            let plugin = PhysPercussion::default();
            for (id, ptr, _) in plugin.params.param_map() {
                unsafe { match (ptr, &state.params[&id]) {
                    (ParamPtr::FloatParam(p), ParamValue::F32(v)) => { (*p)._internal_set_plain_value(*v); }
                    (ParamPtr::IntParam(p), ParamValue::I32(v)) => { (*p)._internal_set_plain_value(*v); }
                    (ParamPtr::BoolParam(p), ParamValue::Bool(v)) => { (*p)._internal_set_plain_value(*v); }
                    (ParamPtr::EnumParam(p), ParamValue::I32(v)) => { (*p)._internal_set_plain_value(*v); }
                    _ => panic!("{id}"),
                } }
            }
            assert_eq!(plugin.config(), rack::default_config());
            for (a, b) in plugin.params.slots.iter().zip(&saved.slots) {
                assert_eq!((a.pan.value(), a.position.value(), a.roll_rate.value(), a.mute.value()), (b.pan.value(), b.position.value(), b.roll_rate.value(), b.mute.value()));
            }
        }
    }
    #[test]
    fn slots_with_instruments() {
        let p = PercussionParams::with_slots(rack::default_config());
        let s = p.slots[0].settings();
        assert_eq!((s.channel, s.base), (0, 24));
        assert_eq!(p.slots[1].settings().channel, 1);
        assert_eq!(p.slots[0].kind.value(), KindP::GranCassa);
        assert_eq!(p.slots[10].kind.value(), KindP::Hammer);
        assert_eq!(p.slots[11].kind.value(), KindP::Castanets);
        // the bass drum stands stage right (the audience's left), 8 m from the listener
        assert_eq!((s.pan, s.distance), (-0.8f32 as f64, 8.0));
    }
    #[test]
    fn param_ids_unique() {
        let p = PercussionParams::with_slots(rack::default_config());
        let ids: Vec<String> = p.param_map().into_iter().map(|(id, _, _)| id).collect();
        let mut u = ids.clone(); u.sort(); u.dedup();
        assert_eq!(u.len(), ids.len());
        assert_eq!(ids.len(), MAX_SLOTS * 27 + 1);
        assert!(ids.contains(&"kind_1".to_string()), "{ids:?}");
        // the beater's name follows the slot's instrument
        let b = &p.slots[4].beater; // suspended cymbal
        assert_eq!(b.normalized_value_to_string(b.preview_normalized(1), false), "Stick");
        assert_eq!(b.normalized_value_to_string(1.0, false), "Custom");
        let sz = &p.slots[4].size;
        assert_eq!(sz.value(), 1);
        assert_eq!(sz.normalized_value_to_string(sz.preview_normalized(2), false), "20\" medium");
    }
    /// The Dynamic range reads in dB of the slot's instrument, natural at the top, and takes the same words back.
    #[test]
    fn dynamic_range_reads_in_db() {
        let p = PercussionParams::with_slots(rack::default_config());
        for s in &p.slots {
            let (d, k) = (&s.dyn_range, s.kind.value().kind().unwrap());
            assert_eq!(s.settings().dyn_range, 1.0);
            assert!(d.normalized_value_to_string(1.0, true).starts_with("natural"));
            let n = dynamics::natural_range(k).unwrap();
            let low = d.normalized_value_to_string(0.0, true);
            assert_eq!(low, format!("{:.0} dB", dynamics::MIN_RANGE.min(n / 2.0)), "{k:?}");
            let v = d.string_to_normalized_value("30 dB").unwrap();
            if n > 31.0 { assert_eq!(d.normalized_value_to_string(v, true), "30 dB", "{k:?}"); }
            assert_eq!(d.string_to_normalized_value("natural"), Some(1.0));
        }
        assert_eq!(dyn_range_text(Some(Kind::SoundEffects), 0.5), "70 %");
        assert_eq!(dyn_range_value(Some(Kind::SoundEffects), "70 %"), Some(0.5));
    }
}
