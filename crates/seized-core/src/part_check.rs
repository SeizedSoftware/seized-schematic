//! Checks on part master data (T5.32, ADR-0070; spec PART-019): the message class 028 run
//! over the parts of a parts database, their messages kept in the database. Only "offline"
//! and "no" apply (RPT-004).

use std::collections::BTreeMap;

use crate::check::{Category, CheckContext, CheckType, Finding, Rule};
use crate::object::Object;
use crate::parts::{self, Part};

fn finding(o: &Object, args: Vec<String>) -> Finding {
    Finding {
        object: Some(o.id),
        page: None,
        at: None,
        args,
        related: Vec::new(),
    }
}

/// The message class of the part master data checks.
pub const CLASS: u32 = 28;

/// The checks a part must pass before it goes to the cloud (PART-038): duplicates, faulty
/// properties and duplicate ERP/PDM numbers.
pub const BEFORE_UPLOAD: [u32; 4] = [28001, 28002, 28003, 28005];

/// The parts of the context in scope, in their stored order.
fn scoped<'a>(ctx: &'a CheckContext<'_>) -> impl Iterator<Item = &'a Object> {
    parts::parts(ctx.doc).filter(move |o| ctx.in_scope(o))
}

/// 028001: a part number and variant stored twice.
struct Duplicate;

impl Rule for Duplicate {
    fn number(&self) -> u32 {
        28001
    }
    fn text(&self) -> &'static str {
        "Part {1} exists more than once"
    }
    fn help(&self) -> &'static str {
        "Two records share a part number and variant, so a project cannot tell which one it uses. Delete or renumber one of them."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let mut seen: BTreeMap<(String, String), u32> = BTreeMap::new();
        let mut out = Vec::new();
        for o in parts::parts(ctx.doc) {
            let p = Part(o);
            let n = seen
                .entry((p.number().to_string(), p.variant().to_string()))
                .or_default();
            *n += 1;
            if *n > 1 && ctx.in_scope(o) {
                out.push(finding(o, vec![p.label()]));
            }
        }
        out
    }
}

/// 028002: a part whose identity is not valid (PART-011): no number, a number beyond its
/// length or a variant over three characters; or a variant without designation where the
/// number has several.
struct FaultyIdentity;

impl Rule for FaultyIdentity {
    fn number(&self) -> u32 {
        28002
    }
    fn text(&self) -> &'static str {
        "Part {1}: {2}"
    }
    fn help(&self) -> &'static str {
        "The part's number or variant is not valid: a part needs a number of at most 96 characters, and a variant of at most three; where a number has several variants, each needs its designation. Correct the part's identity."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let mut out = Vec::new();
        for o in scoped(ctx) {
            let p = Part(o);
            let problem = match parts::identity(p.number(), p.variant()) {
                Err(e) => Some(e),
                Ok((n, _)) if n != p.number() => Some(format!(
                    "the part number has more than {} characters or surrounding blanks",
                    parts::NUMBER_LENGTH
                )),
                Ok((_, v)) if v != p.variant() => {
                    Some("the variant has surrounding blanks".to_string())
                }
                Ok(_) => None,
            }
            .or_else(|| {
                (p.variant().is_empty() && parts::variants(ctx.doc, p.number()).len() > 1)
                    .then(|| "the variant designation is missing".to_string())
            });
            if let Some(e) = problem {
                out.push(finding(o, vec![p.label(), e]));
            }
        }
        out
    }
}

/// 028003: an ERP/PDM number used by parts of different part numbers.
struct DuplicateErp;

impl Rule for DuplicateErp {
    fn number(&self) -> u32 {
        28003
    }
    fn text(&self) -> &'static str {
        "ERP/PDM number {1} is used by parts {2} and {3}"
    }
    fn help(&self) -> &'static str {
        "An ERP/PDM number identifies one part in the business system; two part numbers carry it here. Give each part its own number."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let mut first: BTreeMap<String, &Object> = BTreeMap::new();
        let mut out = Vec::new();
        for o in parts::parts(ctx.doc) {
            let p = Part(o);
            for slot in 1..=parts::ERP_SLOTS {
                let erp = p.erp(slot).trim();
                if erp.is_empty() {
                    continue;
                }
                match first.get(erp) {
                    Some(f) if Part(f).number() != p.number() => {
                        if ctx.in_scope(o) {
                            out.push(finding(
                                o,
                                vec![erp.to_string(), Part(f).label(), p.label()],
                            ));
                        }
                    }
                    Some(_) => {}
                    None => {
                        first.insert(erp.to_string(), o);
                    }
                }
            }
        }
        out
    }
}

/// 028004: the variants of one part number with different ERP/PDM numbers.
struct ErpDiffersBetweenVariants;

impl Rule for ErpDiffersBetweenVariants {
    fn number(&self) -> u32 {
        28004
    }
    fn text(&self) -> &'static str {
        "Part {1}: its variants have different ERP/PDM numbers"
    }
    fn help(&self) -> &'static str {
        "The variants of one part number are one article in the business system and share its ERP/PDM number. Make them agree."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let mut by_number: BTreeMap<&str, Vec<&Object>> = BTreeMap::new();
        for o in parts::parts(ctx.doc) {
            by_number.entry(Part(o).number()).or_default().push(o);
        }
        let mut out = Vec::new();
        for (number, list) in by_number {
            let first = Part(list[0]).erp(1);
            if let Some(o) = list
                .iter()
                .skip(1)
                .find(|o| Part(o).erp(1) != first && ctx.in_scope(o))
            {
                out.push(finding(o, vec![number.to_string()]));
            }
        }
        out
    }
}

/// 028005: values under part properties the database defines no property for.
struct UndefinedProperty;

impl Rule for UndefinedProperty {
    fn number(&self) -> u32 {
        28005
    }
    fn text(&self) -> &'static str {
        "Part {1}: property {2} has no definition"
    }
    fn help(&self) -> &'static str {
        "The part holds a value under a user-defined property the database does not define, for example data from an older database. Define the property, or delete the value."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let registry =
            crate::user_properties::registry(crate::props::PropertyRegistry::shared(), ctx.doc);
        let mut out = Vec::new();
        for o in scoped(ctx) {
            for key in crate::part_properties::undefined(&registry, o) {
                out.push(finding(o, vec![Part(o).label(), key]));
            }
        }
        out
    }
}

/// The properties every part needs (RPT-013), with their names.
pub const MANDATORY: [(&str, &str); 5] = [
    ("part.type_number", "Type number"),
    ("part.order_number", "Order number"),
    ("part.part_designation_n", "Designation"),
    (parts::GENERIC_GROUP_KEY, "Generic product group"),
    (parts::GROUP_KEY, "Product group"),
];

/// Whether `v` holds something: text not blank, multilingual text in some language.
fn filled(v: &crate::value::Value) -> bool {
    use crate::value::Value;
    match v {
        Value::Text(t) => !t.trim().is_empty(),
        Value::MlText(m) => !m.is_empty(),
        _ => true,
    }
}

/// 028006: a mandatory property left empty (RPT-013).
struct EmptyMandatory;

impl Rule for EmptyMandatory {
    fn number(&self) -> u32 {
        28006
    }
    fn text(&self) -> &'static str {
        "Part {1}: {2} is empty"
    }
    fn help(&self) -> &'static str {
        "Parts are ordered and listed by their type number, order number, designation and product groups. Fill the property."
    }
    fn category(&self) -> Category {
        Category::Warning
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        let mut out = Vec::new();
        for o in scoped(ctx) {
            for (key, name) in MANDATORY {
                let filled = o.props.iter().any(|(k, _, v)| k == key && filled(v));
                if !filled {
                    out.push(finding(o, vec![Part(o).label(), name.to_string()]));
                }
            }
        }
        out
    }
}

/// 028007: a reference to master data the database lacks (RPT-013): an accessory naming
/// neither a part nor an accessory list, an assembly or module position naming no part, a
/// connection point pattern that does not exist.
struct MissingReference;

impl Rule for MissingReference {
    fn number(&self) -> u32 {
        28007
    }
    fn text(&self) -> &'static str {
        "Part {1}: {2} {3} does not exist"
    }
    fn help(&self) -> &'static str {
        "The part refers to a part, accessory list or connection point pattern the parts database does not hold, for example after it was deleted. Create it, or correct the reference."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        use crate::part_structure as ps;
        let mut out = Vec::new();
        for o in scoped(ctx) {
            let label = Part(o).label();
            let mut missing = |what: &str, name: String| {
                out.push(finding(o, vec![label.clone(), what.to_string(), name]));
            };
            for row in ctx.doc.children(o.id) {
                let name = |k: &str, v: &str| match row.text(v) {
                    "" => row.text(k).to_string(),
                    variant => format!("{} ({variant})", row.text(k)),
                };
                match row.class.as_str() {
                    ps::ACCESSORY_CLASS
                        if !row.text(ps::ACC_PART_KEY).is_empty()
                            && ps::target(ctx.doc, row).is_none() =>
                    {
                        missing("Accessory", name(ps::ACC_PART_KEY, ps::ACC_VARIANT_KEY));
                    }
                    ps::POSITION_CLASS
                        if !row.text(ps::POS_PART_KEY).is_empty()
                            && parts::find(
                                ctx.doc,
                                row.text(ps::POS_PART_KEY),
                                row.text(ps::POS_VARIANT_KEY),
                            )
                            .is_none() =>
                    {
                        missing("Position", name(ps::POS_PART_KEY, ps::POS_VARIANT_KEY));
                    }
                    _ => {}
                }
            }
            let pattern = o.text(crate::part_data::PATTERN_KEY);
            if !pattern.is_empty() && crate::part_data::pattern(ctx.doc, pattern).is_none() {
                missing("Connection point pattern", pattern.to_string());
            }
        }
        out
    }
}

/// 028008: a use case of safety-related values without a hierarchy level or without a
/// function range (PART-030: at least one of each).
struct IncompleteUseCase;

impl Rule for IncompleteUseCase {
    fn number(&self) -> u32 {
        28008
    }
    fn text(&self) -> &'static str {
        "Part {1}: use case {2} of the safety-related values lacks {3}"
    }
    fn help(&self) -> &'static str {
        "A use case of safety-related values needs at least one hierarchy level naming it and at least one function range: input (collect), logic (generate) or output (react). Complete the use case."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        use crate::part_structure as ps;
        let mut out = Vec::new();
        for o in scoped(ctx) {
            for (n, row) in ps::SAFETY_VALUES.of(ctx.doc, o.id).into_iter().enumerate() {
                let level = ps::SAFETY_LEVEL_KEYS
                    .iter()
                    .any(|k| row.get(k).is_some_and(filled));
                let range = ps::SAFETY_RANGE_KEYS
                    .iter()
                    .any(|k| matches!(row.get(k), Some(crate::value::Value::Bool(true))));
                for (ok, what) in [(level, "a hierarchy level"), (range, "a function range")] {
                    if !ok {
                        out.push(finding(
                            o,
                            vec![Part(o).label(), (n + 1).to_string(), what.to_string()],
                        ));
                    }
                }
            }
        }
        out
    }
}

/// The product subgroup of prefabricated cables (CAB-016).
pub const PREFABRICATED: &str = "prefabricated";

/// Whether `pin` names a pin of `module`'s plug positions (CAB-016): the position number
/// of a pin's function template, or a position's subordinate DT or DT ID with a pin
/// designation (`X1:2`).
fn names_pin(module: &[&Object], pin: &str) -> bool {
    use crate::part_structure as ps;
    let pin = pin.trim();
    if pin.parse::<u32>().is_ok_and(|n| n > 0) {
        return true;
    }
    let Some((device, designation)) = pin.rsplit_once(':') else {
        return false;
    };
    let device = device.trim().trim_start_matches('-');
    !designation.trim().is_empty()
        && module.iter().any(|row| {
            row.text(ps::POS_DT_KEY).trim().trim_start_matches('-') == device
                || row.text(ps::POS_DT_ID_KEY).trim() == device
        })
}

/// 028009: a conductor of a prefabricated cable without its pin assignment (CAB-016):
/// every conductor names the pin it starts at, and with plugs at both ends the pin it ends
/// at; a name must address a plug position.
struct PrefabricatedPins;

impl Rule for PrefabricatedPins {
    fn number(&self) -> u32 {
        28009
    }
    fn text(&self) -> &'static str {
        "Prefabricated cable {1}: conductor {2} {3}"
    }
    fn help(&self) -> &'static str {
        "A prefabricated cable assigns each conductor to a pin of its plug parts: the start always, the end too when the cable has a plug at both ends. A pin is named by the position of its function template, or by the plug's subordinate DT or DT ID and the pin designation (X1:2). Correct the conductor's start or end."
    }
    fn category(&self) -> Category {
        Category::Error
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<crate::check::Finding> {
        use crate::part_structure as ps;
        let mut out = Vec::new();
        for o in scoped(ctx) {
            if o.text(parts::SUBGROUP_KEY) != PREFABRICATED || !ps::has_positions(o) {
                continue;
            }
            let plugs = ps::POSITIONS.of(ctx.doc, o.id);
            let double = plugs.len() >= 2;
            for (n, t) in crate::cable_parts::conductors(ctx.doc, o.id)
                .into_iter()
                .enumerate()
            {
                let mut fault = |what: String| {
                    out.push(finding(o, vec![Part(o).label(), (n + 1).to_string(), what]));
                };
                for (key, end, needed) in [
                    ("func_tpl.conductor_start", "start", true),
                    ("func_tpl.conductor_end", "end", double),
                ] {
                    let pin = t.text(key);
                    if pin.trim().is_empty() {
                        if needed {
                            fault(format!("has no {end} pin"));
                        }
                    } else if !names_pin(&plugs, pin) {
                        fault(format!("names no plug pin at its {end}: {pin}"));
                    }
                }
            }
        }
        out
    }
}

use crate::parts::ASSET_ID_KEY;

fn replacement_of(o: &Object) -> &str {
    o.text(crate::parts::REPLACEMENT_KEY).trim()
}

/// A rule over the parts in scope, as one function: number, text, help, category, check.
struct PartRule {
    number: u32,
    text: &'static str,
    help: &'static str,
    category: Category,
    check: fn(&CheckContext<'_>) -> Vec<Finding>,
}

impl Rule for PartRule {
    fn number(&self) -> u32 {
        self.number
    }
    fn text(&self) -> &'static str {
        self.text
    }
    fn help(&self) -> &'static str {
        self.help
    }
    fn category(&self) -> Category {
        self.category
    }
    fn allowed(&self) -> &'static [CheckType] {
        &[CheckType::No, CheckType::Offline]
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Vec<Finding> {
        (self.check)(ctx)
    }
}

/// 028010 (NEWS-003 a): parts whose replacements lead back to them.
fn replacement_cycles(ctx: &CheckContext<'_>) -> Vec<Finding> {
    let next: BTreeMap<&str, &str> = parts::parts(ctx.doc)
        .map(|o| (Part(o).number(), replacement_of(o)))
        .filter(|(_, r)| !r.is_empty())
        .collect();
    scoped(ctx)
        .filter(|o| {
            let start = Part(o).number();
            let mut at = start;
            // A cycle through `start` returns to it within as many steps as there are links.
            for _ in 0..=next.len() {
                match next.get(at) {
                    Some(n) if *n == start => return true,
                    Some(n) => at = n,
                    None => return false,
                }
            }
            false
        })
        .map(|o| finding(o, vec![Part(o).label(), replacement_of(o).to_string()]))
        .collect()
}

/// 028011 (NEWS-003 b): discontinued parts without a replacement.
fn discontinued_without_replacement(ctx: &CheckContext<'_>) -> Vec<Finding> {
    scoped(ctx)
        .filter(|o| crate::bom::discontinued(o) && replacement_of(o).is_empty())
        .map(|o| finding(o, vec![Part(o).label()]))
        .collect()
}

/// 028012 (NEWS-003 c): a replacement named on a part that is not discontinued.
fn replacement_not_discontinued(ctx: &CheckContext<'_>) -> Vec<Finding> {
    scoped(ctx)
        .filter(|o| !crate::bom::discontinued(o) && !replacement_of(o).is_empty())
        .map(|o| finding(o, vec![Part(o).label(), replacement_of(o).to_string()]))
        .collect()
}

/// 028013 (NEWS-003 d): a discontinued part's replacement is not in the database.
fn missing_replacement(ctx: &CheckContext<'_>) -> Vec<Finding> {
    let numbers: std::collections::BTreeSet<&str> =
        parts::parts(ctx.doc).map(|o| Part(o).number()).collect();
    scoped(ctx)
        .filter(|o| {
            let r = replacement_of(o);
            crate::bom::discontinued(o) && !r.is_empty() && !numbers.contains(r)
        })
        .map(|o| finding(o, vec![Part(o).label(), replacement_of(o).to_string()]))
        .collect()
}

/// The parts by global asset ID, those with one.
fn by_asset_id<'a>(ctx: &'a CheckContext<'_>) -> BTreeMap<&'a str, Vec<&'a Object>> {
    let mut m: BTreeMap<&str, Vec<&Object>> = BTreeMap::new();
    for o in parts::parts(ctx.doc) {
        let id = o.text(ASSET_ID_KEY).trim();
        if !id.is_empty() {
            m.entry(id).or_default().push(o);
        }
    }
    m
}

/// 028014 (NEWS-004 a): one asset ID on parts of different part numbers.
fn shared_asset_id(ctx: &CheckContext<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for (id, list) in by_asset_id(ctx) {
        let numbers: std::collections::BTreeSet<&str> =
            list.iter().map(|o| Part(o).number()).collect();
        if numbers.len() > 1 {
            let all = numbers.iter().copied().collect::<Vec<_>>().join(", ");
            out.extend(
                list.iter()
                    .filter(|o| ctx.in_scope(o))
                    .map(|o| finding(o, vec![id.to_string(), all.clone()])),
            );
        }
    }
    out
}

/// The variants of each part number, those with several.
fn variants<'a>(ctx: &'a CheckContext<'_>) -> Vec<(&'a str, Vec<&'a Object>)> {
    let mut m: BTreeMap<&str, Vec<&Object>> = BTreeMap::new();
    for o in parts::parts(ctx.doc) {
        m.entry(Part(o).number()).or_default().push(o);
    }
    m.into_iter().filter(|(_, v)| v.len() > 1).collect()
}

/// 028015 (NEWS-004 b): variants of one part sharing an asset ID.
fn asset_id_shared_by_variants(ctx: &CheckContext<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for (number, list) in variants(ctx) {
        let ids: Vec<&str> = list
            .iter()
            .map(|o| o.text(ASSET_ID_KEY).trim())
            .filter(|id| !id.is_empty())
            .collect();
        let shared = ids
            .iter()
            .any(|id| ids.iter().filter(|x| *x == id).count() > 1);
        if shared && let Some(o) = list.iter().find(|o| ctx.in_scope(o)) {
            out.push(finding(o, vec![number.to_string()]));
        }
    }
    out
}

/// 028016 (NEWS-004 c): variants of one part with different asset IDs.
fn asset_id_differs_between_variants(ctx: &CheckContext<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for (number, list) in variants(ctx) {
        let ids: std::collections::BTreeSet<&str> =
            list.iter().map(|o| o.text(ASSET_ID_KEY).trim()).collect();
        if ids.len() > 1
            && let Some(o) = list.iter().find(|o| ctx.in_scope(o))
        {
            out.push(finding(o, vec![number.to_string()]));
        }
    }
    out
}

static REPLACEMENT_CYCLE: PartRule = PartRule {
    number: 28010,
    text: "Part {1}: its replacements lead back to it through {2}",
    help: "Discontinued parts name each other as replacements in a cycle, so no current part is ever reached (NEWS-003). Name a part that is still available.",
    category: Category::Error,
    check: replacement_cycles,
};
static NO_REPLACEMENT: PartRule = PartRule {
    number: 28011,
    text: "Part {1} is discontinued and names no replacement part",
    help: "A discontinued part should name the part that replaces it, so Exchange part can offer it (NEWS-003, PDAT-028).",
    category: Category::Warning,
    check: discontinued_without_replacement,
};
static NOT_DISCONTINUED: PartRule = PartRule {
    number: 28012,
    text: "Part {1} names replacement part {2} but is not discontinued",
    help: "Only discontinued parts are replaced (NEWS-003). Mark the part discontinued, or remove the replacement part.",
    category: Category::Warning,
    check: replacement_not_discontinued,
};
static MISSING_REPLACEMENT: PartRule = PartRule {
    number: 28013,
    text: "Part {1}: replacement part {2} is not in the parts database",
    help: "The replacement part named does not exist here (NEWS-003). Create it, or correct the number.",
    category: Category::Error,
    check: missing_replacement,
};
static SHARED_ASSET_ID: PartRule = PartRule {
    number: 28014,
    text: "Global asset ID {1} is used by parts {2}",
    help: "A global asset ID links one part to external systems (NEWS-004). Give each part its own.",
    category: Category::Error,
    check: shared_asset_id,
};
static VARIANTS_SHARE_ASSET_ID: PartRule = PartRule {
    number: 28015,
    text: "Part {1}: several variants carry the same global asset ID",
    help: "Variants that are different articles need their own asset IDs (NEWS-004); variants that exist only for technical reasons may share one.",
    category: Category::Note,
    check: asset_id_shared_by_variants,
};
static VARIANTS_DIFFER_IN_ASSET_ID: PartRule = PartRule {
    number: 28016,
    text: "Part {1}: its variants have different global asset IDs",
    help: "Variants that exist only for technical reasons (for example other function templates) should carry one asset ID, so one data sheet is reached (NEWS-004).",
    category: Category::Warning,
    check: asset_id_differs_between_variants,
};

/// The part master data checks (PART-019, RPT-013).
pub fn rules() -> &'static [&'static dyn Rule] {
    static RULES: [&dyn Rule; 16] = [
        &Duplicate,
        &FaultyIdentity,
        &DuplicateErp,
        &ErpDiffersBetweenVariants,
        &UndefinedProperty,
        &EmptyMandatory,
        &MissingReference,
        &IncompleteUseCase,
        &PrefabricatedPins,
        &REPLACEMENT_CYCLE,
        &NO_REPLACEMENT,
        &NOT_DISCONTINUED,
        &MISSING_REPLACEMENT,
        &SHARED_ASSET_ID,
        &VARIANTS_SHARE_ASSET_ID,
        &VARIANTS_DIFFER_IN_ASSET_ID,
    ];
    &RULES
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Run, run_rules};
    use crate::command::{Change, Session};
    use crate::object::{Document, ObjectId};
    use crate::props::PropertyRegistry;
    use crate::value::Value;

    #[test]
    fn duplicates_and_erp_numbers_are_reported_in_the_database() {
        // PART-019 acceptance: two parts with one ERP number are duplicates; the messages
        // stay in the parts database.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let mut ids: Vec<ObjectId> = Vec::new();
        for (n, v, erp) in [
            ("A", "", "E1"),
            ("B", "", "E1"),
            ("C", "1", "X"),
            ("C", "2", "Y"),
        ] {
            let (id, mut c) = parts::new_part(&s.doc, root_id, n, v).unwrap();
            if let Change::Insert(o) = &mut c {
                o.props
                    .insert_raw(parts::ERP_KEY, 1, Value::Text(erp.into()));
            }
            s.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let c = crate::device_tag::Completion::default();
        let ctx = CheckContext {
            doc: &s.doc,
            completion: &c,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let scheme = BTreeMap::new();
        let ran = run_rules(
            &ctx,
            &Run {
                scheme_name: "Default",
                scheme: &scheme,
                limit: 100,
                now: 0,
                version: "1",
                clock: None,
                contributed: &[],
            },
            rules(),
        )
        .unwrap();
        // Only the selected parts: C's are not.
        let selected = CheckContext {
            objects: Some(vec![ids[0], ids[1]]),
            ..ctx
        };
        assert!(
            rules()
                .iter()
                .find(|r| r.number() == 28004)
                .unwrap()
                .check(&selected)
                .is_empty()
        );
        s.commit("check", ran.changes).unwrap();
        let numbers: Vec<u32> = crate::check::messages(&s.doc)
            .iter()
            .map(|m| m.number)
            .collect();
        assert!(numbers.contains(&28003), "{numbers:?}");
        assert!(numbers.contains(&28004), "{numbers:?}");
        assert!(!numbers.contains(&28001));
        let erp = crate::check::messages(&s.doc)
            .into_iter()
            .find(|m| m.number == 28003)
            .unwrap();
        assert_eq!(erp.object, Some(ids[1]));
        assert_eq!(
            crate::check::rule(28003).unwrap().text(),
            "ERP/PDM number {1} is used by parts {2} and {3}"
        );
    }

    #[test]
    fn empty_order_numbers_and_missing_references_are_found() {
        // RPT-013 acceptance: a part lacking an order number is reported; an accessory naming
        // no part is a missing reference.
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (id, mut c) = parts::new_part(&s.doc, root_id, "A", "").unwrap();
        if let Change::Insert(o) = &mut c {
            for (k, _) in MANDATORY {
                o.props.insert_raw(k, 0, Value::Text("x".into()));
            }
            o.props
                .insert_raw("part.order_number", 0, Value::Text(" ".into()));
            o.props.insert_raw(
                "part.part_designation_n",
                1,
                Value::MlText(crate::value::MlText::single(
                    crate::value::Lang::new("en"),
                    "Contactor",
                )),
            );
        }
        let mut acc = Object::new(crate::part_structure::ACCESSORY_CLASS);
        acc.parent = Some(id);
        acc.props.insert_raw(
            crate::part_structure::ACC_PART_KEY,
            0,
            Value::Text("Gone".into()),
        );
        s.commit_system("p", vec![c, Change::Insert(acc)]).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let completion = crate::device_tag::Completion::default();
        let ctx = CheckContext {
            doc: &s.doc,
            completion: &completion,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let empty: Vec<Vec<String>> = EmptyMandatory
            .check(&ctx)
            .into_iter()
            .map(|f| f.args)
            .collect();
        assert_eq!(
            empty,
            vec![vec!["A".to_string(), "Order number".to_string()]]
        );
        let missing: Vec<Vec<String>> = MissingReference
            .check(&ctx)
            .into_iter()
            .map(|f| f.args)
            .collect();
        assert_eq!(
            missing,
            vec![vec![
                "A".to_string(),
                "Accessory".to_string(),
                "Gone".to_string()
            ]]
        );
    }

    #[test]
    fn a_use_case_needs_a_level_and_a_range() {
        // PART-030: at least one hierarchy level and one function range per use case.
        use crate::part_structure as ps;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (id, c) = parts::new_part(&s.doc, root_id, "A", "").unwrap();
        s.commit_system("p", vec![c]).unwrap();
        let (_, c) =
            ps::SAFETY_VALUES.add(&s.doc, id, &[(ps::SAFETY_RANGE_KEYS[0], Value::Bool(true))]);
        s.commit_system("u", vec![c]).unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let completion = crate::device_tag::Completion::default();
        let ctx = CheckContext {
            doc: &s.doc,
            completion: &completion,
            settings: &settings,
            pages: None,
            objects: None,
        };
        let found: Vec<Vec<String>> = IncompleteUseCase
            .check(&ctx)
            .into_iter()
            .map(|f| f.args)
            .collect();
        assert_eq!(
            found,
            vec![vec![
                "A".to_string(),
                "1".to_string(),
                "a hierarchy level".to_string()
            ]]
        );
    }

    #[test]
    fn prefabricated_conductors_name_their_pins() {
        // CAB-016: a double-layer prefabricated cable's conductor needs a start and an end
        // naming a plug pin.
        use crate::part_structure as ps;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (m, mut c) = parts::new_part(&s.doc, root_id, "CAB", "").unwrap();
        if let Change::Insert(o) = &mut c {
            o.props.insert_raw(
                parts::RECORD_TYPE_KEY,
                0,
                Value::Int(crate::format::Choice::code(parts::RecordType::Module)),
            );
            o.props
                .insert_raw(parts::SUBGROUP_KEY, 0, Value::Text(PREFABRICATED.into()));
        }
        s.commit_system("m", vec![c]).unwrap();
        for dt in ["X1", "X2"] {
            let (_, c) = ps::POSITIONS.add(&s.doc, m, &[(ps::POS_DT_KEY, Value::Text(dt.into()))]);
            s.commit_system("pos", vec![c]).unwrap();
        }
        let conductor = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Connection
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let (t, c) = crate::function_template::add(&s.doc, m, &conductor).unwrap();
        s.commit_system("t", vec![c]).unwrap();
        s.commit_system(
            "start",
            vec![Change::set(
                t,
                "func_tpl.conductor_start",
                Value::Text("X1:1".into()),
            )],
        )
        .unwrap();
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let completion = crate::device_tag::Completion::default();
        let found = |s: &Session| -> Vec<String> {
            let ctx = CheckContext {
                doc: &s.doc,
                completion: &completion,
                settings: &settings,
                pages: None,
                objects: None,
            };
            PrefabricatedPins
                .check(&ctx)
                .into_iter()
                .map(|f| f.args[2].clone())
                .collect()
        };
        assert_eq!(found(&s), ["has no end pin"]);
        s.commit_system(
            "end",
            vec![Change::set(
                t,
                "func_tpl.conductor_end",
                Value::Text("X9:1".into()),
            )],
        )
        .unwrap();
        assert_eq!(found(&s), ["names no plug pin at its end: X9:1"]);
        s.commit_system(
            "end",
            vec![Change::set(
                t,
                "func_tpl.conductor_end",
                Value::Text("X2:1".into()),
            )],
        )
        .unwrap();
        assert!(found(&s).is_empty());
    }

    fn findings(doc: &Document, number: u32) -> Vec<ObjectId> {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let c = crate::device_tag::Completion::default();
        let ctx = CheckContext {
            doc,
            completion: &c,
            settings: &settings,
            pages: None,
            objects: None,
        };
        rules()
            .iter()
            .find(|r| r.number() == number)
            .unwrap()
            .check(&ctx)
            .into_iter()
            .filter_map(|f| f.object)
            .collect()
    }

    fn database(parts_: &[(&str, &str, bool, &str, &str)]) -> (Document, Vec<ObjectId>) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let mut ids = Vec::new();
        for (n, v, disc, repl, asset) in parts_ {
            let (id, mut c) = parts::new_part(&s.doc, root_id, n, v).unwrap();
            if let Change::Insert(o) = &mut c {
                o.props
                    .insert_raw(parts::DISCONTINUED_KEY, 0, Value::Bool(*disc));
                o.props.insert_raw(
                    crate::parts::REPLACEMENT_KEY,
                    0,
                    Value::Text((*repl).into()),
                );
                o.props
                    .insert_raw(ASSET_ID_KEY, 0, Value::Text((*asset).into()));
            }
            s.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        (s.doc, ids)
    }

    #[test]
    fn a_replacement_cycle_is_reported() {
        // NEWS-003 AC: A names B and B names A; both are reported.
        let (doc, ids) = database(&[("A", "", true, "B", ""), ("B", "", true, "A", "")]);
        assert_eq!(findings(&doc, 28010), ids);
        // A discontinued naming B, B current: no finding of any of the four.
        let (doc, _) = database(&[("A", "", true, "B", ""), ("B", "", false, "", "")]);
        for n in 28010..=28013 {
            assert!(findings(&doc, n).is_empty(), "{n}");
        }
        // The other three.
        let (doc, ids) = database(&[
            ("A", "", true, "", ""),
            ("B", "", false, "C", ""),
            ("C", "", true, "Z", ""),
        ]);
        assert_eq!(findings(&doc, 28011), vec![ids[0]]);
        assert_eq!(findings(&doc, 28012), vec![ids[1]]);
        assert_eq!(findings(&doc, 28013), vec![ids[2]]);
    }

    #[test]
    fn global_asset_ids_are_checked_for_uniqueness_and_variants() {
        // NEWS-004 AC: two parts with one ID are both listed.
        let (doc, ids) = database(&[
            ("A", "", false, "", "urn:x"),
            ("B", "", false, "", "urn:x"),
            ("C", "1", false, "", "urn:c1"),
            ("C", "2", false, "", "urn:c2"),
            ("D", "1", false, "", "urn:d"),
            ("D", "2", false, "", "urn:d"),
        ]);
        assert_eq!(findings(&doc, 28014), vec![ids[0], ids[1]]);
        assert_eq!(findings(&doc, 28015), vec![ids[4]]);
        assert_eq!(findings(&doc, 28016), vec![ids[2]]);
    }
}
