//! The properties of a segment (T7.24, T14.22; ADR-0113, ADR-0277; spec PRE-002, PRE-003,
//! PRE-007…010, PRE-030): its own data on the first tab, then the tabs its definition shows
//! ([`crate::segment_tabs_ui`]). The dialog changes a [`Draft`] of the project, so complete
//! identifiers, symbolic addresses and the part's templates show as they will be, and OK
//! stores the difference as one step.

use eframe::egui;
use seized_core::command::Change;
use seized_core::draft::Draft;
use seized_core::format::Choice;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::object::{Document, Object, ObjectId};
use seized_core::part_reference as pr;
use seized_core::props::{PropertyDef, PropertyRegistry};
use seized_core::segment_graphics as graphics;
use seized_core::segment_template as st;
use seized_core::segments::{self as sg, Basic, DataTab, Definition};
use seized_core::value::{MlText, Value};
use seized_core::{pct, planning as pl};

use crate::i18n::I18n;
use crate::parts_tab::PartsTab;
use crate::segment_tabs_ui::{self as tabs, MacroData};
use crate::state::{AppState, Dialog};

/// The type designation, length and conductors planned for a cable (PRE-010).
const CABLE_TYPE_KEY: &str = "cable_type";
const CABLE_LENGTH_KEY: &str = "cable_length";
const CONDUCTORS_KEY: &str = "no_of_conductors";
const CABLE_TYPE_PART_KEY: &str = "part.cable_type_type_designation";
const CONDUCTORS_PART_KEY: &str = "part.number_of_connections";

/// The tab shown: the segment's own data, or a tab its definition can hide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// The segment template's own data.
    Template,
    #[default]
    Segment,
    Data(DataTab),
    /// What the placement it was opened from shows (PRE-036).
    Display,
    /// The symbol of a placed PCT loop (PRE-044).
    Symbol,
}

/// What a selection window over the dialog chooses.
#[derive(Debug, Clone, PartialEq)]
pub enum Choosing {
    Template,
    PipeClass,
    /// The segment for [`graphics::SOURCE_KEY`] or [`graphics::TARGET_KEY`].
    End(&'static str),
    Pages,
    /// The PLC address a planned row uses (PRE-013, "select for use").
    Address(ObjectId),
    /// The symbol of a PCT loop (PRE-044).
    LoopSymbol,
}

/// A window over the dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Over {
    List(Choosing, Pick),
    /// The subordinate templates taken so far (PRE-030).
    Children(Vec<String>, Pick),
    Subclass(crate::subclass_ui::SubclassPick),
    /// The part whose cable type is planned (PRE-010).
    CableType(Box<crate::parts_editor::PartsEditor>),
    /// The part whose templates are copied (PRE-016, "Find").
    Templates(Box<crate::parts_editor::PartsEditor>),
    /// The macro named by this property (PRE-015, PRE-029).
    Macro(&'static str, Box<crate::macro_choice_ui::MacroChoice>),
    /// The definition of a template, or of a new one.
    Definition(
        Option<ObjectId>,
        Box<crate::function_definitions_ui::DefinitionsDialog>,
    ),
}

/// Rows marked in a table, and where a Shift selection starts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marked {
    pub ids: Vec<ObjectId>,
    pub anchor: Option<ObjectId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SegmentDialog {
    pub id: ObjectId,
    pub draft: Draft,
    pub tab: Tab,
    pub parts: PartsTab,
    pub plc: Marked,
    pub templates: Marked,
    pub pages: Marked,
    /// The macro last read, with what it offers (PRE-015).
    pub macro_data: Option<MacroData>,
    /// The template edited: the segment only stands for it (PRE-030).
    pub template: Option<crate::segment_template_ui::TemplateHead>,
    /// The placement it was opened from, with its property arrangement (PRE-036).
    pub display: Option<(ObjectId, crate::arrangement_ui::Display)>,
    /// The symbol library of that placement, when it is a PCT loop's (PRE-044).
    pub symbol_library: Option<String>,
    pub over: Option<Over>,
    pub error: Option<String>,
}

impl SegmentDialog {
    /// On segment `id` of `doc`.
    pub fn on(doc: &Document, id: ObjectId) -> SegmentDialog {
        let rows = pr::rows(doc, id);
        SegmentDialog {
            id,
            draft: Draft::new(doc),
            tab: Tab::default(),
            parts: PartsTab {
                selected: rows.len(),
                rows,
                ..Default::default()
            },
            plc: Marked::default(),
            templates: Marked::default(),
            pages: Marked::default(),
            macro_data: None,
            template: None,
            display: None,
            symbol_library: None,
            over: None,
            error: None,
        }
    }

    pub fn segment(&self) -> Option<&Object> {
        self.draft.doc().get(self.id)
    }

    /// Gives the segment property `key`, none or an empty text removing it.
    pub fn set(&mut self, key: &str, value: Option<Value>) {
        let value = value.filter(|v| !matches!(v, Value::Text(t) if t.is_empty()));
        self.draft.apply([Change::SetProp {
            id: self.id,
            key: key.into(),
            slot: 0,
            value,
        }]);
    }

    pub fn set_text(&mut self, key: &str, text: &str) {
        self.set(key, Some(Value::Text(text.trim().into())));
    }

    /// The designation components of PCT loops and loop functions make the designation
    /// (PRE-007).
    pub fn compose(&mut self) {
        let doc = self.draft.doc();
        let change = self
            .segment()
            .filter(|o| pct::is_loop(doc, o) || pct::is_loop_function(doc, o))
            .and_then(|o| pct::designation_change(doc, o));
        self.draft.apply(change);
    }

    /// "Determine new counter" (PRE-003).
    pub fn new_counter(&mut self) {
        if let Some(o) = self.segment() {
            let next = sg::new_counter(self.draft.doc(), o);
            self.set_text(sg::component_key(Block::Device), &next);
        }
    }

    /// "Identifier subclasses" (PRE-003): a new product aspect of subclass `letters`, the
    /// old one discarded.
    pub fn new_subclass(&mut self, letters: &str) {
        self.set_text(sg::component_key(Block::Device), letters);
        self.new_counter();
    }

    /// Takes the parts typed on the Parts tab into the draft, so the Templates tab shows
    /// theirs.
    pub fn take_parts(&mut self, state: &mut AppState) -> Result<(), String> {
        if !self.parts.changed {
            return Ok(());
        }
        let wanted: Vec<(String, String)> = self
            .parts
            .rows
            .iter()
            .filter(|r| pr::stored(self.draft.doc(), &r.number, &r.variant).is_none())
            .map(|r| seized_core::parts::identity(&r.number, &r.variant))
            .collect::<Result<_, _>>()?;
        self.draft.apply(state.store_missing_parts(&wanted)?);
        let changes = pl::set_parts(self.draft.doc(), self.id, &self.parts.rows)?;
        self.draft.apply(changes);
        self.parts.changed = false;
        Ok(())
    }

    /// Assigns the segment template `id` (PRE-030), or takes the assignment away.
    pub fn use_template(&mut self, id: Option<ObjectId>) -> Result<(), String> {
        let changes = match id {
            Some(t) => st::assign(self.draft.doc(), self.id, t)?,
            None => st::unassign(self.draft.doc(), self.id)?,
        };
        self.draft.apply(changes);
        self.parts.rows = pr::rows(self.draft.doc(), self.id);
        self.parts.selected = self.parts.rows.len();
        self.macro_data = None;
        Ok(())
    }
}

impl AppState {
    /// Opens the properties of segment `id`, with what its main placement shows of them.
    pub fn open_segment(&mut self, id: ObjectId) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        if doc.get(id).is_none_or(|o| o.class != sg::CLASS) {
            return;
        }
        let mut d = SegmentDialog::on(doc, id);
        let placed = graphics::placements_of(doc, id).first().copied();
        d.display = placed.and_then(|o| Some((o.id, self.segment_display(o)?)));
        d.symbol_library = placed.and_then(|o| loop_library(doc, o));
        self.dialog = Some(Dialog::Segment(Box::new(d)));
    }

    /// Opens the properties of the segment placement `placement` shows, with what it shows
    /// of them.
    pub fn open_placed_segment(&mut self, placement: ObjectId) {
        let Some(o) = self.session().and_then(|s| s.doc.get(placement)).cloned() else {
            return;
        };
        let Some(id) = graphics::segment_of(&o) else {
            return;
        };
        self.open_segment(id);
        let display = self.segment_display(&o);
        let library = self.session().and_then(|s| loop_library(&s.doc, &o));
        if let Some(Dialog::Segment(d)) = &mut self.dialog {
            d.symbol_library = library;
            d.display = display.map(|x| (placement, x));
        }
    }

    /// OK in the segment's properties.
    pub fn apply_segment(&mut self, d: &mut SegmentDialog) -> Result<(), String> {
        d.take_parts(self)?;
        let o = d.segment().ok_or("No such segment")?;
        for b in DEVICE_BLOCKS {
            // PRE-002: one identifier per field, no separators.
            let v = o.text(sg::component_key(b));
            if v.trim_start_matches('>').contains(['.', ' ']) {
                return Err(format!(
                    "{}: {}",
                    self.i18n.tr(b.label()),
                    self.i18n.tr("enter one identifier, without separators")
                ));
            }
        }
        if d.template.is_some() {
            return self.apply_template(d);
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = d.draft.changes(doc);
        if let Some((id, display)) = &d.display
            && let Some(o) = doc.get(*id)
        {
            changes.extend(display.changes(o));
            if let Some(library) = &d.symbol_library
                && library != pct::library_of(o)
            {
                let value = Value::Text(library.clone());
                changes.push(Change::set(*id, pct::LIBRARY_KEY, value));
            }
        }
        self.segment_system_step("Segment properties", changes)
    }
}

/// The symbol library of segment placement `o`, when it shows a PCT loop on a P&I page.
fn loop_library(doc: &Document, o: &Object) -> Option<String> {
    let seg = doc.get(graphics::segment_of(o)?)?;
    (pct::is_loop(doc, seg) || pct::is_loop_function(doc, seg))
        .then(|| pct::library_of(o).to_string())
}

/// The tabs of a segment: those its definition shows, and any that holds data although the
/// definition hides it (PRE-006).
fn shown_tabs(d: &SegmentDialog, basic: Basic) -> Vec<Tab> {
    let doc = d.draft.doc();
    let Some(o) = d.segment() else {
        return Vec::new();
    };
    if let Some(t) = &d.template {
        if t.is_block() || t.template.kind == st::Kind::Substance {
            return vec![Tab::Template];
        }
        if t.template.kind == st::Kind::PipeClass {
            return vec![Tab::Template, Tab::Data(DataTab::Parts)];
        }
    }
    let definition = sg::definition_of(doc, o).map(Definition::of);
    let filled = |t: DataTab| match t {
        DataTab::Plc => !pl::plc_rows(doc, o.id).is_empty(),
        DataTab::Documents => !pl::documents(o).is_empty() || !pl::pages(doc, o).is_empty(),
        DataTab::Macro => !o.text(pl::MACRO_KEY).is_empty(),
        DataTab::Parts => !d.parts.rows.is_empty(),
        DataTab::Templates => !seized_core::function_template::templates(doc, o.id).is_empty(),
    };
    let data = DataTab::ALL.iter().copied().filter(|t| {
        t.applies_to(basic) && (definition.as_ref().is_none_or(|x| x.shows(*t)) || filled(*t))
    });
    d.template
        .iter()
        .map(|_| Tab::Template)
        .chain([Tab::Segment])
        .chain(d.symbol_library.iter().map(|_| Tab::Symbol))
        .chain(data.map(Tab::Data))
        .chain(d.display.iter().map(|_| Tab::Display))
        .collect()
}

/// The dialog; true when it closes.
pub fn segment_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
) -> bool {
    let Some(basic) = d.segment().and_then(|o| sg::basic_of(d.draft.doc(), o)) else {
        return true;
    };
    let tabs = shown_tabs(d, basic);
    if !tabs.contains(&d.tab) {
        d.tab = tabs[0];
    }
    let before = d.tab;
    ui.horizontal(|ui| {
        for t in tabs {
            let label = match t {
                Tab::Template => d
                    .template
                    .as_ref()
                    .map_or("Segment template", |t| t.template.kind.label()),
                Tab::Segment => basic.name(),
                Tab::Data(t) => t.name(),
                Tab::Display => "Display",
                Tab::Symbol => "Symbol data",
            };
            ui.selectable_value(&mut d.tab, t, i.tr(label));
        }
    });
    if d.tab != before
        && let Err(e) = d.take_parts(state)
    {
        d.error = Some(e);
        d.tab = before;
    }
    ui.separator();
    // A fixed height: the window keeps its size from tab to tab.
    ui.allocate_ui(egui::vec2(720.0, 440.0), |ui| {
        ui.set_min_size(egui::vec2(720.0, 440.0));
        match d.tab {
            Tab::Template => crate::segment_template_ui::template_tab(state, ui, i, d),
            Tab::Segment => {
                egui::ScrollArea::vertical()
                    .id_salt("segment_tab")
                    .auto_shrink(false)
                    .show(ui, |ui| segment_tab(state, ui, i, d, basic))
                    .inner
            }
            Tab::Display => display_tab(state, ui, i, d),
            Tab::Symbol => crate::loop_symbol_ui::tab_ui(ui, i, d),
            Tab::Data(DataTab::Plc) => tabs::plc(state, ui, i, d),
            Tab::Data(DataTab::Documents) => tabs::documents(state, ui, i, d),
            Tab::Data(DataTab::Macro) => tabs::macro_tab(state, ui, i, d),
            Tab::Data(DataTab::Parts) => {
                egui::ScrollArea::vertical()
                    .id_salt("segment_parts")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        crate::parts_tab::tab_ui(state, ui, i, d.id, &mut d.parts);
                    });
            }
            Tab::Data(DataTab::Templates) => tabs::templates(state, ui, i, d),
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }
    over(state, ui.ctx(), i, d);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_segment(d) {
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

/// The label of property `key` in a two-column grid, marked where the value differs from
/// the segment template's (PRE-030).
fn label(ui: &mut egui::Ui, i: &I18n, d: &SegmentDialog, key: &str, name: &str) -> egui::Id {
    let differs = d
        .segment()
        .is_some_and(|o| st::differs(d.draft.doc(), o, key));
    let mut text = egui::RichText::new(i.tr(name));
    if differs {
        text = text.color(ui.visuals().warn_fg_color);
    }
    let l = ui.label(text);
    if differs {
        l.on_hover_text(i.tr("Differs from the segment template"))
            .id
    } else {
        l.id
    }
}

/// Property `def` of the segment as a row of a two-column grid; true when it changed.
fn property(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    def: &PropertyDef,
    enabled: bool,
) -> bool {
    let l = label(ui, i, d, &def.key, &def.name);
    let changed = value(state, ui, i, d, def, l, enabled);
    ui.end_row();
    changed
}

/// The field of property `def`.
fn value(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    def: &PropertyDef,
    l: egui::Id,
    enabled: bool,
) -> bool {
    let mut v = d.segment().and_then(|o| o.get(&def.key)).cloned();
    let fmt = state.display_format();
    let changed = ui
        .add_enabled_ui(enabled, |ui| {
            crate::value_field::show(ui, i, &fmt, ("segment", &def.key), l, def, &mut v)
        })
        .inner;
    if changed {
        d.set(&def.key, v);
    }
    changed
}

/// The catalogue's property `key` of segments.
fn definition(key: &str) -> &'static PropertyDef {
    PropertyRegistry::shared()
        .get(sg::CLASS, key)
        .expect("the catalogue lists the segment properties")
}

/// A button opening the selection window `what`.
fn choose(ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog, what: Choosing, tip: &str) {
    let r = ui.small_button("…").on_hover_text(i.tr(tip));
    if crate::widgets::name_control(r, i.tr(tip)).clicked() {
        d.over = Some(Over::List(what, Pick::default()));
    }
}

fn segment_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    basic: Basic,
) {
    let mut shown: Vec<&str> = vec![sg::DESIGNATION_KEY, sg::DESCRIPTION_KEY];
    egui::Grid::new("segment_fields")
        .num_columns(2)
        .show(ui, |ui| {
            if matches!(basic, Basic::PctLoop | Basic::PctLoopFunction) {
                shown.extend(pct::ORDER);
                pct_fields(state, ui, i, d);
            } else {
                property(state, ui, i, d, definition(sg::DESIGNATION_KEY), true);
            }
            if d.template.is_none() {
                let full = d
                    .segment()
                    .map(|o| sg::full_designation(d.draft.doc(), o))
                    .unwrap_or_default();
                ui.label(i.tr("Full designation"));
                ui.label(full);
                ui.end_row();
            }
            property(state, ui, i, d, definition(sg::DESCRIPTION_KEY), true);
            if d.template.is_none() {
                template_field(ui, i, d);
            }
            if matches!(
                basic,
                Basic::PipingPlanningObject | Basic::CablePlanningObject
            ) {
                shown.extend([graphics::SOURCE_KEY, graphics::TARGET_KEY]);
                if d.template.is_none() {
                    end_fields(ui, i, d);
                }
            }
            if basic != Basic::StructureSegment {
                shown.push(sg::TECHNICAL_KEY);
                technical_field(state, ui, i, d);
            }
            shown.push(sg::GRAPHICAL_MACRO_KEY);
            graphical_macro_field(state, ui, i, d);
            if basic == Basic::PipingPlanningObject {
                shown.push(st::PIPE_CLASS_KEY);
                let l = label(ui, i, d, st::PIPE_CLASS_KEY, "Pipe class");
                ui.horizontal(|ui| {
                    value(state, ui, i, d, definition(st::PIPE_CLASS_KEY), l, true);
                    choose(ui, i, d, Choosing::PipeClass, "Select a pipe class");
                });
                ui.end_row();
                // PRE-048: the diameter its piping definition points take.
                let diameter = seized_core::connection_data::CROSS_SECTION_KEY;
                shown.push(diameter);
                property(state, ui, i, d, definition(diameter), true);
            }
            if basic == Basic::CablePlanningObject {
                shown.extend([CABLE_TYPE_KEY, CABLE_LENGTH_KEY, CONDUCTORS_KEY]);
                let l = label(ui, i, d, CABLE_TYPE_KEY, "Cable type");
                ui.horizontal(|ui| {
                    value(state, ui, i, d, definition(CABLE_TYPE_KEY), l, true);
                    if ui
                        .small_button("…")
                        .on_hover_text(i.tr("Choose parts"))
                        .clicked()
                    {
                        match state.part_chooser() {
                            Ok(ed) => d.over = Some(Over::CableType(ed)),
                            Err(e) => d.error = Some(e),
                        }
                    }
                });
                ui.end_row();
                property(state, ui, i, d, definition(CABLE_LENGTH_KEY), true);
                property(state, ui, i, d, definition(CONDUCTORS_KEY), true);
            }
        });
    if !matches!(basic, Basic::PipeClass | Basic::Substance) {
        identifiers(state, ui, i, d, basic);
    }
    properties(state, ui, i, d, &shown);
}

/// The property arrangement of the placement (PRE-036).
fn display_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let Some((_, display)) = &mut d.display else {
        return;
    };
    let lang = state.lang.clone();
    let languages = state.translation_languages();
    if let Some(crate::arrangement_ui::Request::Save(name, default)) =
        crate::arrangement_ui::tab_ui(ui, i, &lang, &languages, display, 0)
        && let Err(e) = state.save_named_arrangement(display, &name, default)
    {
        d.error = Some(e);
    }
}

/// The designation group of PCT loops and loop functions (PRE-007, PRE-039).
fn pct_fields(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let mut changed = property(state, ui, i, d, definition(pct::FACILITY_KEY), true);
    for (key, setting, several) in [
        (pct::MEASURAND_KEY, pct::MEASURANDS_SETTING, false),
        (pct::PROCESSING_KEY, pct::PROCESSING_SETTING, true),
    ] {
        let def = definition(key);
        let l = label(ui, i, d, key, &def.name);
        ui.horizontal(|ui| {
            changed |= value(state, ui, i, d, def, l, true);
            let list = pct::identifiers(&state.settings.text(setting));
            let now = d.segment().map(|o| o.text(key).to_string());
            let mut chosen: Vec<String> = now
                .unwrap_or_default()
                .split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect();
            let mut picked = false;
            let r = egui::ComboBox::from_id_salt(("segment_pct", key))
                .selected_text("")
                .width(24.0)
                // Several processing functions are checked one after the other.
                .close_behavior(if several {
                    egui::PopupCloseBehavior::CloseOnClickOutside
                } else {
                    egui::PopupCloseBehavior::CloseOnClick
                })
                .show_ui(ui, |ui| {
                    for m in &list {
                        let text = format!("{} {}", m.identifier, m.description);
                        let mut on = chosen.contains(&m.identifier);
                        let clicked = if several {
                            ui.checkbox(&mut on, text).clicked()
                        } else {
                            ui.selectable_label(on, text).clicked()
                        };
                        if !clicked {
                            continue;
                        }
                        picked = true;
                        if !several {
                            chosen = vec![m.identifier.clone()];
                        } else if on {
                            chosen.push(m.identifier.clone());
                        } else {
                            chosen.retain(|x| *x != m.identifier);
                        }
                    }
                })
                .response;
            crate::widgets::name_control(r, &format!("{} …", i.tr(&def.name)));
            if picked {
                d.set_text(key, &chosen.join(", "));
                changed = true;
            }
        });
        ui.end_row();
    }
    changed |= property(state, ui, i, d, definition(pct::NUMBER_KEY), true);
    if changed {
        d.compose();
    }
    let designation = d.segment().map(|o| o.text(sg::DESIGNATION_KEY).to_string());
    ui.label(i.tr("Designation"));
    ui.label(designation.unwrap_or_default());
    ui.end_row();
}

/// The segment template with its selection and removal (PRE-002, PRE-030).
fn template_field(ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let name = d
        .segment()
        .map(|o| o.text(st::SEGMENT_KEY).to_string())
        .unwrap_or_default();
    ui.label(i.tr("Segment template"));
    ui.horizontal(|ui| {
        ui.label(&name);
        choose(ui, i, d, Choosing::Template, "Select a segment template");
        let tip = "Remove the segment template: its values go, changed ones stay";
        if ui
            .add_enabled(!name.is_empty(), egui::Button::new("×").small())
            .on_hover_text(i.tr(tip))
            .clicked()
        {
            d.error = d.use_template(None).err();
        }
    });
    ui.end_row();
}

/// Source and target of a connection planning object, settled by its line once it is drawn
/// (PRE-009).
fn end_fields(ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let doc = d.draft.doc();
    let placed = !graphics::placements_of(doc, d.id).is_empty();
    for (key, name) in [
        (graphics::SOURCE_KEY, "Source segment"),
        (graphics::TARGET_KEY, "Target segment"),
    ] {
        let text = d
            .segment()
            .and_then(|o| graphics::end_of(o, key))
            .and_then(|id| d.draft.doc().get(id))
            .map(|o| sg::full_designation(d.draft.doc(), o))
            .unwrap_or_default();
        label(ui, i, d, key, name);
        ui.horizontal(|ui| {
            ui.label(&text);
            if placed {
                ui.weak("(…)")
                    .on_hover_text(i.tr("Set by the ends of the line on the page"));
                return;
            }
            choose(ui, i, d, Choosing::End(key), "Select a segment");
            if !text.is_empty() && ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
                d.set(key, None);
            }
        });
        ui.end_row();
    }
}

/// The technical description, several lines (PRE-003).
fn technical_field(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let l = label(ui, i, d, sg::TECHNICAL_KEY, "Technical description");
    let lang = &state.lang;
    let mut m = match d.segment().and_then(|o| o.get(sg::TECHNICAL_KEY)) {
        Some(Value::MlText(m)) => m.clone(),
        _ => MlText::new(),
    };
    let mut text = m.get(lang, lang).unwrap_or("").to_string();
    if ui
        .add(crate::widgets::multiline(&mut text).desired_rows(3))
        .labelled_by(l)
        .changed()
    {
        m.set(lang.clone(), &text);
        let filled = !m.is_empty();
        d.set(sg::TECHNICAL_KEY, filled.then_some(Value::MlText(m)));
    }
    ui.end_row();
}

/// The window macro placed for the segment on pre-planning and P&I pages (PRE-029).
fn graphical_macro_field(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SegmentDialog) {
    let key = sg::GRAPHICAL_MACRO_KEY;
    let l = label(ui, i, d, key, "Macro for pre-planning and P&I diagram");
    let name = d
        .segment()
        .map(|o| o.text(key).to_string())
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(&name).labelled_by(l);
        let r = ui.small_button("…").on_hover_text(i.tr("Choose a macro"));
        if crate::widgets::name_control(r, i.tr("Choose a macro for pre-planning and P&I diagram"))
            .clicked()
        {
            d.over = Some(Over::Macro(
                key,
                Box::new(state.macro_choice(&[seized_core::macros::Kind::Window])),
            ));
        }
        if !name.is_empty() && ui.small_button("×").on_hover_text(i.tr("Remove")).clicked() {
            d.set(key, None);
        }
    });
    ui.end_row();
}

/// The structure identifiers (PRE-002): this segment's, and with its superiors' the
/// complete one; for planning objects the product aspect's counter and subclasses (PRE-003).
fn identifiers(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    basic: Basic,
) {
    if let Some((block, v)) = state.picked_identifier.take() {
        d.set_text(sg::component_key(block), &v);
    }
    let syntax = state.completion().syntax.clone();
    ui.separator();
    egui::Grid::new("segment_identifiers")
        .striped(true)
        .num_columns(4)
        .show(ui, |ui| {
            for h in ["Structure", "Visible", "", "Complete"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for b in DEVICE_BLOCKS {
                let key = sg::component_key(b);
                let l = ui.label(format!("{} {}", syntax.sign(b), i.tr(b.label())));
                let Some(o) = d.segment() else { return };
                let mut text = o.text(key).to_string();
                let complete = sg::complete(d.draft.doc(), o, b, &syntax);
                // Not the last column: the grid would squeeze the field.
                let field = egui::TextEdit::singleline(&mut text)
                    .desired_width(160.0)
                    .min_size(egui::vec2(160.0, 0.0));
                if ui.add(field).labelled_by(l.id).changed() {
                    d.set_text(key, &text);
                }
                if ui
                    .small_button("…")
                    .on_hover_text(i.tr("Select an identifier of this project"))
                    .clicked()
                {
                    state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(b));
                }
                ui.label(complete);
                ui.end_row();
            }
        });
    if !matches!(basic, Basic::StructureSegment | Basic::Container) {
        ui.horizontal(|ui| {
            if ui.button(i.tr("Determine new counter")).clicked() {
                d.new_counter();
            }
            if ui.button(i.tr("Identifier subclasses…")).clicked() {
                d.over = Some(Over::Subclass(Default::default()));
            }
        });
    }
}

/// Whether property `key` has a place of its own in the dialog.
fn elsewhere(key: &str) -> bool {
    key.starts_with("plc_address_")
        || key.starts_with("documents")
        || DEVICE_BLOCKS.iter().any(|b| sg::component_key(*b) == key)
        || [pl::MACRO_KEY, pl::VARIANT_KEY].contains(&key)
}

/// The properties of a pipe class or substance (PRE-032): `own`, then what the user's
/// configuration of its general definition adds.
pub(crate) fn other_template_properties(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    own: &[&str],
) {
    let configured = d
        .segment()
        .and_then(|o| sg::definition_of(d.draft.doc(), o))
        .is_some_and(|o| !Definition::of(o).config.properties.is_empty());
    egui::Grid::new("template_own_properties")
        .num_columns(2)
        .show(ui, |ui| {
            for key in own {
                property(state, ui, i, d, definition(key), true);
            }
        });
    if configured {
        properties(state, ui, i, d, own);
    }
}

/// The properties group (PRE-006): the definition's properties in their order, protected
/// ones greyed; without any, the usual ones.
fn properties(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SegmentDialog,
    shown: &[&str],
) {
    let rows = d
        .segment()
        .and_then(|o| sg::definition_of(d.draft.doc(), o))
        .map(|o| Definition::of(o).config.properties)
        .unwrap_or_default();
    let Some(registry) = state.session().map(|s| &s.registry) else {
        return;
    };
    let usual = rows.is_empty();
    let defs: Vec<(PropertyDef, bool)> = if usual {
        registry
            .listed(sg::CLASS)
            .filter(|p| !p.read_only && !elsewhere(&p.key))
            .map(|p| (p.clone(), false))
            .collect()
    } else {
        rows.iter()
            .filter_map(|r| Some((registry.get(sg::CLASS, &r.key)?.clone(), r.protected)))
            .collect()
    };
    let defs: Vec<_> = defs
        .into_iter()
        .filter(|(p, _)| !shown.contains(&p.key.as_str()))
        .collect();
    if defs.is_empty() {
        return;
    }
    ui.separator();
    egui::CollapsingHeader::new(i.tr("Properties"))
        .id_salt("segment_properties")
        .default_open(!usual)
        .show(ui, |ui| {
            egui::Grid::new("segment_properties")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    // PRE-044: once placed, the PCT type changes with the symbol.
                    let fixed = d
                        .segment()
                        .is_some_and(|o| crate::loop_symbol_ui::type_is_fixed(d.draft.doc(), o));
                    for (p, protected) in &defs {
                        let fixed =
                            fixed && [pct::IMPLEMENTATION_KEY, pct::SITE_KEY].contains(&&*p.key);
                        property(state, ui, i, d, p, !protected && !p.read_only && !fixed);
                    }
                });
        });
}

/// What is typed and marked in a selection window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pick {
    pub find: String,
    pub marked: Marked,
}

/// One entry of a selection window.
struct Entry {
    id: ObjectId,
    cells: Vec<String>,
}

/// A selection window over the dialog; `Some` when it closes, with what was chosen on OK.
fn pick_window(
    ctx: &egui::Context,
    i: &I18n,
    title: &str,
    columns: &[&str],
    entries: &[Entry],
    several: bool,
    pick: &mut Pick,
) -> Option<Vec<ObjectId>> {
    let mut answer = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("segment_choice"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .default_size([560.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                ui.text_edit_singleline(&mut pick.find).labelled_by(l.id);
            });
            let needle = pick.find.trim().to_lowercase();
            let found: Vec<&Entry> = entries
                .iter()
                .filter(|e| {
                    needle.is_empty() || e.cells.iter().any(|c| c.to_lowercase().contains(&needle))
                })
                .collect();
            let order: Vec<ObjectId> = found.iter().map(|e| e.id).collect();
            egui::ScrollArea::both()
                .max_height(320.0)
                .min_scrolled_height(320.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    egui::Grid::new("segment_choice")
                        .num_columns(columns.len())
                        .striped(true)
                        .show(ui, |ui| {
                            for h in columns {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for e in &found {
                                let on = pick.marked.ids.contains(&e.id);
                                let r = ui.selectable_label(on, &e.cells[0]);
                                if r.clicked() {
                                    let mut keys = ui.input(|inp| inp.modifiers);
                                    if !several {
                                        keys = egui::Modifiers::NONE;
                                    }
                                    crate::nav_commands::select(
                                        &mut pick.marked.ids,
                                        &mut pick.marked.anchor,
                                        e.id,
                                        keys,
                                        &order,
                                    );
                                }
                                if r.double_clicked() {
                                    answer = Some(vec![e.id]);
                                }
                                for c in &e.cells[1..] {
                                    ui.label(c);
                                }
                                ui.end_row();
                            }
                        });
                });
            match crate::app::ok_cancel(ui, i, "OK") {
                Some(true) => answer = Some(pick.marked.ids.clone()),
                Some(false) => answer = Some(Vec::new()),
                None => {}
            }
        });
    answer
}

/// The window open over the dialog.
fn over(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut SegmentDialog) {
    let Some(mut o) = d.over.take() else { return };
    let mut keep = true;
    let mut result = Ok(());
    match &mut o {
        Over::List(what, pick) => {
            let (title, columns, entries, several) = offered(state, d, what);
            if let Some(ids) = pick_window(ctx, i, title, columns, &entries, several, pick) {
                keep = false;
                if !ids.is_empty() {
                    result = choose_entries(state, d, what, &ids);
                }
            }
        }
        Over::Children(chosen, pick) => {
            let answer =
                crate::segment_template_ui::children_window(state, ctx, i, d, chosen, pick);
            if let Some(names) = answer {
                keep = false;
                if let Some(t) = &mut d.template {
                    t.template.children.extend(names);
                }
            }
        }
        Over::Subclass(p) => {
            if let Some(chosen) = crate::subclass_ui::pick_window(state, ctx, i, p) {
                keep = false;
                if let Some(s) = chosen {
                    d.new_subclass(&s.subclass);
                }
            }
        }
        Over::CableType(ed) | Over::Templates(ed) => {
            let mut open = Some(std::mem::take(ed));
            let chosen = crate::parts_editor::choose_part(state, ctx, i, "segment_part", &mut open);
            match open {
                Some(e) => *ed = e,
                None => keep = false,
            }
            if let Some((number, variant)) = chosen {
                result = if matches!(o, Over::CableType(_)) {
                    plan_cable(state, d, &number, &variant)
                } else {
                    tabs::find_templates(state, d, &number, &variant)
                };
            }
        }
        Over::Macro(key, c) => {
            egui::Window::new(i.tr("Choose a macro"))
                .id(egui::Id::unique("segment_macro_choice"))
                .collapsible(false)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    match crate::macro_choice_ui::choice_ui(state, ui, i, c, "OK") {
                        Some(true) => {
                            keep = false;
                            if let Some(p) = c.chosen.first() {
                                let name = state.macro_name(p);
                                d.set_text(key, &name);
                                if *key == pl::MACRO_KEY {
                                    d.set(pl::VARIANT_KEY, None);
                                }
                            }
                        }
                        Some(false) => keep = false,
                        None => {}
                    }
                });
        }
        Over::Definition(of, c) => {
            let mut answer = crate::function_definitions_ui::Answer::Open;
            egui::Window::new(i.tr("Function definitions"))
                .collapsible(false)
                .resizable(false)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    answer = crate::function_definitions_ui::dialog_ui(state, ui, i, c);
                });
            match answer {
                crate::function_definitions_ui::Answer::Open => {}
                crate::function_definitions_ui::Answer::Closed => keep = false,
                crate::function_definitions_ui::Answer::Chosen(key) => {
                    keep = false;
                    result = tabs::set_definition(d, *of, &key);
                }
            }
        }
    }
    if keep {
        d.over = Some(o);
    }
    if let Err(e) = result {
        d.error = Some(e);
    }
}

/// What the selection window for `what` offers: title, columns, entries, and whether
/// several can be chosen.
fn offered(
    state: &AppState,
    d: &SegmentDialog,
    what: &Choosing,
) -> (&'static str, &'static [&'static str], Vec<Entry>, bool) {
    let doc = d.draft.doc();
    let lang = &state.lang;
    let text = |o: &Object, key: &str| match o.get(key) {
        Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
        Some(v) => v.as_text().unwrap_or("").to_string(),
        None => String::new(),
    };
    let template = |t: &&Object| Entry {
        id: t.id,
        cells: vec![text(t, st::NAME_KEY), text(t, st::DESCRIPTION_KEY)],
    };
    match what {
        Choosing::Template => {
            let own = d.segment().map(|o| o.text(sg::DEFINITION_KEY));
            let list = st::templates(doc);
            let list = list
                .iter()
                .filter(|t| st::kind(t) == st::Kind::Segment)
                .filter(|t| Some(st::read(doc, t).definition.as_str()) == own)
                .map(template);
            (
                "Segment templates",
                &["Name", "Description"],
                list.collect(),
                false,
            )
        }
        Choosing::PipeClass => {
            let list = st::templates(doc);
            let list = list
                .iter()
                .filter(|t| st::kind(t) == st::Kind::PipeClass)
                .map(template);
            (
                "Pipe classes",
                &["Name", "Description"],
                list.collect(),
                false,
            )
        }
        Choosing::End(_) => {
            // PRE-009: every segment that is no connection itself.
            let list = sg::list_rows(doc, &|o| {
                o.id != d.id && !graphics::is_connection_object(doc, o)
            });
            let list = list.iter().filter_map(|id| doc.get(*id)).map(|o| Entry {
                id: o.id,
                cells: vec![sg::full_designation(doc, o), text(o, sg::DESCRIPTION_KEY)],
            });
            (
                "Segments",
                &["Full designation", "Description"],
                list.collect(),
                false,
            )
        }
        Choosing::Pages => {
            let list = seized_core::page::pages(doc, &state.page_structure);
            let list = list.into_iter().map(|p| Entry {
                id: p.id(),
                cells: tabs::page_cells(state, p),
            });
            ("Page selection", &tabs::PAGE_COLUMNS, list.collect(), true)
        }
        Choosing::LoopSymbol => (
            "Symbol selection",
            &["Symbol library", "Number", "Name"],
            crate::loop_symbol_ui::project_symbols(doc)
                .into_iter()
                .map(|(id, library, number, name)| Entry {
                    id,
                    cells: vec![
                        library,
                        number.to_string(),
                        state.i18n.tr(&name).to_string(),
                    ],
                })
                .collect(),
            false,
        ),
        Choosing::Address(_) => (
            "Select for use",
            &tabs::ADDRESS_COLUMNS,
            tabs::addresses(state)
                .into_iter()
                .map(|(id, r)| Entry {
                    id,
                    cells: tabs::address_cells(&r),
                })
                .collect(),
            false,
        ),
    }
}

/// Takes the entries `ids` chosen for `what`.
fn choose_entries(
    state: &AppState,
    d: &mut SegmentDialog,
    what: &Choosing,
    ids: &[ObjectId],
) -> Result<(), String> {
    let first = ids[0];
    match what {
        Choosing::Template => d.use_template(Some(first))?,
        Choosing::PipeClass => {
            let name = d.draft.doc().get(first).map(|t| t.text(st::NAME_KEY));
            let name = name.unwrap_or_default().to_string();
            d.set_text(st::PIPE_CLASS_KEY, &name);
        }
        Choosing::End(key) => d.set(key, Some(graphics::end_value(first))),
        Choosing::LoopSymbol => crate::loop_symbol_ui::choose(state, d, first),
        Choosing::Pages => {
            let doc = d.draft.doc();
            let mut pages = d.segment().map(|o| pl::pages(doc, o)).unwrap_or_default();
            pages.extend(
                ids.iter()
                    .filter(|p| !pages.contains(p))
                    .collect::<Vec<_>>(),
            );
            d.draft.apply([pl::set_pages(d.id, &pages)]);
        }
        Choosing::Address(row) => {
            if let Some((_, r)) = tabs::addresses(state)
                .into_iter()
                .find(|(id, _)| *id == first)
            {
                tabs::use_address(d, *row, &r, &state.lang);
            }
        }
    }
    Ok(())
}

/// The cable type of part `number` planned (PRE-010), with its conductors where the part
/// tells them.
fn plan_cable(
    state: &AppState,
    d: &mut SegmentDialog,
    number: &str,
    variant: &str,
) -> Result<(), String> {
    let central = state.parts.as_ref().map(|p| &p.session.doc);
    let part = |doc: &Document| seized_core::parts::find(doc, number, variant).cloned();
    let part = part(d.draft.doc())
        .or_else(|| central.and_then(part))
        .ok_or("The part is in neither the project nor the parts database.")?;
    for (from, to) in [
        (CABLE_TYPE_PART_KEY, CABLE_TYPE_KEY),
        (CONDUCTORS_PART_KEY, CONDUCTORS_KEY),
    ] {
        match part.get(from) {
            Some(Value::Int(n)) => d.set_text(to, &n.to_string()),
            Some(v) => d.set_text(to, v.as_text().unwrap_or_default()),
            None => {}
        }
    }
    Ok(())
}
