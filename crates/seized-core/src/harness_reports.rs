//! Harness reports (T10.13, ADR-0159; spec HDOC-053, HDOC-055, HDOC-057, HDOC-058): report
//! documents with their type, sources and columns; report types as functions from the
//! harness model to rows (main, sub-entity and totals rows); one column registry per type;
//! exports to txt, csv and xml with the type's style sheet. Never stored, never stale.

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_nailboard::Source;
use crate::harness_paths::{self as hpa, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::harness_routing as hr;
use crate::harness_translation::Translations;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// The report's type (HDOC-055).
pub const TYPE_KEY: &str = "harness_report.type";
/// Its sources: `document-id harness-id` per line, as nailboards keep theirs.
pub const SOURCES_KEY: &str = "harness_report.sources";
/// Its columns, by key, in order (HDOC-053: column order).
pub const COLUMNS_KEY: &str = "harness_report.columns";
/// HDOC-068: reported lengths are rounded up to the next multiple of this (mm, on the
/// project root); 0 or none leaves them.
pub const ROUNDING_KEY: &str = "project.harness_length_rounding";

/// Length `v` (mm) as reports give it (HDOC-068): up to the next multiple of the project's
/// rounding step.
pub fn rounded(doc: &Document, v: f64) -> f64 {
    let step = doc
        .of_class(crate::props::class::PROJECT)
        .find(|o| o.parent.is_none())
        .and_then(|r| r.get(ROUNDING_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(0.0);
    if step > 0.0 {
        // A length already on a multiple stays; float noise does not push it up a step.
        ((v / step) - 1e-9).ceil() * step
    } else {
        v
    }
}

/// HDOC-067: whether new reports' exports carry a header row.
pub const HEADER_SETTING: &str = "user.harness.report_export_header";
/// Whether exports carry a header row (txt and csv).
pub const HEADER_KEY: &str = "harness_report.header";

/// Its switched-on settings (HDOC-056), by key, comma-separated.
pub const SETTINGS_KEY: &str = "harness_report.settings";

/// The report types (HDOC-055), in the wizard's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportType {
    Accessory,
    AssemblyDevice,
    BomAggregated,
    BomSingleLine,
    Cable,
    CableUnits,
    ConnectableObject,
    SpecialComponents,
    SurfaceProtection,
    WireHarnesses,
    WireList,
}

impl ReportType {
    pub const ALL: [ReportType; 11] = [
        ReportType::Accessory,
        ReportType::AssemblyDevice,
        ReportType::BomAggregated,
        ReportType::BomSingleLine,
        ReportType::Cable,
        ReportType::CableUnits,
        ReportType::ConnectableObject,
        ReportType::SpecialComponents,
        ReportType::SurfaceProtection,
        ReportType::WireHarnesses,
        ReportType::WireList,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ReportType::Accessory => "accessory",
            ReportType::AssemblyDevice => "assembly_device",
            ReportType::BomAggregated => "bom_aggregated",
            ReportType::BomSingleLine => "bom_single_line",
            ReportType::Cable => "cable",
            ReportType::CableUnits => "cable_units",
            ReportType::ConnectableObject => "connectable_object",
            ReportType::SpecialComponents => "special_components",
            ReportType::SurfaceProtection => "surface_protection",
            ReportType::WireHarnesses => "wire_harnesses",
            ReportType::WireList => "wire_list",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ReportType::Accessory => "Accessory",
            ReportType::AssemblyDevice => "Assembly/device",
            ReportType::BomAggregated => "BOM aggregated",
            ReportType::BomSingleLine => "BOM single-line",
            ReportType::Cable => "Cable",
            ReportType::CableUnits => "Cable units",
            ReportType::ConnectableObject => "Connectable object",
            ReportType::SpecialComponents => "Special components",
            ReportType::SurfaceProtection => "Surface protection",
            ReportType::WireHarnesses => "Wire harnesses",
            ReportType::WireList => "Wire list",
        }
    }

    pub fn of(key: &str) -> Option<ReportType> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// The type's column registry (ADR-0159).
    pub fn columns(self) -> &'static [Column] {
        use crate::harness_report_types as rt;
        match self {
            ReportType::Accessory => rt::ACCESSORY,
            ReportType::AssemblyDevice => rt::ASSEMBLY,
            ReportType::BomAggregated => rt::BOM_AGGREGATED,
            ReportType::BomSingleLine => rt::BOM_SINGLE_LINE,
            ReportType::Cable => rt::CABLE,
            ReportType::CableUnits => rt::CABLE_UNITS,
            ReportType::ConnectableObject | ReportType::SpecialComponents => rt::CONNECTABLE,
            ReportType::SurfaceProtection => rt::SURFACE_PROTECTION,
            ReportType::WireHarnesses => rt::HARNESSES,
            ReportType::WireList => WIRE_LIST,
        }
    }

    /// The type's settings (HDOC-056): key and label.
    pub fn settings(self) -> &'static [(&'static str, &'static str)] {
        match self {
            ReportType::BomAggregated => &[(
                "suppliers_separately",
                "Show parts from different suppliers separately",
            )],
            ReportType::Cable => &[
                ("show_wires", "Show individual wires"),
                ("show_other_content", "Show other content"),
            ],
            ReportType::ConnectableObject => &[("show_pins", "Show pins in separate rows")],
            ReportType::SpecialComponents => &[("show_pins", "Show pins")],
            ReportType::CableUnits => &[("group_by_part", "Group by part number")],
            ReportType::WireList => &[
                ("show_cables", "Show cables"),
                ("show_cable_content", "Show cable content"),
            ],
            ReportType::AssemblyDevice => &[
                ("show_sub_parts", "Show sub-parts"),
                ("show_accessories", "Show accessories"),
            ],
            _ => &[],
        }
    }

    /// Whether the report covers its whole variant instead of chosen harnesses (HDOC-054).
    pub fn project_wide(self) -> bool {
        matches!(self, ReportType::WireHarnesses | ReportType::CableUnits)
    }

    /// The columns a new report of the type shows.
    pub fn default_columns(self) -> Vec<&'static str> {
        self.columns().iter().map(|c| c.key).collect()
    }

    /// The type's XSLT style sheet (HDOC-058), written beside an xml export.
    pub fn style_sheet(self) -> String {
        let cols: String = self
            .columns()
            .iter()
            .map(|c| format!("<th>{}</th>", xml_text(c.caption)))
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:output method="html" encoding="UTF-8"/>
<xsl:template match="/report">
<html><head><title><xsl:value-of select="@name"/></title>
<style>table{{border-collapse:collapse}}td,th{{border:1px solid #999;padding:2px 6px}}tr.main{{background:#dfd}}tr.totals{{background:#ffd}}</style>
</head><body><h1><xsl:value-of select="@name"/></h1>
<table><tr>{cols}</tr>
<xsl:for-each select="row"><tr class="{{@kind}}"><xsl:for-each select="*"><td><xsl:value-of select="."/></td></xsl:for-each></tr></xsl:for-each>
</table></body></html>
</xsl:template>
</xsl:stylesheet>
"#
        )
    }

    pub fn style_sheet_name(self) -> String {
        format!("{}.xsl", self.key())
    }
}

/// A column: its key, its caption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub key: &'static str,
    pub caption: &'static str,
}

const fn col(key: &'static str, caption: &'static str) -> Column {
    Column { key, caption }
}

/// The wire list's columns (HDOC-057: lengths from and to).
pub const WIRE_LIST: &[Column] = &[
    col("name", "Name"),
    col("harness", "Wire harness"),
    col("part_number", "Part number"),
    col("from_object", "From object"),
    col("from_pin", "From pin"),
    col("to_object", "To object"),
    col("to_pin", "To pin"),
    col("cross_section", "Cross-section"),
    col("raw_length", "Raw length"),
    col("global_extra_length", "Global extra length"),
    col("extra_length", "Extra length"),
    col("embedded_length", "Embedded length"),
    col("length", "Length"),
    col("stripping_length_from", "Stripping length from"),
    col("stripping_length_to", "Stripping length to"),
    // HPRJ-085: the coatings of both ends.
    col("coating_from", "Coating from"),
    col("coating_length_from", "Coating length from"),
    col("coating_material_from", "Coating material from"),
    col("coating_to", "Coating to"),
    col("coating_length_to", "Coating length to"),
    col("coating_material_to", "Coating material to"),
];

/// What a row is (HDOC-053's row colours).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Main,
    Sub,
    Totals,
}

impl RowKind {
    pub fn key(self) -> &'static str {
        match self {
            RowKind::Main => "main",
            RowKind::Sub => "sub",
            RowKind::Totals => "totals",
        }
    }
}

/// A row: its kind, the object it reports, its cells in the report's column order.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub object: Option<ObjectId>,
    pub cells: Vec<String>,
}

/// A report's type.
pub fn report_type(o: &Object) -> Option<ReportType> {
    ReportType::of(o.text(TYPE_KEY))
}

/// The switched-on settings of report `o` (HDOC-056).
pub fn settings(o: &Object) -> Vec<String> {
    o.text(SETTINGS_KEY)
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(String::from)
        .collect()
}

/// Whether setting `key` of report `o` is on.
pub fn setting(o: &Object, key: &str) -> bool {
    settings(o).iter().any(|k| k == key)
}

/// The change switching setting `key` of report `o` on or off (HDOC-056).
pub fn set_setting(o: &Object, key: &str, on: bool) -> Change {
    let mut keys = settings(o);
    keys.retain(|k| k != key);
    if on {
        keys.push(key.to_string());
    }
    Change::set(o.id, SETTINGS_KEY, Value::Text(keys.join(",")))
}

/// The harnesses report `o` may add (HDOC-054): those of every workspace and workdesk of
/// the project, both kinds in one report, not yet sources.
pub fn offered(doc: &Document, o: &Object) -> Vec<Source> {
    let have = sources(o);
    doc.of_class(crate::harness_project::DOCUMENT_CLASS)
        .filter(|d| crate::harness_project::kind(d).is_some_and(|k| k.is_3d()))
        .filter(|d| !crate::harness_revisions::in_revision(doc, d.id))
        .flat_map(|d| {
            hg::harnesses(doc, d.id).into_iter().map(move |h| Source {
                document: d.id,
                harness: h.id,
            })
        })
        .filter(|s| !have.contains(s))
        .collect()
}

/// Add and Remove (HDOC-054): report `o`'s sources become `want`; refused for the reports
/// covering their whole variant.
pub fn set_sources(o: &Object, want: &[Source]) -> Result<Change, String> {
    if report_type(o).is_some_and(ReportType::project_wide) {
        return Err("This report covers every document of its variant".into());
    }
    Ok(Change::set(
        o.id,
        SOURCES_KEY,
        Value::Text(sources_text(want)),
    ))
}

/// Text search (HDOC-054): the rows with a cell containing `needle`, the first only unless
/// `all`.
pub fn search(rows: &[Row], needle: &str, case_sensitive: bool, all: bool) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    let fold = |s: &str| {
        if case_sensitive {
            s.to_string()
        } else {
            s.to_lowercase()
        }
    };
    let n = fold(needle);
    let hits = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.cells.iter().any(|c| fold(c).contains(&n)))
        .map(|(k, _)| k);
    if all {
        hits.collect()
    } else {
        hits.take(1).collect()
    }
}

/// A report template (HDOC-055): the type, columns, settings and export header of a report.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Template {
    pub version: u32,
    pub report_type: String,
    pub columns: Vec<String>,
    pub settings: Vec<String>,
    pub header: bool,
}

/// Save as template (HDOC-055): what report `o` is set to.
pub fn save_template(o: &Object) -> Result<Template, String> {
    let t = report_type(o).ok_or("The report has no type")?;
    Ok(Template {
        version: 1,
        report_type: t.key().to_string(),
        columns: columns(o).iter().map(|c| c.key.to_string()).collect(),
        settings: settings(o),
        header: with_header(o),
    })
}

/// The changes setting report `id` up from template `t` (HDOC-055).
pub fn from_template(id: ObjectId, t: &Template) -> Result<Vec<Change>, String> {
    if t.version > 1 {
        return Err("The template was written by a newer version".into());
    }
    ReportType::of(&t.report_type).ok_or("The template names no known report type")?;
    Ok(vec![
        Change::set(id, TYPE_KEY, Value::Text(t.report_type.clone())),
        Change::set(id, COLUMNS_KEY, Value::Text(t.columns.join(","))),
        Change::set(id, SETTINGS_KEY, Value::Text(t.settings.join(","))),
        Change::set(id, HEADER_KEY, Value::Bool(t.header)),
    ])
}

pub fn template_to_file(t: &Template) -> String {
    serde_json::to_string_pretty(t).expect("templates serialize")
}

pub fn template_from_file(text: &str) -> Result<Template, String> {
    serde_json::from_str(text).map_err(|e| format!("This is no report template: {e}"))
}

pub fn sources(o: &Object) -> Vec<Source> {
    o.text(SOURCES_KEY)
        .lines()
        .filter_map(|l| {
            let (d, h) = l.trim().split_once(' ')?;
            Some(Source {
                document: ObjectId::parse(d)?,
                harness: ObjectId::parse(h)?,
            })
        })
        .collect()
}

pub fn sources_text(s: &[Source]) -> String {
    s.iter()
        .map(|x| format!("{} {}", x.document.0, x.harness.0))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The report's columns: its own, else the type's defaults; unknown keys dropped.
pub fn columns(o: &Object) -> Vec<Column> {
    let Some(t) = report_type(o) else {
        return Vec::new();
    };
    let own: Vec<&str> = o
        .text(COLUMNS_KEY)
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect();
    let keys = if own.is_empty() {
        t.default_columns()
    } else {
        own
    };
    keys.into_iter()
        .filter_map(|k| t.columns().iter().find(|c| c.key == k).copied())
        .collect()
}

/// Lengths are reported in mm with one decimal.
fn mm(v: f64) -> String {
    format!("{v:.1}")
}

fn global_extra(doc: &Document, w: &Object) -> f64 {
    w.parent
        .and_then(|d| doc.get(d))
        .and_then(|d| d.get(hr::EXTRA_LENGTH_KEY))
        .and_then(Value::as_dec)
        .unwrap_or(0.0)
}

fn end_object(doc: &Document, w: &Object, side: EndSide) -> (String, String) {
    match hpa::end(w, side) {
        End::Pin { placement, pin } => (
            doc.get(placement)
                .map(|p| p.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            doc.get(pin)
                .map(|p| p.text(pn::DESIGNATION_KEY).to_string())
                .unwrap_or_default(),
        ),
        End::Aux(a) => (
            doc.get(a)
                .map(|p| p.text(hd::NAME_KEY).to_string())
                .unwrap_or_default(),
            String::new(),
        ),
        End::Free(_) => (String::new(), String::new()),
    }
}

/// A wire list coating cell (HPRJ-085): `coating_…`, `coating_length_…` or
/// `coating_material_…` of the from or to end.
fn coating_cell(w: &Object, key: &str) -> Option<String> {
    let (field, end) = key.strip_prefix("coating")?.rsplit_once('_')?;
    let side = match end {
        "from" => EndSide::A,
        "to" => EndSide::B,
        _ => return None,
    };
    let c = crate::harness_connections::coating(w, side);
    Some(match field {
        "" => if c.is_some() { "Yes" } else { "" }.to_string(),
        "_length" => c.map(|(l, _)| mm(l)).unwrap_or_default(),
        "_material" => c.map(|(_, m)| m).unwrap_or_default(),
        _ => return None,
    })
}

/// The wire list's cell `key` for wire `w` (HDOC-057).
fn wire_cell(doc: &Document, w: &Object, key: &str) -> String {
    let raw = hr::raw_length(doc, w);
    let global = global_extra(doc, w);
    let length = hr::length(doc, w);
    // Extra: what Length adds beyond the raw, global extra and embedded lengths (the pins'
    // fixed extra lengths); embedded: its loops (HPRJ-082).
    let embedded = crate::harness_loops::embedded(doc, w);
    let extra = length - raw - global - embedded;
    match key {
        "name" => w.text(hd::NAME_KEY).to_string(),
        "harness" => hg::harness_of(doc, w)
            .and_then(|h| doc.get(h))
            .map(|h| h.text(hd::NAME_KEY).to_string())
            .unwrap_or_default(),
        "part_number" => w.text(hpa::PART_KEY).to_string(),
        "from_object" => end_object(doc, w, EndSide::A).0,
        "from_pin" => end_object(doc, w, EndSide::A).1,
        "to_object" => end_object(doc, w, EndSide::B).0,
        "to_pin" => end_object(doc, w, EndSide::B).1,
        "cross_section" => hpa::end_value(doc, w, EndSide::A, EndField::CrossSection)
            .map(|v| format!("{v}"))
            .unwrap_or_default(),
        "raw_length" => mm(rounded(doc, raw)),
        "global_extra_length" => mm(global),
        "extra_length" => mm(extra),
        "embedded_length" => mm(embedded),
        "length" => mm(rounded(doc, length)),
        "stripping_length_from" => hpa::end_value(doc, w, EndSide::A, EndField::StrippingLength)
            .map(mm)
            .unwrap_or_default(),
        "stripping_length_to" => hpa::end_value(doc, w, EndSide::B, EndField::StrippingLength)
            .map(mm)
            .unwrap_or_default(),
        _ => coating_cell(w, key).unwrap_or_default(),
    }
}

/// The wires of `sources`, by name with numbers by value.
fn wires<'a>(doc: &'a Document, sources: &[Source]) -> Vec<&'a Object> {
    let mut v: Vec<&Object> = sources
        .iter()
        .flat_map(|s| hg::members(doc, s.document, s.harness))
        .filter_map(|m| doc.get(m))
        .filter(|o| o.class == hd::PATH_CLASS && o.text(hd::PATH_KIND_KEY) == "wire")
        .collect();
    v.sort_by_key(|o| natural(o.text(hd::NAME_KEY)));
    v.dedup_by_key(|o| o.id);
    v
}

pub(crate) fn natural(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num: Option<u64> = None;
    for c in s.chars() {
        match c.to_digit(10) {
            Some(d) => {
                num = Some(
                    num.unwrap_or(0)
                        .saturating_mul(10)
                        .saturating_add(u64::from(d)),
                )
            }
            None => {
                if let Some(n) = num.take() {
                    out.push((std::mem::take(&mut text), n));
                }
                text.extend(c.to_lowercase());
            }
        }
    }
    out.push((text, num.unwrap_or(0)));
    out
}

/// Report `o`'s rows (ADR-0159): for the wire list one main row per wire and a totals row
/// with the summed lengths.
pub fn rows(doc: &Document, o: &Object) -> Vec<Row> {
    let cols = columns(o);
    let Some(t) = report_type(o) else {
        return Vec::new();
    };
    match t {
        ReportType::WireList => {
            let ws = wires(doc, &sources(o));
            // HDOC-056: the cables first, each followed by its content when asked.
            let mut out: Vec<Row> = Vec::new();
            if setting(o, "show_cables") {
                let mut cables: Vec<&Object> =
                    crate::harness_nailboard::source_objects(doc, &sources(o))
                        .into_iter()
                        .filter(|c| {
                            c.class == hd::PATH_CLASS && c.text(hd::PATH_KIND_KEY) == "cable"
                        })
                        .collect();
                cables.sort_by_key(|c| natural(c.text(hd::NAME_KEY)));
                for c in cables {
                    out.push(Row {
                        kind: RowKind::Main,
                        object: Some(c.id),
                        cells: cols
                            .iter()
                            .map(|k| crate::harness_report_types::path_cell(doc, c, k.key))
                            .collect(),
                    });
                    if setting(o, "show_cable_content") {
                        out.extend(crate::harness_report_types::cable_content(
                            doc, c, &cols, true, true,
                        ));
                    }
                }
            }
            out.extend(ws.iter().map(|w| Row {
                kind: RowKind::Main,
                object: Some(w.id),
                cells: cols.iter().map(|c| wire_cell(doc, w, c.key)).collect(),
            }));
            let total = |key: &str| -> f64 {
                ws.iter()
                    .filter_map(|w| wire_cell(doc, w, key).parse::<f64>().ok())
                    .sum()
            };
            out.push(Row {
                kind: RowKind::Totals,
                object: None,
                cells: cols
                    .iter()
                    .enumerate()
                    .map(|(k, c)| match c.key {
                        "raw_length" | "length" => mm(total(c.key)),
                        _ if k == 0 => "Total".to_string(),
                        _ => String::new(),
                    })
                    .collect(),
            });
            out
        }
        other => crate::harness_report_types::rows(doc, o, other, &cols),
    }
}

/// The header row: the columns' captions, in the report's translation language when it has
/// one (HDOC-049).
pub fn header(o: &Object, tr: Option<&Translations>) -> Vec<String> {
    columns(o)
        .iter()
        .map(|c| crate::harness_translation::shown(o, tr, c.caption))
        .collect()
}

/// The rows as the report shows them: [`rows`] with the Type column in the report's
/// translation language when it has one (HDOC-049).
pub fn display_rows(doc: &Document, o: &Object, tr: Option<&Translations>) -> Vec<Row> {
    let mut rs = rows(doc, o);
    if let Some(k) = columns(o).iter().position(|c| c.key == "type") {
        for r in &mut rs {
            if let Some(cell) = r.cells.get_mut(k) {
                *cell = crate::harness_translation::shown(o, tr, cell);
            }
        }
    }
    rs
}

fn with_header(o: &Object) -> bool {
    o.get(HEADER_KEY).and_then(Value::as_bool) != Some(false)
}

/// The txt export (HDOC-058): tab-separated, the header row unless switched off.
pub fn to_txt(doc: &Document, o: &Object, tr: Option<&Translations>) -> String {
    let mut lines = Vec::new();
    if with_header(o) {
        lines.push(header(o, tr).join("\t"));
    }
    for r in display_rows(doc, o, tr) {
        lines.push(
            r.cells
                .iter()
                .map(|c| c.replace(['\t', '\n'], " "))
                .collect::<Vec<_>>()
                .join("\t"),
        );
    }
    lines.join("\n") + "\n"
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The csv export (HDOC-058): RFC 4180, CRLF, the header row unless switched off.
pub fn to_csv(doc: &Document, o: &Object, tr: Option<&Translations>) -> String {
    let mut lines = Vec::new();
    if with_header(o) {
        lines.push(
            header(o, tr)
                .iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    for r in display_rows(doc, o, tr) {
        lines.push(
            r.cells
                .iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    lines.join("\r\n") + "\r\n"
}

fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The xml export (HDOC-058): one `row` per row with one child per column named by its key,
/// free properties prefixed `userdef_`, naming the type's style sheet.
pub fn to_xml(doc: &Document, o: &Object) -> String {
    let Some(t) = report_type(o) else {
        return String::new();
    };
    let cols = columns(o);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?xml-stylesheet type=\"text/xsl\" href=\"{}\"?>\n<report type=\"{}\" name=\"{}\">\n",
        t.style_sheet_name(),
        t.key(),
        xml_text(o.text(crate::harness_project::NAME_KEY))
    );
    for r in rows(doc, o) {
        out.push_str(&format!("  <row kind=\"{}\">", r.kind.key()));
        for (c, v) in cols.iter().zip(&r.cells) {
            let tag = xml_name(c.key);
            out.push_str(&format!("<{tag}>{}</{tag}>", xml_text(v)));
        }
        out.push_str("</row>\n");
    }
    out.push_str("</report>\n");
    out
}

/// A column's element name: registry keys as they are, free properties as `userdef_…`
/// (HDOC-058).
pub fn xml_name(key: &str) -> String {
    let builtin = ReportType::ALL
        .iter()
        .any(|t| t.columns().iter().any(|c| c.key == key));
    if builtin {
        key.to_string()
    } else {
        crate::harness_report_keywords::userdef(key)
    }
}

/// The report document `name` of a harness project, if any.
pub fn find<'a>(doc: &'a Document, name: &str) -> Option<&'a Object> {
    doc.of_class(crate::harness_project::DOCUMENT_CLASS)
        .find(|o| {
            crate::harness_project::kind(o) == Some(crate::harness_project::DocKind::Report)
                && o.text(crate::harness_project::NAME_KEY) == name
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_paths::{Draft, PathKind};
    use crate::harness_project::{self as hpj, DocKind};
    use seized_geom::harness_path::Interpolation;

    /// The slice: connectors X1 and X2 (pins 1 and 2, fixed extra length 3), a bundle
    /// between them, wires W1 (routed through the bundle) and W2 (straight), harness WH1,
    /// a document global extra length of 10, and a wire list over WH1.
    pub(crate) fn slice() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = Some(store.id);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("C-2".into()));
        part.props
            .insert_raw("part.harness_extra_length", 0, Value::Dec(3.0));
        let pins: Vec<Object> = ["1", "2"]
            .iter()
            .map(|d| {
                let mut p = Object::new(pn::PIN_CLASS);
                p.parent = Some(part.id);
                p.props
                    .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text((*d).into()));
                p
            })
            .collect();
        let (p1, p2) = (pins[0].id, pins[1].id);
        let mut ws = Object::new(hpj::DOCUMENT_CLASS);
        ws.props.insert_raw(
            hpj::KIND_KEY,
            0,
            Value::Text(DocKind::Workspace.key().into()),
        );
        ws.props
            .insert_raw(hr::EXTRA_LENGTH_KEY, 0, Value::Dec(10.0));
        let w = ws.id;
        for o in [root, store, part].into_iter().chain(pins).chain([ws]) {
            doc.insert(o);
        }
        let (x1, c1) = hd::new_placement(w, "C-2", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) =
            hd::new_placement(w, "C-2", "", ItemType::Connector, "X2", [400.0, 0.0, 0.0]);
        apply_raw(&mut doc, vec![c1, c2]);
        let mut d = Draft::new(PathKind::Bundle, Interpolation::Spline);
        d.start = Some(End::Free([0.0; 3]));
        let (_, cs) = hpa::finish(&doc, w, &d, End::Free([400.0, 0.0, 0.0]), None).unwrap();
        apply_raw(&mut doc, cs);
        let pin = |placement, pin| End::Pin { placement, pin };
        let mut d = Draft::new(PathKind::Wire, Interpolation::Spline);
        d.start = Some(pin(x1, p1));
        let (w1, cs) = hpa::finish(&doc, w, &d, pin(x2, p1), Some(("W-1", ""))).unwrap();
        apply_raw(&mut doc, cs);
        d.start = Some(pin(x1, p2));
        d.points = vec![[200.0, 150.0, 0.0]];
        let (_, cs) = hpa::finish(&doc, w, &d, pin(x2, p2), Some(("W-1", ""))).unwrap();
        apply_raw(&mut doc, cs);
        let t = hr::Targets {
            into_bundles: true,
            ..hr::Targets::default()
        };
        let cs = hr::auto_route(&doc, w, w1, &t).unwrap();
        apply_raw(&mut doc, cs);
        let (h, c) = hg::create(&doc, w, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = hg::assign(&doc, w, x1, Some(h), true);
        apply_raw(&mut doc, cs);
        let mut r = Object::new(hpj::DOCUMENT_CLASS);
        r.props
            .insert_raw(hpj::KIND_KEY, 0, Value::Text(DocKind::Report.key().into()));
        r.props
            .insert_raw(hpj::NAME_KEY, 0, Value::Text("Wire list 1".into()));
        r.props
            .insert_raw(TYPE_KEY, 0, Value::Text(ReportType::WireList.key().into()));
        r.props.insert_raw(
            SOURCES_KEY,
            0,
            Value::Text(sources_text(&[Source {
                document: w,
                harness: h,
            }])),
        );
        let rid = r.id;
        doc.insert(r);
        (doc, rid)
    }

    /// Sets report `r` to `t` with its default columns and `settings` on.
    pub(crate) fn retype(doc: &mut Document, r: ObjectId, t: ReportType, settings: &[&str]) {
        apply_raw(
            doc,
            vec![
                Change::set(r, TYPE_KEY, Value::Text(t.key().into())),
                Change::set(r, COLUMNS_KEY, Value::Text(t.default_columns().join(","))),
                Change::set(r, SETTINGS_KEY, Value::Text(settings.join(","))),
            ],
        );
    }

    #[test]
    fn lengths_are_reported_up_to_the_project_s_rounding_and_ranges_lengthen() {
        // HDOC-068 AC: rounding 5 reports 123 mm as 125.
        let (mut doc, r) = slice();
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .unwrap()
            .id;
        let col = |doc: &Document| {
            columns(doc.get(r).unwrap())
                .iter()
                .position(|c| c.key == "length")
                .unwrap()
        };
        let lengths = |doc: &Document| -> Vec<f64> {
            rows(doc, doc.get(r).unwrap())
                .iter()
                .filter(|x| x.kind == RowKind::Main)
                .map(|x| x.cells[col(doc)].parse().unwrap())
                .collect()
        };
        let plain = lengths(&doc);
        apply_raw(
            &mut doc,
            vec![Change::set(root, ROUNDING_KEY, Value::Dec(5.0))],
        );
        assert_eq!(rounded(&doc, 123.0), 125.0);
        assert_eq!(rounded(&doc, 125.0), 125.0);
        for (p, q) in plain.iter().zip(lengths(&doc)) {
            assert!(
                q >= *p && q < p + 5.0 && (q / 5.0).fract().abs() < 1e-9,
                "{p} -> {q}"
            );
        }
        // HDOC-074 AC: 1 % up to 1 m, 2 % up to 5 m.
        apply_raw(
            &mut doc,
            vec![Change::set(root, ROUNDING_KEY, Value::Dec(0.0))],
        );
        let w = sources(doc.get(r).unwrap())[0].document;
        let wire = wires(&doc, &sources(doc.get(r).unwrap()))[0].id;
        let raw = hr::raw_length(&doc, doc.get(wire).unwrap());
        let before = hr::length(&doc, doc.get(wire).unwrap());
        apply_raw(
            &mut doc,
            vec![Change::set(
                w,
                hr::EXTRA_RANGES_KEY,
                Value::Text("1000=1\n5000=2".into()),
            )],
        );
        let pct = if raw <= 1000.0 { 1.0 } else { 2.0 };
        let after = hr::length(&doc, doc.get(wire).unwrap());
        assert!((after - before - raw * pct / 100.0).abs() < 1e-9);
    }

    #[test]
    fn the_other_report_types_of_the_slice_and_their_settings() {
        // T10.74 (HDOC-055, HDOC-056).
        let (mut doc, r) = slice();
        let col = |doc: &Document, key: &str| {
            columns(doc.get(r).unwrap())
                .iter()
                .position(|c| c.key == key)
                .unwrap()
        };
        // Aggregated: both connectors in one line.
        retype(&mut doc, r, ReportType::BomAggregated, &[]);
        let rows_now = rows(&doc, doc.get(r).unwrap());
        assert_eq!(rows_now.len(), 1);
        assert_eq!(rows_now[0].cells[col(&doc, "quantity")], "2");
        // Single-line: each connector and each wire piece.
        retype(&mut doc, r, ReportType::BomSingleLine, &[]);
        assert_eq!(rows(&doc, doc.get(r).unwrap()).len(), 4);
        // HDOC-056 AC: show pins adds the pin rows.
        retype(&mut doc, r, ReportType::ConnectableObject, &[]);
        let plain = rows(&doc, doc.get(r).unwrap());
        assert_eq!(plain.len(), 2);
        assert_eq!(plain[0].cells[col(&doc, "pins")], "2");
        let c = set_setting(doc.get(r).unwrap(), "show_pins", true);
        apply_raw(&mut doc, vec![c]);
        let with_pins = rows(&doc, doc.get(r).unwrap());
        assert_eq!(with_pins.len(), 6);
        assert_eq!(with_pins[1].kind, RowKind::Sub);
        assert_eq!(with_pins[1].cells[col(&doc, "pin")], "1");
        // HDOC-054 AC: find all selects every matching row, else the first.
        assert_eq!(search(&with_pins, "x", false, true).len(), 6);
        assert_eq!(search(&with_pins, "x", true, true).len(), 0);
        assert_eq!(search(&with_pins, "X2", false, false), vec![3]);
        // HDOC-055 AC: a report from a template has the same columns.
        let c = Change::set(r, COLUMNS_KEY, Value::Text("pins,name".into()));
        apply_raw(&mut doc, vec![c]);
        let t = template_from_file(&template_to_file(
            &save_template(doc.get(r).unwrap()).unwrap(),
        ))
        .unwrap();
        let mut other = Object::new(hpj::DOCUMENT_CLASS);
        other
            .props
            .insert_raw(hpj::KIND_KEY, 0, Value::Text(DocKind::Report.key().into()));
        let oid = other.id;
        doc.insert(other);
        apply_raw(&mut doc, from_template(oid, &t).unwrap());
        let o2 = doc.get(oid).unwrap();
        assert_eq!(header(o2, None), vec!["Pins", "Name"]);
        assert!(setting(o2, "show_pins"));
        // Wire harnesses cover the variant: their sources are not chosen.
        retype(&mut doc, r, ReportType::WireHarnesses, &[]);
        assert!(set_sources(doc.get(r).unwrap(), &[]).is_err());
        retype(&mut doc, r, ReportType::Accessory, &[]);
        assert!(set_sources(doc.get(r).unwrap(), &[]).is_ok());
    }

    #[test]
    fn a_cable_report_shows_its_cables_followed_by_their_wires() {
        // T10.74 AC.
        use crate::harness_cable as hc;
        let (mut doc, r) = slice();
        let store = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .next()
            .unwrap()
            .id;
        let mut part = Object::new(crate::parts::CLASS);
        part.parent = Some(store);
        part.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("CB-2".into()));
        let mut ins = Object::new(hc::NODE_CLASS);
        ins.parent = Some(part.id);
        ins.props.insert_raw(
            hc::NODE_KIND_KEY,
            0,
            Value::Text(hc::Node::Insulator.key().into()),
        );
        let mut nodes = vec![part, ins.clone()];
        for (k, n) in ["a", "b"].iter().enumerate() {
            let mut w = Object::new(hc::NODE_CLASS);
            w.parent = Some(ins.id);
            w.props.insert_raw(
                hc::NODE_KIND_KEY,
                0,
                Value::Text(hc::Node::Wire.key().into()),
            );
            w.props
                .insert_raw(hc::NODE_NAME_KEY, 0, Value::Text((*n).into()));
            w.props
                .insert_raw(hc::NODE_ORDER_KEY, 0, Value::Int(k as i64));
            nodes.push(w);
        }
        for o in nodes {
            doc.insert(o);
        }
        let src = sources(doc.get(r).unwrap())[0];
        let mut d = Draft::new(PathKind::Cable, Interpolation::Spline);
        d.start = Some(End::Free([0.0, 50.0, 0.0]));
        let (cable, cs) = hpa::finish(
            &doc,
            src.document,
            &d,
            End::Free([400.0, 50.0, 0.0]),
            Some(("CB-2", "")),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let cs = hg::assign(&doc, src.document, cable, Some(src.harness), false);
        apply_raw(&mut doc, cs);
        retype(&mut doc, r, ReportType::Cable, &[]);
        assert_eq!(rows(&doc, doc.get(r).unwrap()).len(), 1);
        retype(&mut doc, r, ReportType::Cable, &["show_wires"]);
        let rs = rows(&doc, doc.get(r).unwrap());
        let kinds: Vec<RowKind> = rs.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![RowKind::Main, RowKind::Sub, RowKind::Sub]);
        assert_eq!(rs[1].cells[0], "a");
        retype(
            &mut doc,
            r,
            ReportType::Cable,
            &["show_wires", "show_other_content"],
        );
        assert_eq!(rows(&doc, doc.get(r).unwrap()).len(), 4);
        // The wire list shows the cable before its wires when asked.
        retype(
            &mut doc,
            r,
            ReportType::WireList,
            &["show_cables", "show_cable_content"],
        );
        let rs = rows(&doc, doc.get(r).unwrap());
        assert_eq!(rs[0].object, Some(cable));
        assert_eq!(rs.len(), 1 + 3 + 2 + 1);
    }

    /// Compares `text` with golden file `name` (`SEIZED_BLESS=1` rewrites it).
    fn golden(name: &str, text: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/harness_reports")
            .join(name);
        if std::env::var_os("SEIZED_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        let want = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            text,
            want,
            "{} differs; SEIZED_BLESS=1 rewrites it",
            path.display()
        );
    }

    #[test]
    fn the_wire_list_of_the_slice() {
        let (doc, r) = slice();
        let o = doc.get(r).unwrap();
        let rows = rows(&doc, o);
        // T10.13 AC: one row per wire, then the totals.
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].kind, RowKind::Totals);
        let col = |name: &str| columns(o).iter().position(|c| c.key == name).unwrap();
        let w1 = &rows[0].cells;
        assert_eq!(
            [
                &w1[col("from_object")],
                &w1[col("from_pin")],
                &w1[col("to_object")],
                &w1[col("to_pin")]
            ],
            ["X1", "1", "X2", "1"]
        );
        // T10.13 AC: Length = raw + global extra + extra + embedded.
        let n = |row: &Vec<String>, key: &str| row[col(key)].parse::<f64>().unwrap();
        for row in [&rows[0].cells, &rows[1].cells] {
            let sum = n(row, "raw_length")
                + n(row, "global_extra_length")
                + n(row, "extra_length")
                + n(row, "embedded_length");
            assert!((n(row, "length") - sum).abs() < 0.11, "{row:?}");
            assert_eq!(n(row, "global_extra_length"), 10.0);
            assert_eq!(n(row, "extra_length"), 6.0);
        }
        assert_eq!(n(&rows[0].cells, "raw_length"), 400.0);
        // T10.13 AC: the exports match their golden files.
        golden("wire_list.csv", &to_csv(&doc, o, None));
        golden("wire_list.xml", &to_xml(&doc, o));
        golden("wire_list.txt", &to_txt(&doc, o, None));
        golden("wire_list.xsl", &ReportType::WireList.style_sheet());
        assert!(to_xml(&doc, o).contains("href=\"wire_list.xsl\""));
    }

    #[test]
    fn columns_order_and_free_properties() {
        let (mut doc, r) = slice();
        doc.get_mut(r).unwrap().props.insert_raw(
            COLUMNS_KEY,
            0,
            Value::Text("length, name, nothing".into()),
        );
        let o = doc.get(r).unwrap();
        assert_eq!(
            header(o, None),
            vec!["Length".to_string(), "Name".to_string()]
        );
        assert_eq!(xml_name("length"), "length");
        assert_eq!(xml_name("Colour code"), "userdef_Colour_x0020_code");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"x\""), "\"say \"\"x\"\"\"");
        assert!(find(&doc, "Wire list 1").is_some());
    }
}
