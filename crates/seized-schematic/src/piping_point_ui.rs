//! The properties of a piping definition point (PRE-046, ADR-0114): the Piping definition tab
//! with the choosers of pipe class, substance, state and diameter, how the point is displayed
//! and how the lines of its piping are drawn.

use eframe::egui;
use seized_core::command::Change;
use seized_core::connection_data::{self as cd, CrossSectionUnit};
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::piping;
use seized_core::segment_template as st;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The dialog of one definition point.
#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    pub id: ObjectId,
    pub name: String,
    pub pipe_class: String,
    pub substance: String,
    pub substance_state: String,
    pub diameter: String,
    pub unit: CrossSectionUnit,
    /// Turns the flow of the piping round (PRE-047).
    pub exchange: bool,
    pub display: Option<crate::arrangement_ui::Display>,
    pub line: crate::definition_point_ui::LineFormat,
    pub tab: Tab,
    /// The diameters of the parts database, once they were asked for.
    pub diameters: Option<Vec<(String, Option<CrossSectionUnit>)>>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Definition,
    Display,
    Graphic,
}

impl AppState {
    /// Opens the properties of piping definition point `id`.
    pub fn open_piping_point(&mut self, id: ObjectId) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.doc.get(id).filter(|o| piping::is(o)) else {
            return;
        };
        let text = |k: &str| o.text(k).to_string();
        let new_unit = CrossSectionUnit::parse(&self.settings.text(piping::DIAMETER_UNIT_SETTING))
            .unwrap_or(CrossSectionUnit::Mm);
        let d = PointDialog {
            id,
            name: text(piping::NAME_KEY),
            pipe_class: text(piping::PIPE_CLASS_KEY),
            substance: text(piping::SUBSTANCE_KEY),
            substance_state: text(piping::STATE_KEY),
            diameter: text(cd::CROSS_SECTION_KEY),
            unit: o
                .get(cd::CROSS_SECTION_UNIT_KEY)
                .and_then(Value::as_int)
                .map_or(new_unit, CrossSectionUnit::from_code),
            exchange: matches!(o.get(piping::EXCHANGE_KEY), Some(Value::Bool(true))),
            display: self.component_display(o),
            line: crate::definition_point_ui::LineFormat::of(o),
            tab: Tab::default(),
            diameters: None,
            error: None,
        };
        self.dialog = Some(Dialog::PipingPoint(Box::new(d)));
    }

    pub(crate) fn apply_piping_point(&mut self, d: &PointDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("the point is gone")?;
        let page = o.parent.ok_or("the point is not placed")?;
        let text = |t: &str| (!t.trim().is_empty()).then(|| Value::Text(t.trim().to_string()));
        let mut set: Vec<(&str, Option<Value>)> = vec![
            (piping::NAME_KEY, text(&d.name)),
            (piping::PIPE_CLASS_KEY, text(&d.pipe_class)),
            (piping::SUBSTANCE_KEY, text(&d.substance)),
            (piping::STATE_KEY, text(&d.substance_state)),
            (cd::CROSS_SECTION_KEY, text(&d.diameter)),
            (
                cd::CROSS_SECTION_UNIT_KEY,
                text(&d.diameter).map(|_| Value::Int(d.unit.code())),
            ),
            (
                piping::EXCHANGE_KEY,
                d.exchange.then_some(Value::Bool(true)),
            ),
        ];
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
        let label = self.i18n.tr("Piping definition point").to_string();
        self.commit_on_page(page, label.clone(), changes)?;
        self.update_pipings(&label)
    }

    /// The names of the project's templates of `kind`, for a chooser.
    fn template_names(&self, kind: st::Kind) -> Vec<String> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let mut names: Vec<String> = st::templates(&s.doc)
            .into_iter()
            .filter(|t| st::kind(t) == kind)
            .map(|t| t.text(st::NAME_KEY).to_string())
            .collect();
        names.sort();
        names
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) -> bool {
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Definition, "Piping definition"),
            (Tab::Display, "Display"),
            (Tab::Graphic, "Connection graphic"),
        ] {
            ui.selectable_value(&mut d.tab, tab, i.tr(name));
        }
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Definition => definition_tab(state, ui, i, d),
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
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_piping_point(d) {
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

/// A text field with a button listing `offered`.
fn chooser(ui: &mut egui::Ui, i: &I18n, label: &str, value: &mut String, offered: &[String]) {
    let l = ui.label(i.tr(label));
    ui.horizontal(|ui| {
        ui.text_edit_singleline(value).labelled_by(l.id);
        ui.add_enabled_ui(!offered.is_empty(), |ui| {
            ui.menu_button("…", |ui| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for n in offered {
                            if ui.button(n).clicked() {
                                *value = n.clone();
                                ui.close();
                            }
                        }
                    });
            });
        });
    });
    ui.end_row();
}

fn definition_tab(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) {
    let classes = state.template_names(st::Kind::PipeClass);
    let substances = state.template_names(st::Kind::Substance);
    let (planned, directed, states) = match state.session() {
        Some(s) => {
            let o = s.doc.get(d.id);
            let planned = o
                .and_then(|o| ObjectId::parse(o.text(piping::PLANNING_OBJECT_KEY)))
                .and_then(|id| s.doc.get(id))
                .map(|seg| seized_core::segments::full_designation(&s.doc, seg));
            (
                planned,
                o.is_some_and(|o| piping::is_directed_by_plan(&s.doc, o)),
                piping::states_of(&s.doc, d.substance.trim()),
            )
        }
        None => (None, false, Vec::new()),
    };
    egui::Grid::new("piping_point")
        .num_columns(2)
        .show(ui, |ui| {
            if let Some(name) = planned {
                ui.label(i.tr("Piping planning object"));
                ui.label(name);
                ui.end_row();
            }
            let l = ui.label(i.tr("Piping name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            chooser(ui, i, "Pipe class", &mut d.pipe_class, &classes);
            chooser(ui, i, "Substance", &mut d.substance, &substances);
            chooser(ui, i, "State", &mut d.substance_state, &states);
            let l = ui.label(i.tr("Cross-section / diameter"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.diameter).labelled_by(l.id);
                ui.menu_button("…", |ui| {
                    let offered = d.diameters.get_or_insert_with(|| {
                        state
                            .parts_database()
                            .map(|db| piping::part_diameters(&db.session.doc))
                            .unwrap_or_default()
                    });
                    if offered.is_empty() {
                        ui.weak(i.tr("The parts database holds no diameters"));
                    }
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (text, unit) in offered.iter() {
                                let shown = match unit {
                                    Some(u) => format!("{text} {}", i.tr(u.name())),
                                    None => text.clone(),
                                };
                                if ui.button(shown).clicked() {
                                    d.diameter = text.clone();
                                    if let Some(u) = unit {
                                        d.unit = *u;
                                    }
                                    ui.close();
                                }
                            }
                        });
                })
                .response
                .on_hover_text(i.tr("The diameters of the parts in the parts database"));
            });
            ui.end_row();
            let l = ui.label(i.tr("Unit"));
            egui::ComboBox::from_id_salt("piping_unit")
                .selected_text(i.tr(d.unit.name()))
                .show_ui(ui, |ui| {
                    for u in CrossSectionUnit::ALL {
                        ui.selectable_value(&mut d.unit, *u, i.tr(u.name()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    // PRE-047: where the planning object says source and target, they are exchanged there.
    ui.add_enabled(
        !directed,
        egui::Checkbox::new(&mut d.exchange, i.tr("Exchange source and target")),
    )
    .on_disabled_hover_text(
        i.tr("The piping planning object gives source and target: exchange them there"),
    );
}
