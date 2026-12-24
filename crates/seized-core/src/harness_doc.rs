//! The content of harness 3D documents (T10.6, ADR-0156; spec HPRJ-025, HPRJ-026, HPRJ-034,
//! HPRJ-080): placed parts with their rigid transforms, the objects' states (hidden,
//! selectable, permanently highlighted), the tree view's rows by category and name, the
//! document's General info, and which property sections an object shows.

use seized_geom::model3d::Quat;
use seized_geom::primitives::Placement;
use seized_geom::view3d::v3;

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A placed part (ADR-0156).
pub const PLACEMENT_CLASS: &str = "harness_placement";
/// A path: wire, bundle, cable, … (ADR-0156; its geometry is T10.8's).
pub const PATH_CLASS: &str = "harness_path";
/// The part placed: its number and variant, as the project's parts copy holds them.
pub const PART_KEY: &str = "harness_placement.part";
pub const VARIANT_KEY: &str = "harness_placement.variant";
/// The item type the part had when placed (ADR-0153), so the tree sorts without the library.
pub const TYPE_KEY: &str = "harness_placement.type";
/// The object's name (REFDES for connectable objects, HPRJ-034).
pub const NAME_KEY: &str = "harness.name";
/// A path's kind: wire, bundle, cable, …
pub const PATH_KIND_KEY: &str = "harness_path.kind";
/// The rigid transform: translation in mm and a unit quaternion (ADR-0119's keys).
pub const TRANSFORM_KEYS: [&str; 7] = [
    "harness_placement.x",
    "harness_placement.y",
    "harness_placement.z",
    "harness_placement.qw",
    "harness_placement.qx",
    "harness_placement.qy",
    "harness_placement.qz",
];
/// The states of HPRJ-026's quick actions.
pub const HIDDEN_KEY: &str = "harness.hidden";
pub const UNSELECTABLE_KEY: &str = "harness.unselectable";
pub const HIGHLIGHTED_KEY: &str = "harness.highlighted";
/// A 3D document's revision text (HPRJ-025).
pub const REVISION_KEY: &str = "harness_document.revision";
/// Whom an object's part is ordered from, when not from the part's first supplier (HPRJ-034).
pub const SUPPLIER_KEY: &str = "harness.supplier";

/// The supplier of object `o`: the one preferred for it, else its part's.
pub fn supplier(doc: &Document, o: &Object) -> String {
    let own = o.text(SUPPLIER_KEY);
    if !own.is_empty() {
        return own.into();
    }
    stored_part(doc, o)
        .map_or("", |p| p.text(crate::parts::SUPPLIER_KEY))
        .into()
}

/// Where an object of `class` keeps its part number and variant.
pub fn part_keys(class: &str) -> (&'static str, &'static str) {
    use crate::{
        harness_accessories as ac, harness_attached as at, harness_paths as hpa,
        harness_protection as pr,
    };
    match class {
        PATH_CLASS => (hpa::PART_KEY, hpa::VARIANT_KEY),
        at::CLASS => (at::PART_KEY, at::VARIANT_KEY),
        ac::CLASS => (ac::PART_KEY, ac::VARIANT_KEY),
        // Shrink tubing keeps its part where the other protections do.
        pr::CLASS | pr::SHRINK_CLASS => (pr::PART_KEY, pr::VARIANT_KEY),
        _ => (PART_KEY, VARIANT_KEY),
    }
}

/// The part number and variant object `o` uses, whatever it is; empty without a part.
pub fn part_of(o: &Object) -> (&str, &str) {
    let (number, variant) = part_keys(&o.class);
    (o.text(number), o.text(variant))
}

/// The part object `o` uses, as the project stores it.
pub fn stored_part<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    let (number, variant) = part_of(o);
    crate::part_reference::stored(doc, number, variant)
}

fn flag(o: &Object, key: &str) -> bool {
    o.get(key).and_then(Value::as_bool) == Some(true)
}

pub fn hidden(o: &Object) -> bool {
    flag(o, HIDDEN_KEY)
}

pub fn selectable(o: &Object) -> bool {
    !flag(o, UNSELECTABLE_KEY)
}

pub fn highlighted(o: &Object) -> bool {
    flag(o, HIGHLIGHTED_KEY)
}

/// A new placement of part `number`/`variant` of `item_type` named `name` in document
/// `document` at `at` (unrotated).
pub fn new_placement(
    document: ObjectId,
    number: &str,
    variant: &str,
    item_type: ItemType,
    name: &str,
    at: [f64; 3],
) -> (ObjectId, Change) {
    let mut o = Object::new(PLACEMENT_CLASS);
    o.parent = Some(document);
    for (k, v) in [
        (PART_KEY, number),
        (VARIANT_KEY, variant),
        (TYPE_KEY, item_type.key()),
        (NAME_KEY, name),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    let t = [at[0], at[1], at[2], 1.0, 0.0, 0.0, 0.0];
    for (k, v) in TRANSFORM_KEYS.iter().zip(t) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
    (o.id, Change::Insert(o))
}

/// A placement's translation.
pub fn position(o: &Object) -> [f64; 3] {
    let v = |k: &str| o.get(k).and_then(Value::as_dec).unwrap_or(0.0);
    [
        v(TRANSFORM_KEYS[0]),
        v(TRANSFORM_KEYS[1]),
        v(TRANSFORM_KEYS[2]),
    ]
}

/// Where a placement stands (HPRJ-078): its translation and its turn.
pub fn frame(o: &Object) -> Placement {
    let v = |k: usize| o.get(TRANSFORM_KEYS[k]).and_then(Value::as_dec);
    let [x, y, z] = position(o);
    Placement {
        t: v3(x, y, z),
        q: Quat {
            w: v(3).unwrap_or(0.0),
            x: v(4).unwrap_or(0.0),
            y: v(5).unwrap_or(0.0),
            z: v(6).unwrap_or(0.0),
        }
        .normalized(),
        scale: 1.0,
    }
}

/// The tree view's categories (HPRJ-026), in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// The document's wire harnesses (T10.11).
    WireHarnesses,
    /// HWS-034: the members are listed in their own categories too.
    ComplexEntities,
    ConnectableObjects,
    SpecialComponents,
    Wires,
    Cables,
    Bundles,
    SurfaceProtections,
    Parts,
    Accessories,
    /// Points, lines, planes, coordinate systems, annotations and auxiliary pins (HWS-020).
    Auxiliary,
    /// HPRJ-060.
    Constraints,
    /// The imported panel layout's spaces (HWS-051).
    LayoutSpaces,
    /// What lies behind the document's contents (HPRJ-047, HPRJ-048).
    Backgrounds,
    Other,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::WireHarnesses => "Wire harnesses / cable units",
            Category::ComplexEntities => "Complex entities",
            Category::ConnectableObjects => "Connectable objects",
            Category::SpecialComponents => "Special components",
            Category::Wires => "Wires",
            Category::Cables => "Cables",
            Category::Bundles => "Bundles",
            Category::SurfaceProtections => "Surface protections",
            Category::Parts => "Parts",
            Category::Accessories => "Accessories",
            Category::Auxiliary => "Auxiliary objects",
            Category::Constraints => "Constraints",
            Category::LayoutSpaces => "Layout spaces",
            Category::Backgrounds => "Drawings and images",
            Category::Other => "Other",
        }
    }
}

/// The category of object `o` of a 3D document.
pub fn category(o: &Object) -> Category {
    if o.class == crate::harness_complex::CLASS {
        return Category::ComplexEntities;
    }
    // HWS-031, HWS-035: boxes with their members and terminal strips are listed under
    // Connectable objects.
    if o.class == crate::harness_boxes::CLASS
        || crate::harness_boxes::box_of(o).is_some()
        || o.class == crate::harness_terminal_strips::CLASS
    {
        return Category::ConnectableObjects;
    }
    // HWS-033: wire harnesses and cable units share the node.
    if o.class == crate::harness_groups::HARNESS_CLASS
        || o.class == crate::harness_cable_units::CLASS
    {
        return Category::WireHarnesses;
    }
    if o.class == PATH_CLASS {
        return match o.text(PATH_KIND_KEY) {
            "wire" => Category::Wires,
            "cable" => Category::Cables,
            "bundle" | "twist" => Category::Bundles,
            // HWS-026, HWS-027: carriers, listed with the parts as library ducts are.
            "tray" | "duct" => Category::Parts,
            _ => Category::Other,
        };
    }
    if o.class == crate::harness_auxiliary::CLASS || o.class == crate::harness_paths::AUX_PIN_CLASS
    {
        return Category::Auxiliary;
    }
    if o.class == crate::harness_manipulate::CONSTRAINT_CLASS {
        return Category::Constraints;
    }
    if o.class == crate::harness_background::CLASS {
        return Category::Backgrounds;
    }
    if o.class == crate::harness_panel_layout::SPACE_CLASS
        || o.class == crate::harness_panel_layout::ITEM_CLASS
    {
        return Category::LayoutSpaces;
    }
    if o.class == crate::harness_accessories::CLASS || o.class == crate::harness_attached::CLASS {
        return Category::Accessories;
    }
    // ADR-0161: imported models are listed under Parts.
    if o.text(TYPE_KEY) == crate::harness_doc_exchange::IMPORTED_TYPE {
        return Category::Parts;
    }
    ItemType::of(o.text(TYPE_KEY)).map_or(Category::Other, category_of)
}

/// The category objects of item type `t` are listed in.
pub fn category_of(t: ItemType) -> Category {
    use ItemType::*;
    match t {
        Splice | Capacitor | Resistor | Fuse | Light => Category::SpecialComponents,
        Wire => Category::Wires,
        Cable | PrefabricatedCable | RibbonCable => Category::Cables,
        t if t.is_connectable() => Category::ConnectableObjects,
        Part | ConnectorHousing | HookUp | LockSystem | Backshell | CableDuct | LeadingPart
        | Clip | Grommet => Category::Parts,
        WireTerminal | CavitySeal | MultipleSeal | CavityPlug | Label | CableTie
        | UserDefinedAccessory => Category::Accessories,
        Loom | WrapTape | FlexibleTubing | BraidedSleeve | ShrinkTubing | SurfaceProtection => {
            Category::SurfaceProtections
        }
        _ => Category::Other,
    }
}

/// One category of the tree with its rows, sorted by name (HPRJ-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeGroup {
    pub category: Category,
    pub rows: Vec<ObjectId>,
}

/// The objects of document `document` that have a name of their own, by category and name:
/// what searches and checks go through. The tree view nests them (`harness_tree`).
pub fn tree(doc: &Document, document: ObjectId) -> Vec<TreeGroup> {
    let mut objs: Vec<&Object> = doc
        .children(document)
        .filter(|o| {
            o.class == PLACEMENT_CLASS
                || o.class == PATH_CLASS
                || o.class == crate::harness_groups::HARNESS_CLASS
                || o.class == crate::harness_cable_units::CLASS
                || o.class == crate::harness_boxes::CLASS
                || o.class == crate::harness_complex::CLASS
                || o.class == crate::harness_terminal_strips::CLASS
                || o.class == crate::harness_auxiliary::CLASS
                || o.class == crate::harness_paths::AUX_PIN_CLASS
        })
        // HPRJ-023: the chosen electrical configuration filters the tree too.
        .filter(|o| !crate::harness_options::filtered_out(doc, document, o))
        .collect();
    // HWS-031: an object in a box sorts under it, by the names of its boxes then its own.
    let key = |o: &Object| {
        let mut k: Vec<Vec<(String, u64)>> = crate::harness_boxes::chain(doc, o)
            .iter()
            .filter_map(|b| doc.get(*b))
            .map(|b| natural(b.text(NAME_KEY)))
            .collect();
        k.push(natural(o.text(NAME_KEY)));
        k
    };
    objs.sort_by_cached_key(|o| (category(o), key(o)));
    let mut out: Vec<TreeGroup> = Vec::new();
    for o in objs {
        let c = category(o);
        match out.last_mut() {
            Some(g) if g.category == c => g.rows.push(o.id),
            _ => out.push(TreeGroup {
                category: c,
                rows: vec![o.id],
            }),
        }
    }
    out
}

/// A name's sort key with numbers compared by value: X2 before X10.
pub fn natural(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num: Option<u64> = None;
    for c in s.chars() {
        if let Some(d) = c.to_digit(10) {
            num = Some(
                num.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u64::from(d)),
            );
        } else {
            if let Some(n) = num.take() {
                out.push((std::mem::take(&mut text), n));
            }
            text.extend(c.to_lowercase());
        }
    }
    out.push((text, num.unwrap_or(0)));
    out
}

/// The quick-action icons a row shows without the mouse over it (HPRJ-026): each active
/// state keeps its icon visible. Category nodes have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowState {
    /// Greyed: the object is hidden.
    pub greyed: bool,
    pub show_hide_icon: bool,
    pub selectable_icon: bool,
    pub highlight_icon: bool,
}

pub fn row_state(o: &Object, hovered: bool) -> RowState {
    RowState {
        greyed: hidden(o),
        show_hide_icon: hovered || hidden(o),
        selectable_icon: hovered || !selectable(o),
        highlight_icon: hovered || highlighted(o),
    }
}

/// The change toggling state `key` of object `id`.
pub fn toggle(doc: &Document, id: ObjectId, key: &str) -> Option<Change> {
    let o = doc.get(id)?;
    Some(Change::set(id, key, Value::Bool(!flag(o, key))))
}

/// The sections of the object properties panel for `o` (HPRJ-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    General,
    Advanced,
    Position,
    Constraints,
    Routing,
    AttachedDocuments,
    FreeProperties,
    PartProperties,
    /// A wire harness's Move and Rotate (T10.11).
    Harness,
    /// A path's interpolation, radii, diameters and ends (T10.8).
    Path,
}

/// The sections object `o` shows (HPRJ-034): Position and Constraints for what stands freely,
/// Routing for the paths auto routing moves and those it leads them through, the sections of
/// the part for what has one.
pub fn sections(o: &Object) -> Vec<Section> {
    use Section::*;
    match o.class.as_str() {
        crate::harness_groups::HARNESS_CLASS => vec![General, Harness],
        PLACEMENT_CLASS => vec![
            General,
            Advanced,
            Position,
            Constraints,
            AttachedDocuments,
            FreeProperties,
            PartProperties,
        ],
        PATH_CLASS => {
            let kind = o.text(PATH_KIND_KEY);
            let mut out = vec![General, Advanced, Path];
            if kind == "wire" || crate::harness_routing::is_organizer(kind) {
                out.push(Routing);
            }
            out.extend([AttachedDocuments, FreeProperties, PartProperties]);
            out
        }
        crate::harness_paths::CONTROL_POINT_CLASS => vec![General, Position],
        _ => vec![General],
    }
}

/// The item type of a placement, as placed.
pub fn item_type(o: &Object) -> Option<ItemType> {
    ItemType::of(o.text(TYPE_KEY)).or_else(|| hl::ItemType::of(o.text(hl::TYPE_KEY)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_project as hpj;

    #[test]
    fn the_tree_sorts_by_category_and_natural_name() {
        let mut doc = Document::new();
        let d = Object::new(hpj::DOCUMENT_CLASS);
        let did = d.id;
        doc.insert(d);
        for (name, t) in [
            ("X10", ItemType::Connector),
            ("CLIP1", ItemType::Clip),
            ("X2", ItemType::Connector),
            ("F1", ItemType::Fuse),
        ] {
            let (_, c) = new_placement(did, "P", "", t, name, [0.0; 3]);
            let Change::Insert(o) = c else { unreachable!() };
            doc.insert(o);
        }
        let mut w = Object::new(PATH_CLASS);
        w.parent = Some(did);
        w.props
            .insert_raw(PATH_KIND_KEY, 0, Value::Text("wire".into()));
        w.props.insert_raw(NAME_KEY, 0, Value::Text("W1".into()));
        doc.insert(w);
        let t = tree(&doc, did);
        let cats: Vec<Category> = t.iter().map(|g| g.category).collect();
        assert_eq!(
            cats,
            vec![
                Category::ConnectableObjects,
                Category::SpecialComponents,
                Category::Wires,
                Category::Parts
            ]
        );
        let names: Vec<&str> = t[0]
            .rows
            .iter()
            .map(|id| doc.get(*id).unwrap().text(NAME_KEY))
            .collect();
        assert_eq!(names, vec!["X2", "X10"]);
    }

    #[test]
    fn hiding_greys_the_row_and_keeps_its_icon() {
        // HPRJ-026 AC.
        let mut doc = Document::new();
        let (id, c) = new_placement(
            ObjectId::new(),
            "P",
            "",
            ItemType::Connector,
            "X1",
            [0.0; 3],
        );
        let Change::Insert(o) = c else { unreachable!() };
        doc.insert(o);
        assert_eq!(row_state(doc.get(id).unwrap(), false), RowState::default());
        let Change::SetProp { key, value, .. } = toggle(&doc, id, HIDDEN_KEY).unwrap() else {
            unreachable!()
        };
        doc.get_mut(id)
            .unwrap()
            .props
            .insert_raw(&key, 0, value.unwrap());
        let s = row_state(doc.get(id).unwrap(), false);
        assert!(s.greyed && s.show_hide_icon && !s.selectable_icon);
        assert!(hidden(doc.get(id).unwrap()));
    }

    #[test]
    fn sections_follow_the_object() {
        // HPRJ-034 AC: a wire has the Routing section.
        let mut w = Object::new(PATH_CLASS);
        w.props
            .insert_raw(PATH_KIND_KEY, 0, Value::Text("wire".into()));
        assert!(sections(&w).contains(&Section::Routing));
        let (_, c) = new_placement(
            ObjectId::new(),
            "P",
            "",
            ItemType::Connector,
            "X1",
            [1.0, 2.0, 3.0],
        );
        let Change::Insert(p) = c else { unreachable!() };
        assert!(sections(&p).contains(&Section::Position));
        assert!(!sections(&p).contains(&Section::Routing));
        assert_eq!(position(&p), [1.0, 2.0, 3.0]);
    }
}
