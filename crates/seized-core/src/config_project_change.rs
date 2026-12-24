//! Project-change files and their update plug-ins (T11.18; spec ECM-032, ECM-033, ECU-067,
//! ECU-068): a configurator project's units, components and own values written as a
//! semicolon-separated file anyone can edit in a spreadsheet, imported again into the
//! project or into a new one; and declarative update plug-ins that rewrite a file exported
//! from an older version of the modular system before it is imported.
//!
//! The file (ADR-0184 places it beside the model exchange file):
//!
//! ```text
//! #seized-project-change;1;<modular-system version>
//! project;<project>;<imported libraries, comma-separated>
//! unit;<project>;<unit path>
//! component;<project>;<component path>;<class>;<placeholder>
//! value;<project>;<component path>;<parameter>;<value, or a formula with =>
//! datum;<project>;<component path>;<parameter>;<a collection value as JSON>
//! ```
//!
//! Paths are the absolute names below the project. Fields holding `;`, `"` or a line break
//! are quoted, doubling `"` inside.

use crate::command::{Change, apply_raw};
use crate::config_component::{self as cc, Datum};
use crate::config_model::{self as cm, AssemblyKind};
use crate::object::{Document, ObjectId};

pub const HEADER: &str = "#seized-project-change";
pub const VERSION: u32 = 1;
/// The file's extension.
pub const EXTENSION: &str = "csv";

/// One row of the file.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Project {
        name: String,
        imports: Vec<String>,
    },
    Unit {
        project: String,
        path: String,
    },
    Component {
        project: String,
        path: String,
        class: String,
        placeholder: String,
    },
    Value {
        project: String,
        path: String,
        parameter: String,
        text: String,
    },
    Datum {
        project: String,
        path: String,
        parameter: String,
        json: String,
    },
}

/// A project-change file: the modular-system version it was exported from and its rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChangeFile {
    pub version: String,
    pub rows: Vec<Row>,
}

fn field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Splits `text` into records of fields, honouring quotes (a quoted field may hold line
/// breaks).
fn records(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    let mut rec: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cur.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => cur.push(c),
            (false, '"') if cur.is_empty() => quoted = true,
            (false, ';') => rec.push(std::mem::take(&mut cur)),
            (false, '\r') => {}
            (false, '\n') => {
                rec.push(std::mem::take(&mut cur));
                out.push(std::mem::take(&mut rec));
                any = false;
            }
            (false, c) => cur.push(c),
        }
    }
    if quoted {
        return Err("A quoted field is not closed".into());
    }
    if any {
        rec.push(cur);
        out.push(rec);
    }
    Ok(out)
}

impl ChangeFile {
    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER};{VERSION};{}\n", field(&self.version));
        for r in &self.rows {
            let fields: Vec<&str> = match r {
                Row::Project { name, imports } => {
                    out.push_str(&format!(
                        "project;{};{}\n",
                        field(name),
                        field(&imports.join(", "))
                    ));
                    continue;
                }
                Row::Unit { project, path } => vec!["unit", project, path],
                Row::Component {
                    project,
                    path,
                    class,
                    placeholder,
                } => vec!["component", project, path, class, placeholder],
                Row::Value {
                    project,
                    path,
                    parameter,
                    text,
                } => vec!["value", project, path, parameter, text],
                Row::Datum {
                    project,
                    path,
                    parameter,
                    json,
                } => vec!["datum", project, path, parameter, json],
            };
            out.push_str(&fields.into_iter().map(field).collect::<Vec<_>>().join(";"));
            out.push('\n');
        }
        out
    }

    pub fn parse(text: &str) -> Result<ChangeFile, String> {
        let recs = records(text)?;
        let head = recs.first().ok_or("The file is empty")?;
        if head.first().map(String::as_str) != Some(HEADER) {
            return Err("Not a project-change file".into());
        }
        if head.get(1).and_then(|v| v.parse::<u32>().ok()) != Some(VERSION) {
            return Err("This project-change file version is not supported".into());
        }
        let version = head.get(2).cloned().unwrap_or_default();
        let mut rows = Vec::new();
        for (k, r) in recs.iter().enumerate().skip(1) {
            if r.iter().all(|f| f.trim().is_empty()) {
                continue;
            }
            let f = |i: usize| -> Result<String, String> {
                r.get(i)
                    .cloned()
                    .ok_or_else(|| format!("Line {}: a field is missing", k + 1))
            };
            rows.push(match r[0].as_str() {
                "project" => Row::Project {
                    name: f(1)?,
                    imports: f(2)?
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .collect(),
                },
                "unit" => Row::Unit {
                    project: f(1)?,
                    path: f(2)?,
                },
                "component" => Row::Component {
                    project: f(1)?,
                    path: f(2)?,
                    class: f(3)?,
                    placeholder: r.get(4).cloned().unwrap_or_default(),
                },
                "value" => Row::Value {
                    project: f(1)?,
                    path: f(2)?,
                    parameter: f(3)?,
                    text: f(4)?,
                },
                "datum" => Row::Datum {
                    project: f(1)?,
                    path: f(2)?,
                    parameter: f(3)?,
                    json: f(4)?,
                },
                other => return Err(format!("Line {}: unknown row {other}", k + 1)),
            });
        }
        Ok(ChangeFile { version, rows })
    }

    /// The projects the file holds, in order.
    pub fn projects(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|r| match r {
                Row::Project { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }
}

/// `id`'s path below project `project`: its absolute name without the project's.
fn path_in(doc: &Document, project: ObjectId, id: ObjectId) -> String {
    let p = cm::absolute_name(doc, project);
    let a = cm::absolute_name(doc, id);
    a.strip_prefix(&p)
        .and_then(|r| r.strip_prefix('.'))
        .unwrap_or(&a)
        .to_string()
}

fn is_on_extension_point(doc: &Document, id: ObjectId) -> bool {
    let Some(o) = doc.get(id) else { return false };
    let ph = o.text(cc::PLACEHOLDER_KEY);
    if ph.is_empty() {
        return false;
    }
    o.parent
        .and_then(|p| doc.get(p))
        .and_then(|p| cc::class_named(doc, p.text(cc::OF_KEY)))
        .and_then(|c| {
            cc::placeholders(doc, c)
                .into_iter()
                .find(|x| cm::name(x) == ph)
        })
        .and_then(|x| x.get(cc::EXTENSION_KEY))
        .and_then(crate::value::Value::as_bool)
        == Some(true)
}

fn scalar(d: &Datum) -> bool {
    matches!(
        d,
        Datum::Null
            | Datum::Bool(_)
            | Datum::Int(_)
            | Datum::Whole(_)
            | Datum::Real(_)
            | Datum::Str(_)
    )
}

/// Export project changes (ECM-032, ECU-067): project `project`'s units, components and own
/// values; components on extension points (with what is below them) only when
/// `with_extensions`.
pub fn export(
    doc: &Document,
    project: ObjectId,
    with_extensions: bool,
    version: &str,
) -> Result<ChangeFile, String> {
    let p = doc
        .get(project)
        .filter(|o| cm::kind(o) == Some(AssemblyKind::Project))
        .ok_or("Choose a configurator project")?;
    let pname = cm::name(p).to_string();
    let mut rows = vec![Row::Project {
        name: pname.clone(),
        imports: cm::imports(p),
    }];
    let mut todo: Vec<ObjectId> = vec![project];
    while let Some(id) = todo.pop() {
        let mut kids: Vec<&crate::object::Object> = doc.children(id).collect();
        kids.sort_by(|a, b| cm::name(a).cmp(cm::name(b)));
        // Depth first, in name order: parents before their children.
        for k in kids.into_iter().rev() {
            match k.class.as_str() {
                cm::UNIT_CLASS | cm::MECHATRONIC_CLASS => todo.push(k.id),
                cc::INSTANCE_CLASS => {
                    if !with_extensions && is_on_extension_point(doc, k.id) {
                        continue;
                    }
                    todo.push(k.id);
                }
                _ => {}
            }
        }
        let Some(o) = doc.get(id) else { continue };
        match o.class.as_str() {
            cm::UNIT_CLASS => rows.push(Row::Unit {
                project: pname.clone(),
                path: path_in(doc, project, id),
            }),
            cc::INSTANCE_CLASS => {
                let path = path_in(doc, project, id);
                rows.push(Row::Component {
                    project: pname.clone(),
                    path: path.clone(),
                    class: o.text(cc::OF_KEY).to_string(),
                    placeholder: o.text(cc::PLACEHOLDER_KEY).to_string(),
                });
                let mut names: Vec<String> = doc
                    .children(id)
                    .filter(|v| v.class == cc::VALUE_CLASS)
                    .map(|v| cm::name(v).to_string())
                    .collect();
                names.sort();
                for n in names {
                    if let Some(f) = crate::config_param_def::project_formula(doc, id, &n) {
                        rows.push(Row::Value {
                            project: pname.clone(),
                            path: path.clone(),
                            parameter: n.clone(),
                            text: f.to_string(),
                        });
                    } else if let Some(Ok(d)) = cc::stored_value(doc, id, &n) {
                        rows.push(if scalar(&d) {
                            Row::Value {
                                project: pname.clone(),
                                path: path.clone(),
                                parameter: n.clone(),
                                text: crate::config_discipline::text_of(doc, &d),
                            }
                        } else {
                            Row::Datum {
                                project: pname.clone(),
                                path: path.clone(),
                                parameter: n.clone(),
                                json: d.to_json(),
                            }
                        });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(ChangeFile {
        version: version.to_string(),
        rows,
    })
}

/// What an import does with the file's projects (ECU-068).
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Every project into the existing one of its name (made when missing); with
    /// `update_existing` false an existing project is refused.
    Same { update_existing: bool },
    /// The file's one project into a new project of this name.
    New(String),
}

/// The structure root of path `parent` (empty: the project's root) in project `project`.
fn root_at(doc: &Document, project: ObjectId, parent: &str) -> Option<ObjectId> {
    let mut cur = project;
    if !parent.is_empty() {
        for seg in parent.split('.') {
            let below = cm::mechatronic_root_of(doc, cur).unwrap_or(cur);
            cur = doc
                .children(cur)
                .chain(doc.children(below))
                .find(|o| {
                    (o.class == cm::UNIT_CLASS || o.class == cc::INSTANCE_CLASS)
                        && cm::name(o) == seg
                })?
                .id;
        }
    }
    let o = doc.get(cur)?;
    Some(if o.class == cc::INSTANCE_CLASS {
        cur
    } else {
        cm::mechatronic_root_of(doc, cur).unwrap_or(cur)
    })
}

fn container_at(doc: &Document, project: ObjectId, path: &str) -> Option<ObjectId> {
    if path.is_empty() {
        return Some(project);
    }
    let mut cur = project;
    for seg in path.split('.') {
        cur = doc
            .children(cur)
            .find(|o| o.class == cm::UNIT_CLASS && cm::name(o) == seg)?
            .id;
    }
    Some(cur)
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('.').unwrap_or(("", path))
}

/// The result of an import: what it changed, logged by the caller.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    pub changes: Vec<Change>,
    pub projects: Vec<ObjectId>,
    pub messages: Vec<String>,
}

/// Import project changes (ECM-032, ECU-068) into `doc` as `target` says: projects made or
/// updated, components made where missing (a component of another class at a path is an
/// error), own values set; components not in the file removed from an updated project,
/// except those its class installs. Without extension-point components in the file, the
/// extension points are updated afterwards.
pub fn import(doc: &Document, file: &ChangeFile, target: &Target) -> Result<Imported, String> {
    let projects = file.projects();
    if projects.is_empty() {
        return Err("The file holds no project".into());
    }
    if matches!(target, Target::New(_)) && projects.len() > 1 {
        return Err("The file holds several projects: they import into their own".into());
    }
    let mut work = doc.clone();
    let mut out = Imported::default();
    let step = |work: &mut Document, cs: Vec<Change>, out: &mut Imported| {
        apply_raw(work, cs.clone());
        out.changes.extend(cs);
    };
    let has_extension_rows = file
        .rows
        .iter()
        .any(|r| matches!(r, Row::Component { placeholder, .. } if !placeholder.is_empty()));
    for pname in &projects {
        let imports = file
            .rows
            .iter()
            .find_map(|r| match r {
                Row::Project { name, imports } if name == pname => Some(imports.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let into = match target {
            Target::New(n) => n.clone(),
            Target::Same { .. } => pname.clone(),
        };
        let existing = cm::assemblies(&work, AssemblyKind::Project)
            .into_iter()
            .find(|a| cm::name(a) == into)
            .map(|a| a.id);
        let (project, updating) = match (existing, target) {
            (Some(_), Target::New(_)) => {
                return Err(format!("There is a project named {into} already"));
            }
            (
                Some(_),
                Target::Same {
                    update_existing: false,
                },
            ) => {
                return Err(format!(
                    "{into} exists; import with update existing to update it"
                ));
            }
            (Some(p), _) => (p, true),
            (None, _) => {
                let (p, cs) = cm::add_assembly(&work, AssemblyKind::Project, &into, &imports)?;
                step(&mut work, cs, &mut out);
                (p, false)
            }
        };
        out.projects.push(project);
        let mut listed: Vec<ObjectId> = Vec::new();
        for r in &file.rows {
            match r {
                Row::Unit { project: p, path } if p == pname => {
                    if container_at(&work, project, path).is_none() {
                        let (parent, name) = split(path);
                        let c = container_at(&work, project, parent)
                            .ok_or_else(|| format!("{pname}: no unit {parent}"))?;
                        let (_, cs) = cm::add_unit(&work, c, name, "")?;
                        step(&mut work, cs, &mut out);
                    }
                }
                Row::Component {
                    project: p,
                    path,
                    class,
                    placeholder,
                } if p == pname => {
                    let (parent, name) = split(path);
                    let root = root_at(&work, project, parent)
                        .ok_or_else(|| format!("{pname}: {path}: no parent {parent}"))?;
                    let found = work
                        .children(root)
                        .find(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == name)
                        .map(|o| (o.id, o.text(cc::OF_KEY).to_string()));
                    let id = match found {
                        Some((id, of)) if of == *class => id,
                        Some((_, of)) => {
                            return Err(format!(
                                "{pname}: {path} is a {of} here, a {class} in the file"
                            ));
                        }
                        None => {
                            let ph = (!placeholder.is_empty()).then_some(placeholder.as_str());
                            let (id, cs) = cc::instantiate(&work, root, class, name, ph)
                                .map_err(|e| format!("{pname}: {path}: {e}"))?;
                            step(&mut work, cs, &mut out);
                            id
                        }
                    };
                    listed.push(id);
                }
                Row::Value {
                    project: p,
                    path,
                    parameter,
                    text,
                } if p == pname => {
                    let id = component_at(&work, project, path)
                        .ok_or_else(|| format!("{pname}: no component {path}"))?;
                    let cs = if crate::config_formula::is_formula(text) {
                        crate::config_param_def::set_project_formula(&work, id, parameter, text)?
                    } else {
                        let (ty, _) = cc::formula_of(&work, id, parameter)
                            .map_err(|e| format!("{pname}: {path}: {e}"))?;
                        // Text is taken as written: the file holds values without
                        // annotations, so quotes and blanks in a String are its own.
                        let d = if matches!(ty.as_str(), "String" | "Plug" | "Socket") {
                            if text.is_empty() {
                                Datum::Null
                            } else {
                                Datum::Str(text.clone())
                            }
                        } else {
                            cc::parse_literal(&work, &ty, text)
                                .map_err(|e| format!("{pname}: {path}.{parameter}: {e}"))?
                        };
                        vec![cc::set_value(&work, id, parameter, &d)?]
                    };
                    step(&mut work, cs, &mut out);
                }
                Row::Datum {
                    project: p,
                    path,
                    parameter,
                    json,
                } if p == pname => {
                    let id = component_at(&work, project, path)
                        .ok_or_else(|| format!("{pname}: no component {path}"))?;
                    let d = Datum::from_json(json)
                        .ok_or_else(|| format!("{pname}: {path}.{parameter}: a damaged value"))?;
                    let c = cc::set_value(&work, id, parameter, &d)?;
                    step(&mut work, vec![c], &mut out);
                }
                _ => {}
            }
        }
        if updating {
            // Components the file no longer lists go, unless their class installs them.
            let stale: Vec<ObjectId> = work
                .of_class(cc::INSTANCE_CLASS)
                .filter(|o| crate::config_maintenance::within(&work, o.id, project))
                .filter(|o| !listed.contains(&o.id))
                .filter(|o| !installed_by_parent(&work, o.id))
                .filter(|o| has_extension_rows || !is_on_extension_point(&work, o.id))
                .map(|o| o.id)
                .collect();
            for id in stale {
                if work.get(id).is_some() {
                    let cs = cc::remove_instance(&work, id);
                    step(&mut work, cs, &mut out);
                }
            }
        }
        if !has_extension_rows {
            for root in [project].into_iter().chain(
                work.of_class(cm::UNIT_CLASS)
                    .filter(|u| crate::config_maintenance::within(&work, u.id, project))
                    .map(|u| u.id)
                    .collect::<Vec<_>>(),
            ) {
                if let Some(r) = cm::mechatronic_root_of(&work, root) {
                    let u = crate::config_extension::update(
                        &work,
                        r,
                        None,
                        crate::config_extension::Levels::All,
                        false,
                    )?;
                    out.messages.extend(u.messages);
                    step(&mut work, u.changes, &mut out);
                }
            }
        }
    }
    Ok(out)
}

fn component_at(doc: &Document, project: ObjectId, path: &str) -> Option<ObjectId> {
    let (parent, name) = split(path);
    let root = root_at(doc, project, parent)?;
    doc.children(root)
        .find(|o| o.class == cc::INSTANCE_CLASS && cm::name(o) == name)
        .map(|o| o.id)
}

/// Whether component `id` is one its parent's class installs (ECC-002): it comes with its
/// parent and is not removed on its own.
fn installed_by_parent(doc: &Document, id: ObjectId) -> bool {
    let Some(o) = doc.get(id) else { return false };
    if !o.text(cc::PLACEHOLDER_KEY).is_empty() {
        return false;
    }
    o.parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == cc::INSTANCE_CLASS)
        .and_then(|p| cc::class_named(doc, p.text(cc::OF_KEY)))
        .is_some_and(|c| {
            cc::installed(doc, c)
                .iter()
                .any(|i| cm::name(i) == cm::name(o))
        })
}

/// An update plug-in (ECM-033): the modular-system version it updates files to, and its
/// operations on the file's rows, run in order.
#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct UpdatePlugin {
    pub target: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The model file name it is restricted to; empty: every model.
    #[serde(default)]
    pub model: String,
    pub operations: Vec<Operation>,
}

/// An update plug-in's operation on a project-change file (ECM-033).
#[derive(Debug, Clone, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    /// Replace part of the absolute paths of project components.
    ReplacePathPart {
        from: String,
        to: String,
    },
    /// Replace an exact component path.
    ReplacePath {
        from: String,
        to: String,
    },
    /// Replace a class path (a renamed or moved class).
    ReplaceClassPath {
        from: String,
        to: String,
    },
    /// Replace a placeholder's name.
    ReplacePlaceholder {
        from: String,
        to: String,
    },
    AddImport {
        project: String,
        library: String,
    },
    DeleteImport {
        project: String,
        library: String,
    },
    /// Rename a component: its path and those below it.
    RenameComponent {
        project: String,
        path: String,
        name: String,
    },
    AddComponent {
        project: String,
        path: String,
        class: String,
        #[serde(default)]
        placeholder: String,
    },
    /// Delete a component (with what is below it and its values).
    DeleteComponent {
        project: String,
        path: String,
    },
    AddParameter {
        project: String,
        path: String,
        parameter: String,
        value: String,
    },
    UpdateParameter {
        project: String,
        path: String,
        parameter: String,
        value: String,
    },
    DeleteParameter {
        project: String,
        path: String,
        parameter: String,
    },
    /// Delete parameters named `parameter` below path `prefix` (empty: everywhere).
    DeleteParameters {
        #[serde(default)]
        prefix: String,
        parameter: String,
    },
}

/// A modular-system version (`<text>V<major>.<minor>`) as numbers for ordering.
pub fn version_number(v: &str) -> Option<(u32, u32)> {
    let at = v.rfind(['V', 'v'])?;
    let (a, b) = v[at + 1..].split_once('.')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn moved(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        return Some(to.to_string());
    }
    path.strip_prefix(from)
        .and_then(|r| r.strip_prefix('.'))
        .map(|r| format!("{to}.{r}"))
}

fn row_path(r: &mut Row) -> Option<(&mut String, &mut String)> {
    match r {
        Row::Unit { project, path }
        | Row::Component { project, path, .. }
        | Row::Value { project, path, .. }
        | Row::Datum { project, path, .. } => Some((project, path)),
        Row::Project { .. } => None,
    }
}

fn require(s: &str, what: &str) -> Result<(), String> {
    if s.trim().is_empty() {
        Err(format!("An update operation was given an empty {what}"))
    } else {
        Ok(())
    }
}

impl Operation {
    fn apply(&self, f: &mut ChangeFile) -> Result<(), String> {
        match self {
            Operation::ReplacePathPart { from, to } => {
                require(from, "path")?;
                for r in &mut f.rows {
                    if let Some((_, p)) = row_path(r) {
                        *p = p.replace(from.as_str(), to);
                    }
                }
            }
            Operation::ReplacePath { from, to } => {
                require(from, "path")?;
                require(to, "path")?;
                for r in &mut f.rows {
                    if let Some((_, p)) = row_path(r)
                        && let Some(m) = moved(p, from, to)
                    {
                        *p = m;
                    }
                }
            }
            Operation::ReplaceClassPath { from, to } => {
                require(from, "class path")?;
                require(to, "class path")?;
                for r in &mut f.rows {
                    if let Row::Component { class, .. } = r
                        && let Some(m) = moved(class, from, to)
                    {
                        *class = m;
                    }
                }
            }
            Operation::ReplacePlaceholder { from, to } => {
                require(from, "placeholder")?;
                for r in &mut f.rows {
                    if let Row::Component { placeholder, .. } = r
                        && placeholder == from
                    {
                        *placeholder = to.clone();
                    }
                }
            }
            Operation::AddImport { project, library }
            | Operation::DeleteImport { project, library } => {
                require(project, "project")?;
                require(library, "library")?;
                let add = matches!(self, Operation::AddImport { .. });
                for r in &mut f.rows {
                    if let Row::Project { name, imports } = r
                        && name == project
                    {
                        imports.retain(|i| i != library);
                        if add {
                            imports.push(library.clone());
                        }
                    }
                }
            }
            Operation::RenameComponent {
                project,
                path,
                name,
            } => {
                require(path, "path")?;
                require(name, "name")?;
                let (parent, _) = split(path);
                let to = if parent.is_empty() {
                    name.clone()
                } else {
                    format!("{parent}.{name}")
                };
                for r in &mut f.rows {
                    if let Some((p, rp)) = row_path(r)
                        && p == project
                        && let Some(m) = moved(rp, path, &to)
                    {
                        *rp = m;
                    }
                }
            }
            Operation::AddComponent {
                project,
                path,
                class,
                placeholder,
            } => {
                require(path, "path")?;
                require(class, "class path")?;
                f.rows.push(Row::Component {
                    project: project.clone(),
                    path: path.clone(),
                    class: class.clone(),
                    placeholder: placeholder.clone(),
                });
            }
            Operation::DeleteComponent { project, path } => {
                require(path, "path")?;
                f.rows.retain_mut(|r| match row_path(r) {
                    Some((p, rp)) => !(p == project && moved(rp, path, "").is_some()),
                    None => true,
                });
            }
            Operation::AddParameter {
                project,
                path,
                parameter,
                value,
            } => {
                require(path, "path")?;
                require(parameter, "parameter")?;
                f.rows.push(Row::Value {
                    project: project.clone(),
                    path: path.clone(),
                    parameter: parameter.clone(),
                    text: value.clone(),
                });
            }
            Operation::UpdateParameter {
                project,
                path,
                parameter,
                value,
            } => {
                require(path, "path")?;
                require(parameter, "parameter")?;
                for r in &mut f.rows {
                    if let Row::Value {
                        project: p,
                        path: rp,
                        parameter: n,
                        text,
                    } = r
                        && p == project
                        && rp == path
                        && n == parameter
                    {
                        *text = value.clone();
                    }
                }
            }
            Operation::DeleteParameter {
                project,
                path,
                parameter,
            } => {
                require(path, "path")?;
                require(parameter, "parameter")?;
                f.rows.retain(|r| {
                    !matches!(r, Row::Value { project: p, path: rp, parameter: n, .. }
                        | Row::Datum { project: p, path: rp, parameter: n, .. }
                        if p == project && rp == path && n == parameter)
                });
            }
            Operation::DeleteParameters { prefix, parameter } => {
                require(parameter, "parameter")?;
                f.rows.retain(|r| {
                    !matches!(r, Row::Value { path: rp, parameter: n, .. }
                        | Row::Datum { path: rp, parameter: n, .. }
                        if n == parameter && (prefix.is_empty() || moved(rp, prefix, "").is_some()))
                });
            }
        }
        Ok(())
    }
}

/// Updates file `f` (ECM-033): the plug-ins for model `model` whose target version is newer
/// than the file's and not newer than `current` run in version order; the file then carries
/// the current version. Returns the names of the plug-ins run.
pub fn update(
    f: &mut ChangeFile,
    plugins: &[UpdatePlugin],
    model: &str,
    current: &str,
) -> Result<Vec<String>, String> {
    let from = version_number(&f.version);
    let to = version_number(current);
    let mut run: Vec<&UpdatePlugin> = plugins
        .iter()
        .filter(|p| p.model.is_empty() || p.model == model)
        .filter(|p| {
            let v = version_number(&p.target);
            v.is_some() && (from.is_none() || v > from) && (to.is_none() || v <= to)
        })
        .collect();
    run.sort_by_key(|p| version_number(&p.target));
    let mut names = Vec::new();
    for p in run {
        for op in &p.operations {
            op.apply(f)?;
        }
        names.push(if p.name.is_empty() {
            p.target.clone()
        } else {
            p.name.clone()
        });
    }
    if !current.is_empty() {
        f.version = current.to_string();
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Library L: Line (top level) installs a Motor and has an extension point Extras for
    /// Sensors; one Sensor class. Project P with a Line in unit Hall.
    fn model() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        let (lib, cs) =
            cm::add_assembly(&doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let mk = |doc: &mut Document, n: &str| {
            let (id, c) = cc::add_class(doc, lib, n, cc::MECHATRONIC, &[]).unwrap();
            apply_raw(doc, vec![c]);
            id
        };
        let line = mk(&mut doc, "Line");
        let motor = mk(&mut doc, "Motor");
        let sensor = mk(&mut doc, "Sensor");
        let cs = cc::set_levels(line, &["Motor".into(), "Sensor".into()], true);
        apply_raw(&mut doc, cs);
        for (c, n, ty, f) in [
            (motor, "Power", "Real", "1.5"),
            (motor, "Label", "String", "M"),
            (line, "Speed", "Integer", "10"),
        ] {
            let (_, ch) = cc::add_parameter(&doc, c, n, ty, "", f).unwrap();
            apply_raw(&mut doc, vec![ch]);
        }
        let (_, c) = cc::add_installed(&doc, line, "M1", "L.Motor").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (_, c) = cc::add_placeholder(&doc, line, "Extras", "L.Sensor", "0..n").unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = cc::set_placeholder_options(
            &doc,
            cc::placeholders(&doc, doc.get(line).unwrap())[0].id,
            true,
            "=true",
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let _ = sensor;
        let (p, cs) = cm::add_assembly(&doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        apply_raw(&mut doc, cs);
        let (hall, cs) = cm::add_unit(&doc, p, "Hall", "").unwrap();
        apply_raw(&mut doc, cs);
        let root = cm::mechatronic_root_of(&doc, hall).unwrap();
        let (l1, cs) = cc::instantiate(&doc, root, "L.Line", "L1", None).unwrap();
        apply_raw(&mut doc, cs);
        let u = crate::config_extension::update(
            &doc,
            l1,
            None,
            crate::config_extension::Levels::All,
            false,
        )
        .unwrap();
        apply_raw(&mut doc, u.changes);
        let m1 = doc.children(l1).find(|o| cm::name(o) == "M1").unwrap().id;
        let c = cc::set_value(&doc, m1, "Power", &Datum::Real(2.5)).unwrap();
        apply_raw(&mut doc, vec![c]);
        let c = cc::set_value(&doc, m1, "Label", &Datum::Str("a;b \"x\"".into())).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = crate::config_param_def::set_project_formula(&doc, l1, "Speed", "=5 * 4").unwrap();
        apply_raw(&mut doc, cs);
        (doc, p)
    }

    fn value(doc: &Document, project: &str, path: &str, name: &str) -> Datum {
        let p = cm::assemblies(doc, AssemblyKind::Project)
            .into_iter()
            .find(|a| cm::name(a) == project)
            .unwrap()
            .id;
        cc::value(doc, component_at(doc, p, path).unwrap(), name).unwrap()
    }

    #[test]
    fn an_edited_value_is_reflected_after_import_into_a_new_project() {
        // ECM-032 AC.
        let (mut doc, p) = model();
        let f = export(&doc, p, true, "V1.0").unwrap();
        let text = f.to_text();
        assert_eq!(ChangeFile::parse(&text).unwrap(), f, "{text}");
        assert!(text.contains("value;P;Hall.L1.M1;Power;2.5"), "{text}");
        let edited = text.replace("Power;2.5", "Power;7.5");
        let file = ChangeFile::parse(&edited).unwrap();
        let r = import(&doc, &file, &Target::New("P2".into())).unwrap();
        apply_raw(&mut doc, r.changes);
        assert_eq!(value(&doc, "P2", "Hall.L1.M1", "Power"), Datum::Real(7.5));
        assert_eq!(
            value(&doc, "P2", "Hall.L1.M1", "Label"),
            Datum::Str("a;b \"x\"".into())
        );
        assert_eq!(
            value(&doc, "P2", "Hall.L1", "Speed"),
            Datum::Int(20),
            "a formula"
        );
        // A new project of a taken name is refused.
        assert!(import(&doc, &file, &Target::New("P2".into())).is_err());
    }

    #[test]
    fn without_extensions_extension_point_objects_are_left_out() {
        // ECU-067 AC; the import updates the extension points again.
        let (mut doc, p) = model();
        let with = export(&doc, p, true, "").unwrap();
        let without = export(&doc, p, false, "").unwrap();
        let has_sensor = |f: &ChangeFile| {
            f.rows
                .iter()
                .any(|r| matches!(r, Row::Component { class, .. } if class == "L.Sensor"))
        };
        assert!(has_sensor(&with));
        assert!(!has_sensor(&without));
        let r = import(&doc, &without, &Target::New("Q".into())).unwrap();
        apply_raw(&mut doc, r.changes);
        let q = cm::assemblies(&doc, AssemblyKind::Project)
            .into_iter()
            .find(|a| cm::name(a) == "Q")
            .unwrap()
            .id;
        assert!(
            doc.of_class(cc::INSTANCE_CLASS)
                .any(|o| o.text(cc::OF_KEY) == "L.Sensor"
                    && crate::config_maintenance::within(&doc, o.id, q)),
            "updated on import"
        );
    }

    #[test]
    fn update_existing_updates_an_existing_project() {
        // ECU-068 AC.
        let (mut doc, p) = model();
        let f = export(&doc, p, true, "").unwrap();
        let edited = ChangeFile::parse(&f.to_text().replace("Power;2.5", "Power;9")).unwrap();
        assert!(
            import(
                &doc,
                &edited,
                &Target::Same {
                    update_existing: false
                }
            )
            .is_err()
        );
        let r = import(
            &doc,
            &edited,
            &Target::Same {
                update_existing: true,
            },
        )
        .unwrap();
        apply_raw(&mut doc, r.changes);
        assert_eq!(value(&doc, "P", "Hall.L1.M1", "Power"), Datum::Real(9.0));
        // A component dropped from the file goes; the motor its line installs stays.
        let hall = container_at(&doc, p, "Hall").unwrap();
        let root = cm::mechatronic_root_of(&doc, hall).unwrap();
        let (l2, cs) = cc::instantiate(&doc, root, "L.Line", "L2", None).unwrap();
        apply_raw(&mut doc, cs);
        let with_l2 = export(&doc, p, true, "").unwrap();
        let mut gone = with_l2.clone();
        gone.rows.retain(|r| match r {
            Row::Component { path, .. } | Row::Value { path, .. } => !path.starts_with("Hall.L2"),
            _ => true,
        });
        let r = import(
            &doc,
            &gone,
            &Target::Same {
                update_existing: true,
            },
        )
        .unwrap();
        apply_raw(&mut doc, r.changes);
        assert!(doc.get(l2).is_none());
        assert!(component_at(&doc, p, "Hall.L1.M1").is_some());
    }

    #[test]
    fn a_plugin_renaming_a_class_lets_an_old_file_import() {
        // ECM-033 AC: class C renamed to B after the export.
        let (mut doc, p) = model();
        let old = export(&doc, p, true, "Line V1.0").unwrap();
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        let cs = cc::rename(&doc, motor, "Drive").unwrap();
        apply_raw(&mut doc, cs);
        // Without the plug-in the file names a class that is gone.
        assert!(import(&doc, &old, &Target::New("Old".into())).is_err());
        let plugin: UpdatePlugin = serde_json::from_str(
            r#"{"target": "V1.1", "name": "Motor is Drive",
                "operations": [{"op": "replace_class_path", "from": "L.Motor", "to": "L.Drive"}]}"#,
        )
        .unwrap();
        let skipped: UpdatePlugin = serde_json::from_str(
            r#"{"target": "V2.0", "operations": [{"op": "delete_parameters", "parameter": "Power"}]}"#,
        )
        .unwrap();
        let mut f = old.clone();
        let ran = update(&mut f, &[skipped, plugin], "m.sscm", "Line V1.1").unwrap();
        assert_eq!(ran, ["Motor is Drive"]);
        assert_eq!(f.version, "Line V1.1");
        let r = import(&doc, &f, &Target::New("Old".into())).unwrap();
        apply_raw(&mut doc, r.changes);
        assert_eq!(value(&doc, "Old", "Hall.L1.M1", "Power"), Datum::Real(2.5));
        // Empty paths are refused.
        let bad = Operation::ReplacePath {
            from: String::new(),
            to: "x".into(),
        };
        assert!(bad.apply(&mut f).is_err());
        assert_eq!(version_number("Line V1.10"), Some((1, 10)));
    }
}
