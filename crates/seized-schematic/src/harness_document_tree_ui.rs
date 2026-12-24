//! The document panel's tree view (HPRJ-026): the rows of `harness_tree` with their state
//! buttons and menus. A pin's row takes part in what is being done: a wire being drawn starts
//! or ends on it (HWS-002), and so does the end being reconnected.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_attached::Kind;
use seized_core::harness_cable_place as cp;
use seized_core::harness_doc::{self as hd, Category};
use seized_core::harness_manipulate as hm;
use seized_core::harness_merge::Spot;
use seized_core::harness_paths::{self as hpa, End, EndSide};
use seized_core::harness_prefs as prefs;
use seized_core::harness_project_prefs::TreeNames;
use seized_core::harness_tree::{self as ht, Group, Node, Row};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::harness_mouse_ui::PathPoint;
use crate::i18n::I18n;
use crate::state::AppState;

/// Anchored rows (HPRJ-071).
const ANCHORED: egui::Color32 = egui::Color32::from_rgb(200, 150, 0);
const INDENT: f32 = 14.0;

/// What is open and chosen in the tree.
#[derive(Debug, Default)]
pub struct TreeView {
    /// Categories folded.
    folded: BTreeSet<Category>,
    /// Rows unfolded; the others show nothing below them.
    open: BTreeSet<Row>,
    /// The pin or wire end chosen; an object's row is chosen with the object.
    pub(crate) chosen: Option<Row>,
    /// The buttons of the rows' states are put away, but for those that are on (HPRJ-026).
    plain: bool,
    /// The selection the tree last followed.
    followed: Vec<ObjectId>,
    read: Option<Read>,
}

/// The rows as last read from the document.
#[derive(Debug)]
struct Read {
    document: ObjectId,
    revision: u64,
    filter: String,
    groups: Vec<Group>,
}

impl TreeView {
    fn groups(&mut self, doc: &Document, document: ObjectId, filter: &str) -> Vec<Group> {
        let revision = doc.revision();
        if let Some(r) = &self.read
            && (r.document, r.revision) == (document, revision)
            && r.filter == filter
        {
            return r.groups.clone();
        }
        let groups = ht::filter(doc, ht::tree(doc, document), filter);
        self.read = Some(Read {
            document,
            revision,
            filter: filter.to_string(),
            groups: groups.clone(),
        });
        groups
    }

    /// Unfolds everything above the first row that `is`.
    fn reveal(&mut self, groups: &[Group], is: &dyn Fn(Row) -> bool) {
        for g in groups {
            if let Some(mut path) = g.nodes.iter().find_map(|n| n.path_to(is)) {
                path.pop();
                self.folded.remove(&g.category);
                self.open.extend(path);
                return;
            }
        }
    }

    /// Chooses row `row`: with a pin the tree goes to it.
    pub fn choose(&mut self, row: Row) {
        self.chosen = Some(row);
        self.followed.clear();
    }

    /// Everything unfolded, or only the categories left.
    pub(crate) fn fold_all(&mut self, groups: &[Group], fold: bool) {
        self.open.clear();
        self.folded.clear();
        if fold {
            self.folded.extend(groups.iter().map(|g| g.category));
        } else {
            let all = groups.iter().flat_map(|g| g.nodes.iter());
            self.open.extend(all.flat_map(Node::rows));
        }
    }

    /// `+` and `-` for the chosen row or its category, `*` and `/` for all (HPRJ-026).
    fn keys(&mut self, ui: &egui::Ui, groups: &[Group], chosen: Option<Row>) {
        let (plus, minus, star, slash) = ui.input(|k| {
            let typed = |c: &str| {
                k.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Text(t) if t == c))
            };
            (typed("+"), typed("-"), typed("*"), typed("/"))
        });
        if slash {
            self.fold_all(groups, true);
            return;
        }
        let at = chosen.and_then(|row| {
            groups.iter().find_map(|g| {
                let n = g.nodes.iter().find_map(|n| node(n, row))?;
                Some((g.category, n))
            })
        });
        match at {
            Some((category, n)) => {
                if plus || star {
                    self.folded.remove(&category);
                }
                if plus {
                    self.open.insert(n.row);
                }
                if star {
                    self.open.extend(n.rows());
                }
                if minus && !self.open.remove(&n.row) {
                    self.folded.insert(category);
                }
            }
            None if star => {
                self.fold_all(groups, false);
            }
            None => {}
        }
    }
}

fn node(n: &Node, row: Row) -> Option<&Node> {
    if n.row == row {
        return Some(n);
    }
    n.children.iter().find_map(|c| node(c, row))
}

impl AppState {
    /// A click on row `row` of the tree: a pin goes to the command that waits for one, any
    /// other row selects its object.
    fn choose_harness_row(&mut self, row: Row, add: bool) -> Result<(), String> {
        if self.harness_attaching.is_some() {
            return self.attach_harness_to(crate::harness_attach_ui::Target::row(row));
        }
        if self.harness_adding.is_some() {
            return self.add_harness_to_row(row.object());
        }
        if self.harness_points.is_some()
            && let Ok(doc) = self.project_doc()
            && doc
                .get(row.object())
                .is_some_and(|o| o.class == hd::PLACEMENT_CLASS)
        {
            return self.harness_point_taken(Spot::Part {
                part: row.object(),
                at: None,
            });
        }
        if let Row::Pin { placement, pin } = row {
            let to = End::Pin { placement, pin };
            if self.harness_reconnect.is_some() {
                return self.harness_reconnect_to(to);
            }
            if self
                .harness_drawing
                .as_ref()
                .is_some_and(|d| d.draft.kind.ends_on_pins())
            {
                return self.harness_path_end(to).map(drop);
            }
        }
        let id = row.object();
        if !self.project_doc()?.get(id).is_some_and(hd::selectable) {
            return Ok(());
        }
        if !add {
            self.selection3d = vec![id];
        } else if !self.selection3d.contains(&id) {
            self.selection3d.push(id);
        }
        if let Some(p) = &mut self.harness_panel {
            p.tree.chosen = Some(row);
        }
        // The end's point is chosen with it, to be dragged.
        if let Row::End { path, side, .. } = row {
            let doc = self.project_doc()?;
            let last = hpa::control_points(doc, path).len() + 1;
            let k = if side == EndSide::A { 0 } else { last };
            self.harness_mouse.point = Some(PathPoint { path, k });
        }
        Ok(())
    }

    /// Go to pin, Go to wire (HPRJ-026): row `row` chosen and its object selected.
    fn go_to_harness_row(&mut self, row: Row) -> Result<(), String> {
        self.selection3d = vec![row.object()];
        if let Some(p) = &mut self.harness_panel {
            p.tree.choose(row);
        }
        Ok(())
    }
}

/// What the rows are drawn with.
struct Rows<'a> {
    state: &'a AppState,
    doc: &'a Document,
    i: &'a I18n,
    names: TreeNames<'a>,
    /// While a filter is set everything it left is shown.
    all_open: bool,
}

/// The tree view tab.
#[allow(clippy::too_many_arguments)]
pub fn show(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    document: ObjectId,
    filter: &str,
    tv: &mut TreeView,
    hovered: &mut Option<ObjectId>,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let Some(d) = doc.get(document) else { return };
    let groups = tv.groups(doc, document, filter);
    let selected = state.selection3d.first().copied();
    // HDOC-061: what is selected in the view shows in the tree, unless the user wants the
    // tree left alone.
    if tv.followed != state.selection3d {
        tv.followed.clone_from(&state.selection3d);
        tv.chosen = tv.chosen.filter(|r| Some(r.object()) == selected);
        let to = tv.chosen.or(selected.map(Row::Object));
        if let Some(to) = to
            && (tv.chosen.is_some() || !state.settings.bool(prefs::KEEP_TREE_SETTING))
        {
            tv.reveal(&groups, &|r| r == to);
        }
    }
    if ui.ctx().memory(|m| m.focused()).is_none() {
        tv.keys(ui, &groups, tv.chosen.or(selected.map(Row::Object)));
    }
    *hovered = None;
    let rows = Rows {
        state,
        doc,
        i,
        names: TreeNames::new(doc, d, &state.settings, state.display_format()),
        all_open: !filter.trim().is_empty(),
    };
    ui.horizontal(|ui| {
        for (label, fold) in [("Expand all", false), ("Collapse all", true)] {
            if ui.small_button(i.tr(label)).clicked() {
                tv.fold_all(&groups, fold);
            }
        }
        let mut quick = !tv.plain;
        ui.toggle_value(&mut quick, i.tr("Quick actions"))
            .on_hover_text(i.tr("Shows the buttons of the row under the mouse"));
        tv.plain = !quick;
    });
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            for g in &groups {
                let folded = tv.folded.contains(&g.category);
                let head = format!(
                    "{} {} ({})",
                    if folded { "+" } else { "-" },
                    i.tr(g.category.label()),
                    g.nodes.len()
                );
                if ui.selectable_label(false, head).clicked() {
                    if folded {
                        tv.folded.remove(&g.category);
                    } else {
                        tv.folded.insert(g.category);
                    }
                }
                if !folded {
                    for n in &g.nodes {
                        rows.node(ui, n, 1, tv, hovered, asks);
                    }
                }
            }
        });
}

/// A dashed square: the mark of a rapid prototype (HWS-052).
fn prototype_mark(ui: &mut egui::Ui) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(egui::Vec2::splat(INDENT), egui::Sense::hover());
    let r = r.shrink(2.0);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
    ui.painter()
        .extend(egui::Shape::dashed_line(&corners, stroke, 2.0, 2.0));
    response
}

impl Rows<'_> {
    fn node(
        &self,
        ui: &mut egui::Ui,
        n: &Node,
        depth: usize,
        tv: &mut TreeView,
        hovered: &mut Option<ObjectId>,
        asks: &mut Vec<Ask>,
    ) {
        let open = self.all_open || tv.open.contains(&n.row);
        let line = ui.horizontal(|ui| {
            ui.add_space(INDENT * depth as f32);
            let on = ui.rect_contains_pointer(ui.max_rect());
            if n.children.is_empty() {
                ui.add_space(INDENT);
            } else if ui
                .add(
                    egui::Button::new(if open { "-" } else { "+" })
                        .frame(false)
                        .min_size(egui::vec2(INDENT, 0.0)),
                )
                .clicked()
                && !tv.open.remove(&n.row)
            {
                tv.open.insert(n.row);
            }
            let label = self.label(ui, n.row, tv.chosen, asks);
            if let Row::Object(id) = n.row {
                self.states(ui, id, on && !tv.plain, asks);
            }
            (on, label)
        });
        let (on, r) = line.inner;
        if on {
            *hovered = Some(n.row.object());
        }
        // HPRJ-094: a conductor's lengths in its tooltip.
        let r = match (n.row, self.doc.get(n.row.object())) {
            (Row::Object(_), Some(o))
                if o.class == hd::PATH_CLASS && cp::conductor(self.doc, o) =>
            {
                r.on_hover_text(format!(
                    "{}: {:.1} mm\n{}: {:.1} mm",
                    self.i.tr("Length"),
                    seized_core::harness_routing::length(self.doc, o),
                    self.i.tr("Raw length"),
                    seized_core::harness_routing::raw_length(self.doc, o),
                ))
            }
            _ => r,
        };
        r.context_menu(|ui| self.menu(ui, n, asks));
        if open {
            for c in &n.children {
                self.node(ui, c, depth + 1, tv, hovered, asks);
            }
        }
    }

    fn label(
        &self,
        ui: &mut egui::Ui,
        row: Row,
        chosen: Option<Row>,
        asks: &mut Vec<Ask>,
    ) -> egui::Response {
        let o = self.doc.get(row.object());
        let mut text = match (row, o) {
            (Row::Object(_), Some(o)) => self.names.of(o),
            _ => String::new(),
        };
        if text.trim().is_empty() {
            text = ht::label(self.doc, row);
        }
        if let Row::End {
            side,
            on_pin: false,
            ..
        } = row
        {
            let end = match side {
                EndSide::A => "Start",
                EndSide::B => "End",
            };
            text = format!("{}: {text}", self.i.tr(end));
        }
        let mut text = egui::RichText::new(text);
        if let (Row::Object(_), Some(o)) = (row, o) {
            if hd::hidden(o) || cp::latent(o) {
                text = text.color(ui.visuals().weak_text_color());
            } else if hm::anchored(o) {
                text = text.color(ANCHORED);
            }
        }
        if matches!(row, Row::Object(_)) && o.is_some_and(|o| self.is_prototype(o)) {
            prototype_mark(ui).on_hover_text(self.i.tr("Rapid prototype"));
        }
        let on = match row {
            Row::Object(id) => {
                self.state.selection3d.contains(&id)
                    && chosen.is_none_or(|c| c.object() != id || c == row)
            }
            _ => chosen == Some(row) && self.state.selection3d.contains(&row.object()),
        };
        let r = ui.selectable_label(on, text);
        if r.clicked() {
            let add = ui.input(|k| k.modifiers.command);
            asks.push(Box::new(move |s: &mut AppState| {
                s.choose_harness_row(row, add)
            }));
        }
        r
    }

    fn is_prototype(&self, o: &Object) -> bool {
        hd::stored_part(self.doc, o).is_some_and(seized_core::harness_prototypes::is_prototype)
    }

    /// The buttons of an object's states: each stays while its state is on.
    fn states(&self, ui: &mut egui::Ui, id: ObjectId, hovered: bool, asks: &mut Vec<Ask>) {
        let Some(o) = self.doc.get(id) else { return };
        let i = self.i;
        let st = hd::row_state(o, hovered);
        // A constraint and an accessory without graphics have nothing to show or hide.
        let drawn = o.class == hd::PLACEMENT_CLASS
            || o.class == hd::PATH_CLASS
            || o.class == seized_core::harness_auxiliary::CLASS;
        if !drawn {
            return;
        }
        // HPRJ-071: the Anchored button, which stays while the object is anchored.
        let anchored = hm::anchored(o);
        if o.class == hd::PLACEMENT_CLASS
            && (hovered || anchored)
            && ui
                .add(egui::Button::selectable(anchored, i.tr("Anchored")).small())
                .clicked()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.anchor_harness_objects(&[id], !anchored)
            }));
        }
        let mut states = [
            (st.show_hide_icon, hd::HIDDEN_KEY, "Show", "Hide"),
            (
                st.selectable_icon,
                hd::UNSELECTABLE_KEY,
                "Selectable",
                "Not selectable",
            ),
            (
                st.highlight_icon,
                hd::HIGHLIGHTED_KEY,
                "Remove highlight",
                "Highlight",
            ),
        ];
        // What stays comes first, so that it does not move away from under the mouse when
        // the others appear.
        let on = |key: &str| o.get(key).and_then(Value::as_bool) == Some(true);
        states.sort_by_key(|(_, key, _, _)| !on(key));
        for (_, key, back, set) in states.into_iter().filter(|s| s.0) {
            let label = i.tr(if on(key) { back } else { set });
            if ui.small_button(label).clicked() {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.toggle_harness_state(id, key)
                }));
            }
        }
    }

    /// The commands of a row (HPRJ-026).
    fn menu(&self, ui: &mut egui::Ui, n: &Node, asks: &mut Vec<Ask>) {
        let i = self.i;
        let mut item = |ui: &mut egui::Ui, label: &str, ask: Ask| {
            if ui.button(i.tr(label)).clicked() {
                asks.push(ask);
                ui.close();
            }
        };
        match n.row {
            Row::Object(id) => {
                if self
                    .doc
                    .get(id)
                    .is_some_and(|o| o.class == hm::CONSTRAINT_CLASS)
                {
                    item(
                        ui,
                        "Toggle master/slave",
                        Box::new(move |s| s.toggle_harness_constraint(id)),
                    );
                    item(
                        ui,
                        "Delete",
                        Box::new(move |s| s.delete_harness_constraint(id)),
                    );
                    return;
                }
                crate::harness_menu_ui::menu(self.state, ui, i, id, asks);
            }
            Row::Pin { placement, pin } => {
                // HPRJ-026: from a pin to the wire on it.
                for c in &n.children {
                    if let Row::End { path, side, .. } = c.row {
                        let to = Row::End {
                            path,
                            side,
                            on_pin: false,
                        };
                        let name = ht::label(self.doc, c.row);
                        let text = format!("{} {name}", i.tr("Go to wire"));
                        if ui.button(text).clicked() {
                            asks.push(Box::new(move |s: &mut AppState| s.go_to_harness_row(to)));
                            ui.close();
                        }
                    }
                }
                let mut item = |ui: &mut egui::Ui, label: &str, ask: Ask| {
                    if ui.button(i.tr(label)).clicked() {
                        asks.push(ask);
                        ui.close();
                    }
                };
                // HWS-014, HWS-015, HWS-018, HWS-019: the part navigator's part on this pin.
                for (label, kind) in [
                    ("Cavity seal", Kind::Seal),
                    ("Cavity plug", Kind::Plug),
                    ("Wire terminal", Kind::Terminal),
                ] {
                    item(
                        ui,
                        label,
                        Box::new(move |s| s.attach_harness_part_on_pin(kind, placement, pin)),
                    );
                }
                item(
                    ui,
                    "Attach accessory",
                    Box::new(move |s| {
                        s.attach_harness_accessory(placement, Some(pin), false)
                            .map(drop)
                    }),
                );
            }
            Row::End { path, side, on_pin } => {
                let Some(o) = self.doc.get(path) else { return };
                if on_pin {
                    let to = Row::End {
                        path,
                        side,
                        on_pin: false,
                    };
                    item(ui, "Go to wire", Box::new(move |s| s.go_to_harness_row(to)));
                    return;
                }
                if let End::Pin { placement, pin } = hpa::end(o, side) {
                    let to = Row::Pin { placement, pin };
                    item(ui, "Go to pin", Box::new(move |s| s.go_to_harness_row(to)));
                }
                if cp::shield(self.doc, o) == Some(true) {
                    for (label, on) in [("Connect shield", true), ("Disconnect shield", false)] {
                        item(
                            ui,
                            label,
                            Box::new(move |s| s.connect_harness_shield(path, &[side], on)),
                        );
                    }
                } else {
                    item(
                        ui,
                        "Wire terminal",
                        Box::new(move |s| s.attach_harness_terminal(path, side)),
                    );
                }
            }
        }
    }
}
