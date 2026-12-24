//! Connection numbering in the app (T4.13, ADR-0051; spec NUM-001…019): the settings dialog
//! with its schemes and four tabs, and the commands placing definition points, designating
//! connections (with the preview), aligning and formatting, and deleting.

use eframe::egui;
use seized_core::connection_numbering as cn;
use seized_core::numbering::{Padding, Schemes};
use seized_core::object::ObjectId;
use seized_core::point_logic::Potential;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::state::AppState;

/// The settings dialog's tabs (NUM-005).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Filter,
    Placement,
    Designation,
    Display,
}

/// The connection numbering settings (NUM-005…014): the schemes and the one edited.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsDialog {
    pub schemes: Schemes<cn::Scheme>,
    pub scheme: Option<String>,
    pub tab: Tab,
    /// The format group being edited and its selected element.
    pub group: Option<usize>,
    pub element: Option<usize>,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
}

/// What a numbering command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Place,
    Designate,
    Align,
    Delete,
}

impl Command {
    pub fn title(self) -> &'static str {
        match self {
            Command::Place => "Place connection definition points",
            Command::Designate => "Designate connections",
            Command::Align => "Align and format connection designations",
            Command::Delete => "Delete connection designations",
        }
    }
}

/// A numbering command's dialog (NUM-015, NUM-016, NUM-018, NUM-019), and the preview of
/// designating (NUM-017).
#[derive(Debug, Clone, PartialEq)]
pub struct RunDialog {
    pub command: Command,
    pub scheme: String,
    /// The selection: pages, or connections (both empty: the project).
    pub pages: Vec<ObjectId>,
    pub connections: Vec<ObjectId>,
    pub steps: Vec<cn::Steps>,
    pub overwrite: cn::Overwrite,
    pub unique: cn::Unique,
    pub visibility: cn::Visibility,
    pub mark_manual: bool,
    /// NUM-006, FLU-028: the trades numbered; empty: every one.
    pub trades: Vec<seized_core::trade::Trade>,
    pub preview: bool,
    pub which: cn::Which,
    pub keep_manual: bool,
    pub delete: cn::Delete,
    pub proposals: Option<Vec<cn::Proposal>>,
    pub error: Option<String>,
}

impl AppState {
    pub fn connection_numbering_settings(&self) -> SettingsDialog {
        let (name, _) = cn::scheme(&self.settings, None);
        SettingsDialog {
            schemes: cn::schemes(&self.settings),
            scheme: Some(name),
            tab: Tab::Filter,
            group: None,
            element: None,
            name: String::new(),
            description: String::new(),
            error: None,
        }
    }

    /// Stores the schemes and makes the selected one the project's (NUM-005).
    pub fn save_connection_numbering(&mut self, d: &SettingsDialog) -> Result<(), String> {
        for s in d.schemes.values() {
            if s.value.groups.len() > cn::MAX_GROUPS {
                return Err(format!(
                    "A scheme has at most {} format groups",
                    cn::MAX_GROUPS
                ));
            }
        }
        let text = seized_core::numbering::write_schemes(&d.schemes);
        if text != self.settings.text(cn::SCHEMES_SETTING) {
            self.set_setting(cn::SCHEMES_SETTING, Value::Text(text))?;
        }
        if let Some(name) = &d.scheme
            && *name != self.settings.text(cn::CURRENT_SETTING)
        {
            self.set_setting(cn::CURRENT_SETTING, Value::Text(name.clone()))?;
        }
        Ok(())
    }

    /// What the numbering commands work on (NUM-015): the connections under the selected
    /// connection definition points, else the pages selected, else the project.
    pub fn connection_numbering_scope(&self) -> (Vec<ObjectId>, Vec<ObjectId>) {
        let Some(s) = self.session() else {
            return Default::default();
        };
        let mut connections: Vec<ObjectId> = Vec::new();
        for id in &self.element_selection.ids {
            if let Some(o) = s
                .doc
                .get(*id)
                .filter(|o| o.class == seized_core::definition_point::CLASS)
            {
                for c in seized_core::definition_point::connections_of(&s.doc, o, &s.connections) {
                    if !connections.contains(&c) {
                        connections.push(c);
                    }
                }
            }
        }
        if !connections.is_empty() {
            return (Vec::new(), connections);
        }
        let pages: Vec<ObjectId> = self
            .selection()
            .into_iter()
            .filter(|id| {
                s.doc
                    .get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        (pages, Vec::new())
    }

    pub fn connection_numbering_dialog(&self, command: Command) -> RunDialog {
        let (scheme, value) = cn::scheme(&self.settings, None);
        let (pages, connections) = self.connection_numbering_scope();
        RunDialog {
            command,
            scheme,
            pages,
            connections,
            steps: vec![cn::Steps::default(); value.groups.len()],
            overwrite: cn::Overwrite::All,
            unique: cn::Unique::InProject,
            visibility: cn::Visibility::Keep,
            mark_manual: false,
            trades: Vec::new(),
            preview: true,
            which: cn::Which::All,
            keep_manual: true,
            delete: cn::Delete::Designations,
            proposals: None,
            error: None,
        }
    }

    /// Regenerates the connections (NUM-001: every numbering command starts so) and reads
    /// them with the dialog's scheme.
    fn numbering_input(&mut self, d: &RunDialog) -> Result<(cn::Scheme, cn::Connections), String> {
        self.update_connections(true)?;
        let (_, scheme) = cn::scheme(&self.settings, Some(&d.scheme));
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok((scheme, cn::Connections::of(doc, &self.page_structure)))
    }

    /// The pages the dialog's command covers: the chosen ones, or all; in a working section
    /// those of the section (PRJ-076). A connection belongs to a section when one of its
    /// ends does.
    fn numbering_pages(&self, d: &RunDialog) -> Vec<ObjectId> {
        match &self.section_cache {
            Some(scope) if d.pages.is_empty() => scope.iter().copied().collect(),
            Some(scope) => d
                .pages
                .iter()
                .copied()
                .filter(|p| scope.contains(p))
                .collect(),
            None => d.pages.clone(),
        }
    }

    /// The preview of designating (NUM-016, NUM-017).
    pub fn connection_proposals(&mut self, d: &RunDialog) -> Result<Vec<cn::Proposal>, String> {
        let (scheme, all) = self.numbering_input(d)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let items = cn::selection(
            doc,
            &all,
            &self.numbering_pages(d),
            &d.connections,
            &scheme.filter,
        );
        Ok(cn::designate(
            doc,
            &all,
            &items,
            &scheme,
            &options(d),
            &self.completion(),
        ))
    }

    /// Runs the dialog's command; for designating, writes `proposals` (from the preview) or
    /// works them out. One undoable step besides the connection update before it.
    pub fn run_connection_numbering(
        &mut self,
        d: &RunDialog,
        proposals: Option<&[cn::Proposal]>,
    ) -> Result<String, String> {
        let proposals = match (d.command, proposals) {
            (Command::Designate, None) => Some(self.connection_proposals(d)?),
            (_, p) => p.map(<[cn::Proposal]>::to_vec),
        };
        let (scheme, all) = if d.command == Command::Designate {
            // The preview regenerated already; read again without a second update.
            let (_, scheme) = cn::scheme(&self.settings, Some(&d.scheme));
            let doc = &self.session().ok_or("no project is open")?.doc;
            (scheme, cn::Connections::of(doc, &self.page_structure))
        } else {
            self.numbering_input(d)?
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let items = cn::selection(
            doc,
            &all,
            &self.numbering_pages(d),
            &d.connections,
            &scheme.filter,
        );
        let (changes, messages, summary) = match d.command {
            Command::Place => {
                let p = cn::place(doc, &all, &items, &scheme);
                let n = p.ids.len();
                (
                    p.changes,
                    p.messages,
                    format!("{n} definition point(s) placed"),
                )
            }
            Command::Designate => {
                let proposals = proposals.unwrap_or_default();
                let p = cn::apply(doc, &all, &proposals, &scheme, &options(d));
                let n = proposals.iter().filter(|p| p.new != p.current).count();
                (
                    p.changes,
                    p.messages,
                    format!("{n} connection(s) designated"),
                )
            }
            Command::Align => {
                let c = cn::align_and_format(doc, &items, &scheme, d.which, d.keep_manual);
                let n = c.len();
                (c, Vec::new(), format!("{n} change(s)"))
            }
            Command::Delete => {
                let c = cn::delete(doc, &items, d.delete, d.keep_manual);
                let n = c.len();
                (c, Vec::new(), format!("{n} change(s)"))
            }
        };
        // Definition points of a connection that leads out of the working section.
        let changes = self.within_section(changes);
        for m in messages {
            self.report_error(m);
        }
        if !changes.is_empty() {
            let label = self.i18n.tr(d.command.title()).to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            let options = p.session.connections.clone();
            let pages: std::collections::BTreeSet<ObjectId> = all.pages.iter().copied().collect();
            p.session
                .commit_edit_then(
                    &label,
                    seized_core::command::Edit {
                        user: changes,
                        system: Vec::new(),
                    },
                    |doc| seized_core::connection::update_pages(doc, &pages, &options),
                )
                .map_err(|e| e.to_string())?;
        }
        self.status = summary.clone();
        Ok(summary)
    }
}

fn options(d: &RunDialog) -> cn::Options {
    cn::Options {
        steps: d.steps.clone(),
        overwrite: d.overwrite,
        unique: d.unique,
        visibility: d.visibility,
        mark_manual: d.mark_manual,
        trades: d.trades.clone(),
    }
}

/// A labelled combo box over `choices`.
pub(crate) fn combo<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    label: &str,
    value: &mut T,
    choices: &[(T, &str)],
) {
    ui.horizontal(|ui| combo_row(ui, i, id, label, value, choices));
}

fn combo_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    label: &str,
    value: &mut T,
    choices: &[(T, &str)],
) {
    let l = ui.label(i.tr(label));
    let shown = choices
        .iter()
        .find(|(c, _)| c == value)
        .map_or("", |(_, n)| *n);
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(shown))
        .show_ui(ui, |ui| {
            for (c, n) in choices {
                ui.selectable_value(value, *c, i.tr(n));
            }
        })
        .response
        .labelled_by(l.id);
}

/// The scheme chooser of a command, with "…" to the settings (NUM-005).
fn scheme_field(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) {
    let names: Vec<String> = cn::schemes(&state.settings).keys().cloned().collect();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Settings"));
        egui::ComboBox::from_id_salt("connection_numbering_scheme")
            .selected_text(&d.scheme)
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut d.scheme, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .small_button("…")
            .on_hover_text(i.tr("Connection numbering settings"))
            .clicked()
        {
            state.connection_settings = Some(state.connection_numbering_settings());
        }
    });
    let scope = if !d.connections.is_empty() {
        format!("{} {}", d.connections.len(), i.tr("selected connection(s)"))
    } else if !d.pages.is_empty() {
        format!("{} {}", d.pages.len(), i.tr("selected page(s)"))
    } else {
        i.tr("The whole project").to_string()
    };
    ui.weak(scope);
}

/// A numbering command's dialog; true when it closes.
pub fn run_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) -> bool {
    if d.proposals.is_some() {
        return preview_ui(state, ui, i, d);
    }
    scheme_field(state, ui, i, d);
    ui.separator();
    match d.command {
        Command::Place => {
            ui.label(i.tr(
                "Places definition points as the scheme's Placement tab says; new ones show \"????\" until designated",
            ));
        }
        Command::Designate => designate_options(state, ui, i, d),
        Command::Align => {
            combo(
                ui,
                i,
                "align_which",
                "Definition points",
                &mut d.which,
                &[
                    (cn::Which::All, "All"),
                    (
                        cn::Which::OnlyDesignation,
                        "Only those holding just the designation",
                    ),
                    (
                        cn::Which::TakingDesignation,
                        "Those that may hold the designation",
                    ),
                ],
            );
            ui.checkbox(
                &mut d.keep_manual,
                i.tr("Keep position and format of manually set connections"),
            );
        }
        Command::Delete => {
            for (m, label) in [
                (cn::Delete::Designations, "Only connection designations"),
                (
                    cn::Delete::EmptyPoints,
                    "Only empty connection definition points",
                ),
                (cn::Delete::Both, "Designations and definition points"),
            ] {
                ui.radio_value(&mut d.delete, m, i.tr(label));
            }
            ui.checkbox(&mut d.keep_manual, i.tr("Keep manually set connections"));
        }
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let result = if d.command == Command::Designate && d.preview {
                state.connection_proposals(d).map(|p| {
                    d.proposals = Some(p);
                })
            } else {
                state.run_connection_numbering(d, None).map(|_| ())
            };
            match result {
                Ok(()) => d.proposals.is_none(),
                Err(e) => {
                    d.error = Some(i.tr(&e).to_string());
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The options of designating (NUM-016).
fn designate_options(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) {
    let (_, scheme) = cn::scheme(&state.settings, Some(&d.scheme));
    d.steps.resize(scheme.groups.len(), cn::Steps::default());
    egui::Grid::new("numbering_steps")
        .num_columns(5)
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Format group",
                "Start value",
                "Increment",
                "Subcounter start",
                "Subcounter increment",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (g, steps) in scheme.groups.iter().zip(d.steps.iter_mut()) {
                let l = ui.label(format!("{} – {}", i.tr(&g.group.label()), g.preview()));
                ui.add(egui::DragValue::new(&mut steps.start).range(0..=9_999_999))
                    .labelled_by(l.id);
                ui.add(egui::DragValue::new(&mut steps.increment).range(0..=9_999_999))
                    .labelled_by(l.id);
                ui.add(egui::DragValue::new(&mut steps.sub_start).range(0..=9_999_999))
                    .labelled_by(l.id);
                ui.add(egui::DragValue::new(&mut steps.sub_increment).range(0..=9_999_999))
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    combo(
        ui,
        i,
        "designate_overwrite",
        "Overwrite",
        &mut d.overwrite,
        &[
            (cn::Overwrite::All, "All"),
            (cn::Overwrite::ExceptManual, "All except manually set"),
            (cn::Overwrite::None, "None"),
        ],
    );
    combo(
        ui,
        i,
        "designate_unique",
        "Avoid identical designations",
        &mut d.unique,
        &[
            (cn::Unique::No, "No"),
            (cn::Unique::InSelection, "In the selection"),
            (cn::Unique::InProject, "In the entire project"),
            (cn::Unique::PerResetRange, "Per counter reset range"),
        ],
    );
    combo(
        ui,
        i,
        "designate_visibility",
        "Visibility",
        &mut d.visibility,
        &[
            (cn::Visibility::Keep, "Do not modify"),
            (cn::Visibility::All, "All visible"),
            (
                cn::Visibility::OncePerPageAndExtent,
                "Once per page and extent",
            ),
        ],
    );
    ui.checkbox(&mut d.mark_manual, i.tr("Mark as manually set"));
    trades_row(ui, i, &mut d.trades);
    ui.checkbox(&mut d.preview, i.tr("Preview of result"));
}

/// The preview (NUM-017): source, target, current and new designation (editable, changed
/// ones highlighted); "Keep old connection designation" in a row's context menu.
fn preview_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RunDialog) -> bool {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let c = state.completion();
    let end = |e: Option<seized_core::connection::End>| {
        e.and_then(|e| {
            let f = doc.get(e.function)?;
            let dt = seized_core::device_tag::shown(doc, f, &c);
            let point = f
                .props
                .get(seized_core::symbol::POINT_DESIGNATION, e.point as u16)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string();
            Some(format!("{dt}:{point}"))
        })
        .unwrap_or_default()
    };
    let changed = ui.visuals().warn_fg_color;
    let proposals = d.proposals.as_mut().expect("the preview is shown");
    egui::ScrollArea::vertical()
        .id_salt("connection_preview")
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("connection_preview")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Source",
                        "Target",
                        "Connection designation",
                        "New designation",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for p in proposals.iter_mut() {
                        let conn = doc
                            .get(p.connection)
                            .and_then(seized_core::connection::ConnectionRef::of);
                        ui.label(end(conn.as_ref().and_then(|c| c.source())));
                        ui.label(end(conn.as_ref().and_then(|c| c.target())));
                        let l = ui.label(&p.current);
                        let differs = p.new != p.current;
                        let mut edit = egui::TextEdit::singleline(&mut p.new).desired_width(120.0);
                        if differs {
                            edit = edit.text_color(changed);
                        }
                        let r = ui.add(edit).labelled_by(l.id);
                        r.context_menu(|ui| {
                            if ui.button(i.tr("Keep old connection designation")).clicked() {
                                p.new = p.current.clone();
                                ui.close();
                            }
                        });
                        ui.end_row();
                    }
                });
            if proposals.is_empty() {
                ui.weak(i.tr("No connections to designate"));
            }
        });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Apply")).clicked() {
            let proposals = d.proposals.clone().unwrap_or_default();
            match state.run_connection_numbering(d, Some(&proposals)) {
                Ok(_) => close = true,
                Err(e) => d.error = Some(i.tr(&e).to_string()),
            }
        }
        if ui.button(i.tr("Back")).clicked() {
            d.proposals = None;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    close
}

/// The settings dialog (NUM-005…014); true when it closes.
pub fn settings_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SettingsDialog,
) -> bool {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "connection_scheme",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &[cn::DEFAULT_SCHEME],
    ) {
        let current = d
            .scheme
            .as_ref()
            .and_then(|k| d.schemes.get(k))
            .map(|s| s.value.clone())
            .unwrap_or_default();
        match scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |_| Ok(()),
        ) {
            Ok(_) => {
                d.group = None;
                d.element = None;
            }
            Err(e) => d.error = Some(i.tr(&e).to_string()),
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        for (t, label) in [
            (Tab::Filter, "Filter"),
            (Tab::Placement, "Placement"),
            (Tab::Designation, "Designation"),
            (Tab::Display, "Display"),
        ] {
            ui.selectable_value(&mut d.tab, t, i.tr(label));
        }
    });
    ui.separator();
    // NUM-010: the project's DTs and grouping values to pick from.
    let choices = group_choices(state);
    if let Some(s) = d.scheme.as_ref().and_then(|k| d.schemes.get_mut(k)) {
        let scheme = &mut s.value;
        match d.tab {
            Tab::Filter => filter_tab(ui, i, &mut scheme.filter),
            Tab::Placement => placement_tab(ui, i, &mut scheme.placement),
            Tab::Designation => {
                designation_tab(ui, i, scheme, &mut d.group, &mut d.element, &choices)
            }
            Tab::Display => display_tab(ui, i, &mut scheme.display),
        }
    } else {
        ui.weak(i.tr("Choose a scheme"));
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_connection_numbering(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(i.tr(&e).to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// One entry per line: the lines of `text`, trimmed, without empty ones.
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// An editable list of wildcard patterns, one per line.
fn pattern_list(ui: &mut egui::Ui, i: &I18n, label: &str, list: &mut Vec<String>) {
    let l = ui.label(i.tr(label));
    let mut text = list.join("\n");
    if ui
        .add(
            crate::widgets::multiline(&mut text)
                .desired_rows(4)
                .desired_width(420.0),
        )
        .labelled_by(l.id)
        .changed()
    {
        *list = lines(&text);
    }
}

/// FLU-028: the trades whose connections are numbered, none ticked: all.
fn trades_row(ui: &mut egui::Ui, i: &I18n, trades: &mut Vec<seized_core::trade::Trade>) {
    use seized_core::format::Choice;
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Trades"));
        for t in seized_core::trade::Trade::ALL {
            let mut on = trades.contains(t);
            if ui.checkbox(&mut on, i.tr(t.name())).changed() {
                if on {
                    trades.push(*t);
                } else {
                    trades.retain(|x| x != t);
                }
            }
        }
    });
}

/// The Filter tab (NUM-006).
fn filter_tab(ui: &mut egui::Ui, i: &I18n, f: &mut cn::Filter) {
    ui.label(i.tr("Potential types to number"));
    ui.horizontal_wrapped(|ui| {
        for p in Potential::ALL {
            let name = match p {
                Potential::Undefined => "undefined".to_string(),
                other => format!("{other:?}"),
            };
            let mut on = !f.excluded_potentials.contains(p);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    f.excluded_potentials.retain(|x| x != p);
                } else {
                    f.excluded_potentials.push(*p);
                }
            }
        }
    });
    pattern_list(
        ui,
        i,
        "Connection function definitions not numbered (one per line, * and ? allowed)",
        &mut f.excluded_definitions,
    );
    trades_row(ui, i, &mut f.trades);
}

/// The Placement tab (NUM-007).
fn placement_tab(ui: &mut egui::Ui, i: &I18n, p: &mut cn::Placement) {
    ui.label(i.tr("Number of placements"));
    for m in cn::PlaceMode::ALL {
        ui.radio_value(&mut p.mode, m, i.tr(m.label()));
    }
    ui.checkbox(&mut p.align, i.tr("Align placements with each other"));
    let mut variant = p.variant.clone().unwrap_or_default();
    let l = ui.label(i.tr("Variant"));
    egui::ComboBox::from_id_salt("placement_variant")
        .selected_text(if variant.is_empty() {
            i.tr("Matching the line").to_string()
        } else {
            variant.clone()
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut variant, String::new(), i.tr("Matching the line"));
            for v in ["A", "B"] {
                ui.selectable_value(&mut variant, v.to_string(), v);
            }
        })
        .response
        .labelled_by(l.id);
    p.variant = (!variant.is_empty()).then_some(variant);
}

/// The Display tab (NUM-009).
fn display_tab(ui: &mut egui::Ui, i: &I18n, d: &mut cn::Display) {
    ui.checkbox(&mut d.use_default, i.tr("Use default"))
        .on_hover_text(
            i.tr("Automatic definition points take the arrangement of those placed by hand"),
        );
    ui.add_enabled_ui(!d.use_default, |ui| {
        egui::Grid::new("display_tab")
            .num_columns(2)
            .show(ui, |ui| {
                let l = ui.label(i.tr("Horizontal distance from vertical sections"));
                ui.add(
                    egui::DragValue::new(&mut d.horizontal)
                        .range(-50.0..=50.0)
                        .suffix(" mm"),
                )
                .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Vertical distance from horizontal sections"));
                ui.add(
                    egui::DragValue::new(&mut d.vertical)
                        .range(-50.0..=50.0)
                        .suffix(" mm"),
                )
                .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Alignment"));
                ui.add(egui::DragValue::new(&mut d.align).range(0..=11))
                    .labelled_by(l.id);
                ui.end_row();
                let mut sized = d.size.is_some();
                ui.checkbox(&mut sized, i.tr("Text height"));
                let mut size = d.size.unwrap_or(2.5);
                ui.add_enabled(
                    sized,
                    egui::DragValue::new(&mut size)
                        .range(0.5..=20.0)
                        .suffix(" mm"),
                );
                d.size = sized.then_some(size);
                ui.end_row();
            });
    });
}

/// The Designation tab (NUM-008, NUM-010…014): the format groups in order, the selected
/// one's editor, and the net extension.
fn designation_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    s: &mut cn::Scheme,
    selected: &mut Option<usize>,
    element: &mut Option<usize>,
    choices: &GroupChoices,
) {
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                s.groups.len() < cn::MAX_GROUPS,
                egui::Button::new(i.tr("New format group")),
            )
            .clicked()
        {
            s.groups.push(cn::FormatGroup::default());
            *selected = Some(s.groups.len() - 1);
            *element = None;
        }
        if ui
            .add_enabled(
                selected.is_some(),
                egui::Button::new(i.tr("Delete format group")),
            )
            .clicked()
            && let Some(k) = selected.take()
            && k < s.groups.len()
        {
            s.groups.remove(k);
        }
        if ui
            .add_enabled(
                selected.is_some_and(|k| k > 0),
                egui::Button::new(i.tr("Up")),
            )
            .clicked()
            && let Some(k) = *selected
        {
            s.groups.swap(k, k - 1);
            *selected = Some(k - 1);
        }
        if ui
            .add_enabled(
                selected.is_some_and(|k| k + 1 < s.groups.len()),
                egui::Button::new(i.tr("Down")),
            )
            .clicked()
            && let Some(k) = *selected
        {
            s.groups.swap(k, k + 1);
            *selected = Some(k + 1);
        }
    });
    egui::Grid::new("format_groups")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for h in ["Connection group", "Extent", "Format"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, g) in s.groups.iter().enumerate() {
                if ui
                    .selectable_label(*selected == Some(k), i.tr(&g.group.label()))
                    .clicked()
                {
                    *selected = Some(k);
                    *element = None;
                }
                ui.label(i.tr(g.extent.label()));
                ui.monospace(g.preview());
                ui.end_row();
            }
        });
    if s.groups
        .first()
        .is_some_and(|g| g.group == cn::Group::General)
        && s.groups.len() > 1
    {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            i.tr("General connections first takes every connection"),
        );
    }
    if let Some(g) = selected.and_then(|k| s.groups.get_mut(k)) {
        ui.separator();
        group_editor(ui, i, g, element, choices);
    }
    ui.separator();
    pattern_list(
        ui,
        i,
        "Net extension: function definitions that do not end a net (one per line, * and ? allowed)",
        &mut s.net_extension,
    );
}

/// The kind of a connection group, for the editor's choice.
fn group_kind(g: &cn::Group) -> usize {
    match g {
        cn::Group::General => 0,
        cn::Group::Plc => 1,
        cn::Group::PlcIo => 2,
        cn::Group::Terminal => 3,
        cn::Group::Busbar => 4,
        cn::Group::Device(_) => 5,
        cn::Group::Grouping(_) => 6,
        cn::Group::Definition(_) => 7,
    }
}

const GROUP_KINDS: [&str; 8] = [
    "General connections",
    "Connections attached to PLC",
    "Connections attached to PLC inputs and outputs",
    "Connections attached to terminals",
    "Connections attached to busbars",
    "Device…",
    "Grouping…",
    "Function definition…",
];

/// The format group editor (NUM-010…013).
/// What a device or grouping format group picks from (NUM-010): the project's devices as
/// (full DT, displayed DT) and the grouping values in use.
pub struct GroupChoices {
    pub devices: Vec<(String, String)>,
    pub groupings: Vec<String>,
}

fn group_choices(state: &AppState) -> GroupChoices {
    let Some(s) = state.session() else {
        return GroupChoices {
            devices: Vec::new(),
            groupings: Vec::new(),
        };
    };
    let c = state.completion();
    let mut devices: Vec<(String, String)> = s
        .doc
        .of_class(seized_core::function::CLASS)
        .map(|o| {
            (
                seized_core::function::Function(o).device_tag(&c.syntax),
                seized_core::device_tag::shown(&s.doc, o, &c),
            )
        })
        .filter(|(full, _)| !full.is_empty())
        .collect();
    devices.sort_by(|a, b| {
        seized_core::page::NaturalKey::new(&a.0).cmp(&seized_core::page::NaturalKey::new(&b.0))
    });
    devices.dedup_by(|a, b| a.0 == b.0);
    let mut groupings: Vec<String> = s
        .doc
        .of_class(seized_core::connection::CLASS)
        .map(|o| o.text(cn::GROUPING_KEY).to_string())
        .filter(|v| !v.is_empty())
        .collect();
    groupings.sort();
    groupings.dedup();
    GroupChoices { devices, groupings }
}

fn group_editor(
    ui: &mut egui::Ui,
    i: &I18n,
    g: &mut cn::FormatGroup,
    element: &mut Option<usize>,
    choices: &GroupChoices,
) {
    egui::Grid::new("format_group")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Connection group"));
            let mut kind = group_kind(&g.group);
            egui::ComboBox::from_id_salt("group_kind")
                .selected_text(i.tr(GROUP_KINDS[kind]))
                .show_ui(ui, |ui| {
                    for (k, label) in GROUP_KINDS.iter().enumerate() {
                        ui.selectable_value(&mut kind, k, i.tr(label));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let mut value = match &g.group {
                cn::Group::Device(v) | cn::Group::Grouping(v) | cn::Group::Definition(v) => {
                    v.clone()
                }
                _ => String::new(),
            };
            if kind >= 5 {
                let l = ui.label(i.tr("Value"));
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut value).labelled_by(l.id);
                    // NUM-010: pick a device (full and displayed DT) or a grouping value.
                    let list: Vec<(String, String)> = match kind {
                        5 => choices
                            .devices
                            .iter()
                            .map(|(full, shown)| (full.clone(), format!("{full}  ({shown})")))
                            .collect(),
                        6 => choices
                            .groupings
                            .iter()
                            .map(|v| (v.clone(), v.clone()))
                            .collect(),
                        _ => Vec::new(),
                    };
                    if !list.is_empty() {
                        ui.menu_button("…", |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .show(ui, |ui| {
                                    for (v, label) in &list {
                                        if ui.button(label).clicked() {
                                            value = v.clone();
                                            ui.close();
                                        }
                                    }
                                });
                        });
                    }
                });
                ui.end_row();
            }
            g.group = match kind {
                1 => cn::Group::Plc,
                2 => cn::Group::PlcIo,
                3 => cn::Group::Terminal,
                4 => cn::Group::Busbar,
                5 => cn::Group::Device(value),
                6 => cn::Group::Grouping(value),
                7 => cn::Group::Definition(value),
                _ => cn::Group::General,
            };
            let l = ui.label(i.tr("Extent"));
            egui::ComboBox::from_id_salt("group_extent")
                .selected_text(i.tr(g.extent.label()))
                .show_ui(ui, |ui| {
                    for e in cn::Extent::ALL {
                        ui.selectable_value(&mut g.extent, e, i.tr(e.label()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    ui.checkbox(
        &mut g.overwrite_terminals,
        i.tr("Overwrite terminal designations with the connection designation"),
    );
    ui.checkbox(
        &mut g.overwrite_interruption_points,
        i.tr("Overwrite interruption point designations with the connection designation"),
    );
    ui.checkbox(
        &mut g.overwrite_bundle_points,
        i.tr("Overwrite bundle connection point designations with the connection designation"),
    );
    ui.horizontal(|ui| {
        ui.menu_button(i.tr("Add"), |ui| {
            let pad = Padding::default();
            let add: Vec<(&str, cn::Element)> = vec![
                (
                    "Connection property",
                    cn::Element::Property {
                        owner: cn::Owner::Connection,
                        key: seized_core::connection_data::COLOR_KEY.into(),
                        padding: pad,
                        suppress_empty: false,
                        individual: false,
                    },
                ),
                (
                    "Source function property",
                    cn::Element::Property {
                        owner: cn::Owner::SourceFunction,
                        key: seized_core::identifier::Block::Device.key().into(),
                        padding: pad,
                        suppress_empty: false,
                        individual: false,
                    },
                ),
                (
                    "Target function property",
                    cn::Element::Property {
                        owner: cn::Owner::TargetFunction,
                        key: seized_core::identifier::Block::Device.key().into(),
                        padding: pad,
                        suppress_empty: false,
                        individual: false,
                    },
                ),
                (
                    "Piping data",
                    cn::Element::Property {
                        owner: cn::Owner::Piping,
                        key: seized_core::piping::NAME_KEY.into(),
                        padding: pad,
                        suppress_empty: false,
                        individual: false,
                    },
                ),
                (
                    "Page",
                    cn::Element::Page {
                        origin: cn::Origin::Source,
                        individual: false,
                    },
                ),
                (
                    "Column",
                    cn::Element::Column {
                        origin: cn::Origin::Source,
                        padding: pad,
                        individual: false,
                    },
                ),
                (
                    "Row",
                    cn::Element::Row {
                        origin: cn::Origin::Source,
                        padding: pad,
                        individual: false,
                    },
                ),
                ("Counter", cn::Element::Counter(cn::Counter::default())),
                (
                    "Subcounter",
                    cn::Element::Counter(cn::Counter {
                        subcounter: true,
                        ..cn::Counter::default()
                    }),
                ),
                (
                    "Line size (ISO 1219-2)",
                    cn::Element::LineSize { individual: true },
                ),
                ("Separator", cn::Element::Separator { text: ".".into() }),
            ];
            for (label, e) in add {
                if ui.button(i.tr(label)).clicked() {
                    g.elements.push(e);
                    *element = Some(g.elements.len() - 1);
                    ui.close();
                }
            }
        });
        if ui
            .add_enabled(element.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(k) = element.take()
            && k < g.elements.len()
        {
            g.elements.remove(k);
        }
        if ui
            .add_enabled(
                element.is_some_and(|k| k > 0),
                egui::Button::new(i.tr("Up")),
            )
            .clicked()
            && let Some(k) = *element
        {
            g.elements.swap(k, k - 1);
            *element = Some(k - 1);
        }
        if ui
            .add_enabled(
                element.is_some_and(|k| k + 1 < g.elements.len()),
                egui::Button::new(i.tr("Down")),
            )
            .clicked()
            && let Some(k) = *element
        {
            g.elements.swap(k, k + 1);
            *element = Some(k + 1);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (k, e) in g.elements.iter().enumerate() {
            if ui
                .selectable_label(*element == Some(k), e.letter())
                .clicked()
            {
                *element = Some(k);
            }
        }
    });
    if let Some(e) = element.and_then(|k| g.elements.get_mut(k)) {
        element_editor(ui, i, e);
    }
    ui.horizontal(|ui| {
        ui.label(i.tr("Preview"));
        ui.monospace(g.preview());
    });
}

fn padding_editor(ui: &mut egui::Ui, i: &I18n, p: &mut Padding) {
    let l = ui.label(i.tr("Minimum digits"));
    ui.add(egui::DragValue::new(&mut p.digits).range(0..=9))
        .labelled_by(l.id);
    let l = ui.label(i.tr("Filler"));
    let mut text = p.filler.to_string();
    if ui
        .add(egui::TextEdit::singleline(&mut text).desired_width(20.0))
        .labelled_by(l.id)
        .changed()
        && let Some(c) = text.chars().last()
    {
        p.filler = c;
    }
}

fn origin_editor(ui: &mut egui::Ui, i: &I18n, o: &mut cn::Origin) {
    ui.radio_value(o, cn::Origin::Source, i.tr("From source"));
    ui.radio_value(o, cn::Origin::Target, i.tr("From target"));
}

/// The selected element's settings (NUM-011, NUM-012, NUM-013).
fn element_editor(ui: &mut egui::Ui, i: &I18n, e: &mut cn::Element) {
    match e {
        cn::Element::Property {
            key,
            padding,
            suppress_empty,
            individual,
            ..
        } => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Property"));
                ui.text_edit_singleline(key).labelled_by(l.id);
            });
            ui.horizontal(|ui| padding_editor(ui, i, padding));
            ui.checkbox(
                suppress_empty,
                i.tr("Suppress empty, with the separator after it"),
            );
            ui.checkbox(individual, i.tr("Show data of individual connections"));
        }
        cn::Element::LineSize { individual } => {
            ui.checkbox(individual, i.tr("Show data of individual connections"));
        }
        cn::Element::Page { origin, individual } => {
            ui.horizontal(|ui| origin_editor(ui, i, origin));
            ui.checkbox(individual, i.tr("Show data of individual connections"));
        }
        cn::Element::Column {
            origin,
            padding,
            individual,
        }
        | cn::Element::Row {
            origin,
            padding,
            individual,
        } => {
            ui.horizontal(|ui| origin_editor(ui, i, origin));
            ui.horizontal(|ui| padding_editor(ui, i, padding));
            ui.checkbox(individual, i.tr("Show data of individual connections"));
        }
        cn::Element::Counter(c) => counter_editor(ui, i, c),
        cn::Element::Separator { text } => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Characters"));
                ui.text_edit_singleline(text).labelled_by(l.id);
            });
        }
    }
}

/// The counter and subcounter element (NUM-012) with its reset range (NUM-013).
fn counter_editor(ui: &mut egui::Ui, i: &I18n, c: &mut cn::Counter) {
    ui.horizontal(|ui| padding_editor(ui, i, &mut c.padding));
    ui.checkbox(&mut c.subcounter, i.tr("Counter is a subcounter"));
    if c.subcounter {
        ui.horizontal(|ui| {
            ui.label(i.tr("Range of the subcounter"));
            ui.radio_value(&mut c.per_net, false, i.tr("Individual connection"));
            ui.radio_value(&mut c.per_net, true, i.tr("Net"));
        });
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Reserved numbers per page"));
            ui.add(egui::DragValue::new(&mut c.reserved).range(0..=1_000_000))
                .labelled_by(l.id);
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("Direction"));
            ui.radio_value(
                &mut c.direction,
                cn::Direction::PlotFrame,
                i.tr("Per plot frame"),
            );
            ui.radio_value(&mut c.direction, cn::Direction::Rows, i.tr("By row"));
            ui.radio_value(&mut c.direction, cn::Direction::Columns, i.tr("By column"));
        });
        ui.checkbox(&mut c.by_devices, i.tr("Number by devices"));
        let mut reset = c.reset.is_some();
        ui.checkbox(&mut reset, i.tr("Reset per structure or page"));
        if reset {
            let r = c.reset.get_or_insert_with(Default::default);
            ui.horizontal_wrapped(|ui| {
                for b in seized_core::identifier::Block::ALL
                    .iter()
                    .filter(|b| **b != seized_core::identifier::Block::Device)
                {
                    let key = b.key().to_string();
                    let mut on = r.blocks.contains(&key);
                    if ui.checkbox(&mut on, i.tr(b.label())).changed() {
                        if on {
                            r.blocks.push(key);
                        } else {
                            r.blocks.retain(|x| *x != key);
                        }
                    }
                }
                ui.checkbox(&mut r.page, i.tr("Page"));
                ui.checkbox(&mut r.subpage, i.tr("Subpage"));
                ui.checkbox(&mut r.path, i.tr("Schematic path"));
            });
            // NUM-013: a block counted to its first n sub-identifiers (0: not used).
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Sub-identifiers"));
                for b in seized_core::identifier::Block::ALL
                    .iter()
                    .filter(|b| **b != seized_core::identifier::Block::Device)
                {
                    let key = b.key().to_string();
                    let mut levels = r
                        .sub_identifiers
                        .iter()
                        .find(|(k, _)| *k == key)
                        .map_or(0, |(_, n)| *n);
                    let l = ui.label(i.tr(b.label()));
                    if ui
                        .add(egui::DragValue::new(&mut levels).range(0..=9))
                        .labelled_by(l.id)
                        .changed()
                    {
                        r.sub_identifiers.retain(|(k, _)| *k != key);
                        if levels > 0 {
                            r.sub_identifiers.push((key, levels));
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut r.from_target, false, i.tr("Source functions"));
                ui.radio_value(&mut r.from_target, true, i.tr("Target functions"));
            });
        } else {
            c.reset = None;
        }
    }
    let mut alphanumeric = !c.alphabet.is_empty();
    if ui
        .checkbox(&mut alphanumeric, i.tr("Alphanumeric counter"))
        .changed()
    {
        c.alphabet = if alphanumeric {
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ".into()
        } else {
            String::new()
        };
    }
    if alphanumeric {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Alphabet"));
            ui.text_edit_singleline(&mut c.alphabet).labelled_by(l.id);
        });
    }
    ui.checkbox(&mut c.suppress_first, i.tr("Suppress first counter"));
    ui.add_enabled(
        c.suppress_first,
        egui::Checkbox::new(
            &mut c.suppress_separator,
            i.tr("Including previous separator"),
        ),
    );
}

/// The settings window, while open.
pub fn settings_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.connection_settings.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Connection numbering"))
        .open(&mut open)
        .default_width(640.0)
        .show(ctx, |ui| {
            close = settings_ui(state, ui, &i, &mut d);
        });
    if open && !close {
        state.connection_settings = Some(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::connection_data::DESIGNATION_KEY;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    /// A project with page 1 holding `n` columns of two coils: `n` connections.
    pub(crate) fn columns(s: &mut AppState, dir: &std::path::Path, n: usize) {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        for k in 0..n {
            let x = 40.0 + 40.0 * k as f64;
            for y in [200.0, 160.0] {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
        }
        s.update_connections(true).unwrap();
    }

    fn designations(s: &AppState) -> Vec<String> {
        let doc = &s.session().unwrap().doc;
        let mut v: Vec<String> = seized_core::connection::connections(doc)
            .map(|c| c.0.text(DESIGNATION_KEY).to_string())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn place_designate_align_and_delete_from_the_app() {
        // NUM-001 acceptance through the commands: placed points show "????", designating
        // names the connections, deleting removes the names.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        columns(&mut s, tmp.path(), 3);
        assert_eq!(
            seized_core::connection::connections(&s.session().unwrap().doc).count(),
            3
        );
        let place = s.connection_numbering_dialog(Command::Place);
        assert_eq!(place.pages.len(), 1, "the page selected");
        s.run_connection_numbering(&place, None).unwrap();
        let points = |s: &AppState| {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::definition_point::CLASS)
                .map(|o| o.text(DESIGNATION_KEY).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(points(&s), ["????"; 3]);
        let mut designate = s.connection_numbering_dialog(Command::Designate);
        designate.steps = vec![cn::Steps {
            start: 10,
            increment: 10,
            ..cn::Steps::default()
        }];
        let p = s.connection_proposals(&designate).unwrap();
        assert_eq!(p.len(), 3);
        s.run_connection_numbering(&designate, Some(&p)).unwrap();
        assert_eq!(designations(&s), ["10", "20", "30"]);
        let align = s.connection_numbering_dialog(Command::Align);
        s.run_connection_numbering(&align, None).unwrap();
        let mut delete = s.connection_numbering_dialog(Command::Delete);
        delete.delete = cn::Delete::Both;
        s.run_connection_numbering(&delete, None).unwrap();
        assert!(points(&s).is_empty());
        assert_eq!(designations(&s), ["", "", ""]);
    }

    #[test]
    fn schemes_are_kept_in_the_project() {
        // NUM-005 acceptance: a new scheme and its values persist; NUM-008: up to 20 groups.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.connection_numbering_settings();
        d.name = "Potentials".into();
        let current = d.schemes[cn::DEFAULT_SCHEME].value.clone();
        scheme_action(
            &s,
            crate::numbering_ui::SchemeAsk::New,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |_| Ok(()),
        )
        .unwrap();
        let sc = &mut d.schemes.get_mut("Potentials").unwrap().value;
        sc.groups[0].extent = cn::Extent::Potential;
        sc.placement.mode = cn::PlaceMode::EverySection;
        sc.filter.excluded_potentials = vec![Potential::PE];
        s.save_connection_numbering(&d).unwrap();
        let back = s.connection_numbering_settings();
        assert_eq!(
            back.scheme.as_deref(),
            Some("Potentials"),
            "the project's now"
        );
        assert_eq!(
            back.schemes["Potentials"].value,
            d.schemes["Potentials"].value
        );
        let mut many = back.clone();
        many.schemes.get_mut("Potentials").unwrap().value.groups =
            vec![cn::FormatGroup::default(); cn::MAX_GROUPS + 1];
        assert!(s.save_connection_numbering(&many).is_err());
    }
}
