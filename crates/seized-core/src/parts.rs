//! Parts and parts databases (T5.1, ADR-0064; spec PART-001, PART-011, PART-012): a parts
//! database is a document of `part` objects, one per variant, and address records under a
//! `parts_database` root. The central database is its own file; a project keeps the parts it
//! uses under a `parts_database` object of its root. This module holds what both share:
//! identity, the checks run on save and the part-level values every variant of a part takes.

use std::collections::BTreeMap;

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::props::PropertyRegistry;
use crate::value::Value;

/// One part variant.
pub const CLASS: &str = "part";
/// The root of a parts database, or a project's store of the parts it uses.
pub const DATABASE_CLASS: &str = "parts_database";
/// A manufacturer, supplier or customer (PART-011), named by its unique short name.
pub const ADDRESS_CLASS: &str = "parts_address";

pub const NUMBER_KEY: &str = "part.part_number";
pub const VARIANT_KEY: &str = "part.variant";
pub const RECORD_TYPE_KEY: &str = "part.record_type";
pub const MANUFACTURER_KEY: &str = "part.manufacturer";
pub const SUPPLIER_KEY: &str = "part.supplier";
pub const DISCONTINUED_KEY: &str = "part.discontinued_part";
/// ERP/PDM numbers 1–10 and their descriptions (PART-012), slot = number.
pub const ERP_KEY: &str = "part.erp_pdm_number_n";
pub const ERP_DESCRIPTION_KEY: &str = "part.erp_pdm_number_n_description";
/// The global asset ID linking a part to external systems (NEWS-004): unique, so a copy
/// does not take it.
pub const ASSET_ID_KEY: &str = "part.global_asset_id";
pub const ERP_SLOTS: u16 = 10;
/// The product classification (FDEF-100…103), keys of [`crate::product_groups`].
pub const GENERIC_GROUP_KEY: &str = "part.generic_product_group";
pub const GROUP_KEY: &str = "part.product_group";
pub const SUBGROUP_KEY: &str = "part.product_subgroup";

/// An address's short name (unique), long name and kind.
pub const SHORT_NAME_KEY: &str = "address.short_name";
pub const LONG_NAME_KEY: &str = "address.long_name";
pub const ADDRESS_KIND_KEY: &str = "address.kind";

/// The longest part number kept (PART-011: the first 96 characters identify a part).
pub const NUMBER_LENGTH: usize = 96;
/// The longest variant.
pub const VARIANT_LENGTH: usize = 3;

crate::format::choice_enum!(
    /// What a part record is (PART-011).
    RecordType {
        Component = 0 => "Component",
        Assembly = 1 => "Assembly",
        Module = 2 => "Module",
        /// PART-026: a helper part, never ordered or listed on its own.
        Supplemental = 3 => "Supplemental part",
    }
);

/// The flag keeping a part out of the bill of materials (CAB-016: welded plugs).
pub const SUPPRESS_KEY: &str = "part.suppress_in_bill_of_materials";

/// Whether `part` is marked "suppress in bill of materials" (CAB-016): never listed in the
/// bill of materials, parts lists or manufacturing data, not even as a position.
pub fn suppressed(part: &Object) -> bool {
    matches!(part.get(SUPPRESS_KEY), Some(Value::Bool(true)))
}

/// Whether `part` is a supplemental part (PART-026): never listed, placed or chosen on its
/// own, only output as a position of a broken-up assembly or module that includes them.
pub fn is_supplemental(part: &Object) -> bool {
    part.get(RECORD_TYPE_KEY).and_then(Value::as_int) == Some(RecordType::Supplemental.code())
}

/// The database's unit system for import and export (PART-002), a property of its root.
pub const UNIT_SYSTEM_KEY: &str = "parts_db.unit_system";

crate::format::choice_enum!(
    /// The units parts are exchanged in (PART-002): stored values stay in mm and kg.
    UnitSystem {
        Metric = 0 => "Metric (mm, kg)",
        Imperial = 1 => "Imperial (inch, lb)",
    }
);

crate::format::choice_enum!(
    /// What an address record is (PART-011).
    AddressKind {
        ManufacturerSupplier = 0 => "Manufacturer / supplier",
        Customer = 1 => "Customer",
    }
);

/// The values every variant of a part shares (PART-011, PART-012): written to all of them
/// when one is saved. ERP/PDM numbers and their descriptions go with them, slot by slot.
pub const PART_LEVEL_KEYS: [&str; 9] = [
    RECORD_TYPE_KEY,
    MANUFACTURER_KEY,
    SUPPLIER_KEY,
    GENERIC_GROUP_KEY,
    GROUP_KEY,
    SUBGROUP_KEY,
    "part.type_number",
    ERP_KEY,
    ERP_DESCRIPTION_KEY,
];

/// A part's identity as stored: the part number trimmed and cut to its first 96 characters,
/// and the variant trimmed (PART-011). An empty number or a variant over 3 characters is
/// refused.
pub fn identity(number: &str, variant: &str) -> Result<(String, String), String> {
    let number: String = number.trim().chars().take(NUMBER_LENGTH).collect();
    if number.is_empty() {
        return Err("A part needs a part number".into());
    }
    let variant = variant.trim();
    if variant.chars().count() > VARIANT_LENGTH {
        return Err(format!(
            "A variant has at most {VARIANT_LENGTH} characters: {variant}"
        ));
    }
    Ok((number, variant.to_string()))
}

/// A part variant object seen as a part.
#[derive(Debug, Clone, Copy)]
pub struct Part<'a>(pub &'a Object);

impl<'a> Part<'a> {
    pub fn number(&self) -> &'a str {
        self.0.text(NUMBER_KEY)
    }

    pub fn variant(&self) -> &'a str {
        self.0.text(VARIANT_KEY)
    }

    /// The part number with its variant, as lists show it: `ABB.123 (2)`.
    pub fn label(&self) -> String {
        match self.variant() {
            "" => self.number().to_string(),
            v => format!("{} ({v})", self.number()),
        }
    }

    pub fn erp(&self, slot: u16) -> &'a str {
        self.0
            .props
            .get(ERP_KEY, slot)
            .and_then(Value::as_text)
            .unwrap_or("")
    }
}

/// The parts of `doc`, every variant, in their stored order.
pub fn parts(doc: &Document) -> impl Iterator<Item = &Object> {
    doc.of_class(CLASS)
}

/// The variant `variant` of part `number`.
pub fn find<'a>(doc: &'a Document, number: &str, variant: &str) -> Option<&'a Object> {
    let (number, variant) = identity(number, variant).ok()?;
    parts(doc).find(|o| Part(o).number() == number && Part(o).variant() == variant)
}

/// The variants of part `number`.
pub fn variants<'a>(doc: &'a Document, number: &str) -> Vec<&'a Object> {
    parts(doc).filter(|o| Part(o).number() == number).collect()
}

/// The part whose ERP/PDM number `slot` is `value` (PART-012: a part from an ERP/PDM column),
/// its first variant.
pub fn by_erp<'a>(doc: &'a Document, slot: u16, value: &str) -> Option<&'a Object> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    parts(doc)
        .filter(|o| Part(o).erp(slot) == value)
        .min_by(|a, b| Part(a).variant().cmp(Part(b).variant()))
}

/// The address with short name `short` (unique per database).
pub fn address<'a>(doc: &'a Document, short: &str) -> Option<&'a Object> {
    doc.of_class(ADDRESS_CLASS)
        .find(|o| o.text(SHORT_NAME_KEY) == short)
}

/// Why part `o` cannot be saved as it is (PART-011, PART-012, FDEF-103): its identity is
/// invalid or another part has it; an ERP/PDM number of it is another part's in the same
/// slot; its classification is not an allowed combination; its manufacturer or supplier is
/// no address of the database. Empty when it can.
pub fn check(doc: &Document, o: &Object) -> Vec<String> {
    let p = Part(o);
    let mut out = Vec::new();
    match identity(p.number(), p.variant()) {
        Err(e) => out.push(e),
        Ok((n, v)) => {
            if (n.as_str(), v.as_str()) != (p.number(), p.variant()) {
                out.push("The part number and variant are not stored trimmed".into());
            }
            if parts(doc).any(|x| x.id != o.id && Part(x).number() == n && Part(x).variant() == v) {
                out.push(format!("Part {} exists already", p.label()));
            }
        }
    }
    // PART-012: within one slot, a number belongs to one part (its variants share it).
    for slot in 1..=ERP_SLOTS {
        let erp = p.erp(slot);
        if erp.is_empty() {
            continue;
        }
        if let Some(other) =
            parts(doc).find(|x| Part(x).number() != p.number() && Part(x).erp(slot) == erp)
        {
            out.push(format!(
                "ERP/PDM number {slot} {erp} belongs to part {}",
                Part(other).label()
            ));
        }
    }
    let c = crate::product_groups::classification();
    if !c.accepts(
        o.text(GENERIC_GROUP_KEY),
        o.text(GROUP_KEY),
        o.text(SUBGROUP_KEY),
    ) {
        out.push("The product group and subgroup do not belong together".into());
    }
    for (key, what) in [
        (MANUFACTURER_KEY, "manufacturer"),
        (SUPPLIER_KEY, "supplier"),
    ] {
        let short = o.text(key);
        if !short.is_empty() && address(doc, short).is_none() {
            out.push(format!("No {what} with the short name {short}"));
        }
    }
    // ADR-0153: the harness library's category rules are part checks.
    out.extend(crate::harness_library::check_part(doc, o));
    // ADR-0154: a harness item's mandatory data and its external numbers.
    out.extend(crate::harness_part::check_part(doc, o));
    // ADR-0154: pins, wires and pin settings.
    if crate::harness_part::is_harness_item(o) {
        out.extend(crate::harness_pins::problems(doc, o));
    }
    out
}

/// The changes giving every other variant of part `id` its part-level values (PART-011,
/// PART-012): what was entered at one variant is the part's.
pub fn propagate(doc: &Document, id: ObjectId) -> Vec<Change> {
    let Some(o) = doc.get(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for other in variants(doc, Part(o).number())
        .into_iter()
        .filter(|x| x.id != id)
    {
        for key in PART_LEVEL_KEYS {
            let slots: Vec<u16> = if key == ERP_KEY || key == ERP_DESCRIPTION_KEY {
                (1..=ERP_SLOTS).collect()
            } else {
                vec![0]
            };
            for slot in slots {
                let want = o.props.get(key, slot);
                if other.props.get(key, slot) != want {
                    out.push(Change::SetProp {
                        id: other.id,
                        key: key.into(),
                        slot,
                        value: want.cloned(),
                    });
                }
            }
        }
    }
    out
}

/// Hand-written: when a part was last changed, seconds since the epoch (FUN-045, MD-008:
/// synchronization compares it). Set by [`Stamped`], read-only to users.
pub const MODIFIED_KEY: &str = "part.modification_date";

/// [`Rules`] plus the modification stamp of every part an edit touches, directly or through
/// its templates and rows (FUN-045): the rules of a parts database in use. `now` gives the
/// time; tests keep the plain [`Rules`], whose results do not depend on a clock.
pub struct Stamped {
    pub now: fn() -> i64,
    /// Who works, for the creator of a new part (HPRT-005).
    pub user: fn() -> String,
}

/// Hand-written: when a part was created, seconds since the epoch, and by whom (HPRT-005).
/// Set by [`Stamped`] on a part's insertion; the date is read-only, the creator editable.
pub const CREATED_KEY: &str = "part.creation_date";
pub const CREATOR_KEY: &str = "part.creator";

/// The operating system's login name, as the creator of new parts.
pub fn login_name() -> String {
    ["USERNAME", "USER", "LOGNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|n| !n.trim().is_empty()))
        .unwrap_or_default()
}

impl Stamped {
    /// Stamped with the system clock and the login name.
    pub fn system() -> Stamped {
        Stamped {
            now: || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64)
            },
            user: login_name,
        }
    }
}

impl crate::command::Rules for Stamped {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        let mut out = Rules.derive(doc, applied);
        let mut parts: Vec<ObjectId> = Vec::new();
        for c in applied {
            // The part itself, or the part a template or row belongs to.
            let mut id = Some(c.target());
            while let Some(i) = id {
                match doc.get(i) {
                    Some(o) if o.class == CLASS => {
                        if !parts.contains(&i) {
                            parts.push(i);
                        }
                        break;
                    }
                    Some(o) => id = o.parent,
                    None => break,
                }
            }
        }
        // A change carrying a part's stamp (synchronization copying a part with its last
        // change) keeps it.
        let stamped = |id: ObjectId| {
            applied.iter().any(|c| match c {
                Change::Insert(o) => o.id == id && o.get(MODIFIED_KEY).is_some(),
                Change::SetProp { id: i, key, .. } => *i == id && key == MODIFIED_KEY,
                _ => false,
            })
        };
        let now = (self.now)();
        // HPRT-005: a new part gets its creation date and creator, unless it brings them
        // (copied or synchronized parts keep theirs).
        for c in applied {
            if let Change::Insert(o) = c
                && o.class == CLASS
            {
                if o.get(CREATED_KEY).is_none() {
                    out.push(Change::set(o.id, CREATED_KEY, Value::DateTime(now)));
                }
                if o.text(CREATOR_KEY).is_empty() {
                    out.push(Change::set(o.id, CREATOR_KEY, Value::Text((self.user)())));
                }
            }
        }
        out.extend(
            parts
                .into_iter()
                .filter(|id| !stamped(*id))
                .map(|id| Change::set(id, MODIFIED_KEY, Value::DateTime(now))),
        );
        out
    }

    fn check(&self, doc: &Document, applied: &[Change]) -> Result<(), String> {
        Rules.check(doc, applied)
    }
}

/// The rules of a parts database document (ADR-0064): an edited part's part-level values go
/// to its other variants, and no edit may leave a part [`check`] refuses.
pub struct Rules;

/// The parts an edit touches, by id: the parts themselves, and the parts of the harness pins
/// changed below them (ADR-0154: a pin's checks are its part's).
fn touched_parts(doc: &Document, applied: &[Change]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for c in applied {
        let mut id = Some(c.target());
        while let Some(i) = id {
            match doc.get(i) {
                Some(o) if o.class == CLASS => {
                    if !out.contains(&i) {
                        out.push(i);
                    }
                    break;
                }
                Some(o) if o.class == crate::harness_pins::PIN_CLASS => id = o.parent,
                _ => break,
            }
        }
    }
    out
}

impl crate::command::Rules for Rules {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        // One edited variant per part gives the part its values.
        let mut numbers: Vec<&str> = Vec::new();
        let mut out = Vec::new();
        // PART-015, PART-016: the computed values of the parts touched, also through their
        // templates.
        let mut computed: Vec<ObjectId> = touched_parts(doc, applied);
        for c in applied {
            if let Some(t) = doc
                .get(c.target())
                .filter(|o| o.class == crate::function_template::CLASS)
                && let Some(p) = t.parent
                && !computed.contains(&p)
            {
                computed.push(p);
            }
        }
        for id in computed {
            out.extend(crate::part_data::derive(doc, id));
        }
        // HPRT-037: a wrap tape's overlap ratio and length follow each other.
        out.extend(crate::harness_special::derive(doc, applied));
        // HPRT-027: leading items' 2D end and clip points follow their 3D window.
        out.extend(crate::harness_points2d::derive(doc, applied));
        // HLIB-061: leaders and dimensions follow the key points they are fixed to.
        out.extend(crate::harness_window2d::derive(doc, applied));
        // HPRT-019: a wire's AWG follows its cross-section.
        for id in touched_parts(doc, applied) {
            if let Some(o) = doc.get(id) {
                out.extend(crate::harness_pins::derive_wire(o));
            }
        }
        for id in touched_parts(doc, applied) {
            let number = Part(doc.get(id).expect("touched")).number();
            if !numbers.contains(&number) {
                numbers.push(number);
                out.extend(propagate(doc, id));
            }
        }
        // PART-022: accessory rows show the record type of what they name; a row, a part or
        // a list changing can change it.
        let structure =
            |o: &Object| [CLASS, crate::part_structure::LIST_CLASS].contains(&o.class.as_str());
        let rows: Vec<ObjectId> = if applied
            .iter()
            .any(|c| doc.get(c.target()).is_some_and(structure))
        {
            doc.of_class(crate::part_structure::ACCESSORY_CLASS)
                .map(|o| o.id)
                .collect()
        } else {
            applied.iter().map(Change::target).collect()
        };
        out.extend(crate::part_structure::derive(doc, &rows));
        // NEWS-005: who names a part as replacement, when replacements or parts change.
        if applied.iter().any(|c| match c {
            Change::SetProp { key, .. } => key == REPLACEMENT_KEY || key == NUMBER_KEY,
            Change::Insert(o) => o.class == CLASS,
            Change::Remove(_) => true,
            _ => false,
        }) {
            out.extend(replaced_parts(doc));
        }
        out
    }

    fn check(&self, doc: &Document, applied: &[Change]) -> Result<(), String> {
        let mut errors: Vec<String> = touched_parts(doc, applied)
            .into_iter()
            .flat_map(|id| check(doc, doc.get(id).expect("touched")))
            .collect();
        // PART-028: patterns with names and unique point designations.
        let mut patterns: Vec<ObjectId> = Vec::new();
        for c in applied {
            let Some(o) = doc.get(c.target()) else {
                continue;
            };
            let p = match o.class.as_str() {
                crate::part_data::PATTERN_CLASS => Some(o.id),
                crate::part_data::POINT_CLASS => o.parent,
                _ => None,
            };
            if let Some(p) = p
                && !patterns.contains(&p)
            {
                patterns.push(p);
            }
        }
        for p in patterns {
            if let Some(o) = doc.get(p) {
                errors.extend(crate::part_data::check_pattern(doc, o));
            }
        }
        // PART-021: templates of exact definitions; one only at a mechanics part.
        let mut owners: Vec<ObjectId> = touched_parts(doc, applied);
        for c in applied {
            let Some(t) = doc
                .get(c.target())
                .filter(|o| o.class == crate::function_template::CLASS)
            else {
                continue;
            };
            errors.extend(crate::function_template::check(t));
            if let Some(p) = t.parent
                && !owners.contains(&p)
            {
                owners.push(p);
            }
        }
        for p in owners {
            if doc
                .get(p)
                .is_some_and(crate::function_template::is_mechanics)
                && crate::function_template::templates(doc, p).len() > 1
            {
                errors.push("A mechanics part has exactly one function template".into());
            }
        }
        // ADR-0071: accessories and positions of the parts touched, directly or through a
        // row; the names of accessory lists and placements.
        let mut structured: Vec<ObjectId> = touched_parts(doc, applied);
        for c in applied {
            let Some(o) = doc.get(c.target()) else {
                continue;
            };
            match o.class.as_str() {
                crate::part_structure::ACCESSORY_CLASS | crate::part_structure::POSITION_CLASS => {
                    if let Some(p) = o.parent
                        && !structured.contains(&p)
                    {
                        structured.push(p);
                    }
                }
                crate::part_structure::LIST_CLASS | crate::part_structure::PLACEMENT_CLASS => {
                    errors.extend(crate::part_structure::check_record(doc, o));
                }
                _ => {}
            }
        }
        for id in structured {
            if let Some(o) = doc.get(id).filter(|o| o.class == CLASS) {
                errors.extend(crate::part_structure::check_part(doc, o));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}

/// A new part variant under database `root` (PART-008): checked identity, record type
/// component.
pub fn new_part(
    doc: &Document,
    root: ObjectId,
    number: &str,
    variant: &str,
) -> Result<(ObjectId, Change), String> {
    let (number, variant) = identity(number, variant)?;
    if find(doc, &number, &variant).is_some() {
        return Err(format!("Part {number} ({variant}) exists already"));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(root);
    o.props.insert_raw(NUMBER_KEY, 0, Value::Text(number));
    o.props.insert_raw(VARIANT_KEY, 0, Value::Text(variant));
    o.props
        .insert_raw(RECORD_TYPE_KEY, 0, Value::Int(RecordType::Component.code()));
    // A new variant of an existing part takes the part's values.
    let siblings = parts(doc).find(|x| Part(x).number() == o.text(NUMBER_KEY));
    if let Some(s) = siblings {
        for key in PART_LEVEL_KEYS {
            let values: Vec<(u16, Value)> = s
                .props
                .iter()
                .filter(|(k, _, _)| *k == key)
                .map(|(_, slot, v)| (slot, v.clone()))
                .collect();
            for (slot, v) in values {
                o.props.insert_raw(key, slot, v);
            }
        }
    }
    Ok((o.id, Change::Insert(o)))
}

/// A new address under database `root` (PART-011), its short name unique.
pub fn new_address(
    doc: &Document,
    root: ObjectId,
    kind: AddressKind,
    short: &str,
    long: &str,
) -> Result<(ObjectId, Change), String> {
    let short = short.trim();
    if short.is_empty() {
        return Err("An address needs a short name".into());
    }
    if address(doc, short).is_some() {
        return Err(format!("The short name {short} is taken"));
    }
    let mut o = Object::new(ADDRESS_CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(SHORT_NAME_KEY, 0, Value::Text(short.into()));
    o.props
        .insert_raw(LONG_NAME_KEY, 0, Value::Text(long.trim().into()));
    o.props
        .insert_raw(ADDRESS_KIND_KEY, 0, Value::Int(kind.code()));
    Ok((o.id, Change::Insert(o)))
}

/// The first `{stem}({n})`, n from 1, that is no part's number (PART-008: `New(1)`, PART-009:
/// a copy of `P` is `P(1)`), skipping `taken` too.
pub fn next_number(doc: &Document, stem: &str, taken: &[String]) -> String {
    (1..)
        .map(|n| format!("{stem}({n})"))
        .find(|c| !taken.contains(c) && parts(doc).all(|o| Part(o).number() != c))
        .expect("an unused number")
}

/// The first `New_{n}`, n from 1, that is no address's short name (PART-008).
pub fn next_short_name(doc: &Document) -> String {
    (1..)
        .map(|n| format!("New_{n}"))
        .find(|c| address(doc, c).is_none())
        .expect("an unused short name")
}

/// Whether some part names address `short` as its manufacturer or supplier.
pub fn address_in_use(doc: &Document, short: &str) -> bool {
    parts(doc).any(|o| o.text(MANUFACTURER_KEY) == short || o.text(SUPPLIER_KEY) == short)
}

/// Copies of part variants `ids` under `root` (PART-009): the variants of each part number
/// become a new part `<number>(n)` with exactly those variants; ERP/PDM numbers and the
/// global asset ID (NEWS-004) stay behind, as they are unique; `set` gives every copy those values (the target level of the tree).
/// Returns the new numbers and the changes.
pub fn copy_parts(
    doc: &Document,
    root: ObjectId,
    ids: &[ObjectId],
    set: &[(String, Option<Value>)],
) -> Result<(Vec<String>, Vec<Change>), String> {
    let mut numbers: Vec<(String, String)> = Vec::new();
    let mut changes = Vec::new();
    for id in ids {
        let o = doc
            .get(*id)
            .filter(|o| o.class == CLASS)
            .ok_or("Copy parts only")?;
        let from = Part(o).number().to_string();
        let to = match numbers.iter().find(|(f, _)| *f == from) {
            Some((_, t)) => t.clone(),
            None => {
                let taken: Vec<String> = numbers.iter().map(|(_, t)| t.clone()).collect();
                let t = next_number(doc, &from, &taken);
                identity(&t, "")?;
                numbers.push((from, t.clone()));
                t
            }
        };
        let mut c = Object::new(CLASS);
        c.parent = Some(root);
        for (k, slot, v) in o.props.iter() {
            if k != ERP_KEY && k != ASSET_ID_KEY && !is_mark(k) {
                c.props.insert_raw(k, slot, v.clone());
            }
        }
        c.props.insert_raw(NUMBER_KEY, 0, Value::Text(to));
        for (k, v) in set {
            match v {
                Some(v) => {
                    c.props.insert_raw(k, 0, v.clone());
                }
                None => {
                    c.props.remove(k, 0);
                }
            }
        }
        let copy = c.id;
        changes.push(Change::Insert(c));
        changes.extend(crate::function_template::copy_to(doc, o.id, copy, true));
        // ADR-0071: its accessories and positions too.
        for rows in [
            crate::part_structure::ACCESSORIES,
            crate::part_structure::POSITIONS,
        ] {
            changes.extend(rows.copy_to(doc, o.id, copy, true));
        }
    }
    Ok((numbers.into_iter().map(|(_, t)| t).collect(), changes))
}

crate::format::choice_enum!(
    /// The data portions Paste data replaces at its targets (PART-009). Safety-related values
    /// join with the task that stores them.
    Portion {
        Technical = 0 => "Technical data",
        Plc = 1 => "PLC data",
        Templates = 2 => "Function templates",
        UserDefined = 3 => "User-defined properties",
        Accessories = 4 => "Accessories",
        Positions = 5 => "Assembly / module",
    }
);

impl Portion {
    /// The property categories of the portion.
    fn categories(self) -> &'static [&'static str] {
        match self {
            Portion::Technical => &[
                "Electrical ratings and supply",
                "Fluid power, process, mechanical and measuring data",
                "Cables, conductors, plugs and terminals",
                "Enclosure geometry, busbars and thermal management",
                "Building-automation and bus capabilities",
                "Construction, operation and miscellaneous attributes",
                "Mounting data, dimensions and graphics",
            ],
            Portion::Plc => &["PLC and automation device data"],
            Portion::Templates
            | Portion::UserDefined
            | Portion::Accessories
            | Portion::Positions => &[],
        }
    }

    /// The rows of the portion, for those held as rows (ADR-0071).
    fn rows(self) -> Option<crate::part_structure::Rows> {
        match self {
            Portion::Accessories => Some(crate::part_structure::ACCESSORIES),
            Portion::Positions => Some(crate::part_structure::POSITIONS),
            _ => None,
        }
    }

    /// Whether key `k` belongs to the portion: by category, or as a part property of the
    /// database (ADR-0032).
    fn holds(self, doc: &Document, reg: &PropertyRegistry, k: &str) -> bool {
        if self == Portion::UserDefined {
            return crate::user_properties::find(doc, k).is_some_and(|p| p.is_part_property());
        }
        reg.get(CLASS, k)
            .is_some_and(|d| self.categories().contains(&d.category.as_str()))
    }

    /// Whether part `o` has data of this portion (PART-009: absent portions are greyed).
    pub fn present(self, doc: &Document, reg: &PropertyRegistry, o: &Object) -> bool {
        if self == Portion::Templates {
            return !crate::function_template::templates(doc, o.id).is_empty();
        }
        if let Some(rows) = self.rows() {
            return !rows.of(doc, o.id).is_empty();
        }
        o.props.iter().any(|(k, _, _)| self.holds(doc, reg, k))
    }
}

/// Paste data (PART-009): at each target, the values of `portions` deleted, then replaced by
/// the source's; function templates appended below the target's own when `keep_templates`.
pub fn paste_data(
    doc: &Document,
    reg: &PropertyRegistry,
    source: ObjectId,
    targets: &[ObjectId],
    portions: &[Portion],
    keep_templates: bool,
) -> Vec<Change> {
    let Some(src) = doc.get(source) else {
        return Vec::new();
    };
    let in_portions = |k: &str| portions.iter().any(|p| p.holds(doc, reg, k));
    let mut out = Vec::new();
    for t in targets.iter().filter(|t| **t != source) {
        let Some(target) = doc.get(*t) else { continue };
        if portions.contains(&Portion::Templates) {
            out.extend(crate::function_template::copy_to(
                doc,
                source,
                *t,
                keep_templates,
            ));
        }
        // Rows replace the target's (ADR-0071).
        for rows in portions.iter().filter_map(|p| p.rows()) {
            out.extend(rows.copy_to(doc, source, *t, false));
        }
        for (k, slot, _) in target.props.iter().filter(|(k, _, _)| in_portions(k)) {
            if src.props.get(k, slot).is_none() {
                out.push(Change::SetProp {
                    id: *t,
                    key: k.into(),
                    slot,
                    value: None,
                });
            }
        }
        for (k, slot, v) in src.props.iter().filter(|(k, _, _)| in_portions(k)) {
            if target.props.get(k, slot) != Some(v) {
                out.push(Change::SetProp {
                    id: *t,
                    key: k.into(),
                    slot,
                    value: Some(v.clone()),
                });
            }
        }
    }
    out
}

/// Deleting records `ids` (PART-005): parts with their function templates, patterns with
/// their points; an address a
/// part names as manufacturer or supplier is refused.
pub fn delete(doc: &Document, ids: &[ObjectId]) -> Result<Vec<Change>, String> {
    let mut out = Vec::new();
    for id in ids {
        let Some(o) = doc.get(*id) else { continue };
        if o.class == ADDRESS_CLASS && address_in_use(doc, o.text(SHORT_NAME_KEY)) {
            return Err(format!(
                "{} is the manufacturer or supplier of parts",
                o.text(SHORT_NAME_KEY)
            ));
        }
        // A part's templates, a pattern's points: everything under the record goes with it.
        out.extend(crate::command::remove_subtree(doc, *id));
    }
    Ok(out)
}

/// Whether two parts have the same product grouping (PART-009: Paste data warns otherwise).
pub fn same_product_group(a: &Object, b: &Object) -> bool {
    [GENERIC_GROUP_KEY, GROUP_KEY, SUBGROUP_KEY]
        .iter()
        .all(|k| a.text(k) == b.text(k))
}

/// A new, empty parts database document's root (PART-002).
pub fn new_database(name: &str) -> Object {
    let mut o = Object::new(DATABASE_CLASS);
    o.props
        .insert_raw("parts_db.database_name", 0, Value::Text(name.into()));
    o
}

/// The company's write-protected part properties (PART-033), one key per line: greyed in
/// the editor and refused there, still changed by import.
pub const PROTECTED_SETTING: &str = "company.parts.protected_properties";

/// The protected keys of setting text `text` (PART-033).
pub fn protected(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(String::from)
        .collect()
}

/// The setting text holding `keys` (PART-033).
pub fn protected_text(keys: &[String]) -> String {
    keys.join("\n")
}

/// Whether property `key` of a part in `doc` is write-protected in the user interface
/// (PART-033): listed in `protected`, or a user-defined property marked so.
pub fn is_write_protected(doc: &Document, protected: &[String], key: &str) -> bool {
    protected.iter().any(|k| k == key)
        || crate::user_properties::find(doc, key).is_some_and(|p| p.write_protected)
}

/// The protection configuration as an element tree, for its XML file (PART-033).
pub fn protected_element(keys: &[String]) -> crate::parts_exchange::Element {
    let mut root = crate::parts_exchange::Element::new("ProtectedProperties");
    for k in keys {
        let mut e = crate::parts_exchange::Element::new("Property");
        e.attrs.push(("key".into(), k.clone()));
        root.children.push(e);
    }
    root
}

/// The keys of a protection configuration read back (PART-033).
pub fn protected_from_element(e: &crate::parts_exchange::Element) -> Result<Vec<String>, String> {
    if e.name != "ProtectedProperties" {
        return Err("not a property protection configuration".into());
    }
    Ok(e.children
        .iter()
        .filter(|c| c.name == "Property")
        .filter_map(|c| c.attrs.iter().find(|(k, _)| k == "key"))
        .map(|(_, v)| v.clone())
        .collect())
}

/// The parts database a part was created in (NEWS-005), directory and name.
pub const ORIGIN_KEY: &str = "part.origin_database";
/// The user setting that fills [`ORIGIN_KEY`] on new parts (NEWS-005).
pub const SET_ORIGIN_SETTING: &str = "user.parts.set_origin_database";

/// The replacement part number a part names (PDAT-028).
pub const REPLACEMENT_KEY: &str = "part.replacement_part_number";
/// NEWS-005: read-only, the part numbers naming this part as their replacement.
pub const REPLACED_PARTS_KEY: &str = "part.replacement_part_replaced_parts";

/// NEWS-005: read-only, the company's insert center tags of the part.
pub const TAGS_KEY: &str = "part.tags";
/// NEWS-005: read-only, whether the part is one of the user's favorites.
pub const FAVORITE_KEY: &str = "part.favorite";

/// Whether property `key` is what the insert center keeps of a part, not the part's own data.
pub(crate) fn is_mark(key: &str) -> bool {
    key == TAGS_KEY || key == FAVORITE_KEY
}

/// Shows on the parts of `doc` the tags of `tags` and which are favorites (their
/// [`part_key`](crate::tags::part_key)s), so that lists and filters read them as properties
/// (NEWS-005). They are the company's and the user's data, not the database's, so they are put
/// on the loaded document without a change to store.
pub fn mark(
    doc: &mut Document,
    tags: &crate::tags::Tags,
    favorites: &std::collections::BTreeSet<String>,
) {
    let marks: Vec<(ObjectId, String, bool)> = parts(doc)
        .map(|o| {
            let key = crate::tags::part_key(Part(o).number(), Part(o).variant());
            (
                o.id,
                tags.of_object(&key).join(", "),
                favorites.contains(&key),
            )
        })
        .filter(|(id, tags, favorite)| {
            let o = doc.get(*id).expect("listed above");
            o.text(TAGS_KEY) != tags || o.get(FAVORITE_KEY) != Some(&Value::Bool(*favorite))
        })
        .collect();
    for (id, tags, favorite) in marks {
        let props = &mut doc.get_mut(id).expect("listed above").props;
        props.remove(TAGS_KEY, 0);
        if !tags.is_empty() {
            props.insert_raw(TAGS_KEY, 0, Value::Text(tags));
        }
        props.insert_raw(FAVORITE_KEY, 0, Value::Bool(favorite));
    }
}

/// The changes making every part's replaced-parts list (NEWS-005) the numbers of the parts
/// that name it as replacement, comma separated, sorted.
pub fn replaced_parts(doc: &Document) -> Vec<Change> {
    let mut naming: BTreeMap<&str, std::collections::BTreeSet<&str>> = BTreeMap::new();
    for o in parts(doc) {
        let r = o.text(REPLACEMENT_KEY).trim();
        if !r.is_empty() {
            naming.entry(r).or_default().insert(Part(o).number());
        }
    }
    parts(doc)
        .filter_map(|o| {
            let want = naming
                .get(Part(o).number())
                .map(|s| s.iter().copied().collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            (o.text(REPLACED_PARTS_KEY) != want).then(|| Change::SetProp {
                id: o.id,
                key: REPLACED_PARTS_KEY.into(),
                slot: 0,
                value: (!want.is_empty()).then_some(Value::Text(want)),
            })
        })
        .collect()
}

/// What a parts database holds by name (NEWS-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    Part,
    Address,
    AccessoryList,
    AccessoryPlacement,
    ConnectionPointPattern,
    DrillingPattern,
}

impl Record {
    const ALL: [Record; 6] = [
        Record::Part,
        Record::Address,
        Record::AccessoryList,
        Record::AccessoryPlacement,
        Record::ConnectionPointPattern,
        Record::DrillingPattern,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Record::Part => "Part",
            Record::Address => "Address",
            Record::AccessoryList => "Accessory list",
            Record::AccessoryPlacement => "Accessory placement",
            Record::ConnectionPointPattern => "Connection point pattern",
            Record::DrillingPattern => "Drilling pattern",
        }
    }

    /// The class of the records and the property each is known by.
    fn keys(self) -> (&'static str, &'static str) {
        use crate::{drilling, part_data, part_structure};
        match self {
            Record::Part => (CLASS, NUMBER_KEY),
            Record::Address => (ADDRESS_CLASS, SHORT_NAME_KEY),
            Record::AccessoryList => (part_structure::LIST_CLASS, part_structure::LIST_NAME_KEY),
            Record::AccessoryPlacement => (
                part_structure::PLACEMENT_CLASS,
                part_structure::PLACEMENT_NAME_KEY,
            ),
            Record::ConnectionPointPattern => {
                (part_data::PATTERN_CLASS, part_data::PATTERN_NAME_KEY)
            }
            Record::DrillingPattern => (drilling::PATTERN_CLASS, drilling::NAME_KEY),
        }
    }
}

/// What the check after an abnormal end finds in a parts database (NEWS-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Damage {
    /// A record without the number or name it is known by.
    Empty(ObjectId, Record),
    /// A number and variant, or a name, stored again: the later record.
    Duplicate(ObjectId, Record, String),
}

impl Damage {
    pub fn id(&self) -> ObjectId {
        match self {
            Damage::Empty(id, _) | Damage::Duplicate(id, _, _) => *id,
        }
    }
}

/// Checks the records of `doc` for the damage an abnormal end leaves (NEWS-002): empty and
/// duplicate entries, the first of each kept.
pub fn integrity(doc: &Document) -> Vec<Damage> {
    let mut out = Vec::new();
    for record in Record::ALL {
        let (class, key) = record.keys();
        let mut seen = std::collections::BTreeSet::new();
        let mut list: Vec<&Object> = doc.of_class(class).collect();
        list.sort_by_key(|o| o.id);
        for o in list {
            let name = o.text(key);
            let label = match record {
                Record::Part => Part(o).label(),
                _ => name.to_string(),
            };
            if name.trim().is_empty() {
                out.push(Damage::Empty(o.id, record));
            } else if !seen.insert((name, o.text(VARIANT_KEY))) {
                out.push(Damage::Duplicate(o.id, record, label));
            }
        }
    }
    out
}

/// Repairs `damage` (NEWS-002): the empty and duplicate records go.
pub fn repair(damage: &[Damage]) -> Vec<Change> {
    damage.iter().map(|d| Change::Remove(d.id())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn db() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = new_database("Test");
        let id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn part(s: &mut Session, root: ObjectId, n: &str, v: &str) -> ObjectId {
        let (id, c) = new_part(&s.doc, root, n, v).unwrap();
        s.commit("part", vec![c]).unwrap();
        id
    }

    #[test]
    fn identity_is_the_first_96_characters_and_a_short_variant() {
        // PART-011.
        let long = "P".repeat(120);
        assert_eq!(identity(&long, "").unwrap().0.len(), 96);
        assert_eq!(
            identity("  ABB.1  ", " 2 ").unwrap(),
            ("ABB.1".into(), "2".into())
        );
        assert!(identity("ABB.1", "1234").is_err());
        assert!(identity("  ", "").is_err());
    }

    #[test]
    fn an_existing_part_number_and_variant_is_refused() {
        // PART-011 acceptance: entering an existing part number and variant refuses saving.
        let (mut s, root) = db();
        let a = part(&mut s, root, "SIE.3RT2015", "");
        assert!(new_part(&s.doc, root, "SIE.3RT2015", "").is_err());
        let b = part(&mut s, root, "SIE.3RT2015", "1");
        assert!(check(&s.doc, s.doc.get(b).unwrap()).is_empty());
        s.commit(
            "same",
            vec![Change::set(b, VARIANT_KEY, Value::Text(String::new()))],
        )
        .unwrap();
        let errors = check(&s.doc, s.doc.get(b).unwrap());
        assert!(
            errors.iter().any(|e| e.contains("exists already")),
            "{errors:?}"
        );
        assert!(
            !check(&s.doc, s.doc.get(a).unwrap()).is_empty(),
            "both clash"
        );
    }

    #[test]
    fn erp_numbers_are_unique_per_slot_and_shared_by_variants() {
        // PART-012 acceptance: an ERP number another part uses is refused; the variants of a
        // part share theirs.
        let (mut s, root) = db();
        let a = part(&mut s, root, "A", "");
        let a1 = part(&mut s, root, "A", "1");
        let b = part(&mut s, root, "B", "");
        let erp = |id, slot, v: &str| Change::SetProp {
            id,
            key: ERP_KEY.into(),
            slot,
            value: Some(Value::Text(v.into())),
        };
        s.commit("erp", vec![erp(a, 1, "4711")]).unwrap();
        let c = propagate(&s.doc, a);
        s.commit("propagate", c).unwrap();
        assert_eq!(
            Part(s.doc.get(a1).unwrap()).erp(1),
            "4711",
            "the variant takes it"
        );
        assert!(
            check(&s.doc, s.doc.get(a1).unwrap()).is_empty(),
            "its own part's"
        );
        s.commit("clash", vec![erp(b, 1, "4711")]).unwrap();
        let errors = check(&s.doc, s.doc.get(b).unwrap());
        assert!(errors.iter().any(|e| e.contains("4711")), "{errors:?}");
        // Another slot of the same value is another number property.
        s.commit("other slot", vec![erp(b, 1, ""), erp(b, 2, "4711")])
            .unwrap();
        assert!(check(&s.doc, s.doc.get(b).unwrap()).is_empty());
    }

    #[test]
    fn addresses_and_classification_are_checked() {
        let (mut s, root) = db();
        let (_, c) = new_address(
            &s.doc,
            root,
            AddressKind::ManufacturerSupplier,
            "SIE",
            "Siemens",
        )
        .unwrap();
        s.commit("address", vec![c]).unwrap();
        assert!(new_address(&s.doc, root, AddressKind::Customer, "SIE", "").is_err());
        let p = part(&mut s, root, "SIE.1", "");
        let set = |k: &str, v: &str| Change::set(p, k, Value::Text(v.into()));
        s.commit(
            "data",
            vec![
                set(MANUFACTURER_KEY, "SIE"),
                set(GENERIC_GROUP_KEY, "electrical_engineering"),
                set(GROUP_KEY, "relays_contactors"),
                set(SUBGROUP_KEY, "contactors"),
            ],
        )
        .unwrap();
        assert!(check(&s.doc, s.doc.get(p).unwrap()).is_empty());
        s.commit(
            "wrong",
            vec![set(SUPPLIER_KEY, "XYZ"), set(SUBGROUP_KEY, "terminal")],
        )
        .unwrap();
        assert_eq!(check(&s.doc, s.doc.get(p).unwrap()).len(), 2);
    }

    #[test]
    fn a_database_session_propagates_and_refuses_by_its_rules() {
        // ADR-0064: an edit at one variant reaches the others in the same undo step; an edit
        // leaving a duplicate identity is rolled back.
        let mut s =
            Session::new(Document::new(), PropertyRegistry::standard()).with_rules(Box::new(Rules));
        let root = new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let a = part(&mut s, root_id, "P", "");
        let b = part(&mut s, root_id, "P", "1");
        s.commit(
            "type",
            vec![Change::set(b, "part.type_number", Value::Text("T1".into()))],
        )
        .unwrap();
        assert_eq!(s.doc.get(a).unwrap().text("part.type_number"), "T1");
        s.undo().unwrap();
        assert_eq!(s.doc.get(a).unwrap().text("part.type_number"), "");
        let err = s
            .commit(
                "dup",
                vec![Change::set(b, VARIANT_KEY, Value::Text("".into()))],
            )
            .unwrap_err();
        assert!(err.to_string().contains("exists already"), "{err}");
        assert_eq!(Part(s.doc.get(b).unwrap()).variant(), "1", "rolled back");
    }

    #[test]
    fn new_records_take_running_names() {
        // PART-008: New(n) for parts, <number>(n) from a part, New_n for addresses.
        let (mut s, root) = db();
        assert_eq!(next_number(&s.doc, "New", &[]), "New(1)");
        part(&mut s, root, "New(1)", "");
        assert_eq!(next_number(&s.doc, "New", &[]), "New(2)");
        assert_eq!(next_number(&s.doc, "New", &["New(2)".into()]), "New(3)");
        assert_eq!(next_short_name(&s.doc), "New_1");
        let (_, c) = new_address(&s.doc, root, AddressKind::Customer, "New_1", "").unwrap();
        s.commit("a", vec![c]).unwrap();
        assert_eq!(next_short_name(&s.doc), "New_2");
    }

    #[test]
    fn copying_parts_keeps_the_variants_chosen_and_drops_erp_numbers() {
        // PART-009: a copied part node copies all its variants as <original>(1); chosen
        // variants only those; ERP/PDM numbers are not copied.
        let (mut s, root) = db();
        let a = part(&mut s, root, "P", "");
        let b = part(&mut s, root, "P", "1");
        let c = part(&mut s, root, "P", "2");
        s.commit(
            "erp",
            vec![
                Change::SetProp {
                    id: a,
                    key: ERP_KEY.into(),
                    slot: 1,
                    value: Some(Value::Text("4711".into())),
                },
                Change::set(a, ASSET_ID_KEY, Value::Text("https://aas.example/P".into())),
            ],
        )
        .unwrap();
        let group = (GROUP_KEY.to_string(), Some(Value::Text("terminals".into())));
        let (numbers, changes) = copy_parts(&s.doc, root, &[a, b], &[group]).unwrap();
        assert_eq!(numbers, ["P(1)"]);
        s.commit("paste", changes).unwrap();
        let copies = variants(&s.doc, "P(1)");
        assert_eq!(copies.len(), 2, "exactly the chosen variants");
        assert!(copies.iter().all(|o| Part(o).erp(1).is_empty()));
        // NEWS-004 AC: the copy's global asset ID is empty.
        assert!(copies.iter().all(|o| o.text(ASSET_ID_KEY).is_empty()));
        assert!(copies.iter().all(|o| o.text(GROUP_KEY) == "terminals"));
        let (numbers, _) = copy_parts(&s.doc, root, &[c], &[]).unwrap();
        assert_eq!(numbers, ["P(2)"]);
    }

    #[test]
    fn paste_data_replaces_only_the_chosen_portion() {
        // PART-009 acceptance: with one portion chosen, the target's other data is unchanged;
        // the portion's values are deleted at the target, then replaced.
        let (mut s, root) = db();
        let reg = PropertyRegistry::standard();
        let tech = reg
            .class(CLASS)
            .find(|d| {
                d.category == "Electrical ratings and supply"
                    && d.value_type == crate::value::ValueType::Text
            })
            .map(|d| d.key.clone())
            .expect("an electrical text property");
        let tech2 = reg
            .class(CLASS)
            .filter(|d| {
                d.category == "Electrical ratings and supply"
                    && d.value_type == crate::value::ValueType::Text
            })
            .nth(1)
            .map(|d| d.key.clone())
            .unwrap();
        let plc = reg
            .class(CLASS)
            .find(|d| {
                d.category == "PLC and automation device data"
                    && d.value_type == crate::value::ValueType::Text
            })
            .map(|d| d.key.clone())
            .unwrap();
        let src = part(&mut s, root, "S", "");
        let dst = part(&mut s, root, "D", "");
        let t = |id, k: &str, v: &str| Change::set(id, k, Value::Text(v.into()));
        s.commit(
            "data",
            vec![
                t(src, &tech, "400 V"),
                t(dst, &tech2, "old"),
                t(dst, &plc, "keep"),
            ],
        )
        .unwrap();
        assert!(Portion::Technical.present(&s.doc, &reg, s.doc.get(src).unwrap()));
        assert!(!Portion::Plc.present(&s.doc, &reg, s.doc.get(src).unwrap()));
        let changes = paste_data(&s.doc, &reg, src, &[dst], &[Portion::Technical], false);
        s.commit("paste data", changes).unwrap();
        let d = s.doc.get(dst).unwrap();
        assert_eq!(d.text(&tech), "400 V");
        assert_eq!(d.text(&tech2), "", "deleted, then replaced");
        assert_eq!(d.text(&plc), "keep", "another portion stays");
        assert_eq!(Part(d).number(), "D");
    }

    #[test]
    fn a_damaged_database_is_found_and_repaired() {
        // NEWS-002 AC: duplicate part numbers are listed and removed on repair; the first
        // record of each stays.
        let (mut s, root) = db();
        let a = part(&mut s, root, "A", "");
        let mut dup = Object::new(CLASS);
        dup.parent = Some(root);
        dup.props.insert_raw(NUMBER_KEY, 0, Value::Text("A".into()));
        let dup_id = dup.id;
        let mut empty = Object::new(CLASS);
        empty.parent = Some(root);
        let empty_id = empty.id;
        s.commit_system("damage", vec![Change::Insert(dup), Change::Insert(empty)])
            .unwrap();
        let found = integrity(&s.doc);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.contains(&Damage::Empty(empty_id, Record::Part)));
        let kept = if found.iter().any(|d| d.id() == a) {
            dup_id
        } else {
            a
        };
        s.commit("repair", repair(&found)).unwrap();
        assert!(integrity(&s.doc).is_empty());
        assert!(s.doc.get(kept).is_some());
        assert_eq!(variants(&s.doc, "A").len(), 1);
    }

    #[test]
    fn a_part_lists_the_parts_it_replaces() {
        // NEWS-005 AC: B names A as replacement: A's replaced parts show B.
        let (s, root) = db();
        let mut s = s.with_rules(Box::new(Rules));
        let a = part(&mut s, root, "A", "");
        let b = part(&mut s, root, "B", "");
        s.commit(
            "replace",
            vec![Change::set(b, REPLACEMENT_KEY, Value::Text("A".into()))],
        )
        .unwrap();
        assert_eq!(s.doc.get(a).unwrap().text(REPLACED_PARTS_KEY), "B");
        let c = part(&mut s, root, "C", "");
        s.commit(
            "another",
            vec![Change::set(c, REPLACEMENT_KEY, Value::Text("A".into()))],
        )
        .unwrap();
        assert_eq!(s.doc.get(a).unwrap().text(REPLACED_PARTS_KEY), "B, C");
        s.commit("gone", vec![Change::Remove(b)]).unwrap();
        assert_eq!(s.doc.get(a).unwrap().text(REPLACED_PARTS_KEY), "C");
    }

    #[test]
    fn tags_and_favorites_show_as_properties_and_are_not_copied() {
        // NEWS-005.
        let (mut s, root) = db();
        let a = part(&mut s, root, "A", "1");
        let b = part(&mut s, root, "B", "1");
        let key = crate::tags::part_key("A", "1");
        let mut tags = crate::tags::Tags::default();
        tags.assign("Motor", &key, 1, "me").unwrap();
        tags.assign("Drive", &key, 1, "me").unwrap();
        mark(&mut s.doc, &tags, &[key].into());
        assert_eq!(s.doc.get(a).unwrap().text(TAGS_KEY), "Drive, Motor");
        let favorite = |s: &Session, id| s.doc.get(id).unwrap().get(FAVORITE_KEY).cloned();
        assert_eq!(favorite(&s, a), Some(Value::Bool(true)));
        assert_eq!(favorite(&s, b), Some(Value::Bool(false)));
        let (_, changes) = copy_parts(&s.doc, root, &[a], &[]).unwrap();
        let Change::Insert(copy) = &changes[0] else {
            panic!("the copy");
        };
        assert!(copy.get(TAGS_KEY).is_none() && copy.get(FAVORITE_KEY).is_none());
        // Taken away again.
        mark(&mut s.doc, &Default::default(), &Default::default());
        assert!(s.doc.get(a).unwrap().get(TAGS_KEY).is_none());
    }

    #[test]
    fn the_check_after_an_abnormal_end_covers_every_kind_of_record() {
        // NEWS-002: empty and duplicate entries, of parts and of all other named records.
        let (s, root) = db();
        let mut doc = s.doc.clone();
        for record in Record::ALL {
            let (class, key) = record.keys();
            for name in ["X", "X", "Y", ""] {
                let mut o = Object::new(class);
                o.parent = Some(root);
                o.props.insert_raw(key, 0, Value::Text(name.into()));
                doc.insert(o);
            }
        }
        let found = integrity(&doc);
        for record in Record::ALL {
            let empty = found
                .iter()
                .filter(|d| matches!(d, Damage::Empty(_, r) if *r == record));
            let twice = found
                .iter()
                .filter(|d| matches!(d, Damage::Duplicate(_, r, n) if *r == record && n == "X"));
            assert_eq!((empty.count(), twice.count()), (1, 1), "{record:?}");
        }
        for c in repair(&found) {
            doc.remove(c.target());
        }
        assert!(integrity(&doc).is_empty());
        assert_eq!(doc.of_class(ADDRESS_CLASS).count(), 2, "one of each stays");
    }
}
