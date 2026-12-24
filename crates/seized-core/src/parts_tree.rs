//! The parts editor's tree (T5.2; spec PART-004, PART-006, PART-007): main nodes, each showing
//! one kind of record, restricted by a filter and grouped by an ordered list of properties.
//! The last level of a parts node is the part number, with the variants beneath a part that
//! has more than one.

use serde::{Deserialize, Serialize};

use crate::filter::Filter;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, AddressKind, Part};
use crate::value::{DisplayFormat, Value};

/// What a main node shows (PART-006: its record type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Records {
    Parts,
    ManufacturersSuppliers,
    Customers,
    ConnectionPointPatterns,
    AccessoryLists,
    AccessoryPlacements,
    /// PART-027: drilling patterns (ADR-0138).
    DrillingPatterns,
}

impl Records {
    pub const ALL: [Records; 7] = [
        Records::Parts,
        Records::AccessoryLists,
        Records::AccessoryPlacements,
        Records::ConnectionPointPatterns,
        Records::DrillingPatterns,
        Records::Customers,
        Records::ManufacturersSuppliers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Records::Parts => "Parts",
            Records::ManufacturersSuppliers => "Manufacturers / suppliers",
            Records::Customers => "Customers",
            Records::ConnectionPointPatterns => "Connection point patterns",
            Records::AccessoryLists => "Accessory lists",
            Records::AccessoryPlacements => "Accessory placements",
            Records::DrillingPatterns => "Drilling patterns",
        }
    }

    fn holds(self, o: &Object) -> bool {
        use crate::format::Choice;
        let kind = |k: AddressKind| {
            o.class == parts::ADDRESS_CLASS
                && o.get(parts::ADDRESS_KIND_KEY)
                    .and_then(crate::value::Value::as_int)
                    .unwrap_or(0)
                    == k.code()
        };
        match self {
            Records::Parts => o.class == parts::CLASS,
            Records::ManufacturersSuppliers => kind(AddressKind::ManufacturerSupplier),
            Records::Customers => kind(AddressKind::Customer),
            Records::ConnectionPointPatterns => o.class == crate::part_data::PATTERN_CLASS,
            Records::AccessoryLists => o.class == crate::part_structure::LIST_CLASS,
            Records::AccessoryPlacements => o.class == crate::part_structure::PLACEMENT_CLASS,
            Records::DrillingPatterns => o.class == crate::drilling::PATTERN_CLASS,
        }
    }
}

/// One main node of a tree configuration (PART-006).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MainNode {
    pub records: Records,
    /// Its label in the tree.
    pub name: String,
    /// Only the records it passes.
    #[serde(default)]
    pub filter: Option<Filter>,
    /// The grouping properties, outermost first.
    #[serde(default)]
    pub properties: Vec<String>,
}

/// A tree configuration scheme (PART-006): its main nodes in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeConfig {
    pub main_nodes: Vec<MainNode>,
    /// "Expand tree with linked objects" (PART-004): the records a part's rows name show
    /// beneath it.
    #[serde(default)]
    pub linked: bool,
}

impl Default for TreeConfig {
    /// Parts by their product classification, then the other records in the spec's order
    /// (PART-004).
    fn default() -> Self {
        let node = |records: Records, properties: &[&str]| MainNode {
            records,
            name: records.label().into(),
            filter: None,
            properties: properties.iter().map(|s| s.to_string()).collect(),
        };
        TreeConfig {
            main_nodes: vec![
                node(
                    Records::Parts,
                    &[
                        parts::GENERIC_GROUP_KEY,
                        parts::GROUP_KEY,
                        parts::SUBGROUP_KEY,
                    ],
                ),
                node(Records::AccessoryLists, &[]),
                node(Records::AccessoryPlacements, &[]),
                node(Records::ConnectionPointPatterns, &[]),
                node(Records::DrillingPatterns, &[]),
                node(Records::Customers, &[]),
                node(Records::ManufacturersSuppliers, &[]),
            ],
            linked: false,
        }
    }
}

/// A node of the built tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// A grouping level: the value shown, the property and value it stands for (what a part
    /// created or pasted there gets, PART-008, PART-009), and what lies beneath.
    Group {
        label: String,
        key: String,
        value: Option<Value>,
        children: Vec<Node>,
    },
    /// A part number with its variants (one: the part node edits it directly), and the
    /// records its variants link to when the tree shows them (PART-004).
    Part {
        number: String,
        variants: Vec<ObjectId>,
        links: Vec<ObjectId>,
    },
    /// A record of another kind (an address, a connection point pattern), by its name.
    Record { id: ObjectId, label: String },
}

/// A main node built: its label and its nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    pub name: String,
    pub records: Records,
    pub nodes: Vec<Node>,
}

/// What a grouping property shows for `o`: product classification keys by their names,
/// other values as displayed, empty values as "Undefined".
pub fn group_label(o: &Object, key: &str, fmt: &DisplayFormat) -> String {
    let c = crate::product_groups::classification();
    let list = match key {
        parts::GENERIC_GROUP_KEY => Some(&c.generic),
        parts::GROUP_KEY => Some(&c.groups),
        parts::SUBGROUP_KEY => Some(&c.subgroups),
        _ => None,
    };
    let raw = o.get(key).map(|v| v.display(fmt)).unwrap_or_default();
    let raw = if raw.trim().is_empty() && list.is_some() {
        crate::product_groups::UNDEFINED.to_string()
    } else {
        raw
    };
    match list.and_then(|l| l.get(&raw)) {
        Some(name) => name.clone(),
        None if raw.trim().is_empty() => "Undefined".into(),
        None => raw,
    }
}

/// The records of `records` grouped by `keys` (PART-006): groups sorted by label, parts by
/// number, variants by variant.
fn group(
    doc: &Document,
    records: &[&Object],
    keys: &[String],
    linked: bool,
    fmt: &DisplayFormat,
) -> Vec<Node> {
    let Some((key, rest)) = keys.split_first() else {
        return leaves(doc, records, linked);
    };
    let mut groups: std::collections::BTreeMap<String, Vec<&Object>> = Default::default();
    for o in records {
        groups.entry(group_label(o, key, fmt)).or_default().push(o);
    }
    groups
        .into_iter()
        .map(|(label, members)| Node::Group {
            label,
            key: key.clone(),
            value: members[0].get(key).cloned(),
            children: group(doc, &members, rest, linked, fmt),
        })
        .collect()
}

/// The record name a tree shows for a record that is no part.
pub fn record_name(o: &Object) -> &str {
    match o.class.as_str() {
        crate::part_data::PATTERN_CLASS => o.text(crate::part_data::PATTERN_NAME_KEY),
        crate::part_structure::LIST_CLASS => o.text(crate::part_structure::LIST_NAME_KEY),
        crate::part_structure::PLACEMENT_CLASS => o.text(crate::part_structure::PLACEMENT_NAME_KEY),
        crate::drilling::PATTERN_CLASS => o.text(crate::drilling::NAME_KEY),
        _ => o.text(parts::SHORT_NAME_KEY),
    }
}

fn leaves(doc: &Document, records: &[&Object], linked: bool) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    let mut addresses: Vec<(String, ObjectId)> = Vec::new();
    let mut by_number: std::collections::BTreeMap<String, Vec<&Object>> = Default::default();
    for o in records {
        if o.class == parts::CLASS {
            by_number
                .entry(Part(o).number().to_string())
                .or_default()
                .push(o);
        } else {
            addresses.push((record_name(o).to_string(), o.id));
        }
    }
    for (number, mut variants) in by_number {
        variants.sort_by(|a, b| Part(a).variant().cmp(Part(b).variant()));
        let mut links: Vec<ObjectId> = Vec::new();
        if linked {
            for v in &variants {
                for l in crate::part_structure::linked(doc, v) {
                    if !links.contains(&l) {
                        links.push(l);
                    }
                }
            }
        }
        out.push(Node::Part {
            number,
            variants: variants.iter().map(|o| o.id).collect(),
            links,
        });
    }
    addresses.sort();
    out.extend(
        addresses
            .into_iter()
            .map(|(label, id)| Node::Record { id, label }),
    );
    out
}

/// The tree of `doc` by configuration `cfg` (PART-004, PART-006), each main node's filter
/// applied and only the records that `pass` (the editor's active filter and Find, PART-007).
pub fn build(
    doc: &Document,
    cfg: &TreeConfig,
    pass: impl Fn(&Object) -> bool,
    fmt: &DisplayFormat,
) -> Vec<Built> {
    cfg.main_nodes
        .iter()
        .map(|m| {
            let records: Vec<&Object> = doc
                .iter()
                .filter(|o| m.records.holds(o))
                .filter(|o| m.filter.as_ref().is_none_or(|f| f.matches(o, fmt)))
                .filter(|o| pass(o))
                .collect();
            Built {
                name: m.name.clone(),
                records: m.records,
                nodes: group(doc, &records, &m.properties, cfg.linked, fmt),
            }
        })
        .collect()
}

/// The properties Find searches unless configured otherwise (PART-007: the most important
/// ones).
pub const FIND_KEYS: [&str; 5] = [
    parts::NUMBER_KEY,
    "part.type_number",
    parts::MANUFACTURER_KEY,
    "part.order_number",
    "part.description",
];

/// The properties the Overview tab shows unless configured otherwise (PART-017).
pub const OVERVIEW_KEYS: [&str; 8] = [
    parts::NUMBER_KEY,
    parts::VARIANT_KEY,
    "part.type_number",
    parts::MANUFACTURER_KEY,
    "part.order_number",
    "part.description",
    IMAGE_KEY,
    MACRO_KEY,
];

/// The part's image file (PART-017).
pub const IMAGE_KEY: &str = "part.image_file";
/// The part's schematic macro (PART-014, PART-017).
pub const MACRO_KEY: &str = "part.schematic_macro";
/// The part's graphical (3D) macro (P3D-044, PART-017): a `.sschlm` file whose variants draw
/// the part in layout spaces.
pub const GRAPHIC_MACRO_KEY: &str = "part.graphical_macro";

/// The properties that filters and tree configurations test (PART-005: what Optimize
/// database names).
pub fn used_keys<'a>(
    filters: impl IntoIterator<Item = &'a Filter>,
    trees: &'a [TreeConfig],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |k: &str| {
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    };
    for f in filters {
        f.keys().into_iter().for_each(&mut add);
    }
    for t in trees {
        for m in &t.main_nodes {
            m.properties.iter().for_each(|k| add(k));
            if let Some(f) = &m.filter {
                f.keys().into_iter().for_each(&mut add);
            }
        }
    }
    out.sort();
    out
}

/// Whether a value of `keys` at `o` matches Find term `p` (PART-007: the search semantics of
/// the device insert center, EDT-034); address records by their names. With
/// `all_languages` a multilingual text matches in any of its languages (NEWS-006), else in
/// the one `fmt` shows.
pub fn found(
    o: &Object,
    keys: &[String],
    p: &crate::find::Pattern,
    fmt: &DisplayFormat,
    all_languages: bool,
) -> bool {
    let address = [parts::SHORT_NAME_KEY, parts::LONG_NAME_KEY];
    o.props.iter().any(|(k, _, v)| {
        // UI-036: no properties chosen searches them all.
        let searched = if o.class == parts::CLASS {
            keys.is_empty() || keys.iter().any(|x| x == k)
        } else {
            address.contains(&k)
        };
        searched
            && match v {
                crate::value::Value::MlText(m) if all_languages => {
                    m.0.values().any(|t| p.matches(t))
                }
                _ => p.matches(&v.display(fmt)),
            }
    })
}

/// The user setting limiting the parts search to the dialog language (NEWS-006).
pub const ALL_LANGUAGES_SETTING: &str = "user.parts.search_all_languages";

/// The parts beneath `node`, every variant (PART-004: the combination view lists the parts
/// of the selected node).
pub fn parts_under(node: &Node) -> Vec<ObjectId> {
    match node {
        Node::Group { children, .. } => children.iter().flat_map(parts_under).collect(),
        Node::Part { variants, .. } => variants.clone(),
        Node::Record { .. } => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::props::PropertyRegistry;
    use crate::value::Lang;

    fn fmt() -> DisplayFormat {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        DisplayFormat::from_settings(&settings, Lang::new("en"))
    }

    fn db() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn part(s: &mut Session, root: ObjectId, n: &str, v: &str, set: &[(&str, &str)]) -> ObjectId {
        let (id, c) = parts::new_part(&s.doc, root, n, v).unwrap();
        let mut changes = vec![c];
        changes.extend(
            set.iter()
                .map(|(k, x)| Change::set(id, k, Value::Text((*x).into()))),
        );
        s.commit("part", changes).unwrap();
        id
    }

    #[test]
    fn the_default_tree_groups_parts_by_classification() {
        // PART-004: parts by product grouping, part numbers last, variants beneath a part
        // with more than one; PART-008 acceptance: a part with a subgroup shows under it.
        let (mut s, root) = db();
        let contactor = [
            (parts::GENERIC_GROUP_KEY, "electrical_engineering"),
            (parts::GROUP_KEY, "relays_contactors"),
            (parts::SUBGROUP_KEY, "contactors"),
        ];
        let a = part(&mut s, root, "SIE.3RT", "", &contactor);
        let a1 = part(&mut s, root, "SIE.3RT", "1", &[]);
        part(&mut s, root, "New(1)", "", &[]);
        let (_, c) = parts::new_address(&s.doc, root, AddressKind::Customer, "ACME", "").unwrap();
        s.commit("customer", vec![c]).unwrap();
        let tree = build(&s.doc, &TreeConfig::default(), |_| true, &fmt());
        assert_eq!(tree.len(), 7, "parts and the six record kinds");
        let Node::Group {
            label, children, ..
        } = &tree[0].nodes[0]
        else {
            panic!("{:?}", tree[0].nodes);
        };
        assert_eq!(label, "Electrical engineering");
        let Node::Group {
            label, children, ..
        } = &children[0]
        else {
            panic!()
        };
        assert_eq!(label, "Relays, contactors");
        let Node::Group { children, .. } = &children[0] else {
            panic!()
        };
        assert_eq!(
            children[0],
            Node::Part {
                number: "SIE.3RT".into(),
                variants: vec![a, a1],
                links: Vec::new(),
            },
            "the variant took the part-level classification"
        );
        // The unclassified part lies under "Undefined".
        assert!(matches!(&tree[0].nodes[1], Node::Group { label, .. } if label == "Undefined"));
        let of = |r: Records| &tree.iter().find(|b| b.records == r).unwrap().nodes;
        assert!(of(Records::ManufacturersSuppliers).is_empty());
        assert!(
            matches!(&of(Records::Customers)[0], Node::Record { label, .. } if label == "ACME")
        );
        assert_eq!(parts_under(&tree[0].nodes[0]), vec![a, a1]);
    }

    #[test]
    fn a_configured_main_node_nests_its_grouping_properties() {
        // PART-006 acceptance: two grouping properties give two nested levels above the part
        // numbers; the main node's filter restricts its records.
        let (mut s, root) = db();
        let (_, c) =
            parts::new_address(&s.doc, root, AddressKind::ManufacturerSupplier, "LAPP", "")
                .unwrap();
        s.commit("lapp", vec![c]).unwrap();
        part(
            &mut s,
            root,
            "LAPP.1",
            "",
            &[
                (parts::MANUFACTURER_KEY, "LAPP"),
                ("part.type_number", "ÖLFLEX"),
            ],
        );
        part(&mut s, root, "SIE.1", "", &[("part.type_number", "3RT")]);
        let cfg = TreeConfig {
            main_nodes: vec![MainNode {
                records: Records::Parts,
                name: "Cables".into(),
                filter: Some(Filter {
                    rows: vec![crate::filter::Row::Criterion(
                        crate::filter::Criterion::new(
                            parts::MANUFACTURER_KEY,
                            crate::filter::Operator::Equal,
                            "LAPP",
                        ),
                    )],
                }),
                properties: vec![parts::MANUFACTURER_KEY.into(), "part.type_number".into()],
            }],
            linked: false,
        };
        let tree = build(&s.doc, &cfg, |_| true, &fmt());
        let Node::Group {
            label, children, ..
        } = &tree[0].nodes[0]
        else {
            panic!()
        };
        assert_eq!(label, "LAPP");
        let Node::Group {
            label, children, ..
        } = &children[0]
        else {
            panic!()
        };
        assert_eq!(label, "ÖLFLEX");
        assert!(matches!(&children[0], Node::Part { number, .. } if number == "LAPP.1"));
        assert_eq!(tree[0].nodes.len(), 1, "SIE.1 is filtered out");
    }

    #[test]
    fn find_searches_the_configured_properties_with_wildcards() {
        // PART-007: Find with the device insert center's semantics over the important
        // properties; addresses by their names.
        let (mut s, root) = db();
        let a = part(
            &mut s,
            root,
            "SIE.3RT2015",
            "",
            &[("part.type_number", "3RT2015-1BB41")],
        );
        let keys: Vec<String> = FIND_KEYS.iter().map(|k| k.to_string()).collect();
        let o = s.doc.get(a).unwrap();
        let p = |t: &str| crate::find::Pattern::new(t, false, false);
        assert!(found(o, &keys, &p("3rt2015-1b?41"), &fmt(), true));
        assert!(found(o, &keys, &p("SIE.*"), &fmt(), true));
        assert!(!found(o, &keys, &p("3RV"), &fmt(), true));
        let only_number = vec![parts::NUMBER_KEY.to_string()];
        assert!(
            !found(o, &only_number, &p("1BB41"), &fmt(), true),
            "configured keys only"
        );
    }

    #[test]
    fn the_search_looks_only_in_the_chosen_properties() {
        // UI-036 acceptance: a scheme with only "type number" does not find a term of the
        // description; no properties chosen searches all.
        let mut o = Object::new(parts::CLASS);
        o.props
            .insert_raw("part.description", 0, Value::Text("Pump motor".into()));
        o.props
            .insert_raw("part.type_number", 0, Value::Text("3RT".into()));
        let fmt = fmt();
        let p = crate::find::Pattern::new("pump", false, false);
        assert!(!found(
            &o,
            &["part.type_number".to_string()],
            &p,
            &fmt,
            true
        ));
        assert!(found(&o, &[], &p, &fmt, true));
        assert!(found(&o, &["part.description".to_string()], &p, &fmt, true));
    }

    #[test]
    fn the_search_finds_translations_unless_limited_to_the_dialog_language() {
        // NEWS-006: a German text matches although English is shown, unless the user
        // limits the search.
        let mut o = Object::new(parts::CLASS);
        let mut m = crate::value::MlText::single(Lang::new("en"), "Contactor");
        m.0.insert(Lang::new("de"), "Schütz".into());
        o.props
            .insert_raw("part.description", 0, crate::value::Value::MlText(m));
        let p = crate::find::Pattern::new("Schütz", false, false);
        assert!(found(&o, &[], &p, &fmt(), true));
        assert!(!found(&o, &[], &p, &fmt(), false));
    }
}
