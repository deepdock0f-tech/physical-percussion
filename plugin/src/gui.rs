//! Editor (egui), in physical-timpani's colours and knobs. Laid out after the owner's mock-up (2026-12-20): the banner, the slots in use
//! down the left (+ Add instrument), the selected slot on the right (Duplicate / Remove, instrument / size / channel / keys,
//! tabs Playing / Spatial / Keys). Knobs: drag up /
//! down (Shift = fine), double-click = default. The GUI only reads and sets parameters.
use crate::{KindP, PercussionParams, SlotParams, KIND_P};
use egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::NiceEguiApp;
use percussion_core::keymap::note_name;
use percussion_core::kind::MAX_BEATERS;
use percussion_core::rack::{CC_BEATER, CC_DAMP, CC_POSITION, CC_ROLL_DYN, CC_ROLL_SPEED, CC_SNARES, CC_SPREAD, MAX_SLOTS};
use std::f32::consts::PI;
use std::sync::Arc;

pub struct Gui { pub params: Arc<PercussionParams>, pub ctx: Option<GuiContext>, pub banner: Option<egui::TextureHandle> }

/// The owner's banner (2026-12-19, made for this plugin; the black margins above and below cut off), 1440 px wide
/// for 2× screens. height / width of assets/banner.png (1440 × 219)
const BANNER_ASPECT: f32 = 219.0 / 1440.0;
const BANNER_PNG: &[u8] = include_bytes!("../assets/banner.png");
fn load_banner(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let dec = png::Decoder::new(std::io::Cursor::new(BANNER_PNG));
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgb => buf[..w * h * 3].chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        _ => return None,
    };
    Some(ctx.load_texture("banner", egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR))
}

/// Colours after the owner's mock-up: dark brown to black, gold headings, grey-brown buttons, blue selection.
fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(16, 13, 11);
    v.faint_bg_color = Color32::from_rgba_unmultiplied(255, 240, 220, 10); // every other drum row
    let btn = Color32::from_rgb(68, 59, 52);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(6);
    }
    v.widgets.inactive.weak_bg_fill = btn; v.widgets.inactive.bg_fill = btn;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(88, 77, 68); v.widgets.hovered.bg_fill = Color32::from_rgb(88, 77, 68);
    v.widgets.open.weak_bg_fill = Color32::from_rgb(88, 77, 68);
    v.selection.bg_fill = Color32::from_rgb(20, 100, 170);
    v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(225, 220, 212);
    v.widgets.inactive.fg_stroke.color = Color32::from_rgb(235, 230, 222);
    ctx.set_visuals(v);
}

thread_local! {
    /// width of a knob's cell while a row spreads its knobs across the window (0 = the knob's own width)
    static KNOB_CELL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

const ACCENT: Color32 = Color32::from_rgb(214, 170, 92);

/// A round knob in the look of the owner's reference (grey body, dark pointer dot), with its name above and value below.
/// `snap` maps a normalized value to an allowed one (the pedal: whole semitones). The arc starts at the default
/// (centre for a pan).
fn knob<P: Param>(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, p: &P, setter: &ParamSetter, d: f32, snap: Option<&dyn Fn(f32) -> f32>) -> egui::Response {
    knob_t(ui, label, p, setter, d, snap, None, p.default_plain_value())
}

/// `text` replaces the value shown under the knob (with a warning colour when it says the value is limited).
/// `default` is what a double-click sets: the parameter's own default knows nothing of the slot's instrument.
fn knob_t<P: Param>(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, p: &P, setter: &ParamSetter, d: f32, snap: Option<&dyn Fn(f32) -> f32>, text: Option<(String, bool)>, default: P::Plain) -> egui::Response {
    let label = label.into();
    let unnamed = label.is_empty();
    let w = (d + 30.0).max(68.0).max(KNOB_CELL.with(|c| c.get()));
    ui.allocate_ui_with_layout(Vec2::new(w, d + if unnamed { 30.0 } else { 56.0 }), egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_width(w);
        if !unnamed { ui.label(label); }
        ui.add_space(if unnamed { 5.0 } else { 7.0 }); // the arc sits outside the knob: keep it clear of the name above and the value below
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click_and_drag());
        ui.add_space(if unnamed { 2.0 } else { 5.0 });
        let id = resp.id.with("drag");
        if resp.drag_started() {
            setter.begin_set_parameter(p);
            ui.data_mut(|m| m.insert_temp(id, (p.unmodulated_normalized_value(), 0.0f32)));
        }
        if resp.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let (start, acc) = ui.data(|m| m.get_temp::<(f32, f32)>(id)).unwrap_or((p.unmodulated_normalized_value(), 0.0));
            let acc = acc - resp.drag_delta().y * if fine { 0.0012 } else { 0.006 };
            ui.data_mut(|m| m.insert_temp(id, (start, acc)));
            let mut v = (start + acc).clamp(0.0, 1.0);
            if let Some(f) = snap { v = f(v); }
            if (v - p.unmodulated_normalized_value()).abs() > 1e-6 { setter.set_parameter_normalized(p, v); }
        }
        if resp.drag_stopped() { setter.end_set_parameter(p); }
        if resp.double_clicked() {
            set(setter, p, default);
        }
        let norm = p.unmodulated_normalized_value();
        let painter = ui.painter_at(rect.expand(5.0));
        let c = rect.center(); let r = d * 0.5;
        let (a0, a1) = (0.75 * PI, 2.25 * PI); // 7:30 to 4:30 o'clock
        let arc = |from: f32, to: f32, col: Color32| {
            let (from, to) = if from <= to { (from, to) } else { (to, from) };
            let n = 32; let pts: Vec<Pos2> = (0..=n).map(|i| { let a = from + (to - from) * i as f32 / n as f32; c + Vec2::new(a.cos(), a.sin()) * (r + 2.5) }).collect();
            painter.add(egui::Shape::line(pts, Stroke::new(2.5, col)));
        };
        arc(a0, a1, Color32::from_gray(60));
        let base = if (p.default_normalized_value() - 0.5).abs() < 1e-3 { 0.5 } else { 0.0 };
        arc(a0 + (a1 - a0) * base, a0 + (a1 - a0) * norm, ACCENT);
        painter.circle_filled(c + Vec2::new(0.0, 1.0), r - 1.0, Color32::from_gray(35));
        painter.circle_filled(c, r - 2.0, Color32::from_gray(150));
        painter.circle_filled(c - Vec2::new(0.0, r * 0.12), r * 0.72, Color32::from_gray(175));
        painter.circle_stroke(c, r - 2.0, Stroke::new(1.0, Color32::from_gray(95)));
        let a = a0 + (a1 - a0) * norm;
        painter.circle_filled(c + Vec2::new(a.cos(), a.sin()) * (r * 0.62), (d * 0.075).max(2.0), Color32::from_gray(25));
        let (txt, warn) = text.unwrap_or_else(|| (p.normalized_value_to_string(norm, true), false));
        let col = if warn { Color32::from_rgb(230, 120, 90) } else if resp.dragged() { ACCENT } else { Color32::LIGHT_GRAY };
        ui.label(RichText::new(txt).size(11.0).color(col));
        resp.on_hover_text("Drag up / down (Shift: fine). Double-click: default.")
    }).inner
}

fn set<P: Param>(setter: &ParamSetter, p: &P, v: P::Plain) { setter.begin_set_parameter(p); setter.set_parameter(p, v); setter.end_set_parameter(p); }

/// A new instrument in a slot: every setting goes to the instrument's initial value (owner 2026-12-24), so nothing of the one before it stays.
/// The MIDI channel and the keys are the slot's, not the instrument's: `add_slot` sets those. Only to and from the
/// bell plates the keys go to their usual place, as the same key means something else there.
fn set_kind(sl: &SlotParams, setter: &ParamSetter, k: KindP) {
    let old = sl.kind.value().kind();
    set(setter, &sl.kind, k);
    if let Some(kind) = k.kind() {
        if old.is_some_and(|o| o.default_base() != kind.default_base()) { set(setter, &sl.base, kind.default_base() as i32); }
        set(setter, &sl.size, kind.default_size() as i32);
        set(setter, &sl.beater, 0);
        set(setter, &sl.pan, kind.default_pan() as f32);
        set(setter, &sl.position, kind.default_position() as f32);
        set(setter, &sl.roll_rate, kind.default_roll_rate() as f32);
        set(setter, &sl.snares, true);
        set(setter, &sl.spread, (percussion_core::castanets::DEFAULT_SPREAD * percussion_core::castanets::SPREAD_MAX * 1000.0) as f32);
        set(setter, &sl.mute, kind.default_mute() as i32);
        // the same for every instrument: the parameter's own default
        for p in [&sl.gain, &sl.distance, &sl.humanize, &sl.custom_hardness, &sl.custom_mass, &sl.custom_radius] { set(setter, p, p.default_plain_value()); }
        for p in sl.part_pans() { set(setter, p, p.default_plain_value()); }
        for p in [&sl.muffle, &sl.distance_level] { set(setter, p, p.default_plain_value()); }
        set(setter, &sl.roll_mode, sl.roll_mode.default_plain_value());
        set(setter, &sl.roll_div, sl.roll_div.default_plain_value());
    }
}

const KIND_NAMES: [&str; 19] = ["Off", "Gran Cassa", "Snare Drum", "Tomtom", "Triangle", "Suspended Cymbal", "Piatti", "Tamtam", "Slapstick", "Woodblocks", "Tambourine", "Hammer", "Castanets", "Sleigh Bells", "Almglocken", "Bell Plates", "Wind Machine", "Thunder Sheet", "Sound Effects"];

/// A drop-down for an integer parameter over `values`, named by `name`.
fn int_combo(ui: &mut egui::Ui, id: (&str, usize), p: &IntParam, setter: &ParamSetter, width: f32, values: impl Iterator<Item = i32>, name: &dyn Fn(i32) -> String) {
    let cur = p.value();
    egui::ComboBox::from_id_salt(id).width(width).selected_text(name(cur)).show_ui(ui, |ui| {
        for v in values {
            if ui.selectable_label(v == cur, name(v)).clicked() && v != cur { set(setter, p, v); }
        }
    });
}

impl NiceEguiApp for Gui {
    fn build(&mut self, egui_ctx: egui::Context, ctx: GuiContext, _frame: &mut nice_plug_egui::Frame) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        style(&egui_ctx);
        self.banner = load_banner(&egui_ctx);
        self.ctx = Some(ctx);
        Ok(())
    }

    fn editor_closed(&mut self) { self.ctx = None; self.banner = None; }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(ctx) = self.ctx.as_ref() else { return };
        let setter = ctx.param_setter();
        // No timed repaint here: egui asks for frames after mouse and key input, and nice-plug's notifier when a
        // parameter or the state changes (automation, presets). A still window then costs nothing (owner 2026-12-22:
        // about 2 % of CPU while the window was open).
        draw(ui, &self.params, &setter, self.banner.as_ref());
    }
}

/// A framed button that shows whether it is chosen (beater, roll speed mode).
fn pill(ui: &mut egui::Ui, on: bool, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).size(12.5)).selected(on).frame(true).frame_when_inactive(true).min_size(Vec2::new(0.0, 24.0)))
}

/// A small grey caption above a control.
fn caption(ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).size(11.5).color(Color32::from_rgb(170, 160, 148))); }

/// A faint line across the panel between groups.
fn divider(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, Color32::from_rgb(58, 48, 40)));
    ui.add_space(4.0);
}

/// The lowest MIDI channel no other playing slot listens on (None: all 16 are taken).
fn free_channel(p: &PercussionParams, except: usize) -> Option<i32> {
    (1..=16).find(|&c| !(0..MAX_SLOTS).any(|k| k != except && p.slots[k].kind.value() != KindP::Off && p.slots[k].channel.value() == c))
}

/// A slot that was Off now plays `k`, as if the slot had never been used: the instrument's initial settings, C1 (the bell plates: C2), and the slot's own
/// MIDI channel, or a free one when that is taken.
fn add_slot(p: &PercussionParams, setter: &ParamSetter, slot: usize, k: KindP) {
    let sl = &p.slots[slot];
    set_kind(sl, setter, k);
    set(setter, &sl.base, k.kind().map_or(sl.base.default_plain_value(), |k| k.default_base() as i32));
    set(setter, &sl.channel, sl.channel.default_plain_value());
    let taken = (0..MAX_SLOTS).any(|j| j != slot && p.slots[j].kind.value() != KindP::Off && p.slots[j].channel.value() == sl.channel.value());
    if taken { if let Some(c) = free_channel(p, slot) { set(setter, &sl.channel, c); } }
}

/// Copy slot `from` into the first Off slot, on a MIDI channel of its own (a second, larger cymbal and so on). Returns the new slot.
fn duplicate_slot(p: &PercussionParams, setter: &ParamSetter, from: usize) -> Option<usize> {
    let to = (0..MAX_SLOTS).find(|&k| p.slots[k].kind.value() == KindP::Off)?;
    let (a, b) = (&p.slots[from], &p.slots[to]);
    set(setter, &b.kind, a.kind.value());
    for (x, y) in [(&a.size, &b.size), (&a.base, &b.base), (&a.beater, &b.beater), (&a.mute, &b.mute)] { set(setter, y, x.value()); }
    for (x, y) in [(&a.gain, &b.gain), (&a.pan, &b.pan), (&a.distance, &b.distance), (&a.roll_rate, &b.roll_rate), (&a.position, &b.position), (&a.humanize, &b.humanize),
        (&a.spread, &b.spread), (&a.custom_hardness, &b.custom_hardness), (&a.custom_mass, &b.custom_mass), (&a.custom_radius, &b.custom_radius)] { set(setter, y, x.value()); }
    for (x, y) in a.part_pans().into_iter().zip(b.part_pans()) { set(setter, y, x.value()); }
    set(setter, &b.roll_mode, a.roll_mode.value());
    set(setter, &b.roll_div, a.roll_div.value());
    set(setter, &b.muffle, a.muffle.value());
    set(setter, &b.snares, a.snares.value());
    set(setter, &b.distance_level, a.distance_level.value());
    set(setter, &b.channel, free_channel(p, to).unwrap_or(a.channel.value()));
    Some(to)
}

fn keys_text(base: i32, span: u8) -> String { format!("{} – {}", note_name(base.clamp(0, 116) as u8), note_name((base + span as i32 - 1).clamp(11, 127) as u8)) }

/// The base notes the "Keys" menu offers: only the Cs, so that the C of the layout is a C of the keyboard (owner 2026-12-27), and
/// only where all the slot's keys fit. A project saved with another note keeps it until an octave is chosen.
fn octaves(span: u8) -> impl Iterator<Item = i32> { (0..=128 - span as i32).step_by(12) }

/// The slot's key switches: its octave as an upright keyboard at the left, as in a piano roll (B at the top), and on each
/// key's row the note, the stroke's name and a few words on it. Free keys are dim.
fn key_list(ui: &mut egui::Ui, kind: percussion_core::kind::Kind, base: i32) {
    if kind == percussion_core::kind::Kind::BellPlates { return plate_keys(ui, kind, base); }
    const ROW: f32 = 27.0;
    const KEY_W: f32 = 110.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0 * ROW), Sense::hover());
    let painter = ui.painter_at(r);
    let font = egui::FontId::proportional;
    // height above the bottom of the keyboard, in rows, to y
    let y = |rows: f32| r.bottom() - rows * ROW;
    // name and description of each key ("" = free)
    let (hit, roll) = kind.hit_about();
    let effects = kind == percussion_core::kind::Kind::SoundEffects;
    let row = |off: usize| -> (String, String) {
        if kind == percussion_core::kind::Kind::Almglocken { let (w, f) = percussion_core::almglocken::bell(off); return (format!("{w:.0} cm bell"), format!("lowest tone about {f:.0} Hz")); }
        match off {
            0 => (if effects { "Slapstick" } else if kind.is_cranked() { "Push" } else if kind.is_shaken() { "Shake once" } else { "Hit" }.into(), hit.into()),
            1 if kind.has_roll() => (if kind.is_cranked() { "Turn" } else if kind.is_shaken() { "Shake" } else { "Roll" }.into(), roll.into()),
            5 | 7 | 9 | 11 => { let i = (off as u8 - 5) / 2; if kind.extra_has_single(i) { (kind.extra_names()[i as usize].into(), kind.extra_about(i).into()) } else { Default::default() } }
            2 if kind.extra_has_single(4) => (kind.extra_names()[4].into(), kind.extra_about(4).into()),
            3 | 6 | 8 | 10 => {
                let i = if off == 3 { 4 } else { (off as u8 - 6) / 2 };
                let name = kind.extra_names()[i as usize];
                if let Some((name, about)) = kind.extra_held(i) { (name.into(), about.into()) }
                else if !kind.extra_has_roll(i) { Default::default() }
                else if kind.extra_has_single(i) { (format!("{name}: roll"), "hold the key".into()) } // the roll of the key below
                else { (name.into(), kind.extra_about(i).into()) }
            }
            _ => Default::default(),
        }
    };
    let (dim, line) = (Color32::from_rgb(98, 89, 80), Stroke::new(1.0, Color32::from_rgb(40, 34, 29)));
    // the white keys, C at the bottom: they meet halfway behind the black keys
    for (off, from, to) in [(0, 0.0, 1.5), (2, 1.5, 3.5), (4, 3.5, 5.0), (5, 5.0, 6.5), (7, 6.5, 8.5), (9, 8.5, 10.5), (11, 10.5, 12.0)] {
        let used = !row(off).0.is_empty();
        let key = egui::Rect::from_min_max(Pos2::new(r.left(), y(to)), Pos2::new(r.left() + KEY_W, y(from)));
        painter.rect(key, 2.0, if used { Color32::from_rgb(222, 214, 202) } else { Color32::from_rgb(84, 77, 70) }, Stroke::new(1.0, Color32::from_rgb(24, 20, 17)), egui::StrokeKind::Inside);
    }
    for off in [1, 3, 6, 8, 10] {
        let used = !row(off).0.is_empty();
        let key = egui::Rect::from_min_max(Pos2::new(r.left(), y(off as f32 + 1.0) + 1.0), Pos2::new(r.left() + KEY_W * 0.62, y(off as f32) - 1.0));
        painter.rect(key, 2.0, if used { Color32::from_rgb(20, 17, 15) } else { Color32::from_rgb(58, 52, 47) }, Stroke::new(1.0, if used { ACCENT } else { Color32::from_rgb(24, 20, 17) }), egui::StrokeKind::Inside);
    }
    for off in 0..12 {
        let (name, about) = row(off);
        let used = !name.is_empty();
        let mid = y(off as f32 + 0.5);
        let x = r.left() + KEY_W + 16.0;
        if off > 0 { painter.hline(x..=r.right(), y(off as f32), line); }
        let put = |x: f32, text: &str, size: f32, col: Color32| { painter.text(Pos2::new(x, mid), egui::Align2::LEFT_CENTER, text, font(size), col); };
        put(x, &note_name((base + off as i32).clamp(0, 127) as u8), 11.5, if used { ACCENT } else { dim });
        put(x + 46.0, if used { &name } else { "free" }, if used { 14.0 } else { 11.5 }, if used { Color32::from_rgb(238, 232, 224) } else { dim });
        put(x + 220.0, &about, 12.0, Color32::from_rgb(170, 160, 148));
    }
}

/// The keys of the bell plates: a keyboard lying down, with the names of its Cs, and what a key does.
fn plate_keys(ui: &mut egui::Ui, kind: percussion_core::kind::Kind, base: i32) {
    let notes: Vec<i32> = (0..kind.span() as i32).map(|o| base + o).filter(|n| (0..=127).contains(n)).collect();
    let black = |n: i32| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
    ui.label(RichText::new(format!("{}: {}", keys_text(base, kind.span()), kind.hit_about().0)).size(13.0));
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 130.0), Sense::hover());
    let painter = ui.painter_at(r);
    let w = r.width() / notes.iter().filter(|&&n| !black(n)).count().max(1) as f32;
    let edge = Stroke::new(1.0, Color32::from_rgb(24, 20, 17));
    let mut x = r.left(); let mut blacks = vec![];
    for &n in &notes {
        if black(n) { blacks.push(x); continue; }
        painter.rect(egui::Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(w, 105.0)), 2.0, Color32::from_rgb(222, 214, 202), edge, egui::StrokeKind::Inside);
        if n % 12 == 0 { painter.text(Pos2::new(x + 0.5 * w, r.top() + 109.0), egui::Align2::CENTER_TOP, note_name(n as u8), egui::FontId::proportional(11.5), ACCENT); }
        x += w;
    }
    for x in blacks { painter.rect(egui::Rect::from_min_size(Pos2::new((x - 0.3 * w).max(r.left()), r.top()), Vec2::new(0.6 * w, 66.0)), 2.0, Color32::from_rgb(20, 17, 15), edge, egui::StrokeKind::Inside); }
}

/// A control's name with the number of the CC that moves it after it.
fn with_cc(name: &str, size: f32, strong: bool, cc: Option<u8>) -> egui::text::LayoutJob {
    let mut j = egui::text::LayoutJob::default();
    let col = if strong { Color32::from_rgb(242, 236, 226) } else { Color32::from_rgb(225, 220, 212) };
    j.append(name, 0.0, egui::TextFormat::simple(egui::FontId::proportional(size), col));
    if let Some(cc) = cc { j.append(&format!("CC{cc}"), 6.0, egui::TextFormat::simple(egui::FontId::proportional(9.5), Color32::from_rgb(140, 128, 114))); }
    j
}

/// Tabs of the selected slot's panel.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab { Playing, Spatial, Keys }

const LIST_W: f32 = 236.0;
/// height of the strip above the instrument list with the master level
const MASTER_H: f32 = 76.0;
const LINE: Color32 = Color32::from_rgb(58, 48, 40);
const DIV_NAMES: [&str; 7] = ["1/8", "1/8T", "1/16", "1/16T", "1/32", "1/32T", "1/64"];

/// The whole editor (also run headless by the layout test): the banner, the instruments down the left, the selected slot on the right.
pub fn draw(ui: &mut egui::Ui, p: &PercussionParams, setter: &ParamSetter, banner: Option<&egui::TextureHandle>) {
    // background: dark brown at the top to black at the bottom
    let full = ui.clip_rect();
    let mut mesh = egui::Mesh::default();
    let (top, bot) = (Color32::from_rgb(30, 24, 19), Color32::from_rgb(10, 9, 8));
    mesh.colored_vertex(full.left_top(), top); mesh.colored_vertex(full.right_top(), top);
    mesh.colored_vertex(full.right_bottom(), bot); mesh.colored_vertex(full.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2); mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.spacing_mut().item_spacing.y = 6.0;

    let sel_id = ui.scope_id().with("selected_slot");
    let tab_id = ui.scope_id().with("tab");
    let mut sel: usize = ui.data(|m| m.get_temp(sel_id)).unwrap_or(0).min(MAX_SLOTS - 1);
    let first_tab = match std::env::var("GUI_TAB").ok().filter(|_| cfg!(test)).as_deref() { Some("spatial") => Tab::Spatial, Some("keys") => Tab::Keys, _ => Tab::Playing };
    let mut tab: Tab = ui.data(|m| m.get_temp(tab_id)).or_else(|| if cfg!(test) { ui.data(|m| m.get_temp(egui::Id::unique("first_tab"))) } else { None }).unwrap_or(first_tab);
    let active: Vec<usize> = (0..MAX_SLOTS).filter(|&k| p.slots[k].kind.value() != KindP::Off).collect();
    if !active.contains(&sel) { if let Some(&k) = active.first() { sel = k; } }

    // the banner across the top, edge to edge, with the version at its lower right
    let w = full.width();
    let h = if let Some(t) = banner { let [tw, th] = t.size(); w * th as f32 / tw as f32 } else { w * BANNER_ASPECT };
    let brect = egui::Rect::from_min_size(full.min, Vec2::new(w, h));
    if let Some(t) = banner {
        ui.painter().image(t.id(), brect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        ui.painter().text(brect.left_center() + Vec2::new(18.0, 0.0), egui::Align2::LEFT_CENTER, "Physical Percussion", egui::FontId::proportional(30.0), Color32::from_rgb(240, 232, 215));
    }
    // ---- left: the instruments in use
    let left = egui::Rect::from_min_max(Pos2::new(full.left(), brect.bottom()), Pos2::new(full.left() + LIST_W, full.bottom()));
    ui.painter().rect_filled(left, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 70));
    ui.painter().vline(left.right(), left.y_range(), Stroke::new(1.0, LINE));
    ui.painter().text(left.left_bottom() + Vec2::new(14.0, -8.0), egui::Align2::LEFT_BOTTOM, format!("v{}", env!("CARGO_PKG_VERSION")),
        egui::FontId::proportional(10.5), Color32::from_rgb(120, 108, 92));
    // at the top, above the list and apart from any slot: the level of the whole plugin
    let strip = egui::Rect::from_min_max(left.min, Pos2::new(left.right(), left.top() + MASTER_H));
    ui.painter().hline(strip.x_range(), strip.bottom(), Stroke::new(1.0, LINE));
    ui.painter().text(strip.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, "Master", egui::FontId::proportional(18.0), ACCENT);
    let mut mui = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(Pos2::new(strip.right() - 86.0, strip.top() + 5.0), strip.max)).layout(egui::Layout::top_down(egui::Align::Min)));
    knob(&mut mui, "", &p.gain, setter, 38.0, None).on_hover_text("The level of all instruments together");
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(left.min + Vec2::new(14.0, MASTER_H + 10.0), left.max - Vec2::new(14.0, 26.0))).layout(egui::Layout::top_down(egui::Align::Min)));
    {
        let ui = &mut lui;
        ui.label(RichText::new("Instruments").size(18.0).color(ACCENT));
        ui.label(RichText::new(format!("{} / {} slots", active.len(), MAX_SLOTS)).size(11.0).color(Color32::GRAY));
        ui.add_space(2.0);
        let first_off = (0..MAX_SLOTS).find(|&k| p.slots[k].kind.value() == KindP::Off);
        ui.add_enabled_ui(first_off.is_some(), |ui| {
            ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
            ui.menu_button(RichText::new("+ Add instrument").color(ACCENT), |ui| {
                for (i, &kp) in KIND_P.iter().enumerate().filter(|(_, k)| k.offered()) {
                    if ui.button(KIND_NAMES[i]).clicked() {
                        if let Some(k) = first_off { add_slot(p, setter, k, kp); sel = k; }
                        ui.close();
                    }
                }
            }).response.on_disabled_hover_text("All 12 slots are in use");
        });
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("slot_list").auto_shrink([false, false]).show(ui, |ui| {
            if active.is_empty() {
                ui.label(RichText::new("No instruments. Add one above.").size(12.0).color(Color32::GRAY));
            }
            for &k in &active {
                let sl = &p.slots[k];
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
                let painter = ui.painter();
                if k == sel {
                    painter.rect(r, 5.0, Color32::from_rgb(28, 52, 74), Stroke::new(1.0, Color32::from_rgb(44, 100, 150)), egui::StrokeKind::Inside);
                    painter.rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 2.0, Color32::from_rgb(60, 150, 230));
                } else if resp.hovered() {
                    painter.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(255, 240, 220, 14));
                }
                painter.text(r.left_center() + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, format!("{:02}", k + 1), egui::FontId::proportional(12.0), Color32::from_rgb(150, 140, 128));
                painter.text(r.left_top() + Vec2::new(38.0, 5.0), egui::Align2::LEFT_TOP, KIND_NAMES[sl.kind.value() as usize], egui::FontId::proportional(14.5), Color32::from_rgb(238, 232, 224));
                painter.text(r.left_top() + Vec2::new(38.0, 25.0), egui::Align2::LEFT_TOP, format!("MIDI Ch {} · {}", sl.channel.value(), keys_text(sl.base.value(), sl.kind.value().kind().map_or(12, |k| k.span()))),
                    egui::FontId::proportional(10.5), Color32::from_rgb(150, 140, 128));
                if resp.clicked() { sel = k; }
            }
        });
    }

    // ---- right: the selected slot
    let right = egui::Rect::from_min_max(Pos2::new(left.right() + 1.0, brect.bottom()), full.max);
    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
    egui::ScrollArea::vertical().id_salt("slot_panel").auto_shrink([false, false]).show(&mut rui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 12, bottom: 14 }).show(ui, |ui| {
            let sl = &p.slots[sel];
            let Some(kind) = sl.kind.value().kind() else {
                ui.label(RichText::new("No instrument. Add one with “+ Add instrument” on the left.").color(Color32::GRAY));
                return;
            };
            // the Sound Effects: the size, beater and position are the hammer's, nothing rolls, and CC11 is for the wind and the thunder
            let effects = kind == percussion_core::kind::Kind::SoundEffects;
            // heading: slot number and instrument, Duplicate / Remove at the right
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("SLOT {:02}", sel + 1)).size(11.0).strong().color(ACCENT));
                    ui.label(RichText::new(kind.name()).size(24.0).color(Color32::from_rgb(242, 236, 226)));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(12.0, 5.0);
                    if ui.button("Remove").on_hover_text("Turn this slot off").clicked() {
                        set(setter, &sl.kind, KindP::Off);
                        if let Some(&k) = active.iter().find(|&&k| k != sel) { sel = k; }
                    }
                    let can_dup = active.len() < MAX_SLOTS;
                    if ui.add_enabled(can_dup, egui::Button::new("Duplicate")).on_hover_text("Copy this slot to a free slot, on a MIDI channel of its own")
                        .on_disabled_hover_text("All 12 slots are in use").clicked() {
                        if let Some(k) = duplicate_slot(p, setter, sel) { sel = k; }
                    }
                });
            });
            ui.add_space(4.0);
            // instrument, size, MIDI channel, keys
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(255, 240, 220, 8)).stroke(Stroke::new(1.0, LINE)).corner_radius(6)
                .inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                let cw = ((ui.available_width() - 3.0 * 12.0) / 4.0).floor();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let col = |ui: &mut egui::Ui, name: &str, f: &mut dyn FnMut(&mut egui::Ui)| {
                        ui.allocate_ui_with_layout(Vec2::new(cw, 48.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(cw); caption(ui, name); f(ui); });
                    };
                    col(ui, "Instrument", &mut |ui| {
                        let cur = sl.kind.value();
                        egui::ComboBox::from_id_salt(("kind", sel)).width(cw - 8.0).selected_text(KIND_NAMES[cur as usize]).show_ui(ui, |ui| {
                            for (i, &kp) in KIND_P.iter().enumerate().filter(|(_, k)| k.offered() || **k == cur) {
                                if ui.selectable_label(kp == cur, KIND_NAMES[i]).clicked() && kp != cur { set_kind(sl, setter, kp); }
                            }
                        });
                    });
                    col(ui, if effects { "Hammer strikes" } else { "Size" }, &mut |ui| {
                        if kind.sizes().len() > 1 { int_combo(ui, ("size", sel), &sl.size, setter, cw - 8.0, kind.sizes_in_order().into_iter().map(i32::from), &|v| kind.size(v.max(0) as u8).name.to_string()); }
                        else { ui.add_space(3.0); ui.label(kind.size(0).name); }
                    });
                    col(ui, "MIDI channel", &mut |ui| { int_combo(ui, ("ch", sel), &sl.channel, setter, cw - 8.0, 1..=16, &|v| v.to_string()); });
                    col(ui, "Keys", &mut |ui| { int_combo(ui, ("base", sel), &sl.base, setter, cw - 8.0, octaves(kind.span()), &|b| keys_text(b, kind.span())); });
                });
            });
            ui.add_space(8.0);
            // tabs
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 30.0;
                for (t, name) in [(Tab::Playing, "Playing"), (Tab::Spatial, "Spatial"), (Tab::Keys, "Keys")] {
                    let on = tab == t;
                    let r = ui.add(egui::Label::new(RichText::new(name).size(15.0).color(if on { ACCENT } else { Color32::from_rgb(170, 160, 148) })).sense(Sense::click()));
                    if on { ui.painter().hline(r.rect.x_range(), r.rect.bottom() + 5.0, Stroke::new(2.0, ACCENT)); }
                    if r.clicked() { tab = t; }
                }
            });
            { let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover()); ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0, LINE)); }
            ui.add_space(6.0);

            match tab {
                Tab::Playing => {
                    let choice = kind.beaters().iter().filter(|b| !b.is_reserved()).count() > 1; // CC21 has something to choose
                    ui.label(with_cc(if effects { "Hammer" } else { "Beater" }, 13.5, true, choice.then_some(CC_BEATER)));
                    ui.horizontal(|ui| {
                        let cur = sl.beater.value();
                        let nb = kind.beaters().len() as i32;
                        // the beater the parameter plays (an index past the list = the last; a reserved place = the first)
                        let shown = if cur >= MAX_BEATERS as i32 { -1 } else {
                            let j = cur.min(nb - 1);
                            if kind.beaters()[j as usize].is_reserved() { 0 } else { j }
                        };
                        for (i, b) in kind.beaters().iter().enumerate() {
                            if b.is_reserved() { continue; }
                            let i = i as i32;
                            let on = shown == i;
                            if pill(ui, on, b.name).clicked() && !on { set(setter, &sl.beater, i); }
                        }
                        let custom = cur >= MAX_BEATERS as i32;
                        if pill(ui, custom, "Custom").on_hover_text("Your own hardness, mass and contact radius").clicked() && !custom {
                            set(setter, &sl.beater, MAX_BEATERS as i32);
                        }
                        if kind == percussion_core::kind::Kind::GranCassa {
                            ui.add_space(24.0);
                            let mut b = sl.muffle.value();
                            if ui.checkbox(&mut b, "Muffle").on_hover_text("A cloth on the head").changed() { set(setter, &sl.muffle, b); }
                        }
                        if kind == percussion_core::kind::Kind::Snare {
                            ui.add_space(24.0);
                            let mut b = sl.snares.value();
                            if ui.checkbox(&mut b, with_cc("Snares on", 12.5, false, Some(CC_SNARES))).on_hover_text("CC22: 64–127 on, 0–63 off").changed() { set(setter, &sl.snares, b); }
                        }
                    });
                    divider(ui);
                    if !kind.is_tuned() {
                    ui.horizontal(|ui| {
                        if !kind.is_cranked() && !kind.is_shaken() && !effects { ui.label(with_cc("Roll speed", 13.5, true, Some(CC_ROLL_SPEED))); ui.add_space(14.0); }
                        if kind.has_roll() || effects {
                            ui.label(with_cc(if effects { "Strength of the held wind and thunder" } else if kind.is_cranked() { "Turning speed" } else if kind.is_shaken() { "Shaking strength" } else { "Roll strength" }, 11.5, false, Some(CC_ROLL_DYN)));
                        }
                    });
                    if !kind.is_cranked() && !kind.is_shaken() && !effects { ui.horizontal(|ui| {
                        let tips = ["Strokes per second (the knob)", "Strokes per beat of the host tempo", "The knob's speed at middle dynamics, faster when louder"];
                        let cur = sl.roll_mode.value();
                        for (i, n) in ["Free", "Tempo sync", "Linked"].iter().enumerate() {
                            let v = crate::RollModeP::from_index(i);
                            if pill(ui, cur == v, n).on_hover_text(tips[i]).clicked() && cur != v { set(setter, &sl.roll_mode, v); }
                        }
                        if cur == crate::RollModeP::Sync {
                            ui.add_space(16.0);
                            caption(ui, "Note");
                            let d = sl.roll_div.value();
                            for (i, n) in DIV_NAMES.iter().enumerate() {
                                let v = crate::DivP::from_index(i);
                                if pill(ui, d == v, n).clicked() && d != v { set(setter, &sl.roll_div, v); }
                            }
                        }
                    }); }
                    divider(ui);
                    }
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        KNOB_CELL.with(|c| c.set(if effects { 112.0 } else { 84.0 }));
                        // the snare's position at its top is Auto (the spot follows the dynamics, docs/SPEC.md §4b)
                        if kind.is_cranked() || kind.is_shaken() {} // nothing is struck
                        else if kind == percussion_core::kind::Kind::Snare && sl.position.value() as f64 >= percussion_core::snare::POSITION_AUTO {
                            knob_t(ui, with_cc("Position", 11.5, false, Some(CC_POSITION)), &sl.position, setter, 44.0, None, Some(("Auto".to_string(), false)), kind.default_position() as f32);
                        } else {
                            knob_t(ui, with_cc(if effects { "Hammer spot" } else { "Position" }, 11.5, false, Some(CC_POSITION)), &sl.position, setter, 44.0, None, None, kind.default_position() as f32);
                        }
                        if kind.is_tuned() || kind.is_cranked() || kind.is_shaken() || effects {} // no rolls
                        else if sl.roll_mode.value() == crate::RollModeP::Sync {
                            let t = format!("{} (sync)", DIV_NAMES[sl.roll_div.value() as usize]);
                            knob_t(ui, RichText::new("Roll speed").size(11.5), &sl.roll_rate, setter, 44.0, None, Some((t, false)), kind.default_roll_rate() as f32);
                        } else {
                            knob_t(ui, RichText::new("Roll speed").size(11.5), &sl.roll_rate, setter, 44.0, None, None, kind.default_roll_rate() as f32);
                        }
                        knob(ui, RichText::new("Level").size(11.5), &sl.gain, setter, 44.0, None);
                        knob(ui, RichText::new("Humanize").size(11.5), &sl.humanize, setter, 44.0, None);
                        KNOB_CELL.with(|c| c.set(0.0));
                        ui.add_space(8.0);
                        // where the slot stands, with a way to its tab
                        egui::Frame::new().stroke(Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(egui::Margin::same(10)).show(ui, |ui| { ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.set_min_width(ui.available_width().min(140.0));
                            ui.label(RichText::new("Spatial").size(13.0).strong().color(ACCENT));
                            ui.label(RichText::new(if effects { "Pan for each sound".to_string() } else { format!("Pan {}", sl.pan.normalized_value_to_string(sl.pan.unmodulated_normalized_value(), true)) }).size(11.5).color(Color32::LIGHT_GRAY));
                            ui.label(RichText::new(format!("Distance {}", sl.distance.normalized_value_to_string(sl.distance.unmodulated_normalized_value(), true))).size(11.5).color(Color32::LIGHT_GRAY));
                            if ui.add(egui::Label::new(RichText::new("Open tab »").size(12.0).color(ACCENT)).sense(Sense::click())).clicked() { tab = Tab::Spatial; }
                        }); });
                    });
                    // the second row: under Position the hand (CC64), then the Custom beater's own values
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        KNOB_CELL.with(|c| c.set(84.0));
                        // the Piatti's is a sustain pedal: the same values, named from the other side (docs/SPEC.md §4h)
                        if kind.hand_waits() {
                            let t = if sl.mute.value() >= 64 { "On" } else { "Off" };
                            knob_t(ui, with_cc("Sustain", 11.5, false, Some(CC_DAMP)), &sl.mute, setter, 44.0, None, Some((t.to_string(), false)), kind.default_mute() as i32)
                                .on_hover_text("As a sustain pedal. On (64–127): rings on after the key is released. Off (0–63): the sound stops when the key is released.");
                        } else if kind.hand_gradual() {
                            let v = sl.mute.value(); let t = if v >= 64 { "Off".to_string() } else { format!("{} %", (64 - v) * 100 / 64) };
                            knob_t(ui, with_cc("Mute", 11.5, false, Some(CC_DAMP)), &sl.mute, setter, 44.0, None, Some((t, false)), kind.default_mute() as i32)
                                .on_hover_text("A hand or mallet pressed on the metal. 64–127: off, rings. From 63 down to 0: harder and harder, so the sound fades faster.");
                        } else if kind.takes_hand() { knob(ui, with_cc("Mute", 11.5, false, Some(CC_DAMP)), &sl.mute, setter, 44.0, None).on_hover_text(if kind.has_muted() {
                            "A hand on the instrument. On (0–63): stops the sound, strokes are muted. Off (64–127): rings."
                        } else { "A hand on the instrument. On (0–63): stops the sound. Off (64–127): rings." }); }
                        if kind == percussion_core::kind::Kind::Castanets {
                            knob(ui, with_cc("Flam", 11.5, false, Some(CC_SPREAD)), &sl.spread, setter, 44.0, None)
                                .on_hover_text("Both hands (F, A): how much later the second castanet comes. CC23: 0 together, 127 = 50 ms.");
                        }
                        if sl.beater.value() >= MAX_BEATERS as i32 {
                            { let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 100.0), Sense::hover()); ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, LINE)); }
                            KNOB_CELL.with(|c| c.set(100.0));
                            knob(ui, RichText::new("Beater hardness").size(11.5), &sl.custom_hardness, setter, 44.0, None);
                            knob(ui, RichText::new("Beater mass").size(11.5), &sl.custom_mass, setter, 44.0, None);
                            knob(ui, RichText::new("Beater radius").size(11.5), &sl.custom_radius, setter, 44.0, None);
                        }
                        KNOB_CELL.with(|c| c.set(0.0));
                    });
                }
                Tab::Spatial => {
                    if effects { ui.label(RichText::new("Pan").size(13.5).strong()); }
                    ui.horizontal_top(|ui| {
                        KNOB_CELL.with(|c| c.set(96.0));
                        if effects {
                            for (name, p) in crate::PART_NAMES.iter().zip(sl.part_pans()) { knob(ui, RichText::new(*name).size(11.5), p, setter, 48.0, None); }
                        } else { knob_t(ui, RichText::new("Pan").size(11.5), &sl.pan, setter, 48.0, None, None, kind.default_pan() as f32); }
                        ui.vertical(|ui| {
                            knob(ui, RichText::new("Distance").size(11.5), &sl.distance, setter, 48.0, None);
                            let mut b = sl.distance_level.value();
                            if ui.checkbox(&mut b, RichText::new("lowers level").size(11.0)).on_hover_text("Distance also lowers the level (1/d)").changed() {
                                set(setter, &sl.distance_level, b);
                            }
                        });
                        KNOB_CELL.with(|c| c.set(0.0));
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("Pan: where the instrument stands on the stage (±100 % = ±3 m, seen from the audience). \
                        Distance: from the instrument to the listener; below 0.2 m a close microphone. \"lowers level\": farther is also quieter.")
                        .size(11.0).color(Color32::GRAY));
                }
                Tab::Keys => {
                    key_list(ui, kind, sl.base.value());
                }
            }
        });
    });
    ui.data_mut(|m| { m.insert_temp(sel_id, sel); m.insert_temp(tab_id, tab); });
}

pub const WINDOW: (f32, f32) = (1000.0, 700.0);

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::prelude::{ParamPtr, PluginApi};
    struct Fake;
    impl GuiContextInner for Fake {
        fn plugin_api(&self) -> PluginApi { PluginApi::Vst3 }
        unsafe fn raw_begin_set_parameter(&self, _p: ParamPtr) {}
        unsafe fn raw_set_parameter_normalized(&self, p: ParamPtr, v: f32) { unsafe { p._internal_set_normalized_value(v); } }
        unsafe fn raw_end_set_parameter(&self, _p: ParamPtr) {}
        fn get_state(&self) -> nice_plug::prelude::PluginState { unimplemented!() }
        fn set_state(&self, _s: nice_plug::prelude::PluginState) {}
        fn request_restart(&self) {}
    }
    /// every slot taken, as the tests of a rack in use want it
    fn full() -> PercussionParams { PercussionParams::with_slots(percussion_core::rack::default_config()) }

    /// A new plugin holds no instrument; the first one added goes to slot 1 on channel 1 with its usual settings, and the last can be removed again.
    #[test]
    fn starts_empty_and_takes_instruments() {
        let p = PercussionParams::default();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        // the words on the screen
        let words = || {
            let ctx = egui::Context::default();
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW.0, WINDOW.1))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| { draw(ui, &p, &setter, None); });
            out.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>().join("|")
        };
        assert!(words().contains("0 / 12 slots") && !words().contains("SLOT 01"), "{}", words());
        add_slot(&p, &setter, 0, KindP::Piatti);
        add_slot(&p, &setter, 1, KindP::Snare);
        let (a, b) = (&p.slots[0], &p.slots[1]);
        assert_eq!((a.kind.value(), a.channel.value(), a.mute.value()), (KindP::Piatti, 1, 0));
        assert_eq!((b.kind.value(), b.channel.value(), b.size.value(), b.position.value(), b.roll_rate.value()), (KindP::Snare, 2, 1, 1.0, 8.0));
        assert!((a.pan.value() + 0.7).abs() < 1e-6 && (b.pan.value() + 0.5).abs() < 1e-6);
        assert!(words().contains("2 / 12 slots") && words().contains("SLOT 01"), "{}", words());
        for k in 0..2 { set(&setter, &p.slots[k].kind, KindP::Off); }
        assert!(words().contains("0 / 12 slots"));
    }

    /// The slapstick, hammer, wind machine and thunder sheet are offered as the Sound Effects only.
    #[test]
    fn effects_are_offered_as_one() {
        let offered: Vec<&str> = KIND_P.iter().zip(KIND_NAMES).filter(|(k, _)| k.offered()).map(|(_, n)| n).collect();
        assert_eq!(offered.len(), 14);
        assert!(offered.contains(&"Sound Effects") && !["Off", "Slapstick", "Hammer", "Wind Machine", "Thunder Sheet"].iter().any(|n| offered.contains(n)));
        for (k, n) in KIND_P.iter().zip(KIND_NAMES).skip(1) { assert_eq!(k.kind().unwrap().name(), n); }
    }

    /// Lay the editor out without a window and check the selected slot's panel fits it (the instrument list on the left scrolls).
    #[test]
    fn editor_fits_the_window() {
        let p = full();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        for (custom, tab) in [(false, Tab::Playing), (true, Tab::Playing), (true, Tab::Spatial), (true, Tab::Keys)] {
            if custom { set(&setter, &p.slots[0].beater, MAX_BEATERS as i32); }
            let ctx = egui::Context::default();
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique("first_tab"), tab));
            let mut right = 0f32; let mut bottom = 0f32;
            for _ in 0..3 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW.0, WINDOW.1))), ..Default::default() };
                let out = ctx.run_ui(input, |ui| { draw(ui, &p, &setter, None); });
                right = 0.0; bottom = 0.0;
                for cs in &out.shapes {
                    if !matches!(cs.shape, egui::Shape::Text(_) | egui::Shape::Circle(_) | egui::Shape::Rect(_)) { continue; }
                    let r = cs.shape.visual_bounding_rect();
                    if r.is_finite() && r.width() < WINDOW.0 - 40.0 && r.top() > WINDOW.0 * BANNER_ASPECT && r.left() > LIST_W { right = right.max(r.max.x); bottom = bottom.max(r.max.y); }
                }
            }
            println!("custom beater {custom}, {tab:?}: content right edge {right:.0} px, bottom {bottom:.0} px (window {} x {})", WINDOW.0, WINDOW.1);
            assert!(right <= WINDOW.0 - 12.0 && bottom <= WINDOW.1, "custom {custom}, {tab:?}: content runs to {right} x {bottom} px");
        }
    }
    /// A still window asks for no more frames, and the frames egui asks for after a click are enough to show its result.
    #[test]
    fn no_repaint_while_nothing_changes() {
        let p = full();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        let ctx = egui::Context::default();
        style(&ctx);
        let mut t = 0.0;
        let mut frame = |events: Vec<egui::Event>| {
            t += 0.05;
            let input = egui::RawInput { time: Some(t), events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW.0, WINDOW.1))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| { draw(ui, &p, &setter, None); });
            (out.viewport_output[&egui::ViewportId::ROOT].repaint_delay, format!("{:?}", out.shapes))
        };
        // runs frames while egui wants one within a second; the last picture
        let mut settle = |mut events: Vec<egui::Event>| {
            for _ in 0..100 {
                let (delay, shapes) = frame(std::mem::take(&mut events));
                if delay > std::time::Duration::from_secs(1) { return shapes; }
            }
            panic!("the window never stops asking for frames");
        };
        let first = settle(vec![]);
        // click another instrument in the list
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let pos = Pos2::new(100.0, WINDOW.0 * BANNER_ASPECT + 200.0);
        settle(vec![egui::Event::PointerMoved(pos)]);
        settle(vec![button(pos, true)]);
        let clicked = settle(vec![button(pos, false)]);
        assert_ne!(first, clicked, "the click selected nothing");
        assert_eq!(clicked, settle(vec![]), "the click's result needed another frame");
    }

    /// A new instrument brings its usual size, first beater and stage place.
    #[test]
    fn choosing_an_instrument() {
        let p = full();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        let sl = &p.slots[11];
        set_kind(sl, &setter, KindP::GranCassa);
        assert_eq!((sl.kind.value(), sl.size.value(), sl.beater.value()), (KindP::GranCassa, 2, 0));
        assert!((sl.pan.value() + 0.8).abs() < 1e-6);
    }

    /// An instrument put into a used slot starts from its initial values, whatever the one before it was set to.
    #[test]
    fn a_new_instrument_keeps_nothing_of_the_old() {
        let fake = Fake; let setter = ParamSetter::new(&fake);
        let values = |p: &PercussionParams| -> Vec<(String, f32)> {
            p.param_map().into_iter().filter(|(id, _, _)| id.ends_with("_1")).map(|(id, ptr, _)| (id, unsafe { ptr.unmodulated_normalized_value() })).collect()
        };
        for (i, &new) in KIND_P.iter().enumerate().skip(1) {
            let old = if new == KindP::GranCassa { KindP::Piatti } else { KindP::GranCassa };
            // the reference: a slot that never held anything else
            let clean = PercussionParams::default();
            add_slot(&clean, &setter, 0, new);
            for replace in [false, true] {
                let p = PercussionParams::default();
                add_slot(&p, &setter, 0, old);
                for (id, ptr, _) in p.param_map() {
                    // everything moved away from its default; the instrument itself and, when it is only replaced, the slot's channel and keys stay
                    if id.ends_with("_1") && id != "kind_1" && !(replace && (id == "ch_1" || id == "base_1")) {
                        unsafe { let v = if ptr.default_normalized_value() > 0.5 { 0.1 } else { 0.9 }; fake.raw_set_parameter_normalized(ptr, v); }
                    }
                }
                if replace { set_kind(&p.slots[0], &setter, new); } else { set(&setter, &p.slots[0].kind, KindP::Off); add_slot(&p, &setter, 0, new); }
                assert_eq!(values(&p), values(&clean), "{} (replace: {replace})", KIND_NAMES[i]);
            }
        }
    }

    /// Duplicate goes to the first Off slot on a free MIDI channel; Add takes a free channel when the slot's own is in use.
    /// The "Keys" menu goes by octaves; a base note from an older project that is not a C stays as saved.
    #[test]
    fn keys_go_by_octaves() {
        let v: Vec<i32> = octaves(12).collect();
        assert_eq!((v.len(), v[0], v[9]), (10, 0, 108));
        for k in KIND_P.iter().filter_map(|k| k.kind()) {
            assert!(octaves(k.span()).all(|b| b % 12 == 0 && b + k.span() as i32 <= 128));
            assert!(octaves(k.span()).any(|b| b == k.default_base() as i32));
        }
        let p = full();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        set(&setter, &p.slots[0].base, 29);
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| { draw(ui, &p, &setter, None); });
        assert_eq!(p.slots[0].settings().base, 29);
    }

    #[test]
    fn duplicate_and_add() {
        let p = full();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        assert!(duplicate_slot(&p, &setter, 0).is_none()); // all twelve slots are taken
        set(&setter, &p.slots[11].kind, KindP::Off);
        set(&setter, &p.slots[0].beater, 2);
        set(&setter, &p.slots[0].muffle, true);
        let k = duplicate_slot(&p, &setter, 0).unwrap();
        let (a, b) = (&p.slots[0], &p.slots[k]);
        assert_eq!(k, 11);
        assert_eq!((b.kind.value(), b.size.value(), b.beater.value(), b.muffle.value()), (a.kind.value(), a.size.value(), 2, true));
        assert_eq!(b.channel.value(), 12); // 1..11 are taken
        assert!(duplicate_slot(&p, &setter, 0).is_none()); // no Off slot left
        set(&setter, &p.slots[11].kind, KindP::Off);
        set(&setter, &p.slots[1].channel, 12); // slot 12's own channel is taken: the lowest free one
        add_slot(&p, &setter, 11, KindP::Triangle);
        assert_eq!((p.slots[11].kind.value(), p.slots[11].channel.value()), (KindP::Triangle, 2));
    }

    /// GUI_SNAPSHOT=path.png: draw the editor (every slot taken; GUI_EMPTY=1: as a new plugin opens) into a PNG with a small software rasteriser,
    /// so the layout can be looked at without a host.
    #[test]
    fn snapshot() {
        let Ok(path) = std::env::var("GUI_SNAPSHOT") else { return };
        let p = if std::env::var("GUI_EMPTY").is_ok() { PercussionParams::default() } else { full() };
        let fake = Fake; let setter = ParamSetter::new(&fake);
        if std::env::var("GUI_SNARE").is_ok() { set_kind(&p.slots[0], &setter, crate::KindP::Snare); }
        if let Some(k) = std::env::var("GUI_KIND").ok().and_then(|k| k.parse::<usize>().ok()) { set_kind(&p.slots[0], &setter, KIND_P[k]); }
        if std::env::var("GUI_CUSTOM").is_ok() { set(&setter, &p.slots[0].beater, MAX_BEATERS as i32); }
        let ctx = egui::Context::default();
        style(&ctx);
        let banner = load_banner(&ctx);
        let scale = 2.0f32;
        let mut textures: std::collections::HashMap<egui::TextureId, (usize, usize, Vec<Color32>)> = Default::default();
        let mut prims = vec![];
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW.0, WINDOW.1))), ..Default::default() };
            ctx.set_pixels_per_point(scale);
            let out = ctx.run_ui(input, |ui| { draw(ui, &p, &setter, banner.as_ref()); });
            let mut out = out; for (id, ds) in std::mem::take(&mut out.textures_delta.set) { for d in ds {
                let (w, h) = (d.image.width(), d.image.height());
                let px: Vec<Color32> = match &d.image { egui::ImageData::Color(c) => c.pixels.clone() };
                let e = textures.entry(id).or_insert((w, h, vec![Color32::TRANSPARENT; w * h]));
                if let Some([x0, y0]) = d.pos {
                    for y in 0..h { for x in 0..w { e.2[(y0 + y) * e.0 + x0 + x] = px[y * w + x]; } }
                } else { *e = (w, h, px); }
            } }
            prims = ctx.tessellate(std::mem::take(&mut out.shapes), scale);
        }
        let (w, h) = ((WINDOW.0 * scale) as usize, (WINDOW.1 * scale) as usize);
        let mut img = vec![[0f32; 3]; w * h];
        for cp in &prims {
            let egui::epaint::Primitive::Mesh(m) = &cp.primitive else { continue };
            let tex = textures.get(&m.texture_id);
            let clip = cp.clip_rect;
            let (cx0, cy0, cx1, cy1) = ((clip.min.x * scale).max(0.0) as i32, (clip.min.y * scale).max(0.0) as i32, (clip.max.x * scale).min(w as f32) as i32, (clip.max.y * scale).min(h as f32) as i32);
            for t in m.indices.chunks(3) {
                let v = [m.vertices[t[0] as usize], m.vertices[t[1] as usize], m.vertices[t[2] as usize]];
                let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * scale, v.pos.y * scale)).collect();
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area.abs() < 1e-6 { continue; }
                let x0 = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(cx0 as f32) as i32;
                let x1 = p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil().min(cx1 as f32) as i32;
                let y0 = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(cy0 as f32) as i32;
                let y1 = p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil().min(cy1 as f32) as i32;
                for y in y0..y1 { for x in x0..x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                    let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue; }
                    let mut c = [0f32; 4];
                    for k in 0..4 { c[k] = (w0 * v[0].color.to_array()[k] as f32 + w1 * v[1].color.to_array()[k] as f32 + w2 * v[2].color.to_array()[k] as f32) / 255.0; }
                    if let Some((tw, th, tp)) = tex {
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x; let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let (tx, ty) = (((u * *tw as f32) as usize).min(tw - 1), ((vv * *th as f32) as usize).min(th - 1));
                        let s = tp[ty * tw + tx].to_array();
                        for k in 0..4 { c[k] *= s[k] as f32 / 255.0; }
                    }
                    // premultiplied alpha over
                    let d = &mut img[y as usize * w + x as usize];
                    for k in 0..3 { d[k] = c[k] + d[k] * (1.0 - c[3]); }
                } }
            }
        }
        let f = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb); enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        let data: Vec<u8> = img.iter().flat_map(|c| c.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8)).collect();
        wr.write_image_data(&data).unwrap();
    }
}