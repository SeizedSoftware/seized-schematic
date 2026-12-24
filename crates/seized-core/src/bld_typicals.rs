//! Typicals of the project generator and their macros (T12.3; spec BLD-008, BLD-009): the
//! operations every typical kind and configurator shares (create, duplicate, rename, delete
//! with the reference check, translate), and the macros of Macro Typicals (add, replace,
//! move, duplicate, delete, usage).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bld::{Content, Typical, TypicalKind};
use crate::bld_layout::{LayoutContent, layout_mut, set_layout_macro};
use crate::bld_rules::Binding;
use crate::dictionary::{Dictionary, Index, Options};
use crate::macros::{self, Kind};
use crate::object::Object;
use crate::placeholder;

/// A macro's kind as a library stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroKind {
    Window,
    Symbol,
    Page,
    Layout3d,
}

impl From<Kind> for MacroKind {
    fn from(k: Kind) -> MacroKind {
        match k {
            Kind::Window => MacroKind::Window,
            Kind::Symbol => MacroKind::Symbol,
            Kind::Page => MacroKind::Page,
            Kind::Layout3d => MacroKind::Layout3d,
        }
    }
}

/// A placeholder object of a macro: its name, its variables and their value sets
/// (BLD-009: a value-set macro's placeholder is named `#<Name>`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MacroPlaceholder {
    pub name: String,
    #[serde(default)]
    pub variables: Vec<String>,
    /// Value set name → variable → value.
    #[serde(default)]
    pub sets: BTreeMap<String, BTreeMap<String, String>>,
}

impl MacroPlaceholder {
    /// Whether it exposes its value sets to the generator (BLD-009).
    pub fn is_value_set(&self) -> bool {
        self.name.starts_with('#')
    }

    /// The values variable `var` takes across the value sets, each once, in order.
    pub fn values_of(&self, var: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for set in self.sets.values() {
            if let Some(v) = set.get(var)
                && !out.contains(v)
            {
                out.push(v.clone());
            }
        }
        out
    }
}

/// A macro of the macro library a Macro Typical uses: its file (relative to the macro
/// folder), kind, variant and placeholders (BLD-009). Later tasks add its rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroRef {
    pub file: String,
    pub kind: MacroKind,
    pub variant: char,
    #[serde(default)]
    pub placeholders: Vec<MacroPlaceholder>,
}

impl MacroRef {
    /// The reference to variant `variant` of a loaded macro file `file`, with the placeholders
    /// its objects hold.
    pub fn of(file: &str, kind: Kind, loaded: &macros::Loaded) -> MacroRef {
        MacroRef {
            file: file.to_string(),
            kind: kind.into(),
            variant: loaded.variant.letter,
            placeholders: loaded.objects.iter().filter_map(placeholder_of).collect(),
        }
    }

    /// The macro variables it exposes, each once.
    pub fn variables(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &self.placeholders {
            for v in &p.variables {
                if !out.contains(v) {
                    out.push(v.clone());
                }
            }
        }
        out
    }
}

impl MacroRef {
    /// The values its value sets give macro variable `var`, each once (BLD-013).
    pub fn values_of(&self, var: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in self.placeholders.iter().filter(|p| p.is_value_set()) {
            for v in p.values_of(var) {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        out
    }
}

fn placeholder_of(o: &Object) -> Option<MacroPlaceholder> {
    if !placeholder::is(o) {
        return None;
    }
    let d = placeholder::Data::of(o);
    Some(MacroPlaceholder {
        name: o.text(placeholder::NAME_KEY).to_string(),
        variables: d.variables.iter().map(|v| v.name.clone()).collect(),
        sets: d
            .sets
            .iter()
            .map(|s| (s.name.clone(), s.values.clone()))
            .collect(),
    })
}

/// A macro in a Macro Typical: the macro and the rules for it (BLD-010…013).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroElement {
    #[serde(flatten)]
    pub source: MacroRef,
    /// Whether it is generated (BLD-010).
    #[serde(default)]
    pub status: crate::bld_rules::Status,
    /// Where it is placed (BLD-011).
    #[serde(default)]
    pub position: crate::bld_rules::Position,
    /// Its page-structure identifier values (BLD-012).
    #[serde(default)]
    pub structure: crate::bld_rules::Structure,
    /// Its ladder number, a number or a formula (BLD-012, libraries with ladder logic).
    #[serde(default)]
    pub ladder: String,
    /// Macro variable → its binding (BLD-013).
    #[serde(default)]
    pub bindings: BTreeMap<String, Binding>,
}

impl MacroElement {
    pub fn new(source: MacroRef) -> MacroElement {
        MacroElement {
            source,
            status: Default::default(),
            position: Default::default(),
            structure: Default::default(),
            ladder: String::new(),
            bindings: BTreeMap::new(),
        }
    }
}

/// How many instances of an element the questionnaire may add (BLD-017).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "max")]
pub enum Instancing {
    /// One, not instantiable.
    #[default]
    Off,
    Unlimited,
    Max(u32),
}

/// An element of a Typical Group or configurator: a typical or group it holds, by name, with
/// its status, instancing and the bindings of its variables (BLD-016…018).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub typical: String,
    #[serde(default)]
    pub status: crate::bld_rules::Status,
    #[serde(default)]
    pub instances: Instancing,
    /// The element's variable → a fixed value, a formula, or the container's variable it was
    /// imported as (BLD-016, BLD-022); unbound variables are asked where the element is.
    #[serde(default)]
    pub values: BTreeMap<String, Binding>,
}

impl Element {
    pub fn of(typical: &str) -> Element {
        Element {
            typical: typical.to_string(),
            status: Default::default(),
            instances: Instancing::Off,
            values: BTreeMap::new(),
        }
    }
}

fn find<'a>(c: &'a Content, name: &str) -> Result<&'a Typical, String> {
    c.typicals
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))
}

fn find_mut<'a>(c: &'a mut Content, name: &str) -> Result<&'a mut Typical, String> {
    c.typicals
        .iter_mut()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))
}

fn check_name(c: &Content, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give a name".into());
    }
    if c.typicals.iter().any(|t| t.name == name) {
        return Err(format!("{name} exists already"));
    }
    Ok(name.to_string())
}

/// Creates a typical, group or configurator `name` of `kind` (BLD-008).
pub fn create(c: &mut Content, kind: TypicalKind, name: &str) -> Result<(), String> {
    let name = check_name(c, name)?;
    c.typicals.push(Typical::new(kind, &name));
    Ok(())
}

/// Duplicates `name` as a copy with a free name; the copy's name (BLD-008). Configurators
/// are not duplicated.
pub fn duplicate(c: &mut Content, name: &str) -> Result<String, String> {
    let src = find(c, name)?.clone();
    if src.kind == TypicalKind::Configurator {
        return Err("Configurators are created, not duplicated".into());
    }
    let copy = (1..)
        .map(|k| format!("{name}_{k}"))
        .find(|n| c.typicals.iter().all(|t| &t.name != n))
        .expect("an unbounded range has a free name");
    c.typicals.push(Typical {
        name: copy.clone(),
        ..src
    });
    Ok(copy)
}

/// Renames `old` to `new`, and the elements naming it with it (BLD-008).
pub fn rename(c: &mut Content, old: &str, new: &str) -> Result<(), String> {
    find(c, old)?;
    let new = check_name(c, new)?;
    for t in &mut c.typicals {
        if t.name == old {
            t.name = new.clone();
        }
        for e in &mut t.elements {
            if e.typical == old {
                e.typical = new.clone();
            }
        }
    }
    Ok(())
}

/// The groups and configurators holding `name` (BLD-008: the link check).
pub fn references(c: &Content, name: &str) -> Vec<String> {
    c.typicals
        .iter()
        .filter(|t| t.elements.iter().any(|e| e.typical == name))
        .map(|t| t.name.clone())
        .collect()
}

/// Deletes `name` (BLD-008). While groups or configurators hold it, the deletion is refused
/// naming them, unless `confirmed`: then it leaves them too.
pub fn delete(c: &mut Content, name: &str, confirmed: bool) -> Result<(), String> {
    find(c, name)?;
    let users = references(c, name);
    if !users.is_empty() && !confirmed {
        return Err(format!("{name} is used by {}", users.join(", ")));
    }
    c.typicals.retain(|t| t.name != name);
    for t in &mut c.typicals {
        t.elements.retain(|e| e.typical != name);
    }
    Ok(())
}

/// Sets `name`'s display name in `lang`, one of the library's `languages` (BLD-008).
pub fn translate(
    c: &mut Content,
    languages: &[String],
    name: &str,
    lang: &str,
    text: &str,
) -> Result<(), String> {
    if !languages.iter().any(|l| l == lang) {
        return Err(format!("{lang} is not a language of the library"));
    }
    let t = find_mut(c, name)?;
    if text.trim().is_empty() {
        t.display.remove(lang);
    } else {
        t.display.insert(lang.to_string(), text.trim().to_string());
    }
    Ok(())
}

/// Fills the missing display names of `name` and its variables from `dict` (BLD-008,
/// translations imported automatically), as the project's texts are translated: the display
/// name in `source` (else the technical name) as a whole, else word by word. Names already
/// given stay. How many were filled.
pub fn translate_from(
    c: &mut Content,
    languages: &[String],
    name: &str,
    dict: &Dictionary,
    source: &str,
) -> Result<usize, String> {
    let t = find_mut(c, name)?;
    let mut texts: Vec<(String, &mut BTreeMap<String, String>)> =
        vec![(t.name.clone(), &mut t.display)];
    texts.extend(
        t.variables
            .iter_mut()
            .map(|v| (v.name.clone(), &mut v.display)),
    );
    let mut filled = 0;
    for l in languages.iter().filter(|l| *l != source) {
        let index = Index::new(dict, source, l, Options::default());
        for (technical, display) in &mut texts {
            if display.contains_key(l) {
                continue;
            }
            let translated = index.translate(display.get(source).unwrap_or(technical));
            if translated.missing.is_empty() && !translated.text.trim().is_empty() {
                display.insert(l.clone(), translated.text);
                filled += 1;
            }
        }
    }
    if filled == 0 {
        return Err(format!("The dictionary has no translation for {name}"));
    }
    Ok(filled)
}

fn macro_typical<'a>(c: &'a mut Content, name: &str) -> Result<&'a mut Typical, String> {
    let t = find_mut(c, name)?;
    if t.kind != TypicalKind::Macro {
        return Err(format!("{name} is not a Macro Typical"));
    }
    Ok(t)
}

/// Adds macro `source` to Macro Typical `name` (BLD-009); its index.
pub fn add_macro(c: &mut Content, name: &str, source: MacroRef) -> Result<usize, String> {
    if source.kind == MacroKind::Layout3d {
        return Err("3D layout macros belong to Layout Space Typicals".into());
    }
    let t = macro_typical(c, name)?;
    t.macros.push(MacroElement::new(source));
    Ok(t.macros.len() - 1)
}

/// Replaces macro `at` of `name` with `source` (BLD-009): its rules stay where they still
/// apply, the bindings of macro variables the new macro also has.
pub fn replace_macro(
    c: &mut Content,
    name: &str,
    at: usize,
    source: MacroRef,
) -> Result<(), String> {
    let t = macro_typical(c, name)?;
    let m = t.macros.get_mut(at).ok_or("There is no such macro")?;
    let keep = source.variables();
    m.bindings.retain(|v, _| keep.contains(v));
    m.source = source;
    Ok(())
}

/// The Macro Typicals using macro file `file` (BLD-009 "usage").
pub fn macro_usage(c: &Content, file: &str) -> Vec<String> {
    c.typicals
        .iter()
        .filter(|t| t.macros.iter().any(|m| m.source.file == file))
        .map(|t| t.name.clone())
        .collect()
}

/// Reads a macro afresh from the macro library, or says why it cannot.
pub type Reread<'a, T> = &'a dyn Fn(&MacroRef) -> Result<T, String>;

/// Synchronizes the macros of `content` with the macro library (BLD-007): `current` reads a
/// macro afresh (its placeholders as the file now holds them), `layout` a 3D layout macro
/// with what it holds; both say why they cannot (the file or the variant is gone). A changed
/// macro is taken over with its rules kept, a variable generated from a macro variable gets
/// the values its value sets now have; what the macro no longer has is dropped: bindings of
/// its variables, function definitions of its rails. The messages name every dangling
/// reference and everything dropped.
pub fn sync_macros(
    content: &mut Content,
    current: Reread<'_, MacroRef>,
    layout: Reread<'_, (MacroRef, LayoutContent)>,
) -> Vec<String> {
    let mut messages = Vec::new();
    let mut layouts = Vec::new();
    for t in &mut content.typicals {
        for (k, m) in t.macros.iter_mut().enumerate() {
            let at = format!("{} macro {}: {}", t.name, k + 1, m.source.file);
            let fresh = match current(&m.source) {
                Ok(f) => f,
                Err(e) => {
                    messages.push(format!("{at} variant {}: {e}", m.source.variant));
                    continue;
                }
            };
            for (var, b) in &m.bindings {
                let Binding::Variable(name) = b else {
                    continue;
                };
                let old = m.source.values_of(var);
                if let Some(v) = t.variables.iter_mut().find(|v| &v.name == name)
                    && v.macro_variable.as_ref() == Some(var)
                    && v.selection == old
                {
                    v.selection = fresh.values_of(var);
                }
            }
            let vars = fresh.variables();
            m.bindings.retain(|b, _| {
                let keep = vars.contains(b);
                if !keep {
                    messages.push(format!("{at} no longer has the variable {b}"));
                }
                keep
            });
            m.source = fresh;
        }
        if let Some(l) = &t.layout {
            layouts.push((t.name.clone(), l.clone()));
        }
    }
    for (name, old) in layouts {
        let at = format!("{name}: {}", old.source.file);
        let set = layout(&old.source)
            .and_then(|(source, holds)| set_layout_macro(content, &name, source, &holds));
        match set.and_then(|()| layout_mut(content, &name)) {
            Err(e) => messages.push(format!("{at} variant {}: {e}", old.source.variant)),
            Ok(now) => {
                for r in old.rails.iter().filter(|r| !r.definitions.is_empty()) {
                    if !now.rails.iter().any(|n| n.rail == r.rail) {
                        messages.push(format!("{at} no longer has the rail {}", r.rail));
                    }
                }
            }
        }
    }
    messages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld::{delete_rows, duplicate_rows, move_rows};

    #[test]
    fn syncing_reports_dangling_references_and_keeps_rules() {
        // BLD-007 AC: a deleted macro variant is listed.
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "T").unwrap();
        add_macro(&mut c, "T", macro_ref("a.ems", &["X", "Y"])).unwrap();
        add_macro(&mut c, "T", macro_ref("gone.ems", &[])).unwrap();
        let t = &mut c.typicals[0];
        t.macros[0]
            .bindings
            .insert("X".into(), Binding::Fixed("1".into()));
        t.macros[0]
            .bindings
            .insert("Y".into(), Binding::Fixed("2".into()));
        t.macros[0].ladder = "7".into();
        let messages = sync_macros(
            &mut c,
            &|m| {
                if m.file == "a.ems" {
                    Ok(macro_ref("a.ems", &["X", "Z"]))
                } else {
                    Err("there is no such variant".into())
                }
            },
            &|_| Err("the file is gone".into()),
        );
        assert_eq!(
            messages,
            [
                "T macro 1: a.ems no longer has the variable Y",
                "T macro 2: gone.ems variant A: there is no such variant"
            ]
        );
        let m = &c.typicals[0].macros[0];
        assert_eq!(m.source.variables(), ["X", "Z"]);
        assert_eq!(m.ladder, "7", "rules kept");
        assert_eq!(m.bindings.len(), 1);
        assert_eq!(
            c.typicals[0].macros.len(),
            2,
            "a dangling macro stays to be fixed"
        );
    }

    fn macro_ref(file: &str, vars: &[&str]) -> MacroRef {
        MacroRef {
            file: file.into(),
            kind: MacroKind::Window,
            variant: 'A',
            placeholders: vec![MacroPlaceholder {
                name: "#Motor".into(),
                variables: vars.iter().map(|v| (*v).to_string()).collect(),
                sets: BTreeMap::new(),
            }],
        }
    }

    fn content() -> Content {
        let mut c = Content::default();
        create(&mut c, TypicalKind::Macro, "Motor").unwrap();
        create(&mut c, TypicalKind::Group, "Drives").unwrap();
        create(&mut c, TypicalKind::Configurator, "Line").unwrap();
        c.typicals[1].elements.push(Element::of("Motor"));
        c
    }

    #[test]
    fn deleting_a_typical_a_group_holds_reports_the_group() {
        // BLD-008 AC.
        let mut c = content();
        assert!(create(&mut c, TypicalKind::Macro, "Motor").is_err());
        let e = delete(&mut c, "Motor", false).unwrap_err();
        assert!(e.contains("Drives"), "{e}");
        assert_eq!(c.typicals.len(), 3, "nothing deleted");
        delete(&mut c, "Motor", true).unwrap();
        assert!(c.typicals[0].elements.is_empty(), "the group lets it go");
        // Rename carries the references; duplicates get a free name; configurators are not
        // duplicated.
        let mut c = content();
        rename(&mut c, "Motor", "Pump").unwrap();
        assert_eq!(references(&c, "Pump"), ["Drives"]);
        assert_eq!(duplicate(&mut c, "Pump").unwrap(), "Pump_1");
        assert_eq!(duplicate(&mut c, "Pump").unwrap(), "Pump_2");
        assert!(duplicate(&mut c, "Line").is_err());
    }

    #[test]
    fn display_names_by_hand_and_from_the_dictionary() {
        // BLD-008: only the library's languages; automatic import from the dictionary.
        let mut c = content();
        let langs: Vec<String> = ["de", "en", "nl"]
            .iter()
            .map(|l| (*l).to_string())
            .collect();
        assert!(translate(&mut c, &langs, "Motor", "fr", "Moteur").is_err());
        translate(&mut c, &langs, "Motor", "en", "Motor starter").unwrap();
        let mut dict = Dictionary::default();
        dict.keywords.push(crate::dictionary::Keyword {
            id: 1,
            comment: String::new(),
            texts: [
                ("en", "Motor starter"),
                ("de", "Motorstarter"),
                ("fr", "Démarreur"),
            ]
            .iter()
            .map(|(l, t)| ((*l).to_string(), (*t).to_string()))
            .collect(),
        });
        // A name no keyword holds as a whole is translated word by word.
        for (id, de, en) in [(2, "Reserve", "Spare"), (3, "Motor", "Motor")] {
            dict.keywords.push(crate::dictionary::Keyword {
                id,
                comment: String::new(),
                texts: BTreeMap::from([("en".into(), en.into()), ("de".into(), de.into())]),
            });
        }
        let vars = &mut c.typicals[0].variables;
        crate::bld_vars::create(vars, "Second").unwrap();
        vars[0].display.insert("en".into(), "Spare Motor".into());
        // nl has no text, fr is not a language of the library.
        assert_eq!(translate_from(&mut c, &langs, "Motor", &dict, "en"), Ok(2));
        assert_eq!(c.typicals[0].variables[0].display["de"], "Reserve Motor");
        assert_eq!(c.typicals[0].display["de"], "Motorstarter");
        assert!(translate_from(&mut c, &langs, "Drives", &dict, "en").is_err());
    }

    #[test]
    fn a_replaced_macro_keeps_the_rules_that_still_apply() {
        // BLD-009 AC.
        let mut c = content();
        add_macro(
            &mut c,
            "Motor",
            macro_ref("Starter.sschwm", &["Power", "Size"]),
        )
        .unwrap();
        add_macro(&mut c, "Motor", macro_ref("Lamp.sschwm", &[])).unwrap();
        {
            let m = &mut c.typicals[0].macros[0];
            m.bindings
                .insert("Power".into(), Binding::Variable("vPower".into()));
            m.bindings.insert("Size".into(), Binding::Fixed("4".into()));
        }
        replace_macro(&mut c, "Motor", 0, macro_ref("Starter2.sschwm", &["Power"])).unwrap();
        let m = &c.typicals[0].macros[0];
        assert_eq!(m.source.file, "Starter2.sschwm");
        assert_eq!(m.bindings.len(), 1);
        assert_eq!(m.bindings["Power"], Binding::Variable("vPower".into()));
        // Usage, move, duplicate, delete.
        assert_eq!(macro_usage(&c, "Lamp.sschwm"), ["Motor"]);
        move_rows(&mut c.typicals[0].macros, &[1], 1).unwrap();
        assert_eq!(c.typicals[0].macros[0].source.file, "Lamp.sschwm");
        duplicate_rows(&mut c.typicals[0].macros, &[0, 1]);
        assert_eq!(c.typicals[0].macros.len(), 4);
        delete_rows(&mut c.typicals[0].macros, &[0, 2]);
        let files: Vec<&str> = c.typicals[0]
            .macros
            .iter()
            .map(|m| m.source.file.as_str())
            .collect();
        assert_eq!(files, ["Starter2.sschwm", "Starter2.sschwm"]);
        // Only Macro Typicals hold macros; 3D layout macros go elsewhere.
        assert!(add_macro(&mut c, "Drives", macro_ref("X.sschwm", &[])).is_err());
        let mut l = macro_ref("Cabinet.sschlm", &[]);
        l.kind = MacroKind::Layout3d;
        assert!(add_macro(&mut c, "Motor", l).is_err());
    }

    #[test]
    fn a_value_set_placeholder_offers_its_values() {
        let mut p = MacroPlaceholder {
            name: "#Motor".into(),
            variables: vec!["Power".into()],
            sets: BTreeMap::new(),
        };
        for (set, v) in [("Small", "1.5"), ("Large", "7.5"), ("Again", "1.5")] {
            p.sets
                .insert(set.into(), [("Power".to_string(), v.to_string())].into());
        }
        assert!(p.is_value_set());
        assert_eq!(p.values_of("Power"), ["1.5", "7.5"]);
    }
}
