//! Change of standard (T7.38, ADR-0115; spec TRN-031…034): the conversion of a copy of a
//! project — project properties from the basic project, schematic pages turned, plot
//! frames and forms replaced. The store applies it to a copy, so the source is never
//! touched.

use std::collections::BTreeMap;

use seized_geom::{Point, Shape, Transform};

use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageType};
use crate::props::class;
use crate::value::Value;

/// How schematic pages turn (TRN-033).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    None,
    /// 90° counter-clockwise (towards NFPA).
    Ccw90,
    /// 270° counter-clockwise, 90° clockwise (towards IEC).
    Ccw270,
}

impl Rotation {
    pub const ALL: [Rotation; 3] = [Rotation::None, Rotation::Ccw90, Rotation::Ccw270];

    pub fn label(self) -> &'static str {
        match self {
            Rotation::None => "0 degrees",
            Rotation::Ccw90 => "90 degrees counter-clockwise",
            Rotation::Ccw270 => "270 degrees counter-clockwise",
        }
    }

    fn degrees(self) -> f64 {
        match self {
            Rotation::None => 0.0,
            Rotation::Ccw90 => 90.0,
            Rotation::Ccw270 => 270.0,
        }
    }

    /// Quarter turns counter-clockwise.
    fn quarters(self) -> usize {
        match self {
            Rotation::None => 0,
            Rotation::Ccw90 => 1,
            Rotation::Ccw270 => 3,
        }
    }
}

/// What kind of master data a replacement row names (TRN-034).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum MasterKind {
    PlotFrame,
    Form,
}

impl MasterKind {
    pub fn label(self) -> &'static str {
        match self {
            MasterKind::PlotFrame => "Plot frame",
            MasterKind::Form => "Form",
        }
    }
}

/// The wizard's data (TRN-031…038).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// "Apply project properties from the source project" (TRN-032).
    pub source_properties: bool,
    pub rotation: Rotation,
    /// Replacements: kind, old name, new name; an empty new name keeps the item.
    pub replacements: Vec<(MasterKind, String, String)>,
    /// Symbol assignment schemes (TRN-035, TRN-036).
    pub schemes: Vec<Scheme>,
    /// The libraries the schemes convert to, loaded into the target when it lacks them.
    pub libraries: Vec<crate::symbol::SymbolLibrary>,
    /// The target's page structure scheme (TRN-037), written to the project setting.
    pub page_scheme: Option<String>,
}

/// The project setting the page structure scheme lives in (TRN-037).
pub const PAGE_SCHEME_SETTING: &str = "project.structure.page_blocks";

/// Legacy symbols cannot be converted automatically (TRN-035).
pub const LEGACY_FROM: u32 = 3000;

/// A row of a symbol assignment scheme (TRN-036).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Row {
    pub source: u32,
    pub source_variant: String,
    #[serde(default)]
    pub target: Option<u32>,
    #[serde(default)]
    pub target_variant: String,
}

/// A symbol assignment scheme between two libraries (TRN-036); with `individual` off the
/// whole library is substituted, numbers and variants kept.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Scheme {
    pub name: String,
    pub source_library: String,
    pub target_library: String,
    #[serde(default)]
    pub individual: bool,
    #[serde(default)]
    pub rows: Vec<Row>,
}

/// Why an assignment row cannot convert (TRN-035), or that it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    NoTarget,
    MissingSymbol,
    DifferentFunction,
    FewerPoints,
    Legacy,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::NoTarget => "No target symbol",
            Status::MissingSymbol => "Symbol not in the library",
            Status::DifferentFunction => "Different function definitions",
            Status::FewerPoints => "Target has fewer connection points",
            Status::Legacy => "Legacy symbol: replace it by hand",
        }
    }
}

fn point_count(s: &crate::symbol::Symbol) -> usize {
    s.variants
        .values()
        .map(|v| v.points.len())
        .max()
        .unwrap_or(0)
}

/// The status of row `r` between `source` and `target` libraries (TRN-035).
pub fn check(
    r: &Row,
    source: &crate::symbol::SymbolLibrary,
    target: &crate::symbol::SymbolLibrary,
) -> Status {
    if r.source > LEGACY_FROM {
        return Status::Legacy;
    }
    let Some(t) = r.target else {
        return Status::NoTarget;
    };
    let (Some(a), Some(b)) = (source.symbols.get(&r.source), target.symbols.get(&t)) else {
        return Status::MissingSymbol;
    };
    if a.function != b.function {
        return Status::DifferentFunction;
    }
    if point_count(b) < point_count(a) {
        return Status::FewerPoints;
    }
    Status::Ok
}

/// Enter source symbols automatically (TRN-036): a row per symbol and variant of `source`
/// not yet in `rows`.
pub fn auto_fill(rows: &mut Vec<Row>, source: &crate::symbol::SymbolLibrary) {
    for s in source.symbols.values() {
        for v in s.variants.keys() {
            let variant = v.label().to_string();
            if !rows
                .iter()
                .any(|r| r.source == s.number && r.source_variant == variant)
            {
                rows.push(Row {
                    source: s.number,
                    source_variant: variant.clone(),
                    target: None,
                    target_variant: variant,
                });
            }
        }
    }
}

/// Suggest matching target symbols (TRN-036): each row without a target takes the lowest
/// numbered symbol of `target` with its function definition and enough points.
pub fn suggest(
    rows: &mut [Row],
    source: &crate::symbol::SymbolLibrary,
    target: &crate::symbol::SymbolLibrary,
) {
    for r in rows.iter_mut().filter(|r| r.target.is_none()) {
        let Some(a) = source.symbols.get(&r.source) else {
            continue;
        };
        r.target = target
            .symbols
            .values()
            .find(|b| b.function == a.function && point_count(b) >= point_count(a))
            .map(|b| b.number);
        if r.target_variant.is_empty() {
            r.target_variant.clone_from(&r.source_variant);
        }
    }
}

/// The library, number and variant a component of `library` number `number` variant
/// `variant` takes under `schemes`, if one converts it.
fn converted(
    schemes: &[Scheme],
    libraries: &[crate::symbol::SymbolLibrary],
    library: &str,
    number: u32,
    variant: &str,
) -> Option<(String, u32, String)> {
    let scheme = schemes.iter().find(|s| s.source_library == library)?;
    if !scheme.individual {
        return Some((scheme.target_library.clone(), number, variant.to_string()));
    }
    let row = scheme
        .rows
        .iter()
        .find(|r| r.source == number && r.source_variant == variant)?;
    // Only an OK row converts (TRN-035); without the libraries at hand, trust the row.
    let src = libraries.iter().find(|l| l.name == scheme.source_library);
    let tgt = libraries.iter().find(|l| l.name == scheme.target_library);
    if let (Some(a), Some(b)) = (src, tgt)
        && check(row, a, b) != Status::Ok
    {
        return None;
    }
    Some((
        scheme.target_library.clone(),
        row.target?,
        row.target_variant.clone(),
    ))
}

/// Whether pages of `t` turn (TRN-033): schematic pages only.
pub fn turns(t: PageType) -> bool {
    matches!(
        t,
        PageType::SchematicMultiLine | PageType::SchematicSingleLine | PageType::Overview
    )
}

/// The master data the project uses (TRN-034): plot frames of pages and the project
/// setting `frame_setting`, forms of report blocks; sorted, each once.
pub fn master_data(doc: &Document, frame_setting: &str) -> Vec<(MasterKind, String)> {
    let mut out: Vec<(MasterKind, String)> = Vec::new();
    let mut add = |k: MasterKind, name: &str| {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|(x, n)| *x == k && n == name) {
            out.push((k, name.to_string()));
        }
    };
    add(MasterKind::PlotFrame, frame_setting);
    for p in doc.of_class(class::PAGE) {
        add(MasterKind::PlotFrame, p.text(crate::plot_frame::FRAME_KEY));
    }
    for b in doc.of_class(crate::report::BLOCK_CLASS) {
        add(MasterKind::Form, b.text(crate::report::FORM_KEY));
    }
    out.sort();
    out
}

fn renames(o: &Options, kind: MasterKind) -> BTreeMap<&str, &str> {
    o.replacements
        .iter()
        .filter(|(k, _, new)| *k == kind && !new.trim().is_empty())
        .map(|(_, old, new)| (old.as_str(), new.trim()))
        .collect()
}

/// The settings rows (path, value) with replaced plot frames and forms renamed (TRN-034):
/// rows naming a plot frame or a form whose value is a replaced name.
pub fn rename_settings(rows: &mut [(String, String)], o: &Options) {
    let frames = renames(o, MasterKind::PlotFrame);
    let forms = renames(o, MasterKind::Form);
    for (path, value) in rows.iter_mut() {
        let map = if path.contains("plot_frame") {
            &frames
        } else if path.contains("form") {
            &forms
        } else {
            continue;
        };
        if let Some(new) = map.get(value.as_str()) {
            *value = (*new).to_string();
        }
    }
}

/// The size of `page`'s sheet (mm): its plot frame's at its scale.
fn sheet(doc: &Document, page: &Object) -> (f64, f64) {
    let frame = crate::plot_frame::of(doc, page);
    crate::coords::sheet_mm(frame.size_mm, PageRef(page).scale())
}

/// The transform turning `page`'s content (TRN-033): about the sheet's centre, then onto
/// the centre of the turned sheet.
fn page_transform(size: (f64, f64), r: Rotation) -> Transform {
    let c = Point::new(size.0 / 2.0, size.1 / 2.0);
    let turned = if r.quarters() % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    };
    let c2 = Point::new(turned.0 / 2.0, turned.1 / 2.0);
    Transform::rotate(r.degrees(), c).then(Transform::translate(Point::new(c2.x - c.x, c2.y - c.y)))
}

/// Converts `doc`, a copy of the source project, in place (TRN-031…034). `basic` is the
/// basic project's document, whose project properties replace the source's unless they are
/// kept.
pub fn convert(doc: &mut Document, basic: Option<&Document>, o: &Options) {
    // TRN-032: project properties from the basic project; user-defined ones and the name
    // stay the source's.
    if !o.source_properties
        && let Some(b) = basic.and_then(|b| b.of_class(class::PROJECT).next())
    {
        let user: Vec<String> = doc
            .of_class(crate::user_properties::CLASS)
            .map(|u| u.text(crate::user_properties::NAME_KEY).to_string())
            .collect();
        let root = doc.of_class(class::PROJECT).next().map(|p| p.id);
        if let Some(root) = root {
            let p = doc.get_mut(root).expect("just found");
            let kept: Vec<(String, u16, Value)> = p
                .props
                .iter()
                .filter(|(k, _, _)| *k == "project_name" || user.iter().any(|u| u == k))
                .map(|(k, s, v)| (k.to_string(), s, v.clone()))
                .collect();
            p.props = b.props.clone();
            for (k, s, v) in kept {
                p.props.insert_raw(&k, s, v);
            }
        }
    }
    // TRN-034: replaced plot frames and forms.
    let frames: BTreeMap<String, String> = renames(o, MasterKind::PlotFrame)
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let forms: BTreeMap<String, String> = renames(o, MasterKind::Form)
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let ids: Vec<ObjectId> = doc.iter().map(|o| o.id).collect();
    for id in &ids {
        let o_ = doc.get_mut(*id).expect("listed");
        for (key, map) in [
            (crate::plot_frame::FRAME_KEY, &frames),
            (crate::report::FORM_KEY, &forms),
        ] {
            if let Some(new) = map.get(o_.text(key)) {
                o_.props.insert_raw(key, 0, Value::Text(new.clone()));
            }
        }
    }
    // TRN-035, TRN-036: symbols by their schemes; their target variant is their rotation.
    let mut by_scheme: Vec<ObjectId> = Vec::new();
    if !o.schemes.is_empty() {
        let root = doc.of_class(class::PROJECT).next().map(|p| p.id);
        let loaded: Vec<String> = crate::project_symbols::libraries(doc)
            .into_iter()
            .map(|l| l.name)
            .collect();
        if let Some(root) = root {
            for lib in o.libraries.iter().filter(|l| {
                o.schemes.iter().any(|s| s.target_library == l.name) && !loaded.contains(&l.name)
            }) {
                if let Ok((_, changes)) = crate::project_symbols::add(doc, root, lib) {
                    for c in &changes {
                        crate::compress::apply_to(doc, c);
                    }
                }
            }
        }
        let components: Vec<ObjectId> =
            doc.of_class(crate::function::CLASS).map(|f| f.id).collect();
        for id in components {
            let f = doc.get(id).expect("listed");
            let Some(r) = crate::component::SymbolRef::of(f) else {
                continue;
            };
            let variant = r.variant.label().to_string();
            if let Some((library, number, variant)) =
                converted(&o.schemes, &o.libraries, &r.library, r.number, &variant)
            {
                let f = doc.get_mut(id).expect("listed");
                f.props
                    .insert_raw(crate::component::LIBRARY_KEY, 0, Value::Text(library));
                f.props.insert_raw(
                    crate::component::NUMBER_KEY,
                    0,
                    Value::Int(i64::from(number)),
                );
                f.props
                    .insert_raw(crate::component::VARIANT_KEY, 0, Value::Text(variant));
                by_scheme.push(id);
            }
        }
    }
    // TRN-033: schematic pages turn with their content.
    if o.rotation == Rotation::None {
        return;
    }
    let pages: Vec<(ObjectId, (f64, f64))> = doc
        .of_class(class::PAGE)
        .filter(|p| turns(PageRef(p).page_type()))
        .map(|p| (p.id, sheet(doc, p)))
        .collect();
    for (page, size) in pages {
        let t = page_transform(size, o.rotation);
        let content: Vec<ObjectId> = doc
            .children(page)
            .filter(|e| crate::graphics::is_element(e))
            .map(|e| e.id)
            .collect();
        for id in content {
            let schemed = by_scheme.contains(&id);
            let e = doc.get_mut(id).expect("listed");
            turn(e, &t, o.rotation, !schemed);
        }
    }
}

/// Element `e` turned by `t` (TRN-033): its geometry, a text's angle, a component's
/// variant one step per quarter turn.
fn turn(e: &mut Object, t: &Transform, r: Rotation, step_variant: bool) {
    if let Some(Value::Shape(s)) = e.get(crate::graphics::GEOMETRY_KEY).cloned() {
        let moved: Shape = s.transform(t);
        e.props
            .insert_raw(crate::graphics::GEOMETRY_KEY, 0, Value::Shape(moved));
    }
    if e.class == class::TEXT {
        let a = e
            .get(crate::text::ANGLE_KEY)
            .and_then(Value::as_dec)
            .unwrap_or(0.0);
        e.props.insert_raw(
            crate::text::ANGLE_KEY,
            0,
            Value::Dec((a + r.degrees()).rem_euclid(360.0)),
        );
    }
    if step_variant
        && let Some(v) = crate::symbol::VariantName::parse(e.text(crate::component::VARIANT_KEY))
    {
        let mut v = v;
        for _ in 0..r.quarters() {
            v = crate::component::turned(v);
        }
        e.props.insert_raw(
            crate::component::VARIANT_KEY,
            0,
            Value::Text(v.label().into()),
        );
    }
}

/// The user setting stored master data assignments live in (TRN-038), as JSON.
pub const STORED_MASTER_SETTING: &str = "user.standard_change.master_data";
/// The user setting stored symbol assignment schemes live in (TRN-038), as JSON.
pub const STORED_SCHEMES_SETTING: &str = "user.standard_change.schemes";

/// A stored master data assignment (TRN-038): the item replaced by `new_name` in every
/// later run, until deleted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredMaster {
    pub kind: MasterKind,
    pub name: String,
    pub new_name: String,
    /// The day it was last used, `YYYY-MM-DD`.
    pub date: String,
}

/// The stored master data assignments in `text`; unreadable text is none, since the
/// setting is only ever written by [`write_stored`].
pub fn stored_master(text: &str) -> Vec<StoredMaster> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The stored symbol schemes in `text`.
pub fn stored_schemes(text: &str) -> Vec<Scheme> {
    serde_json::from_str(text).unwrap_or_default()
}

/// The JSON text of stored rows.
pub fn write_stored<T: serde::Serialize>(rows: &[T]) -> String {
    serde_json::to_string(rows).expect("stored assignments serialise")
}

/// Remembers the run's master data replacements (TRN-038): a row with a new name replaces
/// the stored row of the same kind and name.
pub fn remember_master(
    stored: &mut Vec<StoredMaster>,
    rows: &[(MasterKind, String, String)],
    date: &str,
) {
    for (kind, name, new) in rows.iter().filter(|(_, _, n)| !n.trim().is_empty()) {
        stored.retain(|s| !(s.kind == *kind && s.name == *name));
        stored.push(StoredMaster {
            kind: *kind,
            name: name.clone(),
            new_name: new.trim().to_string(),
            date: date.to_string(),
        });
    }
    stored.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
}

/// Remembers the run's schemes (TRN-038): a scheme replaces the stored one of the same
/// name and library pair.
pub fn remember_schemes(stored: &mut Vec<Scheme>, used: &[Scheme]) {
    for s in used {
        stored.retain(|x| {
            !(x.name == s.name
                && x.source_library == s.source_library
                && x.target_library == s.target_library)
        });
        stored.push(s.clone());
    }
}

/// Fills the empty new names of `rows` from the stored assignments (TRN-038).
pub fn prefill(rows: &mut [(MasterKind, String, String)], stored: &[StoredMaster]) {
    for (kind, name, new) in rows.iter_mut().filter(|(_, _, n)| n.is_empty()) {
        if let Some(s) = stored.iter().find(|s| s.kind == *kind && s.name == *name) {
            new.clone_from(&s.new_name);
        }
    }
}

/// The schemes offered for converting `source_library` (TRN-036): the stored ones, and
/// the delivered IEC-to-NFPA scheme for the IEC starter library.
pub fn offered(stored: &[Scheme], source_library: &str) -> Vec<Scheme> {
    let mut v: Vec<Scheme> = stored
        .iter()
        .filter(|s| s.source_library == source_library)
        .cloned()
        .collect();
    let delivered = crate::symbol_starter::iec_to_nfpa();
    if delivered.source_library == source_library && !v.iter().any(|s| s.name == delivered.name) {
        v.push(delivered);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symbol::VariantName;
    use seized_geom::pt;

    fn page(doc: &mut Document, root: ObjectId, t: PageType, name: &str) -> ObjectId {
        let mut p = Object::new(class::PAGE);
        p.parent = Some(root);
        p.props
            .insert_raw("page_type", 0, Value::Text(t.key().into()));
        p.props.insert_raw("page_name", 0, Value::Text(name.into()));
        let id = p.id;
        doc.insert(p);
        id
    }

    fn line(doc: &mut Document, page: ObjectId) -> ObjectId {
        let mut l = Object::new(class::GRAPHICAL_ELEMENT);
        l.parent = Some(page);
        l.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Line {
                a: pt(10.0, 10.0),
                b: pt(110.0, 10.0),
            }),
        );
        let id = l.id;
        doc.insert(l);
        id
    }

    fn geometry(doc: &Document, id: ObjectId) -> Shape {
        match doc.get(id).unwrap().get(crate::graphics::GEOMETRY_KEY) {
            Some(Value::Shape(s)) => s.clone(),
            _ => panic!("no geometry"),
        }
    }

    #[test]
    fn a_90_degree_run_turns_schematic_pages_only() {
        // TRN-033 acceptance.
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let schematic = page(&mut doc, root_id, PageType::SchematicMultiLine, "1");
        let panel = page(&mut doc, root_id, PageType::PanelLayout, "2");
        let a = line(&mut doc, schematic);
        let b = line(&mut doc, panel);
        // A component in variant A.
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(schematic);
        f.props.insert_raw(
            crate::component::VARIANT_KEY,
            0,
            Value::Text(VariantName::A.label().into()),
        );
        f.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(Shape::Point { at: pt(50.0, 50.0) }),
        );
        let fid = f.id;
        doc.insert(f);
        let before_panel = geometry(&doc, b);
        convert(
            &mut doc,
            None,
            &Options {
                source_properties: true,
                rotation: Rotation::Ccw90,
                ..Default::default()
            },
        );
        // The horizontal line is vertical now.
        match geometry(&doc, a) {
            Shape::Line { a, b } => {
                assert!((a.x - b.x).abs() < 1e-9, "vertical: {a:?} {b:?}");
                assert!((b.y - a.y - 100.0).abs() < 1e-9, "turned counter-clockwise");
            }
            s => panic!("{s:?}"),
        }
        assert_eq!(geometry(&doc, b), before_panel, "panel layout untouched");
        assert_eq!(
            doc.get(fid).unwrap().text(crate::component::VARIANT_KEY),
            crate::component::turned(VariantName::A).label()
        );
    }

    #[test]
    fn a_replaced_plot_frame_is_used_on_every_page() {
        // TRN-034 acceptance; TRN-032: project properties from the basic project.
        let mut doc = Document::new();
        let mut root = Object::new(class::PROJECT);
        root.props
            .insert_raw("project_name", 0, Value::Text("Source".into()));
        root.props
            .insert_raw("creator", 0, Value::Text("Source creator".into()));
        let root_id = root.id;
        doc.insert(root);
        for n in ["1", "2", "3"] {
            let p = page(&mut doc, root_id, PageType::SchematicMultiLine, n);
            doc.get_mut(p).unwrap().props.insert_raw(
                crate::plot_frame::FRAME_KEY,
                0,
                Value::Text("IEC_A3".into()),
            );
        }
        assert_eq!(
            master_data(&doc, "IEC_A3"),
            [(MasterKind::PlotFrame, "IEC_A3".to_string())]
        );
        let mut basic = Document::new();
        let mut b = Object::new(class::PROJECT);
        b.props
            .insert_raw("creator", 0, Value::Text("Basic creator".into()));
        basic.insert(b);
        let o = Options {
            source_properties: false,
            rotation: Rotation::None,
            replacements: vec![(MasterKind::PlotFrame, "IEC_A3".into(), "NFPA_B".into())],
            ..Default::default()
        };
        convert(&mut doc, Some(&basic), &o);
        assert!(
            doc.of_class(class::PAGE)
                .all(|p| p.text(crate::plot_frame::FRAME_KEY) == "NFPA_B")
        );
        let project = doc.of_class(class::PROJECT).next().unwrap();
        assert_eq!(project.text("creator"), "Basic creator");
        assert_eq!(project.text("project_name"), "Source", "the name stays");
        let mut rows = vec![
            ("project.page.plot_frame".to_string(), "IEC_A3".to_string()),
            ("project.other".to_string(), "IEC_A3".to_string()),
        ];
        rename_settings(&mut rows, &o);
        assert_eq!(rows[0].1, "NFPA_B");
        assert_eq!(rows[1].1, "IEC_A3", "only plot frame settings");
    }

    #[test]
    fn symbols_with_different_function_definitions_are_flagged() {
        // TRN-035 acceptance.
        let iec = crate::symbol_starter::library();
        let nfpa = crate::symbol_starter::nfpa_library();
        let coil = iec.symbols[&1].function.clone();
        let other = iec
            .symbols
            .values()
            .find(|s| s.function != coil)
            .unwrap()
            .number;
        let row = |target: u32| Row {
            source: 1,
            source_variant: "A".into(),
            target: Some(target),
            target_variant: "A".into(),
        };
        assert_eq!(check(&row(1), &iec, &nfpa), Status::Ok);
        assert_eq!(check(&row(other), &iec, &nfpa), Status::DifferentFunction);
        let legacy = Row {
            source: LEGACY_FROM + 1,
            ..row(1)
        };
        assert_eq!(check(&legacy, &iec, &nfpa), Status::Legacy);
        // A component of a non-OK row is left as it is.
        let schemes = vec![Scheme {
            name: "x".into(),
            source_library: iec.name.clone(),
            target_library: nfpa.name.clone(),
            individual: true,
            rows: vec![row(other)],
        }];
        assert!(converted(&schemes, &[iec.clone(), nfpa.clone()], &iec.name, 1, "A").is_none());
    }

    #[test]
    fn auto_fill_then_suggest_marks_matching_rows_ok() {
        // TRN-036 acceptance.
        let iec = crate::symbol_starter::library();
        let nfpa = crate::symbol_starter::nfpa_library();
        let mut rows = Vec::new();
        auto_fill(&mut rows, &iec);
        assert_eq!(
            rows.len(),
            iec.symbols
                .values()
                .map(|s| s.variants.len())
                .sum::<usize>()
        );
        assert!(rows.iter().all(|r| r.target.is_none()));
        suggest(&mut rows, &iec, &nfpa);
        assert!(rows.iter().all(|r| check(r, &iec, &nfpa) == Status::Ok));
    }

    #[test]
    fn an_iec_project_converts_to_nfpa_symbols() {
        // TRN-033/036 acceptance: with the IEC-to-NFPA scheme, the coil is the NFPA coil
        // and the NFPA library is in the target.
        let mut doc = Document::new();
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        doc.insert(root);
        let p = page(&mut doc, root_id, PageType::SchematicMultiLine, "1");
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(p);
        for (k, v) in [
            (
                crate::component::LIBRARY_KEY,
                Value::Text(crate::symbol_starter::NAME.into()),
            ),
            (crate::component::NUMBER_KEY, Value::Int(1)),
            (crate::component::VARIANT_KEY, Value::Text("A".into())),
            (
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point { at: pt(50.0, 50.0) }),
            ),
        ] {
            f.props.insert_raw(k, 0, v);
        }
        let fid = f.id;
        doc.insert(f);
        convert(
            &mut doc,
            None,
            &Options {
                source_properties: true,
                rotation: Rotation::Ccw90,
                schemes: vec![crate::symbol_starter::iec_to_nfpa()],
                libraries: vec![
                    crate::symbol_starter::library(),
                    crate::symbol_starter::nfpa_library(),
                ],
                ..Default::default()
            },
        );
        let f = doc.get(fid).unwrap();
        assert_eq!(
            f.text(crate::component::LIBRARY_KEY),
            crate::symbol_starter::NFPA_NAME
        );
        assert_eq!(
            f.text(crate::component::VARIANT_KEY),
            "A",
            "the scheme's variant"
        );
        assert!(
            crate::project_symbols::libraries(&doc)
                .iter()
                .any(|l| l.name == crate::symbol_starter::NFPA_NAME)
        );
        // The NFPA coil runs horizontally: its points side by side.
        let n = crate::symbol_starter::nfpa_library();
        let pts = &n.symbols[&1].variants[&VariantName::A].points;
        assert!((pts[0].at.y - pts[1].at.y).abs() < 1e-9);
    }

    #[test]
    fn stored_assignments_are_remembered_prefilled_and_offered() {
        // TRN-038: a replacement with a new name is stored, replacing the older one;
        // the next run starts from it. TRN-036: the IEC library is offered the delivered
        // scheme.
        let mut stored = Vec::new();
        let rows = vec![
            (MasterKind::PlotFrame, "A".to_string(), "B".to_string()),
            (MasterKind::Form, "F".to_string(), String::new()),
        ];
        remember_master(&mut stored, &rows, "2026-11-19");
        remember_master(
            &mut stored,
            &[(MasterKind::PlotFrame, "A".into(), "C".into())],
            "2026-11-20",
        );
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].new_name, "C");
        let back = stored_master(&write_stored(&stored));
        assert_eq!(back, stored);
        let mut next = vec![
            (MasterKind::PlotFrame, "A".to_string(), String::new()),
            (MasterKind::Form, "F".to_string(), String::new()),
        ];
        prefill(&mut next, &back);
        assert_eq!(next[0].2, "C");
        assert!(next[1].2.is_empty());
        assert!(stored_master("not json").is_empty());
        let offered = offered(&[], crate::symbol_starter::NAME);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].target_library, crate::symbol_starter::NFPA_NAME);
        let mut schemes = Vec::new();
        remember_schemes(&mut schemes, &offered);
        remember_schemes(&mut schemes, &offered);
        assert_eq!(schemes.len(), 1);
        assert_eq!(stored_schemes(&write_stored(&schemes)), schemes);
    }
}
