//! The 2D panel layout navigator (T7.2, ADR-0256; spec GED-073, GED-076…078, GED-084): every
//! part of the project's devices with its placed and unplaced quantity, as a list with the
//! user's columns or as the tree of [`seized_core::panel_tree`], filtered by Find and by
//! saved filters. Placing unplaced parts on the panel (a whole terminal strip on request),
//! along a rail, or a part without a schematic through New device.

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::{Object, ObjectId};
use seized_core::panel_layout::{self as pl, PartRow};
use seized_core::panel_tree::{self, Level, Node};
use seized_core::part_reference as pr;
use seized_core::symbol::Variant;
use seized_geom::Point;

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::nav_commands::{Common, ListMode};
use crate::panel_layout_ui::{Ask, Extension, Pending, ToPlace};
use crate::state::AppState;

/// New device (GED-077): a part placed without a schematic counterpart.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewDevice {
    pub number: String,
    pub variant: String,
    pub tag: String,
}

/// The navigator's graphical preview (GED-073): the part marked last and what it looks like
/// on a panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub row: ObjectId,
    pub number: String,
    pub variant: String,
    pub graphic: Option<Variant>,
}

/// The navigator's state. A row of it is a part reference of a device, or in the tree also
/// a placement; `selected` holds either.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PanelLayoutNav {
    pub mode: ListMode,
    /// The macro-based tree instead of the identifier-based one (GED-073).
    pub by_macro: bool,
    pub find: String,
    pub selected: Vec<ObjectId>,
    /// Where a Shift+click range begins.
    anchor: Option<ObjectId>,
    pub preview: Option<Preview>,
    /// GED-076: the rows waiting for the whole-strip answer, along a rail or not.
    pub ask_strip: Option<(String, Vec<ObjectId>, bool)>,
    pub new_device: Option<NewDevice>,
    /// GED-086: the Extension and distance dialog of the next placement.
    pub extension: Option<Extension>,
    /// GED-074: the parts waiting for the answer whether a mounting panel without a macro
    /// takes its part's dimensions, along a rail or not.
    pub panel_dimensions: Option<(Vec<Pending>, bool)>,
    /// GED-073: the placements whose deletion waits for the warning's answer.
    pub confirm_delete: Option<Vec<ObjectId>>,
    /// GED-084: the placements whose main elements wait for the warning's answer.
    pub confirm_main_elements: Option<Vec<ObjectId>>,
    /// GED-084: the parts whose changed dimensions wait for their answer, first asked first.
    pub dimension_updates: Vec<pl::DimensionUpdate>,
    /// GED-083: the Edit legend item dialog.
    pub legend: Option<crate::legend_ui::LegendEdit>,
    /// How that dialog's table is shown.
    pub legend_view: ListMode,
    /// GED-086: the navigator's own settings dialog.
    pub settings: bool,
}

/// The list view's columns (GED-073), then the configured ones, which take a property from
/// the part reference, its function or its placements.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "panel_layout_list",
    class: seized_core::function::CLASS,
    titles: &[
        "Device tag",
        "Part number",
        "Variant",
        "Quantity",
        "Unplaced",
        "Legend item",
    ],
};

/// Column `c` of the list for row `r`.
fn cell(doc: &seized_core::object::Document, i: &I18n, r: &PartRow, c: usize) -> String {
    match c {
        0 if r.dt.is_empty() => i.tr("Without DT").to_string(),
        0 => r.dt.clone(),
        1 => r.number.clone(),
        2 => r.variant.clone(),
        3 => r.quantity.to_string(),
        4 => r.unplaced().to_string(),
        _ => panel_tree::legend_text(doc, r),
    }
}

impl AppState {
    /// Whether the navigator's Find and filter let part `reference` of function `o` through;
    /// `dt` is its device tag as listed.
    fn panel_part_shown(&self, dt: &str, reference: Option<&Object>, tested: &Object) -> bool {
        let find = self.panel_layout_nav.find.to_lowercase();
        let number = reference.map_or("", |r| r.text(pr::NUMBER_KEY));
        (find.is_empty()
            || dt.to_lowercase().contains(&find)
            || number.to_lowercase().contains(&find))
            && self.nav_filters[&NavList::PanelLayout]
                .filter()
                .is_none_or(|f| f.matches(tested, &self.display_format()))
    }

    /// The navigator's rows, filtered by Find and the saved filter (GED-073).
    pub fn panel_layout_rows(&self) -> Vec<PartRow> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        pl::part_rows(&s.doc, &self.completion())
            .into_iter()
            .filter(|r| {
                panel_tree::tested_row(&s.doc, r)
                    .is_some_and(|t| self.panel_part_shown(&r.dt, s.doc.get(r.reference), &t))
            })
            .collect()
    }

    /// The navigator's tree for its rows `rows` (GED-073).
    fn panel_layout_tree(&self, rows: &[PartRow]) -> Vec<Node> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        panel_tree::tree(
            &s.doc,
            &c,
            rows,
            self.panel_layout_nav.by_macro,
            |o, reference| {
                let dt = seized_core::device_tag::shown(&s.doc, o, &c);
                self.panel_part_shown(&dt, reference, &panel_tree::tested(o, reference))
            },
        )
    }

    /// The placements the navigator's rows `ids` stand for: themselves, or those of a part.
    fn placements_for(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = Vec::new();
        let own = |id: &ObjectId| doc.get(*id).is_some_and(pl::is_placement);
        out.extend(ids.iter().filter(|id| own(id)));
        for r in pl::part_rows(doc, &self.completion()) {
            if ids.contains(&r.reference) {
                out.extend(r.placements.iter().filter(|p| own(p)));
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|id| seen.insert(*id));
        out
    }

    /// The functions the navigator's rows `ids` stand for: placements themselves, for a part
    /// the function holding it.
    fn functions_for(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out: Vec<ObjectId> = Vec::new();
        for o in ids.iter().filter_map(|id| doc.get(*id)) {
            let f = if o.class == pr::CLASS {
                o.parent
            } else {
                Some(o.id)
            };
            if let Some(f) = f.filter(|f| !out.contains(f)) {
                out.push(f);
            }
        }
        out
    }

    /// Place on mounting panel / rail (GED-076, GED-078) for the parts `ids`: their unplaced
    /// ones one per click; a strip none of which is placed asks first.
    pub fn place_rows(
        &mut self,
        ids: &[ObjectId],
        rail: bool,
        whole_strip: Option<bool>,
    ) -> Result<(), String> {
        if !self.on_panel_layout() {
            return Err("Open a panel layout page with a mounting panel first".into());
        }
        let rows: Vec<PartRow> = self
            .panel_layout_rows()
            .into_iter()
            .filter(|r| ids.contains(&r.reference))
            .collect();
        match self.pending_for(&rows, whole_strip) {
            Ok(queue) if queue.is_empty() => Err("Every selected part is placed".into()),
            Ok(queue) => {
                self.panel_layout_nav.ask_strip = None;
                self.start_placing_parts(queue, rail);
                Ok(())
            }
            Err(Ask::WholeStrip(dt)) => {
                self.panel_layout_nav.ask_strip = Some((dt, ids.to_vec(), rail));
                Ok(())
            }
            Err(Ask::Failed(e)) => Err(e),
        }
    }

    /// New device (GED-077): part `d` placed with the next click, its definition by its
    /// classification; its properties then open.
    pub fn place_new_device(&mut self, d: &NewDevice) -> Result<(), String> {
        if !self.on_panel_layout() {
            return Err("Open a panel layout page with a mounting panel first".into());
        }
        if d.number.trim().is_empty() {
            return Err("Enter the part number".into());
        }
        self.panel_layout_nav.new_device = None;
        self.start_placing_parts(
            vec![Pending::Part(Box::new(ToPlace {
                number: d.number.trim().into(),
                variant: d.variant.trim().into(),
                tag: d.tag.trim().into(),
                // GED-081: a new device takes the panel's structure.
                inherit: true,
                ..ToPlace::default()
            }))],
            false,
        );
        Ok(())
    }

    /// Delete (GED-073): removes the placements `ids` after the warning, keeping the devices'
    /// parts and functions.
    pub fn delete_part_placements(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes: Vec<Change> = Vec::new();
        for id in ids {
            if !doc.get(*id).is_some_and(pl::is_placement) {
                return Err("Only part placements are deleted here".into());
            }
            changes.extend(
                pr::references(doc, *id)
                    .iter()
                    .map(|r| Change::Remove(r.id)),
            );
            changes.push(Change::Remove(*id));
        }
        let label = self.i18n.tr("Delete placement").to_string();
        self.panel_layout_nav.selected.clear();
        self.commit_project(label, changes)
    }

    /// Go to (graphic) (GED-084) of the navigator's rows `ids`: their placements on the panel;
    /// with none placed, the functions holding them in the schematic. Those on one page are
    /// selected together. A part on no page is refused.
    pub fn go_to_graphic(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let placed = self.placements_for(ids);
        let targets = if placed.is_empty() {
            self.functions_for(ids)
        } else {
            placed
        };
        let s = self.session().ok_or("no project is open")?;
        let page_of = |id: &ObjectId| {
            s.doc
                .get(*id)?
                .parent
                .and_then(|p| s.doc.get(p))
                .filter(|p| p.class == seized_core::props::class::PAGE)
                .map(|p| p.id)
        };
        let Some(page) = targets.iter().find_map(page_of) else {
            let o = targets
                .first()
                .and_then(|id| s.doc.get(*id))
                .ok_or("No such element")?;
            return Err(format!(
                "{} is not placed",
                seized_core::device_tag::shown(&s.doc, o, &self.completion())
            ));
        };
        let here = targets
            .into_iter()
            .filter(|id| page_of(id) == Some(page))
            .collect();
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = here;
        Ok(())
    }

    /// Go to main function (GED-084): from placement `id` to its device's main function.
    pub fn go_to_main_function(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let main = pl::main_function_of(doc, &self.completion(), id)
            .ok_or("The device has no main function")?;
        self.go_to_graphic(&[main])
    }

    /// The placements among the elements selected in the editor (GED-083, GED-084).
    pub fn selected_placements(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let ids = self.element_selection.ids.iter();
        ids.filter(|id| doc.get(**id).is_some_and(pl::is_placement))
            .copied()
            .collect()
    }

    /// The preview of the part marked last (GED-073), read again only for another row.
    fn update_panel_preview(&mut self) {
        let part = self.panel_layout_nav.selected.last().and_then(|id| {
            let doc = &self.session()?.doc;
            let o = doc.get(*id)?;
            let refs = pr::references(doc, *id);
            let r = if o.class == pr::CLASS {
                o
            } else {
                *refs.first()?
            };
            let text = |k| r.text(k).to_string();
            Some((*id, text(pr::NUMBER_KEY), text(pr::VARIANT_KEY)))
        });
        let shown = self.panel_layout_nav.preview.as_ref();
        if shown.map(|p| (&p.row, &p.number, &p.variant))
            == part.as_ref().map(|(r, n, v)| (r, n, v))
        {
            return;
        }
        self.panel_layout_nav.preview = part.map(|(row, number, variant)| Preview {
            row,
            graphic: self.part_graphic(&number, &variant),
            number,
            variant,
        });
    }
}

/// What the navigator's menus ask for; `Vec<ObjectId>` are rows of it.
enum Do {
    Place(Vec<ObjectId>, bool),
    NewDevice,
    LockedArea,
    Delete(Vec<ObjectId>),
    GoTo(Vec<ObjectId>),
    GoToMain(ObjectId),
    Properties(Vec<ObjectId>),
    PropertiesGlobal(ObjectId),
    UpdateMainElements(Vec<ObjectId>),
    UpdateDimensions,
    Settings,
    EditLegend(ObjectId),
    WindowLegends,
    SelectAll,
    Common(Common),
}

/// The menu of the rows `ids`; without any, of the navigator.
fn menu(ui: &mut egui::Ui, i: &I18n, state: &AppState, ids: &[ObjectId], ask: &mut Option<Do>) {
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Do| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    let on_page = state.can_edit() && state.on_panel_layout();
    let placements = state.placements_for(ids);
    let functions = state.functions_for(ids);
    let place = on_page && !ids.is_empty();
    item(
        ui,
        place,
        "Place on mounting panel",
        Do::Place(ids.to_vec(), false),
    );
    item(
        ui,
        place,
        "Place on mounting rail",
        Do::Place(ids.to_vec(), true),
    );
    item(ui, on_page, "New device…", Do::NewDevice);
    item(ui, on_page, "Locked area", Do::LockedArea);
    if let Some(first) = functions.first() {
        ui.separator();
        item(ui, true, "Go to (graphic)", Do::GoTo(ids.to_vec()));
        if let Some(p) = placements.first() {
            item(ui, true, "Go to main function", Do::GoToMain(*p));
        }
        let placed = state.can_edit() && !placements.is_empty();
        item(
            ui,
            placed,
            "Delete placement",
            Do::Delete(placements.clone()),
        );
        item(
            ui,
            placed,
            "Update main elements",
            Do::UpdateMainElements(placements.clone()),
        );
        let about = if placements.is_empty() {
            functions.clone()
        } else {
            placements
        };
        item(ui, true, "Properties", Do::Properties(about));
        item(
            ui,
            true,
            "Properties (global)",
            Do::PropertiesGlobal(*first),
        );
    }
    ui.separator();
    item(
        ui,
        state.can_edit(),
        "Update part dimensions",
        Do::UpdateDimensions,
    );
    item(ui, on_page, "Generate window legends", Do::WindowLegends);
    item(ui, true, "Select all", Do::SelectAll);
    item(ui, true, "Settings…", Do::Settings);
    if !functions.is_empty() {
        ui.separator();
        if let Some(c) = crate::nav_commands::menu(ui, i, &functions, true, None) {
            *ask = Some(Do::Common(c));
        }
    }
}

fn run(state: &mut AppState, a: Do, order: Vec<ObjectId>) {
    let r = match a {
        Do::Place(ids, rail) => state.place_rows(&ids, rail, None),
        Do::NewDevice => {
            state.panel_layout_nav.new_device = Some(NewDevice::default());
            Ok(())
        }
        Do::LockedArea => {
            state.start_tool(crate::tools::Tool::PlaceBox {
                kind: crate::tools::BoxKind::LockedArea,
                first: None,
                existing: None,
            });
            Ok(())
        }
        Do::Delete(ids) => {
            state.panel_layout_nav.confirm_delete = Some(ids);
            Ok(())
        }
        Do::GoTo(ids) => state.go_to_graphic(&ids),
        Do::GoToMain(id) => state.go_to_main_function(id),
        Do::UpdateMainElements(ids) => {
            state.ask_update_main_elements(ids);
            Ok(())
        }
        Do::UpdateDimensions => state.start_dimension_update(),
        Do::EditLegend(panel) => state.open_legend_edit(panel),
        Do::WindowLegends => state.start_window_legends(),
        Do::Settings => {
            state.panel_layout_nav.settings = true;
            Ok(())
        }
        Do::Properties(ids) => match ids[..] {
            [id] => {
                state.open_component(id);
                Ok(())
            }
            _ => state.edit_properties(ids),
        },
        Do::PropertiesGlobal(id) => {
            state.open_component_global(id);
            Ok(())
        }
        Do::SelectAll => {
            state.panel_layout_nav.selected = order;
            Ok(())
        }
        Do::Common(c) => {
            crate::nav_commands::run(state, c, None);
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The settings page of the panel layout defaults (GED-086).
const SETTINGS_PAGE: &str = "User/Graphical editing/2D panel layout";

/// The navigator's own windows: they also answer to commands of the editor, so they show
/// without the navigator.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    extension_window(state, ctx);
    panel_dimensions_window(state, ctx);
    let i = state.i18n.clone();
    if state.panel_layout_nav.settings {
        let mut open = true;
        egui::Window::new(i.tr("Panel layout settings"))
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                crate::settings_ui::settings_grid(state, ui, SETTINGS_PAGE);
                if let Some(m) = &state.settings_ui.message {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(m));
                }
            });
        state.panel_layout_nav.settings = open;
    }
    // GED-084: the warning before Update main elements.
    let Some(ids) = state.panel_layout_nav.confirm_main_elements.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Update main elements"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The parts data of the main functions of the selected devices will be deleted and replaced by their placements' parts. Continue?",
            ));
            answer = yes_no(ui, &i);
        });
    if let Some(yes) = answer {
        state.panel_layout_nav.confirm_main_elements = None;
        if yes && let Err(e) = state.update_main_elements(&ids) {
            state.status = e;
        }
    }
}

/// Yes and No; the answer once one is clicked.
fn yes_no(ui: &mut egui::Ui, i: &I18n) -> Option<bool> {
    ui.horizontal(|ui| {
        let yes = ui.button(i.tr("Yes")).clicked();
        let no = ui.button(i.tr("No")).clicked();
        (yes || no).then_some(yes)
    })
    .inner
}

/// The Extension and distance dialog (GED-086), before a placement of manual input.
fn extension_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut e) = state.panel_layout_nav.extension.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new(i.tr("Extension and distance"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("{} {}", i.tr("Part number"), e.part.number));
            egui::Grid::new("panel_layout_extension")
                .num_columns(2)
                .show(ui, |ui| {
                    for (label, v) in [
                        ("Width", &mut e.width),
                        ("Height", &mut e.height),
                        ("Distance horizontal", &mut e.horizontal),
                        ("Distance vertical", &mut e.vertical),
                    ] {
                        let l = ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(v).speed(0.5).suffix(" mm"))
                            .labelled_by(l.id);
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel {
        state.cancel_extension();
        return;
    }
    state.panel_layout_nav.extension = Some(e);
    if ok && let Err(m) = state.confirm_extension() {
        state.status = m;
    }
}

/// The offer to size a mounting panel without a macro by its part (GED-074).
fn panel_dimensions_window(state: &mut AppState, ctx: &egui::Context) {
    if state.panel_layout_nav.panel_dimensions.is_none() {
        return;
    }
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Mounting panel"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(i.tr(
                "The mounting panel has no macro for the panel layout. Use the dimensions of the part?",
            ));
            answer = yes_no(ui, &i);
        });
    if let Some(yes) = answer {
        let waiting = state.panel_layout_nav.panel_dimensions.take();
        if let Some((queue, rail)) = waiting.filter(|_| yes) {
            state.hang_parts(queue, rail);
        }
    }
}

/// The questions the navigator asks before it goes on, and the New device fields.
fn questions(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    // GED-076: the whole-strip question.
    if let Some((dt, ids, rail)) = state.panel_layout_nav.ask_strip.clone() {
        ui.label(
            i.tr("Nothing of terminal strip {0} is placed. Place the whole strip?")
                .replace("{0}", &dt),
        );
        if let Some(a) = yes_no(ui, i)
            && let Err(e) = state.place_rows(&ids, rail, Some(a))
        {
            state.status = e;
        }
    }
    // GED-073: the warning before placements are deleted.
    if let Some(ids) = state.panel_layout_nav.confirm_delete.clone() {
        ui.label(
            i.tr("Delete {0} placements? The devices keep their parts.")
                .replace("{0}", &ids.len().to_string()),
        );
        if let Some(yes) = yes_no(ui, i) {
            state.panel_layout_nav.confirm_delete = None;
            if yes && let Err(e) = state.delete_part_placements(&ids) {
                state.status = e;
            }
        }
    }
    if let Some(mut d) = state.panel_layout_nav.new_device.clone() {
        let mut place = false;
        let mut cancel = false;
        egui::Grid::new("panel_layout_new_device")
            .num_columns(2)
            .show(ui, |ui| {
                for (label, text) in [
                    ("Part number", &mut d.number),
                    ("Variant", &mut d.variant),
                    ("Device tag", &mut d.tag),
                ] {
                    let l = ui.label(i.tr(label));
                    ui.text_edit_singleline(text).labelled_by(l.id);
                    ui.end_row();
                }
            });
        ui.horizontal(|ui| {
            place = ui.button(i.tr("Place")).clicked();
            cancel = ui.button(i.tr("Cancel")).clicked();
        });
        state.panel_layout_nav.new_device = (!cancel).then(|| d.clone());
        if place && let Err(e) = state.place_new_device(&d) {
            state.status = e;
        }
    }
    // GED-084: each part with changed dimensions, asked in turn.
    if let Some(u) = state.panel_layout_nav.dimension_updates.first().cloned() {
        ui.label(
            i.tr("Part {0}: the master data give {1} × {2} mm instead of {3} × {4} mm. Accept?")
                .replace("{0}", &u.number)
                .replace("{1}", &format!("{}", u.new.width))
                .replace("{2}", &format!("{}", u.new.height))
                .replace("{3}", &format!("{:.1}", u.old.width))
                .replace("{4}", &format!("{:.1}", u.old.height)),
        );
        ui.horizontal(|ui| {
            let mut answer = None;
            if ui.button(i.tr("Accept")).clicked() {
                answer = Some(true);
            }
            if ui.button(i.tr("Reject")).clicked() {
                answer = Some(false);
            }
            if let Some(a) = answer
                && let Err(e) = state.answer_dimension_update(a)
            {
                state.status = e;
            }
        });
    }
}

/// Selects row `id` as `keys` ask: alone, added or taken away with Ctrl, up to it with Shift
/// in the order `order` of the rows.
fn select(nav: &mut PanelLayoutNav, id: ObjectId, keys: egui::Modifiers, order: &[ObjectId]) {
    let at = |x: ObjectId| order.iter().position(|o| *o == x);
    let from = nav.anchor.filter(|_| keys.shift).and_then(at);
    if let (Some(a), Some(b)) = (from, at(id)) {
        nav.selected = order[a.min(b)..=a.max(b)].to_vec();
        return;
    }
    nav.anchor = Some(id);
    if keys.command {
        match nav.selected.iter().position(|x| *x == id) {
            Some(k) => {
                nav.selected.remove(k);
            }
            None => nav.selected.push(id),
        }
    } else {
        nav.selected = vec![id];
    }
}

/// A click on a row, with the keys held.
type Click = Option<(ObjectId, egui::Modifiers)>;

/// One row, part or placement: selecting, going to it, its menu.
fn row(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    id: ObjectId,
    label: String,
    click: &mut Click,
    ask: &mut Option<Do>,
) {
    let selected = &state.panel_layout_nav.selected;
    let resp = ui.selectable_label(selected.contains(&id), label);
    if resp.clicked() {
        *click = Some((id, ui.input(|inp| inp.modifiers)));
    }
    if resp.double_clicked() {
        *ask = Some(Do::GoTo(vec![id]));
    }
    resp.context_menu(|ui| {
        let these = if selected.contains(&id) {
            selected.clone()
        } else {
            vec![id]
        };
        menu(ui, i, state, &these, ask);
    });
}

/// The label of a tree node: its check mark, its name, and what is special about it.
fn node_label(state: &AppState, i: &I18n, n: &Node) -> String {
    let doc = state.session().map(|s| &s.doc);
    let name = match &n.level {
        Level::AllParts => i.tr("All parts").to_string(),
        Level::Panel(id) => doc
            .and_then(|d| Some((d, d.get(*id)?)))
            .map(|(d, o)| seized_core::device_tag::shown(d, o, &state.completion()))
            .filter(|dt| !dt.is_empty())
            .unwrap_or_else(|| i.tr("Mounting panel").to_string()),
        Level::Incorrect => i.tr("Incorrectly placed").to_string(),
        Level::Rail(k) => format!("{} {k}", i.tr("Mounting rail")),
        Level::Structure(s) | Level::Macro(s) => s.clone(),
        Level::WithoutStructure => i.tr("Without structure identifier").to_string(),
        Level::Device { name, new: false } => name.clone(),
        Level::Device { name, new: true } => {
            format!("{name} ({})", i.tr("not in the schematic"))
        }
        Level::WithoutDt => i.tr("Without DT").to_string(),
        Level::Part(_) | Level::Placement(_) if n.part.is_empty() => {
            i.tr("Without part").to_string()
        }
        Level::Part(_) | Level::Placement(_) => n.part.clone(),
    };
    // GED-073: the check mark at a part means placed, at a device all its parts placed.
    let marks = matches!(
        n.level,
        Level::Device { .. } | Level::WithoutDt | Level::Part(_) | Level::Placement(_)
    );
    if marks && n.placed {
        format!("✔ {name}")
    } else {
        name
    }
}

fn nodes_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    nodes: &[Node],
    path: &str,
    click: &mut Click,
    ask: &mut Option<Do>,
) {
    for n in nodes {
        let label = node_label(state, i, n);
        if let Level::Part(id) | Level::Placement(id) = n.level {
            row(ui, i, state, id, label, click, ask);
            continue;
        }
        let path = format!("{path}/{:?}", n.level);
        let header = egui::CollapsingHeader::new(label)
            .id_salt(("panel_layout", &path))
            .default_open(matches!(
                n.level,
                Level::AllParts | Level::Structure(_) | Level::WithoutStructure | Level::Rail(_)
            ))
            .show(ui, |ui| {
                nodes_ui(ui, i, state, &n.children, &path, click, ask)
            })
            .header_response;
        header.context_menu(|ui| {
            // GED-083: a panel's legend items are edited from its node.
            if let Level::Panel(id) = n.level {
                let edit = egui::Button::new(i.tr("Edit legend item…"));
                if ui.add_enabled(state.can_edit(), edit).clicked() {
                    *ask = Some(Do::EditLegend(id));
                    ui.close();
                }
            }
            menu(ui, i, state, &panel_tree::ids(&n.children), ask);
        });
    }
}

/// The marked part as it would look on a panel (GED-073): its macro, else a rectangle of its
/// dimensions.
fn preview_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n) {
    let Some(p) = &state.panel_layout_nav.preview else {
        ui.weak(i.tr("Select a part to preview it."));
        return;
    };
    let size = state
        .master_part(&p.number, &p.variant)
        .and_then(pl::Footprint::of_part);
    match size {
        Some(f) => ui.label(format!("{}  {} × {} mm", p.number, f.width, f.height)),
        None => ui.label(format!("{}  {}", p.number, i.tr("without dimensions"))),
    };
    let outline = size.map(|f| Variant {
        shapes: vec![pl::Body::new(f, Point::ORIGIN, 0.0, Point::ORIGIN).shape()],
        ..Variant::default()
    });
    if let Some(v) = p.graphic.as_ref().or(outline.as_ref()) {
        let side = ui.available_width().min(160.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        crate::symbol_select_ui::paint_variant(ui, &painter, rect, v);
    }
}

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.project.is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    crate::filter_ui::nav_selector(state, ui, NavList::PanelLayout);
    ui.horizontal(|ui| {
        let nav = &mut state.panel_layout_nav;
        nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut nav.find).labelled_by(l.id);
    });
    if !state.panel_layout_nav.mode.list {
        ui.horizontal(|ui| {
            let by_macro = &mut state.panel_layout_nav.by_macro;
            ui.selectable_value(by_macro, false, i.tr("Identifier-based"));
            ui.selectable_value(by_macro, true, i.tr("Macro-based"));
        });
    }
    questions(state, ui, &i);
    ui.separator();
    state.update_panel_preview();
    egui::Panel::bottom("panel_layout_preview")
        .resizable(true)
        .show(ui, |ui| {
            egui::CollapsingHeader::new(i.tr("Part preview"))
                .show(ui, |ui| preview_ui(state, ui, &i));
        });
    let (mut ask, mut click): (Option<Do>, Click) = (None, None);
    let rows = state.panel_layout_rows();
    let order = if state.panel_layout_nav.mode.list {
        list_ui(state, ui, &i, &rows, &mut click, &mut ask)
    } else {
        let tree = state.panel_layout_tree(&rows);
        egui::ScrollArea::both().show(ui, |ui| {
            nodes_ui(ui, &i, state, &tree, "", &mut click, &mut ask);
        });
        panel_tree::ids(&tree)
    };
    if let Some((id, keys)) = click {
        select(&mut state.panel_layout_nav, id, keys, &order);
    }
    if let Some(a) = ask {
        run(state, a, order);
    }
}

/// The list view (GED-073); returns the rows in the order shown.
fn list_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &[PartRow],
    click: &mut Click,
    ask: &mut Option<Do>,
) -> Vec<ObjectId> {
    let by_id: std::collections::HashMap<ObjectId, &PartRow> =
        rows.iter().map(|r| (r.reference, r)).collect();
    let ids: Vec<ObjectId> = rows.iter().map(|r| r.reference).collect();
    let mode = state.panel_layout_nav.mode.clone();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return ids;
    };
    let out = LIST.show_about(
        state,
        ui,
        i,
        &mode,
        &ids,
        |id| {
            let r = by_id[&id];
            let mut v = vec![r.reference, r.function];
            v.extend(&r.placements);
            v
        },
        |id, c| cell(doc, i, by_id[&id], c),
        |ui, id, text| {
            let placed = by_id[&id].unplaced() == 0;
            let label = if placed { format!("✔ {text}") } else { text };
            row(ui, i, state, id, label, click, ask);
        },
    );
    let shown = out.shown.clone();
    out.apply(state, &LIST, |s| &mut s.panel_layout_nav.mode);
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::page::PageType;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape};

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x0, y0),
            width: x1 - x0,
            height: y1 - y0,
            angle: 0.0,
        }
    }

    #[test]
    fn placing_from_the_navigator_lowers_the_unplaced_quantity() {
        // GED-073 acceptance: placing a part shows the check mark and lowers the unplaced
        // quantity; GED-077: New device places a part without a schematic, a contactor as
        // a "normal item".
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (id, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, Value::Dec(45.0)),
            (seized_core::part_data::HEIGHT_KEY, Value::Dec(80.0)),
        ] {
            db.session.commit("d", vec![Change::set(id, k, v)]).unwrap();
        }
        // A device -K1 of the schematic with two of the part.
        let sch = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                sch,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let k = s.device_main(k);
        s.bom_add_part(&[k], "K", "").unwrap();
        let doc = &s.session().unwrap().doc;
        let mut rows = seized_core::part_reference::rows(doc, k);
        rows[0].count = 2;
        let ch = seized_core::part_reference::set_rows(doc, k, &rows).unwrap();
        s.commit_on_page(sch, "q".into(), ch).unwrap();
        let page = s
            .create_page("2", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        s.dialog = None;
        let row = |s: &AppState| {
            s.panel_layout_rows()
                .into_iter()
                .find(|r| r.function == k)
                .unwrap()
        };
        let before = row(&s);
        assert_eq!(before.unplaced(), before.quantity);
        let key = before.reference;
        s.place_rows(std::slice::from_ref(&key), false, None)
            .unwrap();
        assert!(
            matches!(&s.tools.active, crate::tools::Tool::PlacePart { queue, .. } if queue.len() as i64 == before.quantity)
        );
        s.pick_with(page, Point::new(10.0, 100.0), 1.0, false)
            .unwrap();
        assert_eq!(row(&s).unplaced(), before.unplaced() - 1);
        s.pick_with(page, Point::new(100.0, 100.0), 1.0, false)
            .unwrap();
        assert_eq!(row(&s).unplaced(), 0, "the check mark");
        assert_eq!(s.tools.active, crate::tools::Tool::Idle);
        // PDAT-026: the bill of materials refuses to delete a placed part.
        let reference = seized_core::part_reference::references(&s.session().unwrap().doc, k)[0].id;
        let e = s.bom_delete(&[reference]).unwrap_err();
        assert!(e.contains("placed"), "{e}");
        // New device: a contactor without a schematic.
        s.place_new_device(&NewDevice {
            number: "K".into(),
            variant: String::new(),
            tag: "-K9".into(),
        })
        .unwrap();
        s.pick_with(page, Point::new(200.0, 100.0), 1.0, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let new = doc
            .children(page)
            .filter(|o| pl::is_placement(o))
            .find(|o| seized_core::device_tag::shown(doc, o, &s.completion()).ends_with("K9"))
            .unwrap();
        assert_eq!(
            seized_core::function::Function(new).definition_key(),
            pl::PLACEMENT,
            "normal item"
        );
        // Delete keeps the device and its parts.
        let id = new.id;
        s.delete_part_placements(&[id]).unwrap();
        assert!(s.session().unwrap().doc.get(id).is_none());
        assert_eq!(row(&s).unplaced(), 0);
    }

    #[test]
    fn a_strip_is_placed_whole_on_request() {
        // GED-076 acceptance: nothing of strip -X1 placed, the navigator asks; yes places
        // one strip as wide as its terminals together, and every terminal counts placed.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let lib = seized_core::function_definitions::library();
        let def = lib
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Terminal
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, "T1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (_, c) = seized_core::function_template::add(&db.session.doc, p, &def).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, 5.2),
            (seized_core::part_data::HEIGHT_KEY, 42.5),
        ] {
            db.session
                .commit("d", vec![Change::set(p, k, Value::Dec(v))])
                .unwrap();
        }
        let mut d = crate::terminal_devices_ui::NewTerminals::for_strip("-X1".into(), false);
        d.pattern = "1-3".into();
        d.number = "T1".into();
        s.generate_terminal_devices(&d).unwrap();
        let page = s
            .create_page("2", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        s.dialog = None;
        let rows = s.panel_layout_rows();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.unplaced() == 1));
        let key = rows[0].reference;
        s.place_rows(std::slice::from_ref(&key), false, None)
            .unwrap();
        let (dt, _, _) = s.panel_layout_nav.ask_strip.clone().expect("the question");
        assert!(dt.ends_with("X1"));
        s.place_rows(&[key], false, Some(true)).unwrap();
        assert!(s.panel_layout_nav.ask_strip.is_none());
        s.pick_with(page, Point::new(10.0, 100.0), 1.0, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let strip = doc.children(page).find(|o| pl::is_placement(o)).unwrap();
        let w = seized_core::graphics::shape_of(strip)
            .unwrap()
            .bounds()
            .width();
        assert!((w - 15.6).abs() < 1e-9, "{w}");
        assert!(s.panel_layout_rows().iter().all(|r| r.unplaced() == 0));
    }
}
