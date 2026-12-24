//! Function templates (T5.4; spec PART-021, FUN-020): the device definition of a part variant,
//! one template per function the device has. Templates are child objects of the variant,
//! ordered by their position; they carry no graphics, only what identifies a function (its
//! exact definition, connection point designations), its technical characteristics and PLC
//! data, and a description shown in brackets after the definition.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::parts;
use crate::value::Value;

pub const CLASS: &str = "function_template";
/// The function definition's key (`discipline/area/category/group/definition`).
pub const DEFINITION_KEY: &str = "func_tpl.function_definition";
/// The connection point designations, slot n for point n (identifying: an empty one
/// permits any in device comparison).
pub const DESIGNATIONS_KEY: &str = "func_tpl.connection_point_designations";
pub const DESCRIPTION_KEY: &str = "func_tpl.description";
pub const ITEM_KEY: &str = "func_tpl.item";
pub const TECHNICAL_KEY: &str = "func_tpl.technical_characteristics";
pub const PLC_ADDRESS_KEY: &str = "func_tpl.plc_address";
pub const SYMBOLIC_ADDRESS_KEY: &str = "func_tpl.symbolic_address";
pub const DATA_TYPE_KEY: &str = "func_tpl.data_type";
/// A PLC point's signal range (PLC-005), hand-written: given to the function on selection.
pub const SIGNAL_RANGE_KEY: &str = "func_tpl.signal_range";
/// The connection dimensions of a fluid device's or fitting's points (FLU-040), hand-written:
/// one line for all points, or a line per point, as the function's own.
pub const CONNECTION_DIMENSION_KEY: &str = "func_tpl.connection_dimension";
/// The terminal level the template is for (FUN-054); none for any.
pub const LEVEL_KEY: &str = "func_tpl.level";
/// The index for additional data, its first slot: a relay's contact or coil index, which the
/// pins of a harness library part carry too (HPRT-013).
pub const INDEX_KEY: &str = "func_tpl.index_for_additional_data";
/// The template's row in its part's list, from 1.
pub const POSITION_KEY: &str = "func_tpl.position";
/// Templates of a multi-line device that are placed together (FUN-028).
pub const TEMPLATE_GROUP_KEY: &str = "func_tpl.template_group_multi_line";

/// The templates of part variant `part`, in their order.
pub fn templates(doc: &Document, part: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(part).filter(|o| o.class == CLASS).collect();
    v.sort_by_key(|o| position(o));
    v
}

fn position(o: &Object) -> i64 {
    o.get(POSITION_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// Whether `part` is a mechanics part: it has exactly one template, which can be neither
/// added to nor deleted (PART-021).
pub fn is_mechanics(part: &Object) -> bool {
    part.text(parts::GENERIC_GROUP_KEY) == "mechanics"
}

/// A new template of exact definition `definition` at the end of part `part`'s list
/// (PART-021, FUN-020). General definitions stand for a group and are refused; a mechanics
/// part takes one template only.
pub fn add(doc: &Document, part: ObjectId, definition: &str) -> Result<(ObjectId, Change), String> {
    let p = doc
        .get(part)
        .filter(|o| o.class == parts::CLASS || o.class == crate::segments::CLASS)
        .ok_or("Function templates belong to a part variant")?;
    let mut o = Object::new(CLASS);
    o.parent = Some(part);
    o.props
        .insert_raw(DEFINITION_KEY, 0, Value::Text(definition.into()));
    if let Some(e) = check(&o) {
        return Err(e);
    }
    let existing = templates(doc, part);
    if is_mechanics(p) && !existing.is_empty() {
        return Err("A mechanics part has exactly one function template".into());
    }
    let next = existing.last().map_or(0, |t| position(t)) + 1;
    o.props.insert_raw(POSITION_KEY, 0, Value::Int(next));
    Ok((o.id, Change::Insert(o)))
}

/// Why template `t` cannot be kept: its definition is unknown or a general one (PART-021).
pub fn check(t: &Object) -> Option<String> {
    let key = t.text(DEFINITION_KEY);
    match crate::function_definitions::library().get(key) {
        None => Some(format!("No function definition {key}")),
        Some(d) if d.general => Some(format!(
            "{} is a general definition; a template needs an exact one",
            d.name()
        )),
        Some(_) => None,
    }
}

/// Deletes template `id`; the one template of a mechanics part stays (PART-021).
pub fn remove(doc: &Document, id: ObjectId) -> Result<Vec<Change>, String> {
    let t = doc
        .get(id)
        .filter(|o| o.class == CLASS)
        .ok_or("No template")?;
    let part = t.parent.and_then(|p| doc.get(p)).ok_or("No part")?;
    if is_mechanics(part) {
        return Err("The function template of a mechanics part cannot be deleted".into());
    }
    // The rows after it move up.
    let mut out = vec![Change::Remove(id)];
    for later in templates(doc, part.id)
        .into_iter()
        .filter(|o| position(o) > position(t))
    {
        out.push(Change::set(
            later.id,
            POSITION_KEY,
            Value::Int(position(later) - 1),
        ));
    }
    Ok(out)
}

/// Moves template `id` one row up (`up`) or down in its part's list.
pub fn shift(doc: &Document, id: ObjectId, up: bool) -> Vec<Change> {
    let Some(t) = doc.get(id) else {
        return Vec::new();
    };
    let Some(part) = t.parent else {
        return Vec::new();
    };
    let list = templates(doc, part);
    let Some(k) = list.iter().position(|o| o.id == id) else {
        return Vec::new();
    };
    let other = if up {
        k.checked_sub(1)
    } else {
        (k + 1 < list.len()).then_some(k + 1)
    };
    let Some(j) = other else {
        return Vec::new();
    };
    vec![
        Change::set(list[k].id, POSITION_KEY, Value::Int(position(list[j]))),
        Change::set(list[j].id, POSITION_KEY, Value::Int(position(list[k]))),
    ]
}

/// How a navigator shows template `t` (PART-021): its definition, with its description in
/// square brackets.
pub fn label(t: &Object, lang: &crate::value::Lang) -> String {
    let key = t.text(DEFINITION_KEY);
    let name = crate::function_definitions::library()
        .get(key)
        .map_or(key, |d| d.name());
    let description = t
        .get(DESCRIPTION_KEY)
        .and_then(Value::as_ml)
        .and_then(|m| m.get(lang, lang))
        .unwrap_or("");
    if description.is_empty() {
        name.to_string()
    } else {
        format!("{name} [{description}]")
    }
}

/// The connection point designations of template `t`, by point (empty: any).
pub fn designations(t: &Object) -> Vec<(u16, &str)> {
    t.props
        .iter()
        .filter(|(k, _, _)| *k == DESIGNATIONS_KEY)
        .filter_map(|(_, slot, v)| v.as_text().map(|s| (slot, s)))
        .filter(|(_, s)| !s.is_empty())
        .collect()
}

/// Whether a placement applies the template's connection points (PART-021): every one of
/// them is a point of the part's connection point pattern, or the pattern has none.
pub fn points_apply(t: &Object, pattern: &[String]) -> bool {
    pattern.is_empty()
        || designations(t)
            .iter()
            .all(|(_, d)| pattern.iter().any(|p| p == d))
}

/// Copies of the templates of part `from` under part `to`; `after` existing rows when they
/// are kept (PART-009: Paste data with "keep existing function templates").
pub fn copy_to(doc: &Document, from: ObjectId, to: ObjectId, keep: bool) -> Vec<Change> {
    let existing = templates(doc, to);
    let mut out: Vec<Change> = if keep {
        Vec::new()
    } else {
        existing.iter().map(|o| Change::Remove(o.id)).collect()
    };
    let start = if keep {
        existing.last().map_or(0, |t| position(t))
    } else {
        0
    };
    for (n, t) in templates(doc, from).into_iter().enumerate() {
        let mut c = Object::new(CLASS);
        c.parent = Some(to);
        for (k, slot, v) in t.props.iter() {
            c.props.insert_raw(k, slot, v.clone());
        }
        c.props
            .insert_raw(POSITION_KEY, 0, Value::Int(start + n as i64 + 1));
        out.push(Change::Insert(c));
    }
    out
}

/// The text a function value gives a template field.
fn plain(v: &Value) -> Option<String> {
    match v {
        Value::Text(t) => Some(t.clone()),
        Value::Int(n) => Some(n.to_string()),
        Value::Dec(d) => Some(d.to_string()),
        _ => None,
    }
}

/// The template a macro function makes (PART-021): its definition (an exact one), its
/// connection point designations and template data; no parent, no position.
fn template_of(f: &Object) -> Result<Object, String> {
    let mut t = Object::new(CLASS);
    t.props.insert_raw(
        DEFINITION_KEY,
        0,
        Value::Text(crate::function::Function(f).definition_key().to_string()),
    );
    if let Some(e) = check(&t) {
        return Err(e);
    }
    for (_, slot, v) in f
        .props
        .iter()
        .filter(|(k, _, _)| *k == crate::symbol::POINT_DESIGNATION)
    {
        if let Some(d) = v.as_text().map(str::trim).filter(|d| !d.is_empty()) {
            t.props
                .insert_raw(DESIGNATIONS_KEY, slot, Value::Text(d.to_string()));
        }
    }
    for (tk, fk) in crate::device_selection::TEMPLATE_DATA {
        if let Some(v) = f.get(fk).and_then(plain).filter(|v| !v.trim().is_empty()) {
            t.props.insert_raw(tk, 0, Value::Text(v));
        }
    }
    Ok(t)
}

/// What makes two templates the same function: definition and designations.
type Identity = (String, Vec<(u16, String)>);

/// The [`Identity`] of template `t`.
fn identity(t: &Object) -> Identity {
    (
        t.text(DEFINITION_KEY).to_string(),
        designations(t)
            .into_iter()
            .map(|(n, d)| (n, d.to_string()))
            .collect(),
    )
}

/// The device a schematic macro defines, as templates in order (PART-021, DEV-060).
/// `variants` are the macro's variants' elements, A first. The first must hold exactly one
/// main function; its template comes first, then one per other function of its device (the
/// same DT, in the main function's representation) in graphical order, top to bottom, left
/// to right. Each later variant adds the functions of that device it holds, until one holds
/// a function already taken (the same definition and designations, as another
/// representation of the device does): it and all later variants are ignored. The parts
/// stored on the main function are ignored. Templates carry positions from 1, no parent.
pub fn of_macro(variants: &[&[Object]]) -> Result<Vec<Object>, String> {
    use crate::function::{self, Function};
    let functions = |objects: &'_ [Object]| -> Vec<Object> {
        objects
            .iter()
            .filter(|o| o.class == function::CLASS)
            .filter(|o| Function(o).is_logical() && !Function(o).is_part_definition())
            .cloned()
            .collect()
    };
    let first = functions(variants.first().copied().unwrap_or_default());
    let mains: Vec<&Object> = first.iter().filter(|o| Function(o).is_main()).collect();
    let main = match mains.as_slice() {
        [m] => (*m).clone(),
        [] => return Err("The macro holds no main function".into()),
        _ => return Err("The macro holds several main functions".into()),
    };
    let device = |o: &Object| {
        crate::identifier::DEVICE_BLOCKS
            .iter()
            .all(|b| o.text(b.key()) == main.text(b.key()))
    };
    let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
    let ordered = |mut v: Vec<Object>| {
        v.sort_by(|a, b| {
            at(b)
                .y
                .total_cmp(&at(a).y)
                .then(at(a).x.total_cmp(&at(b).x))
        });
        v
    };
    let mut out = vec![template_of(&main)?];
    let others = first
        .iter()
        .filter(|o| o.id != main.id && device(o))
        .filter(|o| Function(o).representation() == Function(&main).representation())
        .cloned()
        .collect();
    for f in ordered(others) {
        out.push(template_of(&f)?);
    }
    for v in variants.iter().skip(1) {
        let more: Vec<Object> = ordered(functions(v).into_iter().filter(|o| device(o)).collect())
            .iter()
            .map(template_of)
            .collect::<Result<_, _>>()?;
        let taken: Vec<_> = out.iter().map(identity).collect();
        if more.iter().any(|t| taken.contains(&identity(t))) {
            break;
        }
        out.extend(more);
    }
    for (n, t) in out.iter_mut().enumerate() {
        t.props
            .insert_raw(POSITION_KEY, 0, Value::Int(n as i64 + 1));
    }
    Ok(out)
}

/// A part's templates overlaid by the variants of its macro (FUN-026, PLC-016), for New
/// device: see [`overlay`]. Returns the device to generate: the main template, the overlaid
/// templates in their order, then the macro functions that matched none, after them.
/// Templates not overlaid stay free. A `card` (PLC) is overlaid by the multi-line functions
/// of any device in the macro, and its templates without designations match nothing: only
/// their designations tell its points apart.
pub fn overlay_macro(
    templates: &[&Object],
    variants: &[&[Object]],
    card: bool,
) -> Result<Vec<Object>, String> {
    use crate::function::{self, Function, Representation};
    let main = crate::device_insert::main_template(templates);
    let made = variants
        .iter()
        .map(|v| {
            if !card {
                return in_order(v).into_iter().map(template_of).collect();
            }
            v.iter()
                .filter(|o| {
                    o.class == function::CLASS
                        && Function(o).representation() == Representation::MultiLine
                        && !Function(o).is_part_definition()
                })
                .map(template_of)
                .collect()
        })
        .collect::<Result<Vec<Vec<Object>>, String>>()?;
    let free = templates
        .iter()
        .copied()
        .filter(|t| !card || !designations(t).is_empty())
        .collect();
    let known = main.filter(|_| card).map(identity).into_iter().collect();
    let (mut out, leftovers) = overlay(free, known, made);
    if let Some(m) = main
        && !out.iter().any(|t| t.id == m.id)
    {
        out.push(m.clone());
    }
    out.sort_by_key(position);
    let mut next = templates.iter().map(|t| position(t)).max().unwrap_or(0);
    for mut t in leftovers {
        next += 1;
        t.props.insert_raw(POSITION_KEY, 0, Value::Int(next));
        out.push(t);
    }
    Ok(out)
}

/// The functions the other variants of a part's macro add to the device its `placed` variant
/// made (FUN-026, DEV-060), as templates: with templates those [`overlay`] gives; without,
/// the functions of each variant until one repeats a function the device has.
pub fn of_other_variants(
    templates: &[&Object],
    placed: &[&Object],
    variants: &[&[Object]],
) -> Result<Vec<Object>, String> {
    let known = placed
        .iter()
        .map(|f| template_of(f).map(|t| identity(&t)))
        .collect::<Result<Vec<_>, _>>()?;
    let made = variants
        .iter()
        .map(|v| in_order(v).into_iter().map(template_of).collect())
        .collect::<Result<Vec<Vec<Object>>, String>>()?;
    if templates.is_empty() {
        let mut out: Vec<Object> = Vec::new();
        for v in made {
            let repeats = |t: &Object| {
                let i = identity(t);
                known.contains(&i) || out.iter().any(|o| identity(o) == i)
            };
            if v.iter().any(repeats) {
                break;
            }
            out.extend(v);
        }
        return Ok(out);
    }
    let mut free: Vec<&Object> = templates.to_vec();
    for i in &known {
        if let Some(k) = free.iter().position(|t| identity(t) == *i) {
            free.remove(k);
        }
    }
    let (mut out, leftovers) = overlay(free, known, made);
    out.extend(leftovers);
    Ok(out)
}

/// The walk of macro variants over function templates (FUN-026, PLC-016): each function of
/// a variant (`variants`, as templates) takes the first `free` template of the same
/// definition and designations, which gets the macro's data where its own are empty. The
/// first variant matching none ends the walk. Returns the templates taken, and the functions
/// of the walked variants that matched none; of those, one an earlier variant or the device
/// so far (`known`) has is only another drawing of it and is left out.
fn overlay(
    mut free: Vec<&Object>,
    mut known: Vec<Identity>,
    variants: Vec<Vec<Object>>,
) -> (Vec<Object>, Vec<Object>) {
    let (mut taken, mut leftovers) = (Vec::new(), Vec::new());
    for v in variants {
        let before = taken.len();
        let mut rest = Vec::new();
        let here: Vec<Identity> = v.iter().map(identity).collect();
        for (m, i) in v.into_iter().zip(&here) {
            if let Some(k) = free.iter().position(|t| identity(t) == *i) {
                taken.push(filled(free.remove(k), &m));
            } else if !known.contains(i) {
                rest.push(m);
            }
        }
        if taken.len() == before {
            break;
        }
        leftovers.extend(rest);
        known.extend(here);
    }
    (taken, leftovers)
}

/// The functions of the device a macro variant's `objects` define, its main function first,
/// then graphically: the device of the main function, or of the first function without one.
fn in_order(objects: &[Object]) -> Vec<&Object> {
    use crate::function::{self, Function};
    let mut v: Vec<&Object> = objects
        .iter()
        .filter(|o| o.class == function::CLASS)
        .filter(|o| Function(o).is_logical() && !Function(o).is_part_definition())
        .collect();
    v.sort_by(|a, b| {
        let at = |o: &Object| crate::component::insertion_point(o).unwrap_or_default();
        Function(b)
            .is_main()
            .cmp(&Function(a).is_main())
            .then(at(b).y.total_cmp(&at(a).y))
            .then(at(a).x.total_cmp(&at(b).x))
    });
    let Some(first) = v.first().copied() else {
        return v;
    };
    v.retain(|o| {
        crate::identifier::DEVICE_BLOCKS
            .iter()
            .all(|b| o.text(b.key()) == first.text(b.key()))
    });
    v
}

/// Template `t` with the data of `made`, a macro function's template, where its own are empty.
fn filled(t: &Object, made: &Object) -> Object {
    let mut o = t.clone();
    for (key, _) in crate::device_selection::TEMPLATE_DATA {
        if o.text(key).trim().is_empty()
            && let Some(v) = made.get(key)
        {
            o.props.insert_raw(key, 0, v.clone());
        }
    }
    o
}

/// Assign function templates (PART-021): the templates of part `part` made anew from its
/// schematic macro, `objects` being one variant's elements ([`of_macro`]). The part's
/// previous templates go; a mechanics part keeps only the main function's.
pub fn from_macro(
    doc: &Document,
    part: ObjectId,
    objects: &[Object],
) -> Result<Vec<Change>, String> {
    let p = doc
        .get(part)
        .filter(|o| o.class == parts::CLASS)
        .ok_or("Function templates belong to a part variant")?;
    let mut made = of_macro(&[objects])?;
    if is_mechanics(p) {
        made.truncate(1);
    }
    let mut out: Vec<Change> = templates(doc, part)
        .iter()
        .map(|o| Change::Remove(o.id))
        .collect();
    for mut t in made {
        t.parent = Some(part);
        out.push(Change::Insert(t));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::PropertyRegistry;
    use crate::value::{Lang, MlText};

    fn exact(group_part: &str) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.key.contains(group_part))
            .map(|d| d.key.clone())
            .expect("a definition")
    }

    fn db() -> (Session, ObjectId, ObjectId) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard())
            .with_rules(Box::new(parts::Rules));
        let root = parts::new_database("T");
        let root_id = root.id;
        s.commit_system("db", vec![Change::Insert(root)]).unwrap();
        let (p, c) = parts::new_part(&s.doc, root_id, "K1", "").unwrap();
        s.commit("part", vec![c]).unwrap();
        (s, root_id, p)
    }

    #[test]
    fn three_template_rows_store_a_device_definition() {
        // FUN-020 acceptance: three rows applied store the definition, in order; PART-021:
        // general definitions are refused, the description shows in brackets.
        let (mut s, _, p) = db();
        let coil = exact("/coil/coil_2");
        let no = exact("/no_contact/no_contact_2");
        for key in [&coil, &no, &no] {
            let (_, c) = add(&s.doc, p, key).unwrap();
            s.commit("template", vec![c]).unwrap();
        }
        let list: Vec<ObjectId> = templates(&s.doc, p).iter().map(|o| o.id).collect();
        assert_eq!(list.len(), 3);
        assert_eq!(s.doc.get(list[0]).unwrap().text(DEFINITION_KEY), coil);
        let general = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.general)
            .unwrap();
        assert!(add(&s.doc, p, &general.key).is_err());
        // Typed over in the grid, the database's rules refuse it.
        let first = list[0];
        assert!(
            s.commit(
                "typed",
                vec![Change::set(
                    first,
                    DEFINITION_KEY,
                    Value::Text(general.key.clone())
                )]
            )
            .is_err()
        );
        let id = list[1];
        let mut m = MlText::default();
        m.set(Lang::new("en"), "main contact");
        s.commit(
            "d",
            vec![Change::set(id, DESCRIPTION_KEY, Value::MlText(m))],
        )
        .unwrap();
        assert!(label(s.doc.get(id).unwrap(), &Lang::new("en")).ends_with(" [main contact]"));
        // Moving up and deleting keep the positions dense.
        let c = shift(&s.doc, id, true);
        s.commit("up", c).unwrap();
        assert_eq!(templates(&s.doc, p)[0].id, id);
        let c = remove(&s.doc, id).unwrap();
        s.commit("remove", c).unwrap();
        let list = templates(&s.doc, p);
        assert_eq!(list.len(), 2);
        assert_eq!(position(list[0]), 1);
        assert_eq!(list[0].text(DEFINITION_KEY), coil);
    }

    #[test]
    fn a_mechanics_part_has_exactly_one_template() {
        // PART-021: the line cannot be deleted or added to.
        let (mut s, _, p) = db();
        s.commit(
            "mechanics",
            vec![Change::set(
                p,
                parts::GENERIC_GROUP_KEY,
                Value::Text("mechanics".into()),
            )],
        )
        .unwrap();
        let key = exact("/coil/coil_2");
        let (t, c) = add(&s.doc, p, &key).unwrap();
        s.commit("one", vec![c]).unwrap();
        assert!(add(&s.doc, p, &key).is_err());
        assert!(remove(&s.doc, t).is_err());
    }

    #[test]
    fn template_points_apply_when_the_pattern_has_them() {
        // PART-021: all template points in the pattern, or no pattern.
        let (mut s, _, p) = db();
        let (t, c) = add(&s.doc, p, &exact("/no_contact/no_contact_2")).unwrap();
        s.commit("t", vec![c]).unwrap();
        let d = |slot: u16, v: &str| Change::SetProp {
            id: t,
            key: DESIGNATIONS_KEY.into(),
            slot,
            value: Some(Value::Text(v.into())),
        };
        s.commit("points", vec![d(1, "13"), d(2, "14")]).unwrap();
        let o = s.doc.get(t).unwrap();
        let pattern = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(points_apply(o, &[]));
        assert!(points_apply(o, &pattern(&["13", "14", "21", "22"])));
        assert!(!points_apply(o, &pattern(&["23", "24"])));
    }

    /// A placed macro function of definition `key` at (x, y) with DT identifier `dt`.
    fn macro_function(key: &str, dt: &str, main: bool, at: (f64, f64), points: &[&str]) -> Object {
        use crate::function;
        let mut o = Object::new(function::CLASS);
        o.props
            .insert_raw(function::DEFINITION_KEY, 0, Value::Text(key.into()));
        o.props.insert_raw(function::MAIN_KEY, 0, Value::Bool(main));
        o.props.insert_raw(
            crate::identifier::Block::Device.key(),
            0,
            Value::Text(dt.into()),
        );
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point {
                at: seized_geom::Point::new(at.0, at.1),
            }),
        );
        for (n, d) in points.iter().enumerate() {
            o.props.insert_raw(
                crate::symbol::POINT_DESIGNATION,
                n as u16 + 1,
                Value::Text((*d).into()),
            );
        }
        o
    }

    #[test]
    fn assign_makes_templates_from_the_macros_main_function_on() {
        // PART-021 AC: Assign on a part whose macro has one main function: a template for
        // the main function and the following ones, the old templates replaced; none or
        // several main functions are refused; another device of the macro is not taken.
        let (mut s, _, p) = db();
        let (_, c) = add(&s.doc, p, &exact("/coil/coil_2")).unwrap();
        s.commit("old", vec![c]).unwrap();
        let coil = exact("/coil/coil_2");
        let no = exact("/no_contact/no_contact_2");
        let mut coil_f = macro_function(&coil, "K", true, (10.0, 100.0), &["A1", "A2"]);
        coil_f.props.insert_raw(
            crate::part_reference::TECHNICAL_FUNCTION_KEY,
            0,
            Value::Text("5.5".into()),
        );
        let objects = vec![
            macro_function(&no, "K", false, (30.0, 100.0), &["23", "24"]),
            coil_f,
            macro_function(&no, "K", false, (20.0, 100.0), &["13", "14"]),
            macro_function(&no, "F", false, (5.0, 200.0), &["95", "96"]),
        ];
        let c = from_macro(&s.doc, p, &objects).unwrap();
        s.commit("assign", c).unwrap();
        let list = templates(&s.doc, p);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].text(DEFINITION_KEY), coil);
        assert_eq!(list[0].text(TECHNICAL_KEY), "5.5");
        assert_eq!(
            designations(list[1]),
            vec![(1, "13"), (2, "14")],
            "left to right"
        );
        assert_eq!(designations(list[2]), vec![(1, "23"), (2, "24")]);
        assert_eq!(position(list[2]), 3);
        let none: Vec<Object> = objects
            .iter()
            .filter(|o| !crate::function::Function(o).is_main())
            .cloned()
            .collect();
        assert!(from_macro(&s.doc, p, &none).is_err());
        let mut two = objects.clone();
        two.push(macro_function(&coil, "K2", true, (0.0, 0.0), &[]));
        assert!(from_macro(&s.doc, p, &two).is_err());
    }

    #[test]
    fn later_variants_add_functions_until_one_repeats() {
        // DEV-060: all macro functions of the device; a variant holding a function already
        // taken (another representation of it) is ignored with all later ones.
        let coil = exact("/coil/coil_2");
        let no = exact("/no_contact/no_contact_2");
        let a = vec![
            macro_function(&coil, "K", true, (0.0, 0.0), &["A1", "A2"]),
            macro_function(&no, "K", false, (10.0, 0.0), &["13", "14"]),
        ];
        let b = vec![macro_function(&no, "K", false, (0.0, 0.0), &["23", "24"])];
        let c = vec![macro_function(&no, "K", false, (0.0, 0.0), &["13", "14"])];
        let d = vec![macro_function(&no, "K", false, (0.0, 0.0), &["33", "34"])];
        let made = of_macro(&[&a, &b, &c, &d]).unwrap();
        let points: Vec<String> = made
            .iter()
            .map(|t| designations(t).first().map_or("", |(_, d)| *d).to_string())
            .collect();
        assert_eq!(points, ["A1", "13", "23"]);
        assert_eq!(position(&made[2]), 3);
    }

    #[test]
    fn a_cards_templates_are_overlaid_by_its_macro_variants() {
        // PLC-016: New device of a card with a multi-line macro: the templates the macro's
        // variants match become functions with the macro's data, in turn until a variant
        // matches none; leftover macro functions follow; the other templates stay free.
        let (mut s, _, p) = db();
        let card = exact("/coil/coil_2");
        let point = exact("/no_contact/no_contact_2");
        let mut ids = Vec::new();
        for (key, d) in [(&card, ""), (&point, "1"), (&point, "2"), (&point, "3")] {
            let (id, c) = add(&s.doc, p, key).unwrap();
            s.commit("t", vec![c]).unwrap();
            if !d.is_empty() {
                s.commit(
                    "d",
                    vec![Change::SetProp {
                        id,
                        key: DESIGNATIONS_KEY.into(),
                        slot: 1,
                        value: Some(Value::Text(d.into())),
                    }],
                )
                .unwrap();
            }
            ids.push(id);
        }
        let mut a1 = macro_function(&point, "A", false, (0.0, 0.0), &["1"]);
        a1.props
            .insert_raw("plc_address", 0, Value::Text("%I0.0".into()));
        let a = vec![a1, macro_function(&point, "A", false, (0.0, 0.0), &["9"])];
        let b = vec![macro_function(&point, "A", false, (0.0, 0.0), &["2"])];
        let c = vec![macro_function(&card, "A", false, (0.0, 0.0), &["7"])];
        let d = vec![macro_function(&point, "A", false, (0.0, 0.0), &["3"])];
        let list = templates(&s.doc, p);
        let made = overlay_macro(&list, &[&a, &b, &c, &d], true).unwrap();
        let points: Vec<String> = made
            .iter()
            .map(|t| designations(t).first().map_or("", |(_, d)| *d).to_string())
            .collect();
        assert_eq!(points, ["", "1", "2", "9"], "C ends the walk: 3 stays free");
        assert_eq!(made[1].text(PLC_ADDRESS_KEY), "%I0.0");
        assert_eq!(position(&made[1]), 2);
        assert_eq!(position(&made[3]), 5);
    }

    #[test]
    fn a_parts_templates_are_overlaid_by_its_macro_variants() {
        // FUN-026: templates coil, 13, 23, 33; variant A draws coil and 13, B the coil again
        // and 23, C 53 only: A and B are taken, the coil once; C matches nothing and D after
        // it is ignored. Without templates the walk ends at the variant repeating a function.
        let (mut s, _, p) = db();
        let coil = exact("/coil/coil_2");
        let no = exact("/no_contact/no_contact_2");
        for (key, d) in [(&coil, ""), (&no, "13"), (&no, "23"), (&no, "33")] {
            let (id, c) = add(&s.doc, p, key).unwrap();
            s.commit("t", vec![c]).unwrap();
            if !d.is_empty() {
                s.commit(
                    "d",
                    vec![Change::SetProp {
                        id,
                        key: DESIGNATIONS_KEY.into(),
                        slot: 1,
                        value: Some(Value::Text(d.into())),
                    }],
                )
                .unwrap();
            }
        }
        let main = || macro_function(&coil, "K", true, (0.0, 0.0), &[]);
        let contact = |d| macro_function(&no, "K", false, (10.0, 0.0), &[d]);
        let other = macro_function(&no, "Q", false, (90.0, 0.0), &["33"]);
        let a = vec![main(), contact("13"), other];
        let b = vec![main(), contact("23"), contact("43")];
        let c = vec![contact("53")];
        let d = vec![contact("33")];
        let points = |made: &[Object]| -> Vec<String> {
            made.iter()
                .map(|t| designations(t).first().map_or("", |(_, d)| *d).to_string())
                .collect()
        };
        let list = templates(&s.doc, p);
        let made = overlay_macro(&list, &[&a, &b, &c, &d], false).unwrap();
        assert_eq!(points(&made), ["", "13", "23", "43"]);
        let placed: Vec<&Object> = a.iter().take(2).collect();
        let made = of_other_variants(&list, &placed, &[&b, &c, &d]).unwrap();
        assert_eq!(points(&made), ["23", "43"]);
        assert!(
            of_other_variants(&list, &placed, &[&c, &d])
                .unwrap()
                .is_empty()
        );
        let made = of_other_variants(&[], &placed, &[&d, &b, &c]).unwrap();
        assert_eq!(points(&made), ["33"], "B repeats the coil");
    }

    #[test]
    fn templates_are_copied_replacing_or_appended() {
        // PART-009: Paste data of function templates replaces them, or appends them below
        // with "keep existing function templates".
        let (mut s, root, p) = db();
        let (q, c) = parts::new_part(&s.doc, root, "K2", "").unwrap();
        s.commit("q", vec![c]).unwrap();
        for (part, key) in [
            (p, exact("/coil/coil_2")),
            (q, exact("/no_contact/no_contact_2")),
        ] {
            let (_, c) = add(&s.doc, part, &key).unwrap();
            s.commit("t", vec![c]).unwrap();
        }
        let c = copy_to(&s.doc, p, q, true);
        s.commit("keep", c).unwrap();
        let list = templates(&s.doc, q);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].text(DEFINITION_KEY), exact("/coil/coil_2"));
        let c = copy_to(&s.doc, p, q, false);
        s.commit("replace", c).unwrap();
        assert_eq!(templates(&s.doc, q).len(), 1);
    }
}
