//! Interruption points in the editor (T4.6, ADR-0045; spec CON-016…021, EDT-008, EDT-016):
//! inserting them with each click until cancelled (Ctrl and mouse movement turn them), their
//! properties dialog with the place-existing list of names, the interruption points
//! navigator and the sort dialog.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;
use eframe::egui;
use seized_core::command::Change;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::interruption as ip;
use seized_core::object::{Object, ObjectId};
use seized_core::symbol::{Direction, VariantName};
use seized_core::value::{MlText, Value};
use seized_geom::Point;

/// The properties dialog's tabs (CON-017, CON-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Point,
    Display,
    SymbolData,
}

/// The properties of an interruption point as edited (CON-017).
#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    /// Properties (global) (CON-020, EDT-059): its representations on pages of other types
    /// take the description where they have one.
    pub global: bool,
    pub id: ObjectId,
    pub tab: Tab,
    /// The displayed DT as typed; the full DT follows from it and the point's surroundings.
    pub displayed: String,
    pub sort_code: i64,
    pub description: String,
    pub star_source: bool,
    pub all_references: bool,
    pub variant: VariantName,
    pub display: Option<crate::arrangement_ui::Display>,
    /// The place-existing chooser is open (CON-019), as a tree (else a list).
    pub existing: bool,
    pub existing_tree: bool,
    /// The Full DT dialog, while open (CON-017).
    pub full_dt: Option<crate::component_ui::FullDt>,
    /// Further points edited with it (CON-017: several at once): they take the fields
    /// changed in the dialog.
    pub others: Vec<ObjectId>,
    /// The fields as opened, to tell which ones were changed.
    pub initial: Fields,
    pub error: Option<String>,
}

/// The fields of the Interruption point tab that several points can share.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fields {
    pub displayed: String,
    pub sort_code: i64,
    pub description: String,
    pub star_source: bool,
    pub all_references: bool,
}

impl PointDialog {
    fn fields(&self) -> Fields {
        Fields {
            displayed: self.displayed.clone(),
            sort_code: self.sort_code,
            description: self.description.clone(),
            star_source: self.star_source,
            all_references: self.all_references,
        }
    }

    /// Gives `other` the fields changed in this dialog since it opened.
    fn carry_to(&self, other: &mut PointDialog) {
        let (now, then) = (self.fields(), &self.initial);
        if now.displayed != then.displayed {
            other.displayed = now.displayed;
        }
        if now.sort_code != then.sort_code {
            other.sort_code = now.sort_code;
        }
        if now.description != then.description {
            other.description = now.description;
        }
        if now.star_source != then.star_source {
            other.star_source = now.star_source;
        }
        if now.all_references != then.all_references {
            other.all_references = now.all_references;
        }
        other.global = self.global;
    }
}

/// The sort dialog of one name (CON-021): the points in their order.
#[derive(Debug, Clone, PartialEq)]
pub struct SortDialog {
    pub order: Vec<ObjectId>,
    pub graphically: bool,
}

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InterruptionNav {
    pub find: String,
    pub selected: Vec<ObjectId>,
    /// Tree or list (CON-020), with the list's preselection and sorting.
    pub mode: crate::nav_commands::ListMode,
}

fn description_of(o: &Object, lang: &seized_core::value::Lang) -> String {
    match o.get(ip::DESCRIPTION_KEY) {
        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

impl AppState {
    /// Starts inserting interruption points (CON-017) in the variant used last.
    pub fn start_interruption_points(&mut self) {
        let variant = self.last_interruption_variant.unwrap_or(VariantName::A);
        self.start_tool(Tool::PlaceInterruptionPoint {
            number: seized_core::connection_symbol::INTERRUPTION_POINT,
            variant,
            ctrl_travel: 0.0,
            name: Vec::new(),
        });
    }

    /// Place in the navigator (CON-020): points with the name of point `id`, one per click.
    pub fn place_named_interruption_points(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let name = ip::name(
            doc.get(id)
                .ok_or("the interruption point no longer exists")?,
        );
        if self.open_pages().is_empty() {
            return Err(self.i18n.tr("Open a page to place on").to_string());
        }
        let variant = self.last_interruption_variant.unwrap_or(VariantName::A);
        self.start_tool(Tool::PlaceInterruptionPoint {
            number: seized_core::connection_symbol::INTERRUPTION_POINT,
            variant,
            ctrl_travel: 0.0,
            name,
        });
        Ok(())
    }

    /// A pick of the insert command: an unnamed point at the click, whose properties open
    /// at once (CON-017).
    pub(crate) fn place_interruption_point(
        &mut self,
        page: ObjectId,
        at: Point,
        placement: &ip::Placement,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let named = !placement.name.is_empty();
        let (id, changes) = ip::place(doc, page, at, placement)?;
        let label = self.i18n.tr("Insert interruption point").to_string();
        self.commit_on_page(page, label, changes)?;
        self.last_interruption_variant = Some(placement.variant);
        // An unnamed point gets its name in the properties at once (CON-017).
        if !named {
            self.open_interruption_point(id);
        }
        Ok(())
    }

    /// The connection point of the interruption point being placed, relative to the cursor:
    /// for the autoconnect preview and quick snap.
    pub fn interruption_point_points(&self) -> Option<Vec<(Point, Direction)>> {
        let Tool::PlaceInterruptionPoint {
            number, variant, ..
        } = &self.tools.active
        else {
            return None;
        };
        let lib = seized_core::connection_symbol::library();
        let v = lib.symbols.get(number)?.variants.get(variant)?;
        Some(v.points.iter().map(|p| (p.at, p.direction)).collect())
    }

    /// Ctrl and mouse movement while placing turn the point (CON-017).
    pub fn turn_interruption_point(&mut self, ctrl_move: f32) {
        const STEP: f32 = 40.0;
        if let Tool::PlaceInterruptionPoint {
            variant,
            ctrl_travel,
            ..
        } = &mut self.tools.active
        {
            *ctrl_travel += ctrl_move;
            if *ctrl_travel >= STEP {
                *ctrl_travel = 0.0;
                *variant = seized_core::component::turned(*variant);
            }
        }
    }

    /// Opens the properties of interruption point `id` (CON-017).
    pub fn open_interruption_point(&mut self, id: ObjectId) {
        self.open_interruption_points(&[id]);
    }

    /// The properties of several interruption points at once (CON-017): the first one's
    /// values; the fields changed go to all.
    pub fn open_interruption_points(&mut self, ids: &[ObjectId]) {
        let Some((first, others)) = ids.split_first() else {
            return;
        };
        let Some(mut d) = self.interruption_dialog(*first) else {
            return;
        };
        d.others = others
            .iter()
            .filter(|id| {
                self.session()
                    .is_some_and(|s| s.doc.get(**id).is_some_and(ip::is))
            })
            .copied()
            .collect();
        self.dialog = Some(Dialog::InterruptionPoint(Box::new(d)));
    }

    /// The dialog's values for point `id`.
    fn interruption_dialog(&self, id: ObjectId) -> Option<PointDialog> {
        let s = self.session()?;
        let o = s.doc.get(id).filter(|o| ip::is(o))?;
        let displayed = seized_core::device_tag::shown(&s.doc, o, &self.completion());
        let mut d = PointDialog {
            id,
            tab: Tab::Point,
            displayed,
            sort_code: ip::sort_code(o),
            description: description_of(o, &self.lang),
            star_source: ip::is_star_source(o),
            all_references: matches!(o.get(ip::ALL_KEY), Some(Value::Bool(true))),
            variant: seized_core::component::SymbolRef::of(o).map_or(VariantName::A, |r| r.variant),
            display: self.component_display(o),
            existing: false,
            existing_tree: false,
            full_dt: None,
            others: Vec::new(),
            initial: Fields::default(),
            global: false,
            error: None,
        };
        d.initial = d.fields();
        Some(d)
    }

    /// Properties (global) of interruption point `id` (CON-020, EDT-059).
    pub fn open_interruption_point_global(&mut self, id: ObjectId) {
        self.open_interruption_point(id);
        if let Some(Dialog::InterruptionPoint(d)) = &mut self.dialog {
            d.global = true;
        }
    }

    /// OK in the properties (CON-017): the name from the displayed DT in the point's
    /// surroundings, the sort code, description, star flag and variant, one step.
    fn apply_interruption_point(&mut self, d: &PointDialog) -> Result<(), String> {
        let (page, mut changes) = self.point_changes(d)?;
        for id in &d.others {
            let Some(mut other) = self.interruption_dialog(*id) else {
                continue;
            };
            d.carry_to(&mut other);
            changes.extend(self.point_changes(&other)?.1);
        }
        let label = self.i18n.tr("Interruption point").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The changes the dialog makes to its point, and the page it lies on.
    fn point_changes(&self, d: &PointDialog) -> Result<(ObjectId, Vec<Change>), String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the interruption point is gone")?;
        let page = o.parent.ok_or("the interruption point is not placed")?;
        let c = self.completion();
        let blocks = if d.displayed.trim().is_empty() {
            DEVICE_BLOCKS.iter().map(|b| (*b, String::new())).collect()
        } else {
            seized_core::device_tag::from_displayed(
                &d.displayed,
                &seized_core::boxes::context(&s.doc, o, &c),
                &c.syntax,
                &c.dt,
            )
            .map_err(|e| e.to_string())?
        };
        let mut description = match o.get(ip::DESCRIPTION_KEY) {
            Some(Value::MlText(m)) => m.clone(),
            _ => MlText::new(),
        };
        description.set(self.lang.clone(), d.description.trim());
        let mut set: Vec<(&str, Option<Value>)> = blocks
            .iter()
            .map(|(b, v)| (b.key(), (!v.is_empty()).then(|| Value::Text(v.clone()))))
            .collect();
        set.extend([
            (ip::SORT_KEY, Some(Value::Int(d.sort_code))),
            (
                ip::DESCRIPTION_KEY,
                (!description.is_empty()).then_some(Value::MlText(description)),
            ),
            (ip::STAR_KEY, d.star_source.then_some(Value::Bool(true))),
            (ip::ALL_KEY, d.all_references.then_some(Value::Bool(true))),
            (
                seized_core::component::VARIANT_KEY,
                Some(Value::Text(d.variant.label().into())),
            ),
        ]);
        let mut changes: Vec<Change> = set
            .into_iter()
            .filter(|(k, v)| o.get(k) != v.as_ref())
            .map(|(k, v)| Change::SetProp {
                id: d.id,
                key: k.into(),
                slot: 0,
                value: v,
            })
            .collect();
        if let Some(disp) = &d.display {
            changes.extend(disp.changes(o));
        }
        // CON-020, EDT-060: in global mode the points of its name on pages of other types
        // (its representations) take the description where they have one.
        if d.global
            && let Some(Change::SetProp { value, .. }) = changes
                .iter()
                .find(|c| matches!(c, Change::SetProp { key, .. } if key == ip::DESCRIPTION_KEY))
                .cloned()
        {
            let page_type = |x: &seized_core::object::Object| {
                x.parent
                    .and_then(|p| s.doc.get(p))
                    .map(|p| seized_core::page::PageRef(p).page_type())
            };
            for r in ip::group(&s.doc, o) {
                if r.id != o.id
                    && page_type(r) != page_type(o)
                    && r.get(ip::DESCRIPTION_KEY).is_some()
                {
                    changes.push(Change::SetProp {
                        id: r.id,
                        key: ip::DESCRIPTION_KEY.into(),
                        slot: 0,
                        value: value.clone(),
                    });
                }
            }
        }
        // New identifiers join the identifier management, as for functions (PDAT-005).
        let values: Vec<(Block, &str)> = blocks
            .iter()
            .filter(|(b, v)| *b != Block::Device && !v.is_empty())
            .map(|(b, v)| (*b, v.as_str()))
            .collect();
        let p = self.project.as_ref().ok_or("no project is open")?;
        changes.extend(seized_core::identifier_db::register(
            &p.session.doc,
            p.root,
            &values,
            self.page_structure.placement,
        ));
        Ok((page, changes))
    }

    /// The sort dialog of the points named like `id` (CON-021).
    pub fn open_sort_interruption_points(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.doc.get(id) else { return };
        let order = ip::group(&s.doc, o).iter().map(|o| o.id).collect();
        self.dialog = Some(Dialog::SortInterruptionPoints(SortDialog {
            order,
            graphically: false,
        }));
    }

    fn apply_sort(&mut self, d: &SortDialog) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let changes = ip::set_order(&s.doc, &d.order, d.graphically);
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Sort interruption points").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Deletes interruption points (CON-020: after a confirmation), one step.
    pub fn delete_interruption_points(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let changes: Vec<Change> = ids.iter().map(|id| Change::Remove(*id)).collect();
        let label = self.i18n.tr("Delete interruption points").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.interruption_nav
            .selected
            .retain(|id| !ids.contains(id));
        Ok(())
    }

    /// Where interruption point `id` lies and what it refers to, for lists.
    /// The Full DT dialog's values for point `id` with displayed DT `displayed` (CON-017).
    fn full_dt_of_point(
        &self,
        id: ObjectId,
        displayed: &str,
    ) -> Option<crate::component_ui::FullDt> {
        let s = self.session()?;
        let o = s.doc.get(id)?;
        let c = self.completion();
        let ctx = seized_core::boxes::context(&s.doc, o, &c);
        let blocks = if displayed.trim().is_empty() {
            DEVICE_BLOCKS.iter().map(|b| (*b, String::new())).collect()
        } else {
            seized_core::device_tag::from_displayed(displayed, &ctx, &c.syntax, &c.dt).ok()?
        };
        Some(crate::component_ui::FullDt::new(&blocks, &c.syntax))
    }

    /// How `blocks` show as the displayed DT of point `id`, in its surroundings.
    fn displayed_of_point(&self, id: ObjectId, blocks: &[(Block, String)]) -> Option<String> {
        let s = self.session()?;
        let o = s.doc.get(id)?;
        let c = self.completion();
        let ctx = seized_core::boxes::context(&s.doc, o, &c);
        Some(seized_core::device_tag::displayed(
            blocks, &ctx, &c.syntax, &c.dt,
        ))
    }

    /// The displayed DT of the next name no interruption point has, by the smart connect
    /// settings of the page's trade (CON-038).
    fn next_free_point_dt(&self, id: ObjectId) -> Option<String> {
        use seized_core::smart_connect as sc;
        let doc = &self.session()?.doc;
        let trade = sc::trade_of(doc, doc.get(id)?.parent?);
        let name = sc::Naming::of(&self.settings, trade)
            .next_free(doc, 1)
            .pop()?;
        self.displayed_of_point(id, &[(Block::Device, name)])
    }

    fn interruption_row(&self, o: &Object) -> (String, String, bool) {
        let s = self.session().expect("a project is open");
        let x = ip::XrefSettings::from_settings(&self.settings);
        let place = ip::location(&s.doc, o, &self.page_structure, &x);
        let refs = ip::cross_reference(&s.doc, o, &self.page_structure, &x);
        (place, refs, ip::is_source(&s.doc, o))
    }
}

/// The properties dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) -> bool {
    // CON-017: the Full DT dialog over the displayed DT.
    if let Some(mut f) = d.full_dt.take() {
        let syntax = state.page_structure.syntax.clone();
        let known = state.known_identifiers();
        match crate::component_ui::full_dt_window(ui.ctx(), i, &mut f, &syntax, &known) {
            None => d.full_dt = Some(f),
            Some(false) => {}
            Some(true) => {
                if let Some(text) = state.displayed_of_point(d.id, &f.dt(&syntax)) {
                    d.displayed = text;
                }
            }
        }
    }
    if !d.others.is_empty() {
        ui.label(format!(
            "{} {} ({})",
            d.others.len() + 1,
            i.tr("interruption points"),
            i.tr("the fields changed go to all")
        ));
    }
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Point, "Interruption point"),
            (Tab::Display, "Display"),
            (Tab::SymbolData, "Symbol data"),
        ] {
            ui.selectable_value(&mut d.tab, tab, i.tr(name));
        }
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Point => {
            egui::Grid::new("interruption_point")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Displayed DT"));
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut d.displayed).labelled_by(l.id);
                        if ui
                            .button("…")
                            .on_hover_text(i.tr("Edit the full device tag"))
                            .clicked()
                        {
                            d.full_dt = state.full_dt_of_point(d.id, &d.displayed);
                        }
                        // CON-038: the next free name of smart connect's counter.
                        if ui.button(i.tr("Find new DT")).clicked()
                            && let Some(text) = state.next_free_point_dt(d.id)
                        {
                            d.displayed = text;
                        }
                        if ui.button(i.tr("Existing…")).clicked() {
                            d.existing = !d.existing;
                        }
                    });
                    ui.end_row();
                    let l = ui.label(i.tr("Sort code"));
                    ui.add(egui::DragValue::new(&mut d.sort_code).range(0..=99_999))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("Description"));
                    ui.text_edit_singleline(&mut d.description)
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.star_source, i.tr("Star source"));
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.all_references, i.tr("Display all cross-references"));
                    ui.end_row();
                    crate::component_ui::external_reference_row(state, ui, i, d.id);
                });
            // CON-019: the names in use; a choice takes the name (and the first point's
            // description); a single point chosen in the tree gives its editable data.
            if d.existing {
                ui.separator();
                existing_ui(state, ui, i, d);
            }
        }
        Tab::Display => {
            let lang = state.lang.clone();
            if let Some(disp) = d.display.as_mut()
                && let Some(crate::arrangement_ui::Request::Save(name, default)) =
                    crate::arrangement_ui::tab_ui(
                        ui,
                        i,
                        &lang,
                        &state.translation_languages(),
                        disp,
                        1,
                    )
                && let Err(e) = state.save_named_arrangement(disp, &name, default)
            {
                d.error = Some(e);
            }
        }
        Tab::SymbolData => {
            ui.label(i.tr("Variant"));
            for (v, name) in [
                (VariantName::A, "A: the line comes from above"),
                (VariantName::B, "B: the line comes from the left"),
                (VariantName::C, "C: the line comes from below"),
                (VariantName::D, "D: the line comes from the right"),
            ] {
                ui.radio_value(&mut d.variant, v, i.tr(name));
            }
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_interruption_point(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The place-existing chooser (CON-019): as a list, the names with their structure blocks,
/// DT and the source's description; as a tree, the first structure block, then the names
/// with their points as source or target.
fn existing_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let syntax = &state.page_structure.syntax;
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.existing_tree, false, i.tr("List"));
        ui.selectable_value(&mut d.existing_tree, true, i.tr("Tree"));
    });
    let names = ip::names(doc, syntax);
    let mut chosen: Option<(ObjectId, bool)> = None;
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .show(ui, |ui| {
            if names.is_empty() {
                ui.weak(i.tr("No interruption points yet"));
                return;
            }
            let structure = |o: &Object| {
                ip::name(o)
                    .into_iter()
                    .filter(|(b, v)| *b != Block::Device && !v.is_empty())
                    .map(|(b, v)| format!("{}{v}", syntax.sign(b)))
                    .collect::<String>()
            };
            let device = |o: &Object| {
                ip::name(o)
                    .into_iter()
                    .find(|(b, _)| *b == Block::Device)
                    .map(|(_, v)| v)
                    .unwrap_or_default()
            };
            if !d.existing_tree {
                egui::Grid::new("existing_points")
                    .striped(true)
                    .show(ui, |ui| {
                        for h in ["Structure", "DT", "Description"] {
                            ui.strong(i.tr(h));
                        }
                        ui.end_row();
                        for (name, first) in &names {
                            let Some(o) = doc.get(*first) else { continue };
                            ui.label(structure(o));
                            if ui.selectable_label(false, name).clicked() {
                                chosen = Some((*first, false));
                            }
                            ui.label(description_of(o, &state.lang));
                            ui.end_row();
                        }
                    });
                return;
            }
            let mut by_block: std::collections::BTreeMap<String, Vec<(String, ObjectId)>> =
                Default::default();
            for (name, first) in &names {
                if let Some(o) = doc.get(*first) {
                    by_block
                        .entry(structure(o))
                        .or_default()
                        .push((name.clone(), *first));
                }
            }
            for (block, names) in &by_block {
                let title = if block.is_empty() {
                    i.tr("Without structure").to_string()
                } else {
                    block.clone()
                };
                egui::CollapsingHeader::new(title)
                    .id_salt(("existing_block", block))
                    .default_open(true)
                    .show(ui, |ui| {
                        for (name, first) in names {
                            let Some(o) = doc.get(*first) else { continue };
                            let r = egui::CollapsingHeader::new(device(o))
                                .id_salt(("existing_name", name))
                                .show(ui, |ui| {
                                    for p in ip::group(doc, o) {
                                        let (place, _, source) = state.interruption_row(p);
                                        let role = if source {
                                            i.tr("Source")
                                        } else {
                                            i.tr("Target")
                                        };
                                        if ui
                                            .selectable_label(false, format!("{place} ({role})"))
                                            .clicked()
                                        {
                                            chosen = Some((p.id, true));
                                        }
                                    }
                                });
                            r.header_response.on_hover_text(name);
                        }
                    });
            }
        });
    // A name takes the name and the source's description; a single point all its editable
    // properties but the display, the sort code and the star source flag.
    if let Some((id, single)) = chosen
        && let Some(o) = doc.get(id)
    {
        d.displayed = format!(
            "{}{}",
            seized_core::device_tag::COMPLETE,
            ip::name_text(o, syntax)
        );
        let text = description_of(o, &state.lang);
        if single || !text.is_empty() {
            d.description = text;
        }
        if single {
            d.all_references = matches!(o.get(ip::ALL_KEY), Some(Value::Bool(true)));
        }
        d.existing = false;
    }
}

/// The sort dialog (CON-021); true when it closes.
pub fn sort_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SortDialog) -> bool {
    let rows: Vec<(ObjectId, String, String)> = d
        .order
        .iter()
        .filter_map(|id| {
            let s = state.session()?;
            let o = s.doc.get(*id)?;
            let (place, _, _) = state.interruption_row(o);
            Some((*id, place, ip::sort_code(o).to_string()))
        })
        .collect();
    let mut swap = None;
    egui::Grid::new("sort_interruption_points")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            ui.strong(i.tr("Position in schematic"));
            ui.strong(i.tr("Type"));
            ui.strong(i.tr("Sort code"));
            ui.label("");
            ui.end_row();
            let n = rows.len();
            for (k, (_, place, code)) in rows.iter().enumerate() {
                ui.label(place);
                // The preview: chain pairs as the order stands (a star source is shown in
                // the navigator).
                ui.label(if k % 2 == 0 && k + 1 < n {
                    i.tr("Source")
                } else if k % 2 == 1 {
                    i.tr("Target")
                } else {
                    i.tr("Open")
                });
                ui.label(if d.graphically { "100" } else { code.as_str() });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(k > 0, egui::Button::new(i.tr("Up")))
                        .clicked()
                    {
                        swap = Some((k - 1, k));
                    }
                    if ui
                        .add_enabled(k + 1 < n, egui::Button::new(i.tr("Down")))
                        .clicked()
                    {
                        swap = Some((k, k + 1));
                    }
                });
                ui.end_row();
            }
        });
    if let Some((a, b)) = swap {
        d.order.swap(a, b);
        d.graphically = false;
    }
    if ui.button(i.tr("Sort graphically")).clicked() {
        d.graphically = true;
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.apply_sort(d) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// What a click in the navigator asks for.
enum Ask {
    Select(ObjectId, bool),
    /// Place points with this one's name (CON-020).
    Place(ObjectId),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    Properties(ObjectId),
    PropertiesGlobal(ObjectId),
    GoTo(ObjectId),
    Sort(ObjectId),
    Delete(Vec<ObjectId>),
}

/// The interruption points navigator (CON-020): every point under its name, with its
/// position, role and cross-reference; a point without a counterpart is marked.
/// The list view (CON-020): name, place, role, cross-references and description, then the
/// configured columns.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "interruption_nav_list",
    class: ip::CLASS,
    titles: &["Name", "Place", "Role", "Cross-references", "Description"],
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (
        &mut s.interruption_nav.mode,
        &mut s.interruption_nav.selected,
    )
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.interruption_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.interruption_nav.selected != before {
        state.preview_ids = state.interruption_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Interruption points"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.interruption_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Interruptions);
    ui.horizontal(|ui| state.interruption_nav.mode.bar(ui, &i));
    let doc = &state.session().expect("checked above").doc;
    let find = state.interruption_nav.find.to_lowercase();
    let syntax = state.page_structure.syntax.clone();
    let missing = ip::missing_counterparts(doc);
    // Names, each with its points in order.
    let mut groups: Vec<(String, Vec<ObjectId>)> = Vec::new();
    for o in ip::all(doc) {
        let name = ip::name_text(o, &syntax);
        if groups.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let members = if name.is_empty() {
            vec![o.id]
        } else {
            ip::group(doc, o).iter().map(|g| g.id).collect()
        };
        groups.push((name, members));
    }
    // Unnamed points form one group.
    let unnamed: Vec<ObjectId> = ip::all(doc)
        .filter(|o| ip::name_text(o, &syntax).is_empty())
        .map(|o| o.id)
        .collect();
    groups.retain(|(n, _)| !n.is_empty());
    if !unnamed.is_empty() {
        groups.push((String::new(), unnamed));
    }
    groups.retain(|(n, _)| find.is_empty() || n.to_lowercase().contains(&find));
    // A name shows with its points passing the filter, when any does.
    for (_, members) in &mut groups {
        members.retain(|id| {
            doc.get(*id)
                .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Interruptions, o))
        });
    }
    groups.retain(|(_, m)| !m.is_empty());
    groups.sort_by(|a, b| {
        seized_core::page::NaturalKey::new(&a.0).cmp(&seized_core::page::NaturalKey::new(&b.0))
    });
    let selected = state.interruption_nav.selected.clone();
    let mode = state.interruption_nav.mode.clone();
    let mut ask = None;
    // A point's row: select, double-click opens its properties, its menu (CON-020).
    let row = |ui: &mut egui::Ui, id: ObjectId, text: String, ask: &mut Option<Ask>| {
        let these = if selected.contains(&id) {
            selected.clone()
        } else {
            vec![id]
        };
        let r = ui.selectable_label(selected.contains(&id), text.trim());
        if r.clicked() {
            *ask = Some(Ask::Select(id, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() {
            *ask = Some(Ask::Properties(id));
        }
        r.context_menu(|ui| {
            for (label, a) in [
                ("Properties", Ask::Properties(id)),
                ("Properties (global)", Ask::PropertiesGlobal(id)),
                ("Go to (graphic)", Ask::GoTo(id)),
                ("Place", Ask::Place(id)),
                ("Sort…", Ask::Sort(id)),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    *ask = Some(a);
                    ui.close();
                }
            }
            if let Some(c) = crate::nav_commands::menu(
                ui,
                &i,
                &these,
                crate::nav_commands::Rows::Other,
                Some(&mode),
            ) {
                *ask = Some(Ask::Common(c));
            }
            if ui.button(i.tr("Delete")).clicked() {
                *ask = Some(Ask::Delete(these.clone()));
                ui.close();
            }
        });
    };
    // A point as the tree shows it: its place, role and cross-references.
    let point_text = |o: &Object| {
        let (place, refs, source) = state.interruption_row(o);
        if missing.contains(&o.id) {
            return format!("{place} — {}", i.tr("no counterpart"));
        }
        let role = if source {
            i.tr("Source")
        } else {
            i.tr("Target")
        };
        format!("{place} ({role}) {refs}")
    };
    let mut list_out = None;
    if mode.list {
        let ids: Vec<ObjectId> = groups
            .iter()
            .flat_map(|(_, m)| m.iter().copied())
            .filter(|id| mode.shows(*id))
            .collect();
        let own = |id: ObjectId, c: usize| {
            let Some(o) = doc.get(id) else {
                return String::new();
            };
            match c {
                0 => ip::name_text(o, &syntax),
                1 => state.interruption_row(o).0,
                2 if missing.contains(&id) => i.tr("no counterpart").to_string(),
                2 if state.interruption_row(o).2 => i.tr("Source").to_string(),
                2 => i.tr("Target").to_string(),
                3 => state.interruption_row(o).1,
                _ => description_of(o, &state.lang),
            }
        };
        list_out = Some(LIST.show(state, ui, &i, &mode, &ids, own, |ui, id, text| {
            let text = if text.is_empty() {
                i.tr("Without DT").to_string()
            } else {
                text
            };
            row(ui, id, text, &mut ask);
        }));
    } else {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (name, members) in &groups {
                let title = if name.is_empty() {
                    i.tr("Without DT").to_string()
                } else {
                    name.clone()
                };
                let header = egui::CollapsingHeader::new(&title)
                    .id_salt(("interruption_name", name))
                    .default_open(true)
                    .show(ui, |ui| {
                        for id in members {
                            if let Some(o) = doc.get(*id) {
                                row(ui, *id, point_text(o), &mut ask);
                            }
                        }
                    });
                // CON-020: Delete on a branch removes every point beneath it.
                header.header_response.context_menu(|ui| {
                    if !name.is_empty() && ui.button(i.tr("Place")).clicked() {
                        ask = members.first().map(|m| Ask::Place(*m));
                        ui.close();
                    }
                    if ui.button(i.tr("Sort…")).clicked() {
                        ask = members.first().map(|m| Ask::Sort(*m));
                        ui.close();
                    }
                    if let Some(c) = crate::nav_commands::menu(
                        ui,
                        &i,
                        members,
                        crate::nav_commands::Rows::Other,
                        Some(&mode),
                    ) {
                        ask = Some(Ask::Common(c));
                    }
                    if ui.button(i.tr("Delete")).clicked() {
                        ask = Some(Ask::Delete(members.clone()));
                        ui.close();
                    }
                });
            }
        });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.interruption_nav.mode);
    }
    let result = match ask {
        Some(Ask::Select(id, add)) => {
            let sel = &mut state.interruption_nav.selected;
            if !add {
                sel.clear();
            }
            if let Some(k) = sel.iter().position(|x| *x == id) {
                sel.remove(k);
            } else {
                sel.push(id);
            }
            Ok(())
        }
        Some(Ask::Place(id)) => state.place_named_interruption_points(id),
        Some(Ask::Common(c)) => {
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
        Some(Ask::Properties(id)) => {
            // CON-017: the selection when it holds the point, edited at once.
            let ids = if state.interruption_nav.selected.contains(&id) {
                state.interruption_nav.selected.clone()
            } else {
                vec![id]
            };
            state.open_interruption_points(&ids);
            Ok(())
        }
        Some(Ask::PropertiesGlobal(id)) => {
            state.open_interruption_point_global(id);
            Ok(())
        }
        Some(Ask::GoTo(id)) => state.go_to_element(id),
        Some(Ask::Sort(id)) => {
            state.open_sort_interruption_points(id);
            Ok(())
        }
        Some(Ask::Delete(ids)) => {
            state.dialog = Some(Dialog::ConfirmDeleteInterruptionPoints { ids });
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = result {
        state.status = e;
    }
}

#[cfg(test)]
mod global_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    #[test]
    fn a_global_description_reaches_the_single_line_point() {
        // CON-020, EDT-059: -X1 on a multi-line and a single-line page.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ml = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let sl = s
            .create_page(
                "2",
                seized_core::page::PageType::SchematicSingleLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let mut ids = Vec::new();
        for page in [ml, sl] {
            s.place_interruption_point(
                page,
                pt(100.0, 100.0),
                &ip::Placement::new(VariantName::A, Vec::new()),
            )
            .unwrap();
            let Some(Dialog::InterruptionPoint(mut d)) = s.dialog.take() else {
                panic!("its properties open");
            };
            d.displayed = "-X1".into();
            d.description = "Feed".into();
            s.apply_interruption_point(&d).unwrap();
            ids.push(d.id);
        }
        s.open_interruption_point_global(ids[0]);
        let Some(Dialog::InterruptionPoint(mut d)) = s.dialog.take() else {
            panic!("its properties open");
        };
        assert!(d.global);
        d.description = "Main feed".into();
        s.apply_interruption_point(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            description_of(doc.get(ids[1]).unwrap(), &s.lang),
            "Main feed"
        );
    }

    #[test]
    fn place_in_the_navigator_gives_points_the_name() {
        // CON-020: Place creates points with the selected point's name.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        s.place_interruption_point(
            page,
            pt(100.0, 100.0),
            &ip::Placement::new(VariantName::A, Vec::new()),
        )
        .unwrap();
        let Some(Dialog::InterruptionPoint(mut d)) = s.dialog.take() else {
            panic!("its properties open");
        };
        d.displayed = "-X1".into();
        s.apply_interruption_point(&d).unwrap();
        s.place_named_interruption_points(d.id).unwrap();
        let Tool::PlaceInterruptionPoint { variant, name, .. } = s.tools.active.clone() else {
            panic!("placing");
        };
        s.place_interruption_point(page, pt(200.0, 100.0), &ip::Placement::new(variant, name))
            .unwrap();
        assert!(s.dialog.is_none(), "a named point needs no dialog");
        let doc = &s.session().unwrap().doc;
        let first = doc.get(d.id).unwrap();
        let points: Vec<_> = ip::all(doc).filter(|o| o.id != d.id).collect();
        assert_eq!(points.len(), 1);
        assert_eq!(ip::name(points[0]), ip::name(first));
    }

    #[test]
    fn several_points_take_the_fields_changed() {
        // CON-017: several points edited at once; only the changed field goes to all.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let mut ids = Vec::new();
        for (x, name) in [(100.0, "-X1"), (200.0, "-X2")] {
            s.place_interruption_point(
                page,
                pt(x, 100.0),
                &ip::Placement::new(VariantName::A, Vec::new()),
            )
            .unwrap();
            let Some(Dialog::InterruptionPoint(mut d)) = s.dialog.take() else {
                panic!("its properties open");
            };
            d.displayed = name.into();
            s.apply_interruption_point(&d).unwrap();
            ids.push(d.id);
        }
        s.open_interruption_points(&ids);
        let Some(Dialog::InterruptionPoint(mut d)) = s.dialog.take() else {
            panic!("the properties open");
        };
        assert_eq!(d.others, vec![ids[1]]);
        d.description = "Feed".into();
        s.apply_interruption_point(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        for (id, name) in ids.iter().zip(["X1", "X2"]) {
            let o = doc.get(*id).unwrap();
            assert_eq!(description_of(o, &s.lang), "Feed");
            assert!(ip::name_text(o, &s.page_structure.syntax).ends_with(name));
        }
    }

    #[test]
    fn the_full_dt_dialog_has_a_row_per_subordinate_tag() {
        // PRJ-032: -A1-U2-H3 shows A1 and U2 as rows above the identifier H3.
        let syntax = seized_core::identifier::Syntax::default();
        let blocks = vec![
            (Block::FunctionDesignation, "AB".to_string()),
            (Block::Device, "A1-U2-H3".to_string()),
        ];
        let mut f = crate::component_ui::FullDt::new(&blocks, &syntax);
        assert_eq!(f.superiors, ["A1", "U2"]);
        assert_eq!(f.id.letters, "H");
        assert_eq!(f.dt(&syntax), blocks);
        f.superiors[1] = "U7".into();
        assert_eq!(f.dt(&syntax)[1].1, "A1-U7-H3");
    }
}
