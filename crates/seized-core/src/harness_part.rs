//! Harness library items (T10.2, ADR-0154; spec HPRT-001 … HPRT-005): which sections and
//! windows each item type has, the create-part wizard's groups, the part status, the external
//! numbers table and the computed mandatory data. The data are parts (ADR-0153); this module
//! says what the harness editor offers and checks of them.

use crate::command::Change;
use crate::harness_library::{self as hl, ItemType};
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

/// How a window is offered for an item type (HPRT-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avail {
    None,
    /// The user may add it.
    Optional,
    /// Always present.
    Required,
}

/// What an item type offers (HPRT-001's matrix).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sections {
    /// The type-specific property section.
    pub special: bool,
    pub window_3d: Avail,
    pub window_2d: Avail,
    /// The pin settings (HPRT-012, HPRT-013).
    pub pins: bool,
    /// The manufacturing block (HPRT-005: not for 2D elements).
    pub manufacturing: bool,
}

/// The sections and windows of item type `t` (HPRT-001).
pub fn sections(t: ItemType) -> Sections {
    use Avail::*;
    use ItemType::*;
    let s = |special, window_3d, window_2d| Sections {
        special,
        window_3d,
        window_2d,
        pins: t.is_connectable(),
        manufacturing: true,
    };
    match t {
        Connector | Terminal | ConnectableObject | SensorSwitch | RelayContactor | SignalDevice
        | Splice | Capacitor | Resistor | Fuse | Light => s(true, Required, Optional),
        Wire | Cable | PrefabricatedCable | RibbonCable => s(true, None, None),
        CableDuct => s(true, Required, Optional),
        Part | ConnectorHousing | HookUp | LockSystem | Backshell => s(false, Required, Optional),
        LeadingPart | Clip | Grommet | Assembly | Device => s(false, Required, Required),
        WireTerminal => s(true, Optional, Optional),
        Label | CableTie => s(true, None, Optional),
        CavitySeal | MultipleSeal | CavityPlug | Loom | WrapTape | FlexibleTubing
        | BraidedSleeve | ShrinkTubing | SurfaceProtection | CrimpApplicator => s(true, None, None),
        UserDefinedAccessory | Tool => s(false, None, None),
        DrawingBorder | DrawingHeader | Nail | Symbol2d | WireSymbol => Sections {
            special: false,
            window_3d: None,
            window_2d: Required,
            pins: false,
            manufacturing: false,
        },
        // The electrical devices without a special section of their own (HPRT-001): pins
        // still come from their pin settings.
        _ => s(false, Required, Optional),
    }
}

/// The create-part wizard's first page (HPRT-002): a group and the subtypes its second page
/// offers; a group of one type skips that page.
pub const GROUPS: &[(&str, &[ItemType])] = {
    use ItemType::*;
    &[
        ("Connectors", &[Connector]),
        ("Terminals", &[Terminal]),
        ("Connectable objects", &[ConnectableObject]),
        (
            "Electrical components",
            &[
                SensorSwitch,
                RelayContactor,
                SignalDevice,
                ProtectionDevice,
                Converter,
                TransmissionPath,
                MeasuringInstrument,
                VoltageSource,
                Transformer,
                Rectifier,
                AmplifierController,
                Brake,
                Coupling,
                Modulator,
                FieldDistributionDevice,
                Heater,
                PowerSwitchgear,
                TerminatorFilter,
                Valve,
                Plc,
                Motor,
                LogicItem,
                Inductor,
                Semiconductor,
            ],
        ),
        (
            "Special components",
            &[Splice, Capacitor, Resistor, Fuse, Light],
        ),
        ("Wires", &[Wire]),
        ("Cables", &[Cable, PrefabricatedCable, RibbonCable]),
        (
            "Parts",
            &[
                Part,
                ConnectorHousing,
                HookUp,
                LockSystem,
                Backshell,
                CableDuct,
            ],
        ),
        ("Leading parts", &[LeadingPart, Clip, Grommet]),
        ("Assemblies and devices", &[Assembly, Device]),
        (
            "Accessories",
            &[
                WireTerminal,
                CavitySeal,
                MultipleSeal,
                CavityPlug,
                Label,
                CableTie,
                UserDefinedAccessory,
            ],
        ),
        (
            "Surface protections",
            &[
                Loom,
                WrapTape,
                FlexibleTubing,
                BraidedSleeve,
                ShrinkTubing,
                SurfaceProtection,
            ],
        ),
        (
            "2D elements",
            &[DrawingBorder, DrawingHeader, Nail, Symbol2d, WireSymbol],
        ),
        ("Tools", &[CrimpApplicator, Tool]),
    ]
};

/// Enums stored by key with an English label.
macro_rules! keyed {
    ($(#[$m:meta])* $name:ident { $($v:ident = ($key:literal, $label:literal),)+ }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($v,)+ }
        impl $name {
            pub const ALL: &[$name] = &[$($name::$v,)+];
            pub fn key(self) -> &'static str {
                match self { $($name::$v => $key,)+ }
            }
            pub fn label(self) -> &'static str {
                match self { $($name::$v => $label,)+ }
            }
            pub fn from_key(key: &str) -> Option<$name> {
                match key { $($key => Some($name::$v),)+ _ => None }
            }
        }
    };
}

keyed!(
    /// A part's life-cycle status (HPRT-004).
    Status {
        WorkInProgress = ("work_in_progress", "Work in progress"),
        Approved = ("approved", "Approved"),
        Released = ("released", "Released"),
        UnderAppraisal = ("under_appraisal", "Under appraisal"),
        Active = ("active", "Active"),
        Obsolete = ("obsolete", "Obsolete"),
        Stipulated = ("stipulated", "Stipulated"),
    }
);

/// A part's status (HPRT-004); "under appraisal" when none is set.
pub const STATUS_KEY: &str = "part.harness_status";
/// Cost per item and its currency (HPRT-005).
pub const COST_KEY: &str = "part.harness_cost";
pub const CURRENCY_KEY: &str = "part.harness_currency";
/// Lead time, in days (HPRT-005).
pub const LEAD_TIME_KEY: &str = "part.harness_lead_time";
/// The hidden revision counter the batch action increments (HLIB-032).
pub const REVISION_KEY: &str = "part.harness_revision";

/// The status a part had before it became obsolete (HLIB-027), restored when it is no longer
/// discontinued.
pub const STATUS_BEFORE_KEY: &str = "part.harness_status_before_obsolete";

/// The changes giving part `o` status `s` (HLIB-027): obsolete marks it discontinued and
/// remembers the status it had; any other status clears discontinued.
pub fn set_status(o: &Object, s: Status) -> Vec<Change> {
    let mut out = vec![Change::set(o.id, STATUS_KEY, Value::Text(s.key().into()))];
    let was = status(o);
    if s == Status::Obsolete {
        if was != Status::Obsolete {
            out.push(Change::set(
                o.id,
                STATUS_BEFORE_KEY,
                Value::Text(was.key().into()),
            ));
        }
        out.push(Change::set(
            o.id,
            parts::DISCONTINUED_KEY,
            Value::Bool(true),
        ));
    } else {
        out.push(Change::set(
            o.id,
            parts::DISCONTINUED_KEY,
            Value::Bool(false),
        ));
    }
    out
}

/// The changes marking part `o` discontinued or not (HLIB-027): discontinued makes it
/// obsolete; cleared, it gets back the status it had before (under appraisal if none was
/// noted).
pub fn set_discontinued(o: &Object, on: bool) -> Vec<Change> {
    if on {
        return set_status(o, Status::Obsolete);
    }
    let mut out = vec![Change::set(
        o.id,
        parts::DISCONTINUED_KEY,
        Value::Bool(false),
    )];
    if status(o) == Status::Obsolete {
        let before = Status::from_key(o.text(STATUS_BEFORE_KEY)).unwrap_or(Status::UnderAppraisal);
        out.push(Change::set(
            o.id,
            STATUS_KEY,
            Value::Text(before.key().into()),
        ));
    }
    out
}

/// Part `o`'s status.
pub fn status(o: &Object) -> Status {
    Status::from_key(o.text(STATUS_KEY)).unwrap_or(Status::UnderAppraisal)
}

/// Whether part `o` is shown struck through and kept from the component navigator
/// (HPRT-004: obsolete parts).
pub fn obsolete(o: &Object) -> bool {
    status(o) == Status::Obsolete
}

/// Whether part `o` goes into bills of materials (HPRT-005: the inverse of the catalogue's
/// "suppress in bill of materials").
pub fn in_bill_of_materials(o: &Object) -> bool {
    o.get("part.suppress_in_bill_of_materials")
        .and_then(Value::as_bool)
        != Some(true)
}

/// The external numbers table's rows (HPRT-004): child objects of the part variant.
pub const NUMBER_CLASS: &str = "harness_external_number";
pub const NUMBER_TYPE_KEY: &str = "harness_external_number.type";
pub const NUMBER_COMPANY_KEY: &str = "harness_external_number.company";
pub const NUMBER_VALUE_KEY: &str = "harness_external_number.number";

keyed!(
    /// What an external number is (HPRT-004).
    NumberType {
        Internal = ("internal", "Internal"),
        CrossReference = ("cross_reference", "Cross-reference"),
        Supplier = ("supplier", "Supplier"),
        Manufacturer = ("manufacturer", "Manufacturer"),
    }
);

/// An external number of a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalNumber {
    pub id: ObjectId,
    pub kind: NumberType,
    pub company: String,
    pub number: String,
}

/// Part `part`'s external numbers, in stored order.
pub fn external_numbers(doc: &Document, part: ObjectId) -> Vec<ExternalNumber> {
    doc.children(part)
        .filter(|o| o.class == NUMBER_CLASS)
        .map(|o| ExternalNumber {
            id: o.id,
            kind: NumberType::from_key(o.text(NUMBER_TYPE_KEY)).unwrap_or(NumberType::Internal),
            company: o.text(NUMBER_COMPANY_KEY).to_string(),
            number: o.text(NUMBER_VALUE_KEY).to_string(),
        })
        .collect()
}

/// A new external number row of part `part`.
pub fn new_external_number(
    part: ObjectId,
    kind: NumberType,
    company: &str,
    number: &str,
) -> (ObjectId, Change) {
    let mut o = Object::new(NUMBER_CLASS);
    o.parent = Some(part);
    for (k, v) in [
        (NUMBER_TYPE_KEY, kind.key()),
        (NUMBER_COMPANY_KEY, company.trim()),
        (NUMBER_VALUE_KEY, number.trim()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v.to_string()));
    }
    (o.id, Change::Insert(o))
}

/// What is wrong with a part's external numbers (HPRT-004): one internal number; supplier and
/// manufacturer rows repeat only with different companies; every row has a number.
fn number_problems(numbers: &[ExternalNumber]) -> Vec<String> {
    let mut out = Vec::new();
    if numbers
        .iter()
        .filter(|n| n.kind == NumberType::Internal)
        .count()
        > 1
    {
        out.push("A part has one internal number".into());
    }
    for (k, n) in numbers.iter().enumerate() {
        if n.number.is_empty() {
            out.push(format!("External number row {} has no number", k + 1));
        }
        if matches!(n.kind, NumberType::Supplier | NumberType::Manufacturer)
            && numbers[..k]
                .iter()
                .any(|m| m.kind == n.kind && m.company.eq_ignore_ascii_case(&n.company))
        {
            out.push(format!(
                "{} {} has two numbers",
                n.kind.label(),
                if n.company.is_empty() {
                    "(no company)"
                } else {
                    &n.company
                }
            ));
        }
    }
    out
}

/// A problem with a harness part (ADR-0154): errors keep it from being saved, warnings show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub error: bool,
    pub text: String,
}

/// Whether part `o` is a harness item: it has a stored type (ADR-0153). Parts only implied by
/// their classification are the schematic side's and keep its rules.
pub fn is_harness_item(o: &Object) -> bool {
    !o.text(hl::TYPE_KEY).is_empty()
}

/// The mandatory fields of a harness item and its other problems (HPRT-002, HPRT-004),
/// computed, never stored (ADR-0154).
pub fn problems(doc: &Document, o: &Object) -> Vec<Problem> {
    let mut out = Vec::new();
    let error = |text: String| Problem { error: true, text };
    if parts::Part(o).number().is_empty() {
        out.push(error("The part number is mandatory".into()));
    }
    if o.text(hl::CATEGORY_KEY).is_empty() {
        out.push(error("The category is mandatory".into()));
    }
    let status = o.text(STATUS_KEY);
    if !status.is_empty() && Status::from_key(status).is_none() {
        out.push(error(format!("{status} is not a part status")));
    }
    out.extend(
        number_problems(&external_numbers(doc, o.id))
            .into_iter()
            .map(error),
    );
    if let Some(cost) = o.get(COST_KEY).and_then(Value::as_dec)
        && cost < 0.0
    {
        out.push(error("A cost cannot be negative".into()));
    }
    // HPRT-023, HPRT-024: the cable types' mandatory data.
    out.extend(crate::harness_cable_map::problems(o).into_iter().map(error));
    if o.get(COST_KEY).is_some() && o.text(CURRENCY_KEY).is_empty() {
        out.push(Problem {
            error: false,
            text: "The cost has no currency".into(),
        });
    }
    out
}

/// The errors of harness item `o`, for the parts database's checks (ADR-0064).
pub fn check_part(doc: &Document, o: &Object) -> Vec<String> {
    if !is_harness_item(o) {
        return Vec::new();
    }
    problems(doc, o)
        .into_iter()
        .filter(|p| p.error)
        .map(|p| p.text)
        .collect()
}

/// The basic data of the create-part wizard's last page (HPRT-002).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewItem {
    pub number: String,
    pub variant: String,
    pub category: String,
    pub family: String,
    /// The type-specific starter properties (HPRT-002), such as a wire's cross-section.
    pub starters: Vec<(String, Value)>,
}

/// The change creating harness item `t` with `data` under database root `root` (HPRT-002):
/// its type, category, family and the default classification of its type (HLIB-026). The
/// session's checks refuse it without its mandatory data.
pub fn new_item(
    doc: &Document,
    root: ObjectId,
    t: ItemType,
    data: &NewItem,
) -> Result<(ObjectId, Change), String> {
    let (id, change) = parts::new_part(doc, root, &data.number, &data.variant)?;
    let Change::Insert(mut o) = change else {
        unreachable!("a new part is an insertion")
    };
    let (g, p, s) = t.default_classification();
    for (k, v) in [
        (hl::TYPE_KEY, t.key()),
        (hl::CATEGORY_KEY, data.category.trim()),
        (parts::GENERIC_GROUP_KEY, g),
        (parts::GROUP_KEY, p),
        (parts::SUBGROUP_KEY, s),
        (STATUS_KEY, Status::UnderAppraisal.key()),
    ] {
        o.props.insert_raw(k, 0, Value::Text(v.to_string()));
    }
    for (k, v) in crate::harness_special::starters(t) {
        o.props.insert_raw(k, 0, v);
    }
    for (k, v) in &data.starters {
        o.props.insert_raw(k, 0, v.clone());
    }
    if !data.family.trim().is_empty() {
        o.props
            .insert_raw("part.family", 0, Value::Text(data.family.trim().into()));
    }
    Ok((id, Change::Insert(o)))
}

/// The families in use, for the drop-down (HPRT-004: they come into existence when typed).
pub fn families(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = parts::parts(doc)
        .map(|o| o.text("part.family").trim().to_string())
        .filter(|f| !f.is_empty())
        .collect();
    out.sort_by_key(|f| f.to_lowercase());
    out.dedup();
    out
}

/// Harness libraries for tests of this and the neighbouring modules.
#[cfg(test)]
pub(crate) mod test_library {
    use super::*;
    use crate::command::Session;

    /// A library whose root has categories `cats`, under the parts rules with fixed stamps.
    pub fn library_named(cats: &[(&str, ItemType)]) -> (Session, ObjectId) {
        let mut doc = Document::new();
        let mut root = parts::new_database("Lib");
        let mut tree = Vec::new();
        for (name, t) in cats {
            tree = hl::add_category(&tree, &[], name, *t).unwrap();
        }
        root.props.insert_raw(
            hl::CATEGORIES_KEY,
            0,
            Value::Text(hl::categories_text(&tree)),
        );
        let id = root.id;
        doc.insert(root);
        let s = Session::new(doc, crate::props::PropertyRegistry::standard()).with_rules(Box::new(
            parts::Stamped {
                now: || 1000,
                user: || "ada".into(),
            },
        ));
        (s, id)
    }

    /// A library with one category per type in `types`, named by the type's key.
    pub fn library(types: &[ItemType]) -> (Session, ObjectId) {
        let cats: Vec<(&str, ItemType)> = types.iter().map(|t| (t.key(), *t)).collect();
        library_named(&cats)
    }

    /// A new item of type `t` numbered `number`, in its type's category, with the data its
    /// type makes mandatory (a wire's cross-section and outside diameter).
    pub fn item(s: &mut Session, root: ObjectId, t: ItemType, number: &str) -> ObjectId {
        use crate::units::{Quantity, UnitGroup};
        let starters = if t == ItemType::Wire {
            vec![
                (
                    crate::harness_pins::CROSS_SECTION_KEY.to_string(),
                    Value::Quantity(Quantity::in_base(UnitGroup::Area, 1.0)),
                ),
                (
                    crate::harness_pins::OUTSIDE_DIAMETER_KEY.to_string(),
                    Value::Quantity(Quantity::in_base(UnitGroup::Length, 2.0)),
                ),
            ]
        } else {
            Vec::new()
        };
        let data = NewItem {
            number: number.into(),
            category: t.key().into(),
            starters,
            ..NewItem::default()
        };
        let (id, c) = new_item(&s.doc, root, t, &data).unwrap();
        s.commit("new", vec![c]).unwrap();
        id
    }
}

#[cfg(test)]
mod tests {
    use super::test_library::library_named;
    use super::*;
    use crate::command::Session;

    fn library() -> (Session, ObjectId) {
        library_named(&[
            ("Connectors", ItemType::Connector),
            ("Wires", ItemType::Wire),
        ])
    }

    #[test]
    fn each_type_offers_the_sections_of_the_matrix() {
        // HPRT-001 AC, row by row.
        let c = sections(ItemType::Connector);
        assert!(c.special && c.pins && c.window_3d == Avail::Required);
        assert_eq!(c.window_2d, Avail::Optional);
        let w = sections(ItemType::Wire);
        assert!(w.special && !w.pins);
        assert_eq!((w.window_3d, w.window_2d), (Avail::None, Avail::None));
        let motor = sections(ItemType::Motor);
        assert!(!motor.special && motor.pins);
        let clip = sections(ItemType::Clip);
        assert_eq!(
            (clip.window_3d, clip.window_2d),
            (Avail::Required, Avail::Required)
        );
        let t = sections(ItemType::WireTerminal);
        assert_eq!(
            (t.window_3d, t.window_2d),
            (Avail::Optional, Avail::Optional)
        );
        assert_eq!(sections(ItemType::CableTie).window_2d, Avail::Optional);
        assert!(sections(ItemType::CableDuct).special);
        let border = sections(ItemType::DrawingBorder);
        assert!(!border.manufacturing && border.window_2d == Avail::Required);
        let tool = sections(ItemType::Tool);
        assert!(!tool.special && tool.window_3d == Avail::None && tool.window_2d == Avail::None);
        // Every type is in exactly one wizard group.
        for t in ItemType::ALL {
            assert_eq!(
                GROUPS.iter().filter(|(_, ts)| ts.contains(t)).count(),
                1,
                "{t:?}"
            );
        }
    }

    #[test]
    fn a_new_item_needs_its_mandatory_data_and_gets_its_stamps() {
        // HPRT-002 AC: created through the wizard and in a category, refused without the
        // mandatory data.
        let (mut s, root) = library();
        let without = NewItem {
            number: "CON-1".into(),
            ..NewItem::default()
        };
        let (_, c) = new_item(&s.doc, root, ItemType::Connector, &without).unwrap();
        assert!(s.commit("new", vec![c]).is_err());
        let data = NewItem {
            category: "Connectors".into(),
            family: "Door".into(),
            ..without
        };
        let (id, c) = new_item(&s.doc, root, ItemType::Connector, &data).unwrap();
        s.commit("new", vec![c]).unwrap();
        let o = s.doc.get(id).unwrap();
        assert_eq!(hl::item_type(o), Some(ItemType::Connector));
        assert_eq!(o.text(parts::GROUP_KEY), "plugs");
        assert_eq!(status(o), Status::UnderAppraisal);
        // HPRT-005 AC: the creator is the login and the dates are set.
        assert_eq!(o.text(parts::CREATOR_KEY), "ada");
        assert_eq!(o.get(parts::CREATED_KEY), Some(&Value::DateTime(1000)));
        // A wire in the connector category is refused.
        let wire = NewItem {
            number: "W-1".into(),
            category: "Connectors".into(),
            ..NewItem::default()
        };
        let (_, c) = new_item(&s.doc, root, ItemType::Wire, &wire).unwrap();
        assert!(s.commit("new", vec![c]).is_err());
        // Clearing the category afterwards is refused too.
        assert!(
            s.commit(
                "clear",
                vec![Change::set(
                    id,
                    hl::CATEGORY_KEY,
                    Value::Text(String::new())
                )]
            )
            .is_err()
        );
        assert_eq!(families(&s.doc), vec!["Door".to_string()]);
    }

    #[test]
    fn erp_numbers_are_unique_per_slot_and_external_numbers_follow_their_rules() {
        let (mut s, root) = library();
        let mut ids = Vec::new();
        for n in ["A", "B"] {
            let data = NewItem {
                number: n.into(),
                category: "Connectors".into(),
                ..NewItem::default()
            };
            let (id, c) = new_item(&s.doc, root, ItemType::Connector, &data).unwrap();
            s.commit("new", vec![c]).unwrap();
            ids.push(id);
        }
        // HPRT-004 AC: two parts with ERP/PDM number 3 equal are refused.
        let erp = |id| Change::SetProp {
            id,
            key: parts::ERP_KEY.into(),
            slot: 3,
            value: Some(Value::Text("4711".into())),
        };
        s.commit("erp", vec![erp(ids[0])]).unwrap();
        assert!(s.commit("erp", vec![erp(ids[1])]).is_err());
        // External numbers.
        let row = |k, c: &str| new_external_number(ids[0], k, c, "N1").1;
        s.commit("rows", vec![row(NumberType::Supplier, "Acme")])
            .unwrap();
        s.commit("rows", vec![row(NumberType::Supplier, "Other")])
            .unwrap();
        assert!(
            s.commit("rows", vec![row(NumberType::Supplier, "acme")])
                .is_err()
        );
        s.commit("rows", vec![row(NumberType::Internal, "")])
            .unwrap();
        assert!(
            s.commit("rows", vec![row(NumberType::Internal, "")])
                .is_err()
        );
        assert_eq!(external_numbers(&s.doc, ids[0]).len(), 3);
        // Obsolete parts are struck through.
        s.commit(
            "status",
            vec![Change::set(
                ids[1],
                STATUS_KEY,
                Value::Text(Status::Obsolete.key().into()),
            )],
        )
        .unwrap();
        assert!(obsolete(s.doc.get(ids[1]).unwrap()));
        assert!(in_bill_of_materials(s.doc.get(ids[1]).unwrap()));
    }
}
