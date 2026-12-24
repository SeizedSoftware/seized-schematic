//! What a 3D document holds of the integration hub's items (ADR-0157), read once and looked up
//! by key: every item asks for its object, its pins and its groups, so that looking each up in
//! the document would take the square of the project's size.

use std::collections::{HashMap, HashSet};

use crate::harness_cable_units as cu;
use crate::harness_doc as hd;
use crate::harness_exchange::{FileConnection, FileEnd};
use crate::harness_exchange_parts::FilePart;
use crate::harness_groups as hg;
use crate::harness_hub::{classified_type, source_key};
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pins as pn;
use crate::object::{Document, Object, ObjectId};
use crate::parts;

pub struct Placed<'a> {
    pub doc: &'a Document,
    /// The placed parts by their hub key, and those without one by their name.
    placements: HashMap<&'a str, &'a Object>,
    named: HashMap<&'a str, &'a Object>,
    /// Every object made from an item, by class and key.
    keyed: HashMap<(&'a str, &'a str), &'a Object>,
    made: HashMap<&'a str, &'a Object>,
    /// What was made in the harness, but for paths, by part number and variant.
    own: HashMap<(&'a str, &'a str), Vec<&'a Object>>,
    /// The project's parts.
    parts: HashMap<(&'a str, &'a str), &'a Object>,
    /// The harnesses' names by the text members name them with; the units' by their content.
    harnesses: HashMap<String, &'a str>,
    units: HashMap<ObjectId, &'a str>,
    /// The pins with a wire on them.
    wired: HashSet<(ObjectId, ObjectId)>,
}

impl<'a> Placed<'a> {
    pub fn of(doc: &'a Document, document: ObjectId) -> Placed<'a> {
        let mut x = Placed {
            doc,
            placements: HashMap::new(),
            named: HashMap::new(),
            keyed: HashMap::new(),
            made: HashMap::new(),
            own: HashMap::new(),
            parts: HashMap::new(),
            harnesses: HashMap::new(),
            units: HashMap::new(),
            wired: HashSet::new(),
        };
        for o in doc.children(document) {
            let (class, name, key) = (o.class.as_str(), o.text(hd::NAME_KEY), source_key(o));
            if !key.is_empty() {
                x.keyed.entry((class, key)).or_insert(o);
                x.made.entry(key).or_insert(o);
            } else if class != hd::PATH_CLASS {
                x.own.entry(hd::part_of(o)).or_default().push(o);
            }
            match class {
                hd::PLACEMENT_CLASS => {
                    let by = if key.is_empty() {
                        x.named.entry(name)
                    } else {
                        x.placements.entry(key)
                    };
                    by.or_insert(o);
                }
                hd::PATH_CLASS if o.text(hd::PATH_KIND_KEY) == "wire" => {
                    for s in [EndSide::A, EndSide::B] {
                        if let End::Pin { placement, pin } = hpa::end(o, s) {
                            x.wired.insert((placement, pin));
                        }
                    }
                }
                hg::HARNESS_CLASS => {
                    x.harnesses.insert(hg::id_text(o.id), name);
                }
                _ => {}
            }
        }
        for u in cu::units(doc, document) {
            for i in cu::content(u) {
                x.units.entry(i.object).or_insert(u.text(hd::NAME_KEY));
            }
        }
        if let Some(s) = crate::part_reference::store(doc) {
            for o in doc.children(s.id).filter(|o| o.class == parts::CLASS) {
                let of = (o.text(parts::NUMBER_KEY), o.text(parts::VARIANT_KEY));
                x.parts.entry(of).or_insert(o);
            }
        }
        x
    }

    /// The placed part answering to source key `key`: by its hub key, else (HWS-046) a part
    /// without one named with that full device tag.
    pub fn placement(&self, key: &str) -> Option<&'a Object> {
        self.placements
            .get(key)
            .or_else(|| self.named.get(key))
            .copied()
    }

    /// The object of `class` made from item `key`.
    pub fn of_class(&self, class: &str, key: &str) -> Option<&'a Object> {
        self.keyed.get(&(class, key)).copied()
    }

    /// The object of any class made from item `key`.
    pub fn made(&self, key: &str) -> Option<&'a Object> {
        self.made.get(key).copied()
    }

    /// The objects of part `number`/`variant` that were made in the harness, paths aside.
    pub fn own(&self, number: &str, variant: &str) -> Vec<&'a Object> {
        self.own
            .get(&(number, variant))
            .cloned()
            .unwrap_or_default()
    }

    /// The names of the harness and the cable unit object `o` is in.
    pub fn groups(&self, o: &Object) -> (&'a str, &'a str) {
        let harness = self.harnesses.get(o.text(hg::MEMBER_KEY));
        (
            harness.copied().unwrap_or(""),
            self.units.get(&o.id).copied().unwrap_or(""),
        )
    }

    fn pins(&self, p: &Object) -> Vec<&'a Object> {
        if !hd::item_type(p).is_some_and(ItemType::is_connectable) {
            return Vec::new();
        }
        self.parts
            .get(&hd::part_of(p))
            .map_or(Vec::new(), |part| pn::pins(self.doc, part.id))
    }

    /// The pin of placement `p` designated `point` (in the project's parts copy).
    pub fn pin(&self, p: &Object, point: &str) -> Option<&'a Object> {
        self.pins(p)
            .into_iter()
            .find(|pin| pin.text(pn::DESIGNATION_KEY) == point)
    }

    /// Whether a wire is on pin `pin` of `placement`.
    pub fn wired(&self, placement: ObjectId, pin: ObjectId) -> bool {
        self.wired.contains(&(placement, pin))
    }

    /// Where source end `e` is in the document: a pin of its device, or of its terminal on the
    /// side the source names. A terminal takes the first of its pins no wire is on.
    pub fn end(&self, e: &FileEnd) -> Option<End> {
        if let Some(p) = self.placement(&e.dt)
            && let Some(pin) = self.pin(p, &e.point)
        {
            return Some(End::Pin {
                placement: p.id,
                pin: pin.id,
            });
        }
        let t = self.placement(&format!("{}:{}", e.dt, e.point))?;
        let pins = self.pins(t);
        let pin = match e.internal {
            Some(true) => pins.first(),
            Some(false) => pins.last(),
            None => pins
                .iter()
                .find(|p| !self.wired(t.id, p.id))
                .or(pins.first()),
        }?;
        Some(End::Pin {
            placement: t.id,
            pin: pin.id,
        })
    }

    /// Whether end `e` of a path is where the source has `want`.
    fn end_matches(&self, e: End, want: &FileEnd) -> bool {
        let End::Pin { placement, pin } = e else {
            return false;
        };
        let (Some(p), Some(q)) = (self.doc.get(placement), self.doc.get(pin)) else {
            return false;
        };
        let is = |key: &str| self.placement(key).map(|x| x.id) == Some(p.id);
        if is(&want.dt) {
            return q.text(pn::DESIGNATION_KEY) == want.point;
        }
        let pins = self.pins(p);
        is(&format!("{}:{}", want.dt, want.point))
            && match want.internal {
                _ if pins.len() < 2 => true,
                Some(true) => pins.first().map(|x| x.id) == Some(pin),
                Some(false) => pins.last().map(|x| x.id) == Some(pin),
                None => true,
            }
    }

    /// Which way round path `w` runs between the ends of `k`: its side A at the source, at the
    /// target, or neither.
    pub fn runs(&self, w: &Object, k: &FileConnection) -> Option<EndSide> {
        let (a, b) = (hpa::end(w, EndSide::A), hpa::end(w, EndSide::B));
        let is = |x, y| self.end_matches(x, &k.source) && self.end_matches(y, &k.target);
        if is(a, b) {
            Some(EndSide::A)
        } else {
            is(b, a).then_some(EndSide::B)
        }
    }

    /// Whether `o` holds a part other than `number`/`variant`; a rapid prototype stands for any.
    pub fn other_part(&self, o: &Object, (number, variant): (&str, &str)) -> bool {
        let of = hd::part_of(o);
        let prototype = self
            .parts
            .get(&of)
            .is_some_and(|p| crate::harness_prototypes::is_prototype(p));
        !number.is_empty() && !prototype && of != (number, variant)
    }

    /// The item type of an accessory: the project's part, else what its classification maps to.
    pub fn part_type(&self, p: &FilePart) -> Option<ItemType> {
        self.parts
            .get(&(p.part.as_str(), p.variant.as_str()))
            .and_then(|o| hl::item_type(o))
            .or_else(|| classified_type(p))
    }
}
