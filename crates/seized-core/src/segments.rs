//! Pre-planning segments (T7.24, ADR-0113; spec PRE-001…006): the segment tree of the
//! project, typed by segment definitions, with structure identifiers combined down the
//! tree, full designations and the product aspect counters of planning objects.

use crate::command::Change;
use crate::format::Choice;
use crate::identifier::{Block, Syntax};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::{Lang, MlText, Value};

/// Segments.
pub const CLASS: &str = "segment_pre_planning";
/// Segment definitions.
pub const DEFINITION_CLASS: &str = "segment_definition_pre_planning";

/// A segment's definition, by identifying name.
pub const DEFINITION_KEY: &str = "segment_definition_name_identifying";
pub const DESIGNATION_KEY: &str = "designation";
pub const DESCRIPTION_KEY: &str = "description_segment";
pub const TECHNICAL_KEY: &str = "technical_description";

/// A definition's identifying name, basic kind, insertion rules, properties and flag.
pub const NAME_KEY: &str = "segdef.name";
pub const BASIC_KEY: &str = "segdef.basic";
pub const INSERT_IN_KEY: &str = "segdef.insert_in";
pub const PROPERTIES_KEY: &str = "segdef.properties";
pub const DO_NOT_USE_KEY: &str = "segdef.do_not_use";
/// The catalogue's displayed name and preceding sign of a definition.
pub const DISPLAYED_NAME_KEY: &str = "segment_definition_displayed_name";
pub const SIGN_KEY: &str = "segment_definition_preceding_sign";
pub const SIGN_AT_START_KEY: &str = "segment_definition_preceding_sign_also_at_the_beginning";

/// The project as a place a definition may be inserted in (`segdef.insert_in`).
pub const PROJECT: &str = "<project>";

/// The vendor's prefix, reserved for the built-in definitions (PRE-006).
pub const VENDOR: &str = crate::user_properties::VENDOR;

crate::format::choice_enum!(
    /// The basic kind of a segment definition (PRE-005, PRE-006).
    Basic {
        StructureSegment = 0 => "Structure segment",
        PlanningObject = 1 => "Planning object",
        PctLoop = 2 => "PCT loop",
        PctLoopFunction = 3 => "PCT loop function",
        Container = 4 => "Container",
        PipingPlanningObject = 5 => "Piping planning object",
        CablePlanningObject = 6 => "Cable planning object",
        PipeClass = 7 => "Pipe class",
        Substance = 8 => "Substance",
    }
);

impl Basic {
    /// The built-in definition of this kind.
    pub fn builtin_name(self) -> String {
        let name = match self {
            Basic::StructureSegment => "StructureSegment",
            Basic::PlanningObject => "PlanningObject",
            Basic::PctLoop => "PctLoop",
            Basic::PctLoopFunction => "PctLoopFunction",
            Basic::Container => "Container",
            Basic::PipingPlanningObject => "PipingPlanningObject",
            Basic::CablePlanningObject => "CablePlanningObject",
            Basic::PipeClass => "PipeClass",
            Basic::Substance => "Substance",
        };
        format!("{VENDOR}.{name}")
    }

    /// Where the built-in definition of this kind may be inserted (PRE-005's data model).
    fn builtin_insert_in(self) -> Vec<String> {
        use Basic::*;
        let kinds: &[Basic] = match self {
            StructureSegment => &[StructureSegment],
            PlanningObject => &[StructureSegment, Container, PlanningObject],
            PctLoop | PipingPlanningObject | CablePlanningObject => &[StructureSegment, Container],
            PctLoopFunction => &[PctLoop],
            Container => &[StructureSegment, Container],
            PipeClass | Substance => &[],
        };
        let top = matches!(self, StructureSegment | Container | PipeClass | Substance);
        top.then(|| PROJECT.to_string())
            .into_iter()
            .chain(kinds.iter().map(|k| k.builtin_name()))
            .collect()
    }
}

/// A segment definition as edited (PRE-006).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Definition {
    pub name: String,
    pub basic: i64,
    #[serde(default)]
    pub displayed: String,
    #[serde(default)]
    pub insert_in: Vec<String>,
    #[serde(default = "default_sign")]
    pub sign: String,
    #[serde(default)]
    pub sign_at_start: bool,
    #[serde(default)]
    pub properties: Vec<String>,
    #[serde(default)]
    pub do_not_use: bool,
}

fn default_sign() -> String {
    " ".into()
}

impl Definition {
    pub fn basic(&self) -> Basic {
        Basic::from_code(self.basic)
    }

    /// The definition stored in `o`.
    pub fn of(o: &Object, lang: &Lang) -> Definition {
        let lines = |k: &str| {
            o.text(k)
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        };
        Definition {
            name: o.text(NAME_KEY).to_string(),
            basic: o.get(BASIC_KEY).and_then(Value::as_int).unwrap_or(0),
            displayed: match o.get(DISPLAYED_NAME_KEY) {
                Some(Value::MlText(m)) => m.get(lang, lang).unwrap_or("").to_string(),
                _ => String::new(),
            },
            insert_in: lines(INSERT_IN_KEY),
            sign: o
                .get(SIGN_KEY)
                .and_then(Value::as_text)
                .map_or_else(default_sign, str::to_string),
            sign_at_start: matches!(o.get(SIGN_AT_START_KEY), Some(Value::Bool(true))),
            properties: lines(PROPERTIES_KEY),
            do_not_use: matches!(o.get(DO_NOT_USE_KEY), Some(Value::Bool(true))),
        }
    }

    /// The values stored for it. A displayed name is stored only when given: the built-in
    /// definitions show their kind's name, which the program translates, so they add no
    /// texts to the project's translation.
    fn values(&self, lang: &Lang) -> Vec<(&'static str, Value)> {
        let mut out = vec![
            (NAME_KEY, Value::Text(self.name.clone())),
            (BASIC_KEY, Value::Int(self.basic)),
        ];
        if !self.displayed.trim().is_empty() {
            out.push((
                DISPLAYED_NAME_KEY,
                Value::MlText(MlText::single(lang.clone(), self.displayed.clone())),
            ));
        }
        out.extend([
            (INSERT_IN_KEY, Value::Text(self.insert_in.join("\n"))),
            (SIGN_KEY, Value::Text(self.sign.clone())),
            (SIGN_AT_START_KEY, Value::Bool(self.sign_at_start)),
            (PROPERTIES_KEY, Value::Text(self.properties.join("\n"))),
            (DO_NOT_USE_KEY, Value::Bool(self.do_not_use)),
        ]);
        out
    }

    /// The built-in definition of `basic` (PRE-005).
    pub fn builtin(basic: Basic) -> Definition {
        Definition {
            name: basic.builtin_name(),
            basic: basic.code(),
            displayed: String::new(),
            insert_in: basic.builtin_insert_in(),
            sign: default_sign(),
            sign_at_start: false,
            properties: Vec::new(),
            do_not_use: false,
        }
    }
}

/// Why `name` cannot name a new user definition (PRE-006), if it cannot.
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("A segment definition needs an identifying name");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '&'))
    {
        return Some("An identifying name uses letters, digits and . - _ & only");
    }
    let dot = name.find('.');
    if dot.is_none() || name.starts_with('.') || name.ends_with('.') {
        return Some("An identifying name contains a dot that is neither first nor last");
    }
    if name
        .to_ascii_lowercase()
        .starts_with(&VENDOR.to_ascii_lowercase())
    {
        return Some("Identifying names starting with the vendor's name are reserved");
    }
    None
}

/// The project's segment definitions, by identifying name.
pub fn definitions(doc: &Document) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.of_class(DEFINITION_CLASS).collect();
    v.sort_by(|a, b| a.text(NAME_KEY).cmp(b.text(NAME_KEY)));
    v
}

/// The definition named `name`.
pub fn definition<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(DEFINITION_CLASS)
        .find(|o| o.text(NAME_KEY) == name)
}

/// The change inserting definition `d` under `root`.
pub fn new_definition(root: ObjectId, d: &Definition, lang: &Lang) -> (ObjectId, Change) {
    let mut o = Object::new(DEFINITION_CLASS);
    o.parent = Some(root);
    for (k, v) in d.values(lang) {
        o.props.insert_raw(k, 0, v);
    }
    let id = o.id;
    (id, Change::Insert(o))
}

/// The changes storing `d` on definition object `id`, its name kept (PRE-006: immutable).
pub fn set_definition(doc: &Document, id: ObjectId, d: &Definition, lang: &Lang) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    d.values(lang)
        .into_iter()
        .filter(|(k, _)| *k != NAME_KEY && *k != BASIC_KEY)
        .filter(|(k, v)| o.get(k) != Some(v))
        .map(|(k, v)| Change::set(id, k, v))
        .collect()
}

/// The changes creating a user definition `d` under `root` (PRE-006): refused for a bad
/// or taken name.
pub fn create_definition(
    doc: &Document,
    root: ObjectId,
    d: &Definition,
    lang: &Lang,
) -> Result<(ObjectId, Change), String> {
    if let Some(p) = name_problem(&d.name) {
        return Err(p.into());
    }
    if definition(doc, &d.name).is_some() {
        return Err(format!("The segment definition {} exists already", d.name));
    }
    Ok(new_definition(root, d, lang))
}

/// The changes giving project `root` the built-in definitions it lacks (PRE-005).
pub fn ensure_builtin(doc: &Document, root: ObjectId) -> Vec<Change> {
    let lang = Lang::new("en");
    Basic::ALL
        .iter()
        .map(|b| Definition::builtin(*b))
        .filter(|d| definition(doc, &d.name).is_none())
        .map(|d| new_definition(root, &d, &lang).1)
        .collect()
}

/// Whether definition `name` is used by a segment (PRE-006: only unused ones are deleted).
pub fn is_used(doc: &Document, name: &str) -> bool {
    doc.of_class(CLASS).any(|s| s.text(DEFINITION_KEY) == name)
}

/// The changes deleting definition `id`, refused while used.
pub fn delete_definition(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such segment definition")?;
    let name = o.text(NAME_KEY);
    if is_used(doc, name) {
        return Err(format!(
            "The segment definition {name} is used: it cannot be deleted"
        ));
    }
    if name.starts_with(&format!("{VENDOR}.")) {
        return Err("A built-in segment definition cannot be deleted".into());
    }
    Ok(vec![Change::Remove(id)])
}

/// Export (PRE-006): the definitions `ids` as a JSON document, deprecated ones skipped.
pub fn export(doc: &Document, ids: &[ObjectId], lang: &Lang) -> String {
    let list: Vec<Definition> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|o| Definition::of(o, lang))
        .filter(|d| !d.do_not_use)
        .collect();
    serde_json::to_string_pretty(&list).expect("definitions serialize")
}

/// Import (PRE-006): the definitions of JSON `text` not yet in the project, under `root`.
/// A name a project would refuse comes flagged "do not use anymore".
pub fn import(
    doc: &Document,
    root: ObjectId,
    text: &str,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    let list: Vec<Definition> =
        serde_json::from_str(text).map_err(|e| format!("Not a segment definitions file: {e}"))?;
    Ok(list
        .into_iter()
        .filter(|d| definition(doc, &d.name).is_none())
        .map(|mut d| {
            if name_problem(&d.name).is_some() && !d.name.starts_with(&format!("{VENDOR}.")) {
                d.do_not_use = true;
            }
            new_definition(root, &d, lang).1
        })
        .collect())
}

/// The definition of segment `o`.
pub fn definition_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    definition(doc, o.text(DEFINITION_KEY))
}

/// The basic kind of segment `o`.
pub fn basic_of(doc: &Document, o: &Object) -> Option<Basic> {
    definition_of(doc, o)
        .map(|d| Basic::from_code(d.get(BASIC_KEY).and_then(Value::as_int).unwrap_or(0)))
}

/// The segment `o`'s superiors, from the top down, it included.
pub fn chain<'a>(doc: &'a Document, o: &'a Object) -> Vec<&'a Object> {
    let mut v = vec![o];
    let mut at = o;
    while let Some(p) = at
        .parent
        .and_then(|p| doc.get(p))
        .filter(|p| p.class == CLASS)
    {
        v.push(p);
        at = p;
    }
    v.reverse();
    v
}

/// Why a segment of definition `name` cannot go below `parent` (the project's root, or a
/// segment), if it cannot (PRE-002, PRE-005).
pub fn insert_problem(doc: &Document, parent: ObjectId, name: &str) -> Option<String> {
    let Some(def) = definition(doc, name) else {
        return Some(format!("There is no segment definition {name}"));
    };
    let lang = Lang::new("en");
    let d = Definition::of(def, &lang);
    if d.do_not_use {
        return Some(format!("{name} is not to be used anymore"));
    }
    let p = doc.get(parent)?;
    if is_link(p) {
        return Some("Nothing is inserted below a link".into());
    }
    let place = if p.class == CLASS {
        // PRE-002: never a structure segment below a planning object.
        if d.basic() == Basic::StructureSegment
            && chain(doc, p)
                .iter()
                .any(|s| basic_of(doc, s) == Some(Basic::PlanningObject))
        {
            return Some("A structure segment cannot be placed below a planning object".into());
        }
        p.text(DEFINITION_KEY).to_string()
    } else {
        PROJECT.to_string()
    };
    (!d.insert_in.contains(&place)).then(|| format!("{name} cannot be inserted here"))
}

/// The change creating a segment of definition `name` below `parent` designated
/// `designation`; refused by the definition's insertion rules (PRE-002, PRE-005).
pub fn new_segment(
    doc: &Document,
    parent: ObjectId,
    name: &str,
    designation: &str,
) -> Result<(ObjectId, Change), String> {
    if let Some(p) = insert_problem(doc, parent, name) {
        return Err(p);
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(DEFINITION_KEY, 0, Value::Text(name.into()));
    o.props
        .insert_raw(DESIGNATION_KEY, 0, Value::Text(designation.into()));
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// The single-component key of `block` (PRE-002, PRE-004).
pub fn component_key(block: Block) -> &'static str {
    match block {
        Block::FunctionalAssignment => "functional_assignment_single_component",
        Block::FunctionDesignation => "function_designation_single_component",
        Block::InstallationSite => "installation_site_single_component",
        Block::LocationDesignation => "location_designation_single_component",
        Block::DocumentType => "document_type_single_component",
        Block::UserDefined | Block::ObjectIdentifier => "user_defined_structure_single_component",
        Block::Device => "product_aspect_single_component",
    }
}

/// Segment `o`'s complete identifier for `block` (PRE-002, PRE-004): the components from
/// the top down joined by the block's separator; a component beginning with `>` discards
/// those above it.
pub fn complete(doc: &Document, o: &Object, block: Block, syntax: &Syntax) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for s in chain(doc, o) {
        let v = s.text(component_key(block)).trim();
        if let Some(own) = v.strip_prefix('>') {
            parts.clear();
            parts.push(own.trim());
        } else if !v.is_empty() {
            parts.push(v);
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join(syntax.separator(block))
}

/// Segment `o`'s full designation (PRE-002, PRE-003): its superiors' designations and its
/// own, each after its definition's preceding sign, the first one's left out unless its
/// definition shows it at the start.
pub fn full_designation(doc: &Document, o: &Object) -> String {
    joined(doc, &chain(doc, o))
}

/// Segments `chain`'s designations joined as a full designation is (PRE-002): each after
/// its definition's preceding sign, the first one's left out unless shown at the start.
pub fn joined(doc: &Document, chain: &[&Object]) -> String {
    let lang = Lang::new("en");
    let mut out = String::new();
    for (n, s) in chain.iter().enumerate() {
        let d = definition_of(doc, s).map(|d| Definition::of(d, &lang));
        let sign = d.as_ref().map_or(" ", |d| d.sign.as_str());
        if n > 0 || d.as_ref().is_some_and(|d| d.sign_at_start) {
            out.push_str(sign);
        }
        out.push_str(s.text(DESIGNATION_KEY));
    }
    out
}

/// "Determine new counter" (PRE-003): planning object `o`'s product aspect component with
/// the next number for its letters among its siblings; an existing number is kept.
pub fn new_counter(doc: &Document, o: &Object) -> String {
    let key = component_key(Block::Device);
    let own = o.text(key).trim();
    let letters: String = own
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string();
    if letters.len() < own.len() {
        return own.to_string();
    }
    let used = doc
        .children(o.parent.unwrap_or(o.id))
        .filter(|s| s.class == CLASS && s.id != o.id)
        .filter_map(|s| {
            let v = s.text(key).trim();
            v.strip_prefix(letters.as_str())
                .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
                .and_then(|n| n.parse::<u64>().ok())
        })
        .max()
        .unwrap_or(0);
    format!("{letters}{}", used + 1)
}

/// The project's top-level segments and, for a segment, its children, by designation.
pub fn children(doc: &Document, parent: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(parent).filter(|o| o.class == CLASS).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(a.text(DESIGNATION_KEY))
            .cmp(&crate::page::NaturalKey::new(b.text(DESIGNATION_KEY)))
    });
    v
}

/// Whether `o` is the project root (segments' top level).
pub fn is_root(o: &Object) -> bool {
    o.class == class::PROJECT
}

// The navigator's tree (T7.26; PRE-011, PRE-012, PRE-018).

/// Links (PRE-018): reference nodes below a segment, standing for another segment.
pub const LINK_CLASS: &str = "segment_link";
/// A link's target segment, by id.
pub const LINK_TARGET_KEY: &str = "segment_link.target";
/// Derived on segments (PRE-018): the complete designations of the segments linked below
/// it (indexed), whether it has any, and whether it is linked below others.
pub const LINKED_NAMES_KEY: &str = "linked_segments_name";
pub const HAS_LINKED_KEY: &str = "has_linked_segments";
pub const IS_LINKED_KEY: &str = "is_linked_to_superior_segments";

/// Whether `o` is a link.
pub fn is_link(o: &Object) -> bool {
    o.class == LINK_CLASS
}

/// The segment link `o` stands for.
pub fn link_target(o: &Object) -> Option<ObjectId> {
    o.text(LINK_TARGET_KEY).parse().ok().map(ObjectId)
}

/// The changes inserting a link to `target` below segment `parent` (PRE-018): never below
/// a link, never to itself or a superior of `parent`.
pub fn new_link(
    doc: &Document,
    parent: ObjectId,
    target: ObjectId,
) -> Result<(ObjectId, Change), String> {
    let p = doc.get(parent).ok_or("No such segment")?;
    if p.class != CLASS {
        return Err("Links are inserted below segments".into());
    }
    let t = doc
        .get(target)
        .filter(|t| t.class == CLASS)
        .ok_or("Link to a segment")?;
    if chain(doc, p).iter().any(|s| s.id == t.id) {
        return Err("A segment is not linked below itself or its subordinates".into());
    }
    let mut o = Object::new(LINK_CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(LINK_TARGET_KEY, 0, Value::Text(target.to_string()));
    let id = o.id;
    Ok((id, Change::Insert(o)))
}

/// The links pointing at segment `id`.
pub fn links_to(doc: &Document, id: ObjectId) -> Vec<&Object> {
    doc.of_class(LINK_CLASS)
        .filter(|l| link_target(l) == Some(id))
        .collect()
}

/// The segments linked below segment `o` (PRE-018).
pub fn linked_below<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    doc.children(o.id)
        .filter(|l| is_link(l))
        .filter_map(|l| link_target(l).and_then(|t| doc.get(t)))
        .collect()
}

/// The changes deleting `ids` (PRE-012, PRE-018): segments with their whole sub-branch,
/// links alone; every link to a deleted segment goes too, the targets of deleted links stay.
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    let mut gone: Vec<ObjectId> = Vec::new();
    let mut todo: Vec<ObjectId> = ids.to_vec();
    while let Some(id) = todo.pop() {
        if gone.contains(&id) || doc.get(id).is_none() {
            continue;
        }
        gone.push(id);
        todo.extend(
            doc.children(id)
                .filter(|o| o.class == CLASS || is_link(o))
                .map(|o| o.id),
        );
    }
    let links: Vec<ObjectId> = gone
        .iter()
        .filter(|id| doc.get(**id).is_some_and(|o| o.class == CLASS))
        .flat_map(|id| links_to(doc, *id).into_iter().map(|l| l.id))
        .filter(|l| !gone.contains(l))
        .collect();
    gone.extend(links);
    // Children before parents.
    gone.reverse();
    gone.into_iter().map(Change::Remove).collect()
}

/// `text` with its trailing number one higher, its width kept (`M1` → `M2`, `A09` →
/// `A10`); unchanged without one.
pub fn incremented(text: &str) -> String {
    let digits = text
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .count();
    if digits == 0 {
        return text.to_string();
    }
    let (head, tail) = text.split_at(text.len() - digits);
    let n: u128 = tail.parse().unwrap_or(0) + 1;
    format!("{head}{n:0digits$}")
}

/// The changes duplicating segment `id` with its sub-structure below the same superior
/// (PRE-012): designations and identifier components incremented; links copied with their
/// targets. Returns the copy's id.
pub fn duplicate(doc: &Document, id: ObjectId) -> Result<(ObjectId, Vec<Change>), String> {
    let o = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("Duplicate a segment")?;
    let mut changes = Vec::new();
    let root = copy_into(doc, o, o.parent, &mut changes);
    Ok((root, changes))
}

fn copy_into(
    doc: &Document,
    o: &Object,
    parent: Option<ObjectId>,
    out: &mut Vec<Change>,
) -> ObjectId {
    let mut c = Object::new(&o.class);
    c.parent = parent;
    for (k, slot, v) in o.props.iter() {
        let v = match v {
            Value::Text(t)
                if o.class == CLASS
                    && (k == DESIGNATION_KEY || k.ends_with("_single_component")) =>
            {
                Value::Text(incremented(t))
            }
            v => v.clone(),
        };
        c.props.insert_raw(k, slot, v);
    }
    let id = c.id;
    out.push(Change::Insert(c));
    for child in doc
        .children(o.id)
        .filter(|x| x.class == CLASS || is_link(x))
    {
        copy_into(doc, child, Some(id), out);
    }
    id
}

/// The tree's rows below `parent` (PRE-011): segments and links with their depth, in
/// order; a segment that does not `pass` hides with its descendants.
pub fn tree_rows(
    doc: &Document,
    parent: ObjectId,
    pass: &dyn Fn(&Object) -> bool,
) -> Vec<(ObjectId, usize)> {
    let mut out = Vec::new();
    fn walk(
        doc: &Document,
        parent: ObjectId,
        depth: usize,
        pass: &dyn Fn(&Object) -> bool,
        out: &mut Vec<(ObjectId, usize)>,
    ) {
        for o in children(doc, parent) {
            if !pass(o) {
                continue;
            }
            out.push((o.id, depth));
            walk(doc, o.id, depth + 1, pass, out);
        }
        let mut links: Vec<&Object> = doc.children(parent).filter(|l| is_link(l)).collect();
        links.sort_by_key(|l| l.id);
        for l in links {
            out.push((l.id, depth));
        }
    }
    walk(doc, parent, 0, pass, &mut out);
    out
}

/// The list's rows (PRE-011): every segment that passes, whatever its superiors do.
pub fn list_rows(doc: &Document, pass: &dyn Fn(&Object) -> bool) -> Vec<ObjectId> {
    let mut v: Vec<&Object> = doc.of_class(CLASS).filter(|o| pass(o)).collect();
    v.sort_by(|a, b| {
        crate::page::NaturalKey::new(&full_designation(doc, a))
            .cmp(&crate::page::NaturalKey::new(&full_designation(doc, b)))
    });
    v.into_iter().map(|o| o.id).collect()
}

/// The derived properties of segment `o`: its links (PRE-018), I/O counts and totals
/// (PRE-034, PRE-036); `None` for other keys.
pub fn derived(doc: &Document, o: &Object, key: &str, slot: u16) -> Option<Option<Value>> {
    match key {
        LINKED_NAMES_KEY => {
            let names: Vec<String> = linked_below(doc, o)
                .iter()
                .map(|t| full_designation(doc, t))
                .collect();
            Some(
                names
                    .get(usize::from(slot.max(1)) - 1)
                    .map(|n| Value::Text(n.clone())),
            )
        }
        HAS_LINKED_KEY => Some(Some(Value::Bool(!linked_below(doc, o).is_empty()))),
        IS_LINKED_KEY => Some(Some(Value::Bool(!links_to(doc, o.id).is_empty()))),
        // PRE-034, PRE-036: I/O counts and totals.
        _ => crate::planning::derived_total(doc, o, key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn project() -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = ensure_builtin(&s.doc, id);
        s.commit_system("defs", ch).unwrap();
        (s, id)
    }

    fn segment(s: &mut Session, parent: ObjectId, kind: Basic, designation: &str) -> ObjectId {
        let (id, ch) = new_segment(&s.doc, parent, &kind.builtin_name(), designation).unwrap();
        s.commit("seg", vec![ch]).unwrap();
        id
    }

    #[test]
    fn a_project_has_the_nine_definitions() {
        // PRE-005 acceptance.
        let (s, root) = project();
        assert_eq!(definitions(&s.doc).len(), 9);
        assert!(ensure_builtin(&s.doc, root).is_empty(), "once");
        let names: Vec<String> = Basic::ALL.iter().map(|b| b.builtin_name()).collect();
        assert!(names.contains(&"SeizedSoftware.StructureSegment".to_string()));
        assert!(names.contains(&"SeizedSoftware.PctLoopFunction".to_string()));
    }

    #[test]
    fn structure_identifiers_combine_down_the_tree() {
        // PRE-002 acceptance: "A1" below "B" shows the combination; a structure segment
        // below a planning object is refused. PRE-004 acceptance: ">X" stands alone.
        let (mut s, root) = project();
        let syntax = Syntax::default();
        let b = segment(&mut s, root, Basic::StructureSegment, "Plant");
        let a1 = segment(&mut s, b, Basic::StructureSegment, "Area");
        let fd = component_key(Block::FunctionDesignation);
        s.commit(
            "ids",
            vec![
                Change::set(b, fd, Value::Text("B".into())),
                Change::set(a1, fd, Value::Text("A1".into())),
            ],
        )
        .unwrap();
        let o = s.doc.get(a1).unwrap();
        assert_eq!(
            complete(&s.doc, o, Block::FunctionDesignation, &syntax),
            "B.A1"
        );
        assert_eq!(full_designation(&s.doc, o), "Plant Area");
        let m1 = segment(&mut s, a1, Basic::PlanningObject, "Pump");
        let e = new_segment(&s.doc, m1, &Basic::StructureSegment.builtin_name(), "X").unwrap_err();
        assert!(e.contains("below a planning object"), "{e}");
        assert!(new_segment(&s.doc, root, &Basic::PlanningObject.builtin_name(), "P").is_err());
        let loc = component_key(Block::LocationDesignation);
        s.commit(
            "loc",
            vec![
                Change::set(b, loc, Value::Text("H1".into())),
                Change::set(m1, loc, Value::Text(">X".into())),
            ],
        )
        .unwrap();
        let o = s.doc.get(m1).unwrap();
        assert_eq!(
            complete(&s.doc, o, Block::LocationDesignation, &syntax),
            "X"
        );
        assert_eq!(
            complete(&s.doc, o, Block::FunctionDesignation, &syntax),
            "B.A1"
        );
    }

    #[test]
    fn counters_count_per_level() {
        // PRE-003 acceptance: a second object with the same identifier on the same level
        // gets the next counter; an existing one is kept.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let key = component_key(Block::Device);
        let mut ids = Vec::new();
        for n in 0..2 {
            let id = segment(&mut s, b, Basic::PlanningObject, &format!("Pump {n}"));
            s.commit("m", vec![Change::set(id, key, Value::Text("M".into()))])
                .unwrap();
            let c = new_counter(&s.doc, s.doc.get(id).unwrap());
            s.commit("c", vec![Change::set(id, key, Value::Text(c))])
                .unwrap();
            ids.push(id);
        }
        assert_eq!(s.doc.get(ids[0]).unwrap().text(key), "M1");
        assert_eq!(s.doc.get(ids[1]).unwrap().text(key), "M2");
        assert_eq!(
            new_counter(&s.doc, s.doc.get(ids[1]).unwrap()),
            "M2",
            "kept"
        );
    }

    #[test]
    fn user_definitions_have_dotted_names() {
        // PRE-006 acceptance: "ACME.Pump.Type1" is accepted; names without a dot, with a
        // dot at either end or with the vendor's prefix are rejected; export and import.
        let (mut s, root) = project();
        let lang = Lang::new("en");
        let mut d = Definition::builtin(Basic::PlanningObject);
        d.name = "ACME.Pump.Type1".into();
        let (id, ch) = create_definition(&s.doc, root, &d, &lang).unwrap();
        s.commit("def", vec![ch]).unwrap();
        for bad in [
            "Pump",
            ".Pump",
            "Pump.",
            "SeizedSoftware.Pump",
            "AC ME.Pump",
        ] {
            d.name = bad.into();
            assert!(create_definition(&s.doc, root, &d, &lang).is_err(), "{bad}");
        }
        d.name = "ACME.Pump.Type1".into();
        assert!(create_definition(&s.doc, root, &d, &lang).is_err(), "taken");
        // Used, it is not deleted.
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let (seg, ch) = new_segment(&s.doc, b, "ACME.Pump.Type1", "P1").unwrap();
        s.commit("seg", vec![ch]).unwrap();
        assert!(delete_definition(&s.doc, id).is_err());
        s.commit("rm", vec![Change::Remove(seg)]).unwrap();
        let text = export(&s.doc, &[id], &lang);
        s.commit("del", delete_definition(&s.doc, id).unwrap())
            .unwrap();
        let ch = import(&s.doc, root, &text, &lang).unwrap();
        assert_eq!(ch.len(), 1);
        s.commit("imp", ch).unwrap();
        assert!(definition(&s.doc, "ACME.Pump.Type1").is_some());
    }

    #[test]
    fn links_are_references() {
        // PRE-018 acceptance: deleting a link keeps the target; deleting the target removes
        // its links; nothing goes below a link.
        let (mut s, root) = project();
        let a = segment(&mut s, root, Basic::StructureSegment, "A");
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let (l1, ch) = new_link(&s.doc, a, b).unwrap();
        s.commit("l1", vec![ch]).unwrap();
        assert!(new_link(&s.doc, a, a).is_err(), "to itself");
        assert!(new_link(&s.doc, l1, b).is_err(), "below a link");
        let o = s.doc.get(a).unwrap();
        assert_eq!(
            derived(&s.doc, o, LINKED_NAMES_KEY, 1),
            Some(Some(Value::Text("B".into())))
        );
        assert_eq!(
            derived(&s.doc, s.doc.get(b).unwrap(), IS_LINKED_KEY, 0),
            Some(Some(Value::Bool(true)))
        );
        s.commit("del link", delete(&s.doc, &[l1])).unwrap();
        assert!(s.doc.get(b).is_some(), "the target stays");
        let (l2, ch) = new_link(&s.doc, a, b).unwrap();
        s.commit("l2", vec![ch]).unwrap();
        s.commit("del target", delete(&s.doc, &[b])).unwrap();
        assert!(s.doc.get(l2).is_none(), "its links go");
        assert!(s.doc.get(a).is_some());
    }

    #[test]
    fn duplicating_increments_and_filters_differ_in_tree_and_list() {
        // PRE-012 acceptance: duplicating a structure with "M1" gives "M2" with incremented
        // identifiers. PRE-011 acceptance: a filter hiding a segment hides its descendants
        // in the tree, not in the list.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B1");
        let m = segment(&mut s, b, Basic::PlanningObject, "M1");
        let key = component_key(Block::Device);
        s.commit("id", vec![Change::set(m, key, Value::Text("M1".into()))])
            .unwrap();
        let (copy, ch) = duplicate(&s.doc, b).unwrap();
        s.commit("dup", ch).unwrap();
        let c = s.doc.get(copy).unwrap();
        assert_eq!(c.text(DESIGNATION_KEY), "B2");
        let inner = children(&s.doc, copy);
        assert_eq!(inner.len(), 1);
        assert_eq!(inner[0].text(DESIGNATION_KEY), "M2");
        assert_eq!(inner[0].text(key), "M2");
        assert_eq!(incremented("A09"), "A10");
        assert_eq!(incremented("Pump"), "Pump");
        // Hide B1.
        let pass = |o: &Object| o.text(DESIGNATION_KEY) != "B1";
        let tree: Vec<ObjectId> = tree_rows(&s.doc, root, &pass)
            .into_iter()
            .map(|r| r.0)
            .collect();
        assert!(
            !tree.contains(&b) && !tree.contains(&m),
            "hidden with its descendants"
        );
        assert!(tree.contains(&copy));
        let list = list_rows(&s.doc, &pass);
        assert!(
            list.contains(&m) && !list.contains(&b),
            "the list keeps descendants"
        );
    }
}
