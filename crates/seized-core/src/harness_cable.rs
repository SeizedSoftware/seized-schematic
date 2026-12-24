//! Cables, wire terminals and crimp applicators (T10.18; spec HPRT-021, HPRT-034, HPRT-035):
//! the cable content tree (insulators, wires, shields, twisted bundles, strength members)
//! with its nesting rules and per-node properties, the outside diameter computed from it,
//! the cable's ratings; wire terminals with their cross-section and diameter ranges and
//! the insulation crimp rule; crimp applicators listed in order on a terminal.

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// A node of a cable's content tree (HPRT-021).
pub const NODE_CLASS: &str = "harness_cable_node";
pub const NODE_KIND_KEY: &str = "harness_cable_node.kind";
pub const NODE_NAME_KEY: &str = "harness_cable_node.name";
pub const NODE_COLOR_KEY: &str = "harness_cable_node.color";
pub const NODE_STRIPE_KEY: &str = "harness_cable_node.stripe_color";
pub const NODE_PRODUCT_COLOR_KEY: &str = "harness_cable_node.product_color";
pub const NODE_IMPRINT_KEY: &str = "harness_cable_node.imprint";
pub const NODE_MATERIAL_KEY: &str = "harness_cable_node.material";
/// mm².
pub const NODE_SECTION_KEY: &str = "harness_cable_node.cross_section";
/// The highest resistivity its conductor may have.
pub const NODE_RESISTIVITY_KEY: &str = "harness_cable_node.resistivity";
pub const NODE_MAX_CURRENT_KEY: &str = "harness_cable_node.max_current";
pub const NODE_MAX_VOLTAGE_KEY: &str = "harness_cable_node.max_voltage";
pub const NODE_STRANDS_KEY: &str = "harness_cable_node.strands";
/// As multiples of the outside diameter.
pub const NODE_BENDING_KEY: &str = "harness_cable_node.min_bending_radius_factor";
/// mm.
pub const NODE_DIAMETER_KEY: &str = "harness_cable_node.outside_diameter";
/// Insulation: on, the outside diameter is entered; off, computed (as for wires, HPRT-019).
pub const NODE_INSULATION_KEY: &str = "harness_cable_node.insulation";
/// An insulator's wall, mm.
pub const NODE_THICKNESS_KEY: &str = "harness_cable_node.thickness";
pub const NODE_CONDUCTIVE_KEY: &str = "harness_cable_node.conductive";
/// Twists per unit length.
pub const NODE_TWIST_KEY: &str = "harness_cable_node.twist_factor";
/// Its place among its siblings.
pub const NODE_ORDER_KEY: &str = "harness_cable_node.order";

/// Cable-level properties (HPRT-021).
pub const BENDING_FACTOR_KEY: &str = "part.harness_min_bending_radius_factor";
pub const MAX_VOLTAGE_KEY: &str = "part.harness_max_voltage";
pub const MAX_LINE_VOLTAGE_KEY: &str = "part.harness_max_line_voltage";
pub const FIXED_LENGTH_KEY: &str = "part.harness_fixed_length";
pub const ELECTRICAL_CLASS_KEY: &str = "part.harness_electrical_class";

/// Wire terminal properties (HPRT-034).
pub const SECTION_MIN_KEY: &str = "part.harness_cross_section_min";
pub const SECTION_MAX_KEY: &str = "part.harness_cross_section_max";
pub const INSULATION_CRIMP_KEY: &str = "part.harness_insulation_crimp_required";
pub const BASE_MATERIAL_KEY: &str = "part.harness_base_material";
pub const PULL_OFF_KEY: &str = "part.harness_pull_off_force";
pub const PROTECTION_KEY: &str = "part.harness_with_protection";
/// The ordered crimp applicators, part numbers one per line (HPRT-034: order = priority).
pub const APPLICATORS_KEY: &str = "part.harness_crimp_applicators";
/// Crimp applicator properties (HPRT-035).
pub const APPLICATOR_ID_KEY: &str = "part.harness_applicator_id";
pub const TOOL_OPTIONS_KEY: &str = "part.harness_tool_options";
pub const CRIMP_FORCE_KEY: &str = "part.harness_crimp_force";

/// The kinds of node (HPRT-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node {
    Insulator,
    Wire,
    Shield,
    Twisted,
    StrengthMember,
}

impl Node {
    pub const ALL: [Node; 5] = [
        Node::Insulator,
        Node::Wire,
        Node::Shield,
        Node::Twisted,
        Node::StrengthMember,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Node::Insulator => "insulator",
            Node::Wire => "wire",
            Node::Shield => "shield",
            Node::Twisted => "twisted",
            Node::StrengthMember => "strength_member",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Node::Insulator => "Insulator",
            Node::Wire => "Wire",
            Node::Shield => "Shield",
            Node::Twisted => "Twisted",
            Node::StrengthMember => "Strength member",
        }
    }

    pub fn of(k: &str) -> Option<Node> {
        Self::ALL.into_iter().find(|n| n.key() == k)
    }

    /// The properties a node of this kind has (HPRT-021).
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Node::Wire => &[
                NODE_NAME_KEY,
                NODE_COLOR_KEY,
                NODE_STRIPE_KEY,
                NODE_PRODUCT_COLOR_KEY,
                NODE_IMPRINT_KEY,
                NODE_MATERIAL_KEY,
                NODE_SECTION_KEY,
                NODE_STRANDS_KEY,
                NODE_RESISTIVITY_KEY,
                NODE_MAX_CURRENT_KEY,
                NODE_MAX_VOLTAGE_KEY,
                NODE_BENDING_KEY,
                NODE_INSULATION_KEY,
                NODE_DIAMETER_KEY,
            ],
            Node::Insulator => &[
                NODE_NAME_KEY,
                NODE_COLOR_KEY,
                NODE_PRODUCT_COLOR_KEY,
                NODE_IMPRINT_KEY,
                NODE_MATERIAL_KEY,
                NODE_THICKNESS_KEY,
            ],
            Node::Shield => &[
                NODE_NAME_KEY,
                NODE_COLOR_KEY,
                NODE_PRODUCT_COLOR_KEY,
                NODE_IMPRINT_KEY,
                NODE_MATERIAL_KEY,
                NODE_CONDUCTIVE_KEY,
                NODE_SECTION_KEY,
            ],
            Node::Twisted => &[NODE_NAME_KEY, NODE_TWIST_KEY],
            Node::StrengthMember => &[NODE_NAME_KEY],
        }
    }
}

pub fn node_kind(o: &Object) -> Option<Node> {
    Node::of(o.text(NODE_KIND_KEY))
}

/// Whether a `child` may sit in `parent` (none: at the cable's root) (HPRT-021): a wire only
/// in an insulator, a shield or a twisted node; a shield only below an insulator or another
/// shield; a twisted node in an insulator or a shield; nothing in a wire or strength member.
pub fn may_nest(parent: Option<Node>, child: Node) -> bool {
    use Node::*;
    match (parent, child) {
        (None, Insulator | StrengthMember) => true,
        (None, _) => false,
        (Some(Wire | StrengthMember), _) => false,
        (Some(Twisted), Wire) => true,
        (Some(Twisted), _) => false,
        (Some(Insulator | Shield), Insulator | Wire | Shield | Twisted | StrengthMember) => true,
    }
}

/// The nodes directly under `parent` (the cable or a node), in order.
pub fn children(doc: &Document, parent: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(parent)
        .filter(|o| o.class == NODE_CLASS)
        .collect();
    v.sort_by_key(|o| o.get(NODE_ORDER_KEY).and_then(Value::as_int).unwrap_or(0));
    v
}

/// Adds a node of `kind` under `parent` of cable `cable` (HPRT-021): refused against the
/// nesting rules, a cable only.
pub fn add_node(
    doc: &Document,
    cable: ObjectId,
    parent: ObjectId,
    kind: Node,
    name: &str,
) -> Result<(ObjectId, Change), String> {
    let c = doc.get(cable).ok_or("No such cable")?;
    if !matches!(
        hl::item_type(c),
        Some(ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable)
    ) {
        return Err(format!("{} is no cable", parts::Part(c).number()));
    }
    let under = if parent == cable {
        None
    } else {
        Some(doc.get(parent).and_then(node_kind).ok_or("No such node")?)
    };
    if !may_nest(under, kind) {
        return Err(refusal(under, kind));
    }
    let mut o = Object::new(NODE_CLASS);
    o.parent = Some(parent);
    o.props
        .insert_raw(NODE_KIND_KEY, 0, Value::Text(kind.key().into()));
    o.props
        .insert_raw(NODE_NAME_KEY, 0, Value::Text(name.trim().into()));
    o.props.insert_raw(
        NODE_ORDER_KEY,
        0,
        Value::Int(children(doc, parent).len() as i64),
    );
    if kind == Node::Wire {
        o.props
            .insert_raw(NODE_INSULATION_KEY, 0, Value::Bool(true));
    }
    Ok((o.id, Change::Insert(o)))
}

/// The changes moving node `id` by `delta` places among its siblings (HPRT-021); none at
/// the end of the list.
pub fn move_node(doc: &Document, id: ObjectId, delta: isize) -> Vec<Change> {
    let Some(parent) = doc.get(id).and_then(|o| o.parent) else {
        return Vec::new();
    };
    let mut order: Vec<ObjectId> = children(doc, parent).iter().map(|o| o.id).collect();
    let Some(at) = order.iter().position(|x| *x == id) else {
        return Vec::new();
    };
    let to = at.saturating_add_signed(delta).min(order.len() - 1);
    if to == at {
        return Vec::new();
    }
    let node = order.remove(at);
    order.insert(to, node);
    // Every place is written: nodes removed before left gaps and doubles in the numbers.
    order
        .into_iter()
        .enumerate()
        .map(|(k, x)| Change::set(x, NODE_ORDER_KEY, Value::Int(k as i64)))
        .collect()
}

/// The changes putting node `id` with its content at the end of `parent`, a node or the
/// cable itself (HPRT-021): refused against the nesting rules, or into its own content.
pub fn nest_node(doc: &Document, id: ObjectId, parent: ObjectId) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such node")?;
    let kind = node_kind(o).ok_or("No such node")?;
    let to = doc.get(parent).ok_or("No such node")?;
    let mut up = Some(parent);
    while let Some(x) = up {
        if x == id {
            return Err("A node cannot go into its own content".into());
        }
        up = doc.get(x).and_then(|o| o.parent);
    }
    if !may_nest(node_kind(to), kind) {
        return Err(refusal(node_kind(to), kind));
    }
    let last = children(doc, parent)
        .iter()
        .filter_map(|o| o.get(NODE_ORDER_KEY).and_then(Value::as_int))
        .max();
    Ok(vec![
        Change::SetParent {
            id,
            parent: Some(parent),
        },
        Change::set(id, NODE_ORDER_KEY, Value::Int(last.map_or(0, |n| n + 1))),
    ])
}

/// Why a `kind` node may not sit under `parent`.
fn refusal(parent: Option<Node>, kind: Node) -> String {
    let name = kind.label().to_lowercase();
    match parent {
        None => format!("A {name} cannot be at the cable's root"),
        Some(p) => format!("A {name} cannot be inside a {}", p.label().to_lowercase()),
    }
}

fn dec(o: &Object, k: &str) -> Option<f64> {
    o.get(k)
        .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
}

/// A node's outside diameter, mm (HPRT-021): a wire's entered or from its cross-section; a
/// twisted node, shield or insulator around its contents (the table method of ADR-0156) plus
/// an insulator's two walls; none for an empty one.
pub fn node_diameter(doc: &Document, o: &Object) -> Option<f64> {
    match node_kind(o)? {
        Node::Wire => {
            if o.get(NODE_INSULATION_KEY).and_then(Value::as_bool) == Some(false) {
                dec(o, NODE_SECTION_KEY).map(pn::bare_diameter)
            } else {
                dec(o, NODE_DIAMETER_KEY)
            }
        }
        Node::StrengthMember => dec(o, NODE_DIAMETER_KEY),
        kind => {
            let inner: Vec<f64> = children(doc, o.id)
                .iter()
                .filter_map(|c| node_diameter(doc, c))
                .collect();
            let d = crate::harness_routing::bundle_diameter(&inner)?;
            let wall = if kind == Node::Insulator {
                dec(o, NODE_THICKNESS_KEY).unwrap_or(0.0)
            } else {
                0.0
            };
            Some(d + 2.0 * wall)
        }
    }
}

/// Auto compute (HPRT-021): the cable's outside diameter from its content.
pub fn auto_diameter(doc: &Document, cable: ObjectId) -> Option<f64> {
    let d: Vec<f64> = children(doc, cable)
        .iter()
        .filter_map(|c| node_diameter(doc, c))
        .collect();
    crate::harness_routing::bundle_diameter(&d)
}

/// The change setting cable `cable`'s outside diameter to the computed one.
pub fn set_auto_diameter(doc: &Document, cable: ObjectId) -> Result<Change, String> {
    let d = auto_diameter(doc, cable).ok_or("The cable holds nothing with a diameter yet")?;
    Ok(Change::set(
        cable,
        pn::OUTSIDE_DIAMETER_KEY,
        Value::Quantity(crate::units::Quantity::in_base(
            crate::units::UnitGroup::Length,
            d,
        )),
    ))
}

/// The wires of a cable, in tree order.
pub fn wires(doc: &Document, cable: ObjectId) -> Vec<&Object> {
    let mut out = Vec::new();
    let mut stack: Vec<&Object> = children(doc, cable).into_iter().rev().collect();
    while let Some(n) = stack.pop() {
        if node_kind(n) == Some(Node::Wire) {
            out.push(n);
        }
        stack.extend(children(doc, n.id).into_iter().rev());
    }
    out
}

/// Whether a wire terminal's outside diameter range applies (HPRT-034): only with
/// insulation crimp required.
pub fn diameter_applies(terminal: &Object) -> bool {
    terminal.get(INSULATION_CRIMP_KEY).and_then(Value::as_bool) != Some(false)
}

/// Whether wire terminal `t` suits a wire of `section` mm² and `diameter` mm (HPRT-034):
/// the cross-section range always, the outside diameter range only with insulation crimp
/// required.
pub fn suits(t: &Object, section: f64, diameter: f64) -> bool {
    let within = |lo: &str, hi: &str, v: f64| match (dec(t, lo), dec(t, hi)) {
        (Some(a), Some(b)) => a - 1e-9 <= v && v <= b + 1e-9,
        _ => false,
    };
    within(SECTION_MIN_KEY, SECTION_MAX_KEY, section)
        && (!diameter_applies(t)
            || within(
                "part.outside_diameter_min",
                "part.outside_diameter_max",
                diameter,
            ))
}

/// The wire terminal's problems (HPRT-034): the mandatory ranges.
pub fn terminal_problems(t: &Object) -> Vec<String> {
    let mut out = Vec::new();
    if dec(t, SECTION_MIN_KEY).is_none() || dec(t, SECTION_MAX_KEY).is_none() {
        out.push("The cross-section range is mandatory".into());
    }
    if diameter_applies(t)
        && (dec(t, "part.outside_diameter_min").is_none()
            || dec(t, "part.outside_diameter_max").is_none())
    {
        out.push("The outside diameter range is mandatory with insulation crimp required".into());
    }
    out
}

/// The crimp applicators of terminal `t`, in priority order (HPRT-034), those in the library.
pub fn applicators<'a>(doc: &'a Document, t: &Object) -> Vec<&'a Object> {
    t.text(APPLICATORS_KEY)
        .lines()
        .map(str::trim)
        .filter_map(|n| {
            doc.of_class(parts::CLASS).find(|p| {
                parts::Part(p).number() == n && hl::item_type(p) == Some(ItemType::CrimpApplicator)
            })
        })
        .collect()
}

/// The change linking crimp applicator `number` to terminal `t` (HPRT-034): an applicator
/// only, at the end of the list.
pub fn add_applicator(doc: &Document, t: &Object, number: &str) -> Result<Change, String> {
    let a = doc
        .of_class(parts::CLASS)
        .find(|p| parts::Part(p).number() == number.trim())
        .ok_or_else(|| format!("The library has no part {number}"))?;
    if hl::item_type(a) != Some(ItemType::CrimpApplicator) {
        return Err(format!("{number} is no crimp applicator"));
    }
    let mut lines: Vec<String> = t
        .text(APPLICATORS_KEY)
        .lines()
        .map(String::from)
        .filter(|l| l.trim() != number.trim())
        .collect();
    lines.push(number.trim().to_string());
    Ok(Change::set(
        t.id,
        APPLICATORS_KEY,
        Value::Text(lines.join("\n")),
    ))
}

/// The change taking applicator `number` off terminal `t`'s list (HPRT-034).
pub fn remove_applicator(t: &Object, number: &str) -> Change {
    let left: Vec<&str> = t
        .text(APPLICATORS_KEY)
        .lines()
        .filter(|l| l.trim() != number.trim())
        .collect();
    Change::set(t.id, APPLICATORS_KEY, Value::Text(left.join("\n")))
}

/// The change moving applicator `number` of terminal `t` up (`-1`) or down (`1`) in priority.
pub fn move_applicator(t: &Object, number: &str, delta: isize) -> Option<Change> {
    let mut lines: Vec<String> = t.text(APPLICATORS_KEY).lines().map(String::from).collect();
    let k = lines.iter().position(|l| l.trim() == number.trim())?;
    let to = k as isize + delta;
    if to < 0 || to as usize >= lines.len() {
        return None;
    }
    lines.swap(k, to as usize);
    Some(Change::set(
        t.id,
        APPLICATORS_KEY,
        Value::Text(lines.join("\n")),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_part as hp;

    fn library() -> (Session, ObjectId) {
        crate::harness_part::test_library::library_named(&[
            ("Cables", ItemType::Cable),
            ("Terminals", ItemType::WireTerminal),
            ("Applicators", ItemType::CrimpApplicator),
        ])
    }

    fn item(s: &mut Session, root: ObjectId, t: ItemType, n: &str, cat: &str) -> ObjectId {
        let data = hp::NewItem {
            number: n.into(),
            category: cat.into(),
            ..hp::NewItem::default()
        };
        let (id, c) = hp::new_item(&s.doc, root, t, &data).unwrap();
        s.commit_system("new", vec![c]).unwrap();
        id
    }

    fn len(v: f64) -> Value {
        Value::Quantity(crate::units::Quantity::in_base(
            crate::units::UnitGroup::Length,
            v,
        ))
    }

    #[test]
    fn a_cable_tree_and_its_computed_diameter() {
        let (mut s, root) = library();
        let cable = item(&mut s, root, ItemType::Cable, "CAB-1", "Cables");
        // T10.18 AC: a wire at the root is refused.
        assert!(add_node(&s.doc, cable, cable, Node::Wire, "W").is_err());
        // T10.18 AC: insulator > conductive shield > two twisted wires is accepted.
        let (ins, c) = add_node(&s.doc, cable, cable, Node::Insulator, "Jacket").unwrap();
        s.commit_system("ins", vec![c]).unwrap();
        let (sh, c) = add_node(&s.doc, cable, ins, Node::Shield, "Braid").unwrap();
        s.commit_system(
            "sh",
            vec![c, Change::set(sh, NODE_CONDUCTIVE_KEY, Value::Bool(true))],
        )
        .unwrap();
        let (tw, c) = add_node(&s.doc, cable, sh, Node::Twisted, "Pair").unwrap();
        s.commit_system("tw", vec![c]).unwrap();
        for n in ["W1", "W2"] {
            let (w, c) = add_node(&s.doc, cable, tw, Node::Wire, n).unwrap();
            s.commit_system("w", vec![c, Change::set(w, NODE_DIAMETER_KEY, len(2.0))])
                .unwrap();
        }
        assert!(add_node(&s.doc, cable, tw, Node::Insulator, "x").is_err());
        let wire = wires(&s.doc, cable)[0].id;
        assert!(add_node(&s.doc, cable, wire, Node::Wire, "x").is_err());
        // The nodes are put in order and into each other, by the same nesting rules.
        let c = move_node(&s.doc, wire, 1);
        s.commit_system("order", c).unwrap();
        assert_eq!(wires(&s.doc, cable)[1].id, wire);
        assert!(move_node(&s.doc, wire, 1).is_empty());
        assert!(nest_node(&s.doc, wire, cable).is_err());
        assert!(nest_node(&s.doc, ins, sh).is_err(), "into its own content");
        let c = nest_node(&s.doc, wire, ins).unwrap();
        s.commit_system("out of the pair", c).unwrap();
        assert_eq!(children(&s.doc, ins).len(), 2);
        let c = nest_node(&s.doc, wire, tw).unwrap();
        s.commit_system("back", c).unwrap();
        s.commit_system("wall", vec![Change::set(ins, NODE_THICKNESS_KEY, len(0.5))])
            .unwrap();
        // Two 2 mm wires make a 4 mm pair; the shield adds nothing, the jacket two walls.
        assert!((auto_diameter(&s.doc, cable).unwrap() - 5.0).abs() < 1e-9);
        let c = set_auto_diameter(&s.doc, cable).unwrap();
        s.commit_system("od", vec![c]).unwrap();
        assert_eq!(pn::outside_diameter(s.doc.get(cable).unwrap()), Some(5.0));
        assert_eq!(wires(&s.doc, cable).len(), 2);
    }

    #[test]
    fn wire_terminals_and_their_applicators() {
        let (mut s, root) = library();
        let t = item(&mut s, root, ItemType::WireTerminal, "T-1", "Terminals");
        let a1 = item(
            &mut s,
            root,
            ItemType::CrimpApplicator,
            "AP-1",
            "Applicators",
        );
        item(
            &mut s,
            root,
            ItemType::CrimpApplicator,
            "AP-2",
            "Applicators",
        );
        let _ = a1;
        s.commit_system(
            "ranges",
            vec![
                Change::set(t, SECTION_MIN_KEY, Value::Dec(0.5)),
                Change::set(t, SECTION_MAX_KEY, Value::Dec(1.0)),
                Change::set(t, "part.outside_diameter_min", len(1.2)),
                Change::set(t, "part.outside_diameter_max", len(1.8)),
            ],
        )
        .unwrap();
        let o = s.doc.get(t).unwrap();
        assert!(terminal_problems(o).is_empty());
        assert!(suits(o, 0.75, 1.5) && !suits(o, 0.75, 2.5));
        // T10.18 AC: without insulation crimp required the diameter no longer applies.
        s.commit_system(
            "off",
            vec![Change::set(t, INSULATION_CRIMP_KEY, Value::Bool(false))],
        )
        .unwrap();
        let o = s.doc.get(t).unwrap();
        assert!(!diameter_applies(o) && suits(o, 0.75, 2.5));
        // T10.18 AC: an applicator linked to a terminal is listed with it, in order.
        let c = add_applicator(&s.doc, o, "AP-2").unwrap();
        s.commit_system("ap", vec![c]).unwrap();
        let c = add_applicator(&s.doc, s.doc.get(t).unwrap(), "AP-1").unwrap();
        s.commit_system("ap", vec![c]).unwrap();
        assert!(add_applicator(&s.doc, s.doc.get(t).unwrap(), "T-1").is_err());
        let names = |s: &Session| -> Vec<String> {
            applicators(&s.doc, s.doc.get(t).unwrap())
                .iter()
                .map(|a| parts::Part(a).number().to_string())
                .collect()
        };
        assert_eq!(names(&s), vec!["AP-2", "AP-1"]);
        let c = move_applicator(s.doc.get(t).unwrap(), "AP-1", -1).unwrap();
        s.commit_system("up", vec![c]).unwrap();
        assert_eq!(names(&s), vec!["AP-1", "AP-2"]);
    }
}
