//! The device navigator's tree (T3.9; spec FUN-013): the project's devices by structure
//! identifiers, each with its functions, placed or not. Functions without a DT come last,
//! under "Without DT"; graphical and external functions belong to no device (DEV-038) and
//! are not listed.

use crate::function::{self, Function};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::ObjectId;
use crate::page::NaturalKey;
use crate::symbol::POINT_DESIGNATION;
use crate::value::Value;

/// The user setting holding the block format shown after each function (UI-034 tree
/// format, ADR-0031).
pub const FORMAT_SETTING: &str = "user.devices.function_format";

/// The tree format stored in setting text `setting`; none when empty or unreadable.
pub fn format(setting: &str) -> Option<crate::block_format::BlockFormat> {
    crate::block_format::BlockFormat::from_text(setting)
        .ok()
        .filter(|f| !f.elements.is_empty())
}

/// One function of a device.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionRow {
    pub id: ObjectId,
    /// Its definition's name and its connection point designations, e.g. `NO contact 13¦14`.
    pub label: String,
    /// The page it is placed on; none when unplaced.
    pub page: Option<ObjectId>,
    pub main: bool,
    /// A safety function, marked in the navigator (DEV-051).
    pub safety: bool,
    /// Device-protected (DEV-063: marked in navigators).
    pub device_protected: bool,
    /// Change-protected, itself or through its page (DEV-062).
    pub change_protected: bool,
    /// Its function definition's key.
    pub definition: String,
    /// How it is represented (UI-020: the navigator's icon for it).
    pub representation: function::Representation,
    /// A check message is about it (RPT-007: the navigator's exclamation marker).
    pub faulty: bool,
}

/// One device: a DT with its functions, main function first.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRow {
    /// The full DT; empty for a function without one.
    pub tag: String,
    /// The device identifier with its sign, `-K1`.
    pub name: String,
    pub functions: Vec<FunctionRow>,
    /// Whether it has a problem (no or several main functions, FUN-001).
    pub problem: bool,
}

/// The devices of one structure, `=A1+K1`; an empty name for devices without structure
/// identifiers; `None` for the functions without a DT.
#[derive(Debug, Clone, PartialEq)]
pub struct StructureRow {
    /// The deepest structure block with a value (UI-020: the level's icon); none without.
    pub block: Option<Block>,
    pub name: Option<String>,
    pub devices: Vec<DeviceRow>,
}

/// The label of function `o`: its definition and connection point designations.
pub fn function_label(o: &crate::object::Object) -> String {
    let f = Function(o);
    let name = f.definition().map_or("?", |d| d.name()).to_string();
    let points: Vec<&str> = (1..=f.point_count())
        .filter_map(|n| o.props.get(POINT_DESIGNATION, n as u16))
        .filter_map(Value::as_text)
        .filter(|t| !t.is_empty())
        .collect();
    if points.is_empty() {
        name
    } else {
        format!("{name} {}", points.join("¦"))
    }
}

/// The tree, sorted naturally by structure and device identifier; functions main first,
/// then placed before unplaced, then by label. Each label ends with the values of the
/// `format` properties the function has (UI-034).
pub fn tree(
    ctx: &crate::derived::Context<'_>,
    format: Option<&crate::block_format::BlockFormat>,
) -> Vec<StructureRow> {
    let (doc, c) = (ctx.doc, &ctx.completion);
    let syntax = &c.syntax;
    let mut by_structure: std::collections::BTreeMap<String, (Option<Block>, Vec<DeviceRow>)> =
        Default::default();
    let mut untagged: Vec<DeviceRow> = Vec::new();
    let faulty: std::collections::BTreeSet<ObjectId> = crate::check::messages(doc)
        .into_iter()
        .filter_map(|m| m.object)
        .collect();
    for d in function::devices(doc, c) {
        let first = d.functions.first().and_then(|id| doc.get(*id));
        let block = |b: Block| first.map_or("", |o| Function(o).block(b));
        // ADR-0023: the structure levels are the blocks that identify the device.
        let identifying = |b: &Block| {
            *b != Block::Device
                && first.is_some_and(|o| c.structures.for_function(o).identifies(*b))
        };
        let structure = syntax.format_blocks(
            DEVICE_BLOCKS
                .iter()
                .filter(|b| identifying(b))
                .map(|b| (*b, block(*b))),
        );
        let deepest = DEVICE_BLOCKS
            .iter()
            .rfind(|b| identifying(b) && !block(**b).is_empty())
            .copied();
        let name = syntax.format_blocks([(Block::Device, block(Block::Device))]);
        let mut functions: Vec<FunctionRow> = d
            .functions
            .iter()
            .filter_map(|id| doc.get(*id))
            .map(|o| FunctionRow {
                id: o.id,
                label: {
                    let extra = format.map(|f| f.evaluate(ctx, o)).unwrap_or_default();
                    if extra.is_empty() {
                        function_label(o)
                    } else {
                        format!("{} – {extra}", function_label(o))
                    }
                },
                page: Function(o).is_placed(doc).then_some(o.parent).flatten(),
                main: Function(o).is_main(),
                safety: Function(o).flag(crate::function::Flag::Safety),
                device_protected: crate::protection::device(o),
                change_protected: crate::protection::protected(doc, o),
                definition: Function(o).definition_key().to_string(),
                representation: Function(o).representation(),
                faulty: faulty.contains(&o.id),
            })
            .collect();
        functions.sort_by(|a, b| {
            b.main
                .cmp(&a.main)
                .then(b.page.is_some().cmp(&a.page.is_some()))
                .then_with(|| NaturalKey::new(&a.label).cmp(&NaturalKey::new(&b.label)))
                .then(a.id.cmp(&b.id))
        });
        let row = DeviceRow {
            problem: !d.problems.is_empty() && !d.tag.is_empty(),
            tag: d.tag.clone(),
            name,
            functions,
        };
        if d.tag.is_empty() {
            untagged.push(row);
        } else {
            by_structure
                .entry(structure)
                .or_insert_with(|| (deepest, Vec::new()))
                .1
                .push(row);
        }
    }
    // FUN-021: a device group shows its pair cross-reference device's functions below the
    // multi-line main function's device, though their DTs differ.
    let groups: Vec<(ObjectId, ObjectId)> = doc
        .of_class(crate::props::class::GROUP)
        .filter(|g| crate::groups::is_device_group(g))
        .filter_map(|g| crate::groups::device_group_mains(doc, g.id))
        .collect();
    for (schematic, pair) in groups {
        // Both must be listed among tagged devices; else nothing moves.
        let listed = |id: ObjectId| {
            by_structure
                .values()
                .flat_map(|(_, d)| d.iter())
                .any(|d| d.functions.iter().any(|f| f.id == id))
        };
        if !listed(schematic) || !listed(pair) {
            continue;
        }
        let mut moved: Option<Vec<FunctionRow>> = None;
        for (_, devices) in by_structure.values_mut() {
            if let Some(k) = devices
                .iter()
                .position(|d| d.functions.iter().any(|f| f.id == pair))
                && !devices[k].functions.iter().any(|f| f.id == schematic)
            {
                moved = Some(devices.remove(k).functions);
                break;
            }
        }
        let Some(functions) = moved else { continue };
        if let Some(target) = by_structure
            .values_mut()
            .flat_map(|(_, d)| d.iter_mut())
            .find(|d| d.functions.iter().any(|f| f.id == schematic))
        {
            target.functions.extend(functions);
        }
    }
    by_structure.retain(|_, (_, d)| !d.is_empty());
    let mut out: Vec<StructureRow> = by_structure
        .into_iter()
        .map(|(name, (block, mut devices))| {
            devices.sort_by(|a, b| NaturalKey::new(&a.name).cmp(&NaturalKey::new(&b.name)));
            StructureRow {
                block,
                name: Some(name),
                devices,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |s: &StructureRow| s.name.clone().unwrap_or_default();
        NaturalKey::new(&key(a)).cmp(&NaturalKey::new(&key(b)))
    });
    if !untagged.is_empty() {
        untagged.sort_by(|a, b| {
            let l = |d: &DeviceRow| {
                d.functions
                    .first()
                    .map(|f| f.label.clone())
                    .unwrap_or_default()
            };
            NaturalKey::new(&l(a)).cmp(&NaturalKey::new(&l(b)))
        });
        out.push(StructureRow {
            block: None,
            name: None,
            devices: untagged,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::object::Object;

    fn function(
        s: &mut Session,
        parent: ObjectId,
        def: &str,
        blocks: &[(Block, &str)],
    ) -> ObjectId {
        let mut o = Object::new(function::CLASS);
        o.parent = Some(parent);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(def.into()));
        for (b, v) in blocks {
            o.props.insert_raw(b.key(), 0, Value::Text((*v).into()));
        }
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn devices_group_by_structure_and_sort_naturally() {
        let mut s = Session::new(
            crate::object::Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let page = Object::new(crate::props::class::PAGE);
        let page_id = page.id;
        s.commit("r", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let def = function_definitions_first();
        let k10 = function(&mut s, page_id, &def, &[(Block::Device, "K10")]);
        let k2 = function(&mut s, root_id, &def, &[(Block::Device, "K2")]);
        let a1 = function(
            &mut s,
            page_id,
            &def,
            &[(Block::FunctionalAssignment, "A1"), (Block::Device, "K1")],
        );
        let none = function(&mut s, root_id, &def, &[]);
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        // The default device structures: functional assignments identify.
        let mut ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        ctx.completion = Default::default();
        let t = tree(&ctx, None);
        let names: Vec<(Option<String>, Vec<String>)> = t
            .iter()
            .map(|r| {
                (
                    r.name.clone(),
                    r.devices.iter().map(|d| d.name.clone()).collect(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                (
                    Some(String::new()),
                    vec!["-K2".to_string(), "-K10".to_string()]
                ),
                (Some("==A1".to_string()), vec!["-K1".to_string()]),
                (None, vec![String::new()]),
            ]
        );
        let row = |id| {
            t.iter()
                .flat_map(|r| &r.devices)
                .flat_map(|d| &d.functions)
                .find(|f| f.id == id)
                .unwrap()
                .clone()
        };
        assert_eq!(row(k10).page, Some(page_id), "placed");
        assert_eq!(row(k2).page, None, "unplaced");
        assert_eq!(row(a1).page, Some(page_id));
        assert_eq!(row(none).page, None);
        // UI-020: what the navigator's icons show.
        let blocks: Vec<Option<Block>> = t.iter().map(|r| r.block).collect();
        assert_eq!(blocks, [None, Some(Block::FunctionalAssignment), None]);
        assert_eq!(row(k10).representation, function::Representation::MultiLine);
    }

    fn function_definitions_first() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Coil)
            .map(|d| d.key.clone())
            .unwrap()
    }

    #[test]
    fn a_device_group_lists_its_pair_cross_reference_under_the_multi_line_device() {
        // FUN-021 acceptance: grouping that fails the criteria explains why and makes no
        // group; a device group shows the pair cross-reference function below the
        // multi-line main function though their DTs differ.
        use crate::function::{MAIN_KEY, REPRESENTATION_KEY, Representation};
        use crate::groups;
        let mut s = Session::new(
            crate::object::Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = Object::new(crate::props::class::PROJECT);
        let page = Object::new(crate::props::class::PAGE);
        let page_id = page.id;
        s.commit("r", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let def = function_definitions_first();
        let k1 = function(&mut s, page_id, &def, &[(Block::Device, "K1")]);
        let q1 = function(&mut s, page_id, &def, &[(Block::Device, "Q1")]);
        let other = function(&mut s, page_id, &def, &[(Block::Device, "K9")]);
        let set = |s: &mut Session, id, main: bool, r: Representation| {
            s.commit(
                "set",
                vec![
                    Change::set(id, MAIN_KEY, Value::Bool(main)),
                    Change::set(id, REPRESENTATION_KEY, Value::Int(r.code())),
                ],
            )
            .unwrap();
        };
        set(&mut s, k1, true, Representation::MultiLine);
        set(&mut s, q1, true, Representation::PairCrossReference);
        set(&mut s, other, true, Representation::MultiLine);
        // Two multi-line main functions: refused, with the reason.
        let e = groups::check_device_group(&s.doc, &[k1, q1, other]).unwrap_err();
        assert!(e.contains("multi-line"), "{e}");
        // No pair cross-reference main function: refused.
        assert!(groups::check_device_group(&s.doc, &[k1]).is_err());
        groups::check_device_group(&s.doc, &[k1, q1]).unwrap();
        let (g, c) = groups::device_group(&s.doc, page_id, &[k1, q1]);
        s.commit("group", c).unwrap();
        assert!(groups::is_device_group(s.doc.get(g).unwrap()));
        assert_eq!(groups::device_group_of(&s.doc, q1), Some(g));
        assert_eq!(groups::device_group_mains(&s.doc, g), Some((k1, q1)));
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt =
            crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
        let mut ctx = crate::derived::Context::new(&s.doc, &settings, fmt);
        ctx.completion = Default::default();
        let t = tree(&ctx, None);
        let devices: Vec<(String, Vec<ObjectId>)> = t
            .iter()
            .flat_map(|r| &r.devices)
            .map(|d| (d.name.clone(), d.functions.iter().map(|f| f.id).collect()))
            .collect();
        assert_eq!(
            devices,
            [
                ("-K1".to_string(), vec![k1, q1]),
                ("-K9".to_string(), vec![other]),
            ]
        );
    }
}
