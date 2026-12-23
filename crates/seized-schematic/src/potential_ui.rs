//! Potentials and signals in the editor (T4.7, ADR-0046; spec CON-048…051, CON-009,
//! GED-051): placing potential definition points on lines (one per line a drag crosses) and
//! potential connection points, their properties, potential and signal tracking, and the
//! potentials navigator.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;
use eframe::egui;
use seized_core::command::Change;
use seized_core::connection;
use seized_core::connection_data::{self as cd, CrossSectionUnit};
use seized_core::format::Choice;
use seized_core::net;
use seized_core::object::{Object, ObjectId};
use seized_core::point_logic::Potential;
use seized_core::potential as pt;
use seized_core::symbol::VariantName;
use seized_core::value::Value;
use seized_geom::{Point, Shape};

/// The properties of a potential definition or connection point as edited (CON-049).
#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    pub id: ObjectId,
    pub potential: String,
    pub signal: String,
    pub kind: Potential,
    pub value: String,
    pub frequency: String,
    pub counter: String,
    pub cross_section: String,
    pub cross_unit: CrossSectionUnit,
    pub color: String,
    pub variant: VariantName,
    pub display: Option<crate::arrangement_ui::Display>,
    /// The line format the potential's connections take (CON-001, CON-049).
    pub line: crate::definition_point_ui::LineFormat,
    pub tab: Tab,
    pub error: Option<String>,
}

/// The dialog's tabs (CON-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Potential,
    Display,
    Graphic,
}

/// User setting (GED-051): the properties dialog after inserting splicers and line connectors.
pub const SPLICER_DIALOG_SETTING: &str = "user.insert.dialog_splicers";
/// User setting (CON-009): offer a changed connection designation to the potential's others.
pub const CARRY_SETTING: &str = "user.connection_symbols.carry_designations";

/// The kinds of tracking (CON-050), each with a highlight colour of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracked {
    Potential,
    Signal,
    Net,
}

impl Tracked {
    fn color_setting(self) -> &'static str {
        match self {
            Tracked::Potential => pt::POTENTIAL_TRACKING_COLOR_SETTING,
            Tracked::Signal => pt::SIGNAL_TRACKING_COLOR_SETTING,
            Tracked::Net => net::TRACKING_COLOR_SETTING,
        }
    }
}

/// How the lines of what is highlighted are found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marked {
    /// Those of the connections with [`Highlight::name`] in this property: a potential or
    /// signal name, or a piping's definition point (PRE-047).
    By(&'static str),
    /// Those of the nets on each page that hold one of these points.
    Net(std::collections::BTreeSet<connection::End>),
}

/// What tracking highlights (CON-050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    pub tracked: Tracked,
    pub marked: Marked,
    /// The potential's, signal's or net's name; a net may have none.
    pub name: String,
}

/// The potentials navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PotentialNav {
    pub find: String,
}

impl AppState {
    /// Starts placing potential definition points (`connection_point` false: on lines) or
    /// potential connection points (CON-049).
    pub fn start_potential_points(&mut self, connection_point: bool) {
        self.start_tool(Tool::PlacePotentialPoint {
            connection_point,
            variant: VariantName::A,
            ctrl_travel: 0.0,
            data: Vec::new(),
        });
    }

    /// Place in the navigator (CON-051): potential definition points on lines with the
    /// potential data of point `id`, one per click or across lines by dragging.
    pub fn place_potential_like(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the potential point no longer exists")?;
        let data: Vec<(String, Value)> = pt::DATA_KEYS
            .iter()
            .filter_map(|k| Some((k.to_string(), o.get(k)?.clone())))
            .collect();
        if self.open_pages().is_empty() {
            return Err(self.i18n.tr("Open a page to place on").to_string());
        }
        self.start_tool(Tool::PlacePotentialPoint {
            connection_point: false,
            variant: VariantName::A,
            ctrl_travel: 0.0,
            data,
        });
        Ok(())
    }

    /// The potential data of the tool being used (empty: the insert commands).
    fn potential_data(&self) -> Vec<(String, Value)> {
        match &self.tools.active {
            Tool::PlacePotentialPoint { data, .. } => data.clone(),
            _ => Vec::new(),
        }
    }

    /// A pick of the potential point commands: the point is placed and its properties open.
    pub(crate) fn place_potential_point(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        connection_point: bool,
        variant: VariantName,
        data: &[(String, Value)],
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let data: Vec<(&str, Value)> = data.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let (id, changes) = if connection_point {
            pt::place_point(doc, page, at, variant, &data)?
        } else {
            pt::place_on_line(
                doc,
                page,
                at,
                tol,
                cd::potential_variant(&self.settings),
                &data,
            )?
            .ok_or("Click a connection line")?
        };
        let label = self
            .i18n
            .tr("Insert potential definition point")
            .to_string();
        self.commit_on_page(page, label, changes)?;
        // Points with data from the navigator need no dialog.
        if data.is_empty() {
            self.open_potential_point(id);
        }
        Ok(())
    }

    /// A drag of the potential definition point command across lines (CON-049): one point on
    /// each line crossed, one step, without the dialog.
    pub(crate) fn place_potential_points_across(
        &mut self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        let data = self.potential_data();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (ids, changes) = seized_core::definition_point::place_across(
            doc,
            page,
            from,
            to,
            cd::potential_variant(&self.settings),
        )?;
        if ids.is_empty() {
            return Ok(());
        }
        // The crossings of the definition point command, as potential definition points.
        let mut out = seized_core::connection_symbol::ensure_symbol(
            doc,
            seized_core::connection_symbol::POTENTIAL_DEFINITION_POINT,
        )?;
        for c in changes {
            if let Change::Insert(mut o) = c {
                if o.class != seized_core::definition_point::CLASS {
                    continue;
                }
                o.class = pt::CLASS.into();
                for (k, v) in &data {
                    o.props.insert_raw(k, 0, v.clone());
                }
                o.props.insert_raw(
                    seized_core::component::NUMBER_KEY,
                    0,
                    Value::Int(i64::from(
                        seized_core::connection_symbol::POTENTIAL_DEFINITION_POINT,
                    )),
                );
                out.push(Change::Insert(o));
            }
        }
        let label = self
            .i18n
            .tr("Insert potential definition point")
            .to_string();
        self.commit_on_page(page, label, out)
    }

    /// Whether a press-drag places potential definition points across lines.
    pub(crate) fn drags_potential_points(&self) -> bool {
        matches!(
            self.tools.active,
            Tool::PlacePotentialPoint {
                connection_point: false,
                ..
            }
        )
    }

    /// The connection point of the potential connection point being placed, relative to the
    /// cursor: for the autoconnect preview.
    pub fn potential_point_points(&self) -> Option<Vec<(Point, seized_core::symbol::Direction)>> {
        let Tool::PlacePotentialPoint {
            connection_point: true,
            variant,
            ..
        } = &self.tools.active
        else {
            return None;
        };
        let lib = seized_core::connection_symbol::library();
        let v = lib
            .symbols
            .get(&seized_core::connection_symbol::POTENTIAL_CONNECTION_POINT)?
            .variants
            .get(variant)?;
        Some(v.points.iter().map(|p| (p.at, p.direction)).collect())
    }

    /// Ctrl and mouse movement turn a potential connection point being placed.
    pub fn turn_potential_point(&mut self, ctrl_move: f32) {
        const STEP: f32 = 40.0;
        if let Tool::PlacePotentialPoint {
            connection_point: true,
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

    /// Opens the properties of potential point `id` (CON-049).
    pub fn open_potential_point(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.doc.get(id).filter(|o| pt::is(o)) else {
            return;
        };
        let d = PointDialog {
            id,
            potential: o.text(pt::NAME_KEY).to_string(),
            signal: o.text(pt::SIGNAL_KEY).to_string(),
            kind: pt::potential_type(o),
            value: o.text(pt::VALUE_KEY).to_string(),
            frequency: o.text(pt::FREQUENCY_KEY).to_string(),
            counter: o.text(pt::COUNTER_KEY).to_string(),
            cross_section: o.text(cd::CROSS_SECTION_KEY).to_string(),
            cross_unit: o
                .get(cd::CROSS_SECTION_UNIT_KEY)
                .and_then(Value::as_int)
                .map_or(CrossSectionUnit::AsInProject, CrossSectionUnit::from_code),
            color: o.text(cd::COLOR_KEY).to_string(),
            variant: seized_core::component::SymbolRef::of(o).map_or(VariantName::A, |r| r.variant),
            display: seized_core::component::arrangements(&s.doc, o).map(|a| {
                let named = seized_core::project_arrangements::for_symbol(&s.doc, &a.symbol);
                crate::arrangement_ui::Display::new(a, named)
            }),
            line: crate::definition_point_ui::LineFormat::of(o),
            tab: Tab::Potential,
            error: None,
        };
        self.dialog = Some(Dialog::PotentialPoint(Box::new(d)));
    }

    /// OK in the properties (CON-049). A signal named under a potential needs that potential
    /// to exist (an error otherwise; the project defaults then apply).
    fn apply_potential_point(&mut self, d: &PointDialog) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let o = s.doc.get(d.id).ok_or("the point is gone")?;
        let page = o.parent.ok_or("the point is not placed")?;
        let potential = d.potential.trim();
        if !potential.is_empty() && !d.signal.trim().is_empty() {
            let exists = s.doc.of_class(pt::CLASS).any(|p| {
                p.id != d.id && pt::potential_name(p) == potential && pt::signal_name(p).is_empty()
            });
            if !exists {
                return Err(format!(
                    "The potential {potential} does not exist: define it first, or leave the potential empty to make {} a potential",
                    d.signal.trim()
                ));
            }
        }
        let text = |t: &str| (!t.trim().is_empty()).then(|| Value::Text(t.trim().to_string()));
        let set: Vec<(&str, Option<Value>)> = vec![
            (pt::NAME_KEY, text(&d.potential)),
            (pt::SIGNAL_KEY, text(&d.signal)),
            (
                pt::TYPE_KEY,
                (d.kind != Potential::Undefined).then(|| Value::Int(d.kind.code())),
            ),
            (pt::VALUE_KEY, text(&d.value)),
            (pt::FREQUENCY_KEY, text(&d.frequency)),
            (pt::COUNTER_KEY, text(&d.counter)),
            (cd::CROSS_SECTION_KEY, text(&d.cross_section)),
            (
                cd::CROSS_SECTION_UNIT_KEY,
                text(&d.cross_section).map(|_| Value::Int(d.cross_unit.code())),
            ),
            (cd::COLOR_KEY, text(&d.color)),
            (
                seized_core::component::VARIANT_KEY,
                Some(Value::Text(d.variant.label().into())),
            ),
        ];
        let mut set = set;
        set.extend(d.line.props()?);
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
        let label = self.i18n.tr("Potential definition point").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Starts tracking (CON-050): the next click picks a connection line.
    pub fn start_tracking(&mut self, tracked: Tracked) {
        self.highlight = None;
        self.start_tool(Tool::Track(tracked));
    }

    /// A click while tracking: the potential, signal or net of the line under the click,
    /// highlighted on every page.
    pub(crate) fn track_at(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        tracked: Tracked,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let hits = |lines: &[connection::Segment]| {
            lines.iter().any(|(a, b)| {
                seized_core::connection_symbol::nearest_on_segment(*a, *b, at).distance(at) <= tol
            })
        };
        let key = match tracked {
            Tracked::Potential => pt::NAME_KEY,
            Tracked::Signal => pt::SIGNAL_KEY,
            Tracked::Net => {
                let hit = connection::graphical_nets(&s.doc, page)
                    .into_iter()
                    .find(|n| hits(&n.lines))
                    .and_then(|n| n.ends.first().or(n.open.first()).copied())
                    .ok_or("Click a connection line")?;
                let mut nets = net::ProjectNets::with_lines(&s.doc);
                let root = nets.root(hit);
                let name = nets
                    .seeds
                    .clone()
                    .into_iter()
                    .filter(|(_, e)| nets.root(*e) == root)
                    .filter_map(|(id, _)| Some(s.doc.get(id)?.text(net::NAME_KEY).to_string()))
                    .find(|n| !n.is_empty())
                    .unwrap_or_default();
                let mut ends = nets.net(hit);
                ends.insert(hit);
                self.highlight = Some(Highlight {
                    tracked,
                    marked: Marked::Net(ends),
                    name,
                });
                return Ok(());
            }
        };
        let (c, _) = connection::page_courses(&s.doc, page)
            .into_iter()
            .find(|(_, lines)| hits(lines))
            .ok_or("Click a connection line; if there is one, update the connections first")?;
        let name = c.text(key);
        if name.is_empty() {
            return Err(
                "The connection has no potential yet: update the connections of the project".into(),
            );
        }
        self.highlight = Some(Highlight {
            tracked,
            marked: Marked::By(key),
            name: name.to_string(),
        });
        Ok(())
    }

    /// The lines of `page` belonging to what is highlighted, and the colour the user
    /// settings give that kind on `bg` (CON-050).
    pub(crate) fn tracking_preview(
        &self,
        page: ObjectId,
        bg: seized_core::color::Background,
    ) -> (Vec<Shape>, egui::Color32) {
        let color = |t: Tracked| {
            let index = u8::try_from(self.settings.int(t.color_setting())).unwrap_or(1);
            crate::color_ui::color32(index, bg)
        };
        let (Some(h), Some(s)) = (&self.highlight, self.session()) else {
            return (Vec::new(), color(Tracked::Potential));
        };
        if !matches!(
            self.tools.active,
            Tool::Track(_) | Tool::EditPipingRoute { .. }
        ) {
            return (Vec::new(), color(h.tracked));
        }
        let lines: Vec<connection::Segment> = match &h.marked {
            Marked::By(key) => connection::page_courses(&s.doc, page)
                .into_iter()
                .filter(|(c, _)| c.text(key) == h.name)
                .flat_map(|(_, lines)| lines)
                .collect(),
            Marked::Net(ends) => connection::graphical_nets(&s.doc, page)
                .into_iter()
                .filter(|n| n.ends.iter().chain(&n.open).any(|e| ends.contains(e)))
                .flat_map(|n| n.lines)
                .collect(),
        };
        let shapes = lines
            .into_iter()
            .map(|(a, b)| Shape::Line { a, b })
            .collect();
        (shapes, color(h.tracked))
    }

    /// Whether the properties follow the insertion of component `id` (GED-051): always, but
    /// for connection splicers and line connectors as the user setting says.
    pub(crate) fn dialog_after_insert(&self, id: ObjectId) -> bool {
        let splicer = self.session().and_then(|s| s.doc.get(id)).is_some_and(|o| {
            seized_core::function::Function(o)
                .definition_key()
                .contains("/connection_splicer_line_connector/")
        });
        !splicer || self.settings.bool(SPLICER_DIALOG_SETTING)
    }

    /// After a designation set at `connections` by hand (CON-009): with the user setting on,
    /// offer it to the other connections of their net, signal or potential. Those the
    /// numbering scheme's filter leaves out are not offered.
    pub(crate) fn offer_carry_over(&mut self, connections: &[ObjectId], designation: &str) {
        if designation.is_empty() || !self.settings.bool(CARRY_SETTING) {
            return;
        }
        let Some(s) = self.session() else { return };
        // The narrowest group first; a net by its definition point, whether named or not.
        let group = connections
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .flat_map(|o| {
                [
                    (net::NDP_KEY, net::NAME_KEY),
                    (pt::SIGNAL_KEY, pt::SIGNAL_KEY),
                    (pt::NAME_KEY, pt::NAME_KEY),
                ]
                .map(|(key, name)| (key, o.text(key), o.text(name)))
            })
            .find(|(_, value, _)| !value.is_empty());
        let Some((key, value, name)) = group else {
            return;
        };
        let filter = seized_core::connection_numbering::scheme(&self.settings, None)
            .1
            .filter;
        let others: Vec<ObjectId> = connection::connections(&s.doc)
            .filter(|c| c.0.text(key) == value && !connections.contains(&c.0.id))
            .filter(|c| c.0.text(cd::DESIGNATION_KEY) != designation && filter.passes(c.0))
            .map(|c| c.0.id)
            .collect();
        if !others.is_empty() {
            let name = if name.is_empty() {
                self.i18n.tr("Net without name").to_string()
            } else {
                name.to_string()
            };
            self.dialog = Some(Dialog::CarryDesignation {
                designation: designation.to_string(),
                name,
                ids: others,
            });
        }
    }

    /// Carries designation `designation` over to connections `ids` (CON-009), one step.
    pub fn carry_designation(&mut self, ids: &[ObjectId], designation: &str) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let options = s.connections.clone();
        let mut changes = Vec::new();
        let mut doc = s.doc.clone();
        for id in ids {
            let c = seized_core::unplaced::set_data(
                &doc,
                *id,
                &[(
                    cd::DESIGNATION_KEY,
                    Some(Value::Text(designation.to_string())),
                )],
                &options,
            )?;
            // Later connections see the definition points placed for earlier ones.
            for ch in &c {
                if let Change::Insert(o) = ch {
                    doc.insert(o.clone());
                }
            }
            changes.extend(c);
        }
        self.commit_connections("Carry over connection designation", changes)
    }

    /// Deletes potential points (CON-051: deleting a potential removes its placements).
    pub fn delete_potential_points(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let changes: Vec<Change> = ids.iter().map(|id| Change::Remove(*id)).collect();
        let label = self.i18n.tr("Delete potential").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// The properties dialog (CON-049); true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) -> bool {
    let names: Vec<String> = state
        .session()
        .map(|s| {
            let mut v: Vec<String> = s
                .doc
                .of_class(pt::CLASS)
                .map(|o| pt::potential_name(o).to_string())
                .filter(|n| !n.is_empty())
                .collect();
            v.sort();
            v.dedup();
            v
        })
        .unwrap_or_default();
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Potential, "Potential definition"),
            (Tab::Display, "Display"),
            (Tab::Graphic, "Connection graphic"),
        ] {
            ui.selectable_value(&mut d.tab, tab, i.tr(name));
        }
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Potential => potential_tab(ui, i, d, &names),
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
        Tab::Graphic => crate::definition_point_ui::graphic_tab(state, ui, i, &mut d.line),
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_potential_point(d) {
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

/// The Potential definition tab (CON-049).
fn potential_tab(ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog, names: &[String]) {
    egui::Grid::new("potential_point")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Potential name"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.potential).labelled_by(l.id);
                ui.menu_button("…", |ui| {
                    for n in names {
                        if ui.button(n).clicked() {
                            d.potential = n.clone();
                            ui.close();
                        }
                    }
                });
            });
            ui.end_row();
            let l = ui.label(i.tr("Signal name"));
            ui.text_edit_singleline(&mut d.signal).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Potential type"));
            egui::ComboBox::from_id_salt("potential_type")
                .selected_text(format!("{:?}", d.kind))
                .show_ui(ui, |ui| {
                    for k in Potential::ALL {
                        ui.selectable_value(&mut d.kind, *k, format!("{k:?}"));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            for (label, value) in [
                ("Potential value", &mut d.value),
                ("Frequency", &mut d.frequency),
                ("Possible counter potentials", &mut d.counter),
                ("Cross-section / diameter", &mut d.cross_section),
                ("Connection colour / number", &mut d.color),
            ] {
                let l = ui.label(i.tr(label));
                ui.text_edit_singleline(value).labelled_by(l.id);
                ui.end_row();
            }
            let l = ui.label(i.tr("Unit"));
            egui::ComboBox::from_id_salt("potential_cross_unit")
                .selected_text(i.tr(d.cross_unit.name()))
                .show_ui(ui, |ui| {
                    for u in CrossSectionUnit::ALL {
                        ui.selectable_value(&mut d.cross_unit, *u, i.tr(u.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
}

/// The potentials navigator (CON-051): potentials, their signals, their placed points.
/// What the navigator's rows ask for.
enum Ask {
    Properties(ObjectId),
    /// ADR-0112: a net definition point's properties.
    NetProperties(ObjectId),
    /// Place points with this one's potential (CON-051).
    Place(ObjectId),
    GoTo(ObjectId),
    /// Delete these points (a potential's header: all of them).
    Delete(Vec<ObjectId>),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Potentials"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.potential_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Potentials);
    let find = state.potential_nav.find.to_lowercase();
    let doc = &state.session().expect("checked above").doc;
    // Potential → signal ("" for the potential's own points) → points.
    let mut tree: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, Vec<ObjectId>>,
    > = Default::default();
    for o in doc.of_class(pt::CLASS) {
        let p = pt::potential_name(o).to_string();
        if !find.is_empty() && !p.to_lowercase().contains(&find)
            || !state.nav_passes(crate::filter_ui::NavList::Potentials, o)
        {
            continue;
        }
        tree.entry(p)
            .or_default()
            .entry(pt::signal_name(o).to_string())
            .or_default()
            .push(o.id);
    }
    let place = |o: &Object| {
        let x = seized_core::interruption::XrefSettings::default();
        seized_core::interruption::location(doc, o, &state.page_structure, &x)
    };
    let mut ask: Option<Ask> = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (potential, signals) in &tree {
            let all: Vec<ObjectId> = signals.values().flatten().copied().collect();
            let title = if potential.is_empty() {
                i.tr("Without name").to_string()
            } else {
                potential.clone()
            };
            let header = egui::CollapsingHeader::new(&title)
                .id_salt(("potential", potential))
                .default_open(true)
                .show(ui, |ui| {
                    for (signal, points) in signals {
                        let mut row = |ui: &mut egui::Ui, id: ObjectId| {
                            let Some(o) = doc.get(id) else { return };
                            let r = ui
                                .horizontal(|ui| {
                                    crate::nav_list::revision_badge(ui, doc, &i, id);
                                    ui.selectable_label(false, place(o))
                                })
                                .inner;
                            if r.double_clicked() {
                                ask = Some(Ask::Properties(id));
                            }
                            r.context_menu(|ui| {
                                if ui.button(i.tr("Properties")).clicked() {
                                    ask = Some(Ask::Properties(id));
                                    ui.close();
                                }
                                if ui.button(i.tr("Go to (graphic)")).clicked() {
                                    ask = Some(Ask::GoTo(id));
                                    ui.close();
                                }
                                if ui.button(i.tr("Place")).clicked() {
                                    ask = Some(Ask::Place(id));
                                    ui.close();
                                }
                                if let Some(c) =
                                    crate::nav_commands::menu(ui, &i, &[id], false, None)
                                {
                                    ask = Some(Ask::Common(c));
                                }
                            });
                        };
                        if signal.is_empty() {
                            for id in points {
                                row(ui, *id);
                            }
                        } else {
                            egui::CollapsingHeader::new(signal)
                                .id_salt(("signal", potential, signal))
                                .default_open(true)
                                .show(ui, |ui| {
                                    for id in points {
                                        row(ui, *id);
                                    }
                                });
                        }
                    }
                });
            header.header_response.context_menu(|ui| {
                if ui.button(i.tr("Place")).clicked() {
                    ask = all.first().map(|m| Ask::Place(*m));
                    ui.close();
                }
                if ui.button(i.tr("Delete")).clicked() {
                    ask = Some(Ask::Delete(all.clone()));
                    ui.close();
                }
            });
        }
        // CON-051~, ADR-0112: the nets by their definition points.
        let mut nets: Vec<&Object> = doc
            .of_class(seized_core::net::CLASS)
            .filter(|o| {
                find.is_empty()
                    || o.text(seized_core::net::NAME_KEY)
                        .to_lowercase()
                        .contains(&find)
            })
            .collect();
        nets.sort_by(|a, b| {
            a.text(seized_core::net::NAME_KEY)
                .cmp(b.text(seized_core::net::NAME_KEY))
        });
        if !nets.is_empty() {
            egui::CollapsingHeader::new(i.tr("Nets"))
                .id_salt("nets")
                .default_open(true)
                .show(ui, |ui| {
                    for o in nets {
                        let name = o.text(seized_core::net::NAME_KEY);
                        let title = if name.is_empty() {
                            format!("{} ({})", i.tr("Without name"), place(o))
                        } else {
                            format!("{name} ({})", place(o))
                        };
                        let count = seized_core::connection::connections(doc)
                            .filter(|k| k.0.text(seized_core::net::NDP_KEY) == o.id.to_string())
                            .count();
                        let r = ui.selectable_label(false, format!("{title}: {count}"));
                        if r.double_clicked() {
                            ask = Some(Ask::NetProperties(o.id));
                        }
                        r.context_menu(|ui| {
                            if ui.button(i.tr("Properties")).clicked() {
                                ask = Some(Ask::NetProperties(o.id));
                                ui.close();
                            }
                            if ui.button(i.tr("Go to (graphic)")).clicked() {
                                ask = Some(Ask::GoTo(o.id));
                                ui.close();
                            }
                        });
                    }
                });
        }
    });
    let result = match ask {
        Some(Ask::Properties(id)) => {
            state.open_potential_point(id);
            Ok(())
        }
        Some(Ask::NetProperties(id)) => {
            state.open_net_point(id);
            Ok(())
        }
        Some(Ask::GoTo(id)) => state.go_to_element(id),
        Some(Ask::Place(id)) => state.place_potential_like(id),
        Some(Ask::Common(c)) => {
            crate::nav_commands::run(state, c, None);
            Ok(())
        }
        Some(Ask::Delete(ids)) => {
            state.dialog = Some(Dialog::ConfirmDeletePotential { ids });
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = result {
        state.status = e;
    }
}
