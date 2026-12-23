//! Pre-planning segments (T7.24, ADR-0113; spec PRE-001…006): the segment tree of the
//! project, typed by segment definitions, with structure identifiers combined down the
//! tree, full designations and the product aspect counters of planning objects.

use crate::command::Change;
use crate::format::Choice;
use crate::identifier::{Block, Syntax};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

pub use crate::segment_definition::*;

/// Segments.
pub const CLASS: &str = "segment_pre_planning";

/// A segment's definition, by identifying name.
pub const DEFINITION_KEY: &str = "segment_definition_name_identifying";
/// The window macro placed for a segment on pre-planning and P&I pages (PRE-029).
pub const GRAPHICAL_MACRO_KEY: &str = "macro_for_pre_planning_and_pandi_diagram";
pub const DESIGNATION_KEY: &str = "designation";
pub const DESCRIPTION_KEY: &str = "description_segment";
pub const TECHNICAL_KEY: &str = "technical_description";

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
    let deprecated = definition(doc, name)
        .is_some_and(|d| matches!(d.get(DO_NOT_USE_KEY), Some(Value::Bool(true))));
    if deprecated {
        return Some(format!("{name} is not to be used anymore"));
    }
    place_problem(doc, parent, name)
}

/// [`insert_problem`] for segments that exist already: copies and moved ones may have a
/// definition not to be used anymore (PRE-006).
pub fn place_problem(doc: &Document, parent: ObjectId, name: &str) -> Option<String> {
    let Some(def) = definition(doc, name) else {
        return Some(format!("There is no segment definition {name}"));
    };
    let d = Definition::of(def);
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
/// `designation`; refused by the definition's insertion rules (PRE-002, PRE-005). It has
/// the definition's default values and the identifiers that follow the designation
/// (PRE-006).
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
    if let Some(d) = definition(doc, name).map(Definition::of) {
        d.give_defaults(&mut o);
        crate::segment_tree::identifiers_from_designation(&d, &mut o);
    }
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
    let mut out = String::new();
    for (n, s) in chain.iter().enumerate() {
        let d = definition_of(doc, s);
        let at_start =
            d.is_some_and(|d| matches!(d.get(SIGN_AT_START_KEY), Some(Value::Bool(true))));
        if n > 0 || at_start {
            out.push_str(
                d.and_then(|d| d.get(SIGN_KEY).and_then(Value::as_text))
                    .unwrap_or(" "),
            );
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

/// The project's top-level segments and, for a segment, its children: structure segments
/// first, then by basic kind, each kind by designation (PRE-011).
pub fn children(doc: &Document, parent: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(parent).filter(|o| o.class == CLASS).collect();
    v.sort_by_cached_key(|o| {
        (
            basic_of(doc, o).map_or(i64::MAX, Choice::code),
            crate::page::NaturalKey::new(o.text(DESIGNATION_KEY)),
            o.id,
        )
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

/// `text` with its trailing number one higher, its width kept (`M1` → `M2`, `A09` →
/// `A10`); unchanged without one.
pub fn incremented(text: &str) -> String {
    Counting::default().next(text, true, &|_| false)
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
        let mut d = Definition::builtin(Basic::PlanningObject);
        d.name = "ACME.Pump.Type1".into();
        let (id, ch) = create_definition(&s.doc, root, &d).unwrap();
        s.commit("def", vec![ch]).unwrap();
        for bad in [
            "Pump",
            ".Pump",
            "Pump.",
            "SeizedSoftware.Pump",
            "AC ME.Pump",
        ] {
            d.name = bad.into();
            assert!(create_definition(&s.doc, root, &d).is_err(), "{bad}");
        }
        d.name = "ACME.Pump.Type1".into();
        assert!(create_definition(&s.doc, root, &d).is_err(), "taken");
        // Used, it is not deleted.
        let b = segment(&mut s, root, Basic::StructureSegment, "B");
        let (seg, ch) = new_segment(&s.doc, b, "ACME.Pump.Type1", "P1").unwrap();
        s.commit("seg", vec![ch]).unwrap();
        assert!(delete_definitions(&s.doc, &[id]).is_err());
        s.commit("rm", vec![Change::Remove(seg)]).unwrap();
        let list = vec![Definition::of(s.doc.get(id).unwrap())];
        s.commit("del", delete_definitions(&s.doc, &[id]).unwrap())
            .unwrap();
        let ch = import(&s.doc, root, list, true);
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
        s.commit("del link", crate::segment_tree::delete(&s.doc, &[l1]))
            .unwrap();
        assert!(s.doc.get(b).is_some(), "the target stays");
        let (l2, ch) = new_link(&s.doc, a, b).unwrap();
        s.commit("l2", vec![ch]).unwrap();
        s.commit("del target", crate::segment_tree::delete(&s.doc, &[b]))
            .unwrap();
        assert!(s.doc.get(l2).is_none(), "its links go");
        assert!(s.doc.get(a).is_some());
    }

    #[test]
    fn filters_differ_in_tree_and_list() {
        // PRE-011 acceptance: a filter hiding a segment hides its descendants in the tree,
        // not in the list.
        let (mut s, root) = project();
        let b = segment(&mut s, root, Basic::StructureSegment, "B1");
        let m = segment(&mut s, b, Basic::PlanningObject, "M1");
        let other = segment(&mut s, root, Basic::StructureSegment, "B2");
        assert_eq!(incremented("A09"), "A10");
        assert_eq!(incremented("Pump"), "Pump");
        // Hide B1.
        let pass = |o: &Object| o.text(DESIGNATION_KEY) != "B1";
        let tree: Vec<ObjectId> = tree_rows(&s.doc, root, &pass)
            .into_iter()
            .map(|r| r.0)
            .collect();
        assert_eq!(tree, [other], "hidden with its descendants");
        let list = list_rows(&s.doc, &pass);
        assert!(
            list.contains(&m) && !list.contains(&b),
            "the list keeps descendants"
        );
    }
}
