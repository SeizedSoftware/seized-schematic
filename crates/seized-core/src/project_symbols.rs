//! A project's symbol libraries (T3.2; spec MD-013; ADR-0018): each loaded library is a
//! `symbol_library` object under the project with its preceding sign, default variant and
//! synchronisation flag, holding a copy of every symbol as a `symbol` object. Components
//! reference the copies, so a project opens, prints and exports without its libraries.

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::symbol::{Symbol, SymbolLibrary, VariantName};
use crate::value::Value;
use std::rc::Rc;

pub const LIBRARY_CLASS: &str = "symbol_library";
pub const SYMBOL_CLASS: &str = "symbol";
/// The library's name, without path (catalog key).
pub const NAME_KEY: &str = "symbol_library";
pub const PREFIX_KEY: &str = "symbol_library_prefix";
pub const DEFAULT_VARIANT_KEY: &str = "symbol_library_default_variant";
pub const SYNCHRONIZE_KEY: &str = "symbol_library_synchronize";
/// A single-line library (FLU-001, ADR-0107), from its [`crate::symbol::LibraryInfo`].
pub const SINGLE_LINE_KEY: &str = "symbol_library_single_line";
/// A symbol copy's number and name (catalog keys), for lists and finding.
/// What the library is for, as its author describes it.
pub const DESCRIPTION_KEY: &str = "symbol_library_description";
pub const NUMBER_KEY: &str = "number";
pub const SYMBOL_NAME_KEY: &str = "name";
/// The project setting switching synchronisation on opening on (MD-013): libraries with
/// their Synchronize flag are then updated from their files (DEV-021).
/// The copy itself: the symbol file's text.
pub const DATA_KEY: &str = "symbol_data";

/// One library of the project and its options (a row of the MD-013 table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectLibrary {
    pub id: ObjectId,
    pub name: String,
    /// Preceding sign distinguishing the library's symbols in lists (`I:SL`).
    pub prefix: String,
    /// The library's symbols' default variant, unless a symbol names its own.
    pub default_variant: Option<VariantName>,
    /// What it is for, as its author describes it.
    pub description: String,
    /// Synchronised with the library on opening, when synchronisation is switched on.
    pub synchronize: bool,
}

impl ProjectLibrary {
    fn of(o: &Object) -> ProjectLibrary {
        ProjectLibrary {
            id: o.id,
            name: o.text(NAME_KEY).to_string(),
            prefix: o.text(PREFIX_KEY).to_string(),
            default_variant: VariantName::parse(o.text(DEFAULT_VARIANT_KEY)),
            description: match o.get(DESCRIPTION_KEY) {
                Some(Value::MlText(m)) => m.0.values().next().cloned().unwrap_or_default(),
                _ => String::new(),
            },
            synchronize: matches!(o.get(SYNCHRONIZE_KEY), Some(Value::Bool(true))),
        }
    }

    /// The changes that store this row's options on its object.
    pub fn option_changes(&self) -> Vec<Change> {
        let variant = self
            .default_variant
            .map(|v| v.label().to_string())
            .unwrap_or_default();
        vec![
            Change::set(self.id, PREFIX_KEY, Value::Text(self.prefix.clone())),
            Change::set(self.id, DEFAULT_VARIANT_KEY, Value::Text(variant)),
            Change::set(self.id, SYNCHRONIZE_KEY, Value::Bool(self.synchronize)),
        ]
    }
}

/// The project's libraries, by name.
pub fn libraries(doc: &Document) -> Vec<ProjectLibrary> {
    let mut v: Vec<ProjectLibrary> = doc
        .of_class(LIBRARY_CLASS)
        .map(ProjectLibrary::of)
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

/// The symbol copies of library object `lib`, by number.
pub fn symbols(doc: &Document, lib: ObjectId) -> Result<Vec<Symbol>, String> {
    let mut v = doc
        .children(lib)
        .filter(|o| o.class == SYMBOL_CLASS)
        .map(|o| Symbol::from_toml(o.text(DATA_KEY)).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    v.sort_by_key(|s| s.number);
    Ok(v)
}

thread_local! {
    /// Parsed symbol copies by the hash of their text: components are drawn every frame.
    static PARSED: std::cell::RefCell<std::collections::HashMap<u64, Rc<Symbol>>> =
        Default::default();
}

/// Symbol copy `o` parsed, once per text.
pub fn parsed(o: &Object) -> Option<Rc<Symbol>> {
    use std::hash::{Hash, Hasher};
    let text = o.text(DATA_KEY);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    let key = h.finish();
    PARSED.with(|p| {
        if let Some(s) = p.borrow().get(&key) {
            return Some(s.clone());
        }
        let s = Rc::new(Symbol::from_toml(text).ok()?);
        p.borrow_mut().insert(key, s.clone());
        Some(s)
    })
}

/// The first symbol of the project's libraries, by library and number, showing exactly
/// `definition`, with its library's name; topology symbols and those locked against new
/// placement left out.
pub fn showing(doc: &Document, definition: &str) -> Option<(String, Rc<Symbol>)> {
    libraries(doc).into_iter().find_map(|lib| {
        doc.children(lib.id)
            .filter(|o| o.class == SYMBOL_CLASS)
            .filter_map(parsed)
            .filter(|s| !s.prevent_placement && s.topology.is_none())
            .filter(|s| s.function.as_deref() == Some(definition))
            .min_by_key(|s| s.number)
            .map(|s| (lib.name, s))
    })
}

/// [`showing`]; without one, the first symbol showing the general definition of its group
/// (a coil's for a power contactor's coil).
pub fn for_definition(doc: &Document, definition: &str) -> Option<(String, Rc<Symbol>)> {
    showing(doc, definition).or_else(|| {
        let (group, _) = definition.rsplit_once('/')?;
        crate::function_definitions::library()
            .definitions
            .iter()
            .filter(|d| d.general && !d.deprecated)
            .filter(|d| d.key.rsplit_once('/').is_some_and(|(g, _)| g == group))
            .find_map(|d| showing(doc, &d.key))
    })
}

/// The topology symbols of library object `lib` (CAB-043, ADR-0265).
pub fn topology_symbols(doc: &Document, lib: ObjectId) -> Vec<Rc<Symbol>> {
    doc.children(lib)
        .filter(|o| o.class == SYMBOL_CLASS)
        .filter_map(parsed)
        .filter(|s| s.topology.is_some())
        .collect()
}

/// The project's connection definition point symbols (CAB-019: chosen for cables and
/// shields) as `library:number` and their names, by library and number.
pub fn connection_symbols(
    doc: &Document,
    kind: crate::connection_symbol::Kind,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for lib in libraries(doc) {
        for s in symbols(doc, lib.id).unwrap_or_default() {
            if s.connection.as_ref().is_some_and(|c| c.kind == kind) {
                out.push((format!("{}:{}", lib.name, s.number), s.name.clone()));
            }
        }
    }
    out
}

/// Whether the project's library `library` is a single-line one (ADR-0107).
pub fn is_single_line(doc: &Document, library: &str) -> bool {
    doc.of_class(LIBRARY_CLASS)
        .find(|o| o.text(NAME_KEY) == library)
        .is_some_and(|o| matches!(o.get(SINGLE_LINE_KEY), Some(Value::Bool(true))))
}

/// The counterpart of symbol `number` of `library` in the other representation (FLU-002,
/// ADR-0107): the symbol of the same number and function definition in a project library
/// of the other kind (single-line for a multi-line one, and the other way round); the
/// first such library by name.
pub fn counterpart(doc: &Document, library: &str, number: u32) -> Option<(String, u32)> {
    let own = find(doc, library, number)?;
    own.function.as_ref()?;
    let single = is_single_line(doc, library);
    libraries(doc)
        .into_iter()
        .filter(|l| l.name != library && is_single_line(doc, &l.name) != single)
        .filter(|l| find(doc, &l.name, number).is_some_and(|s| s.function == own.function))
        // Of the same standard, where there is one: the delivered names begin with it.
        .min_by_key(|l| l.name.split('_').next() != library.split('_').next())
        .map(|l| (l.name, number))
}

/// The copy of symbol `number` of library `library`.
pub fn find(doc: &Document, library: &str, number: u32) -> Option<Symbol> {
    let lib = doc
        .of_class(LIBRARY_CLASS)
        .find(|o| o.text(NAME_KEY) == library)?;
    doc.children(lib.id)
        .filter(|o| o.class == SYMBOL_CLASS)
        .find(|o| matches!(o.get(NUMBER_KEY), Some(Value::Int(n)) if *n == i64::from(number)))
        .and_then(|o| Symbol::from_toml(o.text(DATA_KEY)).ok())
}

fn copy(lib: ObjectId, s: &Symbol) -> Object {
    let mut o = Object::new(SYMBOL_CLASS);
    o.parent = Some(lib);
    o.props
        .insert_raw(NUMBER_KEY, 0, Value::Int(i64::from(s.number)));
    o.props
        .insert_raw(SYMBOL_NAME_KEY, 0, Value::Text(s.name.clone()));
    o.props.insert_raw(DATA_KEY, 0, Value::Text(s.to_toml()));
    o
}

/// The description of `lib` as the project's copy holds it.
fn description_value(lib: &SymbolLibrary) -> Value {
    let text = lib.info.description.clone();
    Value::MlText(crate::value::MlText::single(
        crate::value::Lang::new("en"),
        text,
    ))
}

/// Load `lib` into the project under `root` with the suggested preceding sign (its first
/// letter); a library of that name must not be loaded already. Returns the new library
/// object's id with the changes.
pub fn add(
    doc: &Document,
    root: ObjectId,
    lib: &SymbolLibrary,
) -> Result<(ObjectId, Vec<Change>), String> {
    if libraries(doc).iter().any(|l| l.name == lib.name) {
        return Err(format!("The symbol library {} is loaded already", lib.name));
    }
    let mut o = Object::new(LIBRARY_CLASS);
    o.parent = Some(root);
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(lib.name.clone()));
    o.props.insert_raw(
        PREFIX_KEY,
        0,
        Value::Text(SymbolLibrary::suggested_prefix(&lib.name)),
    );
    o.props.insert_raw(SYNCHRONIZE_KEY, 0, Value::Bool(true));
    if !lib.info.description.is_empty() {
        o.props
            .insert_raw(DESCRIPTION_KEY, 0, description_value(lib));
    }
    if lib.info.single_line {
        o.props.insert_raw(SINGLE_LINE_KEY, 0, Value::Bool(true));
    }
    let id = o.id;
    let mut changes = vec![Change::Insert(o)];
    changes.extend(lib.symbols.values().map(|s| Change::Insert(copy(id, s))));
    Ok((id, changes))
}

/// The change adding a copy of `symbol` to the project's library `library` (a symbol made in
/// the symbol editor, ADR-0027).
pub fn add_symbol(doc: &Document, library: &str, symbol: &Symbol) -> Result<Change, String> {
    let lib = doc
        .of_class(LIBRARY_CLASS)
        .find(|o| o.text(NAME_KEY) == library)
        .ok_or_else(|| format!("The symbol library {library} is not loaded"))?;
    Ok(Change::Insert(copy(lib.id, symbol)))
}

/// The changes giving the project's copy of `symbol` (in library `library`) its data, as the
/// symbol editor's properties dialog edits it (MD-018).
pub fn update_symbol(
    doc: &Document,
    library: &str,
    symbol: &Symbol,
) -> Result<Vec<Change>, String> {
    symbol.validate().map_err(|e| e.to_string())?;
    let lib = doc
        .of_class(LIBRARY_CLASS)
        .find(|o| o.text(NAME_KEY) == library)
        .ok_or_else(|| format!("The symbol library {library} is not loaded"))?;
    let copy = doc
        .children(lib.id)
        .filter(|o| o.class == SYMBOL_CLASS)
        .find(
            |o| matches!(o.get(NUMBER_KEY), Some(Value::Int(n)) if *n == i64::from(symbol.number)),
        )
        .ok_or_else(|| format!("Symbol {} of {library} is not loaded", symbol.number))?;
    Ok(vec![
        Change::set(copy.id, SYMBOL_NAME_KEY, Value::Text(symbol.name.clone())),
        Change::set(copy.id, DATA_KEY, Value::Text(symbol.to_toml())),
    ])
}

/// Replace the copies of library object `id` by `lib`'s symbols, keeping its options; the
/// row then names `lib`.
pub fn replace(doc: &Document, id: ObjectId, lib: &SymbolLibrary) -> Vec<Change> {
    let mut changes: Vec<Change> = doc
        .children(id)
        .filter(|o| o.class == SYMBOL_CLASS)
        .map(|o| Change::Remove(o.id))
        .collect();
    changes.push(Change::set(id, NAME_KEY, Value::Text(lib.name.clone())));
    changes.push(Change::set(id, DESCRIPTION_KEY, description_value(lib)));
    changes.extend(lib.symbols.values().map(|s| Change::Insert(copy(id, s))));
    changes
}

/// The symbols and variants of library `name` that components and the graphic assignments
/// of the project's forms use, with how many components and forms use the library (MD-013,
/// DEV-020; MD-041: libraries of graphic assignments count as referenced).
pub fn usage(
    doc: &Document,
    name: &str,
) -> (std::collections::BTreeSet<(u32, VariantName)>, usize) {
    let mut used = std::collections::BTreeSet::new();
    let mut count = 0;
    for o in doc.of_class(crate::function::CLASS) {
        if let Some(r) = crate::component::SymbolRef::of(o)
            && r.library == name
        {
            used.insert((r.number, r.variant));
            count += 1;
        }
    }
    for o in doc.of_class(crate::form::CLASS) {
        let Ok(f) = crate::form::Form::from_toml(o.text(crate::form::DEFINITION_KEY)) else {
            continue;
        };
        let refs: Vec<&crate::form::GraphicRef> = f
            .index_graphics
            .iter()
            .map(|g| &g.graphic)
            .chain(f.property_graphics.iter().map(|g| &g.graphic))
            .chain(f.definition_graphics.iter().map(|g| &g.graphic))
            .filter(|g| g.library == name)
            .collect();
        if !refs.is_empty() {
            count += 1;
            used.extend(refs.iter().map(|g| (g.symbol, g.variant)));
        }
    }
    (used, count)
}

/// The changes exchanging library object `id` for `lib` (DEV-020): its copies replaced and
/// whatever named the old library (components, project arrangements) naming the new one.
/// Refused, with a message per gap, unless every symbol and variant in use exists in `lib`
/// at the same number.
pub fn exchange(
    doc: &Document,
    id: ObjectId,
    lib: &SymbolLibrary,
) -> Result<Vec<Change>, Vec<String>> {
    let old = doc
        .get(id)
        .map(|o| o.text(NAME_KEY).to_string())
        .ok_or_else(|| vec!["The symbol library is gone".to_string()])?;
    let (used, _) = usage(doc, &old);
    let gaps: Vec<String> = used
        .iter()
        .filter(|(n, v)| {
            !lib.symbols
                .get(n)
                .is_some_and(|s| s.variants.contains_key(v))
        })
        .map(|(n, v)| {
            format!(
                "Symbol {n}, variant {}, is used but {} lacks it",
                v.label(),
                lib.name
            )
        })
        .collect();
    if !gaps.is_empty() {
        return Err(gaps);
    }
    let mut changes = replace(doc, id, lib);
    if old != lib.name {
        changes.extend(
            doc.iter()
                .filter(|o| {
                    (o.class == crate::function::CLASS
                        || o.class == crate::project_arrangements::CLASS)
                        && o.text(crate::component::LIBRARY_KEY) == old
                })
                .map(|o| {
                    Change::set(
                        o.id,
                        crate::component::LIBRARY_KEY,
                        Value::Text(lib.name.clone()),
                    )
                }),
        );
    }
    Ok(changes)
}

/// What updating a project's library from its changed file does (DEV-021).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Update {
    pub changes: Vec<Change>,
    /// Symbols whose graphics changed, and symbols added.
    pub updated: usize,
    pub added: usize,
    /// What was left alone, and why.
    pub messages: Vec<String>,
}

/// Updating library object `id` from `lib`, its changed library file (DEV-021): every copy's
/// graphics (variants and placements) replaced by the library's, its function, logic, name
/// and descriptions kept; symbols new in the library added. A symbol whose number of
/// connection points changed is left alone and reported, so placed components keep their
/// connections; so is one the library no longer has.
pub fn update_graphics(doc: &Document, id: ObjectId, lib: &SymbolLibrary) -> Update {
    let mut out = Update::default();
    let mut seen = std::collections::BTreeSet::new();
    for o in doc.children(id).filter(|o| o.class == SYMBOL_CLASS) {
        let Ok(copy) = Symbol::from_toml(o.text(DATA_KEY)) else {
            continue;
        };
        seen.insert(copy.number);
        let Some(new) = lib.symbols.get(&copy.number) else {
            out.messages.push(format!(
                "Symbol {} is not in {} any more: kept",
                copy.number, lib.name
            ));
            continue;
        };
        if new.point_count() != copy.point_count() {
            out.messages.push(format!(
                "Symbol {} has {} connection point(s) in {}, {} in the project: kept",
                copy.number,
                new.point_count(),
                lib.name,
                copy.point_count()
            ));
            continue;
        }
        let merged = Symbol {
            variants: new.variants.clone(),
            arrangements: new.arrangements.clone(),
            default_arrangements: new.default_arrangements.clone(),
            ..copy.clone()
        };
        if merged == copy {
            continue;
        }
        if let Err(e) = merged.validate() {
            out.messages
                .push(format!("Symbol {}: {e}: kept", copy.number));
            continue;
        }
        out.changes
            .push(Change::set(o.id, DATA_KEY, Value::Text(merged.to_toml())));
        out.updated += 1;
    }
    for s in lib.symbols.values().filter(|s| !seen.contains(&s.number)) {
        out.changes.push(Change::Insert(copy(id, s)));
        out.added += 1;
    }
    out
}

/// Remove library object `id` with its copies.
pub fn remove(doc: &Document, id: ObjectId) -> Vec<Change> {
    let mut changes: Vec<Change> = doc.children(id).map(|o| Change::Remove(o.id)).collect();
    changes.push(Change::Remove(id));
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::symbol_starter;

    /// A project with the starter library and a coil (symbol 1, variant B) placed on a
    /// page: the document, the library object and the component.
    fn project_with_coil() -> (Document, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let lib = symbol_starter::library();
        let (lib_id, changes) = add(&doc, root_id, &lib).unwrap();
        apply_raw(&mut doc, changes);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        doc.insert(page);
        let (coil, changes) = crate::component::place(
            &doc,
            page_id,
            symbol_starter::NAME,
            &lib.symbols[&1],
            VariantName::B,
            seized_geom::Point::new(40.0, 40.0),
            &Default::default(),
        )
        .unwrap();
        apply_raw(&mut doc, changes);
        (doc, lib_id, coil)
    }

    #[test]
    fn the_definition_point_symbols_of_the_project() {
        // CAB-019: the symbols a cable's definition points may take: the connection
        // definition point of the special library, not its other connection symbols.
        use crate::connection_symbol::Kind;
        let (mut doc, _, _) = project_with_coil();
        assert!(connection_symbols(&doc, Kind::DefinitionPoint).is_empty());
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let (_, changes) = add(&doc, root, &crate::connection_symbol::library()).unwrap();
        apply_raw(&mut doc, changes);
        let found: Vec<String> = connection_symbols(&doc, Kind::DefinitionPoint)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(
            found,
            [format!(
                "{}:{}",
                crate::connection_symbol::LIBRARY,
                crate::connection_symbol::DEFINITION_POINT
            )]
        );
    }

    #[test]
    fn a_library_is_exchanged_only_for_one_with_the_symbols_in_use() {
        // DEV-020 acceptance: a library missing a used symbol number is refused with a
        // message; a compatible one replaces the copies and the components follow its name.
        let (mut doc, lib_id, coil) = project_with_coil();
        let (used, count) = usage(&doc, symbol_starter::NAME);
        assert_eq!(
            (used.into_iter().collect::<Vec<_>>(), count),
            (vec![(1, VariantName::B)], 1)
        );
        let mut missing = symbol_starter::library();
        missing.name = "Missing".into();
        missing.symbols.remove(&1);
        let refused = exchange(&doc, lib_id, &missing).unwrap_err();
        assert_eq!(
            refused,
            ["Symbol 1, variant B, is used but Missing lacks it"]
        );
        let mut only_a = SymbolLibrary::new("OnlyA", "");
        let mut coil_a = symbol_starter::library().symbols[&1].clone();
        coil_a.variants.retain(|v, _| *v == VariantName::A);
        only_a.insert(coil_a).unwrap();
        assert!(
            exchange(&doc, lib_id, &only_a).is_err(),
            "variant B is used"
        );
        let mut other = symbol_starter::library();
        other.name = "Other".into();
        let changes = exchange(&doc, lib_id, &other).unwrap();
        apply_raw(&mut doc, changes);
        assert_eq!(libraries(&doc)[0].name, "Other");
        assert_eq!(
            doc.get(coil).unwrap().text(crate::component::LIBRARY_KEY),
            "Other",
            "the component follows"
        );
        assert!(crate::component::symbol(&doc, "Other", 1).is_some());
    }

    #[test]
    fn a_changed_library_updates_graphics_and_keeps_functions() {
        // DEV-021 acceptance: graphics come from the changed library, the function stays;
        // a symbol whose connection points changed is kept and reported; new ones arrive.
        let (mut doc, lib_id, coil) = project_with_coil();
        let before = doc.get(coil).unwrap().clone();
        let mut changed = symbol_starter::library();
        let one = changed.symbols.get_mut(&1).unwrap();
        one.variants
            .get_mut(&VariantName::B)
            .unwrap()
            .shapes
            .push(seized_geom::Shape::Circle {
                center: seized_geom::Point::new(0.0, 0.0),
                radius: 1.0,
            });
        one.function = None;
        one.description = "Changed".into();
        let two = changed.symbols.get_mut(&2).unwrap();
        for v in two.variants.values_mut() {
            v.points.pop();
        }
        two.point_descriptions.pop();
        let mut extra = changed.symbols[&4].clone();
        extra.number = 999;
        changed.insert(extra).unwrap();
        let u = update_graphics(&doc, lib_id, &changed);
        assert_eq!((u.updated, u.added), (1, 1));
        assert_eq!(u.messages.len(), 1, "{:?}", u.messages);
        assert!(u.messages[0].starts_with("Symbol 2 has 1 connection point(s)"));
        apply_raw(&mut doc, u.changes);
        let copy = find(&doc, symbol_starter::NAME, 1).unwrap();
        assert_eq!(
            copy.variants[&VariantName::B].shapes.len(),
            one_shapes(&changed)
        );
        assert!(copy.function.is_some(), "the function stays");
        assert_ne!(copy.description, "Changed", "only graphics");
        assert!(find(&doc, symbol_starter::NAME, 999).is_some());
        assert_eq!(
            doc.get(coil).unwrap(),
            &before,
            "the component itself is untouched"
        );
        // Nothing left to update.
        let again = update_graphics(&doc, lib_id, &changed);
        assert_eq!((again.updated, again.added), (0, 0));
    }

    fn one_shapes(lib: &SymbolLibrary) -> usize {
        lib.symbols[&1].variants[&VariantName::B].shapes.len()
    }

    #[test]
    fn a_loaded_library_keeps_copies_of_its_symbols() {
        let mut doc = Document::new();
        let root = Object::new("project");
        let root_id = root.id;
        doc.insert(root);
        let lib = symbol_starter::library();
        let (_, changes) = add(&doc, root_id, &lib).unwrap();
        apply_raw(&mut doc, changes);
        let libs = libraries(&doc);
        assert_eq!(libs.len(), 1);
        assert_eq!(libs[0].name, "IEC_Symbol");
        assert_eq!(libs[0].prefix, "I");
        assert_eq!(symbols(&doc, libs[0].id).unwrap().len(), lib.symbols.len());
        assert_eq!(find(&doc, "IEC_Symbol", 4).unwrap(), lib.symbols[&4]);
        assert!(add(&doc, root_id, &lib).is_err(), "loaded twice");

        // Options stay with the row.
        let mut row = libs[0].clone();
        row.prefix = "E".into();
        row.default_variant = Some(VariantName::B);
        row.synchronize = false;
        apply_raw(&mut doc, row.option_changes());
        assert_eq!(libraries(&doc)[0], row);

        // Replacing swaps the copies, removing drops the row and its copies.
        let mut other = SymbolLibrary::new("Other", "");
        other.insert(lib.symbols[&1].clone()).unwrap();
        let changes = replace(&doc, row.id, &other);
        apply_raw(&mut doc, changes);
        let libs = libraries(&doc);
        assert_eq!(
            (libs[0].name.as_str(), libs[0].prefix.as_str()),
            ("Other", "E")
        );
        assert_eq!(symbols(&doc, row.id).unwrap().len(), 1);
        let changes = remove(&doc, row.id);
        apply_raw(&mut doc, changes);
        assert!(libraries(&doc).is_empty());
        assert_eq!(doc.len(), 1, "only the project is left");
    }
}
