//! The project generator in the application (Phase 12, ADR-0210, ADR-0212): what the
//! generator's areas need from the program: its macro library, and applying a generation
//! plan to the open project.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use seized_core::bld::{Pick, Role};
use seized_core::bld_plan::{Configuration, LayoutStep, MacroStep, Plan, Spot};
use seized_core::bld_rules::{Footprint, Placement, place};
use seized_core::bld_typicals::{MacroKind, MacroRef};
use seized_core::cloud_accounts::{Product, ProductRole};
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::{Point, Rect};

use crate::state::AppState;

/// The mm a drawn item covers; a text's estimated from its lines and size, either side of its
/// insertion point: what is generated must not depend on the fonts of the machine.
fn extent(it: &seized_io::scene::Item) -> Rect {
    let b = it.shape.bounds();
    let Some(t) = &it.text else {
        return b;
    };
    let chars = t.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let (w, h) = (
        chars * t.size * 0.7,
        t.lines.len().max(1) as f64 * t.size * 1.5,
    );
    Rect::from_corners(
        Point::new(t.at.x - w, t.at.y - h),
        Point::new(t.at.x + w, t.at.y + h),
    )
}

/// A device a mounting rail takes (BLD-014).
struct OnRail {
    /// The position of its category among those assigned to the rail.
    category: usize,
    tag: String,
    function: ObjectId,
    size: (f64, f64, f64),
    /// What its part keeps free to its left and right, when that counts.
    clearances: (f64, f64),
}

impl AppState {
    /// The generator's reference to variant `variant` of macro file `path` (BLD-009), named
    /// relative to the macro folder when it lies inside it, with its placeholders.
    pub fn generator_macro(&self, path: &Path, variant: char) -> Result<MacroRef, String> {
        let kind = seized_core::macros::Kind::of_path(path)
            .ok_or_else(|| format!("{} is no macro file", path.display()))?;
        let loaded = seized_store::macro_file::load(path, variant)?;
        let name = path
            .strip_prefix(&self.macros_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        Ok(MacroRef::of(&name, kind, &loaded))
    }

    /// The generator role of the user (BLD-002), from the rights; who is only a User in the
    /// organization they are signed in to is no Designer here (CLD-026).
    pub fn generator_role(&self) -> Option<Role> {
        let role = Role::of(|r| self.may(r))?;
        let online = self.services.info.as_ref();
        match online.and_then(|i| i.role(Product::Typicals)) {
            Some(ProductRole::User) => Some(Role::User),
            _ => Some(role),
        }
    }

    /// Library `library` of store `store` and the version `version` names: its number, or
    /// empty for the newest the user's role sees (the editing version for Designers, else the
    /// latest published).
    pub fn generator_library(
        &self,
        store: &Path,
        library: &str,
        version: &str,
    ) -> Result<(seized_core::bld::Library, Pick), String> {
        let role = self
            .generator_role()
            .ok_or("You may not use the project generator")?;
        let st = seized_store::bld_store::LibraryStore::open(store).map_err(|e| e.to_string())?;
        let lib = st
            .load(library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
        let pick = match version.trim() {
            "" => lib
                .visible(role)
                .first()
                .copied()
                .ok_or("No version of the library is available to you")?,
            n => Pick::Numbered(n.parse().map_err(|_| format!("{n} is no version"))?),
        };
        Ok((lib, pick))
    }

    /// Generates the configuration file `file` (XML or XLSX, BLD-025…027) with version
    /// `version` of library `library` into the open project; the configurator is the one the
    /// file names. Refused when the file does not match the library, so nothing is generated
    /// from a configuration read only in part.
    pub fn generate_from_file(
        &mut self,
        store: &Path,
        library: &str,
        version: &str,
        file: &Path,
    ) -> Result<Vec<String>, String> {
        let (lib, pick) = self.generator_library(store, library, version)?;
        let role = self
            .generator_role()
            .ok_or("You may not use the project generator")?;
        let (_, content) = lib.open(pick, role)?;
        let x = read_configuration(content, None, file)?;
        if x.configurator.trim().is_empty() {
            return Err(format!("{} names no configurator", file.display()));
        }
        let mut cfg = Configuration::new(content, &x.configurator)?;
        let errors = seized_core::bld_exchange::import(content, &mut cfg, &x)?;
        if !errors.is_empty() {
            return Err(format!("{}: {}", file.display(), errors.join("; ")));
        }
        self.generate_from_library(store, library, pick, &cfg)
    }

    /// Generates configuration `cfg` of version `pick` of library `library` in store `store`
    /// into the open project (BLD-023): the plan evaluated, then applied as one step. The
    /// messages of the run.
    pub fn generate_from_library(
        &mut self,
        store: &Path,
        library: &str,
        pick: Pick,
        cfg: &Configuration,
    ) -> Result<Vec<String>, String> {
        let role = self
            .generator_role()
            .ok_or("You may not use the project generator")?;
        let st = seized_store::bld_store::LibraryStore::open(store).map_err(|e| e.to_string())?;
        let lib = st
            .load(library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
        let (settings, content) = lib.open(pick, role)?;
        let plan = seized_core::bld_plan::plan(content, cfg, settings.ladder_logic)?;
        self.apply_generation_plan(&plan)
    }

    /// Applies `plan` to the open project as one undo step named Generate (ADR-0212); on an
    /// error nothing of it stays. The plan's messages and the run's.
    pub fn apply_generation_plan(&mut self, plan: &Plan) -> Result<Vec<String>, String> {
        let mark = self
            .project
            .as_ref()
            .ok_or("No project is open")?
            .session
            .history
            .mark();
        let result = self.unattended(|s| s.apply_steps(plan));
        let session = &mut self.project.as_mut().ok_or("No project is open")?.session;
        match result {
            Ok(mut messages) => {
                session.history.squash_since(mark, "Generate");
                let mut all = plan.messages.clone();
                all.append(&mut messages);
                Ok(all)
            }
            Err(e) => {
                let _ = session.roll_back_since(mark);
                Err(e)
            }
        }
    }

    fn apply_steps(&mut self, plan: &Plan) -> Result<Vec<String>, String> {
        let mut messages = Vec::new();
        // Window and symbol macros go on the page the last page macro made, else the page
        // selected; a sequential one beside the macro placed before it on that page.
        let mut page = self.selected_page;
        let mut before: Option<Footprint> = None;
        for step in &plan.steps {
            let file = self.macros_dir.join(&step.file);
            let at = |e: String| format!("{}: {e}", step.path);
            if step.kind == MacroKind::Page {
                let pages = self.generate_macro_pages(step, &file).map_err(at)?;
                page = pages.last().copied().or(page);
                before = None;
                continue;
            }
            let on = page.ok_or_else(|| at("there is no page to place it on".into()))?;
            let placed = self
                .generate_macro_on(step, &file, on, before)
                .map_err(at)?;
            before = Some(placed);
        }
        // BLD-014, BLD-015: the layout spaces once the devices exist, the scripts last.
        for l in &plan.layouts {
            let at = |e: String| format!("{}: {e}", l.path);
            messages.extend(self.generate_layout(l).map_err(at)?);
        }
        for s in &plan.scripts {
            let mut args = s.parameters.clone();
            let name = self.project.as_ref().ok_or("No project is open")?.name();
            args.push((seized_core::bld_layout::PROJECT_NAME_PARAMETER.into(), name));
            self.run_hook_script(&self.macros_dir.join(&s.file), &args)
                .map_err(|e| format!("{}: {e}", s.path))?;
        }
        Ok(messages)
    }

    /// Makes layout space step `l` (BLD-014): its 3D layout macro's items in a new layout
    /// space, then on each mounting rail the main functions of the definitions assigned to it,
    /// in the order of the assignment, then by device tag, from the rail's start at the
    /// offset, the terminal strips of different device tags the spacing apart, with the
    /// parts' mounting clearances between them when they count; each as its part's 3D macro
    /// draws it, else a box of its part's dimensions. The messages name the devices left out.
    fn generate_layout(&mut self, l: &LayoutStep) -> Result<Vec<String>, String> {
        use seized_core::{function, logic3d as lg, mechanics3d as m3, placement3d as p3};
        let file = self.macros_dir.join(&l.file);
        let loaded = seized_store::macro_file::load(&file, l.variant)?;
        if loaded.variant.representation != Some(seized_core::macro3d::representation()) {
            return Err(format!("{} is no 3D mounting layout macro", file.display()));
        }
        let (path, root) = {
            let p = self.project.as_ref().ok_or("No project is open")?;
            (p.path.clone(), p.root)
        };
        for hash in p3::models(&loaded.objects) {
            if seized_store::models::load(&path, &hash).is_err() {
                let m = seized_store::macro_file::model(&file, &hash)?;
                seized_store::models::store(&path, &m)?;
                self.models3d.insert(hash, std::sync::Arc::new(m));
            }
        }
        let rails = {
            let doc = self.project_doc()?;
            let (space, insert) =
                seized_core::layout_space::create(doc, root, &l.name, &l.description)?;
            let clones = seized_core::layout_space::clone_objects(doc, &loaded.objects, space);
            let rails: Vec<(String, ObjectId)> = clones
                .iter()
                .filter(|o| m3::length_kind(o) == Some(m3::LengthKind::MountingRail))
                .map(|o| (o.text(p3::NAME_KEY).to_string(), o.id))
                .collect();
            let mut cs = vec![insert];
            cs.extend(clones.into_iter().map(Change::Insert));
            self.harness_project_commit("Generate", cs)?;
            rails
        };
        let mut messages = Vec::new();
        let syntax = self.completion().syntax;
        for a in &l.rails {
            if a.definitions.is_empty() {
                continue;
            }
            let Some(rail) = rails.iter().find(|(n, _)| n == &a.rail).map(|(_, id)| *id) else {
                messages.push(format!(
                    "{}: the layout macro has no rail {}",
                    l.path, a.rail
                ));
                continue;
            };
            // What goes on the rail, by device tag, with its size.
            let (surface, horizontal, profile, devices) = {
                let doc = self.project_doc()?;
                let r = doc.get(rail).ok_or("the rail is gone")?;
                let surface = lg::of_item(doc, rail)
                    .into_iter()
                    .find(|o| lg::kind(o) == Some(lg::Kind::MountingSurface))
                    .map(|o| o.id)
                    .ok_or_else(|| format!("rail {} has no mounting surface", a.rail))?;
                let along = p3::world(doc, r)
                    .rotation
                    .rotate(seized_geom::view3d::v3(1.0, 0.0, 0.0));
                let profile = match r.get(m3::PROFILE_WIDTH_KEY) {
                    Some(Value::Dec(w)) => *w,
                    Some(Value::Int(w)) => *w as f64,
                    _ => 0.0,
                };
                let mut devices: Vec<OnRail> = Vec::new();
                for o in doc.of_class(function::CLASS) {
                    let f = function::Function(o);
                    let Some(category) = a.position_of(o.text(function::DEFINITION_KEY)) else {
                        continue;
                    };
                    if !f.is_main() {
                        continue;
                    }
                    let tag = f.device_tag(&syntax);
                    match seized_core::devices3d::part_dimensions(doc, o.id) {
                        Some(size) => devices.push(OnRail {
                            category,
                            tag,
                            function: o.id,
                            size,
                            clearances: l
                                .clearance
                                .then(|| seized_core::collision3d::clearances(doc, o))
                                .flatten()
                                .map_or((0.0, 0.0), |[left, right, ..]| (left, right)),
                        }),
                        None => messages.push(format!(
                            "{}: {tag} has no part with outer dimensions and is not placed",
                            l.path
                        )),
                    }
                }
                devices.sort_by(|x, y| (x.category, &x.tag).cmp(&(y.category, &y.tag)));
                (surface, along.x.abs() >= along.y.abs(), profile, devices)
            };
            let mut x = if horizontal { l.x_offset } else { l.y_offset };
            let ids: Vec<seized_core::devices3d::Unit> =
                devices.iter().map(|d| d.function.into()).collect();
            // A part's 3D macro can be drawn larger than the part's dimensions say.
            let bodies = self.device_bodies(&ids);
            let mut before: Option<&str> = None;
            for d in &devices {
                if before.is_some_and(|b| b != d.tag) {
                    x += l.spacing;
                }
                before = Some(&d.tag);
                let (width, height, _) = bodies.get(&d.function.into()).map_or(d.size, |b| b.size);
                // Centred across the rail.
                self.place_devices_3d(
                    surface,
                    &[d.function],
                    (x + d.clearances.0, (profile - height) / 2.0),
                    &Default::default(),
                    |_| (0.0, 0.0, 0.0),
                )?;
                x += d.clearances.0 + width + d.clearances.1;
            }
        }
        Ok(messages)
    }

    /// Inserts page macro step `step` as new pages, named as the next free ones; their
    /// placeholders get the step's values and the pages its structure identifiers.
    fn generate_macro_pages(
        &mut self,
        step: &MacroStep,
        file: &Path,
    ) -> Result<Vec<ObjectId>, String> {
        let pages_before: HashSet<ObjectId> = self.page_order().into_iter().collect();
        let ph_before = self.placeholder_ids();
        let mut d = self.page_macro_paste(file, Some(step.variant))?;
        if let Some(first) = d.rows.first() {
            let start = self.suggest_page_name(&first.structure);
            seized_core::page_copy::number_rows(&mut d.rows, &start, 1);
        }
        self.paste_pages(&d)?;
        self.fill_values(&ph_before, &step.values)?;
        let pages: Vec<ObjectId> = self
            .page_order()
            .into_iter()
            .filter(|p| !pages_before.contains(p))
            .collect();
        self.set_structure(&pages, step.structure.as_ref())?;
        Ok(pages)
    }

    /// Places window or symbol macro step `step` on `page` as its placement says, beside
    /// `before` when sequential; what it covers once placed.
    fn generate_macro_on(
        &mut self,
        step: &MacroStep,
        file: &Path,
        page: ObjectId,
        before: Option<Footprint>,
    ) -> Result<Footprint, String> {
        let origin = seized_store::macro_file::load(file, step.variant)?
            .variant
            .origin
            .unwrap_or(Point::new(0.0, 0.0));
        let ph_before = self.placeholder_ids();
        let functions_before = self.function_ids();
        let ids = self.place_macro(file, step.variant, page, origin)?;
        let fp = Footprint {
            at: origin,
            bounds: self.bounds_of(page, &ids)?,
        };
        let rows: Vec<(Placement, Footprint)> = before
            .map(|b| (Placement::FromMacro, b))
            .into_iter()
            .chain([(step.placement, fp)])
            .collect();
        let mut placed = *place(&rows)?.last().expect("one row per macro");
        // BLD-012: a ladder number is the numbered line of the page's plot frame the macro's
        // handle stands on.
        if let Some(line) = &step.ladder {
            let doc = self.project_doc()?;
            let o = doc.get(page).ok_or("the page is gone")?;
            let y = seized_core::plot_frame::row_middle(doc, o, line).ok_or_else(|| {
                format!("the page's plot frame has no line {line} for the ladder number")
            })?;
            placed = placed.moved_to(Point::new(placed.at.x, y));
        }
        let d = Point::new(placed.at.x - fp.at.x, placed.at.y - fp.at.y);
        if d.x.abs() > 1e-9 || d.y.abs() > 1e-9 {
            self.move_elements(&ids, d)?;
        }
        self.fill_values(&ph_before, &step.values)?;
        let functions: Vec<ObjectId> = self
            .function_ids()
            .into_iter()
            .filter(|f| !functions_before.contains(f))
            .collect();
        self.set_structure(&functions, step.structure.as_ref())?;
        Ok(placed)
    }

    /// The box of what objects `ids` (and what they hold) draw on `page`, in mm.
    fn bounds_of(&mut self, page: ObjectId, ids: &[ObjectId]) -> Result<Rect, String> {
        let mut todo: Vec<ObjectId> = ids.to_vec();
        let mut all: HashSet<ObjectId> = HashSet::new();
        {
            let doc = self.project_doc()?;
            while let Some(id) = todo.pop() {
                if all.insert(id) {
                    todo.extend(doc.children(id).map(|o| o.id));
                }
            }
        }
        let prepared = self.prepare_output(&[page], false)?;
        prepared
            .iter()
            .flat_map(|p| &p.content.items)
            .filter(|it| all.contains(&it.id))
            .map(extent)
            .reduce(|a, b| {
                Rect::from_corners(
                    Point::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y)),
                    Point::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y)),
                )
            })
            .ok_or_else(|| "the macro draws nothing".into())
    }

    /// The placeholders new since `before` get the macro variable values `values`, hidden
    /// targets moved to the invisible layer as configurator generation does (ECM-043).
    fn fill_values(
        &mut self,
        before: &HashSet<ObjectId>,
        values: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let values: HashMap<String, String> =
            values.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let new = self.new_placeholders(before);
        let hidden = self.hidden_targets(&new);
        self.fill_placeholders(&new, &values, "Generate")?;
        self.hide(&hidden)
    }

    /// Sets structure identifier values `structure` (block key → value) on objects `ids`.
    fn set_structure(
        &mut self,
        ids: &[ObjectId],
        structure: Option<&BTreeMap<String, String>>,
    ) -> Result<(), String> {
        let Some(structure) = structure else {
            return Ok(());
        };
        let mut cs = Vec::new();
        for (key, v) in structure {
            let b = seized_core::identifier::Block::from_key(key)
                .ok_or_else(|| format!("{key} is no structure identifier"))?;
            cs.extend(
                ids.iter()
                    .map(|id| Change::set(*id, b.key(), Value::Text(v.clone()))),
            );
        }
        if cs.is_empty() {
            return Ok(());
        }
        self.harness_project_commit("Generate", cs)
    }
}

/// Reads configuration file `file`, XML or XLSX (BLD-026, BLD-027), for `configurator`, or
/// the one the file names.
pub fn read_configuration(
    content: &seized_core::bld::Content,
    configurator: Option<&str>,
    file: &Path,
) -> Result<seized_core::bld_exchange::Exchange, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "xml" => seized_io::bld_files::read_xml(&String::from_utf8_lossy(&bytes)),
        "xlsx" => {
            let rows = seized_io::list_file::read_xlsx(&bytes)?;
            let named = rows
                .first()
                .and_then(|r| r.first())
                .map(|c| c.trim().to_string())
                .unwrap_or_default();
            let instantiable =
                seized_core::bld_exchange::instantiable(content, configurator.unwrap_or(&named));
            Ok(seized_io::bld_files::from_rows(&rows, &instantiable))
        }
        _ => Err(format!("{}: give an .xml or .xlsx file", file.display())),
    }
}

/// The configuration of configurator `name` that JSON `answers` gives (BLD-023): an object
/// keyed by element (its typical's name, or its position from 0), each `true` or `false` to
/// include or exclude it, an object of variable → value for its one instance, or an array of
/// such objects, one per instance (BLD-024). An instantiable element inside an instance is
/// given the same way beside the variables.
pub fn configuration_from_json(
    c: &seized_core::bld::Content,
    name: &str,
    answers: &serde_json::Value,
) -> Result<Configuration, String> {
    let mut cfg = Configuration::new(c, name)?;
    let conf = c
        .typicals
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))?;
    let Some(map) = answers.as_object() else {
        return Err("The answers are a JSON object keyed by element".into());
    };
    for (key, a) in map {
        let at = match key.parse::<usize>() {
            Ok(k) if k < conf.elements.len() => k,
            _ => conf
                .elements
                .iter()
                .position(|e| &e.typical == key)
                .ok_or_else(|| format!("{name} has no element {key}"))?,
        };
        if let serde_json::Value::Bool(b) = a {
            cfg.elements[at].include = Some(*b);
            continue;
        }
        let instances = json_instances(key, a)?;
        cfg.set_instances(c, at, instances.len())?;
        for (i, values) in instances.into_iter().enumerate() {
            answer_from_json(
                c,
                &mut cfg,
                &Spot::of(at, i),
                &conf.elements[at].typical,
                values,
            )
            .map_err(|e| format!("{key}: {e}"))?;
        }
    }
    Ok(cfg)
}

type JsonObject = serde_json::Map<String, serde_json::Value>;

/// The instances JSON `a` gives element `key`: an object for its one, or an array of them.
fn json_instances<'a>(key: &str, a: &'a serde_json::Value) -> Result<Vec<&'a JsonObject>, String> {
    match a {
        serde_json::Value::Object(o) => Ok(vec![o]),
        serde_json::Value::Array(xs) => xs
            .iter()
            .map(|x| {
                x.as_object()
                    .ok_or(format!("{key}: an instance is an object"))
            })
            .collect(),
        _ => Err(format!("{key}: give true, false, an object or an array")),
    }
}

/// Answers instance `spot` of an element of `typical` with `values`: a variable's value, or
/// the instances of an instantiable element inside it, by its typical's name.
fn answer_from_json(
    c: &seized_core::bld::Content,
    cfg: &mut Configuration,
    spot: &Spot,
    typical: &str,
    values: &JsonObject,
) -> Result<(), String> {
    let inside = match c.typicals.iter().find(|t| t.name == typical) {
        Some(t) => seized_core::bld_plan::nested_elements(c, t)?,
        None => Vec::new(),
    };
    for (key, v) in values {
        let nested = inside.iter().find(|(_, e)| &e.typical == key);
        if let Some((path, _)) = nested.filter(|_| v.is_object() || v.is_array()) {
            let instances = json_instances(key, v)?;
            cfg.set_nested(c, spot, path, instances.len())?;
            for (i, values) in instances.into_iter().enumerate() {
                answer_from_json(c, cfg, &spot.inside(path, i), key, values)
                    .map_err(|e| format!("{key} {}: {e}", i + 1))?;
            }
            continue;
        }
        let text = match v {
            serde_json::Value::String(t) => t.clone(),
            other => other.to_string(),
        };
        cfg.set_value(c, spot, key, &text)?;
    }
    Ok(())
}

/// The Store and Library parameters of a generator action.
fn store_and_library(ctx: &seized_core::action::ActionContext) -> (std::path::PathBuf, String) {
    (
        std::path::PathBuf::from(ctx.get("Store").unwrap_or_default()),
        ctx.get("Library").unwrap_or_default().to_string(),
    )
}

/// Registers the generator's actions (BLD-009): scripts and agents author libraries in a
/// library store as the authoring area will.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    const ADD_MACRO: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::required("Typical", "The Macro Typical, by name"),
        Param::required("File", "The macro file to add"),
        Param::optional("Variant", "The macro's variant letter", "A"),
    ];
    r.register(
        ActionDef::new(
            "generator.add_macro",
            "Add a macro to a Macro Typical",
            "Add a macro file's variant to a Macro Typical of a generator library's editing version (BLD-009)",
        )
        .params(ADD_MACRO)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
            s.add_generator_macro(
                Path::new(&get("Store")),
                &get("Library"),
                &get("Typical"),
                Path::new(&get("File")),
                get("Variant").chars().next().unwrap_or('A'),
            )
            .map_err(ActionError::Failed)
        },
    );
    const OPEN: &[Param] = &[Param::optional(
        "Area",
        "generation, or authoring (Designers only)",
        "generation",
    )];
    r.register(
        ActionDef::new(
            "tools.project_generator",
            "Project generator",
            "Open the project generator: authoring libraries (Designers) or generating from them (BLD-001)",
        )
        .params(OPEN),
        |s: &mut AppState, ctx| {
            let area = match ctx.get("Area").unwrap_or("generation").trim() {
                "authoring" => crate::bld_area_ui::Area::Authoring,
                "" | "generation" => crate::bld_area_ui::Area::Generation,
                other => {
                    return Err(ActionError::Failed(format!(
                        "Area: generation or authoring, not {other}"
                    )));
                }
            };
            s.open_generator(area).map_err(ActionError::Failed)
        },
    );
    const SYNC: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
    ];
    r.register(
        ActionDef::new(
            "generator.sync_macros",
            "Synchronize a generator library's macros",
            "Take over the macros' changes from the macro folder into a generator library, listing references that no longer exist (BLD-007)",
        )
        .params(SYNC)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let (store, library) = store_and_library(ctx);
            let messages = s
                .sync_generator_macros(&store, &library)
                .map_err(ActionError::Failed)?;
            ctx.set("Messages", messages.join("\n"));
            Ok(())
        },
    );
    const SET_LAYOUT: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::required("Typical", "The Layout Space Typical, by name"),
        Param::required("File", "The 3D layout macro file"),
        Param::optional("Variant", "The macro's variant letter", "A"),
    ];
    r.register(
        ActionDef::new(
            "generator.set_layout_macro",
            "Set a Layout Space Typical's macro",
            "Add or replace the 3D layout macro of a Layout Space Typical: one enclosure or mounting panel and at least one mounting rail (BLD-014)",
        )
        .params(SET_LAYOUT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let (store, library) = store_and_library(ctx);
            let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
            s.set_generator_layout_macro(
                &store,
                &library,
                &get("Typical"),
                Path::new(&get("File")),
                get("Variant").chars().next().unwrap_or('A'),
            )
            .map_err(ActionError::Failed)
        },
    );
    const SET_SCRIPT: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::required("Typical", "The Script Typical, by name"),
        Param::required("File", "The script file"),
    ];
    r.register(
        ActionDef::new(
            "generator.set_script",
            "Set a Script Typical's script",
            "Set the script of a Script Typical: its start function takes the project's name (BLD-015)",
        )
        .params(SET_SCRIPT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let (store, library) = store_and_library(ctx);
            let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
            s.set_generator_script(&store, &library, &get("Typical"), Path::new(&get("File")))
                .map_err(ActionError::Failed)
        },
    );
    const EXPORT: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::required("File", "The library file to write"),
        Param::optional(
            "Versions",
            "none: the editing state; all: every version; a number: that version",
            "none",
        ),
    ];
    r.register(
        ActionDef::new(
            "generator.export_library",
            "Export a generator library",
            "Write a generator library to a library file, without versions, with all of them or with one (BLD-006)",
        )
        .params(EXPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            use seized_store::bld_store::Export;
            let (store, library) = store_and_library(ctx);
            let what = match ctx.get("Versions").unwrap_or("none").trim() {
                "" | "none" => Export::Editing,
                "all" => Export::AllVersions,
                n => Export::Version(n.parse().map_err(|_| {
                    ActionError::Failed(format!("Versions: none, all or a number, not {n}"))
                })?),
            };
            let file = std::path::PathBuf::from(ctx.get("File").unwrap_or_default());
            s.export_generator_library(&store, &library, &file, what)
                .map_err(ActionError::Failed)
        },
    );
    const IMPORT: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("File", "The library file to import"),
    ];
    r.register(
        ActionDef::new(
            "generator.import_library",
            "Import a generator library",
            "Create the library a library file holds, with its versions (BLD-006)",
        )
        .params(IMPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let store = std::path::PathBuf::from(ctx.get("Store").unwrap_or_default());
            let file = std::path::PathBuf::from(ctx.get("File").unwrap_or_default());
            let name = s
                .import_generator_library(&store, &file)
                .map_err(ActionError::Failed)?;
            ctx.set(seized_core::action::RESULT, name);
            Ok(())
        },
    );
    const REPORT: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::required("File", "The report file to write"),
    ];
    r.register(
        ActionDef::new(
            "generator.library_report",
            "Write a generator library's diagnostic report",
            "Write the diagnostic report of a generator library that does not open (BLD-007)",
        )
        .params(REPORT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let (store, library) = store_and_library(ctx);
            let file = std::path::PathBuf::from(ctx.get("File").unwrap_or_default());
            let run = || -> Result<(), String> {
                s.generator_role()
                    .ok_or("You may not use the project generator")?;
                let st = seized_store::bld_store::LibraryStore::open(&store)
                    .map_err(|e| e.to_string())?;
                let report = st.report(&library).map_err(|e| e.to_string())?;
                std::fs::write(&file, report).map_err(|e| format!("{}: {e}", file.display()))
            };
            run().map_err(ActionError::Failed)
        },
    );
    const GENERATE: &[Param] = &[
        Param::required("Store", "The generator library store file"),
        Param::required("Library", "The library, by name"),
        Param::optional(
            "Version",
            "The version number; empty: the editing version for Designers, else the latest published",
            "",
        ),
        Param::required("Configurator", "The configurator, by name"),
        Param::optional(
            "Answers",
            "JSON: per element true or false, its variables' values, or an array of them per instance",
            "{}",
        ),
    ];
    r.register(
        ActionDef::new(
            "generator.generate",
            "Generate from a generator library",
            "Generate a configurator of a generator library into the open project, as one step (BLD-023, BLD-024)",
        )
        .params(GENERATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, ctx| {
            let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
            let run = |s: &mut AppState| -> Result<Vec<String>, String> {
                let store = std::path::PathBuf::from(get("Store"));
                let library = get("Library");
                let (lib, pick) = s.generator_library(&store, &library, &get("Version"))?;
                let role = s
                    .generator_role()
                    .ok_or("You may not use the project generator")?;
                let (_, content) = lib.open(pick, role)?;
                let text = get("Answers");
                let answers: serde_json::Value = if text.trim().is_empty() {
                    serde_json::Value::Object(Default::default())
                } else {
                    serde_json::from_str(&text).map_err(|e| format!("Answers: {e}"))?
                };
                let cfg = configuration_from_json(content, &get("Configurator"), &answers)?;
                s.generate_from_library(&store, &library, pick, &cfg)
            };
            let messages = run(s).map_err(ActionError::Failed)?;
            ctx.set("Messages", messages.join("\n"));
            Ok(())
        },
    );
}

impl AppState {
    /// Synchronizes the macros of library `library`'s editing version with the macro folder
    /// (BLD-007); Designers only. The messages name every dangling reference.
    pub fn sync_generator_macros(
        &mut self,
        store: &Path,
        library: &str,
    ) -> Result<Vec<String>, String> {
        self.edit_generator_library(store, library, |l| {
            Ok(seized_core::bld_typicals::sync_macros(
                &mut l.editing,
                &|m| self.generator_macro(&self.macros_dir.join(&m.file), m.variant),
                &|m| self.generator_layout(&self.macros_dir.join(&m.file), m.variant),
            ))
        })
    }

    /// Edits library `library` in store `store` with `edit`; Designers only.
    pub(crate) fn edit_generator_library<T>(
        &self,
        store: &Path,
        library: &str,
        edit: impl FnOnce(&mut seized_core::bld::Library) -> Result<T, String>,
    ) -> Result<T, String> {
        seized_core::bld::require_designer(self.generator_role())?;
        let mut st =
            seized_store::bld_store::LibraryStore::open(store).map_err(|e| e.to_string())?;
        let mut lib = st
            .load(library)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("There is no library {library}"))?;
        let out = edit(&mut lib)?;
        st.save(library, &lib).map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// The generator's reference to variant `variant` of 3D macro file `file`, with what of a
    /// layout it holds (BLD-014).
    fn generator_layout(
        &self,
        file: &Path,
        variant: char,
    ) -> Result<(MacroRef, seized_core::bld_layout::LayoutContent), String> {
        let loaded = seized_store::macro_file::load(file, variant)?;
        let holds = seized_core::bld_layout::LayoutContent::of(&loaded.objects);
        Ok((self.generator_macro(file, variant)?, holds))
    }

    /// Adds or replaces the 3D layout macro of Layout Space Typical `typical` (BLD-014):
    /// variant `variant` of 3D macro file `file`, refused unless it holds exactly one
    /// enclosure or mounting panel and at least one mounting rail.
    pub fn set_generator_layout_macro(
        &self,
        store: &Path,
        library: &str,
        typical: &str,
        file: &Path,
        variant: char,
    ) -> Result<(), String> {
        let (source, content) = self.generator_layout(file, variant)?;
        self.edit_generator_library(store, library, |l| {
            seized_core::bld_layout::set_layout_macro(&mut l.editing, typical, source, &content)
        })
    }

    /// Sets the script of Script Typical `typical` (BLD-015): script file `file`, usable only
    /// with one start function taking the project's name.
    pub fn set_generator_script(
        &self,
        store: &Path,
        library: &str,
        typical: &str,
        file: &Path,
    ) -> Result<(), String> {
        let script = crate::scripting::Script::load(file)?;
        let start = script.start()?;
        let project = seized_core::bld_layout::PROJECT_NAME_PARAMETER;
        if !start.params.iter().any(|p| p == project) {
            return Err(format!(
                "{}: the start function takes no {project} parameter",
                file.display()
            ));
        }
        let name = file
            .strip_prefix(&self.macros_dir)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        self.edit_generator_library(store, library, |l| {
            seized_core::bld_layout::set_script(&mut l.editing, typical, &name)
        })
    }

    /// Writes library `library` to library file `file` (BLD-006); Designers only.
    pub fn export_generator_library(
        &self,
        store: &Path,
        library: &str,
        file: &Path,
        what: seized_store::bld_store::Export,
    ) -> Result<(), String> {
        seized_core::bld::require_designer(self.generator_role())?;
        let st = seized_store::bld_store::LibraryStore::open(store).map_err(|e| e.to_string())?;
        let text = st.export(library, what).map_err(|e| e.to_string())?;
        std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Creates the library library file `file` holds in store `store` (BLD-006); Designers
    /// only. Its name.
    pub fn import_generator_library(&self, store: &Path, file: &Path) -> Result<String, String> {
        seized_core::bld::require_designer(self.generator_role())?;
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut st =
            seized_store::bld_store::LibraryStore::open(store).map_err(|e| e.to_string())?;
        Ok(st.import(&text).map_err(|e| e.to_string())?.name)
    }

    /// Adds variant `variant` of macro file `file` to Macro Typical `typical` of library
    /// `library` in store `store` (BLD-009); Designers only (BLD-002).
    pub fn add_generator_macro(
        &mut self,
        store: &Path,
        library: &str,
        typical: &str,
        file: &Path,
        variant: char,
    ) -> Result<(), String> {
        let source = self.generator_macro(file, variant)?;
        self.edit_generator_library(store, library, |l| {
            seized_core::bld_typicals::add_macro(&mut l.editing, typical, source).map(drop)
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::actions::tests::test_state;
    use crate::state::AppState;
    use seized_core::bld_typicals::MacroKind;

    #[test]
    fn a_macro_files_placeholders_reach_the_generator() {
        // BLD-009: a window macro with a placeholder object and its variables.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (page_macro, window_macro) =
            crate::config_generate_ui::tests::macros(&mut s, tmp.path());
        s.macros_dir = tmp.path().to_path_buf();
        let m = s.generator_macro(&window_macro, 'A').unwrap();
        assert_eq!(m.file, "macros/Starter.sschwm");
        assert_eq!(m.kind, MacroKind::Window);
        assert_eq!(m.variables(), ["Label"]);
        let p = s.generator_macro(&page_macro, 'A').unwrap();
        assert_eq!(p.kind, MacroKind::Page);
        assert!(s.generator_macro(&window_macro, 'Z').is_err());
        // Without rights management everybody designs.
        assert_eq!(s.generator_role(), Some(seized_core::bld::Role::Designer));
        // Through the action, into a library store.
        let store = tmp.path().join("generator.sbld");
        {
            let st = seized_store::bld_store::LibraryStore::open(&store).unwrap();
            let mut lib = st.create("Motors").unwrap();
            seized_core::bld_typicals::create(
                &mut lib.editing,
                seized_core::bld::TypicalKind::Macro,
                "Starter",
            )
            .unwrap();
            let mut st = st;
            st.save("Motors", &lib).unwrap();
        }
        let mut ctx = seized_core::action::ActionContext::new();
        for (k, v) in [
            ("Store", store.to_str().unwrap()),
            ("Library", "Motors"),
            ("Typical", "Starter"),
            ("File", window_macro.to_str().unwrap()),
        ] {
            ctx.set(k, v);
        }
        s.run_action(
            Some(seized_core::action::Channel::Script),
            "generator.add_macro",
            &mut ctx,
        )
        .unwrap();
        let st = seized_store::bld_store::LibraryStore::open(&store).unwrap();
        let lib = st.load("Motors").unwrap().unwrap();
        assert_eq!(
            lib.editing.typicals[0].macros[0].source.file,
            "macros/Starter.sschwm"
        );
    }

    /// A library store with Macro Typical Feeder (the page macro titled by the motor, the
    /// starter window macro at 100,150 labelled by it, a second starter to its right) offered
    /// two instances at a time by configurator Line.
    pub(crate) fn feeder_library(s: &mut AppState, dir: &std::path::Path) -> std::path::PathBuf {
        use seized_core::bld::TypicalKind;
        use seized_core::bld_rules::{Binding, Direction, Position, Structure};
        use seized_core::bld_typicals::{Instancing, MacroElement};
        use std::collections::BTreeMap;
        let (page_macro, window_macro) = crate::config_generate_ui::tests::macros(s, dir);
        s.macros_dir = dir.to_path_buf();
        let store = dir.join("generator.sbld");
        let mut st = seized_store::bld_store::LibraryStore::open(&store).unwrap();
        let mut lib = st.create("Machines").unwrap();
        let c = &mut lib.editing;
        seized_core::bld_typicals::create(c, TypicalKind::Macro, "Feeder").unwrap();
        let t = &mut c.typicals[0];
        seized_core::bld_vars::create(&mut t.variables, "Motor").unwrap();
        t.variables[0].mandatory = true;
        let mut page = MacroElement::new(s.generator_macro(&page_macro, 'A').unwrap());
        page.bindings.insert(
            "Title".into(),
            Binding::Formula("='Feeder ' + Motor".into()),
        );
        page.structure = Structure::Values(BTreeMap::from([(
            "location_designation".into(),
            "='L' + InstanceIndex".into(),
        )]));
        let mut k1 = MacroElement::new(s.generator_macro(&window_macro, 'A').unwrap());
        k1.position = Position::Absolute {
            x: "100".into(),
            y: "150".into(),
        };
        k1.bindings
            .insert("Label".into(), Binding::Variable("Motor".into()));
        let mut k2 = MacroElement::new(s.generator_macro(&window_macro, 'A').unwrap());
        k2.position = Position::Sequential {
            direction: Direction::Right,
            spacing: "20".into(),
        };
        k2.bindings
            .insert("Label".into(), Binding::Formula("=Motor + '.2'".into()));
        t.macros = vec![page, k1, k2];
        seized_core::bld_typicals::create(c, TypicalKind::Configurator, "Line").unwrap();
        seized_core::bld_groups::add_element(c, "Line", "Feeder").unwrap();
        seized_core::bld_groups::set_instances(c, "Line", 0, Instancing::Max(4)).unwrap();
        st.save("Machines", &lib).unwrap();
        store
    }

    /// Per page in order: its description, location and the texts on it with where they are.
    fn summary(s: &AppState) -> String {
        use seized_core::{props::class, text};
        let lang = seized_core::value::Lang::new("en");
        let doc = s.project_doc().unwrap();
        let mut out = String::new();
        for p in s.page_order() {
            let pg = doc.get(p).unwrap();
            out.push_str(&format!(
                "{} {}\n",
                seized_core::page::PageRef(pg).description(&lang, &lang),
                pg.text("location_designation")
            ));
            let mut texts: Vec<String> = doc
                .children(p)
                .filter(|o| o.class == class::TEXT)
                .map(|o| {
                    let at = seized_core::graphics::shape_of(o).unwrap().bounds().min;
                    format!("  {} {},{}\n", text::content_of(o, &lang), at.x, at.y)
                })
                .collect();
            texts.sort();
            out.extend(texts);
        }
        out
    }

    #[test]
    fn a_configured_library_generates_the_expected_pages() {
        // BLD-023 AC and BLD-024: two instances, compared with a golden summary.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let store = feeder_library(&mut s, tmp.path());
        let target = tmp.path().join("target");
        std::fs::create_dir_all(&target).unwrap();
        s.create_project(&target, "Plant").unwrap();
        // Macro files are named relative to the macro folder generation runs with.
        s.macros_dir = tmp.path().to_path_buf();
        let mut ctx = seized_core::action::ActionContext::new();
        for (k, v) in [
            ("Store", store.to_str().unwrap()),
            ("Library", "Machines"),
            ("Configurator", "Line"),
            (
                "Answers",
                r#"{"Feeder": [{"Motor": "M1"}, {"Motor": "M2"}]}"#,
            ),
        ] {
            ctx.set(k, v);
        }
        s.run_action(
            Some(seized_core::action::Channel::Script),
            "generator.generate",
            &mut ctx,
        )
        .unwrap();
        // A sequential macro keeps its own Y beside the box of the one before (BLD-011);
        // text boxes are estimated either side of their insertion points.
        let instance = |m: &str, l: &str| {
            format!(
                "Feeder {m} {l}\n  #<Plug:EP> 100,170\n  #<Plug:EP> 183.5,50\n  \
                 #<Socket:S1> 100,200\n  {m} 100,150\n  {m}.2 183.5,30\n"
            )
        };
        assert_eq!(
            summary(&s),
            format!("{}{}", instance("M1", "L0"), instance("M2", "L1"))
        );
        // One step: one undo takes it all back.
        s.undo(1).unwrap();
        assert!(s.page_order().is_empty());
        // An unset mandatory variable refuses generation, and leaves nothing behind.
        ctx.set("Answers", r#"{"Feeder": [{"Motor": "M1"}, {}]}"#);
        let err = s
            .run_action(
                Some(seized_core::action::Channel::Script),
                "generator.generate",
                &mut ctx,
            )
            .unwrap_err();
        assert!(format!("{err:?}").contains("Motor"), "{err:?}");
        assert!(s.page_order().is_empty());
        // Five instances are more than Line offers.
        ctx.set("Answers", r#"{"Feeder": [{}, {}, {}, {}, {}]}"#);
        assert!(
            s.run_action(
                Some(seized_core::action::Channel::Script),
                "generator.generate",
                &mut ctx,
            )
            .is_err()
        );
    }

    fn run(s: &mut AppState, id: &str, args: &[(&str, &str)]) -> Result<String, String> {
        let mut ctx = seized_core::action::ActionContext::new();
        for (k, v) in args {
            ctx.set(k, *v);
        }
        s.run_action(Some(seized_core::action::Channel::Script), id, &mut ctx)
            .map_err(|e| format!("{e:?}"))?;
        Ok(ctx
            .get("Messages")
            .or(ctx.get(seized_core::action::RESULT))
            .unwrap_or_default()
            .to_string())
    }

    #[test]
    fn syncing_lists_a_variant_that_is_gone_and_libraries_travel_as_files() {
        // BLD-007 AC: the library refers to a variant the macro file no longer has.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let store = feeder_library(&mut s, tmp.path());
        let st = store.to_str().unwrap();
        {
            let mut ls = seized_store::bld_store::LibraryStore::open(&store).unwrap();
            let mut lib = ls.load("Machines").unwrap().unwrap();
            lib.editing.typicals[0].macros[2].source.variant = 'B';
            lib.publish();
            ls.save("Machines", &lib).unwrap();
        }
        let messages = run(
            &mut s,
            "generator.sync_macros",
            &[("Store", st), ("Library", "Machines")],
        )
        .unwrap();
        assert!(
            messages.starts_with("Feeder macro 3: macros/Starter.sschwm variant B:"),
            "{messages}"
        );
        assert_eq!(messages.lines().count(), 1, "the others are found");
        // BLD-006: exported with its version, imported into another store.
        let file = tmp.path().join("Machines.sbldx");
        let f = file.to_str().unwrap();
        run(
            &mut s,
            "generator.export_library",
            &[
                ("Store", st),
                ("Library", "Machines"),
                ("File", f),
                ("Versions", "all"),
            ],
        )
        .unwrap();
        let other = tmp.path().join("other.sbld");
        let name = run(
            &mut s,
            "generator.import_library",
            &[("Store", other.to_str().unwrap()), ("File", f)],
        )
        .unwrap();
        assert_eq!(name, "Machines");
        let open = |p: &std::path::Path| {
            seized_store::bld_store::LibraryStore::open(p)
                .unwrap()
                .load("Machines")
                .unwrap()
                .unwrap()
        };
        assert_eq!(open(&other), open(&store));
        // The diagnostic report.
        let report = tmp.path().join("report.txt");
        run(
            &mut s,
            "generator.library_report",
            &[
                ("Store", st),
                ("Library", "Machines"),
                ("File", report.to_str().unwrap()),
            ],
        )
        .unwrap();
        let text = std::fs::read_to_string(report).unwrap();
        assert!(
            text.contains("Version 1 (published), content: ok"),
            "{text}"
        );
    }

    /// A function with device tag `dt`, definition `def`, main, with a part of size `size`.
    fn device(s: &mut AppState, dt: &str, def: &str, part: &str, size: (f64, f64, f64)) {
        use seized_core::command::Change;
        use seized_core::object::Object;
        use seized_core::value::Value;
        use seized_core::{function, part_reference as pr, parts};
        let mut central = seized_core::command::Session::new(
            seized_core::object::Document::new(),
            seized_core::props::PropertyRegistry::standard(),
        );
        let db = parts::new_database("C");
        let db_id = db.id;
        central
            .commit_system("db", vec![Change::Insert(db)])
            .unwrap();
        let (p, c) = parts::new_part(&central.doc, db_id, part, "").unwrap();
        central.commit_system("part", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, size.0),
            (seized_core::part_data::HEIGHT_KEY, size.1),
            ("part.depth", size.2),
        ] {
            central
                .commit_system("dim", vec![Change::set(p, k, Value::Dec(v))])
                .unwrap();
        }
        let root = s.project.as_ref().unwrap().root;
        let mut f = Object::new(function::CLASS);
        f.parent = Some(root);
        for (k, v) in [
            (
                seized_core::identifier::Block::Device.key(),
                Value::Text(dt.into()),
            ),
            (function::DEFINITION_KEY, Value::Text(def.into())),
            (function::MAIN_KEY, Value::Bool(true)),
        ] {
            f.props.insert_raw(k, 0, v);
        }
        let fid = f.id;
        let session = &mut s.project.as_mut().unwrap().session;
        let mut cs = pr::store_parts(&session.doc, &central.doc, &[(part.into(), String::new())])
            .unwrap_or_default();
        cs.push(Change::Insert(f));
        cs.extend(pr::new_references(fid, &[pr::Row::new(part, "")]).unwrap());
        session.commit_system("device", cs).unwrap();
    }

    #[test]
    fn a_generated_layout_places_its_devices_on_the_rail_and_scripts_run_last() {
        // BLD-014 AC: the layout space's rail takes the terminals, the strips of different
        // device tags the spacing apart; BLD-015: the script runs with its parameters.
        use seized_core::bld::TypicalKind;
        use seized_core::bld_rules::Binding;
        use seized_core::mechanics3d::LengthKind;
        use seized_core::placement3d as p3;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let authoring = tmp.path().join("authoring");
        std::fs::create_dir_all(&authoring).unwrap();
        s.create_project(&authoring, "Authoring").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space)[0].0;
        let rail = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((50.0, 400.0), (550.0, 400.0)),
            )
            .unwrap();
        let rail_name = s
            .session()
            .unwrap()
            .doc
            .get(rail)
            .unwrap()
            .text(p3::NAME_KEY)
            .to_string();
        let macro_file = tmp.path().join("Cabinet.sschlm");
        s.write_3d_macro(
            space,
            &[],
            &macro_file,
            &seized_geom::model3d::Rigid::IDENTITY,
            ('A', ""),
            false,
        )
        .unwrap();
        let script = tmp.path().join("finish.rhai");
        std::fs::write(
            &script,
            "/// @start\nfn run(ProjectName, Mode) { if Mode != \"fast\" { throw \"slow\"; } }\n",
        )
        .unwrap();
        let bad = tmp.path().join("bad.rhai");
        std::fs::write(&bad, "/// @start\nfn run(Mode) { }\n").unwrap();
        s.macros_dir = tmp.path().to_path_buf();
        let store = tmp.path().join("generator.sbld");
        {
            let mut st = seized_store::bld_store::LibraryStore::open(&store).unwrap();
            let mut lib = st.create("Cabinets").unwrap();
            let c = &mut lib.editing;
            for (kind, name) in [
                (TypicalKind::LayoutSpace, "Cabinet"),
                (TypicalKind::Script, "Finish"),
                (TypicalKind::Configurator, "Plant"),
            ] {
                seized_core::bld_typicals::create(c, kind, name).unwrap();
            }
            st.save("Cabinets", &lib).unwrap();
        }
        let st = store.to_str().unwrap();
        let f = macro_file.to_str().unwrap();
        run(
            &mut s,
            "generator.set_layout_macro",
            &[
                ("Store", st),
                ("Library", "Cabinets"),
                ("Typical", "Cabinet"),
                ("File", f),
            ],
        )
        .unwrap();
        let err = run(
            &mut s,
            "generator.set_script",
            &[
                ("Store", st),
                ("Library", "Cabinets"),
                ("Typical", "Finish"),
                ("File", bad.to_str().unwrap()),
            ],
        )
        .unwrap_err();
        assert!(err.contains("ProjectName"), "{err}");
        run(
            &mut s,
            "generator.set_script",
            &[
                ("Store", st),
                ("Library", "Cabinets"),
                ("Typical", "Finish"),
                ("File", script.to_str().unwrap()),
            ],
        )
        .unwrap();
        let set_mode = |mode: &str| {
            let mut ls = seized_store::bld_store::LibraryStore::open(&store).unwrap();
            let mut lib = ls.load("Cabinets").unwrap().unwrap();
            let c = &mut lib.editing;
            let l = seized_core::bld_layout::layout_mut(c, "Cabinet").unwrap();
            l.name = "+A1".into();
            l.x_offset = "20".into();
            l.spacing = "10".into();
            seized_core::bld_layout::assign_rail(
                c,
                "Cabinet",
                &rail_name,
                vec!["terminals".into()],
            )
            .unwrap();
            let sc = seized_core::bld_layout::script_mut(c, "Finish").unwrap();
            sc.parameters.clear();
            seized_core::bld_layout::add_parameter(
                c,
                "Finish",
                "Mode",
                Binding::Fixed(mode.into()),
            )
            .unwrap();
            if c.typicals[2].elements.is_empty() {
                seized_core::bld_groups::add_element(c, "Plant", "Cabinet").unwrap();
                let g = seized_core::bld_groups::add_element(c, "Plant", "Finish");
                assert!(g.is_err(), "scripts only through a group");
                seized_core::bld_typicals::create(c, TypicalKind::Group, "Tail").unwrap();
                seized_core::bld_groups::add_element(c, "Tail", "Finish").unwrap();
                seized_core::bld_groups::add_element(c, "Plant", "Tail").unwrap();
            }
            ls.save("Cabinets", &lib).unwrap();
        };
        set_mode("fast");
        // The target: two terminals of X1, one of X2, a relay elsewhere.
        let target = tmp.path().join("target");
        std::fs::create_dir_all(&target).unwrap();
        s.create_project(&target, "Plant").unwrap();
        s.macros_dir = tmp.path().to_path_buf();
        device(
            &mut s,
            "X1",
            "terminals/feed_through",
            "T1",
            (6.0, 50.0, 40.0),
        );
        device(
            &mut s,
            "X2",
            "terminals/feed_through",
            "T1",
            (6.0, 50.0, 40.0),
        );
        device(
            &mut s,
            "X1",
            "terminals/feed_through",
            "T1",
            (6.0, 50.0, 40.0),
        );
        device(&mut s, "K1", "relays/coil", "R1", (20.0, 80.0, 60.0));
        let messages = run(
            &mut s,
            "generator.generate",
            &[
                ("Store", st),
                ("Library", "Cabinets"),
                ("Configurator", "Plant"),
            ],
        )
        .unwrap();
        assert_eq!(messages, "");
        let doc = &s.session().unwrap().doc;
        let space = doc
            .of_class(seized_core::layout_space::CLASS)
            .find(|o| o.text(seized_core::layout_space::NAME_KEY) == "+A1")
            .unwrap()
            .id;
        let rail = p3::items_in(doc, space)
            .into_iter()
            .find(|o| o.text(p3::NAME_KEY) == rail_name)
            .unwrap();
        let mut on_rail: Vec<(String, f64)> = doc
            .children(rail.id)
            .filter(|o| p3::is_item(o))
            .map(|o| {
                (
                    o.text(seized_core::identifier::Block::Device.key())
                        .to_string(),
                    (p3::world(doc, o).translation.x * 10.0).round() / 10.0,
                )
            })
            .collect();
        on_rail.sort_by(|a, b| a.1.total_cmp(&b.1));
        let x0 = on_rail[0].1;
        let rel: Vec<(&str, f64)> = on_rail.iter().map(|(t, x)| (t.as_str(), x - x0)).collect();
        // X1, X1 side by side, then 10 mm, then X2; the relay is not a terminal.
        assert_eq!(rel, [("X1", 0.0), ("X1", 6.0), ("X2", 22.0)]);
        // One undo takes the run back; a script that fails takes its whole run back.
        s.undo(1).unwrap();
        let doc = &s.session().unwrap().doc;
        let items = doc.of_class(seized_core::layout_space::CLASS).count();
        assert_eq!(items, 0);
        set_mode("slow");
        let err = run(
            &mut s,
            "generator.generate",
            &[
                ("Store", st),
                ("Library", "Cabinets"),
                ("Configurator", "Plant"),
            ],
        )
        .unwrap_err();
        assert!(err.contains("slow"), "{err}");
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::layout_space::CLASS)
                .count(),
            items
        );
    }
}
