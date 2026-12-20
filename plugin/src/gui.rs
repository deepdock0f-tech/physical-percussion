//! Editor (egui), after physical-timpani's (same look, knobs and sections; owner 2026-12-19: "physical timpaniと同じような
//! UIにして"). Top: one row per slot (instrument, size, MIDI channel, keys); below: the selected slot's playing
//! settings as knobs, with the rack's Humanize / Output after a divider, as the timpani's Playing row. Knobs: drag up /
//! down (Shift = fine), double-click = default. The GUI only reads and sets parameters.
use crate::{KindP, PercussionParams, SlotParams, KIND_P};
use egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};
use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;
use nice_plug_egui::widgets::ParamSlider;
use nice_plug_egui::NiceEguiApp;
use percussion_core::keymap::note_name;
use percussion_core::kind::MAX_BEATERS;
use percussion_core::rack::MAX_SLOTS;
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
fn knob<P: Param>(ui: &mut egui::Ui, label: &str, p: &P, setter: &ParamSetter, d: f32, snap: Option<&dyn Fn(f32) -> f32>) {
    knob_t(ui, label, p, setter, d, snap, None)
}

/// `text` replaces the value shown under the knob (with a warning colour when it says the value is limited).
fn knob_t<P: Param>(ui: &mut egui::Ui, label: &str, p: &P, setter: &ParamSetter, d: f32, snap: Option<&dyn Fn(f32) -> f32>, text: Option<(String, bool)>) {
    let w = (d + 30.0).max(68.0).max(KNOB_CELL.with(|c| c.get()));
    ui.allocate_ui_with_layout(Vec2::new(w, d + if label.is_empty() { 30.0 } else { 56.0 }), egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_width(w);
        if !label.is_empty() { ui.label(RichText::new(label).size(11.5)); }
        ui.add_space(if label.is_empty() { 5.0 } else { 7.0 }); // the arc sits outside the knob: keep it clear of the name above and the value below
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click_and_drag());
        ui.add_space(if label.is_empty() { 2.0 } else { 5.0 });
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
            setter.begin_set_parameter(p); setter.set_parameter_normalized(p, p.default_normalized_value()); setter.end_set_parameter(p);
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
        resp.on_hover_text("Drag up / down (Shift: fine). Double-click: default.");
    });
}

/// One button per variant of an enum parameter.
fn choice<T: Enum + PartialEq + Copy + Send + Sync + 'static>(ui: &mut egui::Ui, p: &EnumParam<T>, setter: &ParamSetter, names: &[&str]) {
    choice_tips(ui, p, setter, names, &[]);
}

/// `choice` with a hover text per option (an empty or short `tips` leaves the rest without one).
fn choice_tips<T: Enum + PartialEq + Copy + Send + Sync + 'static>(ui: &mut egui::Ui, p: &EnumParam<T>, setter: &ParamSetter, names: &[&str], tips: &[&str]) {
    ui.horizontal(|ui| {
        let cur = p.value().to_index();
        for (i, n) in names.iter().enumerate() {
            let mut r = ui.selectable_label(cur == i, *n);
            if let Some(t) = tips.get(i) { r = r.on_hover_text(*t); }
            if r.clicked() && cur != i {
                setter.begin_set_parameter(p); setter.set_parameter(p, T::from_index(i)); setter.end_set_parameter(p);
            }
        }
    });
}

fn row<P: Param>(ui: &mut egui::Ui, label: &str, p: &P, setter: &ParamSetter) {
    ui.label(label);
    ui.add(ParamSlider::for_param(p, setter).with_width(150.0));
    ui.end_row();
}

/// Gold heading with a gold underline under the word and a faint line on to the right edge.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(2.0);
    let r = ui.label(RichText::new(title).size(17.0).color(ACCENT)).rect;
    let y = r.bottom() + 3.0;
    ui.painter().hline(r.left()..=r.right() + 4.0, y, Stroke::new(1.5, ACCENT));
    ui.painter().hline(r.right() + 14.0..=ui.max_rect().right(), y, Stroke::new(1.0, Color32::from_rgb(90, 72, 50)));
    ui.add_space(10.0);
}


fn set<P: Param>(setter: &ParamSetter, p: &P, v: P::Plain) { setter.begin_set_parameter(p); setter.set_parameter(p, v); setter.end_set_parameter(p); }

/// A new instrument in a slot: its usual size, first beater and place on the stage (docs/SPEC.md §4f).
fn set_kind(sl: &SlotParams, setter: &ParamSetter, k: KindP) {
    set(setter, &sl.kind, k);
    if let Some(kind) = k.kind() {
        set(setter, &sl.size, kind.default_size() as i32);
        set(setter, &sl.beater, 0);
        set(setter, &sl.pan, kind.default_pan() as f32);
    }
}

const KIND_NAMES: [&str; 12] = ["Off", "Gran Cassa", "Snare Drum", "Tomtom", "Triangle", "Suspended Cymbal", "Piatti", "Tamtam", "Slapstick", "Woodblocks", "Tambourine", "Hammer"];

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
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50)); // follow automation
        draw(ui, &self.params, &setter, self.banner.as_ref());
    }
}

/// The whole editor (also run headless by the layout test).
pub fn draw(ui: &mut egui::Ui, p: &PercussionParams, setter: &ParamSetter, banner: Option<&egui::TextureHandle>) {
    // background: dark brown at the top to black at the bottom
    let full = ui.clip_rect();
    let mut mesh = egui::Mesh::default();
    let (top, bot) = (Color32::from_rgb(36, 28, 22), Color32::from_rgb(10, 9, 8));
    mesh.colored_vertex(full.left_top(), top); mesh.colored_vertex(full.right_top(), top);
    mesh.colored_vertex(full.right_bottom(), bot); mesh.colored_vertex(full.left_bottom(), bot);
    mesh.add_triangle(0, 1, 2); mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.spacing_mut().item_spacing.y = 6.0;
    let sel_id = ui.scope_id().with("selected_slot");
    let mut sel: usize = ui.data(|m| m.get_temp(sel_id)).unwrap_or(0).min(MAX_SLOTS - 1);
    egui::ScrollArea::vertical().show(ui, |ui| {
        // the banner across the top, edge to edge, with the version under it at the right
        let w = ui.available_width();
        let h = if let Some(t) = banner { let [tw, th] = t.size(); w * th as f32 / tw as f32 } else { w * BANNER_ASPECT };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        if let Some(t) = banner {
            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            ui.painter().text(rect.left_center() + Vec2::new(18.0, 0.0), egui::Align2::LEFT_CENTER, "Physical Percussion", egui::FontId::proportional(30.0), Color32::from_rgb(240, 232, 215));
        }
        ui.painter().text(rect.right_bottom() + Vec2::new(-20.0, 4.0), egui::Align2::RIGHT_TOP, format!("v{}", env!("CARGO_PKG_VERSION")),
            egui::FontId::proportional(11.0), Color32::from_rgb(160, 145, 120));
        egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 2, bottom: 14 }).show(ui, |ui| {

        // ---- the slots, one row each (as the timpani's Drums)
        section(ui, "Instruments");
        let gid = ui.scope_id().with("slots_natural_w");
        let natural: f32 = ui.data(|m| m.get_temp(gid)).unwrap_or(560.0);
        let gap = ((ui.available_width() - natural) / 5.0).clamp(14.0, 60.0);
        let gr = egui::Grid::new("slots").num_columns(6).striped(true).spacing([gap, 4.0]).show(ui, |ui| {
            for h in ["", "Instrument", "Size", "MIDI ch", "Keys", "Level"] { ui.label(RichText::new(h).color(Color32::GRAY)); }
            ui.end_row();
            for k in 0..MAX_SLOTS {
                let sl = &p.slots[k];
                let kind = sl.kind.value().kind();
                if ui.selectable_label(sel == k, RichText::new(format!("{:>2}", k + 1)).strong()).on_hover_text("Show this slot's settings below").clicked() { sel = k; }
                let cur = sl.kind.value();
                egui::ComboBox::from_id_salt(("kind", k)).width(140.0).selected_text(KIND_NAMES[cur as usize]).show_ui(ui, |ui| {
                    for (i, &kp) in KIND_P.iter().enumerate() {
                        if ui.selectable_label(kp == cur, KIND_NAMES[i]).clicked() && kp != cur { set_kind(sl, setter, kp); }
                    }
                });
                if let Some(kind) = kind {
                    let n = kind.sizes().len() as i32;
                    if n > 1 {
                        int_combo(ui, ("size", k), &sl.size, setter, 96.0, 0..n, &|v| kind.size(v.max(0) as u8).name.to_string());
                    } else { ui.label(kind.size(0).name); }
                    int_combo(ui, ("ch", k), &sl.channel, setter, 36.0, 1..=16, &|v| v.to_string());
                    ui.horizontal(|ui| {
                        int_combo(ui, ("base", k), &sl.base, setter, 44.0, 0..=116, &|v| note_name(v as u8));
                        ui.label(RichText::new(format!("– {}", note_name((sl.base.value() + 11).clamp(11, 127) as u8))).color(Color32::GRAY));
                    });
                    ui.add(ParamSlider::for_param(&sl.gain, setter).with_width(90.0));
                } else {
                    for _ in 0..4 { ui.label(""); }
                }
                ui.end_row();
            }
        });
        let nat = gr.response.rect.width() - 5.0 * gap;
        ui.data_mut(|m| m.insert_temp(gid, nat));
        ui.label(RichText::new("Each slot plays its octave (Keys) on its MIDI channel. Click a number for its settings below.").small().color(Color32::GRAY));

        // ---- the selected slot (as the timpani's Playing)
        let sl = &p.slots[sel];
        let kind = sl.kind.value().kind();
        section(ui, &match kind { Some(k) => format!("Playing — {} {}", sel + 1, k.name()), None => format!("Playing — {} (off)", sel + 1) });
        if let Some(kind) = kind {
            ui.horizontal(|ui| {
                ui.label("Beater");
                let cur = sl.beater.value();
                let nb = kind.beaters().len() as i32;
                for (i, b) in kind.beaters().iter().enumerate() {
                    let i = i as i32;
                    let on = cur == i || (i == nb - 1 && cur >= nb && cur < MAX_BEATERS as i32);
                    if ui.selectable_label(on, b.name).clicked() && !on { set(setter, &sl.beater, i); }
                }
                let custom = cur >= MAX_BEATERS as i32;
                if ui.selectable_label(custom, "Custom").on_hover_text("Your own hardness, mass and contact radius (below)").clicked() && !custom {
                    set(setter, &sl.beater, MAX_BEATERS as i32);
                }
                if kind == percussion_core::kind::Kind::GranCassa {
                    ui.separator();
                    let mut b = sl.muffle.value();
                    if ui.checkbox(&mut b, "Muffle").on_hover_text("A cloth on the head").changed() { set(setter, &sl.muffle, b); }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Roll speed");
                choice_tips(ui, &sl.roll_mode, setter, &["Free", "Tempo sync", "Linked"],
                    &["Strokes per second (the knob)", "Strokes per beat of the host tempo", "The knob's speed at middle dynamics, faster when louder"]);
                if sl.roll_mode.value() == crate::RollModeP::Sync {
                    ui.separator();
                    ui.label("Note");
                    choice(ui, &sl.roll_div, setter, &["1/8", "1/8T", "1/16", "1/16T", "1/32", "1/32T", "1/64"]);
                }
            });
            ui.add_space(4.0);
            // top-aligned: the switch under Distance must not push the others down
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                KNOB_CELL.with(|c| c.set(((ui.available_width() - 12.0 - 6.0 * 6.0) / 6.0).max(68.0)));
                knob(ui, "Position", &sl.position, setter, 44.0, None);
                if sl.roll_mode.value() == crate::RollModeP::Sync {
                    let t = format!("{} (sync)", ["1/8", "1/8T", "1/16", "1/16T", "1/32", "1/32T", "1/64"][sl.roll_div.value() as usize]);
                    knob_t(ui, "Roll speed", &sl.roll_rate, setter, 44.0, None, Some((t, false)));
                } else {
                    knob(ui, "Roll speed", &sl.roll_rate, setter, 44.0, None);
                }
                knob(ui, "Pan", &sl.pan, setter, 44.0, None);
                // the "lowers level" switch belongs to Distance, under its knob (as the timpani's); it is for every slot
                ui.vertical(|ui| {
                    knob(ui, "Distance", &sl.distance, setter, 44.0, None);
                    let mut b = p.distance_level.value();
                    if ui.checkbox(&mut b, RichText::new("lowers level").size(11.0)).on_hover_text("Distance also lowers the level (1/d), for every slot").changed() {
                        set(setter, &p.distance_level, b);
                    }
                });
                { let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 112.0), Sense::hover()); ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, Color32::from_rgb(90, 72, 50))); }
                knob(ui, "Humanize", &p.humanize, setter, 44.0, None);
                knob(ui, "Output", &p.gain, setter, 44.0, None);
                KNOB_CELL.with(|c| c.set(0.0));
            });
            if sl.beater.value() >= MAX_BEATERS as i32 {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("Custom beater").color(Color32::GRAY));
                    knob(ui, "Hardness", &sl.custom_hardness, setter, 36.0, None);
                    knob(ui, "Mass", &sl.custom_mass, setter, 36.0, None);
                    knob(ui, "Radius", &sl.custom_radius, setter, 36.0, None);
                });
            }
        } else {
            ui.label(RichText::new("Choose an instrument for this slot above.").color(Color32::GRAY));
        }

        // ---- the rest
        ui.add_space(6.0);
        egui::CollapsingHeader::new("More settings").default_open(cfg!(test) && std::env::var("GUI_MORE").is_ok()).show(ui, |ui| {
            egui::Grid::new("more").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                row(ui, "CC roll dynamics", &p.cc_roll_dyn, setter);
                row(ui, "CC roll speed (0 = slot setting)", &p.cc_roll_speed, setter);
                row(ui, "CC strike position", &p.cc_position, setter);
                row(ui, "CC beater", &p.cc_beater, setter);
            });
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Keys in each octave: C hit, C# roll, D muted, D# muted roll, E damp, F / G / A the instrument's own strokes, black keys their rolls.")
            .small().color(Color32::GRAY));
        }); });
    ui.data_mut(|m| m.insert_temp(sel_id, sel));
}

pub const WINDOW: (f32, f32) = (760.0, 960.0);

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
    /// Lay the editor out without a window and check nothing runs past the window's width.
    #[test]
    fn editor_fits_the_window() {
        let p = PercussionParams::default();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        for custom in [false, true] {
            if custom { set(&setter, &p.slots[0].beater, MAX_BEATERS as i32); }
            let ctx = egui::Context::default();
            let mut right = 0f32; let mut bottom = 0f32;
            for _ in 0..3 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW.0, WINDOW.1))), ..Default::default() };
                let out = ctx.run_ui(input, |ui| { draw(ui, &p, &setter, None); });
                right = 0.0; bottom = 0.0;
                for cs in &out.shapes {
                    if !matches!(cs.shape, egui::Shape::Text(_) | egui::Shape::Circle(_) | egui::Shape::Rect(_)) { continue; }
                    let r = cs.shape.visual_bounding_rect(); if r.is_finite() && r.width() < WINDOW.0 - 40.0 && r.top() > WINDOW.0 * BANNER_ASPECT { right = right.max(r.max.x); bottom = bottom.max(r.max.y); }
                }
            }
            println!("custom beater {custom}: content right edge {right:.0} px, bottom {bottom:.0} px (window {} x {})", WINDOW.0, WINDOW.1);
            assert!(right <= WINDOW.0 - 12.0 && bottom <= WINDOW.1, "custom {custom}: content runs to {right} x {bottom} px");
        }
    }
    /// A new instrument brings its usual size, first beater and stage place.
    #[test]
    fn choosing_an_instrument() {
        let p = PercussionParams::default();
        let fake = Fake; let setter = ParamSetter::new(&fake);
        let sl = &p.slots[11];
        set_kind(sl, &setter, KindP::GranCassa);
        assert_eq!((sl.kind.value(), sl.size.value(), sl.beater.value()), (KindP::GranCassa, 2, 0));
        assert!((sl.pan.value() + 0.8).abs() < 1e-6);
    }

    /// GUI_SNAPSHOT=path.png: draw the editor (3 drums, with the banner) into a PNG with a small software rasteriser,
    /// so the layout can be looked at without a host.
    #[test]
    fn snapshot() {
        let Ok(path) = std::env::var("GUI_SNAPSHOT") else { return };
        let p = PercussionParams::default();
        let fake = Fake; let setter = ParamSetter::new(&fake);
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