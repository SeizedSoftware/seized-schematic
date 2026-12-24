//! Named property arrangements of a project (T3.7; spec DEV-040, DEV-041; ADR-0019): a
//! `property_arrangement` object under the project root per saved arrangement, bound to one
//! symbol variant; components reference them by name.

use crate::arrangement::{Arrangement, PlacedProperty};
use crate::command::Change;
use crate::component::{LIBRARY_KEY, NUMBER_KEY, SymbolRef, VARIANT_KEY};
use crate::object::{Document, Object, ObjectId};
use crate::symbol::{DEFAULT_SETTING, VariantName};
use crate::value::{MlText, Value};

pub const CLASS: &str = "property_arrangement";
/// The identifying name, unique per project and never changed.
pub const NAME_KEY: &str = "name";
pub const DISPLAY_KEY: &str = "displayed_name";
pub const DEFAULT_KEY: &str = "is_default";
/// The default of connection definition points placed for cables and shields (DEV-041).
pub const CABLE_DEFAULT_KEY: &str = "is_default_for_cable_connections";
/// The placed properties (TOML, the format of a component's own arrangement).
pub const DATA_KEY: &str = "arrangement_data";
/// A function's reference to a named arrangement.
pub const REF_KEY: &str = "property_arrangement_name";

/// One named arrangement.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub id: ObjectId,
    pub name: String,
    pub displayed: MlText,
    pub symbol: SymbolRef,
    pub default: bool,
    /// The default of definition points placed by cable definition lines and shields.
    pub cable_default: bool,
    pub properties: Vec<PlacedProperty>,
}

impl Named {
    fn of(o: &Object) -> Option<Named> {
        Some(Named {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            displayed: match o.get(DISPLAY_KEY) {
                Some(Value::MlText(m)) => m.clone(),
                _ => MlText::default(),
            },
            symbol: SymbolRef::of(o)?,
            default: matches!(o.get(DEFAULT_KEY), Some(Value::Bool(true))),
            cable_default: matches!(o.get(CABLE_DEFAULT_KEY), Some(Value::Bool(true))),
            properties: Arrangement::from_text(o.text(DATA_KEY))?.properties,
        })
    }

    /// The arrangement it gives a component.
    pub fn arrangement(&self) -> Arrangement {
        Arrangement {
            variant: self.symbol.variant,
            properties: self.properties.clone(),
        }
    }

    /// Its name in `lang`, else its identifying name.
    pub fn label(&self, lang: &crate::value::Lang) -> String {
        self.displayed
            .get(lang, lang)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.name)
            .to_string()
    }
}

/// Every named arrangement of the project, by name.
pub fn all(doc: &Document) -> Vec<Named> {
    let mut v: Vec<Named> = doc.of_class(CLASS).filter_map(Named::of).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// The named arrangements bound to `symbol` (its library, number and variant).
pub fn for_symbol(doc: &Document, symbol: &SymbolRef) -> Vec<Named> {
    all(doc)
        .into_iter()
        .filter(|n| n.symbol == *symbol)
        .collect()
}

/// What a component shows when it has no arrangement of its own (ADR-0019): the named one
/// it references, none for the reserved "Default setting", else the default of its variant.
pub fn chosen(doc: &Document, o: &Object, symbol: &SymbolRef) -> Option<Named> {
    let candidates = for_symbol(doc, symbol);
    match o.text(REF_KEY) {
        DEFAULT_SETTING => None,
        // DEV-041: a definition point placed for a cable or shield takes the default for
        // cable connections first.
        "" if for_cable(o) => candidates
            .iter()
            .find(|n| n.cable_default)
            .or_else(|| candidates.iter().find(|n| n.default))
            .cloned(),
        "" => candidates.into_iter().find(|n| n.default),
        name => candidates
            .iter()
            .find(|n| n.name == name)
            .or_else(|| candidates.iter().find(|n| n.default))
            .cloned(),
    }
}

/// The changes that save `properties` as named arrangement `name` for `symbol`, creating
/// it or overwriting the one of that name (which updates every component using it); with
/// `default`, the others of that symbol variant lose their flag. Errors when the name
/// belongs to another symbol variant: names are unique per project.
pub fn save(
    doc: &Document,
    root: ObjectId,
    name: &str,
    symbol: &SymbolRef,
    properties: &[PlacedProperty],
    default: bool,
) -> Result<Vec<Change>, String> {
    let name = name.trim();
    if name.is_empty() || name == DEFAULT_SETTING {
        return Err(format!("\"{name}\" cannot name an arrangement"));
    }
    let data = Value::Text(
        Arrangement {
            variant: symbol.variant,
            properties: properties.to_vec(),
        }
        .to_text(),
    );
    let existing = all(doc).into_iter().find(|n| n.name == name);
    let mut changes = match &existing {
        Some(n) if n.symbol != *symbol => {
            return Err(format!(
                "The arrangement {name} belongs to symbol {}: {} ({})",
                n.symbol.library,
                n.symbol.number,
                n.symbol.variant.label()
            ));
        }
        Some(n) => vec![Change::set(n.id, DATA_KEY, data)],
        None => {
            let mut o = Object::new(CLASS);
            o.parent = Some(root);
            for (key, value) in [
                (NAME_KEY, Value::Text(name.to_string())),
                (LIBRARY_KEY, Value::Text(symbol.library.clone())),
                (NUMBER_KEY, Value::Int(i64::from(symbol.number))),
                (VARIANT_KEY, Value::Text(symbol.variant.label().to_string())),
                (DEFAULT_KEY, Value::Bool(default)),
                (DATA_KEY, data),
            ] {
                o.props.insert_raw(key, 0, value);
            }
            vec![Change::Insert(o)]
        }
    };
    if let Some(n) = existing.filter(|_| default) {
        changes.extend(set_default(doc, &n, true));
    } else if default {
        changes.extend(clear_defaults(doc, symbol, name));
    }
    Ok(changes)
}

/// The changes flagging `n` as its symbol variant's default, or not; at most one is.
pub fn set_default(doc: &Document, n: &Named, on: bool) -> Vec<Change> {
    let mut changes = Vec::new();
    if n.default != on {
        changes.push(Change::set(n.id, DEFAULT_KEY, Value::Bool(on)));
    }
    if on {
        changes.extend(clear_defaults(doc, &n.symbol, &n.name));
    }
    changes
}

/// Whether `o` is a connection definition point placed by a cable definition line or
/// shield (DEV-041: they take the default for cable connections).
fn for_cable(o: &Object) -> bool {
    o.class == crate::definition_point::CLASS && !o.text(crate::cable::DEFINED_BY_KEY).is_empty()
}

/// The changes flagging `n` as the default for cable connections of its symbol variant, or
/// not (DEV-041); at most one is.
pub fn set_cable_default(doc: &Document, n: &Named, on: bool) -> Vec<Change> {
    let mut changes = Vec::new();
    if n.cable_default != on {
        changes.push(Change::set(n.id, CABLE_DEFAULT_KEY, Value::Bool(on)));
    }
    if on {
        changes.extend(
            for_symbol(doc, &n.symbol)
                .into_iter()
                .filter(|x| x.cable_default && x.name != n.name)
                .map(|x| Change::set(x.id, CABLE_DEFAULT_KEY, Value::Bool(false))),
        );
    }
    changes
}

/// The changes clearing the default flag of `symbol`'s arrangements other than `keep`.
fn clear_defaults(doc: &Document, symbol: &SymbolRef, keep: &str) -> Vec<Change> {
    for_symbol(doc, symbol)
        .into_iter()
        .filter(|n| n.default && n.name != keep)
        .map(|n| Change::set(n.id, DEFAULT_KEY, Value::Bool(false)))
        .collect()
}

/// The components using `n` (DEV-041): those referencing it, and for the default, those of
/// its symbol variant that choose nothing.
pub fn users(doc: &Document, n: &Named) -> Vec<ObjectId> {
    doc.of_class(crate::function::CLASS)
        .chain(doc.of_class(crate::definition_point::CLASS))
        .chain(doc.of_class(crate::placeholder::CLASS))
        .chain(doc.of_class(crate::segment_graphics::CLASS))
        .chain(doc.of_class(crate::model_view::CLASS))
        .chain(doc.of_class(crate::outline_page::POINT_CLASS))
        .chain(doc.of_class(crate::drilling_frame::CLASS))
        .filter(|o| !own_applies(o))
        .filter(|o| subject_of(doc, o).is_some_and(|r| r == n.symbol))
        .filter(|o| chosen(doc, o, &n.symbol).is_some_and(|c| c.name == n.name))
        .map(|o| o.id)
        .collect()
}

/// What object `o`'s arrangements are bound to: its symbol variant, or the fixed subject of
/// placeholder objects (ADR-0103), segment placements (PRE-036), model views (P3D-051), part placements and
/// mounting panels (ADR-0256), or the function definition of a 3D placement (DEV-040).
pub fn subject_of(doc: &Document, o: &Object) -> Option<SymbolRef> {
    if crate::placeholder::is(o) {
        Some(crate::placeholder::arrangement_subject())
    } else if o.class == crate::model_view::CLASS {
        Some(crate::model_view::arrangement_subject())
    } else if o.class == crate::outline_page::POINT_CLASS {
        Some(crate::outline_page::arrangement_subject())
    } else if crate::drilling_frame::is(o) {
        Some(crate::drilling_frame::arrangement_subject())
    } else if crate::segment_graphics::is(o) {
        Some(crate::segment_graphics::arrangement_subject(doc, o))
    } else {
        crate::panel_layout::arrangement_subject(o)
            .or_else(|| crate::placement3d::arrangement_subject(o))
            .or_else(|| SymbolRef::of(o))
    }
}

/// How many components use `n` (DEV-041 Check usage).
pub fn usage(doc: &Document, n: &Named) -> usize {
    users(doc, n).len()
}

/// Whether `o`'s own arrangement is made for its current variant (it then shows it).
fn own_applies(o: &Object) -> bool {
    let variant = VariantName::parse(o.text(VARIANT_KEY)).unwrap_or(VariantName::A);
    o.get(crate::arrangement::KEY)
        .and_then(Value::as_text)
        .and_then(Arrangement::from_text)
        .is_some_and(|a| a.variant == variant)
}

/// The changes removing every named arrangement no component uses (DEV-041).
pub fn remove_unused(doc: &Document) -> Vec<Change> {
    all(doc)
        .into_iter()
        .filter(|n| usage(doc, n) == 0)
        .map(|n| Change::Remove(n.id))
        .collect()
}

/// The extension of an arrangement container (DEV-041 Export, ADR-0103).
pub const CONTAINER_EXT: &str = "sscharr";

/// One named arrangement as exchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Exchanged {
    pub name: String,
    #[serde(default)]
    pub displayed: MlText,
    pub library: String,
    pub number: u32,
    pub variant: VariantName,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub cable_default: bool,
    #[serde(default)]
    pub properties: Vec<PlacedProperty>,
}

impl Exchanged {
    pub fn of(n: &Named) -> Exchanged {
        Exchanged {
            name: n.name.clone(),
            displayed: n.displayed.clone(),
            library: n.symbol.library.clone(),
            number: n.symbol.number,
            variant: n.symbol.variant,
            default: n.default,
            cable_default: n.cable_default,
            properties: n.properties.clone(),
        }
    }

    pub fn symbol(&self) -> SymbolRef {
        SymbolRef {
            library: self.library.clone(),
            number: self.number,
            variant: self.variant,
        }
    }
}

/// An arrangement container: named arrangements with what they are bound to (DEV-041,
/// ADR-0103), as TOML.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Container {
    #[serde(default, rename = "arrangement")]
    pub arrangements: Vec<Exchanged>,
}

impl Container {
    pub fn of(named: &[Named]) -> Container {
        Container {
            arrangements: named.iter().map(Exchanged::of).collect(),
        }
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).expect("arrangements serialise")
    }

    pub fn from_text(text: &str) -> Result<Container, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

/// The changes adding `e` to the project (DEV-041 Import, ADR-0103): as saving does, an
/// arrangement of the name bound to the same subject is replaced; one bound to another is
/// refused. Its displayed name and its default flags come along.
pub fn import(doc: &Document, root: ObjectId, e: &Exchanged) -> Result<Vec<Change>, String> {
    let symbol = e.symbol();
    let mut changes = save(doc, root, &e.name, &symbol, &e.properties, e.default)?;
    let id = match changes.iter().find_map(|c| match c {
        Change::Insert(o) if o.class == CLASS => Some(o.id),
        _ => None,
    }) {
        Some(id) => id,
        None => all(doc)
            .into_iter()
            .find(|n| n.name == e.name.trim())
            .map(|n| n.id)
            .ok_or("the arrangement was not saved")?,
    };
    if !e.displayed.is_empty() {
        changes.push(Change::set(
            id,
            DISPLAY_KEY,
            Value::MlText(e.displayed.clone()),
        ));
    }
    if e.cable_default {
        changes.push(Change::set(id, CABLE_DEFAULT_KEY, Value::Bool(true)));
        changes.extend(
            for_symbol(doc, &symbol)
                .into_iter()
                .filter(|x| x.cable_default && x.name != e.name.trim())
                .map(|x| Change::set(x.id, CABLE_DEFAULT_KEY, Value::Bool(false))),
        );
    }
    Ok(changes)
}

/// The named arrangements objects `objects` reference by name (ADR-0103: what a macro carries
/// so the objects show the same elsewhere).
pub fn referenced(doc: &Document, objects: &[Object]) -> Vec<Named> {
    let named = all(doc);
    let mut out: Vec<Named> = Vec::new();
    for o in objects {
        let name = o.text(REF_KEY);
        if name.is_empty() || name == DEFAULT_SETTING || out.iter().any(|n| n.name == name) {
            continue;
        }
        if let Some(n) = named.iter().find(|n| n.name == name) {
            out.push(n.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol::Placeholder;
    use seized_geom::Point;

    fn coil() -> SymbolRef {
        SymbolRef {
            library: "IEC_Symbol".into(),
            number: 1,
            variant: VariantName::A,
        }
    }

    fn props(x: f64) -> Vec<PlacedProperty> {
        vec![PlacedProperty::of(&Placeholder {
            rotated: None,
            property: "dt_displayed".into(),
            slot: 0,
            at: Point::new(x, 0.0),
            align: 0,
            angle: 0.0,
        })]
    }

    fn session() -> (crate::command::Session, ObjectId) {
        let mut s = crate::command::Session::new(
            Document::new(),
            crate::props::PropertyRegistry::standard(),
        );
        let root = Object::new(crate::props::class::PROJECT);
        let id = root.id;
        s.commit("root", vec![Change::Insert(root)]).unwrap();
        (s, id)
    }

    fn component(s: &mut crate::command::Session, r: &SymbolRef, reference: &str) -> ObjectId {
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(LIBRARY_KEY, 0, Value::Text(r.library.clone()));
        o.props
            .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(r.number)));
        o.props
            .insert_raw(VARIANT_KEY, 0, Value::Text(r.variant.label().into()));
        if !reference.is_empty() {
            o.props
                .insert_raw(REF_KEY, 0, Value::Text(reference.into()));
        }
        let id = o.id;
        s.commit("component", vec![Change::Insert(o)]).unwrap();
        id
    }

    #[test]
    fn a_default_arrangement_is_what_components_show_unless_they_choose() {
        // DEV-040 acceptance: save "Compact" as default for a variant; inserting that
        // symbol uses it.
        let (mut s, root) = session();
        let r = coil();
        let c = save(&s.doc, root, "Compact", &r, &props(-8.0), true).unwrap();
        s.commit("save", c).unwrap();
        let new = component(&mut s, &r, "");
        let compact = chosen(&s.doc, s.doc.get(new).unwrap(), &r).unwrap();
        assert_eq!(compact.name, "Compact");
        assert_eq!(compact.properties, props(-8.0));
        // The reserved name shows the placeholders.
        let plain = component(&mut s, &r, DEFAULT_SETTING);
        assert!(chosen(&s.doc, s.doc.get(plain).unwrap(), &r).is_none());
        // A second default takes the flag; overwriting updates the users.
        let c = save(&s.doc, root, "Wide", &r, &props(-20.0), true).unwrap();
        s.commit("save", c).unwrap();
        let shown = chosen(&s.doc, s.doc.get(new).unwrap(), &r).unwrap();
        assert_eq!(shown.name, "Wide");
        let named = component(&mut s, &r, "Compact");
        let c = save(&s.doc, root, "Compact", &r, &props(-4.0), false).unwrap();
        s.commit("save", c).unwrap();
        let c = chosen(&s.doc, s.doc.get(named).unwrap(), &r).unwrap();
        assert_eq!((c.properties.clone(), c.default), (props(-4.0), false));
        // Names are unique per project.
        let mut other = r.clone();
        other.variant = VariantName::B;
        assert!(save(&s.doc, root, "Compact", &other, &props(0.0), false).is_err());
        assert!(save(&s.doc, root, DEFAULT_SETTING, &r, &props(0.0), false).is_err());
    }

    #[test]
    fn cable_points_take_the_default_for_cable_connections() {
        // DEV-041: "Default for cable connections" is used by definition points placed for
        // cables and shields; other points take the variant's default; at most one has it.
        let (mut s, root) = session();
        let mut cable_point =
            crate::definition_point::new_object(root, Point::new(0.0, 0.0), VariantName::A, &[]);
        let plain = cable_point.clone();
        cable_point
            .props
            .insert_raw(crate::cable::DEFINED_BY_KEY, 0, Value::Text("line".into()));
        let r = SymbolRef::of(&plain).unwrap();
        for (name, default) in [("Plain", true), ("Cable", false), ("Other", false)] {
            let c = save(&s.doc, root, name, &r, &props(0.0), default).unwrap();
            s.commit("save", c).unwrap();
        }
        let named = |s: &crate::command::Session, name: &str| {
            all(&s.doc).into_iter().find(|n| n.name == name).unwrap()
        };
        let shown = |s: &crate::command::Session, o: &Object| chosen(&s.doc, o, &r).unwrap().name;
        assert_eq!(shown(&s, &cable_point), "Plain", "no cable default yet");
        let c = set_cable_default(&s.doc, &named(&s, "Cable"), true);
        s.commit("cable", c).unwrap();
        assert_eq!(shown(&s, &cable_point), "Cable");
        assert_eq!(shown(&s, &plain), "Plain");
        let c = set_cable_default(&s.doc, &named(&s, "Other"), true);
        s.commit("other", c).unwrap();
        assert!(
            !named(&s, "Cable").cable_default,
            "one default for cable connections"
        );
        assert_eq!(shown(&s, &cable_point), "Other");
    }

    #[test]
    fn remove_unused_keeps_the_arrangements_in_use() {
        // DEV-041 acceptance: arrangements with usage 0 disappear.
        let (mut s, root) = session();
        let r = coil();
        for (name, default) in [("Used", false), ("Unused", false), ("Default", true)] {
            let c = save(&s.doc, root, name, &r, &props(0.0), default).unwrap();
            s.commit("save", c).unwrap();
        }
        component(&mut s, &r, "Used");
        component(&mut s, &r, "");
        let usages: Vec<(String, usize)> = all(&s.doc)
            .iter()
            .map(|n| (n.name.clone(), usage(&s.doc, n)))
            .collect();
        assert_eq!(
            usages,
            [
                ("Default".to_string(), 1),
                ("Unused".to_string(), 0),
                ("Used".to_string(), 1)
            ]
        );
        let c = remove_unused(&s.doc);
        s.commit("remove", c).unwrap();
        let left: Vec<String> = all(&s.doc).into_iter().map(|n| n.name).collect();
        assert_eq!(left, ["Default", "Used"]);
    }

    #[test]
    fn a_container_carries_arrangements_into_another_project() {
        // DEV-041 Export/Import (ADR-0103): the container holds what the arrangement is
        // bound to, its displayed name and flags; importing adds it, replaces one of the
        // name for the same subject and refuses one for another.
        let (mut a, root_a) = session();
        let r = coil();
        let c = save(&a.doc, root_a, "Compact", &r, &props(-8.0), true).unwrap();
        a.commit("save", c).unwrap();
        let ph = crate::placeholder::arrangement_subject();
        let c = save(&a.doc, root_a, "Anchor", &ph, &props(3.0), false).unwrap();
        a.commit("save", c).unwrap();
        let text = Container::of(&all(&a.doc)).to_text();
        let back = Container::from_text(&text).unwrap();
        assert_eq!(back.arrangements.len(), 2);
        let (mut b, root_b) = session();
        for e in &back.arrangements {
            let c = import(&b.doc, root_b, e).unwrap();
            b.commit("import", c).unwrap();
        }
        let got = all(&b.doc);
        assert_eq!(got.len(), 2);
        let compact = got.iter().find(|n| n.name == "Compact").unwrap();
        assert!(compact.default);
        assert_eq!(compact.symbol, r);
        assert_eq!(got.iter().find(|n| n.name == "Anchor").unwrap().symbol, ph);
        // Again: replaced, not doubled.
        let c = import(&b.doc, root_b, &back.arrangements[0]).unwrap();
        b.commit("import", c).unwrap();
        assert_eq!(all(&b.doc).len(), 2);
        // The name taken by another subject.
        let mut clash = back.arrangements[0].clone();
        clash.variant = VariantName::B;
        assert!(import(&b.doc, root_b, &clash).is_err());
    }
}
