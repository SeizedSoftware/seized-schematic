//! Function definitions a user adds to the delivered ones (FDEF-002, ADR-0254): company
//! categories, groups and definitions beside the shipped entries, which they never change.
//!
//! An own definition is one text (JSON). Its key ends in the definition's identity and a
//! digest of that text, so a key means the same definition in every project and on every
//! computer, and [`crate::function_definitions::Library::get`] finds it like a delivered one
//! once the text was registered. The text travels with what uses the key: a project and a
//! parts database hold it as an object, a macro, symbol or parts file has it inside.

use crate::command::Change;
use crate::function_definitions::{
    Definition, Library, Node, Points, RECOMMENDATIONS, ReportRole, library, snake,
};
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::PointLogic;
use crate::value::Value;
use crate::{function, function_template, project_symbols};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::RwLock;

/// A document's copy of an own definition.
pub const CLASS: &str = "function_definition";
/// The copy: the definition's text.
pub const DATA_KEY: &str = "function_definition.data";

/// What separates an own definition's name from its identity in the key. A delivered key
/// has letters, digits and underscores only.
const MARK: char = '~';
/// Longest text taken: definitions come with files from elsewhere and are kept for as long
/// as the program runs.
const MAX_TEXT: usize = 256 * 1024;
const MAX_POINTS: usize = 999;
const MAX_NAME: usize = 200;

/// An own definition as it is edited and stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnDefinition {
    /// Stays the same when the definition is edited.
    pub id: String,
    /// Names of discipline, area, category, group and the definition. Discipline and area
    /// are delivered ones.
    pub path: [String; 5],
    #[serde(default)]
    pub general: bool,
    #[serde(default)]
    pub deprecated: bool,
    /// Any number of points; `logic` is then that of the common point and of the last one.
    #[serde(default)]
    pub variable: bool,
    pub logic: Vec<PointLogic>,
    pub report: ReportRole,
    #[serde(default)]
    pub main: bool,
    #[serde(default)]
    pub safety: bool,
    #[serde(default)]
    pub signal_isolation: bool,
    #[serde(default)]
    pub net_connecting: bool,
    #[serde(default)]
    pub contact_image: bool,
    #[serde(default)]
    pub designations: Vec<Vec<String>>,
    #[serde(default)]
    pub descriptions: Vec<Vec<String>>,
}

impl OwnDefinition {
    /// `d` as the start of a new definition: a copy with an identity of its own.
    pub fn copy_of(d: &Definition) -> OwnDefinition {
        let (variable, logic) = match &d.points {
            Points::Fixed(p) => (false, p.clone()),
            Points::Variable { common, last } => (true, vec![common.clone(), last.clone()]),
        };
        OwnDefinition {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            path: d.path.clone(),
            general: d.general,
            deprecated: d.deprecated,
            variable,
            logic,
            report: d.report,
            main: d.main,
            safety: d.safety,
            signal_isolation: d.signal_isolation,
            net_connecting: d.net_connecting,
            contact_image: d.contact_image,
            designations: d.designations.clone(),
            descriptions: d.descriptions.clone(),
        }
    }

    /// The own definition with key `key`, to edit it.
    pub fn of(key: &str) -> Option<OwnDefinition> {
        serde_json::from_str(text(key)?).ok()
    }

    /// The text to register and to store; refused when the definition is not valid.
    pub fn to_text(&self) -> Result<String, String> {
        let mut d = self.clone();
        for n in &mut d.path {
            *n = n.trim().to_string();
        }
        let text = serde_json::to_string(&d).map_err(|e| e.to_string())?;
        d.definition(&text)?;
        Ok(text)
    }

    /// Changes the number of points; new ones take the logic of the last.
    pub fn set_point_count(&mut self, n: usize) {
        let last = self.logic.last().cloned().unwrap_or_default();
        self.logic.resize(n, last);
        if !self.variable {
            for set in self.designations.iter_mut().chain(&mut self.descriptions) {
                set.resize(n, String::new());
            }
        }
    }

    fn definition(&self, text: &str) -> Result<Definition, String> {
        let [discipline, area, category, group, name] = &self.path;
        let d = library()
            .disciplines
            .iter()
            .find(|d| d.name == *discipline)
            .ok_or_else(|| format!("Unknown discipline {discipline}"))?;
        let a = d
            .children
            .iter()
            .find(|a| a.name == *area)
            .ok_or_else(|| format!("Unknown area {area}"))?;
        let hex = |c: char| c.is_ascii_hexdigit() && !c.is_ascii_uppercase();
        if self.id.len() != 12 || !self.id.chars().all(hex) {
            return Err("The function definition has no valid identity".into());
        }
        for (what, n) in [("category", category), ("group", group), ("name", name)] {
            if snake(n).is_empty() {
                return Err(format!("The function definition needs a {what}"));
            }
            if n.chars().count() > MAX_NAME {
                return Err(format!("The {what} is longer than {MAX_NAME} characters"));
            }
        }
        // A category or group that is there already is joined, under its own spelling.
        let (category_key, category, category_node) = place(&a.children, category);
        let groups = category_node.map_or(&[][..], |c| &c.children[..]);
        let (group_key, group, _) = place(groups, group);
        let points = match (self.variable, &self.logic[..]) {
            (true, [common, last]) => Points::Variable {
                common: common.clone(),
                last: last.clone(),
            },
            (true, _) => return Err("A variable count needs two rows of logic".into()),
            (false, l) if l.len() > MAX_POINTS => {
                return Err(format!("At most {MAX_POINTS} connection points"));
            }
            (false, l) => Points::Fixed(l.to_vec()),
        };
        for sets in [&self.designations, &self.descriptions] {
            if sets.len() > RECOMMENDATIONS {
                return Err(format!("At most {RECOMMENDATIONS} recommendation sets"));
            }
            if !self.variable && sets.iter().any(|s| s.len() != self.logic.len()) {
                return Err("A recommendation set needs one entry per connection point".into());
            }
        }
        let digest: String = Sha256::digest(text.as_bytes())
            .iter()
            .take(16)
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(Definition {
            key: format!(
                "{}/{}/{category_key}/{group_key}/{}{MARK}{}.{digest}",
                d.key,
                a.key,
                snake(name),
                self.id
            ),
            path: [
                discipline.clone(),
                area.clone(),
                category,
                group,
                name.clone(),
            ],
            general: self.general,
            deprecated: self.deprecated,
            points,
            report: self.report,
            main: self.main,
            safety: self.safety,
            signal_isolation: self.signal_isolation,
            net_connecting: self.net_connecting,
            contact_image: self.contact_image || self.report == ReportRole::Coil,
            designations: self.designations.clone(),
            descriptions: self.descriptions.clone(),
        })
    }
}

/// Key and name of the node called `name` among `nodes`, and the node when it exists.
fn place<'a>(nodes: &'a [Node], name: &str) -> (String, String, Option<&'a Node>) {
    let key = snake(name);
    let found = nodes
        .iter()
        .find(|n| n.name == name)
        .or_else(|| nodes.iter().find(|n| n.key == key));
    match found {
        Some(n) => (n.key.clone(), n.name.clone(), Some(n)),
        None => (key, name.to_string(), None),
    }
}

struct Registered {
    definition: &'static Definition,
    text: &'static str,
}

/// Every own definition seen since the program started. An entry never changes and is never
/// removed: the key is a digest of the text.
static REGISTRY: RwLock<Option<HashMap<&'static str, Registered>>> = RwLock::new(None);

fn registered<T>(key: &str, f: impl FnOnce(&Registered) -> T) -> Option<T> {
    let r = REGISTRY.read().unwrap_or_else(|e| e.into_inner());
    r.as_ref()?.get(key).map(f)
}

/// Whether `key` is that of an own definition, known here or not.
pub fn is_own(key: &str) -> bool {
    key.contains(MARK)
}

pub(crate) fn get(key: &str) -> Option<&'static Definition> {
    is_own(key)
        .then(|| registered(key, |r| r.definition))
        .flatten()
}

/// The text of the own definition with key `key`.
pub fn text(key: &str) -> Option<&'static str> {
    is_own(key).then(|| registered(key, |r| r.text)).flatten()
}

/// Makes the definition in `text` known to the program.
pub fn register(text: &str) -> Result<&'static Definition, String> {
    if text.len() > MAX_TEXT {
        return Err("The function definition is too large".into());
    }
    let own: OwnDefinition = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let d = own.definition(text)?;
    if let Some(known) = get(&d.key) {
        return Ok(known);
    }
    let mut r = REGISTRY.write().unwrap_or_else(|e| e.into_inner());
    let map = r.get_or_insert_default();
    if let Some(known) = map.get(d.key.as_str()) {
        return Ok(known.definition);
    }
    let definition: &'static Definition = Box::leak(Box::new(d));
    let text: &'static str = Box::leak(text.to_string().into_boxed_str());
    map.insert(&definition.key, Registered { definition, text });
    Ok(definition)
}

/// The identity in an own definition's key; edits of the definition keep it.
fn identity(key: &str) -> Option<&str> {
    Some(key.split_once(MARK)?.1.split_once('.')?.0)
}

/// Whether two keys name the same definition: a part's template may hold an own definition
/// as it was before an edit.
pub fn same(a: &str, b: &str) -> bool {
    a == b || identity(a).is_some_and(|x| identity(b) == Some(x))
}

/// The key settings about a definition are stored under: an own one's without the version,
/// so that they outlast an edit.
pub fn settings_key(key: &str) -> &str {
    if !is_own(key) {
        return key;
    }
    key.rsplit_once('.').map_or(key, |(k, _)| k)
}

/// The object holding definition `key` in a document with root `root`.
fn object(key: &str, root: Option<ObjectId>) -> Option<Object> {
    let mut o = Object::new(CLASS);
    o.parent = root;
    o.props
        .insert_raw(DATA_KEY, 0, Value::Text(text(key)?.to_string()));
    Some(o)
}

/// The document root its definitions lie under.
fn root(doc: &Document) -> Option<ObjectId> {
    [crate::props::class::PROJECT, crate::parts::DATABASE_CLASS]
        .iter()
        .find_map(|c| doc.of_class(c).find(|o| o.parent.is_none()))
        .map(|o| o.id)
}

/// A document's copies with their definitions, by name; a copy that cannot be read is left
/// out.
fn copies(doc: &Document) -> Vec<(ObjectId, &'static Definition)> {
    let mut v: Vec<_> = doc
        .of_class(CLASS)
        .filter_map(|o| Some((o.id, register(o.text(DATA_KEY)).ok()?)))
        .collect();
    v.sort_by(|a, b| (&a.1.path, &a.1.key).cmp(&(&b.1.path, &b.1.key)));
    v
}

/// The own definitions of `doc`, by name.
pub fn in_document(doc: &Document) -> Vec<&'static Definition> {
    let mut v: Vec<_> = copies(doc).into_iter().map(|(_, d)| d).collect();
    v.dedup_by_key(|d| &d.key);
    v
}

/// Property and definition key of a function, connection or function template.
fn reference(o: &Object) -> Option<(&'static str, &str)> {
    [function::DEFINITION_KEY, function_template::DEFINITION_KEY]
        .into_iter()
        .map(|k| (k, o.text(k)))
        .find(|(_, v)| !v.is_empty())
}

/// What keeps `doc` complete after `applied` (part of the same step): a definition used for
/// the first time comes along. Where the document has the definition in another version,
/// with as many points, its own version is used instead, as with its symbols.
pub(crate) fn after_edit(doc: &Document, applied: &[Change]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut have: Option<Vec<&'static Definition>> = None;
    for c in applied {
        let id = match c {
            Change::Insert(o) => o.id,
            Change::SetProp {
                id, value: Some(_), ..
            } => *id,
            _ => continue,
        };
        let Some((prop, key)) = doc.get(id).and_then(reference) else {
            continue;
        };
        let Some(d) = get(key) else { continue };
        let have = have.get_or_insert_with(|| in_document(doc));
        if have.iter().any(|h| h.key == key) {
            continue;
        }
        let version = have
            .iter()
            .find(|h| same(&h.key, key) && h.point_count() == d.point_count());
        if let Some(h) = version {
            let set = Change::set(id, prop, Value::Text(h.key.clone()));
            if !out.contains(&set) {
                out.push(set);
            }
        } else if let Some(o) = object(key, root(doc)) {
            out.push(Change::Insert(o));
            have.push(d);
        }
    }
    out
}

/// The copies a file with `elements` needs beside them (a macro).
pub fn companions(doc: &Document, elements: &[Object], root: Option<ObjectId>) -> Vec<Change> {
    let mut have: Vec<String> = in_document(doc).iter().map(|d| d.key.clone()).collect();
    let mut out = Vec::new();
    for (_, key) in elements.iter().filter_map(reference) {
        if !have.iter().any(|k| k == key)
            && let Some(o) = object(key, root)
        {
            have.push(key.to_string());
            out.push(Change::Insert(o));
        }
    }
    out
}

/// The objects of `doc` that use definition `key`: functions, connections, templates and
/// symbols.
pub fn users(doc: &Document, key: &str) -> Vec<ObjectId> {
    let symbols = doc
        .of_class(project_symbols::SYMBOL_CLASS)
        .filter(|o| {
            o.text(project_symbols::DATA_KEY).contains(key)
                && project_symbols::parsed(o).is_some_and(|s| s.function.as_deref() == Some(key))
        })
        .map(|o| o.id);
    doc.iter()
        .filter(|o| reference(o).is_some_and(|(_, k)| k == key))
        .map(|o| o.id)
        .chain(symbols)
        .collect()
}

/// Adds the definition with key `key` to `doc`; nothing when it is there.
pub fn add(doc: &Document, key: &str) -> Vec<Change> {
    if in_document(doc).iter().any(|d| d.key == key) {
        return Vec::new();
    }
    object(key, root(doc))
        .map(Change::Insert)
        .into_iter()
        .collect()
}

/// Puts definition `new` in the place of `old` in `doc`: its copy, and every use of it.
/// The number of points of a definition in use stays, because placed symbols show them.
pub fn replace(doc: &Document, old: &str, new: &str) -> Result<Vec<Change>, String> {
    if old == new {
        return Ok(Vec::new());
    }
    let (Some(was), Some(is)) = (get(old), get(new)) else {
        return Err("Unknown function definition".into());
    };
    let users = users(doc, old);
    if !users.is_empty() && was.point_count() != is.point_count() {
        return Err(
            "The definition is in use: its number of connection points cannot change".into(),
        );
    }
    let mut out = remove_copies(doc, old);
    out.extend(add(doc, new));
    for o in users.iter().filter_map(|id| doc.get(*id)) {
        if let Some((prop, _)) = reference(o) {
            out.push(Change::set(o.id, prop, Value::Text(new.into())));
        } else if let Some(s) = project_symbols::parsed(o) {
            let mut s = (*s).clone();
            s.function = Some(new.into());
            out.push(Change::set(
                o.id,
                project_symbols::DATA_KEY,
                Value::Text(s.to_toml()),
            ));
        }
    }
    Ok(out)
}

fn remove_copies(doc: &Document, key: &str) -> Vec<Change> {
    copies(doc)
        .into_iter()
        .filter(|(_, d)| d.key == key)
        .map(|(id, _)| Change::Remove(id))
        .collect()
}

/// Takes definition `key` out of `doc`; refused while something uses it.
pub fn remove(doc: &Document, key: &str) -> Result<Vec<Change>, String> {
    if !users(doc, key).is_empty() {
        return Err("The definition is in use in this project".into());
    }
    Ok(remove_copies(doc, key))
}

/// The delivered library with `own` definitions in their places in its tree.
pub fn extended(own: &[&'static Definition]) -> Library {
    let mut lib = library().clone();
    for d in own {
        lib.insert((*d).clone());
    }
    lib
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::device_tag::Completion;
    use crate::props::PropertyRegistry;

    fn delivered(name: &str) -> &'static Definition {
        library()
            .definitions
            .iter()
            .find(|d| d.name() == name)
            .unwrap()
    }

    fn own(name: &str) -> OwnDefinition {
        let mut d = OwnDefinition::copy_of(delivered("Power NO contact"));
        d.path[2] = "Company devices".into();
        d.path[3] = "Company contacts".into();
        d.path[4] = name.into();
        d
    }

    fn session() -> (Session, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let id = root.id;
        doc.insert(root);
        (Session::new(doc, PropertyRegistry::standard()), id)
    }

    fn place(s: &mut Session, root: ObjectId, key: &str) -> ObjectId {
        let (id, ch) = function::create(&s.doc, root, key, &[], &Completion::default()).unwrap();
        s.commit("Place", ch).unwrap();
        id
    }

    #[test]
    fn a_registered_definition_is_found_like_a_delivered_one() {
        let text = own("Door contact").to_text().unwrap();
        let d = register(&text).unwrap();
        assert_eq!(library().get(&d.key).unwrap().name(), "Door contact");
        assert!(is_own(&d.key));
        assert!(d.group_key().ends_with("company_devices/company_contacts"));
        assert_eq!(
            register(&text).unwrap().key,
            d.key,
            "the same text, one key"
        );
        assert!(library().definitions.iter().all(|x| !is_own(&x.key)));
    }

    #[test]
    fn own_entries_stand_beside_the_delivered_ones_and_change_none() {
        let a = register(&own("Beside").to_text().unwrap()).unwrap();
        // Joins a delivered group, whatever its spelling, and takes a delivered name.
        let coil = delivered("Coil, general");
        let mut c = OwnDefinition::copy_of(coil);
        c.path[3] = c.path[3].to_uppercase();
        let c = register(&c.to_text().unwrap()).unwrap();
        assert_eq!(c.group_key(), coil.group_key());
        assert_eq!(c.path, coil.path);
        assert_ne!(c.key, coil.key);
        let lib = extended(&[a, c]);
        assert_eq!(lib.definitions.len(), library().definitions.len() + 2);
        for d in &library().definitions {
            assert_eq!(lib.get(&d.key), Some(d));
        }
        let area = &lib.disciplines[1]
            .children
            .iter()
            .find(|x| x.name == a.path[1])
            .unwrap();
        let cat = area.children.last().unwrap();
        assert_eq!(cat.name, "Company devices");
        let leaf = cat.children[0].definitions[0];
        assert_eq!(lib.definitions[leaf].name(), "Beside");
    }

    #[test]
    fn invalid_definitions_are_refused() {
        type Edit = fn(&mut OwnDefinition);
        let edits: [Edit; 7] = [
            |d| d.path[4] = " / ".into(),
            |d| d.path[2].clear(),
            |d| d.path[1] = "No such area".into(),
            |d| d.variable = true,
            |d| d.designations = vec![vec!["1".into(); 9]],
            |d| d.id = "../x".into(),
            |d| d.logic = vec![PointLogic::default(); MAX_POINTS + 1],
        ];
        for (k, e) in edits.iter().enumerate() {
            let mut d = own("Invalid");
            d.logic.resize(2, PointLogic::default());
            e(&mut d);
            if k == 3 {
                d.logic.clear();
            }
            assert!(d.to_text().is_err(), "{k}");
        }
        assert!(register("{}").is_err());
    }

    #[test]
    fn a_project_keeps_the_definitions_it_uses() {
        let d = register(&own("Kept").to_text().unwrap()).unwrap();
        let (mut s, root) = session();
        let f = place(&mut s, root, &d.key);
        place(&mut s, root, &d.key);
        assert_eq!(in_document(&s.doc), [d]);
        assert_eq!(s.doc.of_class(CLASS).count(), 1);
        assert_eq!(s.doc.of_class(CLASS).next().unwrap().parent, Some(root));
        let fun = function::Function::of(s.doc.get(f).unwrap()).unwrap();
        assert_eq!(fun.definition(), Some(d));
        // One undo takes the function and the copy back.
        s.undo().unwrap();
        s.undo().unwrap();
        assert_eq!(s.doc.of_class(CLASS).count(), 0);
    }

    #[test]
    fn an_edit_reaches_every_use_and_older_versions_become_the_projects() {
        let mut o = own("Edited");
        let old = register(&o.to_text().unwrap()).unwrap();
        o.path[4] = "Edited again".into();
        o.safety = true;
        let new = register(&o.to_text().unwrap()).unwrap();
        assert!(same(&old.key, &new.key) && old.key != new.key);
        assert!(old.fits(new));
        let (mut s, root) = session();
        let f = place(&mut s, root, &old.key);
        let ch = replace(&s.doc, &old.key, &new.key).unwrap();
        s.commit("Edit", ch).unwrap();
        assert_eq!(in_document(&s.doc), [new]);
        assert_eq!(
            s.doc.get(f).unwrap().text(function::DEFINITION_KEY),
            new.key
        );
        // A part's template still names the old version.
        let g = place(&mut s, root, &old.key);
        assert_eq!(
            s.doc.get(g).unwrap().text(function::DEFINITION_KEY),
            new.key
        );
        assert_eq!(in_document(&s.doc), [new]);
        // Its points are on pages: their number stays while it is in use.
        o.set_point_count(5);
        let five = register(&o.to_text().unwrap()).unwrap();
        assert!(replace(&s.doc, &new.key, &five.key).is_err());
        assert!(remove(&s.doc, &new.key).is_err());
        s.commit("Delete", vec![Change::Remove(f), Change::Remove(g)])
            .unwrap();
        let ch = remove(&s.doc, &new.key).unwrap();
        s.commit("Delete definition", ch).unwrap();
        assert!(in_document(&s.doc).is_empty());
    }

    /// As a program that never saw definition `key`.
    fn forget(key: &str) {
        let mut r = REGISTRY.write().unwrap();
        r.as_mut().unwrap().remove(key);
    }

    /// Whether loading with `load` makes `key` known again.
    fn comes_with(key: &str, load: impl FnOnce()) {
        forget(key);
        assert!(library().get(key).is_none());
        load();
        assert!(library().get(key).is_some());
    }

    #[test]
    fn a_definition_travels_with_what_uses_it() {
        let key = |name: &str| &register(&own(name).to_text().unwrap()).unwrap().key;
        // A project.
        let k = key("In a project");
        let (mut s, root) = session();
        let f = place(&mut s, root, k);
        comes_with(k, || {
            let mut doc = Document::new();
            for o in s.doc.iter() {
                doc.insert(o.clone());
            }
        });
        // A symbol's file.
        let k = key("In a symbol");
        let mut symbol = crate::symbol_starter::library().symbols[&1].clone();
        symbol.function = Some(k.clone());
        let file = symbol.to_toml();
        comes_with(k, || {
            assert_eq!(crate::symbol::Symbol::from_toml(&file), Ok(symbol));
        });
        // A macro.
        let k = key("In a macro");
        let mut o = s.doc.get(f).unwrap().clone();
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(k.clone()));
        let stored = crate::macros::store_variant(
            &Document::new(),
            "M",
            crate::macros::Kind::Window,
            &crate::macros::Variant::new('A'),
            vec![o],
            &Default::default(),
            None,
        )
        .unwrap();
        comes_with(k, || {
            let mut doc = Document::new();
            for c in stored {
                if let Change::Insert(o) = c {
                    doc.insert(o);
                }
            }
        });
        // A parts file; the template is refused without its definition.
        let k = key("In a parts file");
        let (mut s, root) = parts_database();
        let (part, c) = crate::parts::new_part(&s.doc, root, "P1", "1").unwrap();
        s.commit("part", vec![c]).unwrap();
        let (_, c) = function_template::add(&s.doc, part, k).unwrap();
        s.commit("template", vec![c]).unwrap();
        assert_eq!(in_document(&s.doc).len(), 1);
        use crate::parts_exchange as px;
        let file = px::export(&s.doc, &[part], false, px::LengthUnit::Mm);
        comes_with(k, || {
            let (mut other, root) = parts_database();
            let add = px::Behaviour::AddNew;
            let reg = PropertyRegistry::standard();
            let r = px::import(&other.doc, &reg, root, &file, add, &Default::default()).unwrap();
            assert_eq!(r.warnings, Vec::<String>::new());
            other.commit("import", r.changes).unwrap();
            assert_eq!(in_document(&other.doc).len(), 1);
        });
    }

    fn parts_database() -> (Session, ObjectId) {
        let root = crate::parts::new_database("T");
        let id = root.id;
        let mut doc = Document::new();
        doc.insert(root);
        (Session::new(doc, PropertyRegistry::standard()), id)
    }

    #[test]
    fn letters_and_settings_outlast_an_edit() {
        let coil = delivered("Coil, general");
        let mut o = OwnDefinition::copy_of(coil);
        o.path[4] = "Company coil".into();
        let a = &register(&o.to_text().unwrap()).unwrap().key;
        o.safety = true;
        let b = &register(&o.to_text().unwrap()).unwrap().key;
        assert_eq!(settings_key(a), settings_key(b));
        assert_eq!(settings_key(&coil.key), coil.key);
        let mut online = crate::numbering::Online::default();
        online
            .identifiers
            .insert(coil.key.clone(), vec!["KM".into()]);
        assert_eq!(online.identifier(a, "?"), "KM", "its group's");
        online
            .identifiers
            .insert(settings_key(a).to_string(), vec!["KX".into()]);
        assert_eq!(online.identifier(b, "?"), "KX");
    }
}
