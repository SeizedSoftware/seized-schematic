//! The placeholder objects navigator (T6.9; spec MAC-023): every placeholder object of the
//! project as a tree (name > placement) or a list (name, description, placement, last
//! selected value set), filtered by Find. Same-named placeholders share a node, so one value
//! set is assigned to them all. Assign value set, Select associated objects, Go to and
//! Properties.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::placeholder as ph;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceholderNav {
    /// Tree or list, with the list's preselection (MAC-023).
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
    pub selected: Vec<ObjectId>,
}

/// One placeholder as listed (MAC-023).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub name: String,
    pub description: String,
    /// The page it lies on, by full name.
    pub placement: String,
    pub page: ObjectId,
    pub last_set: String,
}

pub const COLUMNS: [&str; 4] = [
    "Name",
    "Description",
    "Placement",
    "Last selected value set",
];

/// The list view (MAC-023): the columns above, then the configured property columns.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "placeholder_nav_list",
    class: ph::CLASS,
    titles: &COLUMNS,
};

fn cell(r: &Row, c: usize) -> &str {
    match c {
        0 => &r.name,
        1 => &r.description,
        2 => &r.placement,
        _ => &r.last_set,
    }
}

impl AppState {
    /// The project's placeholder objects in page order, filtered by Find (MAC-023).
    pub fn placeholder_rows(&self) -> Vec<Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let lang = self.source_lang();
        let find = self.placeholder_nav.find.to_lowercase();
        let mut out = Vec::new();
        for p in seized_core::page::pages(&s.doc, &self.page_structure) {
            for o in s.doc.children(p.id()).filter(|o| ph::is(o)) {
                let row = Row {
                    id: o.id,
                    name: o.text(ph::NAME_KEY).to_string(),
                    description: o
                        .get(ph::DESCRIPTION_KEY)
                        .and_then(Value::as_ml)
                        .and_then(|m| m.get(&lang, &lang))
                        .unwrap_or("")
                        .to_string(),
                    placement: p.full_name(&self.page_structure),
                    page: p.id(),
                    last_set: o.text(ph::LAST_SET_KEY).to_string(),
                };
                if find.is_empty()
                    || (0..COLUMNS.len()).any(|c| cell(&row, c).to_lowercase().contains(&find))
                {
                    out.push(row);
                }
            }
        }
        out
    }

    /// Every placeholder of the project named `name`, whatever Find shows (MAC-023: one
    /// node, one value set for all of them).
    pub fn placeholders_named(&self, name: &str) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        seized_core::page::pages(&s.doc, &self.page_structure)
            .into_iter()
            .flat_map(|p| {
                s.doc
                    .children(p.id())
                    .filter(|o| ph::is(o) && o.text(ph::NAME_KEY) == name)
                    .map(|o| o.id)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Opens the page of placeholder `id` with it selected.
    fn go_to_placeholder(&mut self, id: ObjectId) {
        let Some(page) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .and_then(|o| o.parent)
        else {
            return;
        };
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
    }
}

enum Ask {
    Assign(Vec<ObjectId>),
    SelectObjects(ObjectId),
    GoTo(ObjectId),
    Properties(ObjectId),
    /// A command shared by the navigators (List with preselection, Select in tree, Edit in
    /// table, Insert into search results).
    Common(crate::nav_commands::Common),
}

fn menu(ui: &mut egui::Ui, i: &I18n, state: &AppState, ids: Vec<ObjectId>, ask: &mut Option<Ask>) {
    let first = ids[0];
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    item(
        ui,
        state.can_edit(),
        "Assign value set…",
        Ask::Assign(ids.clone()),
    );
    item(
        ui,
        true,
        "Select associated objects",
        Ask::SelectObjects(first),
    );
    item(ui, true, "Go to (graphic)", Ask::GoTo(first));
    let common = crate::nav_commands::menu(
        ui,
        i,
        &ids,
        crate::nav_commands::Rows::Other,
        Some(&state.placeholder_nav.mode),
    );
    item(ui, true, "Properties", Ask::Properties(first));
    if let Some(c) = common {
        *ask = Some(Ask::Common(c));
    }
}

fn run(state: &mut AppState, a: Ask) {
    let r = match a {
        Ask::Common(c) => {
            fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
                let n = &mut s.placeholder_nav;
                (&mut n.mode, &mut n.selected)
            }
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
        Ask::Assign(ids) => state.ask_assign_value_set(ids),
        Ask::SelectObjects(id) => {
            state.go_to_placeholder(id);
            state.select_placeholder_objects().map(|_| ())
        }
        Ask::GoTo(id) => {
            state.go_to_placeholder(id);
            Ok(())
        }
        Ask::Properties(id) => {
            state.open_placeholder(id);
            Ok(())
        }
    };
    if let Err(e) = r {
        state.status = e;
    }
}

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.project.is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    ui.horizontal(|ui| {
        state.placeholder_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.placeholder_nav.find)
            .labelled_by(l.id);
    });
    ui.separator();
    let rows = state.placeholder_rows();
    if rows.is_empty() {
        ui.weak(i.tr("No placeholder objects."));
        return;
    }
    let mut ask = None;
    let mut pick: Option<ObjectId> = None;
    // The navigators' list (MAC-023): columns configured, sorted and remembered.
    if state.placeholder_nav.mode.list {
        let mode = state.placeholder_nav.mode.clone();
        let ids: Vec<ObjectId> = rows
            .iter()
            .filter(|r| mode.shows(r.id))
            .map(|r| r.id)
            .collect();
        let by_id: std::collections::HashMap<ObjectId, &Row> =
            rows.iter().map(|r| (r.id, r)).collect();
        let own = |id: ObjectId, c: usize| {
            by_id
                .get(&id)
                .map_or(String::new(), |r| cell(r, c).to_string())
        };
        let out = LIST.show(state, ui, &i, &mode, &ids, own, |ui, id, text| {
            let text = if text.is_empty() {
                "–".to_string()
            } else {
                text
            };
            let resp = ui.selectable_label(state.placeholder_nav.selected.contains(&id), text);
            if resp.clicked() {
                pick = Some(id);
            }
            if resp.double_clicked() {
                ask = Some(Ask::GoTo(id));
            }
            resp.context_menu(|ui| menu(ui, &i, state, vec![id], &mut ask));
        });
        out.apply(state, &LIST, |s| &mut s.placeholder_nav.mode);
    } else {
        egui::ScrollArea::both().show(ui, |ui| {
            let mut names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            for name in names {
                let of: Vec<&Row> = rows.iter().filter(|r| r.name == name).collect();
                let ids = state.placeholders_named(name);
                let header = egui::CollapsingHeader::new(name)
                    .id_salt(("placeholder_name", name))
                    .default_open(true)
                    .show(ui, |ui| {
                        for r in &of {
                            let label = if r.description.is_empty() {
                                r.placement.clone()
                            } else {
                                format!("{} ({})", r.placement, r.description)
                            };
                            let sel = state.placeholder_nav.selected.contains(&r.id);
                            let resp = ui.selectable_label(sel, label);
                            if resp.clicked() {
                                pick = Some(r.id);
                            }
                            if resp.double_clicked() {
                                ask = Some(Ask::GoTo(r.id));
                            }
                            resp.context_menu(|ui| menu(ui, &i, state, vec![r.id], &mut ask));
                        }
                    });
                header
                    .header_response
                    .context_menu(|ui| menu(ui, &i, state, ids.clone(), &mut ask));
            }
        });
    }
    if let Some(id) = pick {
        state.placeholder_nav.selected = vec![id];
    }
    if let Some(a) = ask {
        run(state, a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::placeholder::{Data, ValueSet};

    #[test]
    fn same_named_placeholders_share_a_node_and_a_value_set() {
        // MAC-023 AC: two placeholders named "Motor" show under one node; assigning a set
        // applies to both.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let mut functions = Vec::new();
        let mut c = Vec::new();
        for x in [60.0, 160.0] {
            let k = s
                .place_symbol(
                    page,
                    seized_geom::Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            let mut d = Data::default();
            d.bind(k, seized_core::function::FUNCTION_TEXT_KEY, 0, "<P> kW")
                .unwrap();
            d.sets.push(ValueSet {
                name: "big".into(),
                values: [("P".to_string(), "11".to_string())].into(),
            });
            let (_, ch) = ph::new(page, seized_geom::Point::new(x, 220.0), "Motor", &d);
            c.push(ch);
            functions.push(k);
        }
        s.commit_on_page(page, "p".into(), c).unwrap();
        reg.execute(
            &mut s,
            "data.placeholder_navigator",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(crate::dock::contains(
            &s.dock,
            crate::dock::Tab::Placeholders
        ));
        let ids = s.placeholders_named("Motor");
        assert_eq!(ids.len(), 2);
        assert_eq!(s.assign_value_set(&ids, "big", None, &[]).unwrap(), 2);
        let doc = &s.session().unwrap().doc;
        for k in functions {
            assert!(
                doc.get(k)
                    .unwrap()
                    .get(seized_core::function::FUNCTION_TEXT_KEY)
                    .is_some()
            );
        }
        assert!(s.placeholder_rows().iter().all(|r| r.last_set == "big"));
    }
}
