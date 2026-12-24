//! Accessories, accessory lists and placements, assemblies and modules (T5.5; spec
//! PART-022…025; ADR-0071).
//!
//! Each kind of row is a child object ordered by its position key, as function templates are:
//! * a part's accessory rows and its assembly or module positions under the part;
//! * an accessory list's entries under the list;
//! * an accessory placement's rows under the placement.
//!
//! Lists and placements are records under the database root, named uniquely. Rows name parts
//! by number and variant and records by name. The database's rules refuse what can never be
//! right (an accessory with accessories, a duplicate DT ID, an assembly containing itself);
//! dangling names are notices, so records can be entered in any order.

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::parts::{self, Part, RecordType};
use crate::value::Value;

/// The flag making a part an accessory (PART-022).
pub const IS_ACCESSORY_KEY: &str = "part.part_is_accessory";

/// A part's accessory rows (PART-022).
pub const ACCESSORY_CLASS: &str = "accessory_entry_stored_at_the_part";
pub const ACC_REQUIRED_KEY: &str = "part_acc.required";
pub const ACC_PART_KEY: &str = "part_acc.part_number_name";
pub const ACC_VARIANT_KEY: &str = "part_acc.variant";
pub const ACC_TYPE_KEY: &str = "part_acc.record_type";
pub const ACC_PLACEMENT_KEY: &str = "part_acc.accessory_placement";
/// Hand-written: the row's place in the table.
pub const ACC_POSITION_KEY: &str = "part_acc.position";

/// Accessory lists (PART-022): records with entries.
pub const LIST_CLASS: &str = "accessory_list";
/// Hand-written: the list's unique name and description.
pub const LIST_NAME_KEY: &str = "acc_list.name";
pub const LIST_DESCRIPTION_KEY: &str = "acc_list.description";
pub const LIST_COMPLETE_KEY: &str = "acc_list.insert_complete_accessory_list";
pub const ENTRY_CLASS: &str = "accessory_list_entry";
pub const ENTRY_PART_KEY: &str = "acc_list_entry.part_number";
pub const ENTRY_VARIANT_KEY: &str = "acc_list_entry.variant";
pub const ENTRY_PLACEMENT_KEY: &str = "acc_list_entry.accessory_placement";
pub const ENTRY_POSITION_KEY: &str = "acc_list_entry.position";

/// Accessory placements (PART-022): hand-written records holding catalogue rows.
pub const PLACEMENT_CLASS: &str = "accessory_placement";
pub const PLACEMENT_NAME_KEY: &str = "acc_placement.name";
pub const PLACEMENT_DESCRIPTION_KEY: &str = "acc_placement.description";
pub const PLACEMENT_ROW_CLASS: &str = "accessory_part_in_an_accessory_placement";
pub const PLACEMENT_VARIANT_KEY: &str = "acc_item.installation_variant";
pub const PLACEMENT_MOVABLE_KEY: &str = "acc_item.can_be_moved";
pub const PLACEMENT_POSITION_KEY: &str = "acc_item.position";

/// Assembly and module positions (PART-023, PART-024).
pub const POSITION_CLASS: &str = "assembly_and_module_component";
pub const POS_PART_KEY: &str = "asm_item.part_number";
pub const POS_VARIANT_KEY: &str = "asm_item.variant";
pub const POS_QUANTITY_KEY: &str = "asm_item.quantity";
pub const POS_ITEM_KEY: &str = "asm_item.item_number";
pub const POS_TEXT_KEY: &str = "asm_item.supplementary_text";
pub const POS_DT_KEY: &str = "asm_item.dt";
pub const POS_DT_ID_KEY: &str = "asm_item.dt_id";
pub const POS_LENGTH_KEY: &str = "asm_item.length";
pub const POS_POSITION_KEY: &str = "asm_item.position";

/// One kind of ordered row: its class and position key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rows {
    pub class: &'static str,
    pub position: &'static str,
}

pub const ACCESSORIES: Rows = Rows {
    class: ACCESSORY_CLASS,
    position: ACC_POSITION_KEY,
};
pub const ENTRIES: Rows = Rows {
    class: ENTRY_CLASS,
    position: ENTRY_POSITION_KEY,
};
pub const PLACEMENT_ROWS: Rows = Rows {
    class: PLACEMENT_ROW_CLASS,
    position: PLACEMENT_POSITION_KEY,
};
pub const POSITIONS: Rows = Rows {
    class: POSITION_CLASS,
    position: POS_POSITION_KEY,
};

/// Safety-related values of a part (PART-030, FDEF-088): one row per use case, its
/// hierarchy of up to five levels, function range and values.
pub const SAFETY_CLASS: &str = "safety_value";
pub const SAFETY_POSITION_KEY: &str = "safety.position";
/// The use case's hierarchy levels 1-5 (multilingual).
pub const SAFETY_LEVEL_KEYS: [&str; 5] = [
    "safety.safety_related_values_hierarchy_level_1",
    "safety.safety_related_values_hierarchy_level_2",
    "safety.safety_related_values_hierarchy_level_3",
    "safety.safety_related_values_hierarchy_level_4",
    "safety.safety_related_values_hierarchy_level_5",
];
/// The function range: input (collect), output (react), logic (generate).
pub const SAFETY_RANGE_KEYS: [&str; 3] = [
    "safety.safety_related_values_input_collect",
    "safety.safety_related_values_output_react",
    "safety.safety_related_values_logic_generate_report",
];
/// The values: PL and SIL CL as text, the others as decimals.
pub const SAFETY_TEXT_KEYS: [(&str, &str); 2] = [
    ("safety.safety_related_values_pl", "PL"),
    ("safety.safety_related_values_sil_cl", "SIL CL"),
];
pub const SAFETY_DECIMAL_KEYS: [(&str, &str); 9] = [
    ("safety.safety_related_values_pfhd", "PFHD"),
    ("safety.safety_related_values_tmt1", "TMT1"),
    ("safety.safety_related_values_mttfd", "MTTFD"),
    ("safety.safety_related_values_lambda_d", "Lambda-D"),
    ("safety.safety_related_values_mttf", "MTTF"),
    ("safety.safety_related_values_mtbf", "MTBF"),
    ("safety.safety_related_values_rdf", "RDF (%)"),
    ("safety.safety_related_values_b10", "B10"),
    ("safety.safety_related_values_b10_d", "B10D"),
];
pub const SAFETY_VALUES: Rows = Rows {
    class: SAFETY_CLASS,
    position: SAFETY_POSITION_KEY,
};

/// Mechanics part tables (PART-031, FDEF-084…087): an enclosure's doors and mounting panels,
/// a housing's keep-out areas and a busbar adapter's mounting rails, per variant.
pub const DOOR_CLASS: &str = "part_door";
pub const DOOR_PREFIX: &str = "door_item.";
pub const DOOR_KEYS: [(&str, &str); 5] = [
    ("door_item.x_position", "X position"),
    ("door_item.y_position", "Y position"),
    ("door_item.z_position", "Z position"),
    ("door_item.door_part_number", "Part number"),
    ("door_item.door_variant", "Variant"),
];
pub const DOOR_POSITION_KEY: &str = "door_item.position";
pub const PANEL_CLASS: &str = "part_mounting_panel";
pub const PANEL_PREFIX: &str = "panel_item.";
pub const PANEL_KEYS: [(&str, &str); 7] = [
    ("panel_item.x_position", "X position"),
    ("panel_item.y_position", "Y position"),
    ("panel_item.z_position", "Z position"),
    ("panel_item.mounting_location", "Mounting location"),
    ("panel_item.angle", "Angle"),
    ("panel_item.mounting_panel_part_number", "Part number"),
    ("panel_item.mounting_panel_variant", "Variant"),
];
pub const PANEL_POSITION_KEY: &str = "panel_item.position";
pub const RAIL_CLASS: &str = "part_mounting_rail";
pub const RAIL_PREFIX: &str = "rail_item.";
pub const RAIL_KEYS: [(&str, &str); 6] = [
    ("rail_item.x_position", "X position"),
    ("rail_item.y_position", "Y position"),
    ("rail_item.z_position", "Z position"),
    ("rail_item.mounting_rail_part_number", "Part number"),
    ("rail_item.mounting_rail_variant", "Variant"),
    ("rail_item.length", "Length"),
];
pub const RAIL_POSITION_KEY: &str = "rail_item.position";
pub const KEEP_OUT_CLASS: &str = "part_keep_out_area";
pub const KEEP_OUT_PREFIX: &str = "keep_out.";
pub const KEEP_OUT_KEYS: [(&str, &str); 6] = [
    ("keep_out.x_position", "X position"),
    ("keep_out.y_position", "Y position"),
    ("keep_out.front", "Front"),
    ("keep_out.width", "Width"),
    ("keep_out.height", "Height"),
    ("keep_out.type", "Type"),
];
pub const KEEP_OUT_POSITION_KEY: &str = "keep_out.position";

crate::format::choice_enum!(
    /// Where a mounting panel sits in its enclosure (FDEF-086).
    MountingLocation {
        Rear = 0 => "Rear wall",
        Front = 1 => "Door",
        Left = 2 => "Left side",
        Right = 3 => "Right side",
        Top = 4 => "Top",
        Bottom = 5 => "Bottom",
    }
);

pub const DOORS: Rows = Rows {
    class: DOOR_CLASS,
    position: DOOR_POSITION_KEY,
};
pub const PANELS: Rows = Rows {
    class: PANEL_CLASS,
    position: PANEL_POSITION_KEY,
};
pub const RAILS: Rows = Rows {
    class: RAIL_CLASS,
    position: RAIL_POSITION_KEY,
};
pub const KEEP_OUT_AREAS: Rows = Rows {
    class: KEEP_OUT_CLASS,
    position: KEEP_OUT_POSITION_KEY,
};

/// Which mechanics tables part variant `o` has (PART-031): Doors and Mounting panels for
/// enclosures, Keep-out areas for enclosures and housings, Mounting rails for busbar
/// adapters.
pub fn mechanics_tables(o: &Object) -> Vec<Rows> {
    let group = o.text(crate::parts::GROUP_KEY);
    let sub = o.text(crate::parts::SUBGROUP_KEY);
    let mut v = Vec::new();
    if group == "enclosure" {
        v.extend([DOORS, PANELS]);
    }
    if group == "enclosure" || group == "housings" {
        v.push(KEEP_OUT_AREAS);
    }
    if group == "busbars" && sub == "adapter" {
        v.push(RAILS);
    }
    v
}

/// Every kind of row: the record's own children that go with it.
pub const ALL_ROWS: [Rows; 9] = [
    ACCESSORIES,
    ENTRIES,
    PLACEMENT_ROWS,
    POSITIONS,
    SAFETY_VALUES,
    DOORS,
    PANELS,
    RAILS,
    KEEP_OUT_AREAS,
];

impl Rows {
    /// The rows of several records lined up for block editing (EDT-044): row `i` of each
    /// record, for the rows all of them have (as many as the record with the fewest).
    pub fn block<'a>(self, doc: &'a Document, parents: &[ObjectId]) -> Vec<Vec<&'a Object>> {
        let each: Vec<Vec<&Object>> = parents.iter().map(|p| self.of(doc, *p)).collect();
        let common = each.iter().map(Vec::len).min().unwrap_or(0);
        (0..common)
            .map(|i| each.iter().map(|rows| rows[i]).collect())
            .collect()
    }

    fn position_of(self, o: &Object) -> i64 {
        o.get(self.position).and_then(Value::as_int).unwrap_or(0)
    }

    /// The rows under `parent`, in order.
    pub fn of(self, doc: &Document, parent: ObjectId) -> Vec<&Object> {
        let mut v: Vec<&Object> = doc
            .children(parent)
            .filter(|o| o.class == self.class)
            .collect();
        v.sort_by_key(|o| self.position_of(o));
        v
    }

    /// A new row at the end under `parent`, with `values`.
    pub fn add(
        self,
        doc: &Document,
        parent: ObjectId,
        values: &[(&str, Value)],
    ) -> (ObjectId, Change) {
        let next = self
            .of(doc, parent)
            .last()
            .map_or(0, |o| self.position_of(o))
            + 1;
        let mut o = Object::new(self.class);
        o.parent = Some(parent);
        o.props.insert_raw(self.position, 0, Value::Int(next));
        for (k, v) in values {
            o.props.insert_raw(k, 0, v.clone());
        }
        (o.id, Change::Insert(o))
    }

    /// Deletes row `id`; the rows after it move up.
    pub fn remove(self, doc: &Document, id: ObjectId) -> Vec<Change> {
        let Some(row) = doc.get(id).filter(|o| o.class == self.class) else {
            return Vec::new();
        };
        let mut out = vec![Change::Remove(id)];
        if let Some(parent) = row.parent {
            for later in self
                .of(doc, parent)
                .into_iter()
                .filter(|o| self.position_of(o) > self.position_of(row))
            {
                out.push(Change::set(
                    later.id,
                    self.position,
                    Value::Int(self.position_of(later) - 1),
                ));
            }
        }
        out
    }

    /// Moves row `id` one up (`up`) or down.
    pub fn shift(self, doc: &Document, id: ObjectId, up: bool) -> Vec<Change> {
        let Some(parent) = doc.get(id).and_then(|o| o.parent) else {
            return Vec::new();
        };
        let list = self.of(doc, parent);
        let Some(k) = list.iter().position(|o| o.id == id) else {
            return Vec::new();
        };
        let j = if up {
            k.checked_sub(1)
        } else {
            (k + 1 < list.len()).then_some(k + 1)
        };
        let Some(j) = j else { return Vec::new() };
        vec![
            Change::set(
                list[k].id,
                self.position,
                Value::Int(self.position_of(list[j])),
            ),
            Change::set(
                list[j].id,
                self.position,
                Value::Int(self.position_of(list[k])),
            ),
        ]
    }

    /// The changes copying `from`'s rows under `to`, after `to`'s own when `keep`, else in
    /// their place.
    pub fn copy_to(self, doc: &Document, from: ObjectId, to: ObjectId, keep: bool) -> Vec<Change> {
        let own = self.of(doc, to);
        let mut out = Vec::new();
        let mut next = 1;
        if keep {
            next = own.last().map_or(0, |o| self.position_of(o)) + 1;
        } else {
            out.extend(own.iter().map(|o| Change::Remove(o.id)));
        }
        for r in self.of(doc, from) {
            let mut c = Object::new(self.class);
            c.parent = Some(to);
            for (k, slot, v) in r.props.iter() {
                c.props.insert_raw(k, slot, v.clone());
            }
            c.props.insert_raw(self.position, 0, Value::Int(next));
            next += 1;
            out.push(Change::Insert(c));
        }
        out
    }
}

crate::format::choice_enum!(
    /// What an accessory row names (PART-022: read-only, from the named record).
    AccessoryTarget {
        Component = 0 => "Component",
        Assembly = 1 => "Assembly",
        Module = 2 => "Module",
        AccessoryList = 3 => "Accessory list",
        /// PART-026: supplemental parts may be accessories.
        Supplemental = 4 => "Supplemental part",
    }
);

crate::format::choice_enum!(
    /// A break-up setting of a part (PART-025): from the settings, or explicit.
    BreakUp {
        FromSettings = 0 => "From settings",
        Yes = 1 => "Yes",
        No = 2 => "No",
    }
);

/// The break-up keys at a part (PART-025): reports and manufacturing, parts list and
/// summarized parts list, and whether supplemental parts are included.
pub const BREAK_UP_KEYS: [&str; 8] = [
    "part.break_up_in_parts_list",
    "part.break_up_in_summarized_parts_list",
    "part.break_up_in_parts_list_manufacturing_data",
    "part.break_up_in_summarized_parts_list_manufacturing_data",
    "part.include_supplemental_parts_parts_list",
    "part.include_supplemental_parts_summarized_parts_list",
    "part.include_supplemental_parts_parts_list_manufacturing_data",
    "part.include_supplemental_parts_summarized_parts_list_manufacturing_data",
];
pub const LEVEL_KEY: &str = "part.up_to_level";

/// One layer's break-up answer (PART-025): break up to a level, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Yes(u32),
    No,
}

/// How `part` breaks up for `key` (PART-025): its own explicit value wins; "from settings"
/// takes the first layer that answers (report template, then the project's or user's
/// settings); with none, it is not broken up. Yes breaks up to the part's level (1 when
/// unset).
pub fn break_up(part: &Object, key: &str, layers: &[Option<Setting>]) -> Setting {
    let own = part
        .get(key)
        .and_then(Value::as_int)
        .map_or(BreakUp::FromSettings, |c| {
            BreakUp::ALL
                .iter()
                .copied()
                .find(|b| b.code() == c)
                .unwrap_or_default()
        });
    match own {
        BreakUp::Yes => {
            let level = part
                .get(LEVEL_KEY)
                .and_then(Value::as_int)
                .filter(|l| *l > 0)
                .unwrap_or(1);
            Setting::Yes(u32::try_from(level).unwrap_or(1))
        }
        BreakUp::No => Setting::No,
        BreakUp::FromSettings => layers
            .iter()
            .flatten()
            .next()
            .copied()
            .unwrap_or(Setting::No),
    }
}

/// Whether `part` is an accessory (PART-022).
pub fn is_accessory(part: &Object) -> bool {
    matches!(part.get(IS_ACCESSORY_KEY), Some(Value::Bool(true)))
}

/// Whether part `o` is a component, a module or an assembly.
pub fn record_type(o: &Object) -> RecordType {
    let c = o
        .get(parts::RECORD_TYPE_KEY)
        .and_then(Value::as_int)
        .unwrap_or(0);
    RecordType::ALL
        .iter()
        .copied()
        .find(|t| t.code() == c)
        .unwrap_or_default()
}

/// Whether `part` holds positions: an assembly or a module (PART-023, PART-024).
pub fn has_positions(part: &Object) -> bool {
    matches!(record_type(part), RecordType::Assembly | RecordType::Module)
}

/// The accessory list named `name`.
pub fn list<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(LIST_CLASS)
        .find(|o| o.text(LIST_NAME_KEY) == name)
}

/// The part numbers of what can be mounted on `part`: its accessories and the entries of the
/// accessory lists it names (PART-022).
pub fn accessory_parts(doc: &Document, part: &Object) -> Vec<String> {
    let mut out = Vec::new();
    for row in ACCESSORIES.of(doc, part.id) {
        let name = row.text(ACC_PART_KEY);
        match list(doc, name) {
            Some(l) => {
                let entries = ENTRIES.of(doc, l.id).into_iter();
                out.extend(entries.map(|e| e.text(ENTRY_PART_KEY).to_string()));
            }
            None => out.push(name.to_string()),
        }
    }
    out
}

/// The accessory placement named `name`.
pub fn placement<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(PLACEMENT_CLASS)
        .find(|o| o.text(PLACEMENT_NAME_KEY) == name)
}

/// What accessory row `row` names (PART-022): an accessory list by that name, else the
/// named part's record type; none when it names nothing there is.
pub fn target(doc: &Document, row: &Object) -> Option<AccessoryTarget> {
    let name = row.text(ACC_PART_KEY);
    if name.is_empty() {
        return None;
    }
    if list(doc, name).is_some() {
        return Some(AccessoryTarget::AccessoryList);
    }
    parts::find(doc, name, row.text(ACC_VARIANT_KEY)).map(|p| match record_type(p) {
        RecordType::Component => AccessoryTarget::Component,
        RecordType::Assembly => AccessoryTarget::Assembly,
        RecordType::Module => AccessoryTarget::Module,
        RecordType::Supplemental => AccessoryTarget::Supplemental,
    })
}

fn new_name(doc: &Document, class: &str, key: &str) -> String {
    let taken: Vec<&str> = doc.of_class(class).map(|o| o.text(key)).collect();
    (1..)
        .map(|n| format!("New({n})"))
        .find(|n| !taken.contains(&n.as_str()))
        .expect("a free name")
}

/// A new accessory list named New(n) under the database `root` (PART-022).
pub fn new_list(doc: &Document, root: ObjectId) -> (ObjectId, Change) {
    let mut o = Object::new(LIST_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(
        LIST_NAME_KEY,
        0,
        Value::Text(new_name(doc, LIST_CLASS, LIST_NAME_KEY)),
    );
    (o.id, Change::Insert(o))
}

/// A new accessory placement named New(n) under the database `root` (PART-022).
pub fn new_placement(doc: &Document, root: ObjectId) -> (ObjectId, Change) {
    let mut o = Object::new(PLACEMENT_CLASS);
    o.parent = Some(root);
    o.props.insert_raw(
        PLACEMENT_NAME_KEY,
        0,
        Value::Text(new_name(doc, PLACEMENT_CLASS, PLACEMENT_NAME_KEY)),
    );
    (o.id, Change::Insert(o))
}

/// The parts `part`'s positions name, resolved by number and variant; positions naming
/// nothing are left out.
pub fn components<'a>(doc: &'a Document, part: &Object) -> Vec<(&'a Object, &'a Object)> {
    POSITIONS
        .of(doc, part.id)
        .into_iter()
        .filter_map(|row| {
            parts::find(doc, row.text(POS_PART_KEY), row.text(POS_VARIANT_KEY)).map(|p| (row, p))
        })
        .collect()
}

/// Whether `part` contains itself through its positions (PART-023: sub-assemblies, never a
/// loop).
fn contains_itself(doc: &Document, part: &Object) -> bool {
    let mut stack: Vec<ObjectId> = components(doc, part).iter().map(|(_, p)| p.id).collect();
    let mut seen: Vec<ObjectId> = Vec::new();
    while let Some(id) = stack.pop() {
        if id == part.id {
            return true;
        }
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        if let Some(p) = doc.get(id) {
            stack.extend(components(doc, p).iter().map(|(_, c)| c.id));
        }
    }
    false
}

/// Why `part`'s accessories and positions cannot stay as they are (ADR-0071): refused by
/// the database's rules.
pub fn check_part(doc: &Document, part: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let label = Part(part).label();
    if is_accessory(part) && !ACCESSORIES.of(doc, part.id).is_empty() {
        out.push(format!(
            "{label} is an accessory and cannot have accessories"
        ));
    }
    let positions = POSITIONS.of(doc, part.id);
    if positions.is_empty() {
        return out;
    }
    if !has_positions(part) {
        out.push(format!(
            "{label} is a component; only assemblies and modules have positions"
        ));
        return out;
    }
    let module = record_type(part) == RecordType::Module;
    let mut ids: Vec<&str> = Vec::new();
    for row in &positions {
        let id = row.text(POS_DT_ID_KEY).trim();
        if !id.is_empty() {
            if ids.contains(&id) {
                out.push(format!("DT ID {id} occurs twice in {label}"));
            }
            ids.push(id);
        }
        if module && !row.text(POS_DT_KEY).trim().is_empty() && !id.is_empty() {
            out.push(format!(
                "A position of module {label} has a DT and a DT ID; give one of them"
            ));
        }
    }
    if contains_itself(doc, part) {
        out.push(format!("{label} contains itself through its positions"));
    }
    // PART-024: a mechanical module holds plain parts only.
    if module && crate::function_template::is_mechanics(part) {
        for (_, p) in components(doc, part) {
            if has_positions(p) {
                out.push(format!(
                    "Mechanical module {label} can hold plain parts only, not {}",
                    Part(p).label()
                ));
            }
        }
    }
    out
}

/// Why record `o` (an accessory list or placement) cannot stay: no name, or a name in use.
pub fn check_record(doc: &Document, o: &Object) -> Vec<String> {
    let key = match o.class.as_str() {
        LIST_CLASS => LIST_NAME_KEY,
        PLACEMENT_CLASS => PLACEMENT_NAME_KEY,
        _ => return Vec::new(),
    };
    let name = o.text(key).trim();
    if name.is_empty() {
        return vec!["An accessory list or placement needs a name".into()];
    }
    if doc
        .of_class(&o.class)
        .any(|x| x.id != o.id && x.text(key).trim() == name)
    {
        return vec![format!("The name {name} is in use")];
    }
    Vec::new()
}

/// What the editor tells about `o`'s rows without refusing them (ADR-0071): names that
/// resolve to nothing, list entries that are no accessories, module positions with neither
/// DT nor DT ID.
pub fn notices(doc: &Document, o: &Object) -> Vec<String> {
    let mut out = Vec::new();
    let part = |n: &str, v: &str| parts::find(doc, n, v);
    if o.class == parts::CLASS {
        for row in ACCESSORIES.of(doc, o.id) {
            let n = row.text(ACC_PART_KEY);
            if !n.is_empty() && target(doc, row).is_none() {
                out.push(format!(
                    "Accessory {n} is neither a part nor an accessory list"
                ));
            }
            let pl = row.text(ACC_PLACEMENT_KEY);
            if !pl.is_empty() && placement(doc, pl).is_none() {
                out.push(format!("There is no accessory placement {pl}"));
            }
        }
        let module = record_type(o) == RecordType::Module;
        for (k, row) in POSITIONS.of(doc, o.id).into_iter().enumerate() {
            let n = row.text(POS_PART_KEY);
            if !n.is_empty() && part(n, row.text(POS_VARIANT_KEY)).is_none() {
                out.push(format!("Position {}: there is no part {n}", k + 1));
            }
            if module
                && row.text(POS_DT_KEY).trim().is_empty()
                && row.text(POS_DT_ID_KEY).trim().is_empty()
            {
                out.push(format!("Position {}: give a DT or a DT ID", k + 1));
            }
        }
    }
    if o.class == LIST_CLASS {
        for row in ENTRIES.of(doc, o.id) {
            let n = row.text(ENTRY_PART_KEY);
            match part(n, row.text(ENTRY_VARIANT_KEY)) {
                None if !n.is_empty() => out.push(format!("There is no part {n}")),
                Some(p) if !is_accessory(p) => {
                    out.push(format!("{} is not an accessory", Part(p).label()));
                }
                _ => {}
            }
        }
    }
    out
}

/// The records `part`'s rows link to (PART-004 linked objects): the accessory lists and
/// placements its accessory rows name, each once, in row order.
pub fn linked(doc: &Document, part: &Object) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for row in ACCESSORIES.of(doc, part.id) {
        let names = [
            list(doc, row.text(ACC_PART_KEY)),
            placement(doc, row.text(ACC_PLACEMENT_KEY)),
        ];
        for o in names.into_iter().flatten() {
            if !out.contains(&o.id) {
                out.push(o.id);
            }
        }
    }
    out
}

/// The derived values of the rows `applied` touched (PART-022): each accessory row's record
/// type, from what it names.
pub fn derive(doc: &Document, touched: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for id in touched {
        let Some(row) = doc.get(*id).filter(|o| o.class == ACCESSORY_CLASS) else {
            continue;
        };
        let want = target(doc, row).map(|t| Value::Int(t.code()));
        if row.get(ACC_TYPE_KEY) != want.as_ref() {
            out.push(Change::SetProp {
                id: row.id,
                key: ACC_TYPE_KEY.into(),
                slot: 0,
                value: want,
            });
        }
    }
    out
}

/// Hand-written: a function template made by summarizing (PART-021); a new summary
/// replaces these and keeps the part's own.
pub const SUMMARY_KEY: &str = "func_tpl.summarized";
/// Whether an assembly breaks up when chosen for a device (PART-023), to `LEVEL_KEY`.
pub const BREAK_UP_SELECTION_KEY: &str = "part.break_up_assembly_during_part_selection";
/// The user option summarizing templates after each change to positions (PART-021).
pub const SUMMARIZE_SETTING: &str = "user.parts.summarize_templates_automatically";

/// Summarize function templates (PART-021): the templates of `part`'s positions, each
/// position's as often as its quantity and in position order, appended to the part's own; a
/// module gets a device box template first. A previous summary is replaced; the part's own
/// templates stay.
pub fn summarize(doc: &Document, part: ObjectId) -> Result<Vec<Change>, String> {
    use crate::function_template as ft;
    let o = doc
        .get(part)
        .filter(|o| o.class == parts::CLASS)
        .ok_or("Summarize templates of an assembly or module")?;
    if !has_positions(o) {
        return Err(format!("{} is no assembly or module", Part(o).label()));
    }
    if ft::is_mechanics(o) {
        return Err(format!(
            "{} is a mechanics part with exactly one function template",
            Part(o).label()
        ));
    }
    let summarized = |t: &Object| matches!(t.get(SUMMARY_KEY), Some(Value::Bool(true)));
    let existing = ft::templates(doc, part);
    let mut out: Vec<Change> = existing
        .iter()
        .filter(|t| summarized(t))
        .map(|t| Change::Remove(t.id))
        .collect();
    let mut next = existing
        .iter()
        .filter(|t| !summarized(t))
        .filter_map(|t| t.get(ft::POSITION_KEY).and_then(Value::as_int))
        .max()
        .unwrap_or(0)
        + 1;
    let mut add = |props: Vec<(String, u16, Value)>, out: &mut Vec<Change>| {
        let mut c = Object::new(ft::CLASS);
        c.parent = Some(part);
        for (k, slot, v) in props {
            c.props.insert_raw(&k, slot, v);
        }
        c.props.insert_raw(ft::POSITION_KEY, 0, Value::Int(next));
        c.props.insert_raw(SUMMARY_KEY, 0, Value::Bool(true));
        next += 1;
        out.push(Change::Insert(c));
    };
    if record_type(o) == RecordType::Module {
        add(
            vec![(
                ft::DEFINITION_KEY.to_string(),
                0,
                Value::Text(crate::boxes::DEVICE_BOX_KEY.into()),
            )],
            &mut out,
        );
    }
    for (row, p) in components(doc, o) {
        let quantity = row
            .get(POS_QUANTITY_KEY)
            .and_then(Value::as_int)
            .unwrap_or(1)
            .max(1);
        for _ in 0..quantity {
            for t in ft::templates(doc, p.id) {
                let props = t
                    .props
                    .iter()
                    .filter(|(k, _, _)| *k != ft::POSITION_KEY && *k != SUMMARY_KEY)
                    .map(|(k, slot, v)| (k.to_string(), slot, v.clone()))
                    .collect();
                add(props, &mut out);
            }
        }
    }
    Ok(out)
}

/// What a main part offers in device selection (FUN-039): an accessory part, or an
/// accessory list with its entries.
#[derive(Debug, Clone, PartialEq)]
pub enum Offer {
    Part {
        row: ObjectId,
        required: bool,
        number: String,
        variant: String,
    },
    List {
        row: ObjectId,
        required: bool,
        name: String,
        complete: bool,
        entries: Vec<(String, String)>,
    },
}

/// The accessories `part` offers (FUN-039): its rows naming accessory parts or accessory
/// lists, in row order. Rows naming parts not flagged as accessories are left out.
pub fn offers(doc: &Document, part: &Object) -> Vec<Offer> {
    ACCESSORIES
        .of(doc, part.id)
        .into_iter()
        .filter_map(|row| {
            let required = matches!(row.get(ACC_REQUIRED_KEY), Some(Value::Bool(true)));
            let name = row.text(ACC_PART_KEY);
            if let Some(l) = list(doc, name) {
                return Some(Offer::List {
                    row: row.id,
                    required,
                    name: name.to_string(),
                    complete: matches!(l.get(LIST_COMPLETE_KEY), Some(Value::Bool(true))),
                    entries: ENTRIES
                        .of(doc, l.id)
                        .iter()
                        .map(|e| {
                            (
                                e.text(ENTRY_PART_KEY).to_string(),
                                e.text(ENTRY_VARIANT_KEY).to_string(),
                            )
                        })
                        .collect(),
                });
            }
            let variant = row.text(ACC_VARIANT_KEY);
            parts::find(doc, name, variant)
                .filter(|p| is_accessory(p))
                .map(|_| Offer::Part {
                    row: row.id,
                    required,
                    number: name.to_string(),
                    variant: variant.to_string(),
                })
        })
        .collect()
}

/// What is taken without choosing (PART-022, FUN-039): required accessory parts, and every
/// entry of a list marked "insert complete accessory list".
pub fn preselected(offers: &[Offer]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for o in offers {
        match o {
            Offer::Part {
                required: true,
                number,
                variant,
                ..
            } => out.push((number.clone(), variant.clone())),
            Offer::List {
                complete: true,
                entries,
                ..
            } => out.extend(entries.iter().cloned()),
            _ => {}
        }
    }
    out
}

/// The parts choosing `part` for a device gives it (PART-023): an assembly marked "break up
/// assembly during part selection" gives its positions' parts down to its level, each with
/// its quantity multiplied through the levels; any other part itself.
pub fn for_selection(doc: &Document, part: &Object) -> Vec<(String, String, i64)> {
    fn expand(
        doc: &Document,
        part: &Object,
        level: i64,
        factor: i64,
        out: &mut Vec<(String, String, i64)>,
    ) {
        for (row, p) in components(doc, part) {
            let q = row
                .get(POS_QUANTITY_KEY)
                .and_then(Value::as_int)
                .unwrap_or(1)
                .max(1)
                * factor;
            if level > 1 && has_positions(p) {
                expand(doc, p, level - 1, q, out);
            } else {
                out.push((
                    Part(p).number().to_string(),
                    Part(p).variant().to_string(),
                    q,
                ));
            }
        }
    }
    let breaks = record_type(part) == RecordType::Assembly
        && matches!(part.get(BREAK_UP_SELECTION_KEY), Some(Value::Bool(true)));
    let mut out = Vec::new();
    if breaks {
        let level = part
            .get(LEVEL_KEY)
            .and_then(Value::as_int)
            .filter(|l| *l > 0)
            .unwrap_or(1);
        expand(doc, part, level, 1, &mut out);
    }
    if out.is_empty() {
        out.push((
            Part(part).number().to_string(),
            Part(part).variant().to_string(),
            1,
        ));
    }
    out
}

/// The function a module position goes to (FUN-038): by DT ID, else by the device part of
/// its DT (a leading `-` ignored).
fn position_target<'a>(row: &Object, functions: &[&'a Object]) -> Option<&'a Object> {
    let id = row.text(POS_DT_ID_KEY).trim();
    if !id.is_empty() {
        return functions
            .iter()
            .find(|f| f.text("dt_id").trim() == id)
            .copied();
    }
    let dt = row.text(POS_DT_KEY).trim().trim_start_matches('-');
    if dt.is_empty() {
        return None;
    }
    functions
        .iter()
        .find(|f| {
            crate::device_tag::blocks_of(f).iter().any(|(b, v)| {
                *b == crate::identifier::Block::Device && v.trim_start_matches('-') == dt
            })
        })
        .copied()
}

/// Where a module chosen for a device box puts its positions (FUN-038): each position's part
/// and quantity at the main function inside the box it names by DT ID or DT. Positions
/// naming no function inside are returned as left over.
#[allow(clippy::type_complexity)]
pub fn distribute(
    parts_doc: &Document,
    module: &Object,
    inside: &[&Object],
) -> (Vec<(ObjectId, (String, String, i64))>, Vec<String>) {
    let mut placed = Vec::new();
    let mut left = Vec::new();
    for (row, p) in components(parts_doc, module) {
        let q = row
            .get(POS_QUANTITY_KEY)
            .and_then(Value::as_int)
            .unwrap_or(1)
            .max(1);
        let entry = (
            Part(p).number().to_string(),
            Part(p).variant().to_string(),
            q,
        );
        match position_target(row, inside) {
            Some(f) => placed.push((f.id, entry)),
            None => left.push(Part(p).label()),
        }
    }
    (placed, left)
}

/// Whether choosing `part` for a device box distributes it (FUN-038): a module does; an
/// assembly stays on the box.
pub fn distributes(part: &Object) -> bool {
    record_type(part) == RecordType::Module
}

/// Whether an assembly's parts are placed separately in the 3D layout (PART-023); its
/// positions then go to no macro element.
pub const DISTRIBUTED_ASSEMBLY_KEY: &str = "part.distributed_placement_of_assembly";

/// The parts of assembly `part` that are placed separately in the 3D layout (PART-023), each as
/// often as its position asks, those of a sub-assembly placed separately itself included.
/// Empty for a part placed as a whole. Supplemental parts are never placed (PART-026).
pub fn placed_separately<'a>(doc: &'a Document, part: &Object) -> Vec<&'a Object> {
    fn walk<'a>(doc: &'a Document, part: &Object, depth: usize, out: &mut Vec<&'a Object>) {
        for (row, p) in components(doc, part) {
            if record_type(p) == RecordType::Supplemental {
                continue;
            }
            let n = row.get(POS_QUANTITY_KEY).and_then(Value::as_int);
            for _ in 0..n.unwrap_or(1).max(1) {
                if depth < 16 && is_separate(p) {
                    walk(doc, p, depth + 1, out);
                } else {
                    out.push(p);
                }
            }
        }
    }
    let mut out = Vec::new();
    if is_separate(part) {
        walk(doc, part, 0, &mut out);
    }
    out
}

/// Whether `part` is an assembly whose parts are placed separately.
fn is_separate(part: &Object) -> bool {
    record_type(part) == RecordType::Assembly
        && matches!(part.get(DISTRIBUTED_ASSEMBLY_KEY), Some(Value::Bool(true)))
}

/// The parts a part inserted through its schematic macro gives the inserted `functions`
/// (PART-014, PART-023, PART-024), by function: a module goes on the macro's device box
/// (none: the main function) and each of its positions on the device it names by DT ID or
/// subordinate DT; an assembly goes on the main function and, unless placed distributed,
/// each position naming a device of the macro on that device as well; any other part on the
/// main function. Positions naming no device of the macro stay in the part alone.
#[allow(clippy::type_complexity)]
pub fn macro_parts(
    parts_doc: &Document,
    part: &Object,
    functions: &[&Object],
) -> Vec<(ObjectId, Vec<(String, String, i64)>)> {
    use crate::function::Function;
    let main = functions
        .iter()
        .find(|o| Function(o).is_main())
        .or_else(|| functions.first())
        .copied();
    let module = record_type(part) == RecordType::Module;
    let holder = if module {
        functions
            .iter()
            .find(|o| crate::boxes::is_device_box(o))
            .copied()
            .or(main)
    } else {
        main
    };
    let Some(holder) = holder else {
        return Vec::new();
    };
    let mut out = vec![(
        holder.id,
        vec![(
            Part(part).number().to_string(),
            Part(part).variant().to_string(),
            1,
        )],
    )];
    let spread = has_positions(part) && (module || !is_separate(part));
    if spread {
        // The devices: the main function among them, the device box not.
        let inside: Vec<&Object> = functions
            .iter()
            .filter(|o| !crate::boxes::is_device_box(o))
            .copied()
            .collect();
        for (f, entry) in distribute(parts_doc, part, &inside).0 {
            match out.iter_mut().find(|(x, _)| *x == f) {
                Some((_, rows)) => rows.push(entry),
                None => out.push((f, vec![entry])),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;

    fn db() -> (Session, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        (s, root_id)
    }

    fn part(s: &mut Session, root: ObjectId, number: &str, kind: RecordType) -> ObjectId {
        let (p, c) = parts::new_part(&s.doc, root, number, "").unwrap();
        s.commit("p", vec![c]).unwrap();
        s.commit(
            "kind",
            vec![Change::set(
                p,
                parts::RECORD_TYPE_KEY,
                Value::Int(kind.code()),
            )],
        )
        .unwrap();
        p
    }

    fn t(v: &str) -> Value {
        Value::Text(v.into())
    }

    #[test]
    fn accessories_name_parts_and_lists_and_accessories_take_none() {
        // PART-022: an accessory row's record type follows what it names; an accessory part
        // cannot have accessories; list names are unique.
        let (mut s, root) = db();
        let main = part(&mut s, root, "MAIN", RecordType::Component);
        let cap = part(&mut s, root, "CAP", RecordType::Component);
        s.commit(
            "acc",
            vec![Change::set(cap, IS_ACCESSORY_KEY, Value::Bool(true))],
        )
        .unwrap();
        let (_, c) = ACCESSORIES.add(&s.doc, main, &[(ACC_PART_KEY, t("CAP"))]);
        s.commit("row", vec![c]).unwrap();
        let row = ACCESSORIES.of(&s.doc, main)[0];
        assert_eq!(
            row.get(ACC_TYPE_KEY),
            Some(&Value::Int(AccessoryTarget::Component.code()))
        );
        let (l, c) = new_list(&s.doc, root);
        s.commit("list", vec![c]).unwrap();
        assert_eq!(s.doc.get(l).unwrap().text(LIST_NAME_KEY), "New(1)");
        let (_, c) = new_list(&s.doc, root);
        s.commit("list 2", vec![c]).unwrap();
        assert!(
            s.commit("clash", vec![Change::set(l, LIST_NAME_KEY, t("New(2)"))])
                .is_err()
        );
        s.commit("name", vec![Change::set(l, LIST_NAME_KEY, t("Caps"))])
            .unwrap();
        let (_, c) = ENTRIES.add(&s.doc, l, &[(ENTRY_PART_KEY, t("CAP"))]);
        s.commit("entry", vec![c]).unwrap();
        let (_, c) = ACCESSORIES.add(&s.doc, main, &[(ACC_PART_KEY, t("Caps"))]);
        s.commit("list row", vec![c]).unwrap();
        let rows = ACCESSORIES.of(&s.doc, main);
        assert_eq!(
            rows[1].get(ACC_TYPE_KEY),
            Some(&Value::Int(AccessoryTarget::AccessoryList.code()))
        );
        let id = rows[1].id;
        assert_eq!(linked(&s.doc, s.doc.get(main).unwrap()), vec![l]);
        assert!(notices(&s.doc, s.doc.get(l).unwrap()).is_empty());
        // The accessory may not have accessories itself.
        let (_, c) = ACCESSORIES.add(&s.doc, cap, &[(ACC_PART_KEY, t("MAIN"))]);
        assert!(s.commit("acc of acc", vec![c]).is_err());
        // Rows move and go.
        s.commit("up", ACCESSORIES.shift(&s.doc, id, true)).unwrap();
        assert_eq!(ACCESSORIES.of(&s.doc, main)[0].id, id);
        s.commit("del", ACCESSORIES.remove(&s.doc, id)).unwrap();
        assert_eq!(ACCESSORIES.of(&s.doc, main).len(), 1);
    }

    #[test]
    fn positions_are_checked_for_dt_ids_loops_and_modules() {
        // PART-023: DT IDs unique within an assembly, no assembly containing itself;
        // PART-024: a module position has a DT or a DT ID, not both.
        let (mut s, root) = db();
        let asm = part(&mut s, root, "ASM", RecordType::Assembly);
        let sub = part(&mut s, root, "SUB", RecordType::Assembly);
        let plain = part(&mut s, root, "PLAIN", RecordType::Component);
        let (_, c) = POSITIONS.add(
            &s.doc,
            asm,
            &[(POS_PART_KEY, t("SUB")), (POS_DT_ID_KEY, t("A"))],
        );
        s.commit("pos", vec![c]).unwrap();
        let (_, c) = POSITIONS.add(
            &s.doc,
            asm,
            &[(POS_PART_KEY, t("PLAIN")), (POS_DT_ID_KEY, t("A"))],
        );
        assert!(s.commit("dup", vec![c]).is_err(), "duplicate DT ID");
        let (_, c) = POSITIONS.add(&s.doc, sub, &[(POS_PART_KEY, t("ASM"))]);
        assert!(s.commit("loop", vec![c]).is_err(), "ASM contains itself");
        let (_, c) = POSITIONS.add(&s.doc, plain, &[(POS_PART_KEY, t("SUB"))]);
        assert!(
            s.commit("component", vec![c]).is_err(),
            "components hold none"
        );
        let module = part(&mut s, root, "MOD", RecordType::Module);
        let (_, c) = POSITIONS.add(&s.doc, module, &[(POS_PART_KEY, t("PLAIN"))]);
        s.commit("empty row", vec![c]).unwrap();
        assert_eq!(
            notices(&s.doc, s.doc.get(module).unwrap()),
            ["Position 1: give a DT or a DT ID"]
        );
        let row = POSITIONS.of(&s.doc, module)[0].id;
        assert!(
            s.commit(
                "both",
                vec![
                    Change::set(row, POS_DT_KEY, t("-K1")),
                    Change::set(row, POS_DT_ID_KEY, t("1")),
                ],
            )
            .is_err()
        );
        let p = s.doc.get(asm).unwrap();
        assert_eq!(components(&s.doc, p).len(), 1);
    }

    #[test]
    fn rows_travel_with_copies_paste_data_and_the_tree_links_them() {
        // ADR-0071: copying a part copies its rows; Paste data replaces the target's
        // accessories; PART-004: the tree shows the linked list beneath the part.
        let (mut s, root) = db();
        let main = part(&mut s, root, "MAIN", RecordType::Component);
        let other = part(&mut s, root, "OTHER", RecordType::Component);
        let (l, c) = new_list(&s.doc, root);
        s.commit("list", vec![c]).unwrap();
        let (_, c) = ACCESSORIES.add(&s.doc, main, &[(ACC_PART_KEY, t("New(1)"))]);
        s.commit("row", vec![c]).unwrap();
        let (_, copies) = parts::copy_parts(&s.doc, root, &[main], &[]).unwrap();
        s.commit("copy", copies).unwrap();
        let copy = parts::find(&s.doc, "MAIN(1)", "").unwrap().id;
        assert_eq!(ACCESSORIES.of(&s.doc, copy).len(), 1);
        let reg = s.registry.clone();
        let paste = parts::paste_data(
            &s.doc,
            &reg,
            main,
            &[other],
            &[parts::Portion::Accessories],
            false,
        );
        s.commit("paste", paste).unwrap();
        assert_eq!(ACCESSORIES.of(&s.doc, other).len(), 1);
        let cfg = crate::parts_tree::TreeConfig {
            linked: true,
            ..Default::default()
        };
        let fmt = crate::value::DisplayFormat::from_settings(
            &crate::settings::Settings::new(crate::settings::SettingsRegistry::standard()),
            crate::value::Lang::new("en"),
        );
        let tree = crate::parts_tree::build(&s.doc, &cfg, |_| true, &fmt);
        let mut stack: Vec<&crate::parts_tree::Node> = tree[0].nodes.iter().collect();
        let mut links = Vec::new();
        while let Some(n) = stack.pop() {
            match n {
                crate::parts_tree::Node::Group { children, .. } => stack.extend(children),
                crate::parts_tree::Node::Part {
                    number, links: l, ..
                } if number == "MAIN" => {
                    links = l.clone();
                }
                _ => {}
            }
        }
        assert_eq!(links, vec![l]);
        let lists = tree
            .iter()
            .find(|b| b.records == crate::parts_tree::Records::AccessoryLists)
            .unwrap();
        assert_eq!(lists.nodes.len(), 1);
    }

    fn exact(frag: &str) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.key.contains(frag))
            .unwrap()
            .key
            .clone()
    }

    #[test]
    fn summarizing_collects_the_positions_templates() {
        // PART-021: the positions' templates go to the assembly, as often as their quantity;
        // a module gets a device box first; summarizing again replaces the summary, the
        // part's own templates stay.
        use crate::function_template as ft;
        let (mut s, root) = db();
        let coil = part(&mut s, root, "COIL", RecordType::Component);
        let (_, c) = ft::add(&s.doc, coil, &exact("/coil/coil_2")).unwrap();
        s.commit("t", vec![c]).unwrap();
        let module = part(&mut s, root, "MOD", RecordType::Module);
        let (_, c) = POSITIONS.add(
            &s.doc,
            module,
            &[
                (POS_PART_KEY, t("COIL")),
                (POS_QUANTITY_KEY, Value::Int(2)),
                (POS_DT_ID_KEY, t("1")),
            ],
        );
        s.commit("pos", vec![c]).unwrap();
        s.commit("sum", summarize(&s.doc, module).unwrap()).unwrap();
        let ts = ft::templates(&s.doc, module);
        assert_eq!(ts.len(), 3, "a device box and the coil twice");
        assert_eq!(ts[0].text(ft::DEFINITION_KEY), crate::boxes::DEVICE_BOX_KEY);
        s.commit("again", summarize(&s.doc, module).unwrap())
            .unwrap();
        assert_eq!(
            ft::templates(&s.doc, module).len(),
            3,
            "replaced, not added"
        );
        let plain = s.doc.get(coil).unwrap().id;
        assert!(
            summarize(&s.doc, plain).is_err(),
            "a component has no positions"
        );
    }

    #[test]
    fn accessories_assemblies_and_modules_in_device_selection() {
        // PART-022 acceptance: a list marked "insert completely" and required gives all its
        // parts; PART-023 acceptance: an assembly broken up at level 1 gives the device its
        // component part numbers; FUN-038: a module's positions go to the functions named
        // by DT ID or DT.
        let (mut s, root) = db();
        let main = part(&mut s, root, "MAIN", RecordType::Component);
        for n in ["CAP_R", "CAP_G", "LAMP"] {
            let p = part(&mut s, root, n, RecordType::Component);
            s.commit(
                "acc",
                vec![Change::set(p, IS_ACCESSORY_KEY, Value::Bool(true))],
            )
            .unwrap();
        }
        let (l, c) = new_list(&s.doc, root);
        s.commit("list", vec![c]).unwrap();
        s.commit(
            "complete",
            vec![
                Change::set(l, LIST_NAME_KEY, t("Caps")),
                Change::set(l, LIST_COMPLETE_KEY, Value::Bool(true)),
            ],
        )
        .unwrap();
        for n in ["CAP_R", "CAP_G"] {
            let (_, c) = ENTRIES.add(&s.doc, l, &[(ENTRY_PART_KEY, t(n))]);
            s.commit("e", vec![c]).unwrap();
        }
        for (n, required) in [("Caps", true), ("LAMP", false)] {
            let (_, c) = ACCESSORIES.add(
                &s.doc,
                main,
                &[
                    (ACC_PART_KEY, t(n)),
                    (ACC_REQUIRED_KEY, Value::Bool(required)),
                ],
            );
            s.commit("a", vec![c]).unwrap();
        }
        let o = offers(&s.doc, s.doc.get(main).unwrap());
        assert_eq!(o.len(), 2);
        assert_eq!(
            preselected(&o),
            [
                ("CAP_R".to_string(), String::new()),
                ("CAP_G".to_string(), String::new())
            ],
            "the optional lamp waits for a click"
        );
        // An assembly broken up during selection.
        let asm = part(&mut s, root, "ASM", RecordType::Assembly);
        let (_, c) = POSITIONS.add(
            &s.doc,
            asm,
            &[(POS_PART_KEY, t("LAMP")), (POS_QUANTITY_KEY, Value::Int(3))],
        );
        s.commit("pos", vec![c]).unwrap();
        let a = s.doc.get(asm).unwrap();
        assert_eq!(for_selection(&s.doc, a), [("ASM".into(), String::new(), 1)]);
        s.commit(
            "break",
            vec![Change::set(asm, BREAK_UP_SELECTION_KEY, Value::Bool(true))],
        )
        .unwrap();
        let a = s.doc.get(asm).unwrap();
        assert_eq!(
            for_selection(&s.doc, a),
            [("LAMP".into(), String::new(), 3)]
        );
        assert!(!distributes(a));
        // A module's positions at the functions inside its box.
        let module = part(&mut s, root, "MOD", RecordType::Module);
        for (dt, id) in [("-K1", ""), ("", "7"), ("-K9", "")] {
            let (_, c) = POSITIONS.add(
                &s.doc,
                module,
                &[
                    (POS_PART_KEY, t("LAMP")),
                    (POS_DT_KEY, t(dt)),
                    (POS_DT_ID_KEY, t(id)),
                ],
            );
            s.commit("pos", vec![c]).unwrap();
        }
        let mut k1 = Object::new(crate::function::CLASS);
        k1.props
            .insert_raw(crate::identifier::Block::Device.key(), 0, t("K1"));
        let mut k7 = Object::new(crate::function::CLASS);
        k7.props.insert_raw("dt_id", 0, t("7"));
        let m = s.doc.get(module).unwrap();
        assert!(distributes(m));
        let (placed, left) = distribute(&s.doc, m, &[&k1, &k7]);
        assert_eq!(
            placed.iter().map(|(f, _)| *f).collect::<Vec<_>>(),
            [k1.id, k7.id]
        );
        assert_eq!(left, ["LAMP"]);
    }

    #[test]
    fn a_module_inserted_through_its_macro_goes_on_its_box_and_devices() {
        // PART-024 AC: the device box carries the module part, each device its subpart.
        // PART-023: an assembly stays on the main function; its DT ID positions go to the
        // macro's devices too, unless the assembly is placed distributed.
        let (mut s, root) = db();
        part(&mut s, root, "LAMP", RecordType::Component);
        let module = part(&mut s, root, "MOD", RecordType::Module);
        let assembly = part(&mut s, root, "ASM", RecordType::Assembly);
        for p in [module, assembly] {
            for (dt, id) in [("-K1", ""), ("", "7"), ("", "9")] {
                let (_, c) = POSITIONS.add(
                    &s.doc,
                    p,
                    &[
                        (POS_PART_KEY, t("LAMP")),
                        (POS_DT_KEY, t(dt)),
                        (POS_DT_ID_KEY, t(id)),
                    ],
                );
                s.commit("pos", vec![c]).unwrap();
            }
        }
        let mut b = Object::new(crate::function::CLASS);
        let box_definition = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::DeviceBox)
            .unwrap()
            .key
            .clone();
        b.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, t(&box_definition));
        let mut k1 = Object::new(crate::function::CLASS);
        k1.props
            .insert_raw(crate::identifier::Block::Device.key(), 0, t("K1"));
        k1.props
            .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(true));
        let mut k7 = Object::new(crate::function::CLASS);
        k7.props.insert_raw("dt_id", 0, t("7"));
        let fs = [&b, &k1, &k7];
        let lamp = ("LAMP".to_string(), String::new(), 1);
        let got = macro_parts(&s.doc, s.doc.get(module).unwrap(), &fs);
        assert_eq!(
            got,
            vec![
                (b.id, vec![("MOD".to_string(), String::new(), 1)]),
                (k1.id, vec![lamp.clone()]),
                (k7.id, vec![lamp.clone()]),
            ]
        );
        let got = macro_parts(&s.doc, s.doc.get(assembly).unwrap(), &fs);
        assert_eq!(
            got,
            vec![
                (
                    k1.id,
                    vec![("ASM".to_string(), String::new(), 1), lamp.clone()]
                ),
                (k7.id, vec![lamp]),
            ]
        );
        s.commit(
            "distributed",
            vec![Change::set(
                assembly,
                DISTRIBUTED_ASSEMBLY_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        let got = macro_parts(&s.doc, s.doc.get(assembly).unwrap(), &fs);
        assert_eq!(got.len(), 1);
    }

    #[test]
    fn break_up_takes_the_part_then_the_layers() {
        // PART-025 acceptance: module set to "no" with project setting "yes": the parts list
        // keeps the module as one line.
        let key = BREAK_UP_KEYS[0];
        let mut m = Object::new(parts::CLASS);
        let project_yes = [None, Some(Setting::Yes(1))];
        assert_eq!(break_up(&m, key, &project_yes), Setting::Yes(1));
        m.props.insert_raw(key, 0, Value::Int(BreakUp::No.code()));
        assert_eq!(break_up(&m, key, &project_yes), Setting::No);
        m.props.insert_raw(key, 0, Value::Int(BreakUp::Yes.code()));
        m.props.insert_raw(LEVEL_KEY, 0, Value::Int(2));
        assert_eq!(break_up(&m, key, &[Some(Setting::No)]), Setting::Yes(2));
        assert_eq!(break_up(&Object::new(parts::CLASS), key, &[]), Setting::No);
    }

    #[test]
    fn a_block_has_the_rows_all_its_records_have() {
        // EDT-044 acceptance: three parts with 2, 3 and 2 accessory rows show two editable
        // rows, row i of each.
        let (mut s, root) = db();
        let mut ids = Vec::new();
        for (n, count) in [("A", 2), ("B", 3), ("C", 2)] {
            let p = part(&mut s, root, n, RecordType::Component);
            for _ in 0..count {
                let (_, c) = ACCESSORIES.add(&s.doc, p, &[]);
                s.commit("acc", vec![c]).unwrap();
            }
            ids.push(p);
        }
        let block = ACCESSORIES.block(&s.doc, &ids);
        assert_eq!(block.len(), 2);
        assert!(block.iter().all(|row| row.len() == 3));
        assert_eq!(block[1][1].id, ACCESSORIES.of(&s.doc, ids[1])[1].id);
        assert!(ACCESSORIES.block(&s.doc, &[]).is_empty());
    }
}
