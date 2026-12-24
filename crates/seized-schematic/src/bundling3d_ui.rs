//! Bundling routed connections (T14.10, ADR-0243; spec RTE-031, RTE-032): the list of
//! bundling schemes with the general settings, a scheme's filter, sorting and new-bundle
//! criteria, and the preview of the numbers.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin, SchemeSet};
use seized_core::value::Value;
use seized_core::wire_bundles::{self as wb, Side};

use crate::filter_ui::{Choice, FilterTarget, NavList, choice_label, criteria_tree};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::{SchemeTarget, run_scheme_cmd, scheme_bar};

/// The user's list of bundling schemes: one value of one scheme of this group.
const LIST_GROUP: &str = "routing3d.bundling_schemes";
const LIST_SCHEME: &str = "Bundling schemes";
const PREVIEW_TABLE: &str = "bundle_preview";
const FILTERS: FilterTarget = FilterTarget::Nav(NavList::Connections);
const SIDES: [(Side, &str); 3] = [
    (Side::Source, "Source"),
    (Side::Target, "Target"),
    (Side::Connection, "Connection"),
];

/// A line of the dialog's list: a bundling scheme by the names of its parts (RTE-032).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The filter scheme of the connections; empty: all connections.
    #[serde(default)]
    pub filter_scheme: String,
    /// The schemes of sorting and of new-bundle criteria; empty: none.
    #[serde(default)]
    pub sorting_scheme: String,
    #[serde(default)]
    pub change_scheme: String,
}

/// Which criteria schemes: what is put together, or what starts a new bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sorting,
    Change,
}

impl Kind {
    fn group(self) -> &'static str {
        match self {
            Kind::Sorting => "routing3d.bundle_sorting",
            Kind::Change => "routing3d.bundle_change",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Sorting => "Sorting",
            Kind::Change => "New bundle if property value has changed",
        }
    }

    fn of(self, l: &mut Line) -> &mut String {
        match self {
            Kind::Sorting => &mut l.sorting_scheme,
            Kind::Change => &mut l.change_scheme,
        }
    }
}

#[derive(Debug, Default)]
pub struct BundlingUi {
    /// The connections the dialog was opened on, while it is open.
    ids: Option<Vec<ObjectId>>,
    lines: Vec<Line>,
    selected: BTreeSet<usize>,
    settings: wb::Settings,
    entire_project: bool,
    /// OK writes the numbers without showing them first.
    without_preview: bool,
    detail: Option<(usize, Line)>,
    criteria: Option<CriteriaDialog>,
    preview: Option<Vec<wb::Row>>,
    sort: crate::table::Sort,
}

/// The dialog of a sorting or new-bundle scheme.
#[derive(Debug)]
struct CriteriaDialog {
    kind: Kind,
    set: SchemeSet,
    scheme: String,
    /// The name typed for New and Copy.
    name: String,
    criteria: Vec<wb::Criterion>,
    find: String,
    error: Option<String>,
}

/// What the list's toolbar does with the selected lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Move {
    New,
    Delete,
    First,
    Up,
    Down,
    Last,
    Swap,
}

/// Does `m` with the lines `selected` of `lines`; the selection goes along.
fn rearrange(lines: &mut Vec<Line>, selected: &mut BTreeSet<usize>, m: Move, new: &str) {
    let chosen: Vec<usize> = selected.iter().copied().collect();
    match m {
        Move::New => {
            let free = (1..).map(|n| format!("{new} {n}"));
            let mut free = free.filter(|n| lines.iter().all(|l| l.name != *n));
            lines.push(Line {
                name: free.next().unwrap_or_default(),
                ..Line::default()
            });
            *selected = [lines.len() - 1].into();
        }
        Move::Delete => {
            for k in chosen.into_iter().rev() {
                lines.remove(k);
            }
            selected.clear();
        }
        Move::First | Move::Last => {
            let mut taken: Vec<Line> = chosen.iter().rev().map(|k| lines.remove(*k)).collect();
            taken.reverse();
            let n = taken.len();
            let at = if m == Move::First { 0 } else { lines.len() };
            lines.splice(at..at, taken);
            *selected = (at..at + n).collect();
        }
        // A block at the end already stays there.
        Move::Up if !selected.contains(&0) => {
            chosen.iter().for_each(|k| lines.swap(*k, k - 1));
            *selected = chosen.iter().map(|k| k - 1).collect();
        }
        Move::Down if !selected.contains(&lines.len().saturating_sub(1)) => {
            chosen.iter().rev().for_each(|k| lines.swap(*k, k + 1));
            *selected = chosen.iter().map(|k| k + 1).collect();
        }
        Move::Swap => {
            if let [a, b] = chosen[..] {
                lines.swap(a, b);
            }
        }
        Move::Up | Move::Down => {}
    }
}

impl AppState {
    /// The user's schemes of `group`, with the shipped ones.
    fn bundling_set(&self, group: &str) -> SchemeSet {
        let mut set = SchemeSet::new(group, Default::default());
        // What cannot be read is as good as absent: the lists are empty then.
        let _ = seized_store::scheme_store::load(&mut set, &self.config, &self.env.user(), None);
        set
    }

    fn bundling_lines(&self) -> Vec<Line> {
        let set = self.bundling_set(LIST_GROUP);
        let stored = set.get(LIST_SCHEME).and_then(|s| s.values.get("lines"));
        match stored {
            Some(Value::Text(t)) => serde_json::from_str(t).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn save_bundling_lines(&self) -> Result<(), String> {
        let text = serde_json::to_string(&self.bundling_ui.lines).map_err(|e| e.to_string())?;
        let mut set = SchemeSet::new(LIST_GROUP, Default::default());
        let values = [("lines".to_string(), Value::Text(text))].into();
        set.create(LIST_SCHEME, "", SchemeOrigin::User, values)
            .map_err(|e| e.to_string())?;
        self.save_user_schemes(&set)
    }

    /// Opens Bundle routing connections on connections `ids`; with none, on the whole
    /// project (RTE-031).
    pub fn open_bundling(&mut self, ids: Vec<ObjectId>) {
        let lines = self.bundling_lines();
        let b = &mut self.bundling_ui;
        b.lines = lines;
        b.selected.clear();
        b.entire_project = ids.is_empty();
        b.ids = Some(ids);
        b.detail = None;
        b.preview = None;
    }

    /// Line `l` with its filter and criteria read from the schemes it names.
    fn bundling_scheme(&self, l: &Line) -> Result<wb::Scheme, String> {
        let gone = |name: &str| {
            let text = self.i18n.tr("The scheme does not exist any more:");
            format!("{text} {name}")
        };
        let filter = match l.filter_scheme.as_str() {
            "" => Default::default(),
            name => {
                let schemes = &self.filter_choice(FILTERS).schemes;
                let s = schemes.get(name).ok_or_else(|| gone(name))?;
                seized_core::filter::Filter::from_values(&s.values)?
            }
        };
        let criteria = |kind: Kind, name: &str| match name {
            "" => Ok(Vec::new()),
            name => {
                let set = self.bundling_set(kind.group());
                let s = set.get(name).ok_or_else(|| gone(name))?;
                Ok::<_, String>(wb::criteria_of(&s.values))
            }
        };
        Ok(wb::Scheme {
            name: l.name.clone(),
            filter,
            sorting: criteria(Kind::Sorting, &l.sorting_scheme)?,
            new_bundle: criteria(Kind::Change, &l.change_scheme)?,
        })
    }

    /// The numbers the routed connections get (RTE-031).
    fn bundles(&self) -> Result<Vec<wb::Row>, String> {
        let b = &self.bundling_ui;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut ids = wb::routed(doc);
        if let Some(chosen) = b.ids.as_ref().filter(|_| !b.entire_project) {
            ids.retain(|id| chosen.contains(id));
        }
        if ids.is_empty() {
            return Err("There are no routed connections".into());
        }
        let schemes = b.lines.iter().map(|l| self.bundling_scheme(l));
        let schemes = schemes.collect::<Result<Vec<_>, _>>()?;
        if schemes.is_empty() {
            return Err("Add a bundling scheme first".into());
        }
        let c = self.completion();
        let rows = wb::bundle(doc, &ids, &schemes, &b.settings, &self.display_format(), &c);
        if rows.is_empty() {
            return Err("No scheme takes any of the connections".into());
        }
        Ok(rows)
    }

    fn apply_bundles(&mut self, rows: &[wb::Row]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = wb::apply(doc, rows);
        if !changes.is_empty() {
            self.commit_wiring("Bundle routing connections", changes)?;
        }
        self.bundling_ui.ids = None;
        Ok(())
    }

    /// OK of the dialog: the preview, or the numbers at once.
    fn run_bundling(&mut self) -> Result<(), String> {
        let rows = self.bundles()?;
        if self.bundling_ui.without_preview {
            return self.apply_bundles(&rows);
        }
        self.bundling_ui.preview = Some(rows);
        Ok(())
    }

    /// The properties a criterion of `side` can read (RTE-032).
    fn bundling_criteria(&self, side: Side) -> Vec<Choice> {
        let own = |key: &str, label: &str| Choice {
            key: key.into(),
            label: label.into(),
            group: "",
        };
        let (mut out, class) = match side {
            Side::Connection => (
                vec![
                    own(wb::GROUPING_KEY, "Grouping sign for item designation"),
                    own("net", "Net"),
                    own("part", "Part number [1]"),
                ],
                FILTERS,
            ),
            Side::Source | Side::Target => (
                vec![
                    own("dt", "DT"),
                    own("point", "Connection point designation"),
                    own("description", "Connection point description"),
                    own("part", "Part number [1]"),
                    own("surface", "Mounting surface"),
                ],
                FilterTarget::Functions,
            ),
        };
        let named: Vec<String> = out.iter().map(|c| c.label.clone()).collect();
        let more = self.filter_criteria(class).into_iter();
        // The groups of a filter reach other objects than the criterion does.
        out.extend(more.filter(|c| c.group.is_empty() && !named.contains(&c.label)));
        out
    }
}

pub(crate) fn windows(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    list_window(state, ctx, &i);
    detail_window(state, ctx, &i);
    criteria_window(state, ctx, &i);
    preview_window(state, ctx, &i);
}

/// A number field in which 0 stands for no limit and shows as an empty text.
fn limit(ui: &mut egui::Ui, i: &I18n, label: &str, v: &mut f64, decimals: usize) {
    let l = ui.label(i.tr(label));
    ui.add(
        egui::DragValue::new(v)
            .range(0.0..=100_000.0)
            .max_decimals(decimals)
            .custom_formatter(|v, _| match v {
                0.0 => String::new(),
                v => v.to_string(),
            })
            .custom_parser(|t| match t.trim() {
                "" => Some(0.0),
                t => t.replace(',', ".").parse().ok(),
            }),
    )
    .labelled_by(l.id);
    ui.end_row();
}

fn list_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(chosen) = state.bundling_ui.ids.clone() else {
        return;
    };
    let mut answer = None;
    let mut change = None;
    let edit = state.can_edit();
    let b = &mut state.bundling_ui;
    egui::Window::new(i.tr("Bundle routing connections"))
        .id(egui::Id::unique("bundle_connections"))
        .collapsible(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            let (n, count) = (b.selected.len(), b.lines.len());
            ui.horizontal_wrapped(|ui| {
                for (m, label, on) in [
                    (Move::New, "New", true),
                    (Move::Delete, "Delete", n > 0),
                    (Move::First, "To the first position", n > 0),
                    (Move::Up, "Up", n > 0 && !b.selected.contains(&0)),
                    (
                        Move::Down,
                        "Down",
                        n > 0 && !b.selected.contains(&(count - 1)),
                    ),
                    (Move::Last, "To the last position", n > 0),
                    (Move::Swap, "Swap", n == 2),
                ] {
                    let button = ui.add_enabled(on, egui::Button::new(i.tr(label)));
                    if button.clicked() {
                        change = Some(m);
                    }
                }
            });
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    egui::Grid::new("bundling_schemes")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.strong(i.tr("Bundling scheme name"));
                            ui.strong(i.tr("Description"));
                            ui.end_row();
                            for (k, l) in b.lines.iter().enumerate() {
                                let row = ui.selectable_label(b.selected.contains(&k), &l.name);
                                if row.clicked() {
                                    if !ui.input(|i| i.modifiers.command) {
                                        b.selected = [k].into();
                                    } else if !b.selected.remove(&k) {
                                        b.selected.insert(k);
                                    }
                                }
                                ui.label(&l.description);
                                let more = ui.button("…").on_hover_text(i.tr("Edit scheme"));
                                if more.clicked() || row.double_clicked() {
                                    b.detail = Some((k, l.clone()));
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.separator();
            let s = &mut b.settings;
            egui::Grid::new("bundling_settings").show(ui, |ui| {
                for (label, v, from) in [
                    ("Start value", &mut s.start, 0),
                    ("Increment", &mut s.increment, 1),
                ] {
                    let l = ui.label(i.tr(label));
                    ui.add(egui::DragValue::new(v).range(from..=1_000_000))
                        .labelled_by(l.id);
                    ui.end_row();
                }
                let mut wires = s.max_wires.unwrap_or(0) as f64;
                limit(ui, i, "Max. number of wires per bundle", &mut wires, 0);
                s.max_wires = (wires >= 1.0).then_some(wires as usize);
                let mut section = s.max_cross_section.unwrap_or(0.0);
                let label = "Max. total conductor cross-section per bundle";
                limit(ui, i, label, &mut section, 2);
                s.max_cross_section = (section > 0.0).then_some(section);
            });
            ui.checkbox(
                &mut s.chains_first,
                i.tr("Bundle daisy chains with priority"),
            );
            ui.add_enabled_ui(s.chains_first, |ui| {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Beginning at number of wires"));
                    ui.add(egui::DragValue::new(&mut s.chains_from).range(0..=1000))
                        .labelled_by(l.id);
                });
            });
            let entire =
                egui::Checkbox::new(&mut b.entire_project, i.tr("Apply to entire project"));
            ui.add_enabled(!chosen.is_empty(), entire);
            let mut preview = !b.without_preview;
            ui.checkbox(&mut preview, i.tr("Preview of result"));
            b.without_preview = !preview;
            ui.add_enabled_ui(edit, |ui| answer = crate::app::ok_cancel(ui, i, "OK"));
        });
    let mut done = Ok(());
    if let Some(m) = change {
        rearrange(&mut b.lines, &mut b.selected, m, i.tr("Scheme"));
        done = state.save_bundling_lines();
    }
    match answer {
        Some(true) => done = state.run_bundling(),
        Some(false) => state.bundling_ui.ids = None,
        None => {}
    }
    if let Err(e) = done {
        state.status = i.tr(&e).to_string();
    }
}

/// A scheme of the list: its names and the schemes it is made of (RTE-032).
fn detail_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some((k, mut l)) = state.bundling_ui.detail.take() else {
        return;
    };
    let mut answer = None;
    let mut edit_filter = false;
    let mut edit_criteria = None;
    let filters: Vec<String> = {
        let schemes = &state.filter_choice(FILTERS).schemes;
        schemes.iter().map(|s| s.name.clone()).collect()
    };
    let sets = [Kind::Sorting, Kind::Change].map(|k| {
        let set = state.bundling_set(k.group());
        (k, set.iter().map(|s| s.name.clone()).collect::<Vec<_>>())
    });
    egui::Window::new(i.tr("Bundling scheme"))
        .id(egui::Id::unique("bundling_scheme"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            egui::Grid::new("bundling_scheme_fields").show(ui, |ui| {
                for (label, text) in [
                    ("Bundling scheme name", &mut l.name),
                    ("Description", &mut l.description),
                ] {
                    let name = ui.label(i.tr(label));
                    ui.add(crate::widgets::text_field(text, 260.0))
                        .labelled_by(name.id);
                    ui.end_row();
                }
                let pick = |ui: &mut egui::Ui, label, names: &[String], v: &mut String| {
                    let name = ui.label(i.tr(label));
                    let shown = if v.is_empty() { "–" } else { v.as_str() }.to_string();
                    let list = crate::widgets::choice(ui, label, &shown, |ui| {
                        ui.selectable_value(v, String::new(), "–");
                        for n in names.iter().filter(|n| *n != DEFAULT_SCHEME) {
                            ui.selectable_value(v, n.clone(), n);
                        }
                    });
                    list.labelled_by(name.id);
                    let title = format!("{}: {}", i.tr("Edit scheme"), i.tr(label));
                    let more = ui.button("…").on_hover_text(&title).accessible_name(&title);
                    ui.end_row();
                    more.clicked()
                };
                edit_filter = pick(ui, "Filter", &filters, &mut l.filter_scheme);
                for (kind, names) in &sets {
                    if pick(ui, kind.title(), names, kind.of(&mut l)) {
                        edit_criteria = Some(*kind);
                    }
                }
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    if edit_filter {
        crate::filter_ui::edit_scheme(state, FILTERS, &l.filter_scheme);
    }
    if let Some(kind) = edit_criteria {
        let set = state.bundling_set(kind.group());
        let named = Some(kind.of(&mut l).clone()).filter(|n| set.get(n).is_some());
        let scheme = named.unwrap_or_else(|| DEFAULT_SCHEME.into());
        let criteria = set.get(&scheme).map(|s| wb::criteria_of(&s.values));
        state.bundling_ui.criteria = Some(CriteriaDialog {
            kind,
            criteria: criteria.unwrap_or_default(),
            set,
            scheme,
            name: String::new(),
            find: String::new(),
            error: None,
        });
    }
    match answer {
        Some(true) => {
            if let Some(line) = state.bundling_ui.lines.get_mut(k) {
                *line = l;
            }
            if let Err(e) = state.save_bundling_lines() {
                state.status = e;
            }
        }
        Some(false) => {}
        None => state.bundling_ui.detail = Some((k, l)),
    }
}

/// The sorting or new-bundle criteria (RTE-032): properties of the source, the target and
/// the connection in their order, and the position of the connection points.
fn criteria_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(mut d) = state.bundling_ui.criteria.take() else {
        return;
    };
    let offered = SIDES.map(|(side, _)| state.bundling_criteria(side));
    let of = |side: Side| {
        let k = SIDES.iter().position(|(s, _)| *s == side).unwrap_or(0);
        (SIDES[k].1, &offered[k])
    };
    let mut answer = None;
    let mut cmd = None;
    egui::Window::new(i.tr(d.kind.title()))
        .id(egui::Id::unique("bundling_criteria"))
        .collapsible(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            cmd = scheme_bar(ui, i, "bundling_criteria_schemes", &d.set, &d.scheme);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.add(crate::widgets::text_field(&mut d.name, 200.0))
                    .labelled_by(l.id);
            });
            ui.separator();
            let position = |c: &wb::Criterion| matches!(c.key.as_str(), "x" | "y" | "z");
            let listed: Vec<usize> = (0..d.criteria.len())
                .filter(|k| !position(&d.criteria[*k]))
                .collect();
            let mut swap = None;
            let mut remove = None;
            egui::Grid::new("bundling_criteria_rows")
                .striped(true)
                .show(ui, |ui| {
                    for (n, k) in listed.iter().enumerate() {
                        let c = &d.criteria[*k];
                        let (side, choices) = of(c.side);
                        ui.label(i.tr(side));
                        ui.label(choice_label(i, choices, &c.key));
                        let up = ui.add_enabled(n > 0, egui::Button::new(i.tr("Up")));
                        if up.clicked() {
                            swap = Some((listed[n - 1], *k));
                        }
                        let on = n + 1 < listed.len();
                        let down = ui.add_enabled(on, egui::Button::new(i.tr("Down")));
                        if down.clicked() {
                            swap = Some((*k, listed[n + 1]));
                        }
                        if ui.button(i.tr("Remove")).clicked() {
                            remove = Some(*k);
                        }
                        ui.end_row();
                    }
                });
            if let Some((a, b)) = swap {
                d.criteria.swap(a, b);
            }
            if let Some(k) = remove {
                d.criteria.remove(k);
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Add property"));
                for (n, (side, label)) in SIDES.iter().enumerate() {
                    let mut key = String::new();
                    egui::ComboBox::from_id_salt(("bundling_add", n))
                        .selected_text(i.tr(label))
                        .height(320.0)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show_ui(ui, |ui| {
                            criteria_tree(ui, i, &offered[n], &mut d.find, &mut key);
                        });
                    let c = wb::Criterion::new(*side, &key);
                    if !key.is_empty() && !d.criteria.contains(&c) {
                        d.criteria.push(c);
                    }
                }
            });
            ui.separator();
            ui.label(i.tr("By connection point position"));
            for (side, label) in &SIDES[..2] {
                ui.horizontal(|ui| {
                    for axis in ["x", "y", "z"] {
                        let c = wb::Criterion::new(*side, axis);
                        let mut on = d.criteria.contains(&c);
                        let text = format!("{} {}", i.tr(label), axis.to_uppercase());
                        if ui.checkbox(&mut on, text).changed() {
                            d.criteria.retain(|x| *x != c);
                            if on {
                                d.criteria.push(c);
                            }
                        }
                    }
                });
            }
            crate::backstage::show_error(ui, &d.error);
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    if let Some(cmd) = cmd {
        d.error = state.bundling_scheme_cmd(&mut d, cmd, i).err();
    }
    match answer {
        Some(true) => match state.take_criteria(&mut d) {
            Ok(()) => return,
            Err(e) => d.error = Some(e),
        },
        Some(false) => return,
        None => {}
    }
    state.bundling_ui.criteria = Some(d);
}

impl AppState {
    fn bundling_scheme_cmd(
        &mut self,
        d: &mut CriteriaDialog,
        cmd: crate::widgets::SchemeCmd,
        i: &I18n,
    ) -> Result<(), String> {
        let values = wb::criteria_values(&d.criteria);
        let target = SchemeTarget {
            set: &mut d.set,
            selected: &d.scheme,
            origin: SchemeOrigin::User,
            config_root: &self.config.root,
        };
        let out = run_scheme_cmd(cmd, target, &mut d.name, || values, i)?;
        if out.changed {
            self.save_user_schemes(&d.set)?;
        }
        if let Some(name) = out.selected {
            let s = d.set.get(&name);
            d.criteria = s.map(|s| wb::criteria_of(&s.values)).unwrap_or_default();
            d.scheme = name;
        }
        if let Some(text) = out.status {
            self.status = text;
        }
        Ok(())
    }

    /// OK of the criteria: what was changed is saved in its scheme, which the bundling
    /// scheme then names.
    fn take_criteria(&mut self, d: &mut CriteriaDialog) -> Result<(), String> {
        let values = wb::criteria_values(&d.criteria);
        let old = d.set.get(&d.scheme).ok_or("Select a scheme")?;
        if wb::criteria_of(&old.values) != d.criteria {
            if old.origin.read_only() {
                return Err(
                    "Shipped schemes cannot be changed: enter a name and click New.".into(),
                );
            }
            d.set.save(&d.scheme, values).map_err(|e| e.to_string())?;
            self.save_user_schemes(&d.set)?;
        }
        if let Some((_, l)) = &mut self.bundling_ui.detail {
            // The empty default scheme is no criterion at all.
            let name = Some(d.scheme.clone()).filter(|n| n != DEFAULT_SCHEME);
            *d.kind.of(l) = name.unwrap_or_default();
        }
        Ok(())
    }
}

fn preview_window(state: &mut AppState, ctx: &egui::Context, i: &I18n) {
    let Some(mut rows) = state.bundling_ui.preview.take() else {
        return;
    };
    let titles: Vec<String> = ["Row", "Source", "Target", "Bundle", "New"]
        .iter()
        .map(|t| i.tr(t).to_string())
        .collect();
    let cells: Vec<Vec<String>> = rows
        .iter()
        .enumerate()
        .map(|(n, r)| {
            let of = [&r.source, &r.target, &r.existing].map(String::clone);
            std::iter::once((n + 1).to_string()).chain(of).collect()
        })
        .collect();
    let order = crate::nav_list::order(&cells, state.bundling_ui.sort);
    let mut memory = state.table_memory(PREVIEW_TABLE);
    let mut out = None;
    let mut answer = None;
    egui::Window::new(i.tr("Preview of result"))
        .id(egui::Id::unique("bundle_preview"))
        .collapsible(false)
        .default_size([560.0, 340.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("bundle_preview_answer").show(ui, |ui| {
                answer = crate::app::ok_cancel(ui, i, "OK");
            });
            out = Some(crate::table::show(
                ui,
                i,
                PREVIEW_TABLE,
                &titles,
                state.bundling_ui.sort,
                &mut memory,
                cells.len(),
                None,
                crate::table::Features::default(),
                |ui, r, c| match cells[order[r]].get(c) {
                    Some(text) => {
                        ui.label(text);
                    }
                    None => {
                        let field = ui.text_edit_singleline(&mut rows[order[r]].new);
                        let name = format!("{} {}", i.tr("New"), order[r] + 1);
                        field.accessible_name(name);
                    }
                },
            ));
        });
    if let Some(out) = out {
        if out.memory_changed {
            state.set_table_memory(PREVIEW_TABLE, memory);
        }
        // The numbers being typed do not sort their own rows away.
        if let Some(sort) = out.sort_changed.filter(|s| s.is_none_or(|(c, _)| c < 4)) {
            state.bundling_ui.sort = sort;
        }
    }
    match answer {
        Some(true) => {
            if let Err(e) = state.apply_bundles(&rows) {
                state.status = i.tr(&e).to_string();
            }
        }
        Some(false) => {}
        None => state.bundling_ui.preview = Some(rows),
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "routing3d.bundle",
            "Bundle routing connections",
            "Number the bundles the routed connections are made up in",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            let ids = s.chosen_connections();
            s.open_bundling(ids);
            Ok(())
        },
    );
    r.enabled_when("routing3d.bundle", AppState::can_edit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_move_with_their_selection() {
        // RTE-031: new, delete, to first and last, up and down, swap.
        let mut lines = Vec::new();
        let mut on = BTreeSet::new();
        for _ in 0..4 {
            rearrange(&mut lines, &mut on, Move::New, "S");
        }
        let names = |l: &[Line]| {
            l.iter()
                .map(|l| l.name.clone())
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(names(&lines), "S 1,S 2,S 3,S 4");
        on = [1, 3].into();
        rearrange(&mut lines, &mut on, Move::First, "");
        assert_eq!(names(&lines), "S 2,S 4,S 1,S 3");
        assert_eq!(on, [0, 1].into());
        rearrange(&mut lines, &mut on, Move::Up, "");
        assert_eq!(names(&lines), "S 2,S 4,S 1,S 3", "first already");
        rearrange(&mut lines, &mut on, Move::Down, "");
        assert_eq!(names(&lines), "S 1,S 2,S 4,S 3");
        rearrange(&mut lines, &mut on, Move::Swap, "");
        assert_eq!(names(&lines), "S 1,S 4,S 2,S 3");
        on = [0].into();
        rearrange(&mut lines, &mut on, Move::Last, "");
        assert_eq!(names(&lines), "S 4,S 2,S 3,S 1");
        rearrange(&mut lines, &mut on, Move::Delete, "");
        assert_eq!(names(&lines), "S 4,S 2,S 3");
        assert!(on.is_empty());
    }
}
