//! The function definitions tab of a harness part (HPRT-009, HLIB-029): which function
//! definition holds which pin, and the actions on both. The definitions are the part's
//! function templates (PART-021), so the schematic module reads what is assigned here.
//!
//! A pin function (a plug's pin, a terminal) stands for one pin or terminal designation:
//! library pins sharing it are its connection points, a pin without connection point
//! designations takes the function whole. Every other function names its pins by its
//! connection point designations.
//!
//! The actions work on a [`Sheet`], a copy of the part's templates and pins; its
//! [`Sheet::changes`] say what differs from the document.

use crate::command::Change;
use crate::function_definitions::{self as fd, Definition, ReportRole};
use crate::function_template as ft;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_pins::{self as pn, Gender, PinKind};
use crate::harness_tasks::Said;
use crate::object::{Document, Object, ObjectId};
use crate::terminal_devices::TEMPLATE_DESIGNATION_KEY;
use crate::value::Value;

/// The radius of a pin generated without a window to measure it by, in mm.
pub const PIN_RADIUS: f64 = 1.0;

/// One place of a function definition: a connection point, or the whole function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// The connection point, counted from 1; 0 for the whole function.
    pub number: u16,
    pub designation: String,
    pub pin: Option<ObjectId>,
    /// The definition has fewer connection points, so the pin must be reassigned (red).
    pub surplus: bool,
}

/// Where an entry moves in its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Top,
    Up,
    Down,
    Bottom,
}

impl Move {
    fn target(self, from: usize, len: usize) -> usize {
        match self {
            Move::Top => 0,
            Move::Up => from.saturating_sub(1),
            Move::Down => (from + 1).min(len - 1),
            Move::Bottom => len - 1,
        }
    }
}

/// The function definitions a harness item type can use (HLIB-029), for the pop-up.
pub fn supported(t: ItemType) -> Vec<&'static Definition> {
    use ItemType::*;
    let categories: &[&str] = match t {
        Connector => &["Pin", "Plug definition"],
        Terminal => &["Terminal"],
        Splice => &["Connection splicer / line connector"],
        Capacitor => &["Capacitor"],
        Resistor => &["Resistor"],
        Light => &["Light", "Signal lamp"],
        // Everything else may stand for any device, so nothing is held back.
        _ => &[],
    };
    fd::library()
        .definitions
        .iter()
        .filter(|d| !d.general && !d.deprecated && d.path[0] == "Electrical engineering")
        .filter(|d| d.report != ReportRole::Graphic)
        .filter(|d| categories.is_empty() || categories.contains(&d.path[2].as_str()))
        .collect()
}

/// Whether a template of this definition stands for one pin or terminal designation.
fn is_named(d: Option<&Definition>) -> bool {
    d.is_some_and(|d| matches!(d.report, ReportRole::Pin | ReportRole::Terminal))
}

fn definition(t: &Object) -> Option<&'static Definition> {
    fd::library().get(t.text(ft::DEFINITION_KEY))
}

/// The pin's part before the separator: its terminal or pin designation.
fn head(item: ItemType, pin: &Object) -> &str {
    if item == ItemType::Terminal && !pin.text(pn::TERMINAL_KEY).is_empty() {
        pin.text(pn::TERMINAL_KEY)
    } else {
        pin.text(pn::DESIGNATION_KEY)
    }
}

/// The connection point of template `t` holding `pin`: 0 for the whole function.
fn place(item: ItemType, t: &Object, pin: &Object) -> Option<u16> {
    let (head, tail) = (head(item, pin), pin.text(pn::CP_KEY));
    let name = t.text(TEMPLATE_DESIGNATION_KEY);
    let slot = |d: &str| {
        ft::designations(t)
            .into_iter()
            .find(|(_, x)| *x == d)
            .map(|(n, _)| n)
    };
    if !name.is_empty() && !head.is_empty() {
        if name != head {
            return None;
        }
        if item == ItemType::Terminal && level(t) != pin_level(pin) {
            return None;
        }
        return if tail.is_empty() { Some(0) } else { slot(tail) };
    }
    let full = format!("{head}:{tail}");
    [head, tail, full.as_str()]
        .into_iter()
        .filter(|d| !d.is_empty())
        .find_map(slot)
}

fn level(t: &Object) -> i64 {
    t.get(ft::LEVEL_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// The level number of a terminal pin; levels are texts such as `Level 2` or `2`.
fn pin_level(pin: &Object) -> i64 {
    pin.text(pn::LEVEL_KEY)
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .unwrap_or(0)
}

/// The pins of part `part` no function definition holds (HPRT-009). A part without function
/// definitions has none unassigned: it defines no functions to assign to.
pub fn unassigned(doc: &Document, part: ObjectId) -> Vec<&Object> {
    let templates = ft::templates(doc, part);
    let Some(item) = doc.get(part).and_then(hl::item_type) else {
        return Vec::new();
    };
    if templates.is_empty() {
        return Vec::new();
    }
    pn::pins(doc, part)
        .into_iter()
        .filter(|p| !templates.iter().any(|t| place(item, t, p).is_some()))
        .collect()
}

/// Where the pins one function definition of part `part` holds differ though they are of one
/// function (HWS-040): a plug's in their plug designation, a relay's in their index, a
/// terminal's in level and terminal designation; and levels of a terminal whose function
/// definitions give them different terminal designations.
pub fn mixed(doc: &Document, part: ObjectId) -> Vec<Said> {
    let Some(item) = doc.get(part).and_then(hl::item_type) else {
        return Vec::new();
    };
    let keys: &[(&str, &'static str)] = match item {
        ItemType::Connector | ItemType::ConnectableObject => &[(
            pn::DESIGNATION_KEY,
            "one function definition has the plug designations {1}",
        )],
        ItemType::RelayContactor => &[(
            pn::INDEX_KEY,
            "one function definition has the coil and contact indices {1}",
        )],
        ItemType::Terminal => &[
            (pn::LEVEL_KEY, "one function definition has the levels {1}"),
            (
                pn::TERMINAL_KEY,
                "one function definition has the terminal designations {1}",
            ),
        ],
        _ => &[],
    };
    let pins = pn::pins(doc, part);
    let several = |pins: &[&Object], key: &str| -> Option<String> {
        let mut values: Vec<&str> = pins.iter().map(|p| p.text(key)).collect();
        values.retain(|v| !v.is_empty());
        values.sort_unstable();
        values.dedup();
        (values.len() > 1).then(|| values.join(", "))
    };
    let mut out: Vec<Said> = Vec::new();
    let mut held: Vec<&Object> = Vec::new();
    for t in ft::templates(doc, part) {
        let its: Vec<&Object> = pins
            .iter()
            .copied()
            .filter(|p| place(item, t, p).is_some())
            .collect();
        for (key, text) in keys {
            out.extend(several(&its, key).map(|v| Said::new(text, [v])));
        }
        held.extend(its);
    }
    if item == ItemType::Terminal {
        let mut levels: Vec<&str> = held.iter().map(|p| p.text(pn::LEVEL_KEY)).collect();
        levels.sort_unstable();
        levels.dedup();
        for level in levels {
            let there: Vec<&Object> = held
                .iter()
                .copied()
                .filter(|p| p.text(pn::LEVEL_KEY) == level)
                .collect();
            let text = "level {1} has the terminal designations {2}";
            let values = several(&there, pn::TERMINAL_KEY);
            out.extend(values.map(|v| Said::new(text, [level.to_string(), v])));
        }
    }
    out.dedup();
    out
}

/// A part's function definitions and pins while an action works on them.
#[derive(Debug, Clone)]
pub struct Sheet {
    part: ObjectId,
    item: ItemType,
    gender: Gender,
    /// The grouped pin new pins go under.
    container: Option<ObjectId>,
    pub templates: Vec<Object>,
    pub pins: Vec<Object>,
}

impl Sheet {
    pub fn of(doc: &Document, part: ObjectId) -> Result<Sheet, String> {
        let o = doc.get(part).ok_or("No such part")?;
        let item = hl::item_type(o)
            .filter(|t| t.is_connectable())
            .ok_or("Only parts built from pins have function definitions")?;
        Ok(Sheet {
            part,
            item,
            gender: pn::gender(doc, o),
            container: pn::container(doc, part).map(|o| o.id),
            templates: ft::templates(doc, part).into_iter().cloned().collect(),
            pins: pn::pins(doc, part).into_iter().cloned().collect(),
        })
    }

    pub fn item(&self) -> ItemType {
        self.item
    }

    fn template(&self, id: ObjectId) -> Result<usize, String> {
        self.templates
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| "No such function definition".to_string())
    }

    fn holder(&self, pin: &Object) -> Option<(usize, u16)> {
        self.templates
            .iter()
            .enumerate()
            .find_map(|(k, t)| place(self.item, t, pin).map(|s| (k, s)))
    }

    /// The places of the function definition `t`, held and empty.
    pub fn slots(&self, t: &Object) -> Vec<Slot> {
        let held: Vec<(u16, &Object)> = self
            .pins
            .iter()
            .filter_map(|p| place(self.item, t, p).map(|s| (s, p)))
            .collect();
        let whole = |p: Option<&Object>| Slot {
            number: 0,
            designation: t.text(TEMPLATE_DESIGNATION_KEY).to_string(),
            pin: p.map(|p| p.id),
            surplus: false,
        };
        let d = definition(t);
        let count = d.and_then(Definition::point_count);
        if let Some((_, p)) = held.iter().find(|(s, _)| *s == 0) {
            let mut out = vec![whole(Some(p))];
            // A second pin of the same designation has no place of its own.
            out.extend(
                held.iter()
                    .filter(|(s, _)| *s == 0)
                    .skip(1)
                    .map(|(_, p)| Slot {
                        surplus: true,
                        ..whole(Some(p))
                    }),
            );
            return out;
        }
        let names = ft::designations(t);
        if is_named(d) && names.is_empty() && count != Some(0) {
            return vec![whole(None)];
        }
        let last = names.last().map_or(0, |(n, _)| *n as usize);
        (1..=last.max(count.unwrap_or(0)))
            .flat_map(|n| {
                let number = n as u16;
                let slot = |pin: Option<&Object>, extra: bool| Slot {
                    number,
                    designation: names
                        .iter()
                        .find(|(k, _)| *k == number)
                        .map_or(String::new(), |(_, d)| (*d).to_string()),
                    pin: pin.map(|p| p.id),
                    surplus: extra || count.is_some_and(|c| n > c),
                };
                let mut here: Vec<Slot> = held
                    .iter()
                    .filter(|(s, _)| *s == number)
                    .enumerate()
                    .map(|(k, (_, p))| slot(Some(p), k > 0))
                    .collect();
                if here.is_empty() {
                    here.push(slot(None, false));
                }
                here
            })
            .filter(|s| s.pin.is_some() || !s.surplus)
            .collect()
    }

    /// The pins in no function definition.
    pub fn unassigned(&self) -> Vec<&Object> {
        self.pins
            .iter()
            .filter(|p| self.holder(p).is_none())
            .collect()
    }

    /// A new, empty function definition `key` at the end of the list.
    pub fn add(&mut self, key: &str) -> Result<ObjectId, String> {
        let mut t = Object::new(ft::CLASS);
        t.parent = Some(self.part);
        t.props
            .insert_raw(ft::DEFINITION_KEY, 0, Value::Text(key.into()));
        if let Some(e) = ft::check(&t) {
            return Err(e);
        }
        let id = t.id;
        self.templates.push(t);
        Ok(id)
    }

    /// Edit function definition: `ids` become definitions of `key`; pins the new type has no
    /// place for stay as surplus ones until they are reassigned.
    pub fn replace(&mut self, ids: &[ObjectId], key: &str) -> Result<(), String> {
        for id in ids {
            let k = self.template(*id)?;
            let t = &mut self.templates[k];
            t.props
                .insert_raw(ft::DEFINITION_KEY, 0, Value::Text(key.into()));
            if let Some(e) = ft::check(t) {
                return Err(e);
            }
        }
        Ok(())
    }

    /// Removes the function definitions `ids`; their pins become unassigned.
    pub fn remove(&mut self, ids: &[ObjectId]) {
        self.templates.retain(|t| !ids.contains(&t.id));
    }

    /// Takes `pins` out of their function definitions.
    pub fn unassign(&mut self, pins: &[ObjectId]) {
        for id in pins {
            let Some(pin) = self.pins.iter().find(|p| p.id == *id).cloned() else {
                continue;
            };
            while let Some((k, slot)) = self.holder(&pin) {
                let t = &mut self.templates[k];
                if slot > 0 {
                    t.props.remove(ft::DESIGNATIONS_KEY, slot);
                }
                // The name goes with the last pin: an empty function takes any pin.
                if slot == 0 || ft::designations(t).is_empty() {
                    t.props.remove(TEMPLATE_DESIGNATION_KEY, 0);
                    t.props.remove(ft::LEVEL_KEY, 0);
                }
                if slot == 0 {
                    clear_designations(t);
                }
            }
        }
    }

    /// Puts `pin`, which no definition holds, into template `k`'s first free place.
    fn put(&mut self, k: usize, pin: &Object) -> bool {
        let (h, tail) = (head(self.item, pin).to_string(), pin.text(pn::CP_KEY));
        let t = &self.templates[k];
        let d = definition(t);
        let slots = self.slots(t);
        let empty = slots.iter().all(|s| s.pin.is_none());
        let named = is_named(d) && !h.is_empty();
        let fits =
            !named || empty || t.text(TEMPLATE_DESIGNATION_KEY) == h && level(t) == pin_level(pin);
        if d.and_then(Definition::point_count) == Some(0) || !fits {
            return false;
        }
        let name = if named || h.is_empty() { tail } else { &h };
        // Two points of one function cannot have the same designation.
        if !named
            && slots
                .iter()
                .any(|s| s.pin.is_some() && s.designation == name)
        {
            return false;
        }
        let whole = named && tail.is_empty();
        if whole && !empty {
            return false;
        }
        let name = Value::Text(name.to_string());
        let free = slots
            .iter()
            .find(|s| s.number > 0 && s.pin.is_none() && !s.surplus)
            .map(|s| s.number);
        let next = slots.iter().map(|s| s.number).max().unwrap_or(0) + 1;
        let count = d.and_then(Definition::point_count);
        let slot = free.or(count.is_none_or(|c| next as usize <= c).then_some(next));
        let at = if whole { Some(0) } else { slot };
        let Some(at) = at else { return false };
        let t = &mut self.templates[k];
        if empty && named {
            clear_designations(t);
            t.props
                .insert_raw(TEMPLATE_DESIGNATION_KEY, 0, Value::Text(h));
            match pin_level(pin) {
                n if n > 0 && self.item == ItemType::Terminal => {
                    t.props.insert_raw(ft::LEVEL_KEY, 0, Value::Int(n));
                }
                _ => {
                    t.props.remove(ft::LEVEL_KEY, 0);
                }
            }
        }
        if at > 0 {
            // A cleared function starts at its first point again.
            let at = if empty && named { 1 } else { at };
            t.props.insert_raw(ft::DESIGNATIONS_KEY, at, name);
        }
        true
    }

    /// Moves `pins` into the function definition `id` (drag and drop); refused, leaving the
    /// sheet as it was, when they do not all fit.
    pub fn assign(&mut self, id: ObjectId, pins: &[ObjectId]) -> Result<(), String> {
        let mut next = self.clone();
        next.unassign(pins);
        let k = next.template(id)?;
        for p in pins {
            let pin = next.pin(*p)?;
            if !next.put(k, &pin) {
                return Err(format!(
                    "Pin {} has no free place in this function definition",
                    pn::full_name(self.item, &pin)
                ));
            }
        }
        *self = next;
        Ok(())
    }

    fn pin(&self, id: ObjectId) -> Result<Object, String> {
        self.pins
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| "No such pin".to_string())
    }

    /// Assign to new function definition: definitions of `key` for `pins`, as many as they
    /// need.
    pub fn assign_new(&mut self, key: &str, pins: &[ObjectId]) -> Result<(), String> {
        let mut next = self.clone();
        next.unassign(pins);
        let first = next.templates.len();
        for p in pins {
            let pin = next.pin(*p)?;
            let taken = (first..next.templates.len()).any(|k| next.put(k, &pin));
            if !taken {
                next.add(key)?;
                let k = next.templates.len() - 1;
                if !next.put(k, &pin) {
                    return Err("This function definition has no connection points".into());
                }
            }
        }
        *self = next;
        Ok(())
    }

    /// Assign default function definitions: all existing ones make way for the defaults of
    /// the item type, chosen by the pin count and, for connectors, the gender.
    pub fn assign_defaults(&mut self) -> Result<(), String> {
        if self.pins.is_empty() {
            return Err("The part has no pins".into());
        }
        let mut next = self.clone();
        next.templates.clear();
        // The pins of one designation make one function; without one, all of them do.
        let mut groups: Vec<((String, i64), Vec<ObjectId>)> = Vec::new();
        let by_name = matches!(
            self.item,
            ItemType::Connector | ItemType::Terminal | ItemType::ConnectableObject
        );
        for p in &self.pins {
            let key = if by_name {
                (head(self.item, p).to_string(), pin_level(p))
            } else {
                Default::default()
            };
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(p.id),
                None => groups.push((key, vec![p.id])),
            }
        }
        for (_, pins) in groups {
            next.assign_new(&default_key(self.item, self.gender, pins.len())?, &pins)?;
        }
        *self = next;
        Ok(())
    }

    /// Whether a function definition has an empty place to generate a pin for.
    pub fn has_empty_slot(&self) -> bool {
        self.templates
            .iter()
            .any(|t| self.slots(t).iter().any(|s| s.pin.is_none()))
    }

    /// Generate pins based on function definition: a pin for every empty place, in rows
    /// around the origin of the 3D window unless they go under a grouped pin. Returns how
    /// many.
    pub fn generate(&mut self) -> usize {
        let mut made: Vec<Object> = Vec::new();
        for k in 0..self.templates.len() {
            let slots = self.slots(&self.templates[k]);
            let named = is_named(definition(&self.templates[k]));
            for s in slots.iter().filter(|s| s.pin.is_none()) {
                let mut pin = Object::new(pn::PIN_CLASS);
                pin.parent = Some(self.container.unwrap_or(self.part));
                pin.props.insert_raw(
                    pn::PIN_KIND_KEY,
                    0,
                    Value::Text(PinKind::Single.key().into()),
                );
                let free = self.free_name();
                let mut set = |key: &str, v: &str| {
                    pin.props.insert_raw(key, 0, Value::Text(v.to_string()));
                };
                let t = &self.templates[k];
                let own = t.text(TEMPLATE_DESIGNATION_KEY).to_string();
                let key = if self.item == ItemType::Terminal {
                    pn::TERMINAL_KEY
                } else {
                    pn::DESIGNATION_KEY
                };
                let named_lvl = level(t);
                if named {
                    set(key, if own.is_empty() { &free } else { &own });
                    if s.number > 0 {
                        let cp = if s.designation.is_empty() {
                            s.number.to_string()
                        } else {
                            s.designation.clone()
                        };
                        set(pn::CP_KEY, &cp);
                    }
                    if named_lvl > 0 && self.item == ItemType::Terminal {
                        set(pn::LEVEL_KEY, &named_lvl.to_string());
                    }
                } else {
                    let cp = if s.designation.is_empty() {
                        &free
                    } else {
                        &s.designation
                    };
                    set(pn::DESIGNATION_KEY, cp);
                    set(pn::CP_KEY, cp);
                }
                self.pins.push(pin.clone());
                let holds = place(self.item, &self.templates[k], &pin).is_some();
                if !holds {
                    self.put(k, &pin);
                }
                made.push(pin);
            }
        }
        if self.container.is_none() {
            for (pin, at) in made.iter().zip(arrangement(made.len())) {
                let p = self
                    .pins
                    .iter_mut()
                    .find(|p| p.id == pin.id)
                    .expect("just added");
                for (key, v) in [
                    (pn::X_KEY, at[0]),
                    (pn::Y_KEY, at[1]),
                    (pn::Z_KEY, at[2]),
                    (pn::RADIUS_KEY, PIN_RADIUS),
                ] {
                    p.props.insert_raw(key, 0, Value::Dec(v));
                }
            }
        }
        made.len()
    }

    /// The first number no pin and no function definition uses as a designation.
    fn free_name(&self) -> String {
        (1..)
            .map(|n: usize| n.to_string())
            .find(|n| {
                !self
                    .pins
                    .iter()
                    .any(|p| head(self.item, p) == n || p.text(pn::CP_KEY) == n)
                    && !self.templates.iter().any(|t| {
                        t.text(TEMPLATE_DESIGNATION_KEY) == n
                            || ft::designations(t).iter().any(|(_, d)| d == n)
                    })
            })
            .expect("numbers do not run out")
    }

    /// Moves the function definition `id` in the list.
    pub fn move_definition(&mut self, id: ObjectId, to: Move) -> Result<(), String> {
        let k = self.template(id)?;
        let t = self.templates.remove(k);
        let at = to.target(k, self.templates.len() + 1);
        self.templates.insert(at, t);
        Ok(())
    }

    /// Moves `pin` among the connection points of its function definition.
    pub fn move_pin(&mut self, pin: ObjectId, to: Move) -> Result<(), String> {
        let p = self.pin(pin)?;
        let (k, slot) = self.holder(&p).ok_or("The pin is not assigned")?;
        if slot == 0 {
            return Ok(());
        }
        let count = self.slots(&self.templates[k]).len().max(slot as usize);
        let t = &mut self.templates[k];
        let mut list: Vec<Option<Value>> = (1..=count)
            .map(|n| t.props.get(ft::DESIGNATIONS_KEY, n as u16).cloned())
            .collect();
        let from = slot as usize - 1;
        let v = list.remove(from);
        list.insert(to.target(from, list.len() + 1), v);
        clear_designations(t);
        for (n, v) in list.into_iter().enumerate() {
            if let Some(v) = v {
                t.props.insert_raw(ft::DESIGNATIONS_KEY, n as u16 + 1, v);
            }
        }
        Ok(())
    }

    /// The contact or coil index of a relay's function and of its pins is one property
    /// (HPRT-013): `value` for the function `id` is or belongs to.
    pub fn set_index(&mut self, id: ObjectId, value: &str) {
        let mut k = self.template(id).ok();
        if let Some(p) = self.pins.iter_mut().find(|p| p.id == id) {
            set_text(p, pn::INDEX_KEY, 0, value);
            let pin = self.pins.iter().find(|p| p.id == id);
            k = pin.and_then(|p| self.holder(p)).map(|(k, _)| k);
        }
        if let Some(k) = k {
            set_text(&mut self.templates[k], ft::INDEX_KEY, 1, value);
            self.share_index(k, value);
        }
    }

    fn share_index(&mut self, k: usize, value: &str) {
        let held: Vec<ObjectId> = self
            .slots(&self.templates[k])
            .iter()
            .filter_map(|s| s.pin)
            .collect();
        for p in self.pins.iter_mut().filter(|p| held.contains(&p.id)) {
            set_text(p, pn::INDEX_KEY, 0, value);
        }
    }

    /// Functions and pins put together agree on their index: the function's, or that of its
    /// first pin that has one.
    fn agree_on_indices(&mut self) {
        for k in 0..self.templates.len() {
            let t = &self.templates[k];
            let own = |key: &str, s: u16, o: &Object| {
                let v = o.props.get(key, s).and_then(Value::as_text);
                v.filter(|v| !v.is_empty()).map(String::from)
            };
            let value = own(ft::INDEX_KEY, 1, t).or_else(|| {
                let pin = |id| self.pins.iter().find(|p| p.id == id);
                self.slots(t)
                    .iter()
                    .filter_map(|s| pin(s.pin?))
                    .find_map(|p| own(pn::INDEX_KEY, 0, p))
            });
            if let Some(v) = value {
                set_text(&mut self.templates[k], ft::INDEX_KEY, 1, &v);
                self.share_index(k, &v);
            }
        }
    }

    /// What differs from `doc`, the templates numbered in their order.
    pub fn changes(mut self, doc: &Document) -> Vec<Change> {
        if self.item == ItemType::RelayContactor {
            self.agree_on_indices();
        }
        for (n, t) in self.templates.iter_mut().enumerate() {
            t.props
                .insert_raw(ft::POSITION_KEY, 0, Value::Int(n as i64 + 1));
        }
        let mut out: Vec<Change> = ft::templates(doc, self.part)
            .into_iter()
            .filter(|t| !self.templates.iter().any(|x| x.id == t.id))
            .map(|t| Change::Remove(t.id))
            .collect();
        for o in self.pins.into_iter().chain(self.templates) {
            let Some(old) = doc.get(o.id) else {
                out.push(Change::Insert(o));
                continue;
            };
            let set = |key: &str, slot: u16, value: Option<Value>| Change::SetProp {
                id: o.id,
                key: key.to_string(),
                slot,
                value,
            };
            for (k, s, _) in old
                .props
                .iter()
                .filter(|(k, s, _)| o.props.get(k, *s).is_none())
            {
                out.push(set(k, s, None));
            }
            for (k, s, v) in o
                .props
                .iter()
                .filter(|(k, s, v)| old.props.get(k, *s) != Some(v))
            {
                out.push(set(k, s, Some(v.clone())));
            }
        }
        out
    }
}

/// What else changes when the contact or coil index of `id`, a relay's pin or function, is
/// set to `value` (HPRT-013), with that change itself; nothing for other parts.
pub fn set_index(doc: &Document, id: ObjectId, value: &str) -> Vec<Change> {
    let mut above = doc.get(id);
    let part = loop {
        match above {
            Some(o) if o.class == crate::parts::CLASS => break o,
            Some(o) => above = o.parent.and_then(|p| doc.get(p)),
            None => return Vec::new(),
        }
    };
    if hl::item_type(part) != Some(ItemType::RelayContactor) {
        return Vec::new();
    }
    let Ok(mut sheet) = Sheet::of(doc, part.id) else {
        return Vec::new();
    };
    sheet.set_index(id, value);
    sheet.changes(doc)
}

fn set_text(o: &mut Object, key: &str, slot: u16, value: &str) {
    if value.is_empty() {
        o.props.remove(key, slot);
    } else {
        o.props
            .insert_raw(key, slot, Value::Text(value.to_string()));
    }
}

fn clear_designations(t: &mut Object) {
    let slots: Vec<u16> = ft::designations(t).iter().map(|(n, _)| *n).collect();
    for s in slots {
        t.props.remove(ft::DESIGNATIONS_KEY, s);
    }
}

/// `n` places in rows of ten at a distance of four radii, centred on the origin (HLIB-031's
/// default arrangement).
pub fn arrangement(n: usize) -> Vec<[f64; 3]> {
    const ROW: usize = 10;
    let pitch = 4.0 * PIN_RADIUS;
    let (cols, rows) = (n.min(ROW), n.div_ceil(ROW));
    let mid = |count: usize| (count.max(1) - 1) as f64 / 2.0;
    (0..n)
        .map(|k| {
            [
                ((k % ROW) as f64 - mid(cols)) * pitch,
                (mid(rows) - (k / ROW) as f64) * pitch,
                0.0,
            ]
        })
        .collect()
}

/// The key of the function definition `n` pins of an item of type `t` get by default.
fn default_key(t: ItemType, gender: Gender, n: usize) -> Result<String, String> {
    use ItemType::*;
    // The groups to look in, best first, and the name wanted there.
    let (groups, name): (Vec<String>, Option<&str>) = match t {
        Connector if n <= 2 => (
            vec!["Pin, 2 connection points".into()],
            Some(match gender {
                Gender::NotSet => "Male and female pin",
                Gender::Male => "Male pin, 2 connection points",
                Gender::Female => "Female pin, 2 connection points",
            }),
        ),
        Connector => (
            vec!["Pin, variable".into()],
            Some(match gender {
                Gender::NotSet => "Pin, variable",
                Gender::Male => "Male pin, variable",
                Gender::Female => "Female pin, variable",
            }),
        ),
        Terminal => (
            vec![
                format!(
                    "Terminals, {n} connection point{}",
                    if n == 1 { "" } else { "s" }
                ),
                "Terminal, variable".into(),
            ],
            None,
        ),
        Splice => (
            vec![
                format!("Line connector, {n} connection points"),
                format!("Connection splicer, {n} connection points"),
                "Connection splicer, variable".into(),
            ],
            None,
        ),
        Capacitor | Resistor | Fuse | Light | Motor => {
            let kind = match t {
                Capacitor => "Capacitor",
                Resistor => "Resistor",
                Fuse => "Fuse",
                Light => "Light",
                _ => "Motor",
            };
            let count = format!("{n} connection points");
            let own = fd::library()
                .definitions
                .iter()
                .filter(|d| d.path[2] == kind && d.point_count() == Some(n))
                .map(|d| d.path[3].clone())
                .find(|g| g.ends_with(&count));
            (
                own.into_iter()
                    .chain([
                        format!("{kind}, single"),
                        format!("{kind}, variable"),
                        "Device connection point, variable".into(),
                    ])
                    .collect(),
                None,
            )
        }
        _ => (
            vec![
                match n {
                    1 => "Device connection point".into(),
                    _ => format!("Device connection point, {n} connection points"),
                },
                "Device connection point, variable".into(),
            ],
            None,
        ),
    };
    let all = &fd::library().definitions;
    groups
        .iter()
        .find_map(|g| {
            all.iter().find(|d| {
                d.path[0] == "Electrical engineering"
                    && d.path[3] == *g
                    && !d.general
                    && !d.deprecated
                    && d.point_count().is_none_or(|c| c == n || t == Connector)
                    && name.is_none_or(|w| d.name() == w)
            })
        })
        .map(|d| d.key.clone())
        .ok_or_else(|| "There is no default function definition for these pins".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::harness_part::test_library::{item, library};

    fn connector(n: usize) -> (Session, ObjectId) {
        let (mut s, root) = library(&[ItemType::Connector]);
        let con = item(&mut s, root, ItemType::Connector, "C1");
        let (_, g) = pn::add_group(&s.doc, con, None).unwrap();
        s.commit("group", g).unwrap();
        let p = pn::add_table_pins(&s.doc, con, n).unwrap();
        s.commit("pins", p).unwrap();
        (s, con)
    }

    fn apply(s: &mut Session, part: ObjectId, f: impl FnOnce(&mut Sheet)) {
        let mut sheet = Sheet::of(&s.doc, part).unwrap();
        f(&mut sheet);
        let c = sheet.changes(&s.doc);
        s.commit("functions", c).unwrap();
    }

    fn key(name: &str) -> String {
        fd::library()
            .definitions
            .iter()
            .find(|d| d.name() == name && d.path[0] == "Electrical engineering")
            .unwrap()
            .key
            .clone()
    }

    fn blocked(s: &Session, part: ObjectId) -> bool {
        crate::harness_library_ops::issues(&s.doc, s.doc.get(part).unwrap())
            .iter()
            .any(|i| i.error)
    }

    #[test]
    fn default_definitions_hold_every_pin_and_one_taken_out_blocks_saving() {
        // HPRT-009 AC.
        let (mut s, con) = connector(4);
        s.commit(
            "gender",
            vec![Change::set(con, pn::GENDER_KEY, Value::Text("male".into()))],
        )
        .unwrap();
        apply(&mut s, con, |f| f.assign_defaults().unwrap());
        let t = ft::templates(&s.doc, con);
        assert_eq!(t.len(), 4);
        assert_eq!(
            definition(t[0]).unwrap().name(),
            "Male pin, 2 connection points"
        );
        assert_eq!(t[2].text(TEMPLATE_DESIGNATION_KEY), "3");
        assert!(!blocked(&s, con));
        let pin = pn::pins(&s.doc, con)[1].id;
        apply(&mut s, con, |f| f.unassign(&[pin]));
        assert_eq!(unassigned(&s.doc, con).len(), 1);
        assert!(blocked(&s, con));
        // Reassigned to the definition it left, the part can be saved again.
        let t = ft::templates(&s.doc, con)[1].id;
        apply(&mut s, con, |f| f.assign(t, &[pin]).unwrap());
        assert!(!blocked(&s, con));
    }

    #[test]
    fn pins_of_one_designation_share_a_function() {
        // HLIB-029: multi-valued connection point designations with several library pins.
        let (mut s, con) = connector(3);
        let ids: Vec<ObjectId> = pn::pins(&s.doc, con).iter().map(|p| p.id).collect();
        let named = ids
            .iter()
            .zip(["A", "B", "C"])
            .flat_map(|(id, cp)| {
                [
                    Change::set(*id, pn::DESIGNATION_KEY, Value::Text("7".into())),
                    Change::set(*id, pn::CP_KEY, Value::Text(cp.into())),
                ]
            })
            .collect();
        s.commit("name", named).unwrap();
        apply(&mut s, con, |f| f.assign_defaults().unwrap());
        let t = ft::templates(&s.doc, con);
        assert_eq!(t.len(), 1);
        assert_eq!(definition(t[0]).unwrap().name(), "Pin, variable");
        assert_eq!(ft::designations(t[0]), [(1, "A"), (2, "B"), (3, "C")]);
        // The last one moves to the top.
        apply(&mut s, con, |f| f.move_pin(ids[2], Move::Top).unwrap());
        let t = ft::templates(&s.doc, con);
        assert_eq!(ft::designations(t[0]), [(1, "C"), (2, "A"), (3, "B")]);
        // A definition of two points leaves the third pin over.
        let id = t[0].id;
        let mut sheet = Sheet::of(&s.doc, con).unwrap();
        sheet
            .replace(&[id], &key("Male pin, 2 connection points"))
            .unwrap();
        let slots = sheet.slots(&sheet.templates[0]);
        assert_eq!(
            slots.iter().map(|x| x.surplus).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn a_relays_function_and_its_pins_have_one_index() {
        // HPRT-013: the pin table's contact or coil index is the function's own.
        let (mut s, root) = library(&[ItemType::RelayContactor]);
        let relay = item(&mut s, root, ItemType::RelayContactor, "K1");
        let (_, g) = pn::add_group(&s.doc, relay, None).unwrap();
        s.commit("group", g).unwrap();
        let p = pn::add_table_pins(&s.doc, relay, 4).unwrap();
        s.commit("pins", p).unwrap();
        let ids: Vec<ObjectId> = pn::pins(&s.doc, relay).iter().map(|p| p.id).collect();
        s.commit(
            "index",
            vec![Change::set(ids[0], pn::INDEX_KEY, Value::Text("1".into()))],
        )
        .unwrap();
        let no = fd::library()
            .definitions
            .iter()
            .find(|d| d.name() == "NO auxiliary contact" && d.point_count() == Some(2))
            .unwrap();
        apply(&mut s, relay, |f| {
            f.assign_new(&no.key, &ids[..2]).unwrap();
            f.assign_new(&no.key, &ids[2..]).unwrap();
        });
        let pins = |s: &Session| -> Vec<String> {
            let text = |p: &&Object| p.text(pn::INDEX_KEY).to_string();
            pn::pins(&s.doc, relay).iter().map(text).collect()
        };
        assert_eq!(pins(&s), ["1", "1", "", ""]);
        let made: Vec<ObjectId> = ft::templates(&s.doc, relay).iter().map(|t| t.id).collect();
        let index = |s: &Session, k: usize| {
            let v = s.doc.get(made[k]).unwrap().props.get(ft::INDEX_KEY, 1);
            v.and_then(Value::as_text).unwrap_or("").to_string()
        };
        assert_eq!((index(&s, 0), index(&s, 1)), ("1".into(), String::new()));
        // From a pin to the function, and from the function to its pins.
        let cs = set_index(&s.doc, ids[3], "2");
        s.commit("pin", cs).unwrap();
        assert_eq!((index(&s, 1), pins(&s)[2].as_str()), ("2".into(), "2"));
        let cs = set_index(&s.doc, made[0], "");
        s.commit("function", cs).unwrap();
        assert_eq!(pins(&s), ["", "", "2", "2"]);
    }

    #[test]
    fn pins_are_generated_for_empty_places_only() {
        let (mut s, root) = library(&[ItemType::Splice]);
        let sp = item(&mut s, root, ItemType::Splice, "S1");
        let three = key("Connection splicer, 3 connection points");
        apply(&mut s, sp, |f| {
            f.add(&three).unwrap();
            assert!(f.has_empty_slot());
            assert_eq!(f.generate(), 3);
            assert!(!f.has_empty_slot());
            assert_eq!(f.generate(), 0);
        });
        let pins = pn::pins(&s.doc, sp);
        assert_eq!(pins.len(), 3);
        let xs: Vec<f64> = pins
            .iter()
            .map(|p| p.get(pn::X_KEY).and_then(Value::as_dec).unwrap())
            .collect();
        assert_eq!(xs.iter().sum::<f64>(), 0.0, "around the origin: {xs:?}");
        assert!(unassigned(&s.doc, sp).is_empty());
        // Four pins of a three point splicer need a second one.
        let mut ids: Vec<ObjectId> = pins.iter().map(|p| p.id).collect();
        let (more, c) = pn::add_pin(&s.doc, sp, "9", [0.0; 3], 1.0).unwrap();
        s.commit("pin", vec![c]).unwrap();
        ids.push(more);
        apply(&mut s, sp, |f| {
            let old: Vec<ObjectId> = f.templates.iter().map(|t| t.id).collect();
            f.remove(&old);
            f.assign_new(&three, &ids).unwrap();
        });
        assert_eq!(ft::templates(&s.doc, sp).len(), 2);
        assert!(unassigned(&s.doc, sp).is_empty());
    }

    #[test]
    fn every_connectable_type_has_defaults_for_any_pin_count() {
        for t in ItemType::ALL.iter().copied().filter(|t| t.is_connectable()) {
            for n in 1..=12 {
                assert!(default_key(t, Gender::NotSet, n).is_ok(), "{t:?} {n}");
            }
            assert!(!supported(t).is_empty(), "{t:?}");
        }
    }
}
