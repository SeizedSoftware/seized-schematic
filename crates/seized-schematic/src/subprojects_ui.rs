//! Subprojects (ADR-0098; PRJ-079…081, AUTO-023, API-049): a working section filed off
//! into a project of its own and stored back into the original, the Subprojects dialog and
//! the `subprojects` action.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, Param};
use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::protection::{self, Source};
use seized_core::value::Value;
use seized_core::working_section::{self as ws, Sections};
use seized_core::xref::EXTERNAL_KEY;
use seized_store::project_file::OpenMode;

use crate::i18n::I18n;
use crate::state::AppState;

/// The project property naming the original (PRJ-080).
pub const SUBPROJECT_OF_KEY: &str = "subproject_of";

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

/// The objects of `doc` on or in `members` (themselves included), deepest first.
fn objects_of(doc: &Document, members: &BTreeSet<ObjectId>) -> Vec<ObjectId> {
    let mut v: Vec<&Object> = doc
        .iter()
        .filter(|o| ws::member_of(doc, o.id).is_some_and(|m| members.contains(&m)))
        .collect();
    v.sort_by_key(|o| std::cmp::Reverse(depth(doc, o)));
    v.into_iter().map(|o| o.id).collect()
}

/// The segments above `members` that are no members: segments nest, so a section can hold
/// one without the one it lies below.
fn carriers(doc: &Document, members: &BTreeSet<ObjectId>) -> BTreeSet<ObjectId> {
    let mut out = BTreeSet::new();
    for m in members {
        let mut at = doc.get(*m).and_then(|o| o.parent);
        while let Some(o) = at.and_then(|id| doc.get(id)) {
            if ws::is_member(&o.class) && !members.contains(&o.id) {
                out.insert(o.id);
            }
            at = o.parent;
        }
    }
    out
}

/// The members of the subproject numbered `n`, or of any with 0.
fn filed_off(doc: &Document, n: u32) -> BTreeSet<ObjectId> {
    let number = format!("{n:03}");
    doc.iter()
        .filter(|o| ws::is_member(&o.class))
        .filter(|o| {
            let t = o.text(ws::NUMBER_KEY);
            !t.is_empty() && (n == 0 || t == number)
        })
        .map(|o| o.id)
        .collect()
}

/// The changes protecting the structure identifiers the filed-off pages and devices use, and
/// freeing those they no longer do (PRJ-080).
fn protect_identifiers(doc: &Document) -> Vec<Change> {
    use seized_core::identifier_db as idb;
    let members = filed_off(doc, 0);
    let used: BTreeSet<(&str, &str)> = objects_of(doc, &members)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .flat_map(|o| {
            seized_core::identifier::PAGE_BLOCKS
                .iter()
                .map(|b| (b.key(), o.text(b.key())))
        })
        .collect();
    doc.of_class(idb::CLASS)
        .filter_map(|o| {
            let r = idb::IdentifierRef(o);
            let on = r
                .block()
                .is_some_and(|b| used.contains(&(b.key(), r.identifier())));
            let is = protection::sources(o).contains(&Source::Subproject);
            (on != is).then(|| protection::set_source(o, Source::Subproject, on))
        })
        .collect()
}

/// How a member is named in the messages about storing a subproject back.
fn name_of(doc: &Document, o: &Object, st: &seized_core::page::PageStructure) -> String {
    if o.class == seized_core::props::class::PAGE {
        seized_core::page::PageRef(o).full_name(st)
    } else if o.class == seized_core::layout_space::CLASS {
        o.text(seized_core::layout_space::NAME_KEY).to_string()
    } else {
        seized_core::segments::full_designation(doc, o)
    }
}

/// What storing a subproject back came to (PRJ-081).
#[derive(Debug, Clone, PartialEq)]
pub enum Stored {
    Done,
    /// Nothing is stored: these findings are in message management, for the user to decide.
    Ask(Vec<String>),
}

/// The state of a section in the Subprojects dialog (PRJ-079).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Its criteria match nothing in the project.
    Empty,
    Overlaps,
    /// It shares objects with a section already filed off.
    OverlapsFiledOff,
    /// Pages of it are being revised.
    Revised,
    /// In the project, separate: never filed off, or stored back.
    Stored,
    FiledOff,
    /// Filed off, and its project is not where it was put.
    Missing,
}

impl Status {
    fn shown(self) -> (&'static str, &'static str) {
        match self {
            Status::Empty => ("✖", "Cannot be filed off: the criteria match nothing"),
            Status::Overlaps => ("⚠", "Overlaps, can be filed off"),
            Status::OverlapsFiledOff => ("✖", "Cannot be filed off: overlaps a filed-off section"),
            Status::Revised => ("✖", "Cannot be filed off: the section is being revised"),
            Status::Stored => ("✔", "Stored"),
            Status::FiledOff => ("➡", "Filed off"),
            Status::Missing => ("✖", "Filed off, its project is not in the directory"),
        }
    }

    fn can_file_off(self) -> bool {
        matches!(self, Status::Overlaps | Status::Stored)
    }
}

/// The Subprojects dialog (PRJ-079): the sections chosen in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubprojectsDialog {
    pub selected: BTreeSet<String>,
    /// The section whose subproject storing back asks about, whether it stays filed off, and
    /// what was found (PRJ-081).
    pub ask: Option<(String, bool, Vec<String>)>,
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

    /// The state of every section, in their order (PRJ-079).
    pub fn subproject_status(&self, sections: &Sections) -> Vec<Status> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let members: Vec<BTreeSet<ObjectId>> = sections
            .sections
            .iter()
            .map(|s| self.section_members(&s.scheme))
            .collect();
        let gone = filed_off(doc, 0);
        sections
            .sections
            .iter()
            .enumerate()
            .map(|(n, s)| {
                let m = &members[n];
                if s.subproject > 0 {
                    return match self.subproject_file(s) {
                        Ok(f) if f.exists() => Status::FiledOff,
                        _ => Status::Missing,
                    };
                }
                let draft = |id: &ObjectId| {
                    doc.get(*id).is_some_and(|o| {
                        o.get(seized_core::revision::DRAFT_KEY) == Some(&Value::Bool(true))
                    })
                };
                if m.is_empty() {
                    Status::Empty
                } else if !m.is_disjoint(&gone) {
                    Status::OverlapsFiledOff
                } else if m.iter().any(draft) {
                    Status::Revised
                } else if ws::overlaps(&members, n) {
                    Status::Overlaps
                } else {
                    Status::Stored
                }
            })
            .collect()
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
        let members = self.section_members(scheme);
        let doc = &self.session().ok_or("no project is open")?.doc;
        // PRJ-079: a section overlapping one already filed off cannot be filed off.
        for other in sections.sections.iter().filter(|s| s.subproject > 0) {
            if !filed_off(doc, other.subproject).is_disjoint(&members) {
                return Err(format!(
                    "{scheme} overlaps {}, which is filed off as #{:03}",
                    other.scheme, other.subproject
                ));
            }
        }
        let at = sections.sections.iter().position(|s| s.scheme == scheme);
        let status = at.map(|n| self.subproject_status(&sections)[n]);
        if let Some(status) = status.filter(|s| !s.can_file_off()) {
            return Err(format!("{scheme}: {}", status.shown().1));
        }
        let number = sections.next_number(&[]);
        let section = ws::Section {
            subproject: number,
            ..section
        };
        let file = self.subproject_file(&section)?;
        let (source, original_name, xrefs) = {
            let p = self.project.as_ref().ok_or("no project is open")?;
            let prefix = self.settings.text(ws::XREF_PREFIX_SETTING).to_string();
            let ctx = self.derived().ok_or("no project is open")?;
            let xrefs = ws::external_references(&ctx, &members, &prefix);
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
            // Everything of the other sections goes but the segments the kept ones lie below.
            let carriers = carriers(doc, &members);
            let others: BTreeSet<ObjectId> = doc
                .iter()
                .filter(|o| ws::is_member(&o.class))
                .map(|o| o.id)
                .filter(|id| !members.contains(id) && !carriers.contains(id))
                .collect();
            let mut changes: Vec<Change> = objects_of(doc, &others)
                .into_iter()
                .map(Change::Remove)
                .collect();
            for id in &carriers {
                if let Some(o) = doc.get(*id) {
                    changes.push(protection::set_source(o, Source::Subproject, true));
                }
            }
            changes.push(Change::set(
                copy.root,
                SUBPROJECT_OF_KEY,
                Value::Text(format!("{original_name}#{number:03}")),
            ));
            for (id, text) in &xrefs {
                changes.push(Change::set(*id, EXTERNAL_KEY, Value::Text(text.clone())));
                if let Some(o) = doc.get(*id) {
                    changes.push(protection::set_source(o, Source::Subproject, true));
                }
            }
            // "Only extend": what the subproject brings may only be added to.
            if section.only_extend {
                let xref_ids: BTreeSet<ObjectId> = xrefs.iter().map(|(id, _)| *id).collect();
                for id in objects_of(doc, &members) {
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
        for id in objects_of(doc, &members) {
            if let Some(o) = doc.get(id) {
                changes.push(protection::set_source(o, Source::Subproject, true));
                if ws::is_member(&o.class) {
                    changes.push(Change::set(
                        id,
                        ws::NUMBER_KEY,
                        Value::Text(format!("{number:03}")),
                    ));
                }
            }
        }
        p.session
            .commit_system("File off subproject", changes)
            .map_err(|e| e.to_string())?;
        let identifiers = protect_identifiers(&p.session.doc);
        p.session
            .commit_system("File off subproject", identifiers)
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
    /// section protected, else it is removed and the section freed. What the user should
    /// know first is asked, unless `anyway`, and listed in message management.
    pub fn store_subproject(
        &mut self,
        scheme: &str,
        update: bool,
        anyway: bool,
    ) -> Result<Stored, String> {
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
        let (original, theirs, kept) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let original = filed_off(doc, section.subproject);
            // The segments the section's lie below came along only to carry them.
            let theirs: BTreeSet<ObjectId> = sub_doc
                .iter()
                .filter(|o| ws::is_member(&o.class))
                .map(|o| o.id)
                .filter(|id| original.contains(id) || doc.get(*id).is_none())
                .collect();
            // A deleted segment stays while others than the section's lie below it.
            let kept: BTreeSet<ObjectId> = carriers(
                doc,
                &doc.iter()
                    .filter(|o| ws::is_member(&o.class) && !original.contains(&o.id))
                    .map(|o| o.id)
                    .collect(),
            )
            .into_iter()
            .filter(|id| original.contains(id) && !theirs.contains(id))
            .collect();
            (original, theirs, kept)
        };
        let messages = self.store_messages(&section, sub_doc, &original, &theirs, &kept);
        self.replace_store_messages(&messages)?;
        if !messages.is_empty() && !anyway {
            return Ok(Stored::Ask(messages.into_iter().map(|m| m.0).collect()));
        }
        let mut incoming: Vec<Object> = objects_of(sub_doc, &theirs)
            .into_iter()
            .filter_map(|id| sub_doc.get(id).cloned())
            .collect();
        incoming.sort_by_key(|o| depth(sub_doc, o));
        drop(sub);
        let p = self.project.as_mut().ok_or("no project is open")?;
        // The protection is lifted first: the replacement is not an edit of the section.
        let doc = &p.session.doc;
        let old = objects_of(doc, &original);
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
        let doc = &p.session.doc;
        let mut changes: Vec<Change> = Vec::new();
        for id in old {
            if ws::member_of(doc, id).is_some_and(|m| kept.contains(&m)) {
                if kept.contains(&id) {
                    changes.push(Change::SetProp {
                        id,
                        key: ws::NUMBER_KEY.into(),
                        slot: 0,
                        value: None,
                    });
                }
            } else {
                changes.push(Change::Remove(id));
            }
        }
        for mut o in incoming {
            o.props.remove(EXTERNAL_KEY, 0);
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
            if ws::is_member(&o.class) {
                if update {
                    o.props.insert_raw(
                        ws::NUMBER_KEY,
                        0,
                        Value::Text(format!("{:03}", section.subproject)),
                    );
                } else {
                    o.props.remove(ws::NUMBER_KEY, 0);
                }
            }
            changes.push(Change::Insert(o));
        }
        p.session
            .commit_system("Store subproject", changes)
            .map_err(|e| e.to_string())?;
        // PRJ-081: structure identifiers the subproject added join the original's, at their
        // alphabetical place; those of what is still filed off stay protected.
        let mut identifiers = protect_identifiers(&p.session.doc);
        identifiers.extend(seized_core::identifier_db::register_used(
            &p.session.doc,
            p.root,
        ));
        p.session
            .commit_system("Store subproject", identifiers)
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
        Ok(Stored::Done)
    }

    /// What the user should know before a subproject replaces its section (PRJ-081): the
    /// text, and the message for message management.
    fn store_messages(
        &self,
        section: &ws::Section,
        sub: &Document,
        original: &BTreeSet<ObjectId>,
        theirs: &BTreeSet<ObjectId>,
        kept: &BTreeSet<ObjectId>,
    ) -> Vec<(String, Object)> {
        use seized_core::check::{self, numbers};
        let Some(p) = self.project.as_ref() else {
            return Vec::new();
        };
        let doc = &p.session.doc;
        let mut found: Vec<(u32, String, ObjectId)> = Vec::new();
        // The section was protected when it was filed off: what is not has been freed to be
        // changed, or added since.
        let changed: BTreeSet<ObjectId> = objects_of(doc, original)
            .into_iter()
            .filter(|id| {
                doc.get(*id).is_some_and(|o| {
                    protection::PROTECTABLE.contains(&o.class.as_str())
                        && !(protection::sources(o).contains(&Source::Subproject)
                            && protection::own(o))
                })
            })
            .filter_map(|id| ws::member_of(doc, id))
            .collect();
        for o in changed.iter().filter_map(|id| doc.get(*id)) {
            let name = name_of(doc, o, &self.page_structure);
            found.push((numbers::SUBPROJECT_ORIGINAL_CHANGED, name, o.id));
        }
        let covered = self.section_members_in(&section.scheme, sub);
        for o in theirs.difference(&covered).filter_map(|id| sub.get(*id)) {
            let name = name_of(sub, o, &self.page_structure);
            found.push((numbers::SUBPROJECT_OUTSIDE_SECTION, name, o.id));
        }
        for o in kept.iter().filter_map(|id| doc.get(*id)) {
            let name = name_of(doc, o, &self.page_structure);
            found.push((numbers::SUBPROJECT_KEPT, name, o.id));
        }
        found
            .into_iter()
            .map(|(number, name, id)| {
                let page = doc
                    .get(id)
                    .filter(|o| o.class == seized_core::props::class::PAGE)
                    .map(|o| o.id);
                let m = check::raised_message(
                    p.root,
                    MESSAGES_FROM,
                    number,
                    check::Category::Warning,
                    &[format!("#{:03}", section.subproject), name],
                    Some(id),
                    page,
                );
                (check::text_of(&m, |t| self.i18n.tr(t).to_string()), m)
            })
            .collect()
    }

    /// Puts the messages about storing a subproject in place of the last ones.
    fn replace_store_messages(&mut self, messages: &[(String, Object)]) -> Result<(), String> {
        use seized_core::check;
        let session = &mut self.project.as_mut().ok_or("no project is open")?.session;
        let changes: Vec<Change> = session
            .doc
            .of_class(check::MESSAGE_CLASS)
            .filter(|m| m.text(check::GENERATOR_KEY) == MESSAGES_FROM)
            .map(|m| Change::Remove(m.id))
            .chain(messages.iter().map(|(_, m)| Change::Insert(m.clone())))
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        session
            .commit_system("Store subproject", changes)
            .map_err(|e| e.to_string())
            .map(drop)
    }
}

/// What the messages about storing subprojects name as their origin.
const MESSAGES_FROM: &str = "Subprojects";

/// The Subprojects dialog (PRJ-079); true when it closes.
pub fn subprojects_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SubprojectsDialog,
) -> bool {
    let mut sections: Sections = state.working_sections();
    let before = sections.clone();
    let status = state.subproject_status(&sections);
    if let Some(p) = &state.project {
        ui.label(format!("{}: {}", i.tr("Project"), p.name()));
    }
    let project_dir = state
        .project
        .as_ref()
        .and_then(|p| p.path.parent())
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    // Editing the columns waits for the question about storing back.
    let free = d.ask.is_none();
    ui.add_enabled_ui(free, |ui| {
        egui::Grid::new("subprojects").striped(true).show(ui, |ui| {
            for h in [
                "",
                "Status",
                "Subproject",
                "Scheme",
                "Description",
                "Directory",
                "Only extend",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (n, s) in sections.sections.iter_mut().enumerate() {
                let mut on = d.selected.contains(&s.scheme);
                let check = ui.checkbox(&mut on, "");
                if check.changed() {
                    if on {
                        d.selected.insert(s.scheme.clone());
                    } else {
                        d.selected.remove(&s.scheme);
                    }
                }
                let (icon, text) = status[n].shown();
                ui.label(format!("{icon} {}", i.tr(text)));
                ui.label(if s.subproject > 0 {
                    format!("#{:03}", s.subproject)
                } else {
                    String::new()
                });
                let l = ui.label(&s.scheme);
                check.labelled_by(l.id);
                ui.label(&s.description);
                // Where a filed-off subproject lies cannot change.
                ui.add_enabled_ui(s.subproject == 0, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut s.directory).hint_text(&project_dir),
                        )
                        .labelled_by(l.id);
                        if ui.button("…").on_hover_text(i.tr("Browse…")).clicked()
                            && let Some(dir) = state.picker.pick_folder(&state.projects_dir)
                        {
                            s.directory = dir.display().to_string();
                        }
                    });
                });
                ui.add_enabled(
                    s.subproject == 0,
                    egui::Checkbox::without_text(&mut s.only_extend),
                )
                .on_hover_text(
                    i.tr("Objects can be added to the subproject, not changed or deleted"),
                )
                .labelled_by(l.id);
                ui.end_row();
            }
        });
    });
    if sections != before {
        let active = state.settings.bool(ws::ACTIVE_SETTING);
        if let Err(e) = state.store_working_sections(&sections, active) {
            d.error = Some(e);
        }
    }
    crate::backstage::show_error(ui, &d.error);
    if let Some((scheme, update, found)) = d.ask.clone() {
        ui.separator();
        ui.strong(format!(
            "{scheme}: {}",
            i.tr("Store the subproject anyway?")
        ));
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                for f in &found {
                    ui.label(f);
                }
            });
        ui.weak(i.tr("The messages are in message management too."));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Store anyway")).clicked() {
                d.ask = None;
                match state.store_subproject(&scheme, update, true) {
                    Ok(_) => {
                        d.selected.remove(&scheme);
                        store_all(state, d, update);
                    }
                    Err(e) => d.error = Some(format!("{scheme}: {e}")),
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.ask = None;
            }
        });
        return false;
    }
    let chosen: Vec<(&ws::Section, Status)> = sections
        .sections
        .iter()
        .zip(status)
        .filter(|(s, _)| d.selected.contains(&s.scheme))
        .collect();
    // PRJ-079 acceptance: a section overlapping a filed-off one cannot be filed off.
    let can_file_off = !chosen.is_empty() && chosen.iter().all(|(_, s)| s.can_file_off());
    let can_store = !chosen.is_empty() && chosen.iter().all(|(_, s)| *s == Status::FiledOff);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(can_file_off, egui::Button::new(i.tr("File off")))
            .clicked()
        {
            d.error = None;
            for scheme in d.selected.clone() {
                if let Err(e) = state.file_off_subproject(&scheme) {
                    d.error = Some(format!("{scheme}: {e}"));
                    break;
                }
            }
        }
        for (label, update) in [("Store", false), ("Update", true)] {
            if ui
                .add_enabled(can_store, egui::Button::new(i.tr(label)))
                .clicked()
            {
                d.error = None;
                store_all(state, d, update);
            }
        }
        ui.button(i.tr("Close")).clicked()
    })
    .inner
}

/// Stores the chosen subprojects back until one asks or fails.
fn store_all(state: &mut AppState, d: &mut SubprojectsDialog, update: bool) {
    for scheme in d.selected.clone() {
        match state.store_subproject(&scheme, update, false) {
            Ok(Stored::Done) => {
                d.selected.remove(&scheme);
            }
            Ok(Stored::Ask(found)) => {
                d.ask = Some((scheme, update, found));
                return;
            }
            Err(e) => {
                d.error = Some(format!("{scheme}: {e}"));
                return;
            }
        }
    }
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
        Param::optional(
            "STOREANYWAY",
            "STORE: 1 stores although the section was changed in the original or the subproject holds more than it",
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
                    let anyway = c.get("STOREANYWAY") == Some("1");
                    match s
                        .store_subproject(&scheme, false, anyway)
                        .map_err(ActionError::Failed)?
                    {
                        Stored::Done => Ok(()),
                        Stored::Ask(found) => Err(ActionError::Failed(format!(
                            "{} (STOREANYWAY:1 stores it anyway)",
                            found.join("; ")
                        ))),
                    }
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
    use crate::actions::tests::{Checked, test_state};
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
        // Its auxiliary function on the other section's page.
        let k_b = coil(&mut s, b, 100.0);
        let main = seized_core::function::MAIN_KEY;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "aux",
                vec![
                    Change::set(k_b, main, Value::Bool(false)),
                    Change::set(
                        k_b,
                        seized_core::identifier::Block::FunctionDesignation.key(),
                        Value::Text("A1".into()),
                    ),
                ],
            )
            .unwrap();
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
            let outside = doc.get(k_a).unwrap().text(EXTERNAL_KEY);
            assert!(
                outside.starts_with("NO ") && outside.contains("=B1/2"),
                "the counterpart as its contact image has it: {outside}"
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
        assert_eq!(
            s.store_subproject("Section A", false, false).unwrap(),
            Stored::Done
        );
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(a).unwrap().text("page_name"), "7");
        assert!(doc.get(k_a).unwrap().text(EXTERNAL_KEY).is_empty());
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

    /// A project of two sections by function designation, A and B, with a page each.
    fn two_sections(dir: &Path) -> (Checked, ObjectId, ObjectId) {
        let mut s = test_state(dir);
        s.create_project(dir, "P").unwrap();
        let ty = seized_core::PageType::SchematicMultiLine;
        let a = s.create_page("1", ty, "", "A1", "").unwrap();
        let b = s.create_page("2", ty, "", "B1", "").unwrap();
        page_scheme(&mut s, "Section A", "A*");
        page_scheme(&mut s, "Section B", "B*");
        let mut sections = Sections::default();
        sections.sections.push(ws::Section::new("Section A"));
        sections.sections.push(ws::Section::new("Section B"));
        s.store_working_sections(&sections, false).unwrap();
        (s, a, b)
    }

    #[test]
    fn storing_back_asks_when_the_original_was_changed() {
        // PRJ-081: the section freed and changed in the original, and a page of the
        // subproject outside its section, are asked about and listed as messages.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, a, _) = two_sections(tmp.path());
        let file = s.file_off_subproject("Section A").unwrap();
        {
            let session = &mut s.project.as_mut().unwrap().session;
            session
                .commit_system("lift", vec![protection::set_suspended(a, true)])
                .unwrap();
            let mut sub =
                seized_store::project_file::open(&file, OpenMode::Default, s.env.as_ref()).unwrap();
            let page = sub.session.doc.get(a).unwrap().clone();
            let mut other = Object::new(&page.class);
            other.parent = page.parent;
            other.props = page.props.clone();
            other.props.insert_raw(
                seized_core::identifier::Block::FunctionDesignation.key(),
                0,
                Value::Text("C1".into()),
            );
            sub.session
                .commit_system("page", vec![Change::Insert(other)])
                .unwrap();
        }
        let Stored::Ask(found) = s.store_subproject("Section A", false, false).unwrap() else {
            panic!("nothing asked");
        };
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("changed in the original"), "{found:?}");
        assert!(
            found[1].contains("outside the working section"),
            "{found:?}"
        );
        assert!(file.exists(), "nothing is stored yet");
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.of_class(seized_core::check::MESSAGE_CLASS).count(),
            2,
            "in message management"
        );
        assert_eq!(
            s.store_subproject("Section A", false, true).unwrap(),
            Stored::Done
        );
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.of_class(seized_core::props::class::PAGE).count(), 3);
        // The function designation the subproject added is in the original's table.
        let block = seized_core::identifier::Block::FunctionDesignation;
        let ids: Vec<&str> = seized_core::identifier_db::identifiers(doc, block)
            .iter()
            .map(|r| r.identifier())
            .collect();
        assert_eq!(ids, ["A1", "B1", "C1"]);
        assert!(
            doc.of_class(seized_core::identifier_db::CLASS)
                .all(|o| protection::sources(o).is_empty()),
            "no identifier stays protected"
        );
    }

    #[test]
    fn external_cross_references_keep_the_order_of_the_list() {
        // PRJ-079: a coil in the section with contacts inside and outside shows both in its
        // contact image; interruption points refer to their counterpart outside.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, a, b) = two_sections(tmp.path());
        let k = coil(&mut s, a, 100.0);
        let ip = |page, x: f64| {
            let mut o = Object::new(seized_core::interruption::CLASS);
            o.parent = Some(page);
            for (key, v) in [
                (
                    seized_core::identifier::Block::Device.key(),
                    Value::Text("L1".into()),
                ),
                (
                    seized_core::graphics::GEOMETRY_KEY,
                    Value::Shape(seized_geom::Shape::Point {
                        at: seized_geom::Point::new(x, 50.0),
                    }),
                ),
            ] {
                o.props.insert_raw(key, 0, v);
            }
            o
        };
        let (left, right) = (ip(a, 300.0), ip(b, 10.0));
        let point = left.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("points", vec![Change::Insert(left), Change::Insert(right)])
            .unwrap();
        let outside = {
            let members = s.section_members("Section A");
            let ctx = s.derived().unwrap();
            ws::external_references(&ctx, &members, "ext:")
        };
        assert!(outside.iter().all(|(id, _)| *id != k), "{outside:?}");
        let text = &outside
            .iter()
            .find(|(id, _)| *id == point)
            .expect("the point refers outside")
            .1;
        assert!(text.starts_with("ext:=B1/2"), "{text}");
        let file = s.file_off_subproject("Section A").unwrap();
        s.close_path(&tmp.path().join("P.ssch"));
        s.open_project(&file, OpenMode::Default).unwrap();
        let ctx = s.derived().unwrap();
        let shown = seized_core::derived::value(
            &ctx,
            ctx.doc.get(point).unwrap(),
            seized_core::xref::KEY,
            0,
        );
        let shown = shown.as_ref().and_then(Value::as_text).unwrap_or_default();
        assert!(shown.contains("=B1/2"), "shown in the subproject: {shown}");
    }

    #[test]
    fn layout_spaces_go_with_their_section() {
        // PRJ-080: the section's layout spaces are copied, protected and numbered too.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, ..) = two_sections(tmp.path());
        let root = s.project.as_ref().unwrap().root;
        let space = |f: &str| {
            let mut o = Object::new(seized_core::layout_space::CLASS);
            o.parent = Some(root);
            o.props.insert_raw(
                seized_core::layout_space::NAME_KEY,
                0,
                Value::Text(f.into()),
            );
            o.props.insert_raw(
                seized_core::identifier::Block::FunctionDesignation.key(),
                0,
                Value::Text(f.into()),
            );
            o
        };
        let (x, y) = (space("A1"), space("B1"));
        let (in_a, in_b) = (x.id, y.id);
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("spaces", vec![Change::Insert(x), Change::Insert(y)])
            .unwrap();
        let file = s.file_off_subproject("Section A").unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(protection::own(doc.get(in_a).unwrap()));
        assert_eq!(doc.get(in_a).unwrap().text(ws::NUMBER_KEY), "001");
        assert!(!protection::own(doc.get(in_b).unwrap()));
        {
            let sub = seized_store::project_file::open(&file, OpenMode::ReadOnly, s.env.as_ref())
                .unwrap();
            assert!(sub.session.doc.get(in_a).is_some());
            assert!(sub.session.doc.get(in_b).is_none());
        }
        s.store_subproject("Section A", false, false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(!protection::own(doc.get(in_a).unwrap()));
    }
}
