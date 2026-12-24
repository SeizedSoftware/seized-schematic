//! The dialog of a model view (P3D-050, P3D-051): its View, Display, Rectangle and Format
//! tabs, when it is inserted and later, for all three kinds of view.

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::{self as fm, Choice as _, LineType, Visibility};
use seized_core::graphics::LINE_THICKNESS_KEY;
use seized_core::layers;
use seized_core::model_view::{self as mv, Kind, ScaleMode, Settings, Style};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_core::view_schemes;
use seized_geom::view3d::Viewpoint;
use seized_geom::{Rect, Shape, pt};

use super::objects::{Objects, Purpose};
use super::schemes::{self, Of, SchemesDialog};
use crate::arrangement_ui::{Display, Request};
use crate::i18n::I18n;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A view to insert on this page.
    New(ObjectId),
    Existing(ObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    View,
    Display,
    Rectangle,
    Format,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewDialog {
    pub target: Target,
    pub settings: Settings,
    pub tab: Tab,
    /// The frame on the page: start and end point, mm.
    pub frame: (f64, f64, f64, f64),
    /// The Display tab.
    pub display: Display,
    /// Holds the border's format.
    border: Object,
    /// The dialog over this one.
    pub objects: Option<Objects>,
    pub schemes: Option<SchemesDialog>,
    pub error: Option<String>,
}

/// The format properties of a view's border.
const BORDER: [&str; 6] = [
    layers::LAYER_KEY,
    fm::COLOR_KEY,
    LINE_THICKNESS_KEY,
    fm::LINE_TYPE_KEY,
    fm::PATTERN_LENGTH_KEY,
    fm::VISIBILITY_KEY,
];

impl AppState {
    fn view_dialog(&self, target: Target, settings: Settings, frame: Rect) -> Option<ViewDialog> {
        let doc = &self.session()?.doc;
        let named = seized_core::project_arrangements::for_symbol(doc, &mv::arrangement_subject());
        let border = match target {
            Target::Existing(id) => doc.get(id)?.clone(),
            Target::New(_) => Object::new(mv::CLASS),
        };
        Some(ViewDialog {
            display: Display::new(settings.arrangements(doc), named),
            target,
            settings,
            tab: Tab::View,
            frame: (frame.min.x, frame.min.y, frame.max.x, frame.max.y),
            border,
            objects: None,
            schemes: None,
            error: None,
        })
    }

    /// Asks for the properties of a new view of `kind` with the frame `shape` drawn on
    /// `page` (P3D-050).
    pub fn new_model_view(
        &mut self,
        page: ObjectId,
        kind: Kind,
        shape: &Shape,
    ) -> Result<(), String> {
        let space = self.first_layout_space()?;
        let mut settings = Settings::new(space);
        settings.set_kind(kind);
        self.model_views.view = self.view_dialog(Target::New(page), settings, shape.bounds());
        self.tools.cancel();
        Ok(())
    }

    /// The properties of view `id`.
    pub fn open_model_view(&mut self, id: ObjectId) {
        let found = self.session().and_then(|s| {
            let o = s.doc.get(id)?;
            Some((Settings::of(o)?, mv::frame(o)?))
        });
        if let Some((settings, frame)) = found {
            self.model_views.view = self.view_dialog(Target::Existing(id), settings, frame);
        }
    }

    /// OK: the view inserted or changed in one step, then generated. A frozen view keeps
    /// its picture.
    pub fn apply_view_dialog(&mut self, d: &ViewDialog) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut settings = d.settings.clone();
        settings.name = settings.name.trim().to_string();
        // The Display tab's choice, as stored on the view.
        let mut chosen = Object::new(mv::CLASS);
        settings.write(&mut chosen);
        for c in d.display.changes(&chosen) {
            if let Change::SetProp {
                key, value, slot, ..
            } = c
            {
                match value {
                    Some(v) => {
                        chosen.props.insert_raw(&key, slot, v);
                    }
                    None => {
                        chosen.props.remove(&key, slot);
                    }
                }
            }
        }
        settings.display = Settings::of(&chosen)
            .ok_or("Choose a layout space")?
            .display;
        let (x1, y1, x2, y2) = d.frame;
        let frame = Rect::from_corners(pt(x1, y1), pt(x2, y2));
        if frame.width() < 1.0 || frame.height() < 1.0 {
            return Err("The frame has no area".into());
        }
        if Kind::of(&settings) == Kind::CopperUnfold && settings.items.is_empty() {
            return Err("Choose the busbars or copper bundles to unfold".into());
        }
        let border = BORDER
            .iter()
            .map(|k| (*k, d.border.get(k).cloned()))
            .collect::<Vec<_>>();
        match d.target {
            Target::New(page) => {
                mv::check_name(doc, None, &settings.name)?;
                let (id, mut insert) = mv::new(doc, page, frame, &settings);
                if let Change::Insert(o) = &mut insert {
                    for (k, v) in border {
                        if let Some(v) = v {
                            o.props.insert_raw(k, 0, v);
                        }
                    }
                }
                self.commit_views("Insert model view", vec![insert])?;
                self.update_model_view(id)?;
                let doc = &self.session().ok_or("no project is open")?.doc;
                if Kind::of(&settings) == Kind::DrillingView
                    && seized_core::drilling_view::fields(doc, &settings).is_empty()
                {
                    let told =
                        "The drilling view is empty: nothing is drilled or cut out in its items";
                    self.status = self.i18n.tr(told).to_string();
                }
                Ok(id)
            }
            Target::Existing(id) => {
                mv::check_name(doc, Some(id), &settings.name)?;
                let o = doc.get(id).ok_or("no such model view")?;
                let thawed = !settings.frozen;
                let mut changes = mv::set(doc, id, &settings)?;
                if mv::frame(o) != Some(frame) {
                    changes.push(mv::set_frame(id, frame));
                }
                for (key, value) in border {
                    if o.get(key) != value.as_ref() {
                        changes.push(Change::SetProp {
                            id,
                            key: key.into(),
                            slot: 0,
                            value,
                        });
                    }
                }
                if !changes.is_empty() {
                    self.commit_views("Model view", changes)?;
                    if thawed {
                        self.update_model_view(id)?;
                    }
                }
                Ok(id)
            }
        }
    }

    /// The layout space a new view shows.
    pub(super) fn first_layout_space(&self) -> Result<ObjectId, String> {
        self.session()
            .and_then(|s| {
                seized_core::layout_space::layout_spaces(&s.doc)
                    .first()
                    .map(|o| o.id)
            })
            .ok_or_else(|| "The project has no layout space".to_string())
    }
}

/// A choice between named schemes, with a button for their dialog.
pub(super) fn scheme_field(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    names: &[String],
    none: &str,
    chosen: &mut String,
) -> bool {
    let l = ui.label(i.tr(label));
    ui.horizontal(|ui| {
        let shown = if chosen.is_empty() {
            i.tr(none).to_string()
        } else {
            chosen.clone()
        };
        egui::ComboBox::from_id_salt(label)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(chosen, String::new(), i.tr(none));
                for n in names {
                    ui.selectable_value(chosen, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        let b = ui.button("…");
        crate::widgets::name_control(b, &format!("{}…", i.tr(label))).clicked()
    })
    .inner
}

fn view_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ViewDialog) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let kind = Kind::of(&d.settings);
    let spaces: Vec<(ObjectId, String)> = seized_core::layout_space::layout_spaces(doc)
        .into_iter()
        .map(|o| (o.id, seized_core::layout_space::label(o)))
        .collect();
    let s = &mut d.settings;
    let mut open_objects = None;
    let mut open_schemes = None;
    egui::Grid::new("model_view").num_columns(2).show(ui, |ui| {
        let l = ui.label(i.tr("View name"));
        ui.text_edit_singleline(&mut s.name)
            .labelled_by(l.id)
            .on_hover_text(i.tr("Empty: the next number"));
        ui.end_row();
        let l = ui.label(i.tr("Description"));
        ui.text_edit_singleline(&mut s.description)
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Layout space"));
        let before = s.space;
        egui::ComboBox::from_id_salt("mv_space")
            .selected_text(
                spaces
                    .iter()
                    .find(|(id, _)| *id == s.space)
                    .map(|(_, l)| l.as_str())
                    .unwrap_or_default(),
            )
            .show_ui(ui, |ui| {
                for (id, l) in &spaces {
                    ui.selectable_value(&mut s.space, *id, l);
                }
            })
            .response
            .labelled_by(l.id);
        if s.space != before {
            s.items.clear();
            s.hidden.clear();
        }
        ui.end_row();
        ui.label(i.tr("Basic items"));
        ui.horizontal(|ui| {
            let b = ui.button("…");
            if crate::widgets::name_control(b, i.tr("3D object selection")).clicked() {
                open_objects = Some(Purpose::Basic);
            }
            if kind == Kind::ModelView
                && ui
                    .add_enabled(!s.frozen, egui::Button::new(i.tr("Toggle visibility…")))
                    .clicked()
            {
                open_objects = Some(Purpose::Visibility);
            }
            let names: Vec<String> = s.items.iter().map(|id| state.item_name_3d(*id)).collect();
            let text = match names.is_empty() {
                true if kind == Kind::CopperUnfold => String::new(),
                true => i.tr("Whole layout space").to_string(),
                false => names.join(", "),
            };
            ui.add(egui::Label::new(text).truncate());
        });
        ui.end_row();
        // The others look at their surface, or at the copper laid flat.
        if kind == Kind::ModelView {
            let l = ui.label(i.tr("Viewpoint"));
            egui::ComboBox::from_id_salt("mv_viewpoint")
                .selected_text(i.tr(s.viewpoint.label()))
                .show_ui(ui, |ui| {
                    for v in Viewpoint::ALL {
                        ui.selectable_value(&mut s.viewpoint, v, i.tr(v.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Style"));
            egui::ComboBox::from_id_salt("mv_style")
                .selected_text(i.tr(s.style.label()))
                .show_ui(ui, |ui| {
                    for v in Style::ALL {
                        ui.selectable_value(&mut s.style, v, i.tr(v.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        }
        ui.label(i.tr("Scale setting"));
        ui.horizontal(|ui| {
            for m in ScaleMode::ALL {
                ui.selectable_value(&mut s.scale_mode, m, i.tr(m.label()));
            }
            let b = ui.add_enabled(
                s.scale_mode == ScaleMode::Manual,
                egui::DragValue::new(&mut s.scale)
                    .prefix("1:")
                    .range(0.01..=10000.0),
            );
            crate::widgets::name_control(b, i.tr("Scale"));
        });
        ui.end_row();
        if let Some(show) = &mut s.unfold {
            ui.label(i.tr("Shown"));
            ui.vertical(|ui| {
                ui.checkbox(&mut show.pattern, i.tr("Drilling pattern"));
                ui.checkbox(&mut show.lines, i.tr("Bending lines"));
                ui.checkbox(&mut show.extents, i.tr("Bending extents"));
                ui.checkbox(&mut show.notes, i.tr("Bending notes"));
            });
            ui.end_row();
        }
    });
    ui.separator();
    ui.strong(i.tr("Properties"));
    let labeling: Vec<String> = view_schemes::labeling_schemes(&state.settings)
        .into_keys()
        .collect();
    let selection: Vec<String> = view_schemes::selection_schemes(&state.settings)
        .into_keys()
        .collect();
    egui::Grid::new("model_view_props")
        .num_columns(2)
        .show(ui, |ui| {
            if scheme_field(ui, i, "Item labeling", &labeling, "Off", &mut s.labeling) {
                open_schemes = Some(SchemesDialog::labeling(state, &s.labeling));
            }
            ui.end_row();
            let l = ui.label(i.tr("Rotation"));
            egui::ComboBox::from_id_salt("mv_rotation")
                .selected_text(format!("{}°", u32::from(s.rotation) * 90))
                .show_ui(ui, |ui| {
                    for q in 0..4u8 {
                        let t = format!("{}°", u32::from(q) * 90);
                        ui.selectable_value(&mut s.rotation, q, t);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let flag = |ui: &mut egui::Ui, on: bool, value: &mut bool, label: &str| {
                ui.label("");
                ui.add_enabled(on, egui::Checkbox::new(value, i.tr(label)));
                ui.end_row();
            };
            if kind == Kind::ModelView {
                flag(
                    ui,
                    true,
                    &mut s.upright,
                    "Do not automatically rotate texts from layout space",
                );
            }
            flag(ui, true, &mut s.auto_dimension, "Automatic dimensioning");
            if kind == Kind::ModelView {
                if scheme_field(
                    ui,
                    i,
                    "Selection scheme",
                    &selection,
                    "User-defined",
                    &mut s.selection,
                ) {
                    open_schemes = Some(SchemesDialog::selection(state, &s.selection));
                }
                ui.end_row();
            }
            if kind == Kind::ModelView {
                flag(
                    ui,
                    true,
                    &mut s.align,
                    "Apply viewpoint to mounting surface",
                );
            }
            flag(ui, true, &mut s.frozen, "Frozen");
            let l = ui.label(i.tr("Edge width"));
            ui.add(
                egui::DragValue::new(&mut s.edge_width)
                    .speed(0.05)
                    .suffix(" mm")
                    .range(0.0..=10.0),
            )
            .labelled_by(l.id)
            .on_hover_text(i.tr("0: the width of the layer"));
            ui.end_row();
            if kind == Kind::DrillingView {
                flag(ui, true, &mut s.silhouettes, "Display item silhouettes");
                let l = ui.label(i.tr("Legend form"));
                let default = i.tr("From the output settings");
                let shown = match s.legend_form.as_str() {
                    "" => default,
                    name => name,
                }
                .to_string();
                egui::ComboBox::from_id_salt("mv_legend_form")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.legend_form, String::new(), default);
                        let form = seized_core::drilling_view::CUT_OUT_LEGEND;
                        for n in state.forms_named(form) {
                            ui.selectable_value(&mut s.legend_form, n.clone(), n);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
            if kind == Kind::ModelView {
                flag(
                    ui,
                    !s.style.shaded(),
                    &mut s.black_edges,
                    "Display item edges in black",
                );
            }
            if kind != Kind::CopperUnfold {
                let label = if kind == Kind::DrillingView {
                    "Suppress generation of the cut-out legend"
                } else {
                    "Suppress generation of enclosure legend"
                };
                flag(ui, true, &mut s.suppress_legend, label);
            }
        });
    if let Some(p) = open_objects {
        let mut o = Objects::new(p, &d.settings);
        // What the scheme leaves out is where changing it by hand starts.
        if p == Purpose::Visibility {
            let schemes = view_schemes::ViewSchemes::of(&state.settings);
            o.hidden = mv::hidden(doc, &d.settings, &schemes).into_iter().collect();
        }
        d.objects = Some(o);
    }
    if open_schemes.is_some() {
        d.schemes = open_schemes;
    }
}

fn rectangle_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ViewDialog) {
    let (x1, y1, x2, y2) = &mut d.frame;
    egui::Grid::new("model_view_frame")
        .num_columns(3)
        .show(ui, |ui| {
            for (label, x, y) in [("Start point", x1, y1), ("End point", x2, y2)] {
                ui.label(i.tr(label));
                for (axis, v) in [("X", x), ("Y", y)] {
                    let b = ui.add(egui::DragValue::new(v).suffix(" mm"));
                    crate::widgets::name_control(b, &format!("{} {axis}", i.tr(label)));
                }
                ui.end_row();
            }
        });
}

fn format_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ViewDialog) {
    let border = &mut d.border;
    let int = |o: &Object, k: &str| o.get(k).and_then(Value::as_int);
    let put = |o: &mut Object, k: &str, v: Option<Value>| match v {
        Some(v) => {
            o.props.insert_raw(k, 0, v);
        }
        None => {
            o.props.remove(k, 0);
        }
    };
    egui::Grid::new("model_view_format")
        .num_columns(2)
        .show(ui, |ui| {
            if let Some(all) = state.layers() {
                let was = int(border, layers::LAYER_KEY).unwrap_or(layers::GRAPHICS);
                let mut layer = was;
                crate::layer_ui::layer_combo(
                    ui,
                    "mv_layer",
                    i.tr("Layer"),
                    &all,
                    &state.lang,
                    &mut layer,
                );
                if layer != was {
                    put(border, layers::LAYER_KEY, Some(Value::Int(layer)));
                }
                ui.end_row();
            }
            // Each absent until chosen: the layer decides.
            ui.label(i.tr("Colour"));
            ui.horizontal(|ui| {
                let was = int(border, fm::COLOR_KEY);
                let mut own = was.is_some();
                ui.checkbox(&mut own, i.tr("Own colour"));
                if own {
                    let mut c = was.unwrap_or(0) as u8;
                    crate::color_ui::palette_button(ui, i, &mut c, i.tr("Colour"));
                    put(border, fm::COLOR_KEY, Some(Value::Int(i64::from(c))));
                } else {
                    put(border, fm::COLOR_KEY, None);
                }
            });
            ui.end_row();
            for (key, label) in [
                (LINE_THICKNESS_KEY, "Line thickness"),
                (fm::PATTERN_LENGTH_KEY, "Pattern length"),
            ] {
                let l = ui.label(i.tr(label));
                let was = fm::number(border, key).unwrap_or(0.0);
                let mut v = was;
                ui.add(
                    egui::DragValue::new(&mut v)
                        .speed(0.05)
                        .suffix(" mm")
                        .range(0.0..=50.0),
                )
                .labelled_by(l.id)
                .on_hover_text(i.tr("0: from the layer"));
                if v != was {
                    put(border, key, (v > 0.0).then_some(Value::Coord(v)));
                }
                ui.end_row();
            }
            let l = ui.label(i.tr("Line type"));
            let was = int(border, fm::LINE_TYPE_KEY).unwrap_or(LineType::ALL[0].code());
            let mut code = was;
            crate::widgets::code_choice(ui, i, "mv_line_type", LineType::ALL, &mut code)
                .labelled_by(l.id);
            if code != was {
                put(border, fm::LINE_TYPE_KEY, Some(Value::Int(code)));
            }
            ui.end_row();
            let l = ui.label(i.tr("Visibility"));
            let was = int(border, fm::VISIBILITY_KEY).unwrap_or(Visibility::ALL[0].code());
            let mut code = was;
            crate::widgets::code_choice(ui, i, "mv_visibility", Visibility::ALL, &mut code)
                .labelled_by(l.id);
            if code != was {
                put(border, fm::VISIBILITY_KEY, Some(Value::Int(code)));
            }
            ui.end_row();
        });
}

/// What the dialogs over this one answered.
fn over(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut ViewDialog) {
    if let Some(mut o) = d.objects.take() {
        match super::objects_window(state, ctx, i, &mut o) {
            None => d.objects = Some(o),
            Some(false) => {}
            Some(true) => match o.purpose {
                Purpose::Basic => {
                    if let Some(s) = state.session() {
                        d.settings.items = o.basic(&s.doc);
                    }
                }
                // Changed by hand: no scheme decides any more (P3D-050).
                Purpose::Visibility => {
                    d.settings.selection.clear();
                    d.settings.hidden = o.hidden.into_iter().collect();
                }
            },
        }
    }
    if let Some(mut s) = d.schemes.take() {
        let mut answer = None;
        egui::Window::new(i.tr(s.title()))
            .id(egui::Id::unique("model_view_schemes"))
            .collapsible(false)
            .order(egui::Order::Foreground)
            .default_width(560.0)
            .show(ctx, |ui| answer = schemes::ui(state, ui, i, &mut s));
        match answer {
            None => d.schemes = Some(s),
            Some(false) => {}
            Some(true) => {
                let chosen = s.scheme.unwrap_or_default();
                match s.schemes {
                    Of::Labeling(_) => d.settings.labeling = chosen,
                    Of::Selection(_) => d.settings.selection = chosen,
                }
            }
        }
    }
}

/// The dialog.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.model_views.view.take() else {
        return;
    };
    let i = state.i18n.clone();
    let covered = d.objects.is_some() || d.schemes.is_some();
    let mut answer = None;
    let title = Kind::of(&d.settings).label();
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("model_view_dialog"))
        .collapsible(false)
        .default_width(520.0)
        .show(ctx, |ui| {
            if covered {
                ui.disable();
            }
            ui.horizontal(|ui| {
                for (t, label) in [
                    (Tab::View, "View"),
                    (Tab::Display, "Display"),
                    (Tab::Rectangle, "Rectangle"),
                    (Tab::Format, "Format"),
                ] {
                    ui.selectable_value(&mut d.tab, t, i.tr(label));
                }
            });
            ui.separator();
            match d.tab {
                Tab::View => view_tab(state, ui, &i, &mut d),
                Tab::Display => {
                    let languages = state.translation_languages();
                    let lang = state.lang.clone();
                    if let Some(Request::Save(name, default)) =
                        crate::arrangement_ui::tab_ui(ui, &i, &lang, &languages, &mut d.display, 0)
                        && let Err(e) = state.save_named_arrangement(&mut d.display, &name, default)
                    {
                        d.error = Some(e);
                    }
                }
                Tab::Rectangle => rectangle_tab(ui, &i, &mut d),
                Tab::Format => format_tab(state, ui, &i, &mut d),
            }
            crate::backstage::show_error(ui, &d.error);
            if !covered {
                answer = crate::app::ok_cancel(ui, &i, "OK");
            }
        });
    over(state, ctx, &i, &mut d);
    match answer {
        Some(false) => return,
        Some(true) => match state.apply_view_dialog(&d) {
            Ok(_) => return,
            Err(e) => d.error = Some(i.tr(&e).to_string()),
        },
        None => {}
    }
    state.model_views.view = Some(d);
}
