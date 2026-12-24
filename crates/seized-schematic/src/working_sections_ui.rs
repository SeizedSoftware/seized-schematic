//! Defined working sections in the app (ADR-0098; PRJ-076…078, PDAT-040): the user's
//! section limiting the navigators and edits, the Define working sections dialogs, and
//! completing a section under revision control.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;
use seized_core::working_section::{self as ws, Section, Sections};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Define working sections dialog (PRJ-077): the sections as edited, and whether it is
/// the administrator's.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionsDialog {
    pub admin: bool,
    pub sections: Sections,
    pub active: bool,
    pub entire: bool,
    /// The page filter scheme chosen to add as a section (administrator).
    pub add: String,
    /// The Select editor dialog over it (PRJ-078).
    pub select: Option<EditorsDialog>,
    /// The project was opened again on start (PRJ-076): the dialog says why it appears.
    pub reopened: bool,
    pub error: Option<String>,
}

impl AppState {
    /// The project's working sections.
    pub fn working_sections(&self) -> Sections {
        Sections::from_text(&self.settings.text(ws::SETTING))
    }

    /// Stores the project's working sections and whether they are on.
    pub fn store_working_sections(
        &mut self,
        sections: &Sections,
        active: bool,
    ) -> Result<(), String> {
        self.set_setting(ws::SETTING, Value::Text(sections.to_text()))?;
        self.set_setting(ws::ACTIVE_SETTING, Value::Bool(active))?;
        self.update_section_scope();
        Ok(())
    }

    /// The pages, layout spaces and segments of section scheme `scheme` (PRJ-076): those its
    /// page filter lets through.
    pub fn section_members(&self, scheme: &str) -> BTreeSet<ObjectId> {
        self.session()
            .map(|s| self.section_members_in(scheme, &s.doc))
            .unwrap_or_default()
    }

    /// Those of project `doc`: a subproject's, tested as the original's are.
    pub fn section_members_in(&self, scheme: &str, doc: &Document) -> BTreeSet<ObjectId> {
        let Some(filter) = self
            .page_filter
            .schemes
            .get(scheme)
            .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok())
        else {
            return BTreeSet::new();
        };
        ws::members(doc, &filter, &self.page_structure.syntax, |f, o| {
            self.page_passes(f, o)
        })
    }

    /// `changes` an operation on the whole project makes, as far as they lie in the user's
    /// working section (PRJ-076).
    pub(crate) fn within_section(&self, changes: Vec<Change>) -> Vec<Change> {
        match (&self.section_cache, self.session()) {
            (Some(scope), Some(s)) => ws::within(&s.doc, scope, changes),
            _ => changes,
        }
    }

    /// Whether object `id` belongs to the user's working section: what lies on, in or below
    /// one of its pages, layout spaces and segments, or of none; everything while no
    /// section limits the user.
    pub fn in_section(&self, id: ObjectId) -> bool {
        self.section_cache.as_ref().is_none_or(|scope| {
            self.session()
                .and_then(|s| ws::member_of(&s.doc, id))
                .is_none_or(|m| scope.contains(&m))
        })
    }

    /// `title` of a navigator, with the percent sign that says a working section limits
    /// what it shows (PRJ-076).
    pub fn section_title(&self, title: String) -> String {
        if self.section_cache.is_some() {
            format!("% {title}")
        } else {
            title
        }
    }

    /// The sections the user chose (is an editor of).
    pub fn my_sections(&self) -> Vec<Section> {
        let user = self.sign_in_name();
        self.working_sections()
            .sections
            .into_iter()
            .filter(|s| s.edited_by(&user))
            .collect()
    }

    /// What the user's working section lets them see and edit, when one limits them:
    /// sections on, chosen, and not extended to the entire project (PRJ-076).
    pub fn section_scope(&self) -> Option<BTreeSet<ObjectId>> {
        if !self.settings.bool(ws::ACTIVE_SETTING) || self.section_entire {
            return None;
        }
        let mine = self.my_sections();
        if mine.is_empty() {
            return None;
        }
        Some(
            mine.iter()
                .flat_map(|s| self.section_members(&s.scheme))
                .collect(),
        )
    }

    /// Puts the user's scope into the session's edit guard (ADR-0098).
    pub fn update_section_scope(&mut self) {
        let scope = self.section_scope();
        self.section_cache = scope.clone();
        let tracking = self.revision_tracking();
        if let Some(p) = self.project.as_mut() {
            p.session.scope = scope;
            p.session.tracking = Some(tracking);
        }
    }

    /// The Define working sections dialog (PRJ-077), as administrator with `admin`.
    pub fn sections_dialog(&self, admin: bool) -> SectionsDialog {
        SectionsDialog {
            admin,
            sections: self.working_sections(),
            active: self.settings.bool(ws::ACTIVE_SETTING),
            entire: self.section_entire,
            add: String::new(),
            select: None,
            reopened: false,
            error: None,
        }
    }

    /// Complete working section (PDAT-040): Complete pages for the pages of the user's
    /// sections.
    pub fn ask_complete_section(&mut self) -> Result<(), String> {
        let pages: BTreeSet<ObjectId> = self
            .my_sections()
            .iter()
            .flat_map(|s| self.section_members(&s.scheme))
            .collect();
        let pages: Vec<ObjectId> = self.session().map_or_else(Vec::new, |s| {
            pages
                .into_iter()
                .filter(|id| {
                    s.doc
                        .get(*id)
                        .is_some_and(|o| o.class == seized_core::props::class::PAGE)
                })
                .collect()
        });
        if pages.is_empty() {
            return Err("Choose a working section with pages first".into());
        }
        self.ask_complete(false)?;
        if let Some(Dialog::CompleteRevision(d)) = self.dialog.as_mut() {
            d.pages = Some(pages);
        }
        Ok(())
    }
}

/// The Select editor dialog (PRJ-078): who edits a section.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorsDialog {
    /// The section's scheme.
    pub scheme: String,
    /// The permission group the table is limited to; empty: every user.
    pub group: String,
    pub editors: BTreeSet<String>,
}

/// The users the Select editor dialog lists: sign-in name, description, and whether rights
/// management knows them. Names typed in for the section are kept, marked as unknown.
fn editor_rows(
    db: Option<&seized_core::rights::Database>,
    d: &EditorsDialog,
) -> Vec<(String, String, bool)> {
    let known: Vec<(String, String, bool)> = db
        .into_iter()
        .flat_map(|db| &db.principals)
        .filter(|p| d.group.is_empty() || p.groups.contains(&d.group))
        // A team or directory group passes its groups on to its members.
        .flat_map(|p| {
            if p.kind.is_collective() {
                p.members
                    .iter()
                    .map(|m| (m.to_uppercase(), p.name.clone(), true))
                    .collect()
            } else {
                vec![(p.name.to_uppercase(), p.description.clone(), true)]
            }
        })
        .collect();
    let typed = d.editors.iter().filter(|e| !is_known(db, e));
    let mut rows: Vec<_> = typed
        .map(|e| (e.clone(), String::new(), false))
        .chain(known)
        .collect();
    rows.sort();
    rows.dedup_by(|a, b| a.0 == b.0);
    rows
}

/// Whether rights management knows user `name`.
fn is_known(db: Option<&seized_core::rights::Database>, name: &str) -> bool {
    db.is_some_and(|db| {
        db.principals
            .iter()
            .flat_map(|p| p.members.iter().chain([&p.name]))
            .any(|n| n.to_uppercase() == name.to_uppercase())
    })
}

/// The Select editor dialog over the sections (PRJ-078); `Some` when it closes, with
/// whether the choice is taken.
fn editors_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut EditorsDialog,
) -> Option<bool> {
    let db = state.rights_db.as_ref();
    let mut answer = None;
    let mut open = true;
    egui::Window::new(i.tr("Select editor"))
        .open(&mut open)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(format!("{}: {}", i.tr("Scheme"), d.scheme));
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Permission group"));
                egui::ComboBox::from_id_salt("section_editor_group")
                    .selected_text(if d.group.is_empty() {
                        i.tr("All")
                    } else {
                        d.group.as_str()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.group, String::new(), i.tr("All"));
                        for g in db.into_iter().flat_map(|db| &db.groups) {
                            ui.selectable_value(&mut d.group, g.name.clone(), &g.name);
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            ui.strong(i.tr("Edited by"));
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("section_editors")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Assign", "Name", "Description"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for (name, description, known) in editor_rows(db, d) {
                                let mut on = d.editors.contains(&name);
                                let r = ui.add(egui::Checkbox::without_text(&mut on));
                                let l = ui.label(&name);
                                if r.clone().labelled_by(l.id).changed() {
                                    if on {
                                        d.editors.insert(name.clone());
                                    } else {
                                        d.editors.remove(&name);
                                    }
                                }
                                if known {
                                    ui.label(description);
                                } else {
                                    ui.weak(i.tr("Not in rights management"));
                                }
                                ui.end_row();
                            }
                        });
                });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    if open { answer } else { Some(false) }
}

/// Writes the page filter schemes of `sections` to a file the user chooses (PRJ-077).
fn export_schemes(state: &AppState, sections: &Sections) -> Result<(), String> {
    let set = &state.page_filter.schemes;
    let names: Vec<&str> = sections
        .sections
        .iter()
        .map(|s| s.scheme.as_str())
        .filter(|n| set.get(n).is_some())
        .collect();
    let Some(first) = names.first() else {
        return Err("No section has a filter scheme to export".into());
    };
    let text = set.export(&names).map_err(|e| e.to_string())?;
    let kind = crate::picker::FileKind::Document;
    let start = state.projects_dir.clone();
    if let Some(path) = state
        .picker
        .save_file(&start, &set.export_file_name(first), kind)
    {
        std::fs::write(path, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Reads page filter schemes from a file the user chooses and adds a section for each
/// (PRJ-077).
fn import_schemes(state: &mut AppState, sections: &mut Sections) -> Result<(), String> {
    use seized_core::scheme::{SameName, SchemeOrigin};
    let start = state.projects_dir.clone();
    let Some(path) = state
        .picker
        .open_file(&start, crate::picker::FileKind::Document)
    else {
        return Ok(());
    };
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut set = state.page_filter.schemes.clone();
    let names = set
        .import(&text, SchemeOrigin::Project, SameName::Refuse)
        .map_err(|e| e.to_string())?;
    state.save_scheme_set(&set)?;
    state.page_filter.schemes = set;
    for n in names {
        if sections.get(&n).is_none() {
            sections.sections.push(Section::new(&n));
        }
    }
    Ok(())
}

/// The newest revision completed on the pages among `members` (PRJ-077).
fn revision_of(state: &AppState, members: &BTreeSet<ObjectId>) -> String {
    use seized_core::revision;
    let Some(s) = state.session() else {
        return String::new();
    };
    members
        .iter()
        .filter_map(|id| s.doc.get(*id))
        .filter_map(|p| {
            let slot = *revision::completions(p).last()?;
            let date = p.props.get(revision::DATE_KEY, slot)?.as_int()?;
            Some((date, revision::index_of(p).to_string()))
        })
        .max()
        .map(|(_, index)| index)
        .unwrap_or_default()
}

/// The Define working sections dialog; true when it closes.
pub fn sections_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SectionsDialog,
) -> bool {
    if let Some(mut e) = d.select.take() {
        match editors_window(state, ui.ctx(), i, &mut e) {
            None => d.select = Some(e),
            Some(false) => {}
            Some(true) => {
                if let Some(s) = d.sections.get_mut(&e.scheme) {
                    s.editors = e.editors.into_iter().collect();
                }
            }
        }
    }
    if d.reopened {
        ui.label(i.tr(
            "This project was opened again on start. It uses working sections: check which one you edit.",
        ));
        ui.separator();
    }
    let user = state.sign_in_name();
    let members: Vec<BTreeSet<ObjectId>> = d
        .sections
        .sections
        .iter()
        .map(|s| state.section_members(&s.scheme))
        .collect();
    let (mut remove, mut edit) = (None, None);
    let columns = [
        "Status",
        "Scheme",
        "Description",
        "Revision",
        "All editors",
        "My defined working section",
        "Locked by",
    ];
    egui::Grid::new("working_sections")
        .striped(true)
        .show(ui, |ui| {
            for h in columns {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (n, s) in d.sections.sections.iter_mut().enumerate() {
                let overlap = ws::overlaps(&members, n);
                let status = if overlap {
                    egui::RichText::new(format!("⚠ {}", i.tr("Overlaps")))
                        .color(ui.visuals().warn_fg_color)
                } else {
                    egui::RichText::new(format!("✔ {}", i.tr("Separate")))
                };
                ui.label(status).on_hover_text(format!(
                    "{} {}",
                    members[n].len(),
                    i.tr("page(s), layout space(s) and segment(s)")
                ));
                let l = ui.label(&s.scheme);
                if d.admin {
                    ui.text_edit_singleline(&mut s.description)
                        .labelled_by(l.id);
                } else {
                    ui.label(&s.description);
                }
                ui.label(revision_of(state, &members[n]));
                if d.admin {
                    ui.horizontal(|ui| {
                        let mut editors = s.editors.join(", ");
                        let unknown = state.rights_db.is_some()
                            && s.editors
                                .iter()
                                .any(|e| !is_known(state.rights_db.as_ref(), e));
                        let mut field = egui::TextEdit::singleline(&mut editors);
                        if unknown {
                            field = field.text_color(ui.visuals().warn_fg_color);
                        }
                        let mut r = ui.add(field).labelled_by(l.id);
                        if unknown {
                            r = r.on_hover_text(
                                i.tr("A name typed here is not in rights management"),
                            );
                        }
                        if r.changed() {
                            s.editors = editors
                                .split(',')
                                .map(|e| e.trim().to_uppercase())
                                .filter(|e| !e.is_empty())
                                .collect();
                        }
                        if ui
                            .button("…")
                            .on_hover_text(i.tr("Select editor"))
                            .clicked()
                        {
                            d.select = Some(EditorsDialog {
                                scheme: s.scheme.clone(),
                                group: String::new(),
                                editors: s.editors.iter().cloned().collect(),
                            });
                        }
                    });
                } else {
                    let others: Vec<&str> = s
                        .editors
                        .iter()
                        .map(String::as_str)
                        .filter(|e| *e != user.to_uppercase())
                        .collect();
                    ui.label(others.join(", "));
                }
                let mut mine = s.edited_by(&user);
                let locked = s.subproject > 0;
                if ui
                    .add_enabled(!locked, egui::Checkbox::without_text(&mut mine))
                    .changed()
                {
                    s.set_editor(&user, mine);
                }
                ui.label(if locked {
                    format!("#{:03}", s.subproject)
                } else {
                    String::new()
                });
                if d.admin {
                    if ui.button(i.tr("Edit…")).clicked() {
                        edit = Some(s.scheme.clone());
                    }
                    // A filed-off section holds its subproject's number until it is stored.
                    if ui
                        .add_enabled(!locked, egui::Button::new(i.tr("Remove")))
                        .clicked()
                    {
                        remove = Some(n);
                    }
                }
                ui.end_row();
            }
        });
    if let Some(n) = remove {
        d.sections.sections.remove(n);
    }
    if d.admin {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Page filter scheme"));
            egui::ComboBox::from_id_salt("working_section_add")
                .selected_text(d.add.as_str())
                .show_ui(ui, |ui| {
                    for n in state.page_filter.schemes.names() {
                        ui.selectable_value(&mut d.add, n.to_string(), n);
                    }
                })
                .response
                .labelled_by(l.id);
            if ui
                .add_enabled(
                    !d.add.is_empty() && d.sections.get(&d.add).is_none(),
                    egui::Button::new(i.tr("Add section")),
                )
                .clicked()
            {
                d.sections.sections.push(Section::new(&d.add));
            }
            ui.separator();
            if ui.button(i.tr("New scheme…")).clicked() {
                edit = Some(String::new());
            }
            if ui.button(i.tr("Import…")).clicked() {
                d.error = import_schemes(state, &mut d.sections).err();
            }
            if ui.button(i.tr("Export…")).clicked() {
                d.error = export_schemes(state, &d.sections).err();
            }
        });
    }
    if let Some(scheme) = edit {
        crate::filter_ui::edit_scheme(state, crate::filter_ui::FilterTarget::Pages, &scheme);
    }
    ui.checkbox(
        &mut d.active,
        i.tr("Activate selected defined working sections"),
    );
    ui.checkbox(&mut d.entire, i.tr("Work temporarily in entire project"));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            state.section_entire = d.entire;
            match state.store_working_sections(&d.sections, d.active) {
                Ok(()) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::CommitError;

    fn page_scheme(s: &mut AppState, name: &str, value: &str) {
        let c: seized_core::filter::Criterion = toml::from_str(&format!(
            "key = \"{}\"\nvalue = \"{value}\"\n",
            seized_core::identifier::Block::FunctionDesignation.key()
        ))
        .unwrap();
        let f = seized_core::filter::Filter {
            rows: vec![seized_core::filter::Row::Criterion(c)],
        };
        s.page_filter
            .schemes
            .create(
                name,
                "",
                seized_core::scheme::SchemeOrigin::User,
                f.to_values(),
            )
            .unwrap();
    }

    #[test]
    fn a_section_limits_the_pages_shown_and_edited() {
        // PRJ-076 acceptance: a section "=A*" lists only pages whose function designation
        // starts with A; edits elsewhere are refused until the entire project is on.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let a1 = s.create_page("1", ty, "", "A1", "").unwrap();
        let a2 = s.create_page("2", ty, "", "A2", "").unwrap();
        let b = s.create_page("3", ty, "", "B1", "").unwrap();
        page_scheme(&mut s, "Section A", "A*");
        page_scheme(&mut s, "Section B", "B*");
        let mut sections = Sections::default();
        let mut a = Section::new("Section A");
        a.set_editor(&s.sign_in_name(), true);
        sections.sections.push(a);
        sections.sections.push(Section::new("Section B"));
        s.store_working_sections(&sections, true).unwrap();
        assert_eq!(s.section_members("Section A"), BTreeSet::from([a1, a2]));
        assert!(s.in_section(a1) && !s.in_section(b));
        let doc = &s.session().unwrap().doc;
        assert!(!s.page_visible(doc.get(b).unwrap()));
        assert!(s.page_visible(doc.get(a1).unwrap()));
        let rename = |s: &mut AppState, p| {
            s.project.as_mut().unwrap().session.commit(
                "x",
                vec![Change::set(p, "page_name", Value::Text("9".into()))],
            )
        };
        assert!(matches!(rename(&mut s, b), Err(CommitError::Rule(_))));
        rename(&mut s, a1).unwrap();
        // Temporarily the entire project.
        s.section_entire = true;
        s.update_section_scope();
        rename(&mut s, b).unwrap();
    }

    #[test]
    fn completing_a_section_completes_its_pages_only() {
        // PDAT-040 acceptance: completing section A leaves section B's pages editable.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let a = s.create_page("1", ty, "", "A1", "").unwrap();
        let b = s.create_page("2", ty, "", "B1", "").unwrap();
        page_scheme(&mut s, "Section A", "A*");
        let mut sections = Sections::default();
        let mut sa = Section::new("Section A");
        sa.set_editor(&s.sign_in_name(), true);
        sections.sections.push(sa);
        s.store_working_sections(&sections, false).unwrap();
        // Both pages are drafts; only the section's are completed.
        let draft =
            [a, b].map(|p| Change::set(p, seized_core::revision::DRAFT_KEY, Value::Bool(true)));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("drafts", draft.to_vec())
            .unwrap();
        s.ask_complete_section().unwrap();
        let Some(Dialog::CompleteRevision(d)) = s.dialog.take() else {
            panic!("no complete dialog")
        };
        assert_eq!(d.pages, Some(vec![a]));
        s.complete(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!seized_core::revision::completions(doc.get(a).unwrap()).is_empty());
        assert!(seized_core::revision::completions(doc.get(b).unwrap()).is_empty());
    }

    #[test]
    fn the_editor_table_follows_the_group_and_keeps_typed_names() {
        // PRJ-078: members of the chosen permission group, plus names typed by hand.
        use seized_core::rights::{Database, Kind, Mode, Principal};
        let user = |name: &str, group: &str| Principal {
            name: name.into(),
            kind: Kind::OsUser,
            description: String::new(),
            team: String::new(),
            members: Vec::new(),
            groups: BTreeSet::from([group.to_string()]),
        };
        let db = Database {
            mode: Mode::OsUser,
            principals: vec![user("ann", "Editors"), user("bob", "Viewers")],
            ..Database::default()
        };
        let mut d = EditorsDialog {
            scheme: "A".into(),
            group: String::new(),
            editors: BTreeSet::from(["ZOE".to_string(), "BOB".to_string()]),
        };
        let names = |d: &EditorsDialog| -> Vec<(String, bool)> {
            editor_rows(Some(&db), d)
                .into_iter()
                .map(|(n, _, known)| (n, known))
                .collect()
        };
        assert_eq!(
            names(&d),
            [
                ("ANN".into(), true),
                ("BOB".into(), true),
                ("ZOE".into(), false)
            ]
        );
        d.group = "Editors".into();
        assert_eq!(names(&d), [("ANN".into(), true), ("ZOE".into(), false)]);
    }

    #[test]
    fn numbering_the_whole_project_numbers_the_section() {
        // PRJ-076: "apply to entire project" affects the user's section only; a report
        // outside is not updated.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let a = s.create_page("1", ty, "", "A1", "").unwrap();
        let b = s.create_page("2", ty, "", "B1", "").unwrap();
        page_scheme(&mut s, "Section A", "A*");
        let mut sections = Sections::default();
        let mut sa = Section::new("Section A");
        sa.set_editor(&s.sign_in_name(), true);
        sections.sections.push(sa);
        s.store_working_sections(&sections, true).unwrap();
        let set = |id| Change::set(id, "page_name", Value::Text("9".into()));
        let kept = s.within_section(vec![set(a), set(b)]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].target(), a);
        assert_eq!(s.section_title("Pages".into()), "% Pages");
        assert_eq!(s.section_scope(), Some(BTreeSet::from([a])));
    }
}
