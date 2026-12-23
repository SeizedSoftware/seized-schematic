//! Defined working sections in the app (ADR-0098; PRJ-076…078, PDAT-040): the user's
//! section limiting the navigators and edits, the Define working sections dialogs, and
//! completing a section under revision control.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::object::ObjectId;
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

    /// The pages of section scheme `scheme` (PRJ-076): those its page filter lets through,
    /// pages of the general trade whatever trade it asks (pages have no trade of their own).
    pub fn section_pages(&self, scheme: &str) -> BTreeSet<ObjectId> {
        let Some(filter) = self
            .page_filter
            .schemes
            .get(scheme)
            .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok())
        else {
            return BTreeSet::new();
        };
        let filter = ws::for_page(&filter, true);
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return BTreeSet::new();
        };
        doc.of_class(seized_core::props::class::PAGE)
            .filter(|p| self.page_passes(&filter, p))
            .map(|p| p.id)
            .collect()
    }

    /// The sections the user chose (is an editor of).
    pub fn my_sections(&self) -> Vec<Section> {
        let user = self.env.user();
        self.working_sections()
            .sections
            .into_iter()
            .filter(|s| s.edited_by(&user))
            .collect()
    }

    /// The pages the user's working section lets them see and edit, when one limits them:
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
                .flat_map(|s| self.section_pages(&s.scheme))
                .collect(),
        )
    }

    /// Puts the user's scope into the session's edit guard (ADR-0098).
    pub fn update_section_scope(&mut self) {
        let scope = self.section_scope();
        self.section_pages_cache = scope.clone();
        let tracking = self.revision_tracking();
        if let Some(p) = self.project.as_mut() {
            p.session.scope = scope;
            p.session.tracking = Some(tracking);
        }
    }

    /// Whether page `id` is inside the user's working section (or none limits them).
    pub fn in_section(&self, id: ObjectId) -> bool {
        self.section_pages_cache
            .as_ref()
            .is_none_or(|s| s.contains(&id))
    }

    /// The Define working sections dialog (PRJ-077), as administrator with `admin`.
    pub fn sections_dialog(&self, admin: bool) -> SectionsDialog {
        SectionsDialog {
            admin,
            sections: self.working_sections(),
            active: self.settings.bool(ws::ACTIVE_SETTING),
            entire: self.section_entire,
            add: String::new(),
            error: None,
        }
    }

    /// Complete working section (PDAT-040): Complete pages for the pages of the user's
    /// sections.
    pub fn ask_complete_section(&mut self) -> Result<(), String> {
        let pages: BTreeSet<ObjectId> = self
            .my_sections()
            .iter()
            .flat_map(|s| self.section_pages(&s.scheme))
            .collect();
        if pages.is_empty() {
            return Err("Choose a working section with pages first".into());
        }
        self.ask_complete(false)?;
        if let Some(Dialog::CompleteRevision(d)) = self.dialog.as_mut() {
            d.pages = Some(pages.into_iter().collect());
        }
        Ok(())
    }
}

/// The Define working sections dialog; true when it closes.
pub fn sections_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SectionsDialog,
) -> bool {
    let user = state.env.user();
    let pages: Vec<BTreeSet<ObjectId>> = d
        .sections
        .sections
        .iter()
        .map(|s| state.section_pages(&s.scheme))
        .collect();
    let mut remove = None;
    egui::Grid::new("working_sections")
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Status",
                "Scheme",
                "Description",
                "All editors",
                "My defined working section",
                "Locked by",
                "",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (n, s) in d.sections.sections.iter_mut().enumerate() {
                let overlap = ws::overlaps(&pages, n);
                ui.label(i.tr(if overlap { "Overlaps" } else { "Separate" }))
                    .on_hover_text(format!("{} {}", pages[n].len(), i.tr("page(s)")));
                ui.label(&s.scheme);
                if d.admin {
                    ui.text_edit_singleline(&mut s.description);
                    let mut editors = s.editors.join(", ");
                    if ui.text_edit_singleline(&mut editors).changed() {
                        s.editors = editors
                            .split(',')
                            .map(|e| e.trim().to_uppercase())
                            .filter(|e| !e.is_empty())
                            .collect();
                    }
                } else {
                    ui.label(&s.description);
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
                if d.admin && ui.button(i.tr("Remove")).clicked() {
                    remove = Some(n);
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
        });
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
    use seized_core::command::{Change, CommitError};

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
        a.set_editor(&s.env.user(), true);
        sections.sections.push(a);
        sections.sections.push(Section::new("Section B"));
        s.store_working_sections(&sections, true).unwrap();
        assert_eq!(s.section_pages("Section A"), BTreeSet::from([a1, a2]));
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
        sa.set_editor(&s.env.user(), true);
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
}
