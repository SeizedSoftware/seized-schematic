//! Subprojects (ADR-0098; PRJ-079…081, AUTO-023, API-049): a working section filed off
//! into a project of its own and stored back into the original, the Subprojects dialog and
//! the `subprojects` action.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, Param};
use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::protection::{self, Source};
use seized_core::value::Value;
use seized_core::working_section::{self as ws, Sections};
use seized_store::project_file::OpenMode;

use crate::i18n::I18n;
use crate::state::AppState;

/// The external cross-reference of functions in a subproject (PRJ-079).
pub const XREF_KEY: &str = "cross_reference_external";
/// A page's subproject number (PRJ-080).
pub const NUMBER_KEY: &str = "subproject_number";
/// The project property naming the original (PRJ-080).
pub const SUBPROJECT_OF_KEY: &str = "subproject_of";

/// The page `o` is on (itself for a page).
fn page_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    seized_core::compare::page_of(doc, o)
}

/// How deep `o` hangs below the root: children go before their parents when removed.
fn depth(doc: &Document, o: &Object) -> usize {
    let mut n = 0;
    let mut cur = o.parent.and_then(|p| doc.get(p));
    while let Some(x) = cur {
        n += 1;
        cur = x.parent.and_then(|p| doc.get(p));
    }
    n
}

/// The objects of `doc` on `pages` (the pages included), deepest first.
fn on_pages(doc: &Document, pages: &BTreeSet<ObjectId>) -> Vec<ObjectId> {
    let mut v: Vec<&Object> = doc
        .iter()
        .filter(|o| page_of(doc, o).is_some_and(|p| pages.contains(&p)))
        .collect();
    v.sort_by_key(|o| std::cmp::Reverse(depth(doc, o)));
    v.into_iter().map(|o| o.id).collect()
}

/// The Subprojects dialog (PRJ-079): the sections chosen in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubprojectsDialog {
    pub selected: BTreeSet<String>,
    pub error: Option<String>,
}

impl AppState {
    /// Reopens the current project exclusively unless it is (PRJ-079).
    fn ensure_exclusive(&mut self) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        if p.mode == OpenMode::Exclusive {
            return Ok(());
        }
        let path = p.path.clone();
        self.close_path(&path);
        self.open_project(&path, OpenMode::Exclusive)
            .map_err(|e| format!("The project cannot be opened exclusively: {e}"))?;
        match self.project.as_ref() {
            Some(p) if p.path == path && p.mode == OpenMode::Exclusive => Ok(()),
            _ => Err("The project cannot be opened exclusively".into()),
        }
    }

    /// The file of section `s`'s subproject.
    fn subproject_file(&self, s: &ws::Section) -> Result<PathBuf, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let dir = if s.directory.trim().is_empty() {
            p.path.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            PathBuf::from(s.directory.trim())
        };
        Ok(dir.join(format!(
            "{}.{}",
            ws::subproject_name(&p.name(), s.subproject),
            seized_store::project_file::PROJECT_EXT
        )))
    }

    /// The pages of the original carrying subproject number `n`.
    fn subproject_pages(&self, n: u32) -> BTreeSet<ObjectId> {
        let number = format!("{n:03}");
        self.session()
            .map(|s| {
                s.doc
                    .of_class(seized_core::props::class::PAGE)
                    .filter(|p| p.text(NUMBER_KEY) == number)
                    .map(|p| p.id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Files off section `scheme` as a subproject (PRJ-080). Returns its file.
    pub fn file_off_subproject(&mut self, scheme: &str) -> Result<PathBuf, String> {
        self.ensure_exclusive()?;
        let mut sections = self.working_sections();
        let section = sections
            .get(scheme)
            .cloned()
            .ok_or_else(|| format!("there is no working section {scheme}"))?;
        if section.subproject > 0 {
            return Err(format!(
                "{scheme} is filed off already (#{:03})",
                section.subproject
            ));
        }
        let pages = self.section_pages(scheme);
        if pages.is_empty() {
            return Err(format!(
                "{scheme}: its criteria match no page of the project"
            ));
        }
        // PRJ-079: a section overlapping one already filed off cannot be filed off.
        for other in sections.sections.iter().filter(|s| s.subproject > 0) {
            let theirs = self.subproject_pages(other.subproject);
            if !theirs.is_disjoint(&pages) {
                return Err(format!(
                    "{scheme} overlaps {}, which is filed off as #{:03}",
                    other.scheme, other.subproject
                ));
            }
        }
        let number = sections.next_number(&[]);
        let section = ws::Section {
            subproject: number,
            ..section
        };
        let file = self.subproject_file(&section)?;
        let (source, original_name, xrefs) = {
            let p = self.project.as_ref().ok_or("no project is open")?;
            let doc = &p.session.doc;
            let completion = self.completion();
            // External cross-references: counterparts (same device tag) left outside.
            let mut outside: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in doc.of_class(seized_core::function::CLASS) {
                if let Some(pg) = page_of(doc, f).filter(|pg| !pages.contains(pg)) {
                    let name = doc
                        .get(pg)
                        .map(|o| seized_core::page::PageRef(o).full_name(&self.page_structure))
                        .unwrap_or_default();
                    outside
                        .entry(seized_core::device_tag::shown(doc, f, &completion))
                        .or_default()
                        .push(name);
                }
            }
            let prefix = self.settings.text(ws::XREF_PREFIX_SETTING).to_string();
            let xrefs: Vec<(ObjectId, String)> = doc
                .of_class(seized_core::function::CLASS)
                .filter(|f| page_of(doc, f).is_some_and(|pg| pages.contains(&pg)))
                .filter_map(|f| {
                    let dt = seized_core::device_tag::shown(doc, f, &completion);
                    let at = outside.get(&dt).filter(|_| !dt.is_empty())?;
                    let mut at = at.clone();
                    at.sort();
                    at.dedup();
                    Some((
                        f.id,
                        at.iter()
                            .map(|a| format!("{prefix}{a}"))
                            .collect::<Vec<_>>()
                            .join("\n"),
                    ))
                })
                .collect();
            (p.path.clone(), p.path.display().to_string(), xrefs)
        };
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut copy = seized_store::basic_project::copy_reference(
            &source,
            &dir,
            &name,
            &seized_store::basic_project::CreateOptions::default(),
            self.env.as_ref(),
        )
        .map_err(|e| e.to_string())?;
        {
            let doc = &copy.session.doc;
            let all_pages: BTreeSet<ObjectId> = doc
                .of_class(seized_core::props::class::PAGE)
                .map(|p| p.id)
                .filter(|p| !pages.contains(p))
                .collect();
            let mut changes: Vec<Change> = on_pages(doc, &all_pages)
                .into_iter()
                .map(Change::Remove)
                .collect();
            changes.push(Change::set(
                copy.root,
                SUBPROJECT_OF_KEY,
                Value::Text(format!("{original_name}#{number:03}")),
            ));
            for (id, text) in &xrefs {
                changes.push(Change::set(*id, XREF_KEY, Value::Text(text.clone())));
                if let Some(o) = doc.get(*id) {
                    changes.push(protection::set_source(o, Source::Subproject, true));
                }
            }
            // "Only extend": what the subproject brings may only be added to.
            if section.only_extend {
                let xref_ids: BTreeSet<ObjectId> = xrefs.iter().map(|(id, _)| *id).collect();
                for id in on_pages(doc, &pages) {
                    if let Some(o) = doc.get(id).filter(|_| !xref_ids.contains(&id)) {
                        changes.push(protection::set_source(o, Source::Subproject, true));
                    }
                }
            }
            copy.session
                .commit_system("File off subproject", changes)
                .map_err(|e| e.to_string())?;
        }
        let copy_db = copy.db_path();
        drop(copy);
        // Sub-subprojects define sections of their own.
        let mut db = seized_store::ProjectDb::open(&copy_db, false).map_err(|e| e.to_string())?;
        seized_store::settings_store::edit_project_layer(&mut db, self.env.now(), |v| {
            v.remove(ws::SETTING);
            v.remove(ws::ACTIVE_SETTING);
        })
        .map_err(|e| e.to_string())?;
        drop(db);
        // The original's section is protected and numbered.
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut changes = Vec::new();
        for id in on_pages(doc, &pages) {
            if let Some(o) = doc.get(id) {
                changes.push(protection::set_source(o, Source::Subproject, true));
                if o.class == seized_core::props::class::PAGE {
                    changes.push(Change::set(
                        id,
                        NUMBER_KEY,
                        Value::Text(format!("{number:03}")),
                    ));
                }
            }
        }
        p.session
            .commit_system("File off subproject", changes)
            .map_err(|e| e.to_string())?;
        if let Some(s) = sections.get_mut(scheme) {
            s.subproject = number;
        }
        let active = self.settings.bool(ws::ACTIVE_SETTING);
        self.store_working_sections(&sections, active)?;
        Ok(file)
    }

    /// Stores section `scheme`'s subproject back (PRJ-081): the original's section pages
    /// replaced by the subproject's; with `update` the subproject stays filed off and the
    /// section protected, else it is removed and the section freed.
    pub fn store_subproject(&mut self, scheme: &str, update: bool) -> Result<(), String> {
        self.ensure_exclusive()?;
        let mut sections = self.working_sections();
        let section = sections
            .get(scheme)
            .cloned()
            .filter(|s| s.subproject > 0)
            .ok_or_else(|| format!("{scheme} is not filed off"))?;
        let file = self.subproject_file(&section)?;
        let sub = seized_store::project_file::open(&file, OpenMode::ReadOnly, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        let sub_doc = &sub.session.doc;
        let sub_pages: BTreeSet<ObjectId> = sub_doc
            .of_class(seized_core::props::class::PAGE)
            .map(|p| p.id)
            .collect();
        let mut incoming: Vec<Object> = sub_doc
            .iter()
            .filter(|o| page_of(sub_doc, o).is_some_and(|p| sub_pages.contains(&p)))
            .cloned()
            .collect();
        incoming.sort_by_key(|o| depth(sub_doc, o));
        drop(sub);
        let original = self.subproject_pages(section.subproject);
        let p = self.project.as_mut().ok_or("no project is open")?;
        // The protection is lifted first: the replacement is not an edit of the section.
        let doc = &p.session.doc;
        let old = on_pages(doc, &original);
        let mut lift = Vec::new();
        for id in &old {
            if let Some(o) = doc.get(*id) {
                lift.push(protection::set_source(o, Source::Subproject, false));
                if protection::device(o) {
                    lift.push(protection::set_device(*id, false));
                }
            }
        }
        p.session
            .commit_system("Store subproject", lift)
            .map_err(|e| e.to_string())?;
        let mut changes: Vec<Change> = old.into_iter().map(Change::Remove).collect();
        for mut o in incoming {
            o.props.remove(XREF_KEY, 0);
            let mut sources = protection::sources(&o);
            sources.retain(|s| *s != Source::Subproject);
            if update {
                sources.push(Source::Subproject);
            }
            let keys: Vec<&str> = sources.iter().map(|s| s.key()).collect();
            if keys.is_empty() {
                o.props.remove(protection::SOURCES_KEY, 0);
            } else {
                o.props
                    .insert_raw(protection::SOURCES_KEY, 0, Value::Text(keys.join(",")));
            }
            if o.class == seized_core::props::class::PAGE {
                if update {
                    o.props.insert_raw(
                        NUMBER_KEY,
                        0,
                        Value::Text(format!("{:03}", section.subproject)),
                    );
                } else {
                    o.props.remove(NUMBER_KEY, 0);
                }
            }
            changes.push(Change::Insert(o));
        }
        p.session
            .commit_system("Store subproject", changes)
            .map_err(|e| e.to_string())?;
        if !update {
            seized_store::project_file::delete(&file, self.env.as_ref())
                .map_err(|e| e.to_string())?;
            if let Some(s) = sections.get_mut(scheme) {
                s.subproject = 0;
            }
            let active = self.settings.bool(ws::ACTIVE_SETTING);
            self.store_working_sections(&sections, active)?;
        }
        Ok(())
    }
}

/// The Subprojects dialog (PRJ-079); true when it closes.
pub fn subprojects_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SubprojectsDialog,
) -> bool {
    let sections: Sections = state.working_sections();
    let pages: Vec<BTreeSet<ObjectId>> = sections
        .sections
        .iter()
        .map(|s| state.section_pages(&s.scheme))
        .collect();
    if let Some(p) = &state.project {
        ui.label(format!("{}: {}", i.tr("Project"), p.name()));
    }
    egui::Grid::new("subprojects").striped(true).show(ui, |ui| {
        for h in [
            "",
            "Status",
            "Subproject",
            "Scheme",
            "Description",
            "Only extend",
        ] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for (n, s) in sections.sections.iter().enumerate() {
            let mut on = d.selected.contains(&s.scheme);
            if ui.checkbox(&mut on, "").changed() {
                if on {
                    d.selected.insert(s.scheme.clone());
                } else {
                    d.selected.remove(&s.scheme);
                }
            }
            let status = if s.subproject > 0 {
                "Filed off"
            } else if pages[n].is_empty() {
                "Cannot be filed off: no page"
            } else if ws::overlaps(&pages, n) {
                "Overlaps"
            } else {
                "Separate"
            };
            ui.label(i.tr(status));
            ui.label(if s.subproject > 0 {
                format!("#{:03}", s.subproject)
            } else {
                String::new()
            });
            ui.label(&s.scheme);
            ui.label(&s.description);
            ui.label(i.tr(if s.only_extend { "Yes" } else { "No" }));
            ui.end_row();
        }
    });
    crate::backstage::show_error(ui, &d.error);
    let mut close = false;
    // File off, Store, or Update (Store keeping it filed off).
    #[derive(Clone, Copy)]
    enum Op {
        FileOff,
        Store,
        Update,
    }
    let mut run = None;
    ui.horizontal(|ui| {
        for (label, op) in [
            ("File off", Op::FileOff),
            ("Store", Op::Store),
            ("Update", Op::Update),
        ] {
            if ui.button(i.tr(label)).clicked() {
                run = Some(op);
            }
        }
        close = ui.button(i.tr("Close")).clicked();
    });
    if let Some(op) = run {
        d.error = None;
        for scheme in d.selected.clone() {
            let result = match op {
                Op::FileOff => state.file_off_subproject(&scheme).map(drop),
                Op::Store => state.store_subproject(&scheme, false),
                Op::Update => state.store_subproject(&scheme, true),
            };
            if let Err(e) = result {
                d.error = Some(format!("{scheme}: {e}"));
                break;
            }
        }
    }
    close
}

/// The `subprojects` action (AUTO-023, API-049).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const PARAMS: &[Param] = &[
        Param::required("TYPE", "FILEOFF or STORE").one_of(&["FILEOFF", "STORE"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("SPNR", "STORE: the subproject number", ""),
        Param::optional(
            "SCHEME",
            "FILEOFF: the working section's page filter scheme",
            "",
        ),
        Param::optional(
            "DESTINATIONPATH",
            "FILEOFF: the folder; the project's without",
            "",
        ),
        Param::optional(
            "EXPANDONLY",
            "FILEOFF: 1 lets the subproject only be extended",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "subprojects",
            "Subprojects",
            "File off a working section as a subproject, or store a subproject back",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            s.require_project()?;
            match c.get("TYPE").map(str::to_ascii_uppercase).as_deref() {
                Some("FILEOFF") => {
                    let scheme = c
                        .get("SCHEME")
                        .filter(|v| !v.is_empty())
                        .ok_or_else(|| ActionError::InvalidArgument("SCHEME is needed".into()))?
                        .to_string();
                    let mut sections = s.working_sections();
                    if let Some(sec) = sections.get_mut(&scheme) {
                        if let Some(dir) = c.get("DESTINATIONPATH").filter(|v| !v.is_empty()) {
                            sec.directory = dir.to_string();
                        }
                        sec.only_extend = c.get("EXPANDONLY") == Some("1");
                    }
                    let active = s.settings.bool(ws::ACTIVE_SETTING);
                    s.store_working_sections(&sections, active)
                        .map_err(ActionError::Failed)?;
                    let file = s
                        .file_off_subproject(&scheme)
                        .map_err(ActionError::Failed)?;
                    c.set("SubprojectFile", file.display().to_string());
                    Ok(())
                }
                Some("STORE") => {
                    let n: u32 = c
                        .get("SPNR")
                        .and_then(|v| v.trim().parse().ok())
                        .ok_or_else(|| {
                            ActionError::InvalidArgument("SPNR is the subproject number".into())
                        })?;
                    let scheme = s
                        .working_sections()
                        .sections
                        .into_iter()
                        .find(|x| x.subproject == n)
                        .map(|x| x.scheme)
                        .ok_or_else(|| {
                            ActionError::Failed(format!("no subproject #{n:03} is filed off"))
                        })?;
                    s.store_subproject(&scheme, false)
                        .map_err(ActionError::Failed)
                }
                _ => Err(ActionError::InvalidArgument(
                    "TYPE is FILEOFF or STORE".into(),
                )),
            }
        },
    );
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
        // Saved, as the filter dialog saves them: reopening the project reloads them.
        let set = s.page_filter.schemes.clone();
        s.save_scheme_set(&set).unwrap();
    }

    fn rename(s: &mut AppState, page: ObjectId, name: &str) -> Result<(), CommitError> {
        s.project.as_mut().unwrap().session.commit(
            "x",
            vec![Change::set(page, "page_name", Value::Text(name.into()))],
        )
    }

    fn coil(s: &mut AppState, page: ObjectId, x: f64) -> ObjectId {
        let f = s
            .place_symbol(
                page,
                seized_geom::Point::new(x, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "dt",
                vec![Change::set(
                    f,
                    seized_core::identifier::Block::Device.key(),
                    Value::Text("K1".into()),
                )],
            )
            .unwrap();
        f
    }

    #[test]
    fn a_section_files_off_and_its_edits_come_back() {
        // PRJ-080, PRJ-081 acceptance: after filing off the original's section is
        // protected and the subproject holds copies; a page edited in the subproject equals
        // the original's after storing back, and the protection is gone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let a = s.create_page("1", ty, "", "A1", "").unwrap();
        let b = s.create_page("2", ty, "", "B1", "").unwrap();
        let k_a = coil(&mut s, a, 100.0);
        coil(&mut s, b, 100.0);
        page_scheme(&mut s, "Section A", "A*");
        page_scheme(&mut s, "Section B", "B*");
        let mut sections = Sections::default();
        sections.sections.push(ws::Section::new("Section A"));
        sections.sections.push(ws::Section::new("Section B"));
        s.store_working_sections(&sections, false).unwrap();
        let file = s.file_off_subproject("Section A").unwrap();
        assert!(file.ends_with("P#001.ssch"), "{}", file.display());
        assert_eq!(s.project.as_ref().unwrap().mode, OpenMode::Exclusive);
        assert!(
            rename(&mut s, a, "9").is_err(),
            "the original's section is protected"
        );
        rename(&mut s, b, "8").unwrap();
        assert_eq!(s.working_sections().get("Section A").unwrap().subproject, 1);
        {
            let mut sub =
                seized_store::project_file::open(&file, OpenMode::Default, s.env.as_ref()).unwrap();
            let doc = &sub.session.doc;
            assert!(doc.get(a).is_some() && doc.get(b).is_none());
            assert_eq!(
                doc.get(k_a).unwrap().text(XREF_KEY),
                "=B1/2",
                "the counterpart's page"
            );
            assert!(
                doc.get(sub.root)
                    .unwrap()
                    .text(SUBPROJECT_OF_KEY)
                    .ends_with("#001")
            );
            sub.session
                .commit(
                    "edit",
                    vec![Change::set(a, "page_name", Value::Text("7".into()))],
                )
                .unwrap();
        }
        s.store_subproject("Section A", false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(a).unwrap().text("page_name"), "7");
        assert!(doc.get(k_a).unwrap().text(XREF_KEY).is_empty());
        assert!(!file.exists(), "the subproject goes");
        assert_eq!(s.working_sections().get("Section A").unwrap().subproject, 0);
        rename(&mut s, a, "6").unwrap();
    }

    #[test]
    fn a_section_overlapping_a_filed_off_one_cannot_be_filed_off() {
        // PRJ-079 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        s.create_page("1", ty, "", "A1", "").unwrap();
        s.create_page("2", ty, "", "A2", "").unwrap();
        page_scheme(&mut s, "A1 only", "A1");
        page_scheme(&mut s, "All A", "A*");
        let mut sections = Sections::default();
        sections.sections.push(ws::Section::new("A1 only"));
        sections.sections.push(ws::Section::new("All A"));
        s.store_working_sections(&sections, false).unwrap();
        s.file_off_subproject("A1 only").unwrap();
        let err = s.file_off_subproject("All A").unwrap_err();
        assert!(err.contains("overlaps"), "{err}");
    }
}
