//! The hub's named filters, views, item actions and state styling (T10.58, ADR-0157; spec
//! HWS-042, HWS-043). A filter is a chain of conditions on hub criteria (state, wire harness,
//! cable unit, layout space, type) joined by And and Or; the filters are kept with the project,
//! the one in use with the document. Views arrange items by category, by harness and cable unit
//! (structured) or flat (list, optionally grouped under their source). Each state offers its
//! actions; excluded items and items marked for deletion are listed on the document; each item
//! gets its style.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_boxes as bx;
use crate::harness_doc::{self as hd, Category};
use crate::harness_hub::{Item, Kind, Misplaced, On, State};
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// The project's hub filters (JSON), on its root.
pub const FILTERS_KEY: &str = "project.harness_hub_filters";
/// The name of the document's filter in use, and its filter that is not saved yet (JSON).
pub const ACTIVE_KEY: &str = "harness_document.hub_filter";
pub const DRAFT_KEY: &str = "harness_document.hub_draft_filter";
/// What a filter is called until it is saved.
pub const NEW_FILTER: &str = "New filter (not saved)";
/// The keys of items excluded from the hub and marked for deletion, one per line.
pub const EXCLUDED_KEY: &str = "harness_document.hub_excluded";
pub const MARKED_KEY: &str = "harness_document.hub_marked";

/// A hub criterion (HWS-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Criterion {
    State,
    WireHarness,
    CableUnit,
    LayoutSpace,
    /// The item type; wire harness or cable unit for a group.
    Type,
}

impl Criterion {
    pub const ALL: [Criterion; 5] = [
        Criterion::State,
        Criterion::WireHarness,
        Criterion::CableUnit,
        Criterion::LayoutSpace,
        Criterion::Type,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Criterion::State => "State",
            Criterion::WireHarness => "Wire harness",
            Criterion::CableUnit => "Cable unit",
            Criterion::LayoutSpace => "Layout space",
            Criterion::Type => "Type",
        }
    }
}

/// A condition's operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operator {
    Is,
    IsNot,
    IsBlank,
    IsNotBlank,
}

impl Operator {
    pub const ALL: [Operator; 4] = [
        Operator::Is,
        Operator::IsNot,
        Operator::IsBlank,
        Operator::IsNotBlank,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Operator::Is => "Is",
            Operator::IsNot => "Is not",
            Operator::IsBlank => "Is blank",
            Operator::IsNotBlank => "Is not blank",
        }
    }

    /// Whether it compares with a value.
    pub fn compares(self) -> bool {
        matches!(self, Operator::Is | Operator::IsNot)
    }
}

/// How a condition joins the ones before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Join {
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub join: Join,
    pub criterion: Criterion,
    pub operator: Operator,
    pub value: String,
}

impl Condition {
    pub fn new(join: Join, criterion: Criterion, operator: Operator, value: &str) -> Condition {
        Condition {
            join,
            criterion,
            operator,
            value: value.to_string(),
        }
    }
}

/// A named filter (HWS-042).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubFilter {
    pub name: String,
    pub conditions: Vec<Condition>,
}

/// What item `i` is, as the Type criterion compares it.
pub fn type_name(doc: &Document, i: &Item) -> &'static str {
    if let Kind::Object(id) = i.kind
        && let Some(o) = doc.get(id)
    {
        match o.class.as_str() {
            crate::harness_groups::HARNESS_CLASS => return "Wire harness",
            crate::harness_cable_units::CLASS => return "Cable unit",
            _ => {}
        }
    }
    if let Some(b) = box_type(doc, i) {
        return b;
    }
    i.item_type(doc).map_or("", |t| t.label())
}

/// The kind of box item `i` is (HWS-031), once its part, if it names one, is known: until then
/// it is a part of no known type.
fn box_type(doc: &Document, i: &Item) -> Option<&'static str> {
    let kind = match &i.kind {
        Kind::Function(f) => crate::harness_hub::box_kind(&f.file)?,
        Kind::Object(id) => {
            let o = doc.get(*id).filter(|o| o.class == bx::CLASS)?;
            return Some(bx::Kind::of(o).label());
        }
        _ => return None,
    };
    let known = i
        .part()
        .is_none_or(|(n, v)| crate::part_reference::stored(doc, n, v).is_some());
    known.then(|| kind.label())
}

/// The types item `i` answers to in a filter: a box to its own and its main part's (HWS-031).
fn types<'a>(doc: &Document, i: &'a Item) -> Vec<&'a str> {
    let mut out = vec![type_name(doc, i)];
    if box_type(doc, i).is_some() && i.part().is_some() {
        out.extend(i.item_type(doc).map(|t| t.label()));
    }
    out
}

/// The values criterion `c` has among `items`, to choose from.
pub fn values(doc: &Document, items: &[Item], c: Criterion) -> Vec<String> {
    if c == Criterion::State {
        return State::ALL.iter().map(|s| s.label().to_string()).collect();
    }
    let all: BTreeSet<&str> = items.iter().flat_map(|i| values_of(doc, i, c)).collect();
    all.into_iter()
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

fn values_of<'a>(doc: &Document, i: &'a Item, c: Criterion) -> Vec<&'a str> {
    match c {
        Criterion::State => vec![i.state.label()],
        Criterion::WireHarness => vec![&i.harness],
        Criterion::CableUnit => vec![&i.unit],
        Criterion::LayoutSpace => vec![&i.space],
        Criterion::Type => types(doc, i),
    }
}

fn holds(doc: &Document, c: &Condition, i: &Item) -> bool {
    let values = values_of(doc, i, c.criterion);
    let is = || {
        values
            .iter()
            .any(|v| v.eq_ignore_ascii_case(c.value.trim()))
    };
    let blank = || values.iter().all(|v| v.trim().is_empty());
    match c.operator {
        Operator::Is => is(),
        Operator::IsNot => !is(),
        Operator::IsBlank => blank(),
        Operator::IsNotBlank => !blank(),
    }
}

impl HubFilter {
    /// Whether item `i` passes: the conditions in order, And binding tighter than Or (a
    /// chain of And groups joined by Or); no conditions pass everything.
    pub fn admits(&self, doc: &Document, i: &Item) -> bool {
        if self.conditions.is_empty() {
            return true;
        }
        let mut any = false;
        let mut group = true;
        for (k, c) in self.conditions.iter().enumerate() {
            if k > 0 && c.join == Join::Or {
                any |= group;
                group = true;
            }
            group &= holds(doc, c, i);
        }
        any || group
    }
}

/// The filters a project starts with (HWS-042); they can be changed and deleted.
pub fn predefined() -> Vec<HubFilter> {
    use Criterion as C;
    use Operator as O;
    let is = |join, s: State| Condition::new(join, C::State, O::Is, s.label());
    let filter = |name: &str, conditions| HubFilter {
        name: name.into(),
        conditions,
    };
    vec![
        filter(
            "Not placed",
            vec![
                is(Join::And, State::Ready),
                is(Join::Or, State::PrerequisiteMissing),
            ],
        ),
        filter(
            "Differs from source",
            [
                State::PartMismatch,
                State::PositionMismatch,
                State::ConnectionMismatch,
                State::DeletedInSource,
            ]
            .map(|s| is(Join::Or, s))
            .to_vec(),
        ),
        filter(
            "Members of wire harnesses",
            vec![
                Condition::new(Join::And, C::WireHarness, O::IsNotBlank, ""),
                Condition::new(Join::Or, C::Type, O::Is, "Wire harness"),
            ],
        ),
        filter(
            "Members of cable units",
            vec![
                Condition::new(Join::And, C::CableUnit, O::IsNotBlank, ""),
                Condition::new(Join::Or, C::Type, O::Is, "Cable unit"),
            ],
        ),
    ]
}

/// The project's filters: the predefined ones until they are changed.
pub fn filters(doc: &Document) -> Vec<HubFilter> {
    doc.of_class(crate::props::class::PROJECT)
        .next()
        .map(|d| d.text(FILTERS_KEY))
        .filter(|t| !t.is_empty())
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_else(predefined)
}

fn json<T: Serialize>(v: &T) -> Value {
    Value::Text(serde_json::to_string(v).expect("filters serialize"))
}

/// The change storing the project's `filters`.
pub fn set_filters(doc: &Document, filters: &[HubFilter]) -> Result<Change, String> {
    for (k, f) in filters.iter().enumerate() {
        if f.name.trim().is_empty() || f.name == NEW_FILTER {
            return Err("A filter needs a name".into());
        }
        if filters[..k].iter().any(|g| g.name == f.name) {
            return Err(format!("There is a filter named {} already", f.name));
        }
    }
    let root = doc
        .of_class(crate::props::class::PROJECT)
        .next()
        .ok_or("No project")?;
    Ok(Change::set(root.id, FILTERS_KEY, json(&filters)))
}

/// The changes using the filter `name` in `document`; empty: not activated.
pub fn activate(document: ObjectId, name: &str) -> Change {
    Change::set(document, ACTIVE_KEY, Value::Text(name.into()))
}

/// The changes using `f` in `document` without saving it: it stays with the document.
pub fn use_unsaved(document: ObjectId, f: &HubFilter) -> Vec<Change> {
    let f = HubFilter {
        name: NEW_FILTER.into(),
        conditions: f.conditions.clone(),
    };
    vec![
        Change::set(document, DRAFT_KEY, json(&f)),
        activate(document, NEW_FILTER),
    ]
}

/// The filter of `document` that is not saved, if it has one.
pub fn unsaved(doc: &Document, document: ObjectId) -> Option<HubFilter> {
    serde_json::from_str(doc.get(document)?.text(DRAFT_KEY)).ok()
}

/// The active filter of `document`, if one is activated.
pub fn active(doc: &Document, document: ObjectId) -> Option<HubFilter> {
    let name = doc.get(document)?.text(ACTIVE_KEY);
    filters(doc)
        .into_iter()
        .chain(unsaved(doc, document))
        .find(|f| f.name == name)
}

fn keys(doc: &Document, document: ObjectId, key: &str) -> BTreeSet<String> {
    doc.get(document)
        .map_or("", |d| d.text(key))
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// The items excluded and marked for deletion (HWS-043), each with what is under it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pub excluded: BTreeSet<String>,
    pub marked: BTreeSet<String>,
}

impl Marks {
    pub fn of(doc: &Document, document: ObjectId, items: &[Item]) -> Marks {
        // What is under an item is listed after it.
        let with_below = |key: &str| {
            let mut all = keys(doc, document, key);
            for i in items {
                if i.parent.as_ref().is_some_and(|p| all.contains(p)) {
                    all.insert(i.key.clone());
                }
            }
            all
        };
        Marks {
            excluded: with_below(EXCLUDED_KEY),
            marked: with_below(MARKED_KEY),
        }
    }

    /// Whether `key` is not to be placed.
    pub fn leave_out(&self, key: &str) -> bool {
        self.excluded.contains(key) || self.marked.contains(key)
    }
}

fn toggle(doc: &Document, document: ObjectId, list: &str, ks: &[String], on: bool) -> Change {
    let mut all = keys(doc, document, list);
    for k in ks {
        if on {
            all.insert(k.clone());
        } else {
            all.remove(k);
        }
    }
    let text: Vec<String> = all.into_iter().collect();
    Change::set(document, list, Value::Text(text.join("\n")))
}

/// Exclude or Include (HWS-043) items `ks`.
pub fn set_excluded(doc: &Document, document: ObjectId, ks: &[String], on: bool) -> Change {
    toggle(doc, document, EXCLUDED_KEY, ks, on)
}

/// Mark for deletion or Unmark (HWS-043) items `ks`: unplaced items only.
pub fn set_marked(
    doc: &Document,
    document: ObjectId,
    items: &[&Item],
    on: bool,
) -> Result<Change, String> {
    if let Some(i) = items.iter().find(|i| i.object.is_some()) {
        return Err(format!("{} is placed", i.label));
    }
    let ks: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
    Ok(toggle(doc, document, MARKED_KEY, &ks, on))
}

/// The actions the state of an item offers (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Place,
    Replace,
    Reposition,
    Reconnect,
    Delete,
    PutRight(Misplaced),
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Place => "Place",
            Action::Replace => "Replace",
            Action::Reposition => "Reposition",
            Action::Reconnect => "Reconnect",
            Action::Delete => "Delete",
            Action::PutRight(m) => m.action(),
        }
    }
}

/// The actions item `i` offers, the first the one of its row.
pub fn actions(i: &Item) -> Vec<Action> {
    let own = match i.state {
        State::Ready => Some(Action::Place),
        State::PartMismatch => Some(Action::Replace),
        State::PositionMismatch => Some(Action::Reposition),
        State::ConnectionMismatch => Some(Action::Reconnect),
        State::DeletedInSource => Some(Action::Delete),
        State::Placed | State::PrerequisiteMissing | State::Added => None,
    };
    own.into_iter()
        .chain(i.misplaced.iter().map(|m| Action::PutRight(*m)))
        .collect()
}

/// The colours of the item styles (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Default,
    Grey,
    Red,
    Yellow,
}

/// How an item is drawn (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub colour: Colour,
    pub strike: bool,
    pub italic: bool,
    /// The warning icon (deleted in source).
    pub warning: bool,
}

/// Item `i`'s style: excluded grey italic struck through; marked for deletion red struck
/// through; what differs from the source yellow; placed grey; unplaced in the default colour.
pub fn style(marks: &Marks, i: &Item) -> Style {
    let plain = |colour| Style {
        colour,
        strike: false,
        italic: false,
        warning: false,
    };
    if marks.excluded.contains(&i.key) {
        return Style {
            strike: true,
            italic: true,
            ..plain(Colour::Grey)
        };
    }
    if marks.marked.contains(&i.key) {
        return Style {
            strike: true,
            ..plain(Colour::Red)
        };
    }
    match i.state {
        State::DeletedInSource => Style {
            warning: true,
            ..plain(Colour::Yellow)
        },
        State::PartMismatch | State::PositionMismatch | State::ConnectionMismatch => {
            plain(Colour::Yellow)
        }
        _ if !i.misplaced.is_empty() => plain(Colour::Yellow),
        State::Placed => plain(Colour::Grey),
        State::Ready | State::PrerequisiteMissing | State::Added => plain(Colour::Default),
    }
}

/// The hub's views (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// By category, as the main tree.
    #[default]
    Category,
    /// By wire harness and the cable units in it; `flat` leaves the units out.
    Structured { flat: bool },
    /// Every item by itself; `grouped` under its harness or unit.
    List { grouped: bool },
}

/// How the tree is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Arrange {
    pub view: View,
    /// The text filter.
    pub text: String,
    pub descending: bool,
    /// The rows folded.
    pub closed: BTreeSet<String>,
}

/// What items are listed under.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heading {
    Category(Category),
    WireHarness(String),
    CableUnit(String),
    /// In no harness and no cable unit.
    Unassigned,
}

impl Heading {
    fn id(&self) -> String {
        match self {
            Heading::Category(c) => format!("category {}", c.label()),
            Heading::WireHarness(n) => format!("harness {n}"),
            Heading::CableUnit(n) => format!("unit {n}"),
            Heading::Unassigned => "unassigned".into(),
        }
    }

    fn of(i: &Item) -> Heading {
        if !i.harness.is_empty() {
            Heading::WireHarness(i.harness.clone())
        } else if !i.unit.is_empty() {
            Heading::CableUnit(i.unit.clone())
        } else {
            Heading::Unassigned
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Heading(Heading),
    /// By its index.
    Item(usize),
}

/// A row of a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub what: What,
    pub depth: usize,
    /// What Arrange::closed names it by.
    pub id: String,
    /// The indices of the items under it, folded or not.
    pub below: Vec<usize>,
}

/// The category item `i` is listed under when it is under no other item.
fn category(doc: &Document, i: &Item) -> Category {
    match &i.kind {
        Kind::Object(id) => doc.get(*id).map_or(Category::Other, hd::category),
        Kind::Strip(_) => Category::ConnectableObjects,
        // HWS-048: the accessories of a harness are not listed under the harnesses.
        Kind::Accessory(a) if !matches!(a.on, On::Group { .. }) => Category::Accessories,
        _ => i.item_type(doc).map_or(Category::Other, hd::category_of),
    }
}

struct Rows<'a> {
    items: &'a [Item],
    /// The items under each, in the order shown.
    under: BTreeMap<usize, Vec<usize>>,
    closed: &'a BTreeSet<String>,
    out: Vec<Row>,
}

impl Rows<'_> {
    fn below(&self, k: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for c in self.under.get(&k).into_iter().flatten() {
            out.push(*c);
            out.extend(self.below(*c));
        }
        out
    }

    fn item(&mut self, k: usize, depth: usize) {
        let id = self.items[k].key.clone();
        let below = self.below(k);
        let open = !self.closed.contains(&id);
        self.out.push(Row {
            what: What::Item(k),
            depth,
            id,
            below,
        });
        if open {
            for c in self.under.get(&k).cloned().unwrap_or_default() {
                self.item(c, depth + 1);
            }
        }
    }

    /// Heading `h` over `subs` and the items `ks`.
    fn heading(
        &mut self,
        h: Heading,
        over: &str,
        subs: Vec<(Heading, Vec<usize>)>,
        ks: Vec<usize>,
        depth: usize,
    ) {
        let id = format!("{over}{}", h.id());
        let below = subs
            .iter()
            .flat_map(|(_, v)| v)
            .chain(&ks)
            .flat_map(|k| std::iter::once(*k).chain(self.below(*k)))
            .collect();
        let open = !self.closed.contains(&id);
        self.out.push(Row {
            what: What::Heading(h),
            depth,
            id: id.clone(),
            below,
        });
        if open {
            for (s, v) in subs {
                self.heading(s, &format!("{id} "), Vec::new(), v, depth + 1);
            }
            for k in ks {
                self.item(k, depth + 1);
            }
        }
    }
}

fn grouped<H: Ord>(ks: &[usize], heading: impl Fn(usize) -> H) -> BTreeMap<H, Vec<usize>> {
    let mut out: BTreeMap<H, Vec<usize>> = BTreeMap::new();
    for k in ks {
        out.entry(heading(*k)).or_default().push(*k);
    }
    out
}

/// The rows of `items` as `a` arranges them: those `filter` and the text filter leave, in a tree
/// with what they are under.
pub fn rows(doc: &Document, items: &[Item], filter: Option<&HubFilter>, a: &Arrange) -> Vec<Row> {
    let text = a.text.trim().to_lowercase();
    let index: BTreeMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(k, i)| (i.key.as_str(), k))
        .collect();
    let parent = |k: usize| {
        items[k]
            .parent
            .as_deref()
            .and_then(|p| index.get(p).copied())
            .filter(|p| *p != k)
    };
    let mut shown: BTreeSet<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| filter.is_none_or(|f| f.admits(doc, i)))
        .filter(|(_, i)| text.is_empty() || i.label.to_lowercase().contains(&text))
        .map(|(k, _)| k)
        .collect();
    let list = matches!(a.view, View::List { .. });
    if !list {
        for k in shown.clone() {
            let mut at = k;
            while let Some(p) = parent(at) {
                if !shown.insert(p) {
                    break;
                }
                at = p;
            }
        }
    }
    let mut order: Vec<usize> = shown.into_iter().collect();
    order.sort_by_cached_key(|k| hd::natural(&items[*k].label));
    if a.descending {
        order.reverse();
    }
    let mut under: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut top = Vec::new();
    for k in order {
        match parent(k).filter(|_| !list) {
            Some(p) => under.entry(p).or_default().push(k),
            None => top.push(k),
        }
    }
    let mut r = Rows {
        items,
        under,
        closed: &a.closed,
        out: Vec::new(),
    };
    match a.view {
        View::Category => {
            for (c, ks) in grouped(&top, |k| category(doc, &items[k])) {
                r.heading(Heading::Category(c), "", Vec::new(), ks, 0);
            }
        }
        View::Structured { flat } => {
            for (h, ks) in grouped(&top, |k| Heading::of(&items[k])) {
                let (direct, in_units): (Vec<usize>, Vec<usize>) = ks.into_iter().partition(|k| {
                    flat || items[*k].unit.is_empty() || !matches!(h, Heading::WireHarness(_))
                });
                let subs = grouped(&in_units, |k| Heading::CableUnit(items[k].unit.clone()));
                r.heading(h, "", subs.into_iter().collect(), direct, 0);
            }
        }
        View::List { grouped: true } => {
            for (h, ks) in grouped(&top, |k| Heading::of(&items[k])) {
                r.heading(h, "", Vec::new(), ks, 0);
            }
        }
        View::List { grouped: false } => {
            for k in top {
                r.item(k, 0);
            }
        }
    }
    r.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_exchange::{FileConnection, FileFunction};
    use crate::harness_hub::Function;
    use crate::object::Object;

    fn item(key: &str, harness: &str, state: State) -> Item {
        Item {
            key: key.into(),
            label: key.into(),
            parent: None,
            harness: harness.into(),
            unit: String::new(),
            space: String::new(),
            kind: Kind::Function(Function {
                file: FileFunction {
                    dt: key.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            state,
            misplaced: Vec::new(),
            object: None,
        }
    }

    fn project() -> (Document, ObjectId) {
        let mut doc = Document::new();
        doc.insert(Object::new(crate::props::class::PROJECT));
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn arranged(view: View) -> Arrange {
        Arrange {
            view,
            ..Arrange::default()
        }
    }

    /// The rows as text, indented by depth.
    fn shown(doc: &Document, items: &[Item], f: Option<&HubFilter>, a: &Arrange) -> Vec<String> {
        rows(doc, items, f, a)
            .into_iter()
            .map(|r| {
                let text = match r.what {
                    What::Heading(h) => h.id(),
                    What::Item(k) => items[k].label.clone(),
                };
                format!("{}{text}", " ".repeat(r.depth))
            })
            .collect()
    }

    #[test]
    fn the_example_filter_shows_only_harness_members() {
        let (mut doc, document) = project();
        let mut h = Object::new(crate::harness_groups::HARNESS_CLASS);
        h.parent = Some(document);
        let group = h.id;
        doc.insert(h);
        let mut items = vec![
            item("X1", "H1", State::Ready),
            item("X2", "", State::Ready),
            item("X3", "H2", State::Placed),
        ];
        // Wire harness is not blank Or type is wire harness: a filter every project has.
        let f = filters(&doc)
            .into_iter()
            .find(|f| f.name == "Members of wire harnesses")
            .unwrap();
        items.push(Item {
            kind: Kind::Object(group),
            ..item("H3", "", State::Added)
        });
        let admitted = |f: &HubFilter| -> Vec<String> {
            let all = items.iter().filter(|i| f.admits(&doc, i));
            all.map(|i| i.key.clone()).collect()
        };
        assert_eq!(admitted(&f), ["X1", "X3", "H3"]);
        // And binds tighter: harness not blank And state is Placed.
        let g = HubFilter {
            name: "g".into(),
            conditions: vec![
                f.conditions[0].clone(),
                Condition::new(Join::And, Criterion::State, Operator::Is, "placed"),
            ],
        };
        assert_eq!(admitted(&g), ["X3"]);
        assert_eq!(values(&doc, &items, Criterion::WireHarness), ["H1", "H2"]);
    }

    #[test]
    fn views_arrange_the_items_with_what_is_under_them() {
        let (doc, _) = project();
        let mut wire = item("K1", "H1", State::PrerequisiteMissing);
        wire.kind = Kind::Connection(FileConnection::default());
        wire.parent = Some("X10".into());
        wire.unit = "U".into();
        let mut in_unit = item("X2", "H1", State::Ready);
        in_unit.unit = "U".into();
        let items = [
            item("X10", "H1", State::Ready),
            wire,
            in_unit,
            item("X3", "", State::Ready),
        ];
        assert_eq!(
            shown(
                &doc,
                &items,
                None,
                &arranged(View::Structured { flat: false })
            ),
            [
                "harness H1",
                " unit U",
                "  X2",
                " X10",
                "  K1",
                "unassigned",
                " X3"
            ]
        );
        assert_eq!(
            shown(
                &doc,
                &items,
                None,
                &arranged(View::Structured { flat: true })
            ),
            ["harness H1", " X2", " X10", "  K1", "unassigned", " X3"]
        );
        assert_eq!(
            shown(&doc, &items, None, &arranged(View::List { grouped: false })),
            ["K1", "X2", "X3", "X10"]
        );
        assert_eq!(
            shown(&doc, &items, None, &arranged(View::Category)),
            ["category Connectable objects", " X2", " X3", " X10", "  K1"]
        );
        // The text filter keeps what an item is under; a folded row hides what is below it.
        let mut a = arranged(View::Category);
        a.text = "k1".into();
        assert_eq!(
            shown(&doc, &items, None, &a),
            ["category Connectable objects", " X10", "  K1"]
        );
        a.closed.insert("X10".into());
        let r = rows(&doc, &items, None, &a);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1].below, [1]);
    }

    #[test]
    fn filters_are_the_projects_and_an_unsaved_one_the_documents() {
        let (mut doc, document) = project();
        assert_eq!(filters(&doc), predefined());
        assert_eq!(active(&doc, document), None);
        let f = HubFilter {
            name: "All".into(),
            conditions: vec![],
        };
        let c = set_filters(&doc, std::slice::from_ref(&f)).unwrap();
        crate::command::apply_raw(&mut doc, vec![c, activate(document, "All")]);
        assert_eq!(active(&doc, document), Some(f.clone()));
        assert!(set_filters(&doc, &[f.clone(), f.clone()]).is_err());
        crate::command::apply_raw(&mut doc, use_unsaved(document, &f));
        assert_eq!(active(&doc, document).unwrap().name, NEW_FILTER);
        // Every filter can be deleted.
        let c = set_filters(&doc, &[]).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert!(filters(&doc).is_empty());
    }

    #[test]
    fn exclusions_and_marks_reach_what_is_under_an_item() {
        let (mut doc, document) = project();
        let a = item("X1", "", State::Ready);
        let mut below = item("X1/seal", "", State::PrerequisiteMissing);
        below.parent = Some("X1".into());
        let mut placed = item("X2", "", State::Placed);
        placed.object = Some(ObjectId::new());
        let items = [a.clone(), below.clone(), placed.clone()];
        let c = set_excluded(&doc, document, &["X1".into()], true);
        crate::command::apply_raw(&mut doc, vec![c]);
        let marks = Marks::of(&doc, document, &items);
        for i in [&a, &below] {
            assert_eq!(style(&marks, i).colour, Colour::Grey);
            assert!(style(&marks, i).italic && marks.leave_out(&i.key));
        }
        let c = set_excluded(&doc, document, &["X1".into()], false);
        crate::command::apply_raw(&mut doc, vec![c]);
        let c = set_marked(&doc, document, &[&a], true).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        let marks = Marks::of(&doc, document, &items);
        assert_eq!(
            style(&marks, &below),
            Style {
                colour: Colour::Red,
                strike: true,
                italic: false,
                warning: false
            }
        );
        assert!(set_marked(&doc, document, &[&placed], true).is_err());
        assert!(style(&marks, &item("X3", "", State::DeletedInSource)).warning);
        assert_eq!(style(&marks, &placed).colour, Colour::Grey);
        // A placed item in another harness than the source has it in is yellow.
        placed.misplaced = vec![Misplaced::WireHarness];
        assert_eq!(style(&marks, &placed).colour, Colour::Yellow);
        assert_eq!(actions(&placed)[0].label(), "Assign wire harness");
        assert_eq!(actions(&a), [Action::Place]);
        let conn = item("K", "", State::ConnectionMismatch);
        assert_eq!(actions(&conn), [Action::Reconnect]);
    }
}
