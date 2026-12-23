//! Change of standard (T7.38, ADR-0115, ADR-0263; spec TRN-031…038): the conversion of a copy
//! of a project — project properties from the basic project, schematic pages turned, plot
//! frames, forms and symbols replaced, another structure. The store applies it to a copy, so
//! the source is never touched.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use seized_geom::{Point, Rect, Transform};

use crate::command::Change;
use crate::master_data::{Category, Data, Item, same};
use crate::object::{Document, Object, ObjectId};
use crate::page::{PageRef, PageStructure, PageType};
use crate::props::class;
use crate::settings::{LayerValues, Settings};
use crate::symbol::{Symbol, SymbolLibrary, VariantName};
use crate::symbol_starter::Standard;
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

    /// The standard a project is turned towards (TRN-033): its symbols are proposed.
    pub fn towards(self) -> Option<Standard> {
        match self {
            Rotation::None => None,
            Rotation::Ccw90 => Some(Standard::Nfpa),
            Rotation::Ccw270 => Some(Standard::Iec),
        }
    }
}

/// What kind of master data a row names (TRN-034).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum MasterKind {
    PlotFrame,
    Form,
    /// The function definitions: one library, delivered with the program (ADR-0018), so
    /// there is nothing to exchange it for.
    FunctionLibrary,
    SymbolLibrary,
}

impl MasterKind {
    pub fn label(self) -> &'static str {
        match self {
            MasterKind::PlotFrame => "Plot frame",
            MasterKind::Form => "Form",
            MasterKind::FunctionLibrary => "Function definition library",
            MasterKind::SymbolLibrary => "Symbol library",
        }
    }

    /// Its category in the master data pool.
    pub fn category(self) -> Option<Category> {
        match self {
            MasterKind::PlotFrame => Some(Category::PlotFrame),
            MasterKind::Form => Some(Category::Form),
            MasterKind::FunctionLibrary => None,
            MasterKind::SymbolLibrary => Some(Category::SymbolLibrary),
        }
    }
}

/// The name the function definition library is listed under.
pub const FUNCTION_LIBRARY: &str = "Function definitions";

/// A row of the master data table (TRN-034): an item the project uses and what replaces it.
#[derive(Debug, Clone, PartialEq)]
pub struct MasterRow {
    pub kind: MasterKind,
    pub name: String,
    /// When the project's item was changed; none when the project does not say.
    pub modified: Option<i64>,
    /// Empty: the item is copied unchanged.
    pub new_name: String,
    /// Symbol libraries only: symbols are matched pairwise by a scheme instead of the whole
    /// library being substituted.
    pub individual: bool,
}

impl MasterRow {
    pub fn new(kind: MasterKind, name: &str) -> MasterRow {
        MasterRow {
            kind,
            name: name.to_string(),
            modified: None,
            new_name: String::new(),
            individual: false,
        }
    }

    /// The name of the item replacing it, if one does.
    pub fn replacement(&self) -> Option<&str> {
        let new = self.new_name.trim();
        (!new.is_empty() && new != self.name).then_some(new)
    }
}

/// What a run converts (TRN-031…038).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    /// "Apply project properties from the source project" (TRN-032).
    pub source_properties: bool,
    pub rotation: Rotation,
    /// The target's components show no connection point designations (TRN-031).
    pub hide_point_designations: bool,
    /// The plot frames and forms replaced (TRN-034).
    pub replacements: Vec<MasterRow>,
    /// The replacements' definitions and the libraries converted to: the target receives
    /// those it lacks.
    pub items: Vec<Item>,
    /// Symbol assignment schemes (TRN-035, TRN-036), one per library converted.
    pub schemes: Vec<Scheme>,
    /// Project settings of the target: its structure (TRN-037) and numbering (TRN-038).
    pub settings: LayerValues,
}

/// What a conversion left as it was, for the user to look at.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// Symbols no scheme could exchange (TRN-035): library, number and how many components.
    pub kept: BTreeMap<(String, u32), usize>,
    /// Objects outside the plot frames' reporting range, not copied (TRN-031).
    pub left_out: usize,
}

/// The numbers above this one are legacy symbols, which cannot be converted automatically
/// (TRN-035).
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

impl Scheme {
    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("a scheme serialises")
    }

    pub fn from_toml(text: &str) -> Result<Scheme, String> {
        let s: Scheme = toml::from_str(text).map_err(|e| e.to_string())?;
        if s.name.trim().is_empty() {
            return Err("The scheme has no name".into());
        }
        Ok(s)
    }

    /// Whether `other` is the same scheme: its name between the same libraries.
    pub fn is(&self, other: &Scheme) -> bool {
        self.name == other.name
            && self.source_library == other.source_library
            && self.target_library == other.target_library
    }
}

/// Why an assignment row cannot convert (TRN-035), or that it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    NoTarget,
    MissingSymbol,
    DifferentFunction,
    FewerPoints,
    DifferentDirection,
    DifferentSize,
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
            Status::DifferentDirection => "Connection directions do not fit the rotation",
            Status::DifferentSize => "Connection points lie elsewhere",
            Status::Legacy => "Legacy symbol: replace it by hand",
        }
    }
}

fn point_count(s: &Symbol) -> usize {
    s.variants
        .values()
        .map(|v| v.points.len())
        .max()
        .unwrap_or(0)
}

/// How variant `b` of symbol `t` stands in for variant `a` of symbol `s` on a page turned by
/// `r` (TRN-035): the connection points it takes over must lie where the turned ones do and
/// leave the same way, else the connections would come apart.
fn fits(s: &Symbol, a: VariantName, t: &Symbol, b: VariantName, r: Rotation) -> Status {
    let (Some(a), Some(b)) = (s.variants.get(&a), t.variants.get(&b)) else {
        return Status::MissingSymbol;
    };
    if b.points.len() < a.points.len() {
        return Status::FewerPoints;
    }
    let turn = Transform::rotate(r.degrees(), Point::new(0.0, 0.0));
    let pairs = || a.points.iter().zip(&b.points);
    if pairs().any(|(p, q)| p.direction.transformed(&turn) != q.direction) {
        Status::DifferentDirection
    } else if pairs().any(|(p, q)| turn.apply(p.at).distance(q.at) > 1e-3) {
        Status::DifferentSize
    } else {
        Status::Ok
    }
}

/// Whether symbol `t` may stand in for `s` at all, whatever their variants (TRN-035).
fn exchangeable(s: &Symbol, t: &Symbol) -> Status {
    if s.function != t.function {
        Status::DifferentFunction
    } else if point_count(t) < point_count(s) {
        Status::FewerPoints
    } else {
        Status::Ok
    }
}

/// The status of row `r` between `source` and `target` libraries for pages turned by
/// `rotation` (TRN-035); without one (a stored scheme, belonging to no run) the row is OK
/// when it fits any rotation.
pub fn check(
    r: &Row,
    source: &SymbolLibrary,
    target: &SymbolLibrary,
    rotation: Option<Rotation>,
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
    let status = exchangeable(a, b);
    if status != Status::Ok {
        return status;
    }
    let (Some(va), Some(vb)) = (
        VariantName::parse(&r.source_variant),
        VariantName::parse(&r.target_variant),
    ) else {
        return Status::MissingSymbol;
    };
    match rotation {
        Some(x) => fits(a, va, b, vb, x),
        None => Rotation::ALL
            .into_iter()
            .map(|x| fits(a, va, b, vb, x))
            .find(|s| *s == Status::Ok)
            .unwrap_or_else(|| fits(a, va, b, vb, Rotation::None)),
    }
}

/// The status of a whole scheme (TRN-036, the Symbols step): that of its first row that is
/// not OK. A scheme without rows converts nothing.
pub fn check_scheme(
    s: &Scheme,
    source: &SymbolLibrary,
    target: &SymbolLibrary,
    rotation: Option<Rotation>,
) -> Status {
    if s.individual && s.rows.is_empty() {
        return Status::NoTarget;
    }
    s.rows
        .iter()
        .map(|r| check(r, source, target, rotation))
        .find(|x| *x != Status::Ok)
        .unwrap_or(Status::Ok)
}

/// Enter source symbols automatically (TRN-036): a row per symbol and variant of `source`
/// not yet in `rows`.
pub fn auto_fill(rows: &mut Vec<Row>, source: &SymbolLibrary) {
    let known: BTreeSet<(u32, String)> = rows
        .iter()
        .map(|r| (r.source, r.source_variant.clone()))
        .collect();
    for s in source.symbols.values() {
        for v in s.variants.keys() {
            let variant = v.label().to_string();
            if !known.contains(&(s.number, variant.clone())) {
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

/// The variant of `t` standing in for variant `a` of `s`: the one of the same name where it
/// fits, else the first that does.
fn fitting_variant(s: &Symbol, a: VariantName, t: &Symbol, r: Rotation) -> Option<VariantName> {
    std::iter::once(a)
        .chain(t.variants.keys().copied())
        .find(|b| fits(s, a, t, *b, r) == Status::Ok)
}

/// Suggest matching target symbols (TRN-036): each row without a target takes the symbol of
/// `target` with its function definition whose connection points fit the rotation; among
/// several the one of its own number, else the lowest. When none fits, the first with the
/// function definition and enough points is entered for the user to look at.
pub fn suggest(
    rows: &mut [Row],
    source: &SymbolLibrary,
    target: &SymbolLibrary,
    rotation: Rotation,
) {
    for r in rows.iter_mut().filter(|r| r.target.is_none()) {
        let Some(a) = source.symbols.get(&r.source) else {
            continue;
        };
        let Some(va) = VariantName::parse(&r.source_variant) else {
            continue;
        };
        let candidates = || {
            target
                .symbols
                .get(&r.source)
                .into_iter()
                .chain(target.symbols.values())
                .filter(|b| exchangeable(a, b) == Status::Ok)
        };
        let found = candidates()
            .find_map(|b| Some((b.number, fitting_variant(a, va, b, rotation)?)))
            .or_else(|| candidates().next().map(|b| (b.number, va)));
        if let Some((number, variant)) = found {
            r.target = Some(number);
            r.target_variant = variant.label().into();
        }
    }
}

/// The delivered scheme converting delivered library `source` to its twin of standard `to`
/// (TRN-033, TRN-036): the libraries give a function definition the same number in every
/// standard, and a turn by the rotation towards `to` lays the symbols where its own stand.
pub fn delivered(source: &str, to: Standard) -> Option<Scheme> {
    use crate::symbol_starter::catalogue;
    let (from, target) = catalogue::twin(source, to)?;
    let rotation = Rotation::ALL
        .into_iter()
        .find(|r| r.towards() == Some(to))
        // The NFPA symbols alone lie on horizontal rungs: the others exchange unturned.
        .filter(|_| (from == Standard::Nfpa) != (to == Standard::Nfpa))
        .unwrap_or_default();
    let (a, b) = (catalogue::named(source)?, catalogue::named(&target)?);
    let mut rows = Vec::new();
    auto_fill(&mut rows, &a);
    suggest(&mut rows, &a, &b, rotation);
    Some(Scheme {
        name: format!("{} to {}", from.prefix(), to.prefix()),
        source_library: source.to_string(),
        target_library: target,
        individual: true,
        rows,
    })
}

/// Every delivered scheme (TRN-036): between the IEC and the NFPA libraries, both ways.
pub fn delivered_schemes() -> Vec<Scheme> {
    [Standard::Nfpa, Standard::Iec]
        .into_iter()
        .flat_map(|to| {
            let from = if to == Standard::Nfpa { "IEC" } else { "NFPA" };
            crate::symbol_starter::catalogue::names()
                .into_iter()
                .filter(move |n| n.starts_with(&format!("{from}_")))
                .filter_map(move |n| delivered(&n, to))
        })
        .collect()
}

/// What a scheme does to the components of its source library.
struct Exchange<'a> {
    scheme: &'a Scheme,
    /// The project's own copies of the source library.
    source: HashMap<u32, Symbol>,
    target: Option<&'a SymbolLibrary>,
    rows: HashMap<(u32, &'a str), &'a Row>,
}

impl<'a> Exchange<'a> {
    fn new(doc: &Document, scheme: &'a Scheme, items: &'a [Item]) -> Exchange<'a> {
        let source = crate::project_symbols::libraries(doc)
            .into_iter()
            .find(|l| l.name == scheme.source_library)
            .and_then(|l| crate::project_symbols::symbols(doc, l.id).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|s| (s.number, s))
            .collect();
        Exchange {
            scheme,
            source,
            target: library(items, &scheme.target_library),
            rows: scheme
                .rows
                .iter()
                .map(|r| ((r.source, r.source_variant.as_str()), r))
                .collect(),
        }
    }

    /// The symbol taking the place of variant `v` of symbol `number`: only one that fits
    /// (TRN-035).
    fn of(&self, number: u32, v: VariantName, r: Rotation) -> Option<(u32, VariantName)> {
        if number > LEGACY_FROM {
            return None;
        }
        let source = self.source.get(&number)?;
        let target = |n: u32| {
            self.target?
                .symbols
                .get(&n)
                .filter(|t| exchangeable(source, t) == Status::Ok)
        };
        if !self.scheme.individual {
            return Some((number, fitting_variant(source, v, target(number)?, r)?));
        }
        let row = self.rows.get(&(number, v.label()))?;
        let (n, to) = (row.target?, VariantName::parse(&row.target_variant)?);
        (fits(source, v, target(n)?, to, r) == Status::Ok).then_some((n, to))
    }
}

fn library<'a>(items: &'a [Item], name: &str) -> Option<&'a SymbolLibrary> {
    items.iter().find_map(|i| match &i.data {
        Data::Library(l) if l.name == name => Some(l),
        _ => None,
    })
}

/// Whether pages of `t` turn (TRN-033): schematic pages only.
pub fn turns(t: PageType) -> bool {
    matches!(
        t,
        PageType::SchematicMultiLine | PageType::SchematicSingleLine | PageType::Overview
    )
}

/// The master data the project uses (TRN-034), sorted: what its objects name and what its
/// settings do (`from_settings`), its symbol libraries and the function definitions, dated
/// as the project's copies are.
pub fn master_data(doc: &Document, from_settings: Vec<(Category, String)>) -> Vec<MasterRow> {
    let dates: Vec<Item> = crate::master_data::project_items(doc);
    let loaded = crate::project_symbols::libraries(doc)
        .into_iter()
        .map(|l| (Category::SymbolLibrary, l.name));
    // A page naming no frame shows the default one.
    let default = doc
        .of_class(class::PAGE)
        .any(|p| p.text(crate::plot_frame::FRAME_KEY).trim().is_empty())
        .then(|| {
            (
                Category::PlotFrame,
                crate::plot_frame::DEFAULT_FRAME.to_string(),
            )
        });
    let used =
        crate::master_data::referenced(doc, from_settings.into_iter().chain(loaded).chain(default));
    let mut rows: Vec<MasterRow> = used
        .into_iter()
        // The special library of connection symbols comes with the program.
        .filter(|(c, n)| !(*c == Category::SymbolLibrary && n == crate::connection_symbol::LIBRARY))
        .map(|(c, n)| {
            let kind = match c {
                Category::PlotFrame => MasterKind::PlotFrame,
                Category::Form => MasterKind::Form,
                Category::SymbolLibrary => MasterKind::SymbolLibrary,
            };
            MasterRow {
                modified: dates
                    .iter()
                    .find(|i| i.data.category() == c && same(i.data.name(), &n))
                    .and_then(|i| i.modified),
                ..MasterRow::new(kind, &n)
            }
        })
        .collect();
    rows.push(MasterRow::new(
        MasterKind::FunctionLibrary,
        FUNCTION_LIBRARY,
    ));
    rows.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    rows
}

/// The new names of the replaced items of `kind` by their old ones.
fn renames(o: &Options, kind: MasterKind) -> BTreeMap<String, String> {
    o.replacements
        .iter()
        .filter(|r| r.kind == kind)
        .filter_map(|r| Some((r.name.clone(), r.replacement()?.to_string())))
        .collect()
}

fn rename(map: &BTreeMap<String, String>, name: &mut String) -> bool {
    let new = map.get(name.as_str());
    if let Some(n) = new {
        name.clone_from(n);
    }
    new.is_some()
}

/// The target's project settings from the source's `values` (TRN-034, TRN-037, TRN-038):
/// replaced plot frames and forms renamed, the run's own settings on top.
pub fn convert_settings(values: &mut LayerValues, o: &Options) {
    let frames = renames(o, MasterKind::PlotFrame);
    let forms = renames(o, MasterKind::Form);
    for (path, map) in [
        (crate::plot_frame::STANDARD_FRAME_SETTING, &frames),
        (crate::contact_image::IN_PATH_FORM_SETTING, &forms),
        (crate::contact_image::ON_COMPONENT_FORM_SETTING, &forms),
    ] {
        if let Some(Value::Text(name)) = values.get_mut(path) {
            rename(map, name);
        }
    }
    if let Some(Value::Text(text)) = values.get_mut(crate::report::OUTPUT_SETTING)
        && let Ok(mut outputs) =
            serde_json::from_str::<BTreeMap<String, crate::report::Output>>(text)
    {
        let mut changed = false;
        for out in outputs.values_mut() {
            changed |= rename(&forms, &mut out.form);
            changed |= rename(&forms, &mut out.partial_form);
        }
        if changed {
            *text = serde_json::to_string(&outputs).expect("output settings serialise");
        }
    }
    // The standard frame is a setting with a default the source may never have changed.
    if !values.contains_key(crate::plot_frame::STANDARD_FRAME_SETTING)
        && let Some(new) = frames.get(crate::plot_frame::DEFAULT_FRAME)
    {
        values.insert(
            crate::plot_frame::STANDARD_FRAME_SETTING.into(),
            Value::Text(new.clone()),
        );
    }
    values.extend(o.settings.clone());
}

/// Gives `doc` the structure of settings `new` instead of `old` (TRN-037): every device tag
/// follows its category's structure as when a project's own is changed (ADR-0023). Refused
/// when pages would share a name.
pub fn restructure(doc: &mut Document, old: &Settings, new: &Settings) -> Result<(), String> {
    use crate::device_tag::Completion;
    let (a, b) = (
        PageStructure::from_settings(old)?,
        PageStructure::from_settings(new)?,
    );
    crate::page::check_structure_change(doc, &a, &b).map_err(|names| {
        format!(
            "Pages would get the same name in the target:\n{}",
            names.join("\n")
        )
    })?;
    let (a, b) = (
        Completion::new(a.syntax, old),
        Completion::new(b.syntax, new),
    );
    if a.structures != b.structures || a.inheritance != b.inheritance {
        for c in crate::device_structure::restructure(doc, &a, &b) {
            crate::compress::apply_to(doc, &c);
        }
    }
    Ok(())
}

/// The reporting range of `page` (TRN-031): the rows and columns area of its plot frame.
fn reporting_range(doc: &Document, page: &Object) -> Rect {
    let (w, h) = PageRef(page).sheet_mm(doc);
    let m = crate::coords::FRAME_MARGIN_MM * PageRef(page).scale();
    Rect {
        min: Point::new(m, m),
        max: Point::new(w - m, h - m),
    }
}

/// The transform turning `page`'s content (TRN-033): `from`, the centre of its sheet, comes
/// onto `to`, the centre of the target's, as nearly as the page's grid allows: what stood on
/// the grid stands on it again.
fn page_transform(from: Point, to: Point, grid: f64, r: Rotation) -> Transform {
    let turn = Transform::rotate(r.degrees(), Point::new(0.0, 0.0));
    let c = turn.apply(from);
    let snap = |v: f64| {
        if grid > 0.0 {
            (v / grid).round() * grid
        } else {
            v
        }
    };
    turn.then(Transform::translate(Point::new(
        snap(to.x - c.x),
        snap(to.y - c.y),
    )))
}

fn centre((w, h): (f64, f64)) -> Point {
    Point::new(w / 2.0, h / 2.0)
}

/// TRN-032: the project properties of `basic` for the source's; the name, which the target
/// gets of its own, and the user-defined ones stay the source's, whatever the basic project
/// defines.
fn take_properties(doc: &mut Document, basic: &Document) {
    let user = |d: &Document| -> BTreeSet<String> {
        d.of_class(crate::user_properties::CLASS)
            .map(|u| u.text(crate::user_properties::NAME_KEY).to_string())
            .collect()
    };
    let (own, foreign) = (user(doc), user(basic));
    let Some(b) = basic.of_class(class::PROJECT).next() else {
        return;
    };
    let Some(root) = doc.of_class(class::PROJECT).next().map(|p| p.id) else {
        return;
    };
    let stays = |k: &str| k == "project_name" || own.contains(k);
    let p = doc.get_mut(root).expect("just found");
    let old = std::mem::take(&mut p.props);
    for (k, slot, v) in b.props.iter() {
        if !stays(k) && !foreign.contains(k) {
            p.props.insert_raw(k, slot, v.clone());
        }
    }
    for (k, slot, v) in old.iter().filter(|(k, _, _)| stays(k)) {
        p.props.insert_raw(k, slot, v.clone());
    }
}

/// TRN-034: every use of a replaced plot frame or form names the replacement; copies of
/// items nothing names any more go.
fn replace_master_data(doc: &mut Document, o: &Options) -> Result<(), String> {
    let frames = renames(o, MasterKind::PlotFrame);
    let forms = renames(o, MasterKind::Form);
    if frames.is_empty() && forms.is_empty() {
        return Ok(());
    }
    for (kind, new) in frames
        .values()
        .map(|n| (Category::PlotFrame, n))
        .chain(forms.values().map(|n| (Category::Form, n)))
    {
        let held = crate::master_data::project_items(doc)
            .iter()
            .any(|i| i.data.category() == kind && same(i.data.name(), new));
        if let Some(item) = o
            .items
            .iter()
            .find(|i| i.data.category() == kind && same(i.data.name(), new))
            && !held
        {
            for c in crate::master_data::store(doc, item)? {
                crate::compress::apply_to(doc, &c);
            }
        }
    }
    let mut changes = Vec::new();
    for x in doc.iter() {
        // A page naming no frame shows the default one.
        if x.class == class::PAGE
            && x.text(crate::plot_frame::FRAME_KEY).trim().is_empty()
            && let Some(new) = frames.get(crate::plot_frame::DEFAULT_FRAME)
        {
            changes.push(Change::set(
                x.id,
                crate::plot_frame::FRAME_KEY,
                Value::Text(new.clone()),
            ));
        }
        for (key, map) in [
            (crate::plot_frame::FRAME_KEY, &frames),
            (crate::report::FORM_KEY, &forms),
            (crate::report::RECORD_FORM_KEY, &forms),
        ] {
            if let Some(new) = map.get(x.text(key)) {
                changes.push(Change::set(x.id, key, Value::Text(new.clone())));
            }
        }
        if x.class == crate::form::CLASS
            && let Ok(mut f) = crate::form::Form::from_toml(x.text(crate::form::DEFINITION_KEY))
        {
            let mut changed = false;
            for name in f
                .sub_forms
                .iter_mut()
                .map(|s| &mut s.form)
                .chain(f.next_forms.iter_mut().map(|n| &mut n.form))
            {
                changed |= rename(&forms, name);
            }
            if changed {
                let text = f.to_toml()?;
                changes.push(Change::set(
                    x.id,
                    crate::form::DEFINITION_KEY,
                    Value::Text(text),
                ));
            }
        }
        if x.get(crate::contact_image::KEY).is_some()
            && let Some(mut c) = crate::contact_image::of(doc, x).filter(|c| c.user_defined)
            && rename(&forms, &mut c.options.embedded_form)
        {
            changes.push(Change::set(
                x.id,
                crate::contact_image::KEY,
                Value::Text(c.to_text()),
            ));
        }
    }
    for c in &changes {
        crate::compress::apply_to(doc, c);
    }
    let used = crate::master_data::referenced(doc, Vec::new());
    let unused = |x: &&Object| {
        let (c, name, map) = match x.class.as_str() {
            crate::plot_frame::CLASS => (
                Category::PlotFrame,
                x.text(crate::plot_frame::NAME_KEY),
                &frames,
            ),
            crate::form::CLASS => (Category::Form, x.text(crate::form::NAME_KEY), &forms),
            _ => return false,
        };
        map.contains_key(name) && !used.contains(&(c, name.to_string()))
    };
    let gone: Vec<ObjectId> = doc.iter().filter(unused).map(|x| x.id).collect();
    for id in gone {
        doc.remove(id);
    }
    Ok(())
}

/// TRN-035, TRN-036: exchanges the symbols of the schemes' libraries; the objects exchanged,
/// whose variant is their rotation already. A library no component needs any more goes.
fn exchange_symbols(
    doc: &mut Document,
    o: &Options,
    outcome: &mut Outcome,
) -> Result<BTreeSet<ObjectId>, String> {
    let exchanges: Vec<Exchange> = o
        .schemes
        .iter()
        .map(|s| Exchange::new(doc, s, &o.items))
        .collect();
    let mut exchanged = BTreeSet::new();
    let mut changes = Vec::new();
    for x in doc
        .iter()
        .filter(|x| crate::graphics::is_element(x) || x.class == crate::function::CLASS)
    {
        let Some(r) = crate::component::SymbolRef::of(x) else {
            continue;
        };
        let Some(e) = exchanges
            .iter()
            .find(|e| e.scheme.source_library == r.library)
        else {
            continue;
        };
        // Only the pages that turn turn their symbols.
        let turned = x
            .parent
            .and_then(|p| doc.get(p))
            .is_some_and(|p| p.class == class::PAGE && turns(PageRef(p).page_type()));
        let rotation = if turned { o.rotation } else { Rotation::None };
        let Some((number, variant)) = e.of(r.number, r.variant, rotation) else {
            *outcome.kept.entry((r.library, r.number)).or_default() += 1;
            continue;
        };
        exchanged.insert(x.id);
        changes.extend([
            Change::set(
                x.id,
                crate::component::LIBRARY_KEY,
                Value::Text(e.scheme.target_library.clone()),
            ),
            Change::set(
                x.id,
                crate::component::NUMBER_KEY,
                Value::Int(i64::from(number)),
            ),
            Change::set(
                x.id,
                crate::component::VARIANT_KEY,
                Value::Text(variant.label().into()),
            ),
        ]);
    }
    let root = doc.of_class(class::PROJECT).next().map(|p| p.id);
    if let Some(root) = root {
        for e in &exchanges {
            let held = crate::project_symbols::libraries(doc)
                .iter()
                .any(|l| l.name == e.scheme.target_library);
            if let Some(lib) = e.target.filter(|_| !held) {
                for c in crate::project_symbols::add(doc, root, lib)?.1 {
                    crate::compress::apply_to(doc, &c);
                }
            }
        }
    }
    for c in &changes {
        crate::compress::apply_to(doc, c);
    }
    for l in crate::project_symbols::libraries(doc) {
        let converted = o.schemes.iter().any(|s| s.source_library == l.name);
        if converted && crate::project_symbols::usage(doc, &l.name).1 == 0 {
            for c in crate::project_symbols::remove(doc, l.id) {
                crate::compress::apply_to(doc, &c);
            }
        }
    }
    Ok(exchanged)
}

/// TRN-031: components show no connection point designations: hidden in the arrangement each
/// one shows, which becomes its own, so that they can be shown again one by one.
fn hide_point_designations(doc: &mut Document) {
    let mut changes = Vec::new();
    for x in doc.of_class(crate::function::CLASS) {
        let Some(mut a) = crate::component::arrangements(doc, x).map(|a| a.shown) else {
            continue;
        };
        let mut hidden = false;
        for p in &mut a.properties {
            if p.property == crate::symbol::POINT_DESIGNATION && p.visible {
                p.visible = false;
                hidden = true;
            }
        }
        if hidden {
            changes.extend(crate::component::choice_changes(
                x,
                &crate::component::ArrangementChoice::Own,
                &a,
            ));
        }
    }
    for c in &changes {
        crate::compress::apply_to(doc, c);
    }
}

/// Converts `doc`, a copy of the source project, in place (TRN-031…036). `basic` is the
/// basic project's document, whose project properties replace the source's unless they are
/// kept. The structure follows by [`restructure`], the settings by [`convert_settings`].
pub fn convert(
    doc: &mut Document,
    basic: Option<&Document>,
    o: &Options,
) -> Result<Outcome, String> {
    let mut outcome = Outcome::default();
    if !o.source_properties
        && let Some(b) = basic
    {
        take_properties(doc, b);
    }
    // TRN-031: what lies outside the reporting range stays behind.
    let outside: Vec<ObjectId> = doc
        .of_class(class::PAGE)
        .flat_map(|p| {
            let range = reporting_range(doc, p);
            doc.children(p.id)
                .filter(|e| crate::graphics::is_element(e))
                .filter(move |e| crate::graphics::shape_of(e).is_some_and(|s| !s.crosses(range)))
                .map(|e| e.id)
        })
        .collect();
    outcome.left_out = outside.len();
    for id in outside {
        for x in doc.subtree(id) {
            doc.remove(x);
        }
    }
    // The sheets before their plot frames change.
    let turning: Vec<(ObjectId, Point, String)> = doc
        .of_class(class::PAGE)
        .filter(|p| o.rotation != Rotation::None && turns(PageRef(p).page_type()))
        .map(|p| {
            let frame = p.text(crate::plot_frame::FRAME_KEY).to_string();
            (p.id, centre(PageRef(p).sheet_mm(doc)), frame)
        })
        .collect();
    replace_master_data(doc, o)?;
    let exchanged = exchange_symbols(doc, o, &mut outcome)?;
    // TRN-033: schematic pages turn with their content.
    let mut changes = Vec::new();
    let layers = crate::layers::Layers::of(doc);
    for (page, from, frame) in turning {
        let p = doc.get(page).expect("a page of the document");
        let sheet = PageRef(p).sheet_mm(doc);
        // A page keeping its frame is turned as if its sheet were.
        let to = if p.text(crate::plot_frame::FRAME_KEY) == frame {
            centre((sheet.1, sheet.0))
        } else {
            centre(sheet)
        };
        let t = page_transform(from, to, PageRef(p).grid_mm(), o.rotation);
        for e in doc
            .children(page)
            .filter(|e| crate::graphics::is_element(e))
        {
            let Some(shape) = crate::graphics::shape_of(e) else {
                continue;
            };
            changes.push(crate::graphics::set_shape(e.id, shape.transform(&t)));
            changes.extend(
                crate::text::transform_props(e, layers.of_element(e), &t)
                    .into_iter()
                    .map(|(k, v)| Change::set(e.id, k, v)),
            );
            if !exchanged.contains(&e.id)
                && let Some(r) = crate::component::SymbolRef::of(e)
                && let Some(v) = crate::component::variant_after(r.variant, &t)
            {
                changes.push(Change::set(
                    e.id,
                    crate::component::VARIANT_KEY,
                    Value::Text(v.label().into()),
                ));
            }
        }
    }
    for c in &changes {
        crate::compress::apply_to(doc, c);
    }
    if o.hide_point_designations {
        hide_point_designations(doc);
    }
    Ok(outcome)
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
    /// A symbol library whose symbols are assigned one by one.
    #[serde(default)]
    pub individual: bool,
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
pub fn remember_master(stored: &mut Vec<StoredMaster>, rows: &[MasterRow], date: &str) {
    for r in rows {
        let Some(new) = r.replacement() else { continue };
        stored.retain(|s| !(s.kind == r.kind && s.name == r.name));
        stored.push(StoredMaster {
            kind: r.kind,
            name: r.name.clone(),
            new_name: new.to_string(),
            individual: r.individual,
            date: date.to_string(),
        });
    }
    stored.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
}

/// Remembers the run's schemes (TRN-038): a scheme replaces the stored one of the same
/// name and library pair.
pub fn remember_schemes(stored: &mut Vec<Scheme>, used: &[Scheme]) {
    for s in used {
        stored.retain(|x| !x.is(s));
        stored.push(s.clone());
    }
}

/// Fills the empty new names of `rows` from the stored assignments (TRN-038).
pub fn prefill(rows: &mut [MasterRow], stored: &[StoredMaster]) {
    for r in rows.iter_mut().filter(|r| r.new_name.is_empty()) {
        if let Some(s) = stored.iter().find(|s| s.kind == r.kind && s.name == r.name) {
            r.new_name.clone_from(&s.new_name);
            r.individual = s.individual;
        }
    }
}

/// The schemes offered for converting library `source` to `target` (TRN-036): the stored
/// ones, then the delivered one unless a stored scheme of its name replaces it.
pub fn offered(stored: &[Scheme], source: &str, target: &str) -> Vec<Scheme> {
    let mut v: Vec<Scheme> = stored
        .iter()
        .filter(|s| s.source_library == source && s.target_library == target)
        .cloned()
        .collect();
    let delivered = Standard::ALL
        .into_iter()
        .filter(|to| {
            crate::symbol_starter::catalogue::twin(source, *to).is_some_and(|(_, t)| t == target)
        })
        .find_map(|to| delivered(source, to));
    if let Some(d) = delivered
        && !v.iter().any(|s| s.is(&d))
    {
        v.push(d);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::{Shape, pt};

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

    /// A document with a project of `props`.
    fn project(props: &[(&str, &str)]) -> (Document, ObjectId) {
        let mut root = Object::new(class::PROJECT);
        for (k, v) in props {
            root.props.insert_raw(k, 0, Value::Text((*v).into()));
        }
        let id = root.id;
        let mut doc = Document::new();
        doc.insert(root);
        (doc, id)
    }

    fn component(
        doc: &mut Document,
        page: ObjectId,
        library: &str,
        number: u32,
        at: Point,
    ) -> ObjectId {
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(page);
        for (k, v) in [
            (crate::component::LIBRARY_KEY, Value::Text(library.into())),
            (crate::component::NUMBER_KEY, Value::Int(number.into())),
            (crate::component::VARIANT_KEY, Value::Text("A".into())),
            (
                crate::graphics::GEOMETRY_KEY,
                Value::Shape(Shape::Point { at }),
            ),
        ] {
            f.props.insert_raw(k, 0, v);
        }
        let id = f.id;
        doc.insert(f);
        id
    }

    fn load(doc: &mut Document, root: ObjectId, lib: &SymbolLibrary) {
        for c in crate::project_symbols::add(doc, root, lib).unwrap().1 {
            crate::compress::apply_to(doc, &c);
        }
    }

    fn item(data: Data) -> Item {
        Item {
            data,
            modified: Some(5),
        }
    }

    fn turned(rotation: Rotation) -> Options {
        Options {
            source_properties: true,
            rotation,
            ..Default::default()
        }
    }

    fn replaced(kind: MasterKind, old: &str, new: &str) -> MasterRow {
        MasterRow {
            new_name: new.into(),
            ..MasterRow::new(kind, old)
        }
    }

    #[test]
    fn a_90_degree_run_turns_schematic_pages_only() {
        // TRN-033 acceptance.
        let (mut doc, root) = project(&[]);
        let schematic = page(&mut doc, root, PageType::SchematicMultiLine, "1");
        let panel = page(&mut doc, root, PageType::PanelLayout, "2");
        let a = line(&mut doc, schematic);
        let b = line(&mut doc, panel);
        // Without a scheme the component's own next variant stands in.
        let f = component(&mut doc, schematic, "none", 1, pt(52.0, 48.0));
        let before_panel = geometry(&doc, b);
        convert(&mut doc, None, &turned(Rotation::Ccw90)).unwrap();
        match geometry(&doc, a) {
            Shape::Line { a, b } => {
                assert!((a.x - b.x).abs() < 1e-9, "vertical: {a:?} {b:?}");
                assert!((b.y - a.y - 100.0).abs() < 1e-9, "turned counter-clockwise");
            }
            s => panic!("{s:?}"),
        }
        assert_eq!(geometry(&doc, b), before_panel, "panel layout untouched");
        assert_eq!(
            doc.get(f).unwrap().text(crate::component::VARIANT_KEY),
            crate::component::turned(VariantName::A).label()
        );
        // What stood on the page's 4 mm grid stands on it again.
        let Shape::Point { at } = geometry(&doc, f) else {
            panic!("a point")
        };
        assert!((at.x / 4.0).fract().abs() < 1e-9 && (at.y / 4.0).fract().abs() < 1e-9);
    }

    #[test]
    fn a_replaced_plot_frame_is_used_on_every_page_and_stored() {
        // TRN-034 acceptance: every page in the target uses the new frame, whose definition
        // comes along; the page naming none showed the default one.
        let (mut doc, root) = project(&[]);
        for n in ["1", "2", "3"] {
            page(&mut doc, root, PageType::SchematicMultiLine, n);
        }
        let default = crate::plot_frame::DEFAULT_FRAME;
        let rows = master_data(&doc, Vec::new());
        assert_eq!(
            rows.iter()
                .map(|r| (r.kind, r.name.as_str()))
                .collect::<Vec<_>>(),
            [
                (MasterKind::PlotFrame, default),
                (MasterKind::FunctionLibrary, FUNCTION_LIBRARY)
            ]
        );
        let mut frame = (*crate::plot_frame::named(&doc, default)).clone();
        frame.name = "Ours".into();
        let o = Options {
            replacements: vec![replaced(MasterKind::PlotFrame, default, "Ours")],
            items: vec![item(Data::PlotFrame(Box::new(frame)))],
            ..turned(Rotation::None)
        };
        convert(&mut doc, None, &o).unwrap();
        assert!(
            doc.of_class(class::PAGE)
                .all(|p| p.text(crate::plot_frame::FRAME_KEY) == "Ours")
        );
        assert!(crate::plot_frame::project_copy(&doc, "Ours").is_some());
        assert_eq!(master_data(&doc, Vec::new())[0].modified, Some(5));
        let mut values = LayerValues::new();
        convert_settings(&mut values, &o);
        assert_eq!(
            values[crate::plot_frame::STANDARD_FRAME_SETTING],
            Value::Text("Ours".into())
        );
        // Replaced again, the copy nothing names any more goes.
        let o = Options {
            replacements: vec![replaced(
                MasterKind::PlotFrame,
                "Ours",
                "ANSI B landscape, NFPA",
            )],
            ..turned(Rotation::None)
        };
        convert(&mut doc, None, &o).unwrap();
        assert!(crate::plot_frame::project_copy(&doc, "Ours").is_none());
    }

    #[test]
    fn replaced_forms_are_renamed_in_the_report_settings() {
        // TRN-034: the report output's forms and the contact images' embedded one.
        use crate::report::{OUTPUT_SETTING, Output};
        let outputs = BTreeMap::from([(
            "parts_list".to_string(),
            Output {
                form: "Old".into(),
                partial_form: "Other".into(),
                ..Default::default()
            },
        )]);
        let mut values = LayerValues::from([
            (
                OUTPUT_SETTING.to_string(),
                Value::Text(serde_json::to_string(&outputs).unwrap()),
            ),
            (
                crate::contact_image::IN_PATH_FORM_SETTING.to_string(),
                Value::Text("Old".into()),
            ),
        ]);
        convert_settings(
            &mut values,
            &Options {
                replacements: vec![replaced(MasterKind::Form, "Old", "New")],
                settings: LayerValues::from([("project.x".to_string(), Value::Int(1))]),
                ..Default::default()
            },
        );
        let out: BTreeMap<String, Output> =
            serde_json::from_str(values[OUTPUT_SETTING].as_text().unwrap()).unwrap();
        assert_eq!(out["parts_list"].form, "New");
        assert_eq!(out["parts_list"].partial_form, "Other");
        assert_eq!(
            values[crate::contact_image::IN_PATH_FORM_SETTING],
            Value::Text("New".into())
        );
        assert_eq!(values["project.x"], Value::Int(1), "the run's own settings");
    }

    #[test]
    fn project_properties_come_from_the_basic_project_unless_kept() {
        // TRN-032 acceptance: with the option off, the target's project properties equal the
        // basic project's; the user-defined ones always come from the source.
        let user = |doc: &mut Document, name: &str| {
            let mut u = Object::new(crate::user_properties::CLASS);
            u.props.insert_raw(
                crate::user_properties::NAME_KEY,
                0,
                Value::Text(name.into()),
            );
            doc.insert(u);
        };
        let make = || {
            let (mut doc, _) = project(&[
                ("project_name", "Source"),
                ("creator", "Source creator"),
                ("commission", "Only in the source"),
                ("ours", "mine"),
            ]);
            user(&mut doc, "ours");
            doc
        };
        let (mut basic, _) = project(&[
            ("project_name", "Basic"),
            ("creator", "Basic creator"),
            ("customer_name", "Only in the basic project"),
            ("ours", "theirs"),
            ("foreign", "x"),
        ]);
        user(&mut basic, "foreign");
        let props = |doc: &Document| -> Vec<(String, String)> {
            let p = doc.of_class(class::PROJECT).next().unwrap();
            p.props
                .iter()
                .map(|(k, _, v)| (k.to_string(), v.as_text().unwrap().to_string()))
                .collect()
        };
        let mut doc = make();
        convert(&mut doc, Some(&basic), &Options::default()).unwrap();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            props(&doc),
            [
                pair("creator", "Basic creator"),
                pair("customer_name", "Only in the basic project"),
                pair("ours", "mine"),
                pair("project_name", "Source"),
            ]
        );
        let mut doc = make();
        convert(&mut doc, Some(&basic), &turned(Rotation::None)).unwrap();
        assert_eq!(props(&doc), props(&make()), "kept");
    }

    #[test]
    fn only_objects_inside_the_reporting_range_are_copied() {
        // TRN-031: a line beside the sheet and one in its margin stay behind; one crossing
        // the border is drawn, so it comes along.
        let (mut doc, root) = project(&[]);
        let p = page(&mut doc, root, PageType::SchematicMultiLine, "1");
        let mut at = |a: Point, b: Point| {
            let id = line(&mut doc, p);
            doc.get_mut(id).unwrap().props.insert_raw(
                crate::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(Shape::Line { a, b }),
            );
            id
        };
        let inside = at(pt(20.0, 20.0), pt(40.0, 20.0));
        let beside = at(pt(-60.0, 20.0), pt(-20.0, 20.0));
        let margin = at(pt(2.0, 2.0), pt(40.0, 2.0));
        let crossing = at(pt(-20.0, 50.0), pt(40.0, 50.0));
        let f = component(&mut doc, p, "none", 1, pt(500.0, 50.0));
        let out = convert(&mut doc, None, &turned(Rotation::None)).unwrap();
        assert_eq!(out.left_out, 3);
        assert!(doc.get(inside).is_some() && doc.get(crossing).is_some());
        assert!([beside, margin, f].iter().all(|id| doc.get(*id).is_none()));
    }

    #[test]
    fn a_row_is_ok_only_when_its_symbols_fit() {
        // TRN-035 acceptance: symbols with different function definitions are flagged, and
        // so are directions that do not fit the rotation.
        let iec = crate::symbol_starter::library();
        let nfpa = crate::symbol_starter::nfpa_library();
        let coil = iec.symbols[&1].function.clone();
        let other = iec
            .symbols
            .values()
            .find(|s| s.function != coil)
            .unwrap()
            .number;
        let row = |target: u32, variant: &str| Row {
            source: 1,
            source_variant: "A".into(),
            target: Some(target),
            target_variant: variant.into(),
        };
        let at = |r: &Row, x| check(r, &iec, &nfpa, x);
        assert_eq!(at(&row(1, "A"), Some(Rotation::Ccw90)), Status::Ok);
        assert_eq!(at(&row(1, "A"), None), Status::Ok, "for one rotation");
        for r in [Rotation::None, Rotation::Ccw270] {
            assert_eq!(at(&row(1, "A"), Some(r)), Status::DifferentDirection);
        }
        assert_eq!(
            at(&row(other, "A"), Some(Rotation::Ccw90)),
            Status::DifferentFunction
        );
        assert_eq!(at(&row(1, ""), None), Status::MissingSymbol);
        let legacy = Row {
            source: LEGACY_FROM + 1,
            ..row(1, "A")
        };
        assert_eq!(at(&legacy, None), Status::Legacy);
        // A larger symbol: its points would miss the lines.
        let mut large = nfpa.clone();
        for v in large.symbols.get_mut(&1).unwrap().variants.values_mut() {
            for p in &mut v.points {
                p.at = pt(p.at.x * 2.0 + 4.0, p.at.y * 2.0);
            }
        }
        assert_eq!(
            check(&row(1, "A"), &iec, &large, Some(Rotation::Ccw90)),
            Status::DifferentSize
        );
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
        let n = rows.len();
        auto_fill(&mut rows, &iec);
        assert_eq!(rows.len(), n, "each symbol and variant once");
        assert!(rows.iter().all(|r| r.target.is_none()));
        // Unturned pages take the NFPA variant standing as the IEC one does.
        for r in Rotation::ALL {
            let mut rows = rows.clone();
            suggest(&mut rows, &iec, &nfpa, r);
            assert!(
                rows.iter()
                    .all(|x| check(x, &iec, &nfpa, Some(r)) == Status::Ok)
            );
        }
    }

    #[test]
    fn every_delivered_scheme_is_ok() {
        // TRN-033: a scheme each way for every library of the two standards.
        use crate::symbol_starter::catalogue;
        let schemes = delivered_schemes();
        assert_eq!(schemes.len(), 10);
        let mut wrong = BTreeSet::new();
        for s in &schemes {
            let r = Rotation::ALL
                .into_iter()
                .find(|r| {
                    r.towards()
                        .is_some_and(|t| s.target_library.starts_with(t.prefix()))
                })
                .unwrap();
            let a = catalogue::named(&s.source_library).unwrap();
            let b = catalogue::named(&s.target_library).unwrap();
            assert!(!s.rows.is_empty());
            for row in &s.rows {
                let x = check(row, &a, &b, Some(r));
                if x != Status::Ok || row.target != Some(row.source) {
                    wrong.insert(format!("{} {}: {x:?}", s.source_library, row.source));
                }
            }
            assert_eq!(Scheme::from_toml(&s.to_toml()).unwrap(), *s);
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn an_iec_project_converts_to_nfpa_symbols() {
        // TRN-033, TRN-036 acceptance: with the delivered scheme the coil is the NFPA coil,
        // the NFPA library is in the target and the IEC one, which nothing uses, is not.
        let iec = crate::symbol_starter::library();
        let nfpa = crate::symbol_starter::nfpa_library();
        let run = |scheme: Scheme| {
            let (mut doc, root) = project(&[]);
            load(&mut doc, root, &iec);
            let p = page(&mut doc, root, PageType::SchematicMultiLine, "1");
            let f = component(&mut doc, p, &iec.name, 1, pt(52.0, 48.0));
            let out = convert(
                &mut doc,
                None,
                &Options {
                    schemes: vec![scheme],
                    items: vec![item(Data::Library(nfpa.clone()))],
                    hide_point_designations: true,
                    ..turned(Rotation::Ccw90)
                },
            )
            .unwrap();
            (doc, f, out)
        };
        let scheme = delivered(&iec.name, Standard::Nfpa).unwrap();
        // Individually and as a whole: numbers and variants are the same in both.
        for individual in [true, false] {
            let (doc, f, out) = run(Scheme {
                individual,
                ..scheme.clone()
            });
            let f = doc.get(f).unwrap();
            let r = crate::component::SymbolRef::of(f).unwrap();
            assert_eq!((r.library.as_str(), r.number), (nfpa.name.as_str(), 1));
            assert_eq!(r.variant, VariantName::A, "the scheme's variant");
            assert!(out.kept.is_empty());
            let names: Vec<String> = crate::project_symbols::libraries(&doc)
                .into_iter()
                .map(|l| l.name)
                .collect();
            assert_eq!(names, std::slice::from_ref(&nfpa.name));
            // TRN-031: no connection point designation shows.
            let shown = crate::component::arrangements(&doc, f).unwrap().shown;
            let points: Vec<bool> = shown
                .properties
                .iter()
                .filter(|p| p.property == crate::symbol::POINT_DESIGNATION)
                .map(|p| p.visible)
                .collect();
            assert!(!points.is_empty() && points.iter().all(|v| !v));
        }
        // A row that is not OK is blocked (TRN-035): the component keeps its symbol, turned
        // as the page is, and is reported.
        let mut wrong = scheme;
        wrong.rows.retain(|r| r.source != 1);
        let (doc, f, out) = run(wrong);
        let r = crate::component::SymbolRef::of(doc.get(f).unwrap()).unwrap();
        assert_eq!(r.library, iec.name);
        assert_eq!(r.variant, crate::component::turned(VariantName::A));
        assert_eq!(out.kept, BTreeMap::from([((iec.name.clone(), 1), 1)]));
        assert_eq!(crate::project_symbols::libraries(&doc).len(), 2);
    }

    #[test]
    fn another_structure_is_refused_when_pages_would_share_a_name() {
        // TRN-037: pages told apart by the location alone cannot lose it.
        let (mut doc, root) = project(&[]);
        for location in ["L1", "L2"] {
            let p = page(&mut doc, root, PageType::SchematicMultiLine, "1");
            doc.get_mut(p).unwrap().props.insert_raw(
                crate::identifier::Block::LocationDesignation.key(),
                0,
                Value::Text(location.into()),
            );
        }
        let old = Settings::new(crate::settings::SettingsRegistry::standard());
        let mut new = old.clone();
        new.set(
            "project.structure.page_blocks",
            Value::Text("function_designation:identifying".into()),
        )
        .unwrap();
        let e = restructure(&mut doc, &old, &new).unwrap_err();
        assert!(e.contains("+L1/1") && e.contains("+L2/1"), "{e}");
        restructure(&mut doc, &old, &old).unwrap();
    }

    #[test]
    fn stored_assignments_are_remembered_prefilled_and_offered() {
        // TRN-038: a replacement with a new name is stored, replacing the older one;
        // the next run starts from it. TRN-036: the IEC library is offered the delivered
        // scheme.
        let mut stored = Vec::new();
        let library = MasterRow {
            individual: true,
            ..replaced(MasterKind::SymbolLibrary, "L", "M")
        };
        let rows = vec![
            replaced(MasterKind::PlotFrame, "A", "B"),
            MasterRow::new(MasterKind::Form, "F"),
            library.clone(),
        ];
        remember_master(&mut stored, &rows, "2026-11-19");
        let again = [replaced(MasterKind::PlotFrame, "A", "C")];
        remember_master(&mut stored, &again, "2026-11-20");
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].new_name, "C");
        let back = stored_master(&write_stored(&stored));
        assert_eq!(back, stored);
        let mut next = vec![
            MasterRow::new(MasterKind::PlotFrame, "A"),
            MasterRow::new(MasterKind::Form, "F"),
            MasterRow::new(MasterKind::SymbolLibrary, "L"),
        ];
        prefill(&mut next, &back);
        assert_eq!(next[0].new_name, "C");
        assert!(next[1].new_name.is_empty());
        assert_eq!(next[2], library);
        assert!(stored_master("not json").is_empty());
        let (iec, nfpa) = (
            crate::symbol_starter::NAME,
            crate::symbol_starter::NFPA_NAME,
        );
        let first = offered(&[], iec, nfpa);
        assert_eq!(first.len(), 1);
        assert!(offered(&[], iec, "Ours").is_empty());
        let mut schemes = Vec::new();
        remember_schemes(&mut schemes, &first);
        remember_schemes(&mut schemes, &first);
        assert_eq!(schemes.len(), 1);
        assert_eq!(stored_schemes(&write_stored(&schemes)), schemes);
        assert_eq!(offered(&schemes, iec, nfpa), schemes, "the stored one");
    }
}
