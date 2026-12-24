//! The properties of what is selected on a nailboard or cable drawing (T14.24, ADR-0285;
//! spec HDOC-007, HDOC-010, HDOC-042): general, position, attached documents, free
//! properties and part properties. Colours, lines and hatches are in the page editor's
//! properties panel, for these elements as for all others.

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_board as hb;
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_move as bm;
use seized_core::harness_board_tables as btab;
use seized_core::harness_display as dc;
use seized_core::harness_doc as hd;
use seized_core::harness_nailboard as nb;
use seized_core::harness_part_extras::{self as px, Free};
use seized_core::harness_project as hpj;
use seized_core::harness_visibility as vis;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use seized_geom::{Point, Transform};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// What the section keeps between frames.
#[derive(Debug, Clone, PartialEq)]
pub struct PropsView {
    /// How far the direction buttons move (mm), turn (degrees) and scale (percent).
    pub step: f64,
    pub turn: f64,
    pub scale: f64,
    pub free: crate::free_ui::FreeDraft,
    /// Part properties without a value too.
    pub all_part_properties: bool,
    pub part_filter: String,
}

impl Default for PropsView {
    fn default() -> PropsView {
        PropsView {
            step: 10.0,
            turn: 15.0,
            scale: 10.0,
            free: Default::default(),
            all_part_properties: false,
            part_filter: String::new(),
        }
    }
}

impl AppState {
    /// The name (HDOC-007) of drawn element `id`, as the tree shows it.
    pub fn name_board_element(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let c = Change::set(id, hd::NAME_KEY, Value::Text(name.trim().into()));
        self.harness_project_commit("Name", vec![c])
    }

    /// The free properties (HDOC-007) of `elements`, which all stand for one object.
    pub fn set_board_free(&mut self, elements: &[ObjectId], all: &[Free]) -> Result<(), String> {
        let changes = elements
            .iter()
            .map(|e| px::set_free(*e, hpj::FREE_KEY, all))
            .collect::<Result<Vec<Change>, String>>()?;
        self.harness_project_commit("Free properties", changes)
    }

    /// The middle of what is selected on `page`.
    fn board_selection_middle(&self, page: ObjectId) -> Result<Point, String> {
        let r = self
            .selected_shapes(page)
            .iter()
            .map(seized_geom::Shape::bounds)
            .reduce(seized_geom::Rect::union)
            .ok_or("Nothing is selected")?;
        Ok(r.min.lerp(r.max, 0.5))
    }

    /// Turns the selection by `degrees` and scales it by `factor` about its middle, and
    /// moves it by `by` (HDOC-042).
    pub fn place_board_selection(
        &mut self,
        page: ObjectId,
        by: Point,
        degrees: f64,
        factor: f64,
    ) -> Result<(), String> {
        let c = self.board_selection_middle(page)?;
        let mut t = Transform::translate(by);
        if degrees != 0.0 {
            t = Transform::rotate(degrees, c).then(t);
        }
        if (factor - 1.0).abs() > 1e-12 {
            t = Transform::scale(factor, c).then(t);
        }
        self.transform_elements(page, &t, false)
    }
}

/// The selection, as the section needs it.
struct Chosen<'a> {
    elements: Vec<&'a Object>,
    ids: Vec<ObjectId>,
    /// The harness object all of them stand for.
    source: Option<&'a Object>,
    /// Its part, as the project stores it.
    part: Option<&'a Object>,
}

impl<'a> Chosen<'a> {
    fn of(state: &AppState, doc: &'a Document, page: ObjectId) -> Option<Chosen<'a>> {
        if state.element_selection.page != Some(page) {
            return None;
        }
        let elements: Vec<&Object> = state
            .element_selection
            .ids
            .iter()
            .filter_map(|e| doc.get(*e))
            .collect();
        let first = hb::source_of(elements.first()?);
        let source = first
            .filter(|s| elements.iter().all(|e| hb::source_of(e) == Some(*s)))
            .and_then(|s| doc.get(s));
        let part = source.and_then(|o| {
            let number = o.text(hd::PART_KEY);
            (!number.is_empty())
                .then(|| seized_core::part_reference::stored(doc, number, o.text(hd::VARIANT_KEY)))
                .flatten()
        });
        Some(Chosen {
            ids: elements.iter().map(|e| e.id).collect(),
            elements,
            source,
            part,
        })
    }

    fn all(&self, key: &str) -> bool {
        self.elements
            .iter()
            .all(|e| e.get(key).and_then(Value::as_bool) == Some(true))
    }
}

/// The properties of what is selected on the page of drawing `board`.
pub fn section(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    pv: &mut PropsView,
    styles: &mut crate::style_ui::StylePanel,
    asks: &mut Vec<Ask>,
) {
    let Some(page) = ObjectId::parse(board.text(nb::PAGE_KEY)) else {
        return;
    };
    let i = &state.i18n;
    if let Some(g) = state.board_tree.environment {
        crate::harness_board_tree_ui::environment(ui, board, i, g, asks);
        return;
    }
    let Some(c) = Chosen::of(state, doc, page) else {
        ui.weak(i.tr("Select something on the page or in the tree"));
        return;
    };
    egui::Grid::new("harness_board_props").show(ui, |ui| general(ui, state, doc, board, &c, asks));
    if let Some(o) = c.source {
        crate::style_ui::drawing_hatch(ui, state, doc, board.id, o, styles, asks);
    }
    egui::CollapsingHeader::new(i.tr("Position"))
        .id_salt("harness_board_position")
        .show(ui, |ui| position(ui, state, doc, page, &c, pv, asks));
    if let Some(p) = c.part {
        let docs = px::documents(doc, p.id);
        if !docs.is_empty() {
            egui::CollapsingHeader::new(i.tr("Attached documents"))
                .id_salt("harness_board_attached")
                .show(ui, |ui| attached(ui, i, &docs, asks));
        }
    }
    if c.source.is_some() || c.elements.len() == 1 {
        egui::CollapsingHeader::new(i.tr("Free properties"))
            .id_salt("harness_board_free")
            .show(ui, |ui| free(ui, state, doc, &c, pv, asks));
    }
    if let Some(p) = c.part {
        egui::CollapsingHeader::new(i.tr("Part properties"))
            .id_salt("harness_board_part_properties")
            .show(ui, |ui| part_properties(ui, state, p, pv));
    }
}

fn general(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    c: &Chosen<'_>,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let row = |ui: &mut egui::Ui, label: &str, text: &str| {
        ui.label(i.tr(label));
        ui.label(text);
        ui.end_row();
    };
    match (c.source, &c.elements[..]) {
        (Some(o), _) => row(ui, "Name", o.text(hd::NAME_KEY)),
        (None, [e]) => {
            let l = ui.label(i.tr("Name"));
            let mut name = e.text(hd::NAME_KEY).to_string();
            if crate::widgets::kept_line(ui, ("board_element_name", e.id), &l, &mut name) {
                let id = e.id;
                asks.push(Box::new(move |s: &mut AppState| {
                    s.name_board_element(id, &name)
                }));
            }
            ui.end_row();
            row(ui, "Type", i.tr(seized_core::graphics::kind_name(e)));
        }
        (None, es) => row(ui, "Selected", &es.len().to_string()),
    }
    if let Some(o) = c.source.filter(|o| !o.text(hd::PART_KEY).is_empty()) {
        let (number, variant) = (o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
        row(ui, "Part number", number);
        if c.part.is_some_and(|p| px::variants(doc, p).len() > 1) {
            row(ui, "Part variant", variant);
        }
        if let Some(id) = seized_core::harness_bom::id_of(doc, number, variant) {
            row(ui, "Project BOM ID", &id);
        }
    }
    ui.label(i.tr("Layer"));
    let on: Vec<Option<ObjectId>> = c
        .elements
        .iter()
        .map(|e| bl::layer_of(doc, e).map(|l| l.id))
        .collect();
    let same = on.iter().all(|l| *l == on[0]);
    let shown = on[0]
        .filter(|_| same)
        .and_then(|l| doc.get(l))
        .map(|l| l.text(hd::NAME_KEY).to_string())
        .unwrap_or_default();
    let r = egui::ComboBox::from_id_salt("harness_board_element_layer")
        .selected_text(&shown)
        .show_ui(ui, |ui| {
            for l in bl::layers(doc, board.id).into_iter().rev() {
                let id = l.id;
                let current = same && on[0] == Some(id);
                if ui.selectable_label(current, l.text(hd::NAME_KEY)).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| s.assign_board_layer(id)));
                }
            }
        });
    crate::table_filter_ui::named(&r.response, i.tr("Layer"), &shown);
    ui.end_row();
    ui.label("");
    ui.vertical(|ui| switches(ui, i, doc, c, asks));
    ui.end_row();
}

fn switches(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    c: &Chosen<'_>,
    asks: &mut Vec<Ask>,
) {
    let mut free = !c.all(hd::UNSELECTABLE_KEY);
    if ui.checkbox(&mut free, i.tr("Selectable")).changed() {
        let ids = c.ids.clone();
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_board_state(&ids, hd::UNSELECTABLE_KEY, !free)
        }));
    }
    let mut lit = c.all(hd::HIGHLIGHTED_KEY);
    ui.horizontal(|ui| {
        if ui
            .checkbox(&mut lit, i.tr("Highlighted permanently"))
            .changed()
        {
            // The colour it had before comes back with it.
            let ids = c.ids.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_board_state(&ids, hd::HIGHLIGHTED_KEY, lit)
            }));
        }
        let colors = vis::colors(doc);
        if !lit || colors.is_empty() {
            return;
        }
        let name = c.elements[0].text(vis::COLOR_KEY);
        let now = colors.iter().find(|(n, _)| n == name);
        let shown = now.map_or(i.tr("Default"), |(n, _)| n);
        let mut to = None;
        let r = egui::ComboBox::from_id_salt("harness_board_highlight_color")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let chosen = now.map_or("", |(n, _)| n);
                to = crate::harness_board_tree_ui::color_items(ui, i, &colors, Some(chosen));
            });
        crate::table_filter_ui::named(&r.response, i.tr("Highlight colour"), shown);
        if let Some(color) = to {
            let ids = c.ids.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.highlight_board(&ids, color.as_deref())
            }));
        }
    });
    if c.elements.iter().any(|e| !e.text(dc::ROLE_KEY).is_empty()) {
        let mut avoid = c.all(dc::AVOID_KEY);
        if ui
            .checkbox(&mut avoid, i.tr("Avoid display configuration"))
            .changed()
        {
            asks.push(Box::new(move |s: &mut AppState| s.set_avoid_display(avoid)));
        }
    }
}

/// HDOC-042: where the selection is, and the buttons that move, turn, scale and flip it.
fn position(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    page: ObjectId,
    c: &Chosen<'_>,
    pv: &mut PropsView,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let Ok(middle) = state.board_selection_middle(page) else {
        return;
    };
    let mut place = |by: Point, turn: f64, factor: f64| {
        asks.push(Box::new(move |s: &mut AppState| {
            s.place_board_selection(page, by, turn, factor)
        }));
    };
    // Typed coordinates are taken when the field is left: each is a step of its own.
    ui.horizontal(|ui| {
        for (label, at) in [("X", middle.x), ("Y", middle.y)] {
            let l = ui.label(label);
            let mut text = format!("{at:.2}");
            let key = ("harness_board_position", label, c.ids.first());
            let left = crate::widgets::kept(ui, key, &mut text, |ui, t| {
                ui.add(egui::TextEdit::singleline(t).desired_width(70.0))
                    .labelled_by(l.id)
            });
            if left && let Ok(to) = text.trim().replace(',', ".").parse::<f64>() {
                let d = to - at;
                let by = if label == "X" {
                    Point::new(d, 0.0)
                } else {
                    Point::new(0.0, d)
                };
                place(by, 0.0, 1.0);
            }
        }
        ui.label("mm");
    });
    let step = |ui: &mut egui::Ui, label: &str, x: &mut f64, suffix: &str| {
        let l = ui.label(i.tr(label));
        ui.add(egui::DragValue::new(x).range(0.1..=10_000.0).suffix(suffix))
            .labelled_by(l.id);
    };
    ui.horizontal(|ui| {
        step(ui, "Move by", &mut pv.step, " mm");
        for (sign, x, y, name) in [
            ("⬅", -1.0, 0.0, "Move left"),
            ("➡", 1.0, 0.0, "Move right"),
            ("⬆", 0.0, 1.0, "Move up"),
            ("⬇", 0.0, -1.0, "Move down"),
        ] {
            if button(ui, sign, i.tr(name)) {
                place(Point::new(x * pv.step, y * pv.step), 0.0, 1.0);
            }
        }
    });
    ui.horizontal(|ui| {
        step(ui, "Turn by", &mut pv.turn, " °");
        for (sign, to, name) in [("⟲", 1.0, "Turn left"), ("⟳", -1.0, "Turn right")] {
            if button(ui, sign, i.tr(name)) {
                place(Point::new(0.0, 0.0), to * pv.turn, 1.0);
            }
        }
    });
    ui.horizontal(|ui| {
        step(ui, "Scale by", &mut pv.scale, " %");
        let k = 1.0 + pv.scale / 100.0;
        for (sign, factor, name) in [("+", k, "Scale up"), ("-", 1.0 / k, "Scale down")] {
            if button(ui, sign, i.tr(name)) {
                place(Point::new(0.0, 0.0), 0.0, factor);
            }
        }
    });
    ui.horizontal(|ui| {
        for (label, horizontal) in [("Flip horizontally", true), ("Flip vertically", false)] {
            if ui.button(i.tr(label)).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.flip_elements(page, horizontal)
                }));
            }
        }
    });
    // What the drawing keeps through Update, for what comes from the harness.
    if let Some((turned, scale)) = kept_place(doc, c.elements[0]) {
        ui.label(format!(
            "{}: {turned:.1} °   {}: {scale:.3}",
            i.tr("Rotation"),
            i.tr("Scale")
        ));
    }
}

/// The rotation (degrees) and scale element `e` has on top of where Update draws it: a
/// table's, or a harness part's.
fn kept_place(doc: &Document, e: &Object) -> Option<(f64, f64)> {
    if let Some(g) = seized_core::groups::group_of(e).and_then(|g| doc.get(g))
        && let Some(spec) = btab::Spec::of(g)
    {
        return Some((0.0, spec.scale.unwrap_or(1.0)));
    }
    let t = bm::displacement(e)?;
    let ([[a, _], [c, _]], _) = t.parts();
    Some((c.atan2(a).to_degrees(), t.scale_factor()))
}

/// A small button showing `sign`, called `name`.
fn button(ui: &mut egui::Ui, sign: &str, name: &str) -> bool {
    let r = ui.small_button(sign);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    r.on_hover_text(name).clicked()
}

fn attached(ui: &mut egui::Ui, i: &crate::i18n::I18n, docs: &[&Object], asks: &mut Vec<Ask>) {
    for d in docs {
        ui.horizontal(|ui| {
            let embedded = d.text(px::DOC_KIND_KEY) == px::DocKind::Embedded.key();
            let path = d.text(px::DOC_PATH_KEY).to_string();
            if embedded {
                ui.label(d.text(px::DOC_NAME_KEY));
                ui.weak(i.tr("attached"));
            } else if ui.link(&path).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    if s.open_document(&path) {
                        Ok(())
                    } else {
                        Err(format!("{path}: {}", s.i18n.tr("not found")))
                    }
                }));
            }
            ui.weak(d.text(px::DOC_DESCRIPTION_KEY));
        });
    }
}

/// The free properties: those of the part and of the harness object as they come, then the
/// drawing's own.
fn free(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    c: &Chosen<'_>,
    pv: &mut PropsView,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    if let Some(p) = c.part {
        for f in px::free_properties(p) {
            ui.label(format!("{}: {}", f.name, f.value));
        }
    }
    let own = px::free_list(c.elements[0].text(hpj::FREE_KEY));
    let editable = state.settings.bool(px::EDIT_FREE_SETTING);
    let names = hpj::used_free_names(doc);
    let salt = ("harness_board_free", c.source.map_or(c.ids[0], |s| s.id));
    if let Some(all) = crate::free_ui::editor(ui, i, salt, &own, &mut pv.free, &names, !editable) {
        // Every element of the object carries them, so that Update finds them on any.
        let ids = match c.source {
            Some(s) => {
                let page = c.elements[0].parent;
                let of = |e: &&Object| hb::source_of(e) == Some(s.id);
                page.map(|p| seized_core::graphics::elements(doc, p))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(of)
                    .map(|e| e.id)
                    .collect()
            }
            None => c.ids.clone(),
        };
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_board_free(&ids, &all)
        }));
    }
}

/// The part's own properties and those the user defined, filled ones or all, with a filter
/// on their names and values.
fn part_properties(ui: &mut egui::Ui, state: &AppState, part: &Object, pv: &mut PropsView) {
    let i = &state.i18n;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Filter"));
        ui.add(egui::TextEdit::singleline(&mut pv.part_filter).desired_width(120.0))
            .labelled_by(l.id);
        ui.checkbox(&mut pv.all_part_properties, i.tr("Show empty ones"));
    });
    let fmt = state.display_format();
    let want = pv.part_filter.trim().to_lowercase();
    let Some(s) = state.session() else { return };
    egui::ScrollArea::vertical()
        .id_salt("harness_board_part_scroll")
        .max_height(200.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_board_part_grid")
                .striped(true)
                .show(ui, |ui| {
                    for d in s.registry.listed(&part.class) {
                        let value = part.get(&d.key).map(|v| v.display(&fmt));
                        let value = value.unwrap_or_default();
                        if value.is_empty() && !pv.all_part_properties {
                            continue;
                        }
                        let name = i.tr(&d.name);
                        let found = |t: &str| t.to_lowercase().contains(&want);
                        if !want.is_empty() && !found(name) && !found(&value) {
                            continue;
                        }
                        ui.label(name);
                        ui.label(value);
                        ui.end_row();
                    }
                });
        });
}
