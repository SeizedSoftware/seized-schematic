//! The hub's named filters, views, item actions and state styling (T10.58; spec HWS-042,
//! HWS-043). A filter is a chain of conditions on hub criteria (state, wire harness, cable
//! unit, layout space, kind) joined by And and Or; filters are kept with the document, the
//! active one by name. Views arrange items by category, by harness and cable unit
//! (structured) or flat (list, optionally grouped under their source). Each state offers its
//! action; excluded items and items marked for deletion are listed on the document; each
//! item gets its style.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_hub::{Item, Kind, State};
use crate::object::{Document, ObjectId};
use crate::value::Value;

/// The document's hub filters (JSON) and the active one's name.
pub const FILTERS_KEY: &str = "harness_document.hub_filters";
pub const ACTIVE_KEY: &str = "harness_document.hub_filter";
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
    /// Function, connection or object.
    Kind,
}

/// A condition's operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operator {
    Is,
    IsNot,
    IsBlank,
    IsNotBlank,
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

/// A named filter (HWS-042).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubFilter {
    pub name: String,
    pub conditions: Vec<Condition>,
}

fn kind_name(i: &Item) -> &'static str {
    match i.kind {
        Kind::Function(_) => "function",
        Kind::Connection(_) => "connection",
        Kind::Object(_) => "object",
    }
}

fn layout_space(i: &Item) -> &str {
    match &i.kind {
        Kind::Function(f) => f.properties.get("layout_space").map_or("", |s| s.as_str()),
        _ => "",
    }
}

fn value_of(i: &Item, c: Criterion) -> &str {
    match c {
        Criterion::State => i.state.label(),
        Criterion::WireHarness => &i.harness,
        Criterion::CableUnit => &i.unit,
        Criterion::LayoutSpace => layout_space(i),
        Criterion::Kind => kind_name(i),
    }
}

fn holds(c: &Condition, i: &Item) -> bool {
    let v = value_of(i, c.criterion);
    match c.operator {
        Operator::Is => v.eq_ignore_ascii_case(c.value.trim()),
        Operator::IsNot => !v.eq_ignore_ascii_case(c.value.trim()),
        Operator::IsBlank => v.trim().is_empty(),
        Operator::IsNotBlank => !v.trim().is_empty(),
    }
}

impl HubFilter {
    /// Whether item `i` passes: the conditions in order, And binding tighter than Or (a
    /// chain of And groups joined by Or); no conditions pass everything.
    pub fn admits(&self, i: &Item) -> bool {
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
            group &= holds(c, i);
        }
        any || group
    }
}

/// The filters of `document`.
pub fn filters(doc: &Document, document: ObjectId) -> Vec<HubFilter> {
    doc.get(document)
        .map(|d| d.text(FILTERS_KEY))
        .filter(|t| !t.is_empty())
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

/// The changes storing `filters` with `active` the one in use (empty: not activated).
pub fn set_filters(
    document: ObjectId,
    filters: &[HubFilter],
    active: &str,
) -> Result<Vec<Change>, String> {
    for (k, f) in filters.iter().enumerate() {
        if f.name.trim().is_empty() {
            return Err("A filter needs a name".into());
        }
        if filters[..k].iter().any(|g| g.name == f.name) {
            return Err(format!("There is a filter named {} already", f.name));
        }
    }
    Ok(vec![
        Change::set(
            document,
            FILTERS_KEY,
            Value::Text(serde_json::to_string(filters).expect("filters serialize")),
        ),
        Change::set(document, ACTIVE_KEY, Value::Text(active.into())),
    ])
}

/// The active filter of `document`, if one is activated.
pub fn active(doc: &Document, document: ObjectId) -> Option<HubFilter> {
    let name = doc.get(document)?.text(ACTIVE_KEY).to_string();
    filters(doc, document).into_iter().find(|f| f.name == name)
}

fn keys(doc: &Document, document: ObjectId, key: &str) -> Vec<String> {
    doc.get(document)
        .map(|d| d.text(key))
        .unwrap_or("")
        .lines()
        .map(str::to_string)
        .filter(|l| !l.is_empty())
        .collect()
}

/// Whether item key `k` is excluded (HWS-043).
pub fn excluded(doc: &Document, document: ObjectId, k: &str) -> bool {
    keys(doc, document, EXCLUDED_KEY).iter().any(|x| x == k)
}

/// Whether item key `k` is marked for deletion (HWS-043).
pub fn marked(doc: &Document, document: ObjectId, k: &str) -> bool {
    keys(doc, document, MARKED_KEY).iter().any(|x| x == k)
}

fn toggle(doc: &Document, document: ObjectId, list: &str, ks: &[String], on: bool) -> Change {
    let mut all = keys(doc, document, list);
    for k in ks {
        all.retain(|x| x != k);
        if on {
            all.push(k.clone());
        }
    }
    Change::set(document, list, Value::Text(all.join("\n")))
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

/// The action an item's state offers (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Place,
    Replace,
    Reconnect,
    Delete,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Place => "Place",
            Action::Replace => "Replace",
            Action::Reconnect => "Reconnect",
            Action::Delete => "Delete",
        }
    }
}

/// The action item `i` offers, if any.
pub fn action(i: &Item) -> Option<Action> {
    match i.state {
        State::Ready => Some(Action::Place),
        State::PartMismatch => Some(Action::Replace),
        State::ConnectionMismatch => Some(Action::Reconnect),
        State::DeletedInSource => Some(Action::Delete),
        State::Placed | State::Added => None,
    }
}

/// Replace (HWS-043): a part mismatch put right, the placed part becoming the source's part
/// (in the project's parts copy) under Replace's rules.
pub fn replace(doc: &Document, i: &Item) -> Result<Vec<Change>, String> {
    let (Some(id), Kind::Function(f)) = (i.object, &i.kind) else {
        return Err("Only a placed function's part is replaced".into());
    };
    let part = crate::part_reference::stored(doc, &f.part, &f.variant)
        .ok_or_else(|| format!("{} is not in the project", f.part))?;
    crate::harness_replace::replace_placement(doc, id, part).map_err(|m| m.join(", "))
}

/// Reconnect (HWS-043): a connection mismatch put right, the wire's ends on the source's
/// pins.
pub fn reconnect(doc: &Document, document: ObjectId, i: &Item) -> Result<Vec<Change>, String> {
    use crate::harness_paths::{self as hpa, End, EndSide};
    let (Some(id), Kind::Connection(k)) = (i.object, &i.kind) else {
        return Err("Only a placed connection is reconnected".into());
    };
    let end = |e: &crate::harness_exchange::FileEnd| -> Result<End, String> {
        let p = doc
            .children(document)
            .find(|o| {
                o.class == hd::PLACEMENT_CLASS
                    && o.text(crate::harness_hub::PLACEMENT_SOURCE_KEY) == e.dt
            })
            .ok_or_else(|| format!("{} is not placed", e.dt))?;
        let pin = crate::harness_hub::pin_of(doc, p, &e.point)
            .ok_or_else(|| format!("{} has no pin {}", e.dt, e.point))?;
        Ok(End::Pin {
            placement: p.id,
            pin: pin.id,
        })
    };
    let mut out = hpa::end_changes(id, EndSide::A, end(&k.source)?);
    out.extend(hpa::end_changes(id, EndSide::B, end(&k.target)?));
    Ok(out)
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
/// through; mismatches and deleted in source yellow; placed grey; unplaced in the default
/// colour.
pub fn style(doc: &Document, document: ObjectId, i: &Item) -> Style {
    let plain = |colour| Style {
        colour,
        strike: false,
        italic: false,
        warning: false,
    };
    if excluded(doc, document, &i.key) {
        return Style {
            colour: Colour::Grey,
            strike: true,
            italic: true,
            warning: false,
        };
    }
    if marked(doc, document, &i.key) {
        return Style {
            strike: true,
            ..plain(Colour::Red)
        };
    }
    match i.state {
        State::PartMismatch | State::ConnectionMismatch => plain(Colour::Yellow),
        State::DeletedInSource => Style {
            warning: true,
            ..plain(Colour::Yellow)
        },
        State::Placed => plain(Colour::Grey),
        State::Ready | State::Added => plain(Colour::Default),
    }
}

/// The hub's views (HWS-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// By kind, as the main tree groups.
    #[default]
    Category,
    /// By wire harness and cable unit.
    Structured,
    /// Flat; `grouped` puts items under their harness or unit.
    List { grouped: bool },
}

/// One row of a view: a heading or an item (by index into the items), and its depth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Heading(String, usize),
    Item(usize, usize),
}

fn group_by(items: &[&Item], key: impl Fn(&Item) -> String) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (k, i) in items.iter().enumerate() {
        let g = key(i);
        match out.iter_mut().find(|(x, _)| *x == g) {
            Some((_, v)) => v.push(k),
            None => out.push((g, vec![k])),
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The rows of `items` in view `v`.
pub fn rows(items: &[&Item], v: View) -> Vec<Row> {
    let headed = |groups: Vec<(String, Vec<usize>)>| {
        let mut out = Vec::new();
        for (g, ks) in groups {
            out.push(Row::Heading(g, 0));
            out.extend(ks.into_iter().map(|k| Row::Item(k, 1)));
        }
        out
    };
    match v {
        View::Category => headed(group_by(items, |i| match i.kind {
            Kind::Function(_) => "Functions".to_string(),
            Kind::Connection(_) => "Connections".to_string(),
            Kind::Object(_) => "Objects".to_string(),
        })),
        View::Structured | View::List { grouped: true } => headed(group_by(items, |i| {
            if !i.harness.is_empty() {
                format!("Wire harness {}", i.harness)
            } else if !i.unit.is_empty() {
                format!("Cable unit {}", i.unit)
            } else {
                "Not assigned".to_string()
            }
        })),
        View::List { grouped: false } => (0..items.len()).map(|k| Row::Item(k, 0)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_exchange::{FileConnection, FileEnd, FileFunction};

    fn item(key: &str, harness: &str, state: State) -> Item {
        Item {
            key: key.into(),
            label: key.into(),
            harness: harness.into(),
            unit: String::new(),
            kind: Kind::Function(FileFunction {
                dt: key.into(),
                ..Default::default()
            }),
            state,
            object: None,
        }
    }

    #[test]
    fn the_example_filter_shows_only_harness_members() {
        let items = [
            item("X1", "H1", State::Ready),
            item("X2", "", State::Ready),
            item("X3", "H2", State::Placed),
        ];
        // Wire harness is not blank Or kind is connection.
        let f = HubFilter {
            name: "Harness members".into(),
            conditions: vec![
                Condition {
                    join: Join::And,
                    criterion: Criterion::WireHarness,
                    operator: Operator::IsNotBlank,
                    value: String::new(),
                },
                Condition {
                    join: Join::Or,
                    criterion: Criterion::Kind,
                    operator: Operator::Is,
                    value: "connection".into(),
                },
            ],
        };
        let shown: Vec<&str> = items
            .iter()
            .filter(|i| f.admits(i))
            .map(|i| i.key.as_str())
            .collect();
        assert_eq!(shown, ["X1", "X3"]);
        // And binds tighter: harness not blank And state is Placed.
        let g = HubFilter {
            name: "g".into(),
            conditions: vec![
                f.conditions[0].clone(),
                Condition {
                    join: Join::And,
                    criterion: Criterion::State,
                    operator: Operator::Is,
                    value: "Placed".into(),
                },
            ],
        };
        assert_eq!(items.iter().filter(|i| g.admits(i)).count(), 1);
        // Views.
        let refs: Vec<&Item> = items.iter().collect();
        let r = rows(&refs, View::Structured);
        assert_eq!(r[0], Row::Heading("Not assigned".into(), 0));
        assert_eq!(rows(&refs, View::List { grouped: false }).len(), 3);
        let conn = Item {
            kind: Kind::Connection(FileConnection {
                source: FileEnd::default(),
                target: FileEnd::default(),
                ..Default::default()
            }),
            ..item("K", "", State::ConnectionMismatch)
        };
        assert!(f.admits(&conn));
        assert_eq!(action(&conn), Some(Action::Reconnect));
        assert_eq!(action(&items[0]), Some(Action::Place));
    }

    #[test]
    fn filters_exclusions_marks_and_styles_live_on_the_document() {
        let mut doc = Document::new();
        let d = crate::object::Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        let f = HubFilter {
            name: "All".into(),
            conditions: vec![],
        };
        crate::command::apply_raw(
            &mut doc,
            set_filters(document, std::slice::from_ref(&f), "All").unwrap(),
        );
        assert_eq!(active(&doc, document), Some(f.clone()));
        assert!(set_filters(document, &[f.clone(), f], "").is_err());
        let a = item("X1", "", State::Ready);
        let mut placed = item("X2", "", State::Placed);
        placed.object = Some(ObjectId::new());
        let c = set_excluded(&doc, document, &["X1".into()], true);
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(style(&doc, document, &a).colour, Colour::Grey);
        assert!(style(&doc, document, &a).italic);
        let c = set_excluded(&doc, document, &["X1".into()], false);
        crate::command::apply_raw(&mut doc, vec![c]);
        let c = set_marked(&doc, document, &[&a], true).unwrap();
        crate::command::apply_raw(&mut doc, vec![c]);
        assert_eq!(
            style(&doc, document, &a),
            Style {
                colour: Colour::Red,
                strike: true,
                italic: false,
                warning: false
            }
        );
        assert!(set_marked(&doc, document, &[&placed], true).is_err());
        let gone = item("X3", "", State::DeletedInSource);
        assert!(style(&doc, document, &gone).warning);
        assert_eq!(style(&doc, document, &placed).colour, Colour::Grey);
    }
}
