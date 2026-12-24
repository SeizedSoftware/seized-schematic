//! A part, or an accessory placement, as the browser's editor shows and changes it (T14.31;
//! spec CLD-039): its properties in their fixed order and its rows (function templates,
//! accessories, drilling patterns) as fields with texts, and the changes as steps, each run
//! through the parts session with the rules of the desktop's editor.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::part_structure::{self as ps, Rows};
use seized_core::props::{Editor, PropertyDef, PropertyRegistry, Slots};
use seized_core::value::{DisplayFormat, Lang, Value, ValueType};
use seized_core::{drilling, function_template, parts, product_groups};
use seized_i18n::I18n;
use seized_store::parts_store::PartsDb;
use serde::{Deserialize, Serialize};

/// One value a list offers.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct FieldChoice {
    pub(crate) value: String,
    pub(crate) name: String,
}

/// One value of an object, as a page shows it and changes it.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Field {
    pub(crate) key: String,
    /// Which of its property's values; 0 for a property with one.
    pub(crate) slot: u16,
    /// The most values its property takes; 0 for one value.
    pub(crate) slots: u16,
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) value: String,
    pub(crate) read_only: bool,
    pub(crate) yes_no: bool,
    pub(crate) date: bool,
    pub(crate) choices: Vec<FieldChoice>,
    /// The choices are suggestions; anything can be typed.
    pub(crate) free: bool,
}

/// The rows a record has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SheetTab {
    Templates,
    Accessories,
    Drilling,
    /// An accessory placement's.
    Placement,
}

impl SheetTab {
    const ALL: [SheetTab; 4] = [
        SheetTab::Templates,
        SheetTab::Accessories,
        SheetTab::Drilling,
        SheetTab::Placement,
    ];
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SheetRow {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct RowTable {
    pub(crate) tab: SheetTab,
    pub(crate) rows: Vec<SheetRow>,
    /// The fields of a row that is added.
    pub(crate) blank: Vec<Field>,
}

/// One step of a change. `row` is a row's id, the name the page gave one it adds, or empty for
/// the record itself.
#[derive(Debug, Clone, Deserialize)]
pub(crate) enum Step {
    /// Values by property key, `key[slot]` for one of several; an empty text clears.
    Set {
        row: String,
        values: BTreeMap<String, String>,
    },
    /// The values of `key` in a new order: the slot each place takes its value from, 0 for a
    /// place whose value is new.
    Order {
        row: String,
        key: String,
        slots: Vec<u16>,
    },
    Add {
        tab: SheetTab,
        row: String,
        /// The function definition of a template.
        #[serde(default)]
        definition: String,
    },
    Remove {
        row: String,
    },
    Move {
        row: String,
        up: bool,
    },
}

/// How texts are shown: names in the page's language, values as its member writes them.
pub(super) struct Shown {
    names: I18n,
    format: DisplayFormat,
}

impl Shown {
    pub(super) fn new(language: &str) -> Shown {
        let language = match language.trim() {
            "" => "en",
            l => l,
        };
        Shown {
            names: I18n::new(language),
            format: DisplayFormat::new(Lang(language.into()), Lang("en".into())),
        }
    }

    /// `value` as its property's parser reads it back.
    fn text(&self, def: &PropertyDef, value: &Value) -> String {
        match value {
            Value::Bool(b) => if *b { "yes" } else { "" }.into(),
            Value::DateTime(t) if def.editor == Editor::Date => seized_core::datetime::iso_date(*t),
            v => v.display(&self.format),
        }
    }

    fn choices(&self, doc: &Document, o: &Object, def: &PropertyDef) -> (Vec<FieldChoice>, bool) {
        let named = |value: &str, name: &str| FieldChoice {
            value: value.into(),
            name: self.names.tr(name).into(),
        };
        let records = |class: &str, key: &str| {
            let names: BTreeSet<&str> = doc
                .of_class(class)
                .map(|r| r.text(key))
                .filter(|n| !n.is_empty())
                .collect();
            names
                .into_iter()
                .map(|n| FieldChoice {
                    value: n.into(),
                    name: n.into(),
                })
                .collect::<Vec<_>>()
        };
        let lists = product_groups::classification();
        let group = |list: &BTreeMap<String, String>, keys: Vec<&str>| {
            keys.into_iter()
                .map(|k| named(k, list.get(k).map_or(k, String::as_str)))
                .collect()
        };
        match (def.key.as_str(), &def.editor) {
            (parts::GENERIC_GROUP_KEY, _) => (
                group(
                    &lists.generic,
                    lists.generic.keys().map(String::as_str).collect(),
                ),
                false,
            ),
            (parts::GROUP_KEY, _) => (
                group(
                    &lists.groups,
                    lists.groups_of(o.text(parts::GENERIC_GROUP_KEY)),
                ),
                false,
            ),
            (parts::SUBGROUP_KEY, _) => (
                group(
                    &lists.subgroups,
                    lists.subgroups_of(o.text(parts::GENERIC_GROUP_KEY), o.text(parts::GROUP_KEY)),
                ),
                false,
            ),
            (ps::ACC_PLACEMENT_KEY, _) => {
                (records(ps::PLACEMENT_CLASS, ps::PLACEMENT_NAME_KEY), true)
            }
            (drilling::REF_NAME_KEY, _) => {
                (records(drilling::PATTERN_CLASS, drilling::NAME_KEY), true)
            }
            (_, Editor::Choice(list)) => (
                list.iter()
                    .map(|(v, name)| named(&v.display(&self.format), name))
                    .collect(),
                false,
            ),
            (_, Editor::Suggest(list)) => (list.iter().map(|v| named(v, v)).collect(), true),
            _ => (Vec::new(), false),
        }
    }

    /// The fields of `o`: every property a user sees, in a fixed order; one with several
    /// values has a field for each it has, or an empty first one.
    pub(super) fn fields(
        &self,
        registry: &PropertyRegistry,
        doc: &Document,
        o: &Object,
    ) -> Vec<Field> {
        let mut defs: Vec<&PropertyDef> = registry.listed(&o.class).collect();
        // What names the part comes first, then category by category.
        let first = |d: &PropertyDef| {
            [
                parts::NUMBER_KEY,
                parts::VARIANT_KEY,
                parts::GENERIC_GROUP_KEY,
                parts::GROUP_KEY,
                parts::SUBGROUP_KEY,
            ]
            .iter()
            .position(|k| *k == d.key)
            .unwrap_or(usize::MAX)
        };
        defs.sort_by(|a, b| {
            (first(a), &a.category, &a.name).cmp(&(first(b), &b.category, &b.name))
        });
        let mut out = Vec::new();
        for d in defs {
            let (highest, slots) = match d.slots {
                Slots::Single => (0, vec![0]),
                Slots::Fixed(_) | Slots::Open => {
                    let mut own: Vec<u16> = values(o, &d.key).map(|(slot, _)| slot).collect();
                    if own.is_empty() {
                        own.push(1);
                    }
                    let most = if let Slots::Fixed(n) = d.slots {
                        n
                    } else {
                        u16::MAX
                    };
                    (most, own)
                }
            };
            let (choices, free) = self.choices(doc, o, d);
            for slot in slots {
                out.push(Field {
                    key: d.key.clone(),
                    slot,
                    slots: highest,
                    name: self.names.tr(&d.name).into(),
                    category: self.names.tr(&d.category).into(),
                    value: o
                        .props
                        .get(&d.key, slot)
                        .map(|v| self.text(d, v))
                        .unwrap_or_default(),
                    read_only: d.read_only
                        || d.value_type == ValueType::Shape
                        || (d.value_type == ValueType::DateTime && d.editor != Editor::Date)
                        // Changing its number is making another part.
                        || [parts::NUMBER_KEY, parts::VARIANT_KEY].contains(&d.key.as_str())
                        || d.key == function_template::DEFINITION_KEY,
                    yes_no: d.value_type == ValueType::Bool,
                    date: d.editor == Editor::Date,
                    choices: choices.clone(),
                    free,
                });
            }
        }
        out
    }

    fn label(&self, tab: SheetTab, o: &Object) -> String {
        let named = |number: &str, variant: &str| {
            let (n, v) = (o.text(number), o.text(variant));
            if v.is_empty() {
                n.into()
            } else {
                format!("{n} ({v})")
            }
        };
        match tab {
            SheetTab::Templates => function_template::label(o, &self.format.lang),
            SheetTab::Accessories => named(ps::ACC_PART_KEY, ps::ACC_VARIANT_KEY),
            SheetTab::Drilling => o.text(drilling::REF_NAME_KEY).into(),
            SheetTab::Placement => o
                .get(ps::PLACEMENT_VARIANT_KEY)
                .map(|v| v.display(&self.format))
                .unwrap_or_default(),
        }
    }

    /// The rows of `tab` under `parent`, and an empty one for a row to add.
    pub(super) fn table(&self, p: &PartsDb, parent: ObjectId, tab: SheetTab) -> RowTable {
        let (registry, doc) = (&p.session.registry, &p.session.doc);
        RowTable {
            tab,
            rows: rows(doc, parent, tab)
                .into_iter()
                .map(|o| SheetRow {
                    id: o.id.to_string(),
                    label: self.label(tab, o),
                    fields: self.fields(registry, doc, o),
                })
                .collect(),
            blank: self.fields(registry, doc, &Object::new(class(tab))),
        }
    }
}

/// The values of property `key` of `o`, by slot.
fn values<'a>(o: &'a Object, key: &'a str) -> impl Iterator<Item = (u16, &'a Value)> {
    o.props
        .iter()
        .filter(move |(k, _, _)| *k == key)
        .map(|(_, slot, v)| (slot, v))
}

/// The rows of a tab that are plain ordered rows; function templates have rules of their own.
fn ordered(tab: SheetTab) -> Option<Rows> {
    match tab {
        SheetTab::Templates => None,
        SheetTab::Accessories => Some(ps::ACCESSORIES),
        SheetTab::Drilling => Some(drilling::REFS),
        SheetTab::Placement => Some(ps::PLACEMENT_ROWS),
    }
}

fn class(tab: SheetTab) -> &'static str {
    ordered(tab).map_or(function_template::CLASS, |r| r.class)
}

fn rows(doc: &Document, parent: ObjectId, tab: SheetTab) -> Vec<&Object> {
    match ordered(tab) {
        Some(r) => r.of(doc, parent),
        None => function_template::templates(doc, parent),
    }
}

/// `key` or `key[slot]`.
fn slot_of(name: &str) -> Result<(&str, u16), String> {
    match name.strip_suffix(']').and_then(|n| n.split_once('[')) {
        Some((key, slot)) => Ok((
            key,
            slot.parse()
                .map_err(|_| format!("{name} names no value of a property"))?,
        )),
        None => Ok((name, 0)),
    }
}

/// The changes giving object `id` the texts `values`, each read by its property's parser.
pub(super) fn value_changes(
    p: &PartsDb,
    id: ObjectId,
    values: &BTreeMap<String, String>,
    lang: &Lang,
) -> Result<Vec<Change>, String> {
    let o = p.session.doc.get(id).ok_or("The part is gone")?;
    values
        .iter()
        .map(|(name, text)| {
            let (key, slot) = slot_of(name)?;
            let def = p
                .session
                .registry
                .get(&o.class, key)
                .filter(|d| !d.internal && d.slots.accepts(slot))
                .ok_or_else(|| format!("{name} is no property"))?;
            Ok(Change::SetProp {
                id,
                key: key.into(),
                slot,
                value: seized_core::props::parse_value(def, text, o.props.get(key, slot), lang)?,
            })
        })
        .collect()
}

/// Runs `steps` on the rows of `parent`, one after another in the parts session.
pub(super) fn run(
    p: &mut PartsDb,
    parent: ObjectId,
    steps: &[Step],
    lang: &Lang,
) -> Result<(), String> {
    // Rows added here are named by the page until they have an id.
    let mut added: HashMap<&str, ObjectId> = HashMap::new();
    for step in steps {
        let doc = &p.session.doc;
        let row = |name: &str| -> Result<(ObjectId, SheetTab), String> {
            let id = added
                .get(name)
                .copied()
                .or_else(|| ObjectId::parse(name))
                .ok_or("The row is gone")?;
            let o = doc
                .get(id)
                .filter(|o| o.parent == Some(parent))
                .ok_or("The row is gone")?;
            SheetTab::ALL
                .into_iter()
                .find(|t| class(*t) == o.class)
                .map(|t| (id, t))
                .ok_or_else(|| "The row is gone".into())
        };
        let object = |name: &str| match name {
            "" => Ok(parent),
            n => row(n).map(|(id, _)| id),
        };
        let changes = match step {
            Step::Set { row: name, values } => value_changes(p, object(name)?, values, lang)?,
            Step::Order {
                row: name,
                key,
                slots,
            } => order(p, object(name)?, key, slots)?,
            Step::Add {
                tab,
                row: name,
                definition,
            } => {
                let (id, insert) = match ordered(*tab) {
                    Some(r) => r.add(doc, parent, &[]),
                    None => function_template::add(doc, parent, definition)?,
                };
                added.insert(name, id);
                vec![insert]
            }
            Step::Remove { row: name } => {
                let (id, tab) = row(name)?;
                match ordered(tab) {
                    Some(r) => r.remove(doc, id),
                    None => function_template::remove(doc, id)?,
                }
            }
            Step::Move { row: name, up } => {
                let (id, tab) = row(name)?;
                match ordered(tab) {
                    Some(r) => r.shift(doc, id, *up),
                    None => function_template::shift(doc, id, *up),
                }
            }
        };
        commit(p, changes)?;
    }
    Ok(())
}

/// Puts the values of property `key` of `id` into the order of `slots` (see [`Step::Order`]),
/// which names every slot that has one (CLD-039: values under a property are sorted,
/// properties are not).
fn order(p: &PartsDb, id: ObjectId, key: &str, slots: &[u16]) -> Result<Vec<Change>, String> {
    let o = p.session.doc.get(id).ok_or("The part is gone")?;
    let own: BTreeMap<u16, &Value> = values(o, key).collect();
    let mut named: Vec<u16> = slots.iter().copied().filter(|s| *s != 0).collect();
    named.sort_unstable();
    if !named.iter().eq(own.keys()) {
        return Err("The property has other values by now".into());
    }
    let last = own.keys().last().copied().unwrap_or(0);
    let places = own.keys().copied().chain(last.saturating_add(1)..);
    places
        .zip(slots)
        .map(|(slot, from)| {
            p.session
                .registry
                .get(&o.class, key)
                .filter(|d| d.slots.accepts(slot))
                .ok_or_else(|| format!("{key} does not take so many values"))?;
            Ok(Change::SetProp {
                id,
                key: key.into(),
                slot,
                value: own.get(from).map(|v| (*v).clone()),
            })
        })
        .collect()
}

/// Commits `changes`, when there are any.
pub(super) fn commit(p: &mut PartsDb, changes: Vec<Change>) -> Result<(), String> {
    if changes.is_empty() {
        return Ok(());
    }
    p.session
        .commit("Change part", changes)
        .map(drop)
        .map_err(|e| e.to_string())
}
