//! The properties of what is selected on a nailboard or cable drawing (T14.24, ADR-0285;
//! spec HDOC-007, HDOC-010, HDOC-042): general, position, attached documents, free
//! properties and part properties. Colours, lines and hatches are in the page editor's
//! properties panel, for these elements as for all others.

use eframe::egui;
use seized_core::command::Change;
use seized_core::formula::Formula;
use seized_core::groups;
use seized_core::harness_board as hb;
use seized_core::harness_board_layers as bl;
use seized_core::harness_board_move as bm;
use seized_core::harness_board_tables as btab;
use seized_core::harness_display as dc;
use seized_core::harness_doc as hd;
use seized_core::harness_drawing as hdr;
use seized_core::harness_free_symbol as free_symbol;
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
    /// The name (HDOC-007) of drawn element or free symbol `id`, as the tree shows it.
    pub fn name_board_element(&mut self, id: ObjectId, name: &str) -> Result<(), String> {
        let c = Change::set(
            id,
            name_key(self.project_doc()?, id),
            Value::Text(name.trim().into()),
        );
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

    /// Turns free symbol `id` about the three axes and scales it (HDOC-036).
    pub fn pose_board_symbol(&mut self, id: ObjectId, to: free_symbol::Pose) -> Result<(), String> {
        let changes = free_symbol::set_pose(self.project_doc()?, id, to)?;
        self.harness_project_commit_system("Place", changes)
    }

    /// Puts free symbol `id` of `page` at `to` mm above the page (HDOC-036).
    pub fn raise_board_symbol(
        &mut self,
        page: ObjectId,
        id: ObjectId,
        to: f64,
    ) -> Result<(), String> {
        let changes = free_symbol::set_height(self.project_doc()?, page, id, to)?;
        self.harness_project_commit_system("Place", changes)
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

impl AppState {
    /// Draws harness `s` of nailboard `board` in scale `to` (HDOC-031); it stays selected.
    pub fn scale_board_harness(
        &mut self,
        board: ObjectId,
        s: nb::Source,
        to: [u32; 2],
    ) -> Result<(), String> {
        self.board_step(board, "Scale", |doc, o| bm::scale_harness(doc, o, &s, to))?;
        let doc = self.project_doc()?;
        let o = doc.get(board).ok_or("The nailboard is gone")?;
        let elements = hb::elements_of(doc, o, s.harness);
        self.select_board_elements(board, &elements)
    }

    /// Lets text `id` of drawing `board` show what `f` gives (HDOC-021), or keep its words.
    pub fn bind_board_text(
        &mut self,
        board: ObjectId,
        id: ObjectId,
        f: Option<&Formula>,
    ) -> Result<(), String> {
        self.one_step("Formula", |s| {
            let o = s.project_doc()?.get(id).ok_or("The text is gone")?;
            let changes = seized_core::harness_window2d::bind_text(o, f);
            s.harness_project_commit("Formula", changes)?;
            s.update_nailboard(board)
        })
    }

    /// Shows or hides the wire symbols in the symbols of `objects` (HDOC-029).
    pub fn show_board_wire_symbols(
        &mut self,
        board: ObjectId,
        objects: &[ObjectId],
        show: bool,
    ) -> Result<(), String> {
        self.board_step(board, "Show wire symbols", |_, o| {
            Ok(vec![hdr::show_wire_symbols(o, objects, show)])
        })
    }
}

/// Where element or free symbol `id` has its name.
fn name_key(doc: &Document, id: ObjectId) -> &'static str {
    if doc.get(id).is_some_and(groups::is_group) {
        groups::BLOCK_NAME_KEY
    } else {
        hd::NAME_KEY
    }
}

/// The one thing `elements` are: an element, or all of one free symbol.
fn one_unit<'a>(doc: &'a Document, elements: &[&Object]) -> Option<&'a Object> {
    let mut units = elements.iter().map(|e| groups::unit_of(doc, e.id, true));
    let first = units.next()?;
    units.all(|u| u == first).then(|| doc.get(first))?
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
    if let (None, [e]) = (c.source, &c.elements[..])
        && e.class == seized_core::props::class::TEXT
    {
        bound_text(ui, i, board.id, e, asks);
    }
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
    match (c.source, one_unit(doc, &c.elements)) {
        (Some(o), _) => row(ui, "Name", o.text(hd::NAME_KEY)),
        (None, Some(e)) => {
            let l = ui.label(i.tr("Name"));
            let mut name = e.text(name_key(doc, e.id)).to_string();
            if crate::widgets::kept_line(ui, ("board_element_name", e.id), &l, &mut name) {
                let id = e.id;
                asks.push(Box::new(move |s: &mut AppState| {
                    s.name_board_element(id, &name)
                }));
            }
            ui.end_row();
            let kind = if groups::is_group(e) {
                "Free symbol"
            } else {
                seized_core::graphics::kind_name(e)
            };
            row(ui, "Type", i.tr(kind));
        }
        (None, None) => match hb::node_of(doc, board, &c.ids) {
            Some(s) => harness(ui, state, doc, board, s, asks),
            None => row(ui, "Selected", &c.elements.len().to_string()),
        },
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
    // HDOC-029: in the symbols the drawing has them in.
    if let Some(o) = c.source.filter(|_| hdr::shows_wire_symbols(doc, board))
        && c.elements
            .iter()
            .any(|e| hdr::holds_wire_symbols(board, e.text(dc::ROLE_KEY)))
    {
        ui.label("");
        let mut show = !hdr::without_wire_symbols(board).contains(&o.id);
        if ui.checkbox(&mut show, i.tr("Show wire symbols")).changed() {
            let (board, object) = (board.id, o.id);
            asks.push(Box::new(move |s: &mut AppState| {
                s.show_board_wire_symbols(board, &[object], show)
            }));
        }
        ui.end_row();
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

/// HDOC-021: the user's own text showing a value of the document or the project.
fn bound_text(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    board: ObjectId,
    e: &Object,
    asks: &mut Vec<Ask>,
) {
    use crate::harness_board_objects_ui::{formula_buttons, formula_editor};
    let before = Formula::of(e);
    let mut f = before.clone();
    let salt = e.id.to_string();
    ui.horizontal(|ui| {
        ui.label(i.tr("Text"));
        formula_buttons(ui, i, &salt, &mut f);
    });
    formula_editor(ui, i, &salt, &mut f);
    if f != before {
        let id = e.id;
        asks.push(Box::new(move |s: &mut AppState| {
            s.bind_board_text(board, id, f.as_ref())
        }));
    }
}

/// HDOC-031: a whole harness or cable unit, its name from the 3D document and its scale.
fn harness(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    s: nb::Source,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let cable = nb::is_cable_drawing(board);
    ui.label(i.tr("Name"));
    ui.label(doc.get(s.harness).map_or("", |h| h.text(hd::NAME_KEY)));
    ui.end_row();
    ui.label(i.tr("Type"));
    ui.label(i.tr(if cable { "Cable unit" } else { "Wire harness" }));
    ui.end_row();
    // The lengths of a cable drawing are schematic: a scale would say nothing.
    if cable {
        return;
    }
    let l = ui
        .label(i.tr("Scale ratio"))
        .on_hover_text(i.tr("Drawn length : true length, two whole numbers"));
    let now = bm::harness_scale(doc, board, &s);
    let mut text = now.map_or_else(String::new, |[a, b]| format!("{a}:{b}"));
    if crate::widgets::kept_line(ui, ("board_harness_scale", s.harness), &l, &mut text) {
        let board = board.id;
        asks.push(Box::new(move |st: &mut AppState| {
            let to = text
                .split_once(':')
                .and_then(|(a, b)| Some([a.trim().parse().ok()?, b.trim().parse().ok()?]))
                .ok_or("A scale is two whole numbers above zero")?;
            st.scale_board_harness(board, s, to)
        }));
    }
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
    // HDOC-036: a free symbol lies in space, seen from above.
    if c.source.is_none()
        && let Some(symbol) = one_unit(doc, &c.elements).filter(|o| groups::is_group(o))
        && btab::Spec::of(symbol).is_none()
    {
        symbol_place(ui, i, doc, page, symbol.id, asks);
    }
    // What the drawing keeps through Update, for what comes from the harness.
    if let Some((turned, scale)) = kept_place(doc, c.elements[0]) {
        ui.label(format!(
            "{}: {turned:.1} °   {}: {scale:.3}",
            i.tr("Rotation"),
            i.tr("Scale")
        ));
    }
}

/// The height, the turn about each axis and the scale of free symbol `id` (HDOC-036).
fn symbol_place(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    page: ObjectId,
    id: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let pose = free_symbol::pose(doc, id);
    // Digits a map of the page leaves behind the seventh are no value anybody typed.
    let shown = |v: f64| ((v * 1e4).round() / 1e4 + 0.0).to_string();
    // `name` is what the field is called for who cannot see the row it stands in.
    let field = |ui: &mut egui::Ui, label: &str, name: &str, at: f64| {
        ui.label(i.tr(label));
        let mut text = shown(at);
        let key = ("harness_board_symbol", name.to_owned(), id);
        crate::widgets::kept(ui, key, &mut text, |ui, t| {
            ui.add(egui::TextEdit::singleline(t).desired_width(50.0))
                .accessible_name(i.tr(name))
        })
        .then(|| text.trim().replace(',', ".").parse::<f64>().ok())
        .flatten()
    };
    ui.horizontal(|ui| {
        if let Some(to) = field(ui, "Z", "Z", free_symbol::height(doc, id)) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.raise_board_symbol(page, id, to)
            }));
        }
        ui.label("mm");
        if let Some(scale) = field(ui, "Scale", "Scale", pose.scale) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.pose_board_symbol(id, free_symbol::Pose { scale, ..pose })
            }));
        }
    });
    ui.horizontal(|ui| {
        ui.label(i.tr("Rotation"));
        for (k, (axis, name)) in [
            ("X", "Rotation X"),
            ("Y", "Rotation Y"),
            ("Z", "Rotation Z"),
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(to) = field(ui, axis, name, pose.turn[k]) {
                let mut to_pose = pose;
                to_pose.turn[k] = to;
                asks.push(Box::new(move |s: &mut AppState| {
                    s.pose_board_symbol(id, to_pose)
                }));
            }
        }
        ui.label("°");
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_imported_drawing_is_one_free_symbol_with_a_name() {
        // HDOC-036.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, id) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(id).unwrap();
        let file = tmp.path().join("clip.dxf");
        let mut text = String::from("0\nSECTION\n2\nENTITIES\n");
        for y in [0, 10] {
            text.push_str(&format!("0\nLINE\n8\n0\n10\n0\n20\n{y}\n11\n50\n21\n{y}\n"));
        }
        text.push_str("0\nENDSEC\n0\nEOF\n");
        std::fs::write(&file, text).unwrap();
        let scheme = seized_core::scheme::DEFAULT_SCHEME;
        let at = seized_geom::Point::new(5.0, 5.0);
        let n = s.insert_dxf_at(&file, scheme, page, (1.0, 1.0), at);
        assert_eq!(n, Ok(2));

        let free = |s: &AppState| {
            let doc = s.project_doc().unwrap();
            let groups = hb::tree(doc, doc.get(id).unwrap());
            let g = groups.into_iter().find(|g| g.label == "Free symbols");
            g.expect("the group").rows
        };
        let rows = free(&s);
        assert_eq!(rows.len(), 1, "one row for both lines");
        assert_eq!(
            (rows[0].label.as_str(), rows[0].elements.len()),
            ("clip", 2)
        );
        let doc = s.project_doc().unwrap();
        let elements: Vec<&Object> = rows[0]
            .elements
            .iter()
            .filter_map(|e| doc.get(*e))
            .collect();
        let symbol = one_unit(doc, &elements).unwrap().id;
        s.name_board_element(symbol, " Cable clip ").unwrap();
        assert_eq!(free(&s)[0].label, "Cable clip");

        // It lies in space: its place is typed in the properties, and each value is one step.
        s.select_board_elements(id, &rows[0].elements).unwrap();
        let size = |s: &AppState| {
            let shapes = s.selected_shapes(page);
            let r = shapes.iter().map(seized_geom::Shape::bounds);
            let r = r.reduce(seized_geom::Rect::union).unwrap();
            (r.width().round(), r.height().round())
        };
        assert_eq!(size(&s), (50.0, 10.0));
        let look = |s: &AppState| {
            let doc = s.project_doc().unwrap();
            let pose = free_symbol::pose(doc, symbol);
            (pose, free_symbol::height(doc, symbol))
        };
        let (mut pose, _) = look(&s);
        pose.turn[1] = 60.0;
        s.pose_board_symbol(symbol, pose).unwrap();
        assert_eq!(size(&s), (25.0, 10.0));
        s.raise_board_symbol(page, symbol, 12.0).unwrap();
        assert_eq!(look(&s).1, 12.0);
        s.undo(2).unwrap();
        assert_eq!((size(&s), look(&s).1), ((50.0, 10.0), 0.0));
    }

    #[test]
    fn the_tree_s_harness_is_scaled_as_a_whole_and_stays_chosen() {
        // HDOC-031.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, id) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let node = |s: &AppState| {
            let doc = s.project_doc().unwrap();
            let groups = hb::tree(doc, doc.get(id).unwrap());
            assert_eq!(groups[0].label, "Wire harnesses");
            groups[0].rows[0].clone()
        };
        let row = node(&s);
        s.select_board_elements(id, &row.elements).unwrap();
        let doc = s.project_doc().unwrap();
        let chosen: Vec<ObjectId> = s.element_selection.ids.iter().copied().collect();
        let source = hb::node_of(doc, doc.get(id).unwrap(), &chosen).unwrap();
        s.scale_board_harness(id, source, [1, 2]).unwrap();
        let doc = s.project_doc().unwrap();
        let board = doc.get(id).unwrap();
        assert_eq!(bm::harness_scale(doc, board, &source), Some([1, 2]));
        let chosen: Vec<ObjectId> = s.element_selection.ids.iter().copied().collect();
        assert_eq!(chosen.len(), node(&s).elements.len());
        assert_eq!(hb::node_of(doc, board, &chosen), Some(source));
    }

    #[test]
    fn a_text_on_a_drawing_shows_a_value_of_its_document() {
        // HDOC-021: bound through the formula editor, and followed at the next change.
        use seized_core::formula::{Scope, Step, Type};
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, id) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let page = s.board_page(id).unwrap();
        let at = Point::new(5.0, 5.0);
        let (text, c) = seized_core::text::new_text(
            page,
            at,
            [(
                seized_core::text::CONTENT_KEY,
                seized_core::text::neutral("?"),
            )],
        );
        s.harness_project_commit("Text", vec![c]).unwrap();
        let name = Formula {
            steps: vec![Step::Property {
                scope: Scope::Document,
                key: hpj::NAME_KEY.into(),
                name: "Name".into(),
                ty: Type::Text,
            }],
        };
        let shown = |s: &AppState| {
            let o = s.project_doc().unwrap().get(text).unwrap();
            seized_core::text::content_of(o, &seized_core::value::Lang::new("en")).to_string()
        };
        s.bind_board_text(id, text, Some(&name)).unwrap();
        s.set_harness_node_text(id, hpj::NAME_KEY, "Door left")
            .unwrap();
        s.update_nailboard(id).unwrap();
        assert_eq!(shown(&s), "Door left");
        s.bind_board_text(id, text, None).unwrap();
        s.set_harness_node_text(id, hpj::NAME_KEY, "Door right")
            .unwrap();
        s.update_nailboard(id).unwrap();
        assert_eq!(shown(&s), "Door left", "its words stay");
    }

    #[test]
    fn the_point_command_draws_a_point_with_each_click() {
        // HDOC-020.
        let mut t = crate::tools::Tool::Point;
        for x in [1.0, 2.0] {
            let at = seized_geom::Point::new(x, 0.0);
            let crate::tools::Outcome::Draw(shapes) = t.pick(at) else {
                panic!("a point is drawn");
            };
            assert_eq!(shapes, [seized_geom::Shape::Point { at }]);
        }
    }
}
