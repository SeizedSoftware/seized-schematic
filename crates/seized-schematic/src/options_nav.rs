//! The project options navigator (T6.12; spec MAC-030): groups, options, their sections and
//! the placeholder objects of switched-on options, as a tree or a list (name, description,
//! on), filtered by Find. Toggle, Make transparent, New section, Assign objects to the
//! section, Select associated objects, Assign value set, Go to, Properties and Delete.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::options as po;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptionsNav {
    /// Tree or list, with the list's preselection (MAC-030).
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
    pub selected: Vec<ObjectId>,
}

/// What a navigator node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node {
    Group,
    Option,
    Section,
    Placeholder,
}

/// One node as listed (MAC-030).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub node: Node,
    pub depth: usize,
    pub name: String,
    pub description: String,
    /// Options: whether on.
    pub on: Option<bool>,
}

impl AppState {
    /// The navigator's nodes in tree order (MAC-030): groups with their options, then the
    /// options without a group; under each option its sections and, while it is on, its
    /// placeholder objects. Find keeps the nodes whose name or description contains it.
    pub fn options_nav_rows(&self) -> Vec<Row> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let lang = self.source_lang();
        let describe = |id: ObjectId, key: &str| {
            doc.get(id)
                .and_then(|o| o.get(key))
                .and_then(Value::as_ml)
                .and_then(|m| m.get(&lang, &lang))
                .unwrap_or("")
                .to_string()
        };
        let options = po::options(doc);
        let sections = po::sections(doc);
        let mut out = Vec::new();
        let push_option = |out: &mut Vec<Row>, o: &po::ProjectOption, depth: usize| {
            out.push(Row {
                id: o.id,
                node: Node::Option,
                depth,
                name: o.name.clone(),
                description: describe(o.id, po::DESCRIPTION_KEY),
                on: Some(o.on),
            });
            for s in sections.iter().filter(|s| s.option == Some(o.id)) {
                out.push(Row {
                    id: s.id,
                    node: Node::Section,
                    depth: depth + 1,
                    name: s.name.clone(),
                    description: describe(s.id, po::DESCRIPTION_KEY),
                    on: None,
                });
            }
            // MAC-026: placeholder objects show while their option is on, after the sections.
            if o.on {
                for p in po::placeholders_of(doc, o.id) {
                    out.push(Row {
                        id: p,
                        node: Node::Placeholder,
                        depth: depth + 1,
                        name: doc
                            .get(p)
                            .map(|x| x.text(seized_core::placeholder::NAME_KEY).to_string())
                            .unwrap_or_default(),
                        description: describe(p, seized_core::placeholder::DESCRIPTION_KEY),
                        on: None,
                    });
                }
            }
        };
        for g in po::groups(doc) {
            out.push(Row {
                id: g.id,
                node: Node::Group,
                depth: 0,
                name: g.name.clone(),
                description: describe(g.id, po::DESCRIPTION_KEY),
                on: None,
            });
            for o in options.iter().filter(|o| o.group == Some(g.id)) {
                push_option(&mut out, o, 1);
            }
        }
        for o in options.iter().filter(|o| o.group.is_none()) {
            push_option(&mut out, o, 0);
        }
        let find = self.options_nav.find.to_lowercase();
        if !find.is_empty() {
            out.retain(|r| {
                r.name.to_lowercase().contains(&find)
                    || r.description.to_lowercase().contains(&find)
            });
        }
        out
    }

    /// Select associated objects (MAC-030 AC): the objects of group, option or section `id`
    /// selected; pages in the page navigator, page objects on the first page holding any.
    /// Returns how many were selected.
    pub fn select_option_objects(&mut self, id: ObjectId) -> Result<usize, String> {
        let (pages, by_page) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let members = po::members_of(doc, id);
            let pages: Vec<ObjectId> = members
                .iter()
                .copied()
                .filter(|m| {
                    doc.get(*m)
                        .is_some_and(|o| o.class == seized_core::props::class::PAGE)
                })
                .collect();
            let first_page = members.iter().filter_map(|m| doc.get(*m)).find_map(|o| {
                o.parent.filter(|p| {
                    doc.get(*p)
                        .is_some_and(|p| p.class == seized_core::props::class::PAGE)
                })
            });
            let on_page: Vec<ObjectId> = first_page
                .map(|p| {
                    members
                        .iter()
                        .copied()
                        .filter(|m| doc.get(*m).is_some_and(|o| o.parent == Some(p)))
                        .collect()
                })
                .unwrap_or_default();
            (pages, first_page.map(|p| (p, on_page)))
        };
        if !pages.is_empty() {
            self.selected_page = pages.first().copied();
            self.extra_selection = pages.iter().copied().collect();
            return Ok(pages.len());
        }
        let Some((page, ids)) = by_page else {
            return Err("The selection holds no placed objects".into());
        };
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = ids.iter().copied().collect();
        Ok(ids.len())
    }

    /// Delete revision markers (MAC-030) of group, option, section or placeholder `id` and
    /// its objects.
    pub fn delete_option_markers(&mut self, id: ObjectId) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let label = self.i18n.tr("Delete revision markers").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut objects = po::members_of(doc, id);
        objects.push(id);
        let changes = seized_core::revision::clear_object_markers(doc, &objects);
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Opens the page of placeholder or object `id` with it selected (Go to).
    fn go_to_option_object(&mut self, id: ObjectId) -> Result<(), String> {
        let page = self
            .session()
            .and_then(|s| s.doc.get(id))
            .and_then(|o| o.parent)
            .ok_or("The object lies on no page")?;
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        Ok(())
    }
}

enum Ask {
    Toggle(ObjectId, bool),
    Transparent,
    NewSection,
    Assign(ObjectId),
    SelectObjects(ObjectId),
    AssignSet(ObjectId),
    GoTo(ObjectId),
    DeleteMarkers(ObjectId),
    Properties(ObjectId, bool),
    /// A command shared by the navigators (List with preselection, Select in tree, Edit in
    /// table, Insert into search results).
    Common(crate::nav_commands::Common),
}

/// The rows of tree row `k`'s subtree, itself first: what List with preselection keeps.
fn subtree(rows: &[Row], k: usize) -> Vec<ObjectId> {
    let depth = rows[k].depth;
    std::iter::once(rows[k].id)
        .chain(
            rows[k + 1..]
                .iter()
                .take_while(|r| r.depth > depth)
                .map(|r| r.id),
        )
        .collect()
}

/// `under`: the row's subtree in the tree view.
fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    r: &Row,
    under: Vec<ObjectId>,
    ask: &mut Option<Ask>,
) {
    let edit = state.can_edit();
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    if let Some(on) = r.on {
        item(
            ui,
            edit,
            if on { "Switch off" } else { "Switch on" },
            Ask::Toggle(r.id, !on),
        );
    }
    let transparent = state.settings.bool(po::TRANSPARENT_SETTING);
    item(
        ui,
        edit,
        if transparent {
            "Hide switched-off options"
        } else {
            "Make transparent"
        },
        Ask::Transparent,
    );
    ui.separator();
    item(ui, edit, "New section…", Ask::NewSection);
    item(
        ui,
        edit && r.node == Node::Section,
        "Assign objects to the section",
        Ask::Assign(r.id),
    );
    item(
        ui,
        r.node != Node::Placeholder,
        "Select associated objects",
        Ask::SelectObjects(r.id),
    );
    item(
        ui,
        edit && r.node == Node::Placeholder,
        "Assign value set…",
        Ask::AssignSet(r.id),
    );
    item(
        ui,
        r.node == Node::Placeholder,
        "Go to (graphic)",
        Ask::GoTo(r.id),
    );
    item(
        ui,
        edit,
        "Delete revision markers",
        Ask::DeleteMarkers(r.id),
    );
    ui.separator();
    // In the list the row itself; in the tree the row's subtree.
    let these = if state.options_nav.mode.list {
        vec![r.id]
    } else {
        under
    };
    let common = crate::nav_commands::menu(
        ui,
        i,
        &these,
        crate::nav_commands::Rows::Other,
        Some(&state.options_nav.mode),
    );
    item(ui, true, "Properties", Ask::Properties(r.id, false));
    item(
        ui,
        edit && r.node != Node::Placeholder,
        "Delete",
        Ask::Properties(r.id, true),
    );
    if let Some(c) = common {
        *ask = Some(Ask::Common(c));
    }
}

fn run(state: &mut AppState, a: Ask) {
    let result = match a {
        Ask::Common(c) => {
            fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
                let n = &mut s.options_nav;
                (&mut n.mode, &mut n.selected)
            }
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
        Ask::Toggle(id, on) => state.switch_project_option(id, on),
        Ask::Transparent => {
            let on = !state.settings.bool(po::TRANSPARENT_SETTING);
            state.set_setting(po::TRANSPARENT_SETTING, Value::Bool(on))
        }
        Ask::NewSection => state.ask_new_section(),
        Ask::Assign(id) => {
            state.dialog = Some(Dialog::ProjectOptions(crate::options_ui::OptionsDialog {
                selected: Some(id),
                assigning: true,
                ..Default::default()
            }));
            Ok(())
        }
        Ask::SelectObjects(id) => state.select_option_objects(id).map(|_| ()),
        Ask::AssignSet(id) => state.ask_assign_value_set(vec![id]),
        Ask::GoTo(id) => state.go_to_option_object(id),
        Ask::DeleteMarkers(id) => state.delete_option_markers(id),
        Ask::Properties(id, delete) => {
            if state
                .session()
                .and_then(|s| s.doc.get(id))
                .is_some_and(seized_core::placeholder::is)
            {
                state.open_placeholder(id);
            } else {
                state.dialog = Some(Dialog::ProjectOptions(crate::options_ui::OptionsDialog {
                    selected: Some(id),
                    confirm_delete: delete,
                    ..Default::default()
                }));
            }
            Ok(())
        }
    };
    if let Err(e) = result {
        state.status = e;
    }
}

fn kind_label(n: Node) -> &'static str {
    match n {
        Node::Group => "Project options group",
        Node::Option => "Project option",
        Node::Section => "Section",
        Node::Placeholder => "Placeholder",
    }
}

/// The list view (MAC-030): name, type, description and state, then the configured
/// property columns of project options.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "options_nav_list",
    class: seized_core::options::OPTION_CLASS,
    titles: &["Name", "Type", "Description", "Switched on"],
};

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.project.is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    ui.horizontal(|ui| {
        state.options_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.options_nav.find)
            .labelled_by(l.id);
    });
    ui.separator();
    let rows = state.options_nav_rows();
    if rows.is_empty() {
        ui.weak(i.tr("No project options."));
        if ui.button(i.tr("New section…")).clicked()
            && let Err(e) = state.ask_new_section()
        {
            state.status = e;
        }
        return;
    }
    let mut ask = None;
    let mut pick = None;
    // MAC-030: the list is the navigators' list, with columns configured, sorted and
    // remembered.
    if state.options_nav.mode.list {
        let mode = state.options_nav.mode.clone();
        let ids: Vec<ObjectId> = rows
            .iter()
            .filter(|r| mode.shows(r.id))
            .map(|r| r.id)
            .collect();
        let by_id: std::collections::HashMap<ObjectId, &Row> =
            rows.iter().map(|r| (r.id, r)).collect();
        let own = |id: ObjectId, c: usize| {
            let Some(r) = by_id.get(&id) else {
                return String::new();
            };
            match c {
                0 => r.name.clone(),
                1 => i.tr(kind_label(r.node)).to_string(),
                2 => r.description.clone(),
                _ => match r.on {
                    Some(true) => i.tr("Yes").to_string(),
                    Some(false) => i.tr("No").to_string(),
                    None => String::new(),
                },
            }
        };
        let out = LIST.show(state, ui, &i, &mode, &ids, own, |ui, id, text| {
            let Some(r) = by_id.get(&id) else { return };
            let text = if text.is_empty() {
                "–".to_string()
            } else {
                text
            };
            let resp = ui.selectable_label(state.options_nav.selected.contains(&id), text);
            if resp.clicked() {
                pick = Some(id);
            }
            if resp.double_clicked() {
                ask = Some(Ask::Properties(id, false));
            }
            resp.context_menu(|ui| menu(ui, &i, state, r, Vec::new(), &mut ask));
        });
        out.apply(state, &LIST, |s| &mut s.options_nav.mode);
    } else {
        egui::ScrollArea::both().show(ui, |ui| {
            for (k, r) in rows.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_space(r.depth as f32 * 16.0);
                    if let Some(on) = r.on {
                        // The state as a switch (MAC-029: clicking the status toggles).
                        let mut v = on;
                        if ui
                            .add_enabled(state.can_edit(), egui::Checkbox::without_text(&mut v))
                            .changed()
                        {
                            ask = Some(Ask::Toggle(r.id, v));
                        }
                    }
                    let label = if r.description.is_empty() {
                        r.name.clone()
                    } else {
                        format!("{} ({})", r.name, r.description)
                    };
                    let sel = state.options_nav.selected.contains(&r.id);
                    let resp = ui.selectable_label(sel, label);
                    if resp.clicked() {
                        pick = Some(r.id);
                    }
                    if resp.double_clicked() {
                        ask = Some(Ask::Properties(r.id, false));
                    }
                    resp.context_menu(|ui| menu(ui, &i, state, r, subtree(&rows, k), &mut ask));
                });
            }
        });
    }
    if let Some(id) = pick {
        state.options_nav.selected = vec![id];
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
    use seized_geom::Point;

    #[test]
    fn select_associated_objects_selects_an_options_objects() {
        // MAC-030 AC: "Select associated objects" on an option selects its objects in the
        // editor; the tree shows group > option > section, and an option's placeholders only
        // while it is on.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let k = s
            .place_symbol(
                page,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let (ph, c) = seized_core::placeholder::new(
            page,
            Point::new(80.0, 220.0),
            "Motor",
            &seized_core::placeholder::Data::default(),
        );
        s.commit_on_page(page, "ph".into(), vec![c]).unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k, ph].into_iter().collect();
        s.ask_new_section().unwrap();
        let Some(Dialog::ProjectSection(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.group = "G".into();
        d.option = "O1".into();
        d.name = "S".into();
        s.create_section(&d).unwrap();
        reg.execute(
            &mut s,
            "data.project_options_navigator",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(crate::dock::contains(
            &s.dock,
            crate::dock::Tab::ProjectOptions
        ));
        let nodes: Vec<(Node, usize, String)> = s
            .options_nav_rows()
            .into_iter()
            .map(|r| (r.node, r.depth, r.name))
            .collect();
        assert_eq!(
            nodes,
            [
                (Node::Group, 0, "G".to_string()),
                (Node::Option, 1, "O1".to_string()),
                (Node::Section, 2, "S".to_string()),
                (Node::Placeholder, 2, "Motor".to_string()),
            ]
        );
        let o1 = s.options_nav_rows()[1].id;
        s.element_selection.clear();
        assert_eq!(s.select_option_objects(o1).unwrap(), 2);
        assert!(s.element_selection.ids.contains(&k) && s.element_selection.ids.contains(&ph));
        // MAC-030: Delete revision markers clears the option's objects' markers.
        let rv = seized_core::revision::MARKER_KEY;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "mark",
                vec![seized_core::command::Change::set(k, rv, Value::Int(2))],
            )
            .unwrap();
        s.delete_option_markers(o1).unwrap();
        assert!(s.session().unwrap().doc.get(k).unwrap().get(rv).is_none());
        // Switched off, the option's placeholder leaves the tree.
        s.switch_project_option(o1, false).unwrap();
        assert!(
            s.options_nav_rows()
                .iter()
                .all(|r| r.node != Node::Placeholder)
        );
        s.options_nav.find = "zzz".into();
        assert!(s.options_nav_rows().is_empty());
    }
}
