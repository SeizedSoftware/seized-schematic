//! The management dialogs of model views, 2D drilling views and copper unfolds (P3D-053):
//! the layout spaces with their views and the pages these are on, the view's properties,
//! Number views, and the templates pages are generated from (P3D-054).

use eframe::egui;
use seized_core::model_view::{self as mv, Kind, Settings};
use seized_core::object::{Object, ObjectId};

use super::templates::{self, Edited};
use crate::i18n::I18n;
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq)]
pub struct Manager {
    pub kind: Kind,
    /// The Templates tab instead of the views.
    pub templates: bool,
    /// The selected layout space or view; none: every view of the kind.
    pub selected: Option<ObjectId>,
    /// Number views: start value and number of digits, while asked for.
    pub numbering: Option<(u64, usize)>,
    /// The selected template as edited.
    pub template: Option<Edited>,
    pub error: Option<String>,
}

impl Manager {
    pub fn new(kind: Kind) -> Manager {
        Manager {
            kind,
            templates: false,
            selected: None,
            numbering: None,
            template: None,
            error: None,
        }
    }
}

struct Row {
    id: ObjectId,
    space: ObjectId,
    name: String,
    page: String,
    frozen: bool,
    outdated: bool,
}

enum Ask {
    Select(ObjectId),
    Update,
    Delete,
    Freeze(ObjectId, bool),
    Properties(ObjectId),
    OpenPage(ObjectId),
    GoTo(ObjectId),
    Numbering,
    Number,
    Template(templates::Ask),
}

impl AppState {
    /// The views of `kind` below `node`: a layout space, a view, or none for all.
    fn views_below(&self, kind: Kind, node: Option<ObjectId>) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        mv::views(doc)
            .into_iter()
            .filter_map(|o| Some((o.id, Settings::of(o)?)))
            .filter(|(_, s)| Kind::of(s) == kind)
            .filter(|(id, s)| node.is_none_or(|n| n == *id || n == s.space))
            .map(|(id, _)| id)
            .collect()
    }
}

fn rows(state: &AppState, kind: Kind) -> Vec<Row> {
    let Some(s) = state.session() else {
        return Vec::new();
    };
    state
        .views_below(kind, None)
        .into_iter()
        .filter_map(|id| {
            let o = s.doc.get(id)?;
            let page = o.parent.and_then(|p| s.doc.get(p));
            Some(Row {
                id,
                space: Settings::of(o)?.space,
                name: o.text(mv::NAME_KEY).to_string(),
                page: page
                    .map(|p| seized_core::page::PageRef(p).full_name(&state.page_structure))
                    .unwrap_or_default(),
                frozen: mv::frozen(o),
                outdated: state.model_view_outdated(o),
            })
        })
        .collect()
}

/// The dialog.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.model_views.manager.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ask = None;
    egui::Window::new(i.tr(d.kind.plural()))
        .id(egui::Id::unique("model_views"))
        .open(&mut open)
        .default_size([680.0, 420.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.templates, false, i.tr("Views"));
                ui.selectable_value(&mut d.templates, true, i.tr("Templates"));
            });
            ui.separator();
            crate::backstage::show_error(ui, &d.error);
            if d.templates {
                let asked = templates::tab(state, ui, &i, d.kind, &mut d.template);
                ask = asked.map(Ask::Template);
            } else {
                views_tab(state, ui, &i, &mut d, &mut ask);
            }
        });
    // What was typed is kept once it is complete.
    let busy = ctx.egui_is_using_pointer() || ctx.memory(|m| m.focused().is_some());
    if (!busy || matches!(ask, Some(Ask::Template(_))) || !open || !d.templates)
        && let Some(edited) = &mut d.template
        && let Err(e) = state.keep_view_template(edited)
    {
        d.error = Some(i.tr(&e).to_string());
    }
    let mut keep = open;
    if let Some(ask) = ask {
        match answer(state, &mut d, ask) {
            Ok(k) => {
                d.error = None;
                keep &= k;
            }
            Err(e) => d.error = Some(i.tr(&e).to_string()),
        }
    }
    if keep {
        state.model_views.manager = Some(d);
    }
}

/// Carries out `ask`; whether the dialog stays open.
fn answer(state: &mut AppState, d: &mut Manager, ask: Ask) -> Result<bool, String> {
    match ask {
        Ask::Select(id) => d.selected = Some(id),
        Ask::Update => {
            let frozen = |s: &AppState, id: &ObjectId| {
                s.session()
                    .and_then(|x| x.doc.get(*id))
                    .is_some_and(mv::frozen)
            };
            let ids = state.views_below(d.kind, d.selected);
            if !ids.is_empty() && ids.iter().all(|id| frozen(state, id)) {
                return Err("Frozen model views are not updated".into());
            }
            for id in ids {
                if !frozen(state, &id) {
                    state.update_model_view(id)?;
                }
            }
        }
        Ask::Delete => {
            let ids = state.views_below(d.kind, d.selected);
            state.delete_model_views(&ids)?;
            d.selected = None;
        }
        Ask::Freeze(id, on) => state.freeze_model_view(id, on)?,
        Ask::Properties(id) => state.open_model_view(id),
        Ask::OpenPage(id) => {
            let page = state
                .session()
                .and_then(|s| s.doc.get(id))
                .and_then(|o| o.parent)
                .ok_or("The page no longer exists")?;
            state.open_page(page);
            return Ok(false);
        }
        Ask::GoTo(id) => {
            state.go_to_object(id)?;
            return Ok(false);
        }
        Ask::Numbering => d.numbering = Some((1, 0)),
        Ask::Number => {
            if let Some((start, digits)) = d.numbering.take() {
                state.number_model_views(start, digits)?;
            }
        }
        Ask::Template(a) => templates::answer(state, d.kind, &mut d.template, a)?,
    }
    Ok(true)
}

fn views_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut Manager,
    ask: &mut Option<Ask>,
) {
    let edit = state.can_edit();
    let rows = rows(state, d.kind);
    ui.horizontal(|ui| {
        for (label, make) in [
            ("Update", (|| Ask::Update) as fn() -> Ask),
            ("Delete", || Ask::Delete),
            ("Number views…", || Ask::Numbering),
        ] {
            if ui
                .add_enabled(edit && !rows.is_empty(), egui::Button::new(i.tr(label)))
                .clicked()
            {
                *ask = Some(make());
            }
        }
    });
    if let Some((start, digits)) = &mut d.numbering {
        let mut cancel = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Start value"));
            ui.add(egui::DragValue::new(start)).labelled_by(l.id);
            let l = ui.label(i.tr("Number of digits"));
            ui.add(egui::DragValue::new(digits).range(0..=9))
                .labelled_by(l.id);
            if ui.button(i.tr("Number views")).clicked() {
                *ask = Some(Ask::Number);
            }
            cancel = ui.button(i.tr("Cancel")).clicked();
        });
        ui.weak(i.tr("Every view of the project is numbered, whatever its kind"));
        if cancel {
            d.numbering = None;
        }
    }
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let selected = d
        .selected
        .and_then(|id| doc.get(id))
        .filter(|o| o.class == mv::CLASS)
        .cloned();
    egui::Panel::right(ui.scope_id().with("view_values"))
        .default_size(270.0)
        .show(ui, |ui| {
            ui.take_available_width();
            if let Some(o) = &selected {
                values(state, ui, i, o, ask);
            }
        });
    egui::ScrollArea::both()
        .id_salt("model_view_tree")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if rows.is_empty() {
                ui.weak(i.tr("No views yet"));
            }
            let spaces = seized_core::layout_space::layout_spaces(doc);
            let known = |id: ObjectId| spaces.iter().any(|s| s.id == id);
            // A frozen view outlives its layout space.
            let gone = rows.iter().filter(|r| !known(r.space)).map(|r| r.space);
            let mut groups: Vec<(ObjectId, String)> = spaces
                .iter()
                .map(|o| (o.id, seized_core::layout_space::label(o)))
                .collect();
            let mut lost: Vec<ObjectId> = gone.collect();
            lost.sort();
            lost.dedup();
            groups.extend(
                lost.into_iter()
                    .map(|id| (id, i.tr("Deleted layout space").to_string())),
            );
            for (space, label) in groups {
                let of_space: Vec<&Row> = rows.iter().filter(|r| r.space == space).collect();
                if of_space.is_empty() {
                    continue;
                }
                node(ui, i, d.selected, space, &label, ask, |ui, ask| {
                    for r in &of_space {
                        let mut label = r.name.clone();
                        if r.outdated {
                            label = format!("{label} *");
                        }
                        if r.frozen {
                            label = format!("{label} ({})", i.tr("Frozen"));
                        }
                        view_node(ui, i, edit, d.selected, r, &label, ask);
                    }
                });
            }
        });
}

fn node(
    ui: &mut egui::Ui,
    i: &I18n,
    selected: Option<ObjectId>,
    id: ObjectId,
    label: &str,
    ask: &mut Option<Ask>,
    body: impl FnOnce(&mut egui::Ui, &mut Option<Ask>),
) -> egui::Response {
    use egui::collapsing_header::CollapsingState;
    let key = ui.make_persistent_id(("model_view_node", id));
    let (_, head, _) = CollapsingState::load_with_default_open(ui.ctx(), key, true)
        .show_header(ui, |ui| ui.selectable_label(selected == Some(id), label))
        .body(|ui| body(ui, ask));
    let r = head.inner;
    if r.clicked() || r.secondary_clicked() {
        *ask = Some(Ask::Select(id));
    }
    r.context_menu(|ui| {
        for (label, a) in [("Update", Ask::Update), ("Delete", Ask::Delete)] {
            if ui.button(i.tr(label)).clicked() {
                *ask = Some(a);
                ui.close();
            }
        }
    });
    r
}

fn view_node(
    ui: &mut egui::Ui,
    i: &I18n,
    edit: bool,
    selected: Option<ObjectId>,
    r: &Row,
    label: &str,
    ask: &mut Option<Ask>,
) {
    let head = node(ui, i, selected, r.id, label, ask, |ui, ask| {
        let page = ui.selectable_label(false, &r.page);
        if page.double_clicked() {
            *ask = Some(Ask::OpenPage(r.id));
        }
        page.context_menu(|ui| {
            if ui.button(i.tr("Open page")).clicked() {
                *ask = Some(Ask::OpenPage(r.id));
                ui.close();
            }
        });
    });
    let head = if r.outdated {
        head.on_hover_text(i.tr("Model view not up to date"))
    } else {
        head
    };
    if head.double_clicked() {
        *ask = Some(Ask::Properties(r.id));
    }
    head.context_menu(|ui| {
        for (on, label, a) in [
            (edit && !r.frozen, "Update", Ask::Update),
            (edit, "Delete", Ask::Delete),
            (true, "Open page", Ask::OpenPage(r.id)),
            (true, "Go to (graphic)", Ask::GoTo(r.id)),
            (true, "Properties…", Ask::Properties(r.id)),
        ] {
            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                *ask = Some(a);
                ui.close();
            }
        }
    });
}

/// The property/value table of view `o`.
fn values(state: &AppState, ui: &mut egui::Ui, i: &I18n, o: &Object, ask: &mut Option<Ask>) {
    let Some(s) = Settings::of(o) else {
        return;
    };
    let kind = Kind::of(&s);
    egui::Grid::new("model_view_values")
        .striped(true)
        .num_columns(2)
        .show(ui, |ui| {
            ui.strong(i.tr("Property"));
            ui.strong(i.tr("Value"));
            ui.end_row();
            let scale = match s.scale_mode {
                mv::ScaleMode::Manual => format!("1:{}", s.scale),
                m => i.tr(m.label()).to_string(),
            };
            let named = |name: &str, none: &str| match name {
                "" => i.tr(none).to_string(),
                n => n.to_string(),
            };
            let mut all = vec![
                ("View name", s.name.clone()),
                ("Description", s.description.clone()),
                ("Scale", scale),
            ];
            all.push(("Item labeling", named(&s.labeling, "Off")));
            if kind == Kind::ModelView {
                all.extend([
                    ("Viewpoint", i.tr(s.viewpoint.label()).to_string()),
                    ("Style", i.tr(s.style.label()).to_string()),
                    ("Selection scheme", named(&s.selection, "User-defined")),
                ]);
            }
            for (label, value) in all {
                ui.label(i.tr(label));
                ui.label(value);
                ui.end_row();
            }
            let l = ui.label(i.tr("Frozen"));
            let mut on = s.frozen;
            if ui
                .add_enabled(state.can_edit(), egui::Checkbox::without_text(&mut on))
                .labelled_by(l.id)
                .changed()
            {
                *ask = Some(Ask::Freeze(o.id, on));
            }
            ui.end_row();
        });
    if ui.button(i.tr("Properties…")).clicked() {
        *ask = Some(Ask::Properties(o.id));
    }
}
