//! Installing the delivered content (T14.7, ADR-0234; spec PRJ-004, MD-007): the macros, the
//! sample basic projects and the sample parts database, made from the data in
//! `seized_core::delivered_circuits` and `seized_core::sample_parts`.
//!
//! They are drawn by an application state of their own in a working folder, the way a user
//! draws and saves them, so their previews, notes and files are those of any other macro or
//! basic project. That takes some seconds, so the first start does it in the background.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use seized_core::PageType;
use seized_core::action::{ActionDef, ActionError, ActionRegistry};
use seized_core::building_automation as ba;
use seized_core::delivered_circuits::{self as dc, Circuit, Drawing, MacroKind, Sample};
use seized_core::identifier::Block;
use seized_core::macros::{Kind, Variant};
use seized_core::master_data as md;
use seized_core::object::ObjectId;
use seized_core::value::{Lang, MlText, Value};
use seized_geom::pt;
use seized_store::basic_project::BASIC_EXT;
use seized_store::macro_file;
use seized_store::parts_store::PartsDb;
use seized_store::project_file::FixedEnv;
use seized_store::settings_store::ConfigDirs;

use crate::state::AppState;
use crate::template_conversion::{WorkFolder, at};

/// The subfolder of the macros and the basic projects folder the delivered files lie in, apart
/// from the company's own beside it (PRJ-004).
pub const SUBFOLDER: &str = "Seized Schematic";

/// The sample parts database, beside the other master data folders.
const PARTS_FILE: &str = "$(DOCUMENTS)/Seized Schematic Parts/Sample parts.spdb";

/// Where the content goes.
#[derive(Debug, Clone)]
pub struct Target {
    /// The macros folder (`user.macros_dir`).
    pub macros: PathBuf,
    /// The basic projects folder (`user.templates_dir`).
    pub templates: PathBuf,
    /// The sample parts database's file.
    pub parts: PathBuf,
}

impl Target {
    fn macro_file(&self, c: &Circuit) -> PathBuf {
        let kind = match c.kind {
            MacroKind::Window => Kind::Window,
            MacroKind::Symbol => Kind::Symbol,
        };
        macro_file::path_of(&self.macros.join(SUBFOLDER).join(&c.folder), &c.name, kind)
    }

    fn sample_file(&self, s: &Sample) -> PathBuf {
        self.templates
            .join(SUBFOLDER)
            .join(format!("{}.{BASIC_EXT}", s.name))
    }
}

/// Writes every delivered file `target` lacks; files there already, edited or not, stay as
/// they are. How many were written. They are drawn in a working folder first, so a program
/// ended meanwhile leaves no half-written file.
pub fn install(target: &Target) -> Result<usize, String> {
    let work = WorkFolder::new()?;
    let out = work.0.join("out");
    let made = Target {
        macros: out.join("macros"),
        templates: out.join("templates"),
        parts: out.join("parts.spdb"),
    };
    let mut files = Vec::new();
    if !target.parts.exists() {
        create_parts(&made.parts)?;
        files.push((made.parts.clone(), target.parts.clone()));
    }
    let macros: Vec<&Circuit> = dc::circuits()
        .iter()
        .filter(|c| !target.macro_file(c).exists())
        .collect();
    if !macros.is_empty() {
        write_macros(&mut state_in(&work.0), &work.0, &made, &macros)?;
        // The variants of a macro share its file.
        let names: BTreeSet<(PathBuf, PathBuf)> = macros
            .iter()
            .map(|c| (made.macro_file(c), target.macro_file(c)))
            .collect();
        files.extend(names);
    }
    for s in dc::samples() {
        if !target.sample_file(s).exists() {
            write_sample(&mut state_in(&work.0), &work.0, &made, s)?;
            files.push((made.sample_file(s), target.sample_file(s)));
        }
    }
    for (from, to) in &files {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
        }
        std::fs::copy(from, to).map_err(|e| at(to, e))?;
    }
    Ok(files.len())
}

impl AppState {
    /// Puts the settings `paths` and the folders of master data back to what the installation
    /// sets, the delivered sample parts among them while they are there (HDOC-061).
    pub fn load_installed_paths(&mut self, paths: &[&str]) -> Result<(), String> {
        self.activate_directory_scheme(seized_core::scheme::DEFAULT_SCHEME)?;
        for p in paths {
            self.reset_settings(p)?;
        }
        let parts = self.content_target()?.parts;
        if parts.is_file() {
            self.open_parts_database(&parts)?;
        }
        Ok(())
    }

    /// Where the delivered content goes for this user.
    fn content_target(&self) -> Result<Target, String> {
        let parts = self
            .path_vars_of(None)
            .expand(PARTS_FILE)
            .map_err(|e| e.to_string())?;
        Ok(Target {
            macros: self.macros_dir.clone(),
            templates: self.templates_dir.clone(),
            parts: parts.into(),
        })
    }

    /// The first start of a new version (MD-007): the delivered content is installed in the
    /// background, taken over by [`Self::poll_delivered_content`].
    pub fn install_delivered_content_in_background(&mut self) {
        if self.settings.int(md::CONTENT_SETTING) >= md::SHIPPED_DATE {
            return;
        }
        match self.content_target() {
            Ok(target) => {
                self.delivered_content = Some(std::thread::spawn(move || install(&target)));
            }
            Err(e) => self.report_error(e),
        }
    }

    /// Takes over the finished background installation.
    pub fn poll_delivered_content(&mut self) {
        if self
            .delivered_content
            .as_ref()
            .is_some_and(|t| t.is_finished())
            && let Err(e) = self.install_delivered_content()
        {
            self.report_error(e);
        }
    }

    /// Installs the delivered macros, sample basic projects and sample parts the user's
    /// folders lack, or waits for the installation in the background; the sample parts
    /// become the parts database of a user who has none. How many files were written.
    pub fn install_delivered_content(&mut self) -> Result<usize, String> {
        use crate::parts_ui::{DATABASE_SETTING, SOURCE_FILE, SOURCE_SETTING};
        let target = self.content_target()?;
        let n = match self.delivered_content.take() {
            Some(running) => running
                .join()
                .map_err(|_| "Installing the examples failed".to_string())??,
            None => install(&target)?,
        };
        if self.settings.text(DATABASE_SETTING).is_empty()
            && self.settings.text(SOURCE_SETTING) == SOURCE_FILE
        {
            self.open_parts_database(&target.parts)?;
        }
        self.set_setting(md::CONTENT_SETTING, Value::Int(md::SHIPPED_DATE))?;
        self.status = format!("{n} {}", self.i18n.tr("example file(s) installed"));
        Ok(n)
    }

    /// The basic projects a new project can start from without searching: the last ones
    /// used, then the delivered samples.
    pub fn offered_basic_projects(&self) -> Vec<PathBuf> {
        let mut v = self.recent_basic_projects();
        let folder = self.templates_dir.join(SUBFOLDER);
        for s in dc::samples() {
            let file = folder.join(format!("{}.{BASIC_EXT}", s.name));
            if file.is_file() && !v.contains(&file) {
                v.push(file);
            }
        }
        v
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "master.install_examples",
            "Install examples",
            "Install the delivered macros, sample basic projects and sample parts that are missing",
        ),
        |s: &mut AppState, _| {
            s.install_delivered_content()
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
}

/// The sample parts database, written to `file`.
fn create_parts(file: &Path) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    }
    let mut db =
        PartsDb::create(file, seized_core::sample_parts::NAME).map_err(|e| e.to_string())?;
    let changes = seized_core::sample_parts::add(&db.session.doc, db.root)?;
    db.session
        .commit_system("Sample parts", changes)
        .map_err(|e| e.to_string())
}

/// An application state that keeps to folder `work`, with the delivered settings: the
/// content does not depend on the user's, and names the program as its creator.
pub(crate) fn state_in(work: &Path) -> AppState {
    let env = FixedEnv {
        user: seized_core::APP_NAME.into(),
        host: String::new(),
    };
    let config = ConfigDirs::at(work.join("config")).with_documents(work.join("documents"));
    let mut s = AppState::with_config(Box::new(env), config);
    s.apply_settings();
    s
}

/// Adds library `name` to the project unless it is there.
pub(crate) fn need_library(s: &mut AppState, name: &str) -> Result<(), String> {
    use seized_core::project_symbols as ps;
    let p = s.project.as_mut().ok_or("no project is open")?;
    if ps::libraries(&p.session.doc).iter().any(|l| l.name == name) {
        return Ok(());
    }
    let lib = seized_core::symbol_starter::catalogue::named(name)
        .ok_or_else(|| format!("no library {name}"))?;
    let (_, changes) = ps::add(&p.session.doc, p.root, &lib)?;
    p.session
        .commit("Symbol library", changes)
        .map_err(|e| e.to_string())
}

pub(crate) fn draw(s: &mut AppState, page: ObjectId, d: &Drawing<'_>) -> Result<(), String> {
    let completion = s.completion();
    let p = s.project.as_mut().ok_or("no project is open")?;
    d.draw(&mut p.session, page, &completion)
}

fn write_macros(
    s: &mut AppState,
    work: &Path,
    target: &Target,
    circuits: &[&Circuit],
) -> Result<(), String> {
    s.create_project(work, "Macros")?;
    let none = BTreeMap::new();
    for (n, c) in circuits.iter().enumerate() {
        need_library(s, &c.library)?;
        let page_type =
            PageType::from_key(&c.page).ok_or_else(|| format!("no page type {}", c.page))?;
        // Each under a function of its own, so equal DTs are different devices.
        let page = s.create_page("1", page_type, &c.description, &format!("F{n}"), "")?;
        let d = Drawing {
            circuit: c,
            library: &c.library,
            offset: pt(0.0, 0.0),
            names: &none,
            letters: &none,
        };
        draw(s, page, &d)?;
        let elements: Vec<_> = {
            let doc = &s.session().ok_or("no project is open")?.doc;
            // The page's own function only keeps these circuits apart: a cable, which
            // stores the structure it was drawn in, must take that of the page it is put on.
            let own = seized_core::identifier::Block::FunctionDesignation.key();
            seized_core::graphics::elements(doc, page)
                .into_iter()
                .cloned()
                .map(|mut o| {
                    o.props.remove(own, 0);
                    o
                })
                .collect()
        };
        let mut variant = Variant::new(c.letter);
        variant.representation = Some(representation(page_type).code());
        variant.description = c.description.clone();
        let path = target.macro_file(c);
        let kind = Kind::of_path(&path).ok_or("no macro kind")?;
        s.write_macro(
            page,
            &elements,
            &path,
            &c.name,
            kind,
            variant,
            d.handle(),
            true,
        )
        .map_err(|e| format!("{}: {e}", c.name))?;
    }
    Ok(())
}

pub(crate) fn representation(page: PageType) -> seized_core::function::Representation {
    use seized_core::function::Representation as R;
    match page {
        PageType::FluidSchematic => R::FluidPower,
        PageType::Overview => R::Overview,
        PageType::Graphics => R::Graphical,
        _ => R::MultiLine,
    }
}

fn write_sample(
    s: &mut AppState,
    work: &Path,
    target: &Target,
    sample: &Sample,
) -> Result<(), String> {
    draw_sample(s, work, sample)?;
    s.save_basic_project(&target.sample_file(sample))?;
    s.close_project();
    Ok(())
}

fn commit(
    s: &mut AppState,
    label: &str,
    changes: Vec<seized_core::command::Change>,
) -> Result<(), String> {
    let p = s.project.as_mut().ok_or("no project is open")?;
    p.session.commit(label, changes).map_err(|e| e.to_string())
}

/// Draws `sample` as a new project in `dir`, the active project afterwards.
fn draw_sample(s: &mut AppState, dir: &Path, sample: &Sample) -> Result<(), String> {
    use seized_core::project_symbols as ps;
    s.create_project(dir, &sample.name)?;
    need_library(s, &sample.library)?;
    if sample.library != seized_core::symbol_starter::NAME {
        // The project draws with one library: the standard's own.
        let p = s.project.as_mut().ok_or("no project is open")?;
        let changes: Vec<_> = ps::libraries(&p.session.doc)
            .iter()
            .filter(|l| l.name == seized_core::symbol_starter::NAME)
            .flat_map(|l| ps::remove(&p.session.doc, l.id))
            .collect();
        p.session
            .commit("Symbol library", changes)
            .map_err(|e| e.to_string())?;
    }
    for (path, value) in &sample.settings {
        let value = match value {
            toml::Value::Boolean(b) => Value::Bool(*b),
            toml::Value::String(t) => Value::Text(t.clone()),
            v => return Err(format!("{}: {path} = {v}", sample.name)),
        };
        s.set_setting(path, value)?;
    }
    s.set_setting("project.page.plot_frame", Value::Text(sample.frame.clone()))?;
    // PRJ-004: the forms and the frame come with the project.
    {
        let p = s.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let frame = seized_core::plot_frame::named(doc, &sample.frame);
        let mut changes = seized_core::plot_frame::store_copy(doc, &frame)?;
        let own = [ba::FUNCTION_LIST, ba::FUNCTION_LIST_SUMS, ba::BACNET_LIST];
        let own = own.iter().filter(|_| sample.building_automation).copied();
        for name in dc::sample_forms()
            .iter()
            .chain(&sample.forms)
            .map(String::as_str)
            .chain(own)
        {
            let form =
                seized_core::form_starter::named(name).ok_or_else(|| format!("no form {name}"))?;
            changes.extend(seized_core::form::store_copy(doc, form)?);
        }
        changes.push(seized_core::command::Change::set(
            p.root,
            "project_description",
            Value::MlText(MlText::single(Lang::new("en"), sample.description.clone())),
        ));
        p.session
            .commit("Master data", changes)
            .map_err(|e| e.to_string())?;
    }
    if sample.building_automation {
        // PRE-036: its properties exist before the objects carrying them.
        let p = s.project.as_ref().ok_or("no project is open")?;
        let changes = ba::missing(&p.session.doc, p.root)?;
        commit(s, "Function lists", changes)?;
        let page = s.create_page_in(
            "1",
            PageType::ProcessInstrumentation,
            "Automation scheme",
            &[],
        )?;
        let p = s.project.as_ref().ok_or("no project is open")?;
        let changes = ba::sample(&p.session.doc, p.root, page)?;
        commit(s, "Automation scheme", changes)?;
    }
    let central = sample_parts()?;
    let hoses = seized_core::hose::Scheme::din_20066();
    for page in &sample.pages {
        let structure: Vec<(Block, String)> = [
            (Block::FunctionDesignation, &page.function),
            (Block::LocationDesignation, &page.location),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(b, v)| (b, v.clone()))
        .collect();
        let id = s.create_page_in(
            &page.name,
            PageType::from_key(&page.page).ok_or_else(|| format!("no page type {}", page.page))?,
            &page.description,
            &structure,
        )?;
        for dc::Use(name, x, y, names) in &page.circuits {
            let circuit = dc::circuit(name).ok_or_else(|| format!("no circuit {name}"))?;
            let d = Drawing {
                circuit,
                library: &sample.library,
                offset: pt(*x, *y),
                names,
                letters: &sample.letters,
            };
            draw(s, id, &d)?;
        }
        let completion = s.completion();
        let p = s.project.as_mut().ok_or("no project is open")?;
        for h in &page.hoses {
            h.draw(&mut p.session, id, &hoses, &central, &completion)?;
        }
    }
    let completion = s.completion();
    let p = s.project.as_mut().ok_or("no project is open")?;
    let changes = seized_core::sample_parts::assign(&p.session.doc, &central, &completion)?;
    p.session
        .commit("Parts", changes)
        .map_err(|e| e.to_string())?;
    let changes = seized_core::potential::update(&p.session.doc, &p.session.connections);
    p.session
        .commit_system("Potentials", changes)
        .map_err(|e| e.to_string())
}

/// The sample parts as a document, as a parts database holds them.
fn sample_parts() -> Result<seized_core::object::Document, String> {
    let mut s = seized_core::command::Session::new(
        Default::default(),
        seized_core::props::PropertyRegistry::standard(),
    );
    let root = seized_core::parts::new_database(seized_core::sample_parts::NAME);
    let id = root.id;
    let commit = |s: &mut seized_core::command::Session, changes| {
        s.commit_system("Sample parts", changes)
            .map_err(|e| e.to_string())
    };
    commit(&mut s, vec![seized_core::command::Change::Insert(root)])?;
    let changes = seized_core::sample_parts::add(&s.doc, id)?;
    commit(&mut s, changes)?;
    Ok(s.doc)
}

/// The delivered sample projects written below `dir` as basic projects, for tests of
/// features working on whole projects.
#[cfg(test)]
pub(crate) fn sample_files(dir: &Path) -> Vec<PathBuf> {
    let target = Target {
        macros: dir.join("macros"),
        templates: dir.join("templates"),
        parts: dir.join("parts").join("Sample parts.spdb"),
    };
    let work = WorkFolder::new().unwrap();
    dc::samples()
        .iter()
        .map(|sample| {
            write_sample(&mut state_in(&work.0), &work.0, &target, sample).unwrap();
            target.sample_file(sample)
        })
        .collect()
}

/// The delivered macro `name` and the sample parts in the folders of `s`, its parts database
/// open: what a recorded agent session builds from.
#[cfg(test)]
pub(crate) fn deliver(s: &mut AppState, dir: &Path, name: &str) {
    let target = Target {
        macros: s.macros_dir.clone(),
        templates: dir.join("templates"),
        parts: dir.join("parts").join("Sample parts.spdb"),
    };
    let work = WorkFolder::new().unwrap();
    let circuits: Vec<&Circuit> = dc::circuits().iter().filter(|c| c.name == name).collect();
    write_macros(&mut state_in(&work.0), &work.0, &target, &circuits).unwrap();
    create_parts(&target.parts).unwrap();
    s.open_parts_database(&target.parts).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::check;
    use seized_store::basic_project::CreateOptions;

    fn target(dir: &Path) -> Target {
        Target {
            macros: dir.join("macros"),
            templates: dir.join("templates"),
            parts: dir.join("parts").join("Sample parts.spdb"),
        }
    }

    #[test]
    fn the_sample_projects_open_and_pass_the_check_run() {
        // PRJ-004, T14.7 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let target = target(tmp.path());
        let work = WorkFolder::new().unwrap();
        let mut failed = Vec::new();
        for sample in dc::samples() {
            if let Err(e) = write_sample(&mut state_in(&work.0), &work.0, &target, sample) {
                failed.push(format!("{}: {e}", sample.name));
                continue;
            }
            let mut s = test_state(tmp.path());
            let options = CreateOptions::default();
            s.create_project_from_basic(
                tmp.path(),
                &sample.name,
                &target.sample_file(sample),
                &options,
            )
            .unwrap();
            let doc = &s.session().unwrap().doc;
            assert_eq!(
                seized_core::page::pages(doc, &s.page_structure).len(),
                sample.pages.len() + usize::from(sample.building_automation)
            );
            s.update_connections(true).unwrap();
            s.run_check("Default", true).unwrap();
            let messages: Vec<String> = s
                .session()
                .unwrap()
                .doc
                .of_class(check::MESSAGE_CLASS)
                .map(|o| {
                    let (number, ..) = check::message_of(o);
                    format!("{number} {}", check::text_of(o, |t| t.to_string()))
                })
                .collect();
            failed.extend(messages.iter().map(|m| format!("{}: {m}", sample.name)));
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn the_hydraulic_sample_reports_complete_hose_lines() {
        // T14.21: the sample's hose lines have all the configurator sets, and the conduit and
        // line plan lists them with it.
        use seized_core::{cable, hose, report, report_connections, value::Value};
        let tmp = tempfile::tempdir().unwrap();
        let sample = dc::samples()
            .iter()
            .find(|s| s.name == "Hydraulics")
            .unwrap();
        let mut s = test_state(tmp.path());
        draw_sample(&mut s, tmp.path(), sample).unwrap();
        let completion = s.completion();
        let doc = &s.session().unwrap().doc;
        let lines: Vec<ObjectId> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| hose::is_hose_line(o))
            .map(|o| o.id)
            .collect();
        let drawn: usize = sample.pages.iter().map(|p| p.hoses.len()).sum();
        assert_eq!(lines.len(), drawn);
        let scheme = hose::Scheme::din_20066();
        for row in hose::read(doc, &lines, &completion) {
            assert!(row.pressure.is_some() && row.date.is_some(), "{row:?}");
            let line = row.function.unwrap();
            let code = hose::type_code(&row, &scheme).unwrap();
            let parts = seized_core::part_reference::rows(doc, line);
            assert_eq!(parts.len(), 4, "{}", row.full_dt);
            assert_eq!(parts[3].number, code);
            let part = seized_core::part_reference::stored(doc, &code, "");
            assert!(part.is_some(), "{code} is a part of the project");
        }
        let format = seized_core::value::DisplayFormat::from_settings(&s.settings, Lang::new("en"));
        let ctx = seized_core::derived::Context::new(doc, &s.settings, format);
        let plan = report_connections::CONDUIT_LINE_PLAN;
        let records = report::records(
            &ctx,
            plan,
            &report::RecordSettings::default(),
            &seized_core::form::Form::new("f", plan),
        );
        let reported: std::collections::BTreeSet<ObjectId> = records
            .iter()
            .flat_map(|r| r.record.objects.get("conduit_line").into_iter().flatten())
            .map(|o| o.id)
            .collect();
        assert_eq!(reported, lines.iter().copied().collect());
        for id in lines {
            let o = doc.get(id).unwrap();
            for key in [
                cable::TYPE_KEY,
                cable::CROSS_SECTION_KEY,
                hose::IDENTIFICATION_KEY,
                hose::TORSION_KEY,
            ] {
                assert!(!o.text(key).is_empty(), "{key}");
            }
            assert!(o.get(hose::LENGTH_KEY).and_then(Value::as_dec) > Some(0.0));
        }
    }

    #[test]
    fn installing_adds_what_is_missing_and_keeps_what_is_there() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = AppState::with_config(
            Box::new(FixedEnv {
                user: "tester".into(),
                host: "box".into(),
            }),
            ConfigDirs::at(tmp.path().join("config")).with_documents(tmp.path().join("docs")),
        );
        s.apply_settings();
        s.install_delivered_content_in_background();
        let n = s.install_delivered_content().unwrap();
        let target = s.content_target().unwrap();
        let files: BTreeSet<_> = dc::circuits()
            .iter()
            .map(|c| target.macro_file(c))
            .collect();
        assert_eq!(n, files.len() + dc::samples().len() + 1);
        assert_eq!(s.offered_basic_projects().len(), dc::samples().len());
        assert_eq!(s.parts_database().unwrap().name(), "Sample parts");
        s.install_delivered_content_in_background();
        assert!(s.delivered_content.is_none(), "once per version");
        // A file of the user's stays, a deleted one comes back.
        let (kept, gone) = (files.first().unwrap(), files.last().unwrap());
        std::fs::write(kept, "mine").unwrap();
        std::fs::remove_file(gone).unwrap();
        assert_eq!(s.install_delivered_content().unwrap(), 1);
        assert_eq!(std::fs::read(kept).unwrap(), b"mine");
        assert!(gone.exists());
        // HDOC-061: Load from installation finds the way back to it.
        let paths = [crate::parts_ui::DATABASE_SETTING, "user.macros_dir"];
        let set = |s: &AppState| paths.map(|p| s.settings.text(p));
        let installed = set(&s);
        s.set_setting(paths[0], Value::Text(String::new())).unwrap();
        s.set_setting(paths[1], Value::Text("/tmp/other".into()))
            .unwrap();
        s.load_installed_paths(&paths).unwrap();
        assert_eq!(set(&s), installed);
        assert_eq!(s.parts_database().unwrap().name(), "Sample parts");
    }

    #[test]
    fn every_macro_has_a_preview_and_can_be_inserted() {
        let tmp = tempfile::tempdir().unwrap();
        let target = target(tmp.path());
        let work = WorkFolder::new().unwrap();
        let all: Vec<&Circuit> = dc::circuits().iter().collect();
        write_macros(&mut state_in(&work.0), &work.0, &target, &all).unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for (n, c) in all.iter().enumerate() {
            let file = target.macro_file(c);
            assert!(
                macro_file::preview(&file, c.letter).is_some(),
                "{}: no preview",
                c.name
            );
            let page = s
                .create_page(
                    "1",
                    PageType::from_key(&c.page).unwrap(),
                    "",
                    &format!("M{n}"),
                    "",
                )
                .unwrap();
            let placed = s
                .unattended(|s| s.place_macro(&file, c.letter, page, pt(100.0, 200.0)))
                .unwrap_or_else(|e| panic!("{}: {e}", c.name));
            assert!(!placed.is_empty(), "{}", c.name);
        }
    }
}
